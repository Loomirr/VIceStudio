//! Console uploads without leaving VIce. The PS5 side of Sony's Data Transfer is
//! handled by the engine inside the user's own GarlicTransfer installation
//! (GPL-3.0, earthonion/GarlicTransfer), run hidden as a separate program. VIce
//! prepares the files, answers its key requests through the documented GarlicSaves
//! API with VIce's own approval, checks the selection and follows the progress.
//! Nothing of GarlicTransfer is bundled, changed or read for credentials.
use super::{
    client::{LogReader, Progress, unprompted},
    send::Control,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

type Res<T> = Result<T, String>;
const TITLE: &str = "PPSA01547";
/// Name shown on the PS5 during the transfer.
pub(super) const HOST_NAME: &str = "VIce Studio";
/// Engine files of GarlicTransfer 0.4.30, the version this was tested with.
const TESTED: &str = "f6a2ed1e1f5a4a50995c9d62073cb7be6e0ec3ea9b6c92d66f20d8848438e655";
pub(super) const PORTS: Ports = Ports { command: 1004, data: 1005, discovery: 1006 };

#[derive(Clone, Copy)]
pub(super) struct Ports {
    pub command: u16,
    pub data: u16,
    pub discovery: u16,
}

#[derive(Clone)]
pub(super) struct Engine {
    resources: PathBuf,
    pub tested: bool,
}

impl Engine {
    /// The engine beside `client` (GarlicTransfer.exe), when it is complete.
    pub(super) fn beside(client: &Path) -> Option<Self> {
        Self::at(&client.parent()?.join("resources"))
    }
    fn at(resources: &Path) -> Option<Self> {
        let poc = resources.join("poc");
        if !resources.join("python/python.exe").is_file() {
            return None;
        }
        let mut files: Vec<_> = fs::read_dir(&poc)
            .ok()?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".py"))
            .collect();
        files.sort();
        for needed in ["dt_source.py", "dt_metadata.py", "dt_console_upload.py", "dt_discovery.py"] {
            files.binary_search_by(|f| f.as_str().cmp(needed)).ok()?;
        }
        let mut hash = Sha256::new();
        for name in &files {
            let body = fs::read(poc.join(name)).ok()?;
            hash.update(format!("{name}:{}\n", body.len()));
            hash.update(body);
        }
        Some(Self { resources: resources.to_owned(), tested: format!("{:x}", hash.finalize()) == TESTED })
    }

    fn python(&self, module: &str, work: &Path) -> Command {
        let mut c = Command::new(self.resources.join("python/python.exe"));
        c.args(["-u", "-m", module])
            .current_dir(work)
            .env("PYTHONPATH", &self.resources)
            .env("PYTHONIOENCODING", "utf-8")
            // Leave the installation exactly as it is.
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    }
}

/// Turns the two handshake values of a PS5 connection into its session keys.
pub(super) trait Keys: Send + Sync {
    fn derive(&self, client: &[u8; 16], server: &[u8; 16], ctl: &Control) -> Res<[u8; 40]>;
}

/// A loopback-only port the engine asks for keys. Closed when dropped.
struct Relay {
    port: u16,
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
}

impl Relay {
    fn start(keys: Arc<dyn Keys>, ctl: &Control) -> Res<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let relay = Self {
            port: listener.local_addr().map_err(|e| e.to_string())?.port(),
            stop: Arc::new(AtomicBool::new(false)),
            failure: Default::default(),
        };
        let (stop, failure) = (relay.stop.clone(), relay.failure.clone());
        let ctl = ctl.with_stop(stop.clone());
        std::thread::spawn(move || {
            // One transfer needs four sets of keys. The cap keeps any other local
            // program from spending the user's GarlicSaves allowance.
            let mut left = 12;
            while !stop.load(Ordering::Relaxed) && left > 0 {
                let Ok((socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                };
                left -= 1;
                let (keys, failure, ctl) = (keys.clone(), failure.clone(), ctl.with_stop(stop.clone()));
                std::thread::spawn(move || {
                    if let Err(e) = answer(socket, &*keys, &ctl)
                        && let Ok(mut slot) = failure.lock()
                    {
                        slot.get_or_insert(e);
                    }
                });
            }
        });
        Ok(relay)
    }
    fn failure(&self) -> Option<String> {
        self.failure.lock().ok()?.clone()
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn answer(mut socket: TcpStream, keys: &dyn Keys, ctl: &Control) -> Res<()> {
    let io = |e: std::io::Error| e.to_string();
    socket.set_nonblocking(false).map_err(io)?;
    socket.set_read_timeout(Some(Duration::from_secs(10))).map_err(io)?;
    let mut ask = [0u8; 32];
    socket.read_exact(&mut ask).map_err(io)?;
    let (client, server) = (ask[..16].try_into().unwrap(), ask[16..].try_into().unwrap());
    let reply = keys.derive(&client, &server, ctl)?;
    socket.write_all(&reply).map_err(io)
}

/// The receiving console and user, from the profile GarlicTransfer saved.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Profile {
    manifest: PathBuf,
    pub console: String,
    user: String,
    name: String,
}

pub(super) fn profile(library: &Path, account: &str) -> Res<Profile> {
    let mut found = Vec::new();
    for entry in fs::read_dir(library.join("Transfer-Metadata")).into_iter().flatten().flatten() {
        let manifest = entry.path().join("manifest.json");
        let Some(doc) = fs::symlink_metadata(&manifest)
            .ok()
            .filter(|m| m.is_file() && m.len() < 8 << 20)
            .and_then(|_| fs::read(&manifest).ok())
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .filter(|d| d["format"] == "garlic-console-manifest")
        else {
            continue;
        };
        let console = doc["consoleId"].as_str().unwrap_or_default().to_lowercase();
        if console.len() != 12 || !console.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        for (id, user) in doc["users"].as_object().into_iter().flatten() {
            if user["accountId"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(account))
                && id.len() == 8
                && id.bytes().all(|b| b.is_ascii_hexdigit())
                && user["userId"].as_str() == Some(id)
            {
                found.push(Profile {
                    manifest: manifest.clone(),
                    console: console.clone(),
                    user: id.to_lowercase(),
                    name: user["userInfo"]["user_name"].as_str().filter(|n| !n.is_empty()).unwrap_or("user").to_owned(),
                });
            }
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err("VIce doesn't know your PS5 yet. Download your saves from it once in GarlicTransfer.".into()),
        _ => Err("This library knows several PS5s for your account, so VIce can't tell which one to use.".into()),
    }
}

/// A started engine process. Closing its input makes it exit by itself, also when
/// VIce is closed or crashes; it is ended here in every other case.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Run a short engine step to the end and return its output.
fn finish(mut command: Command, limit: Duration, ctl: &Control) -> Res<String> {
    let mut run = Running(command.spawn().map_err(|e| format!("GarlicTransfer's engine could not start: {e}"))?);
    let (out, err) = (run.0.stdout.take().unwrap(), run.0.stderr.take().unwrap());
    let read = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut s = Vec::new();
            let _ = r.read_to_end(&mut s);
            String::from_utf8_lossy(&s).into_owned()
        })
    };
    let (out, err) = (read(Box::new(out)), read(Box::new(err)));
    let end = Instant::now() + limit;
    let status = loop {
        ctl.check()?;
        if let Some(status) = run.0.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > end {
            return Err("GarlicTransfer's engine took too long to prepare.".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        return Ok(out);
    }
    Err(format!("GarlicTransfer's engine stopped: {}", last_words(&err)))
}

/// The final line of a Python error, without its exception name or local paths.
fn last_words(text: &str) -> String {
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given").trim();
    let line = line.split_once("Error: ").map_or(line, |(_, rest)| rest);
    line.chars().take(200).collect()
}

fn ports_free(p: Ports) -> Res<()> {
    let busy = [p.command, p.data].iter().any(|n| TcpListener::bind((Ipv4Addr::UNSPECIFIED, *n)).is_err())
        || UdpSocket::bind((Ipv4Addr::UNSPECIFIED, p.discovery)).is_err();
    if busy {
        return Err("Another transfer is already using this PC's transfer ports. Finish or close it in GarlicTransfer, then try again.".into());
    }
    Ok(())
}

/// Ask the network for the console once. Its firmware is used when it answers.
fn firmware(engine: &Engine, console: &str, work: &Path, port: u16, ctl: &Control) -> Option<String> {
    let mut routes = vec![serde_json::json!({"bind": "", "target": "255.255.255.255"})];
    // Connecting a UDP socket sends nothing; it only shows the address in use.
    if let Ok(probe) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        && probe.connect("192.0.2.1:9").is_ok()
        && let Ok(std::net::SocketAddr::V4(at)) = probe.local_addr()
    {
        let [a, b, c, _] = at.ip().octets();
        routes.push(serde_json::json!({"bind": at.ip().to_string(), "target": format!("{a}.{b}.{c}.255")}));
    }
    let mut command = engine.python("poc.dt_discovery", work);
    command.args(["--routes", &serde_json::Value::from(routes).to_string(), "--port", &port.to_string()]);
    let out = finish(command, Duration::from_secs(10), ctl).ok()?;
    let doc: serde_json::Value = serde_json::from_str(out.lines().last()?).ok()?;
    doc["consoles"]
        .as_array()?
        .iter()
        .find(|c| c["hostId"].as_str().is_some_and(|h| h.eq_ignore_ascii_case(console)))
        .and_then(|c| c["firmware"].as_str())
        .filter(|f| version(f))
        .map(str::to_owned)
}
fn version(f: &str) -> bool {
    f.len() == 8 && f.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The firmware in the newest pairing name for this console (`ID-VERSION`).
fn paired_firmware(console: &str) -> Option<String> {
    fs::read_dir(super::client::folder()?.join("pairings"))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (id, v) = name.split_once('-')?;
            (id.eq_ignore_ascii_case(console) && version(v)).then_some((e.metadata().ok()?.modified().ok()?, v.to_owned()))
        })
        .max()
        .map(|(_, v)| v)
}

/// The engine must offer exactly the library's files, for this user, byte for byte.
fn check_selection(manifest: &Path, folder: &Path, user: &str, edited: &BTreeSet<String>) -> Res<usize> {
    let doc: BTreeMap<String, serde_json::Value> = fs::read(manifest)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("The prepared upload could not be read.")?;
    let library = crate::return_check::fingerprints(folder)?;
    let rows = doc.values().next().filter(|_| doc.len() == 1).and_then(|e| e["files"].as_array());
    let rows = rows.ok_or("The prepared upload holds something other than GTA VI saves.")?;
    let mut offered = BTreeSet::new();
    for row in rows {
        let name = row["file"].as_str().unwrap_or_default();
        let same = library.get(name).is_some_and(|(size, hash)| {
            row["size"].as_u64() == Some(*size)
                && row["sha256"].as_str().is_some_and(|h| h.eq_ignore_ascii_case(&hash.iter().map(|b| format!("{b:02x}")).collect::<String>()))
        });
        let path = format!("/user/home/{user}/savedata_prospero/{TITLE}/{name}");
        if !same || row["path"].as_str() != Some(&path) || !offered.insert(name.to_owned()) {
            return Err("The prepared upload doesn't match your saves. Nothing was sent.".into());
        }
    }
    if offered.len() != library.len() || !edited.is_subset(&offered) {
        return Err("The prepared upload is missing a save. Nothing was sent.".into());
    }
    Ok(offered.len())
}

/// Remove working folders left behind when VIce was closed during a transfer. The
/// transfer ports are free at this point, so no engine is using them.
fn sweep(temp: &Path) {
    for entry in fs::read_dir(temp).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_str().and_then(|n| n.strip_prefix("vice-upload-")).is_some_and(|n| n.len() == 6);
        let old = entry.metadata().is_ok_and(|m| m.is_dir() && m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(600)));
        if ours && old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub(super) struct Upload {
    pub engine: Engine,
    pub library: PathBuf,
    /// Protected images that must reach the console.
    pub edited: BTreeSet<String>,
    pub ports: Ports,
    /// Look for the console on the network first.
    pub find: bool,
}

/// Keeps Windows from going to sleep while a transfer waits for the PS5 to restart.
/// The request belongs to this thread and ends with it.
struct Awake;
impl Awake {
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_REQUIRED: u32 = 1;
    fn set(flags: u32) -> u32 {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetThreadExecutionState(flags: u32) -> u32;
            }
            // SAFETY: takes and returns plain flags; no pointers.
            return unsafe { SetThreadExecutionState(flags) };
        }
        #[cfg(not(windows))]
        flags
    }
    fn hold() -> Self {
        Self::set(Self::CONTINUOUS | Self::SYSTEM_REQUIRED);
        Self
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        Self::set(Self::CONTINUOUS);
    }
}

/// Offer the library's GTA VI saves to the PS5 and wait until it has taken them.
/// `on` receives progress; the first call means the PS5 can start.
pub(super) fn upload(job: &Upload, keys: Arc<dyn Keys>, ctl: &Control, on: &dyn Fn(Progress)) -> Res<()> {
    let (folder, account) = super::library::title_folder(&job.library)?;
    let to = profile(&job.library, &account)?;
    ports_free(job.ports)?;
    let _awake = Awake::hold();
    if job.find {
        sweep(&std::env::temp_dir());
    }
    // Declared first so it is removed last, after the engine let go of its files.
    let stage = tempfile::Builder::new().prefix("vice-upload-").tempdir().map_err(|e| e.to_string())?;
    let at = |name: &str| stage.path().join(name);

    ctl.say("Preparing the transfer…");
    fs::write(at("selection.json"), serde_json::json!([format!("{account}/{TITLE}")]).to_string()).map_err(|e| e.to_string())?;
    let mut command = job.engine.python("poc.dt_metadata", stage.path());
    command
        .arg("--output").arg(at("metadata.db"))
        .args(["--user-id", &to.user, "--user-name", &to.name])
        .arg("--assets").arg(job.library.join("Saves"))
        .arg("--manifest-output").arg(at("manifest.json"))
        .arg("--console-manifest").arg(&to.manifest)
        .arg("--registry-output").arg(at("registry.json"))
        .arg("--payload-output").arg(at("assets"))
        .arg("--storage-root").arg(&job.library)
        .arg("--storage-selection").arg(at("selection.json"));
    finish(command, Duration::from_secs(180), ctl)?;
    let count = check_selection(&at("manifest.json"), &folder, &to.user, &job.edited)?;
    ctl.say(format!("{count} files checked against your library."));

    let seen = job.find.then(|| firmware(&job.engine, &to.console, stage.path(), job.ports.discovery, ctl)).flatten();
    if job.find {
        ctl.say(if seen.is_some() { "Your PS5 is on the network." } else { "Your PS5 didn't answer yet. Make sure it's on and on the same network as this PC." });
    }
    let relay = Relay::start(keys, ctl)?;
    let mut command = job.engine.python("poc.dt_source", stage.path());
    command
        .stdin(Stdio::piped())
        .env("DT_METADATA", at("metadata.db"))
        .env("DT_ASSETS", at("assets"))
        .env("DT_MANIFEST", at("manifest.json"))
        .env("DT_USER_REGISTRY", at("registry.json"))
        .env("DT_UPLOAD_KIND", "save")
        .env("DT_LOG", at("engine.log"))
        // Given only so the engine refuses any console but this one; it is deleted
        // with the folder and never stored as a pairing.
        .env("DT_PAIRING_PREFIX", at("approval.bin"))
        .env("DT_EXPECTED_HOST_ID", &to.console)
        .env("DT_EXIT_ON_EOF", "1")
        .env("DT_AUTO_POWER", "1")
        .env("DT_HOST_NAME", HOST_NAME)
        .env("DT_PORT", job.ports.command.to_string())
        .env("DT_DATA_PORT", job.ports.data.to_string())
        .env("DT_DISCOVERY_PORT", job.ports.discovery.to_string())
        .env("DT_ORACLE_HOST", "127.0.0.1")
        .env("DT_ORACLE_PORT", relay.port.to_string());
    for name in ["DT_ADVERTISE", "DT_SYSTEM_VERSION"] {
        command.env_remove(name);
    }
    if let Some(v) = seen.or_else(|| paired_firmware(&to.console)) {
        command.env("DT_SYSTEM_VERSION", v);
    }
    ports_free(job.ports)?;
    let mut run = Running(command.spawn().map_err(|e| format!("GarlicTransfer's engine could not start: {e}"))?);
    let (tx, rx) = mpsc::channel();
    let streams: [Box<dyn Read + Send>; 2] = [Box::new(run.0.stdout.take().unwrap()), Box::new(run.0.stderr.take().unwrap())];
    for stream in streams {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let mut log = LogReader::default();
    let mut last = String::new();
    let mut heard = Instant::now();
    loop {
        ctl.check()?;
        let line = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => unprompted(&line).to_owned(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let quiet = heard.elapsed();
                if log.progress.finished && quiet > Duration::from_secs(10) {
                    return Ok(());
                }
                if log.progress.connected && quiet > Duration::from_secs(15 * 60) {
                    return Err("The PS5 went quiet for 15 minutes. Check its screen, then try again.".into());
                }
                continue;
            }
            Err(_) if log.progress.finished => return Ok(()),
            Err(_) => return Err(format!("GarlicTransfer's engine stopped: {}", last_words(&last))),
        };
        heard = Instant::now();
        let before = log.progress.clone();
        log.line(&line);
        if log.progress != before || line.starts_with("[tcp] source listening") {
            on(log.progress.clone());
        }
        if log.progress.finished {
            // The PS5 has everything; it says goodbye with one more command.
            if line.starts_with("[cmd] response complete cmd=0x94") {
                return Ok(());
            }
        } else if line.starts_with("[cmd] session ended:") {
            return Err(relay.failure().map_or_else(
                || "The PS5 ended the transfer before taking the saves. Start Data Transfer on it again.".to_string(),
                |e| format!("The transfer keys could not be fetched: {e}"),
            ));
        } else if line.contains(" noent") {
            return Err("The PS5 asked for a file that wasn't prepared. Nothing was replaced; try again.".into());
        }
        if !line.trim().is_empty() {
            last = line;
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn a_transfer_keeps_the_pc_awake_and_lets_go() {
    // Setting a state returns the one before it.
    let awake = Awake::CONTINUOUS | Awake::SYSTEM_REQUIRED;
    Awake::set(Awake::CONTINUOUS);
    let held = Awake::hold();
    assert_eq!(Awake::set(awake), awake);
    drop(held);
    assert_eq!(Awake::set(Awake::CONTINUOUS), Awake::CONTINUOUS);
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACCOUNT: &str = "0011223344556677";
    const CONSOLE: &str = "a1b2c3d4e5f6";

    /// Plays the console over loopback: finds the source, approves, "restarts",
    /// reads every file and says goodbye. Prints what it received.
    const CONSOLE_SIDE: &str = r#"
import hashlib,json,socket,struct,sys,time
from poc.dt_psk_client import recv_exact,recv_record,send_record
port,data,disc,console,mode=int(sys.argv[1]),int(sys.argv[2]),int(sys.argv[3]),sys.argv[4],sys.argv[5]
def session(p):
    s=socket.create_connection(("127.0.0.1",p),timeout=20); c=bytes(range(16)); s.sendall(c+bytes(48))
    v=recv_exact(s,64)[:16]; k=hashlib.sha256(c+v).digest()+hashlib.sha256(v+c).digest()[:8]
    send_record(s,k[:16],k[32:36],0,b""); return s,k,[1,0]
def ask(x,cmd,body=b""):
    s,k,n=x; send_record(s,k[:16],k[32:36],n[0],struct.pack("<BBHIQ",cmd,1,0x140,0,len(body))); n[0]+=1
    if body: send_record(s,k[:16],k[32:36],n[0],body); n[0]+=1
def take(x):
    s,k,n=x; r=recv_record(s,k[16:32],k[36:40],n[1]); n[1]+=1; return r
u=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); u.settimeout(1)
for _ in range(20):
    u.sendto(b"SRCH * HTTP/1.1\n",("127.0.0.1",disc))
    try: reply=u.recv(4096); break
    except OSError: time.sleep(.2)
name=[l for l in reply.split(b"\n") if l.startswith(b"host-name:")][0][10:].decode()
power=bytearray(88); power[32:38]=bytes.fromhex(console); struct.pack_into("<I",power,44,2)
a=session(port); ask(a,0x91,bytes(power))
try:
    take(a); take(a); take(a)
except Exception: print(json.dumps({"refused":True})); sys.exit()
ask(a,0xB0); take(a); a[0].close()
if mode=="leave": sys.exit()
b=session(port); ask(b,0x93,bytes(power)); take(b); take(b)
d=session(data); q=bytearray(96); struct.pack_into("<I",q,0,1); ask(d,0xB2,bytes(q))
size=struct.unpack("<BBHIQ",take(d))[4]; db=b""
while len(db)<size: db+=take(d)
struct.pack_into("<II",q,0,2,0x10000); ask(d,0xB2,bytes(q)); take(d); files={}
while True:
    h=take(d); total=struct.unpack_from("<Q",h,0x20)[0]
    if h[274]: break
    path=h[276:].split(b"\0")[0].decode(); got=b""
    while len(got)<total: got+=take(d)
    files[path]=hashlib.sha256(got).hexdigest()
ask(b,0xB3); take(b); ask(b,0x94); take(b)
print(json.dumps({"name":name,"db":db[:6].decode(),"files":files}))
"#;

    struct Fixed(Mutex<usize>, bool);
    impl Keys for Fixed {
        fn derive(&self, client: &[u8; 16], server: &[u8; 16], _: &Control) -> Res<[u8; 40]> {
            *self.0.lock().unwrap() += 1;
            if self.1 {
                return Err("daily limit reached".into());
            }
            let mut out = [0; 40];
            out[..32].copy_from_slice(&Sha256::digest([&client[..], &server[..]].concat()));
            out[32..].copy_from_slice(&Sha256::digest([&server[..], &client[..]].concat())[..8]);
            Ok(out)
        }
    }

    fn library(dir: &Path) -> (PathBuf, PathBuf) {
        let lib = dir.join("lib");
        let folder = lib.join("Saves").join(ACCOUNT).join(TITLE);
        fs::create_dir_all(&folder).unwrap();
        for (i, n) in ["SAVEDATASARC0012", "SAVEDATASARC0014", "SAVEDATAPlayer", "SAVEDATASettingsProfileSettings", "sce_sdmemory"].iter().enumerate() {
            // The first image is larger than one transfer chunk.
            let size = if i == 0 { (2 << 20) + 4097 } else { 5000 + i };
            let mut data: Vec<u8> = (0..size).map(|b| (b as u8).wrapping_mul(29).wrapping_add(i as u8)).collect();
            data[..4].copy_from_slice(b"\x01PFS");
            fs::write(folder.join(format!("sdimg_{n}")), data).unwrap();
        }
        let meta = lib.join("Transfer-Metadata").join(CONSOLE.to_uppercase());
        fs::create_dir_all(&meta).unwrap();
        let account = u64::from_str_radix(ACCOUNT, 16).unwrap().to_string();
        fs::write(meta.join("manifest.json"), serde_json::json!({
            "format": "garlic-console-manifest", "version": 1, "consoleId": CONSOLE.to_uppercase(),
            "deviceInfo": [{"bd_drive": 1, "platform": "PS5", "device_id": "00".repeat(16), "network_type": 1, "direct_access": 0, "device_model": 1, "product_sub_code": 1}],
            "users": {"1a2b3c4d": {"userId": "1a2b3c4d", "accountId": ACCOUNT, "registry": {"0x8c0": "010203"}, "userInfo": {
                "user_id": 0x1a2b3c4d, "user_name": "tester", "trophy_sync": 0, "account_id": account, "login_id": "x", "online_id": "tester",
                "avatar": "", "npenv": "np", "online_user": 1, "target_owner": 1, "target_user_id": 0, "uuid": ACCOUNT}}}
        }).to_string()).unwrap();
        (lib, folder)
    }

    fn engine() -> Engine {
        let client = std::env::var_os("VICE_GARLIC_CLIENT").expect("VICE_GARLIC_CLIENT");
        Engine::beside(Path::new(&client)).expect("a complete engine")
    }

    fn free_ports() -> Ports {
        let taken: Vec<_> = (0..3).map(|_| TcpListener::bind(("127.0.0.1", 0)).unwrap()).collect();
        let p: Vec<u16> = taken.iter().map(|l| l.local_addr().unwrap().port()).collect();
        Ports { command: p[0], data: p[1], discovery: p[2] }
    }

    /// One whole transfer: returns VIce's result, its progress, and the console's report.
    fn play(console: &str, mode: &str, refuse: bool) -> (Res<()>, Vec<Progress>, serde_json::Value, usize, PathBuf, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let (lib, folder) = library(dir.path());
        let engine = engine();
        let ports = free_ports();
        let (tx, rx) = mpsc::channel();
        let ctl = Control::new(Arc::new(AtomicBool::new(false)), tx);
        let keys = Arc::new(Fixed(Mutex::new(0), refuse));
        let steps = Mutex::new(Vec::new());
        let job = Upload { engine: engine.clone(), library: lib, edited: ["sdimg_SAVEDATASARC0012".to_string()].into(), ports, find: false };
        let side = Mutex::new(None);
        let result = upload(&job, keys.clone(), &ctl, &|p| {
            if steps.lock().unwrap().is_empty() {
                let mut c = Command::new(engine.resources.join("python/python.exe"));
                c.env("PYTHONPATH", &engine.resources).env("PYTHONDONTWRITEBYTECODE", "1").stdout(Stdio::piped());
                c.args(["-c", CONSOLE_SIDE]).args([ports.command, ports.data, ports.discovery].map(|p| p.to_string())).args([console, mode]);
                *side.lock().unwrap() = Some(c.spawn().unwrap());
            }
            steps.lock().unwrap().push(p);
        });
        drop(rx);
        let out = side.into_inner().unwrap().unwrap_or_else(|| panic!("never offered: {result:?}")).wait_with_output().unwrap();
        let report = serde_json::from_slice(&out.stdout).unwrap_or_default();
        let used = *keys.0.lock().unwrap();
        assert!(ports_free(ports).is_ok(), "the engine must let go of its ports");
        (result, steps.into_inner().unwrap(), report, used, folder, dir)
    }

    #[test]
    #[ignore = "needs an installed GarlicTransfer (VICE_GARLIC_CLIENT); loopback only"]
    fn real_engine_delivers_every_file_to_a_pretend_console() {
        assert!(engine().tested, "engine version");
        let before = fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("vice-upload-")).count();
        let (result, steps, report, used, folder, _dir) = play(CONSOLE, "all", false);
        result.unwrap();
        assert_eq!((report["name"].as_str(), report["db"].as_str()), (Some(HOST_NAME), Some("SQLite")));
        let library = crate::return_check::fingerprints(&folder).unwrap();
        let files = report["files"].as_object().unwrap();
        assert_eq!(files.len(), library.len());
        for (name, (_, hash)) in &library {
            let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(files[&format!("/user/home/1a2b3c4d/savedata_prospero/{TITLE}/{name}")], hex, "{name}");
        }
        assert_eq!(used, 3);
        assert!(!steps[0].connected && steps.last().unwrap().finished && steps.last().unwrap().files.len() == library.len());
        let after = fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("vice-upload-")).count();
        assert_eq!(after, before, "the working folder is removed");
    }

    #[test]
    #[ignore = "needs an installed GarlicTransfer (VICE_GARLIC_CLIENT); loopback only"]
    fn real_engine_refuses_another_console_and_reports_missing_keys() {
        let (result, _, report, ..) = play("ffffffffffff", "all", false);
        assert!(result.unwrap_err().contains("ended the transfer"));
        assert_eq!(report["refused"], true);
        let (result, ..) = play(CONSOLE, "all", true);
        assert!(result.unwrap_err().contains("daily limit reached"));
    }

    #[test]
    #[ignore = "needs an installed GarlicTransfer (VICE_GARLIC_CLIENT); loopback only"]
    fn stopping_ends_the_engine_and_frees_the_ports() {
        let dir = tempfile::tempdir().unwrap();
        let (lib, _) = library(dir.path());
        let ports = free_ports();
        let (tx, _rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let ctl = Control::new(stop.clone(), tx);
        let job = Upload { engine: engine(), library: lib, edited: BTreeSet::new(), ports, find: false };
        let result = upload(&job, Arc::new(Fixed(Mutex::new(0), false)), &ctl, &|_| {
            assert!(ports_free(ports).is_err(), "a second transfer must not start");
            stop.store(true, Ordering::Relaxed);
        });
        let e = result.unwrap_err();
        assert!(e.contains("Stopped"), "{e}");
        assert!(ports_free(ports).is_ok());
    }

    #[test]
    fn a_changed_missing_or_foreign_file_is_never_offered() {
        let dir = tempfile::tempdir().unwrap();
        let (_, folder) = library(dir.path());
        let manifest = dir.path().join("m.json");
        let library = crate::return_check::fingerprints(&folder).unwrap();
        let rows: Vec<_> = library.iter().map(|(n, (s, h))| serde_json::json!({
            "file": n, "size": s, "sha256": h.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "path": format!("/user/home/1a2b3c4d/savedata_prospero/{TITLE}/{n}")})).collect();
        let check = |rows: Vec<serde_json::Value>, user: &str, edited: &str| {
            fs::write(&manifest, serde_json::json!({"65536": {"files": rows}}).to_string()).unwrap();
            check_selection(&manifest, &folder, user, &[edited.to_string()].into())
        };
        let edited = "sdimg_SAVEDATASARC0012";
        assert_eq!(check(rows.clone(), "1a2b3c4d", edited).unwrap(), 5);
        assert!(check(rows.clone(), "ffffffff", edited).is_err(), "another user's folder");
        assert!(check(rows[1..].to_vec(), "1a2b3c4d", edited).is_err(), "a missing file");
        assert!(check(rows.clone(), "1a2b3c4d", "sdimg_SAVEDATASARC0099").is_err(), "the edit itself");
        let mut changed = rows.clone();
        changed[0]["sha256"] = "00".repeat(32).into();
        assert!(check(changed, "1a2b3c4d", edited).is_err(), "changed bytes");
        let mut twice = rows;
        twice[1] = twice[0].clone();
        assert!(check(twice, "1a2b3c4d", edited).is_err(), "a duplicate");
    }

    #[test]
    fn the_receiving_console_must_be_unambiguous() {
        let dir = tempfile::tempdir().unwrap();
        let (lib, _) = library(dir.path());
        let p = profile(&lib, ACCOUNT).unwrap();
        assert_eq!((p.console.as_str(), p.user.as_str()), (CONSOLE, "1a2b3c4d"));
        assert!(profile(&lib, "ffffffffffffffff").is_err());
        let second = lib.join("Transfer-Metadata/other");
        fs::create_dir_all(&second).unwrap();
        fs::copy(lib.join("Transfer-Metadata").join(CONSOLE.to_uppercase()).join("manifest.json"), second.join("manifest.json")).unwrap();
        assert!(profile(&lib, ACCOUNT).unwrap_err().contains("several"));
    }

    #[test]
    fn engine_errors_are_short_and_hide_their_traceback() {
        assert_eq!(last_words("Traceback\n  File \"C:\\x\\y.py\"\nValueError: The save is empty.\n\n"), "The save is empty.");
        assert_eq!(last_words(""), "no reason given");
    }
}
