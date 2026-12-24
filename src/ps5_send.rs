//! Send several edited story slots to the PS5: back up the GarlicTransfer library,
//! encrypt each slot with GarlicSaves (one documented job per slot), merge the
//! results into a complete copy of the original set, copy it into the library and
//! guide the console transfer, which GarlicTransfer performs.
//! Nothing is sent or replaced until the user confirms. A failed slot never
//! produces an upload set; finished slots are kept and reused on retry.
use super::{CYAN, Editing, MUTED, PINK, client, folders::*, garlic_status::StatusConsole, library, link};
use crate::{package::Package, return_check::slot_image, studio_ui, upload_zip::Built};
use eframe::egui::{self, RichText, Ui};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    time::{Duration, Instant},
};

type Res<T> = Result<T, String>;
const MEMBERS: [&str; 6] = [
    "",
    "chives.dat",
    "chives.json",
    "sce_sys/icon0.png",
    "sce_sys/keystone",
    "sce_sys/param.sfo",
];
const MEMBER_LIMIT: u64 = 32 << 20;
pub(super) const STAGES: [&str; 4] = ["Back up", "Encrypt", "Prepare", "Transfer"];

// ---------------------------------------------------------------- slot set

/// One story slot in an edited complete set.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SlotRow {
    pub slot: String,
    pub mission: String,
    pub when: String,
    pub kind: &'static str,
    /// Story slots can be sent together. The autosave keeps its own guided return.
    pub batch: bool,
    /// Differs from the decrypted original VIce kept, when one is known.
    pub changed: Option<bool>,
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) fn file_hash(path: &Path) -> Res<[u8; 32]> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 512 << 20 {
        return Err("This save set is unexpectedly large.".into());
    }
    let mut h = Sha256::new();
    std::io::copy(&mut file, &mut h).map_err(|e| e.to_string())?;
    Ok(h.finalize().into())
}

fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_member(zip: &mut zip::ZipArchive<File>, name: &str) -> Res<Vec<u8>> {
    let mut member = zip
        .by_name(name)
        .map_err(|_| format!("The set is missing {name}."))?;
    if !member.is_file() || member.size() == 0 || member.size() > MEMBER_LIMIT {
        return Err(format!("{name} is empty or too large."));
    }
    let size = member.size();
    let mut buf = Vec::with_capacity(size as usize);
    member
        .by_ref()
        .take(size + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 != size {
        return Err(format!("{name} is incomplete."));
    }
    Ok(buf)
}

/// The standard one-slot workspace for `slot`, cut from a complete decrypted set,
/// and the console account its metadata names. Refuses anything but the six
/// expected files, other titles and mismatched metadata.
pub(super) fn slot_workspace(set: &Path, slot: &str) -> Res<(Vec<u8>, String)> {
    let image = slot_image(slot)?;
    if !slot.starts_with("SARC") {
        return Err("Only story slots can be sent together.".into());
    }
    let mut zip = zip::ZipArchive::new(File::open(set).map_err(|e| e.to_string())?)
        .map_err(|_| "Choose a readable save-set ZIP.")?;
    let nested = zip.file_names().any(|n| n == format!("{image}/{slot}"));
    let prefix = if nested { format!("{image}/") } else { String::new() };
    let extra = zip
        .file_names()
        .filter(|n| n.starts_with(&prefix) && !n.ends_with('/'))
        .filter(|n| {
            let rest = &n[prefix.len()..];
            !MEMBERS.iter().any(|m| rest == if m.is_empty() { slot } else { m })
        })
        .count();
    if extra != 0 {
        return Err(format!("{slot} has unexpected files in this set."));
    }
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for part in MEMBERS {
        let name = if part.is_empty() { slot } else { part };
        let data = read_member(&mut zip, &format!("{prefix}{name}"))?;
        out.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(|e| e.to_string())?;
        out.write_all(&data).map_err(|e| e.to_string())?;
    }
    let flat = out.finish().map_err(|e| e.to_string())?.into_inner();
    // The same checks the single-slot encryption uses, then VIce's own reader.
    let flat = super::guided::direct::workspace(&flat, slot)?;
    let temp = tempfile::Builder::new()
        .suffix(".zip")
        .tempfile()
        .map_err(|e| e.to_string())?;
    fs::write(temp.path(), &flat).map_err(|e| e.to_string())?;
    let (found, account) = Package::open(temp.path())?.return_identity()?;
    if found != slot {
        return Err(format!("{slot} metadata names another slot."));
    }
    Ok((flat, account))
}

/// Story slots of an edited complete set, with mission names and save times.
pub(super) fn read_set(set: &Path, reference: Option<&Path>) -> Res<Vec<SlotRow>> {
    let package = Package::open(set)?;
    let original = reference.and_then(|r| Package::open(r).ok());
    let mut rows = Vec::new();
    for (index, info) in package.slots.iter().enumerate() {
        let batch = info.name.starts_with("SARC");
        let when = info
            .timestamp
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|t| t.with_timezone(&chrono::Local).format("%b %d, %Y  %H:%M").to_string())
            .unwrap_or_default();
        let changed = original.as_ref().and_then(|o| {
            let i = o.slots.iter().position(|s| s.name == info.name)?;
            Some(o.read_slot(i).ok()? != package.read_slot(index).ok()?)
        });
        rows.push(SlotRow {
            slot: info.name.clone(),
            mission: info.mission.clone().unwrap_or_else(|| "Story save".into()),
            when,
            kind: if batch { "Manual save" } else { "Autosave" },
            batch,
            changed,
        });
    }
    if !rows.iter().any(|r| r.batch) {
        return Err("This set has no story slots.".into());
    }
    Ok(rows)
}

/// The newest decrypted original VIce saved, when it covers the same slots.
pub(super) fn reference_for(originals: &Path, set: &Path) -> Option<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(originals)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("GTA-VI-decrypted-") && n.ends_with(".zip"))
                && p.as_path() != set
        })
        .collect();
    found.sort();
    found.pop()
}

// ---------------------------------------------------------------- jobs

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum State {
    Active,
    Done,
    Failed,
}

pub(super) enum Note {
    Stage(usize, State),
    Line(String),
    Queue(Option<(u64, u64)>),
    Url(String),
    Connected(super::guided::direct::Access),
    Prepared(Box<Prepared>),
    /// Every selected slot is already in the library from an earlier send.
    InPlace,
    /// Progress of VIce's own transfer. The first one means the PS5 can start.
    Link(client::Progress),
    /// The PS5 has taken everything.
    Sent,
    Decrypted(PathBuf),
    Failed(String),
}

pub(super) struct Control {
    stop: Arc<AtomicBool>,
    tx: Sender<Note>,
    /// Seconds per wait unit. Tests shrink it.
    pace: Duration,
}

impl Control {
    pub(super) fn new(stop: Arc<AtomicBool>, tx: Sender<Note>) -> Self {
        Self { stop, tx, pace: Duration::from_secs(1) }
    }
    /// The same messages and pace under another stop flag.
    pub(super) fn with_stop(&self, stop: Arc<AtomicBool>) -> Self {
        Self { stop, tx: self.tx.clone(), pace: self.pace }
    }
    pub(super) fn say(&self, line: impl Into<String>) {
        let _ = self.tx.send(Note::Line(line.into()));
    }
    fn stage(&self, n: usize, state: State) {
        let _ = self.tx.send(Note::Stage(n, state));
    }
    fn queue(&self, q: Option<(u64, u64)>) {
        let _ = self.tx.send(Note::Queue(q));
    }
    pub(super) fn check(&self) -> Res<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("Stopped. GarlicSaves cannot cancel a job it already has, so VIce will pick that one up again next time.".into());
        }
        Ok(())
    }
    pub(super) fn wait(&self, units: u64) -> Res<()> {
        let end = Instant::now() + self.pace * units as u32;
        while Instant::now() < end {
            self.check()?;
            std::thread::sleep((self.pace / 4).min(Duration::from_millis(250)).max(Duration::from_millis(1)));
        }
        self.check()
    }
}

/// The remote encryption service. Production uses GarlicSaves; tests use a fake.
pub(super) trait Remote: Send + Sync {
    fn encrypt(&self, slot: &str, workspace: &[u8], account: &str, ctl: &Control) -> Res<Vec<u8>>;
    fn decrypt(&self, image: &str, data: &[u8], ctl: &Control) -> Res<Vec<u8>>;
}

/// Temporary service failures worth asking again for a read-only request.
pub(super) fn retryable(code: u32) -> bool {
    matches!(code, 408 | 425 | 429 | 500 | 502 | 503 | 504 | 520..=524)
}

/// Wait units before retry `attempt` (0-based): 5, 10, 20, 30, 30, …
pub(super) fn backoff(code: u32, attempt: u32) -> u64 {
    let base = if code == 429 { 15 } else { 5 };
    (base << attempt.min(3)).min(30).max(base)
}

/// Jobs GarlicSaves accepted but VIce has not collected yet. The service has no
/// cancel call, so a stopped or interrupted job is resumed instead of sent twice.
/// The file keeps job numbers only; read tokens stay in memory.
struct Journal(PathBuf);
const JOB_LIFE: i64 = 24 * 60 * 60;
static JOURNAL: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());

impl Journal {
    fn read(&self) -> BTreeMap<String, (String, i64)> {
        let now = chrono::Utc::now().timestamp();
        fs::read(&self.0)
            .ok()
            .filter(|b| b.len() < 1 << 20)
            .and_then(|b| serde_json::from_slice::<BTreeMap<String, (String, i64)>>(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, (id, at))| super::guided::direct::slug(id) && (0..JOB_LIFE).contains(&(now - at)))
            .collect()
    }
    fn write(&self, jobs: &BTreeMap<String, (String, i64)>) -> Res<()> {
        if jobs.is_empty() {
            return match fs::remove_file(&self.0) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let dir = self.0.parent().ok_or("Missing saves folder.")?;
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        temp.write_all(&serde_json::to_vec(jobs).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        temp.persist(&self.0).map_err(|e| e.error.to_string())?;
        Ok(())
    }
    fn find(&self, key: &str) -> Option<(String, String)> {
        let tokens = JOURNAL.lock().ok()?;
        let id = self.read().remove(key)?.0;
        let token = tokens.get(&id).cloned().unwrap_or_default();
        Some((id, token))
    }
    fn add(&self, key: &str, id: &str, token: &str) -> Res<()> {
        let mut tokens = JOURNAL.lock().map_err(|_| "Job list unavailable.")?;
        tokens.insert(id.into(), token.into());
        let mut jobs = self.read();
        jobs.insert(key.into(), (id.into(), chrono::Utc::now().timestamp()));
        self.write(&jobs)
    }
    fn done(&self, key: &str) {
        let Ok(mut tokens) = JOURNAL.lock() else { return };
        let mut jobs = self.read();
        if let Some((id, _)) = jobs.remove(key) {
            tokens.remove(&id);
        }
        let _ = self.write(&jobs);
    }
}

/// path, read token, POST body, size limit -> HTTP status and body.
type Transport = Box<dyn Fn(&str, &str, Option<(&str, &[u8])>, usize) -> Res<(u32, Vec<u8>)> + Send + Sync>;

pub(super) struct Garlic {
    send: Transport,
    journal: Journal,
}

/// A refused read. `gone` means the job no longer exists on the service.
struct Refused {
    gone: bool,
    text: String,
}
impl From<String> for Refused {
    fn from(text: String) -> Self {
        Self { gone: false, text }
    }
}

impl Garlic {
    pub(super) fn new(access: Arc<super::guided::direct::Access>, root: &Path) -> Self {
        Self {
            send: Box::new(move |path, token, data, max| {
                super::guided::direct::request(path, Some((&access, token)), data, max)
            }),
            journal: Journal(root.join(ENCRYPTED).join("pending-jobs.json")),
        }
    }

    /// A read-only request, retried through temporary failures until `deadline`.
    fn get(&self, path: &str, token: &str, max: usize, ctl: &Control, deadline: Instant) -> Result<Vec<u8>, Refused> {
        let mut attempt = 0;
        loop {
            ctl.check()?;
            match (self.send)(path, token, None, max) {
                Ok((200, body)) => return Ok(body),
                Ok((code, _)) if retryable(code) && Instant::now() < deadline => {
                    let wait = backoff(code, attempt);
                    ctl.say(format!("GarlicSaves is busy (HTTP {code}). Trying again in {wait} s."));
                    ctl.wait(wait)?;
                }
                Ok((code, _)) => {
                    return Err(Refused { gone: matches!(code, 404 | 410), text: super::guided::direct::http(code) });
                }
                Err(_) if Instant::now() < deadline && attempt < 12 => {
                    let wait = backoff(502, attempt);
                    ctl.say(format!("No answer from GarlicSaves. Trying again in {wait} s."));
                    ctl.wait(wait)?;
                }
                Err(e) => return Err(e.into()),
            }
            attempt += 1;
        }
    }

    /// Submit once. Only a refusal before acceptance (429) is retried, so a lost
    /// answer can never start the same slot twice.
    fn submit(&self, kind: &str, body: &[u8], ctl: &Control) -> Res<(String, String)> {
        use super::guided::direct::{http, parse, slug};
        for attempt in 0..6 {
            ctl.check()?;
            let (code, bytes) = (self.send)("/api/v1/jobs", "", Some((kind, body)), 65536)
                .map_err(|_| "GarlicSaves did not confirm the job. It may still run: check your jobs on GarlicSaves before sending again.".to_string())?;
            match code {
                201 | 200 => {
                    let v = parse(&bytes)?;
                    let id = v["job_id"].as_str().filter(|s| slug(s)).ok_or("Unexpected response from GarlicSaves.")?;
                    let token = v["job_token"].as_str().unwrap_or("");
                    if !token.is_empty() && !super::guided::direct::safe(token) {
                        return Err("Unexpected response from GarlicSaves.".into());
                    }
                    return Ok((id.to_owned(), token.to_owned()));
                }
                429 => {
                    let wait = backoff(429, attempt);
                    ctl.say(format!("GarlicSaves is at its job limit. Trying again in {wait} s."));
                    ctl.wait(wait)?;
                }
                c if retryable(c) => {
                    return Err(format!("GarlicSaves answered HTTP {c} while accepting the job. It may still run: check your jobs on GarlicSaves before sending again."));
                }
                c => return Err(http(c)),
            }
        }
        Err("GarlicSaves stayed at its job limit. Try again in a few minutes.".into())
    }

    /// Collect the job for `key`, resuming one accepted earlier when there is one.
    fn run(&self, label: &str, key: &str, kind: &str, body: &[u8], ctl: &Control) -> Res<Vec<u8>> {
        if let Some((id, token)) = self.journal.find(key) {
            ctl.say(format!("{label}: picking up the job sent earlier."));
            match self.collect(label, &id, &token, ctl) {
                Ok(bytes) => {
                    self.journal.done(key);
                    return Ok(bytes);
                }
                Err(e) if e.gone => {
                    self.journal.done(key);
                    ctl.say(format!("{label}: the earlier job has expired. Sending it again."));
                }
                Err(e) => return Err(e.text),
            }
        }
        let (id, token) = self.submit(kind, body, ctl)?;
        if let Err(e) = self.journal.add(key, &id, &token) {
            ctl.say(format!("Could not note the job for later: {e}"));
        }
        ctl.say(format!("{label}: job accepted."));
        let result = self.collect(label, &id, &token, ctl);
        if result.is_ok() || result.as_ref().is_err_and(|e| e.gone) {
            self.journal.done(key);
        }
        result.map_err(|e| e.text)
    }

    fn collect(&self, label: &str, id: &str, token: &str, ctl: &Control) -> Result<Vec<u8>, Refused> {
        use super::guided::direct::parse;
        let path = format!("/api/v1/jobs/{id}");
        let deadline = Instant::now() + Duration::from_secs(60 * 60);
        let mut last = None;
        let mut working = false;
        while Instant::now() < deadline {
            let state = parse(&self.get(&path, token, 1 << 20, ctl, deadline)?)?;
            match state["status"].as_str() {
                Some("queued") => {
                    let q = state["queue_position"].as_u64().zip(state["queue_total"].as_u64()).filter(|(n, t)| *n > 0 && t >= n);
                    if q != last {
                        ctl.queue(q);
                        if let Some((n, t)) = q {
                            ctl.say(format!("{label}: in queue, {n} of {t}."));
                        }
                        last = q;
                    }
                    ctl.wait(10)?;
                }
                Some("running") => {
                    ctl.queue(None);
                    last = None;
                    if !std::mem::replace(&mut working, true) {
                        ctl.say(format!("{label}: working…"));
                    }
                    ctl.wait(3)?;
                }
                Some("done") => {
                    ctl.queue(None);
                    return self.get(&format!("{path}/result"), token, 64 << 20, ctl, deadline);
                }
                Some("failed") => {
                    ctl.queue(None);
                    let reason = state["error"].as_str().unwrap_or("no reason given");
                    // A failed job is finished: the next try must start a new one.
                    return Err(Refused {
                        gone: true,
                        text: format!("{label} failed on GarlicSaves: {}", reason.chars().take(200).collect::<String>()),
                    });
                }
                _ => return Err("Unexpected job status from GarlicSaves.".to_string().into()),
            }
        }
        Err(format!("{label}: still not finished after an hour. Try again later and VIce will pick it up.").into())
    }
}

/// What a refusal means, in GarlicSaves' own words when it gives a reason.
fn refusal(code: u32, body: &[u8]) -> String {
    let reason = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(|e| e.chars().filter(|c| !c.is_control()).take(200).collect::<String>()))
        .filter(|e| !e.is_empty());
    match (code, reason) {
        (401 | 403, reason) => format!(
            "GarlicSaves didn't allow transfer keys for VIce{}. Use the GarlicTransfer window for this one.",
            reason.map(|r| format!(" ({r})")).unwrap_or_default()
        ),
        (_, Some(reason)) => format!("GarlicSaves answered: {reason}"),
        _ => super::guided::direct::http(code),
    }
}

impl super::link::Keys for Garlic {
    /// The documented `ppr_derive` job: two handshake values in, session keys out.
    fn derive(&self, client: &[u8; 16], server: &[u8; 16], ctl: &Control) -> Res<[u8; 40]> {
        use super::guided::direct::{parse, safe, slug};
        let text = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let boundary = format!("----VIce{}", &hex(&sha(&[&client[..], &server[..]].concat()))[..24]);
        let mut body = Vec::new();
        for (key, value) in [("operation", "ppr_derive"), ("client_value", &text(client)), ("server_value", &text(server))] {
            write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n").unwrap();
        }
        write!(body, "--{boundary}--\r\n").unwrap();
        let kind = format!("multipart/form-data; boundary={boundary}");
        ctl.say("Asking GarlicSaves for transfer keys…");
        // The PS5 is waiting, so this polls quickly. A key request sent twice only
        // costs one of the day's free jobs; it cannot change a save.
        let mut tries = 0;
        let (id, token) = loop {
            ctl.check()?;
            match (self.send)("/api/v1/jobs", "", Some((&kind, &body)), 65536) {
                Ok((200 | 201, bytes)) => {
                    let v = parse(&bytes)?;
                    let id = v["job_id"].as_str().filter(|s| slug(s)).ok_or("Unexpected response from GarlicSaves.")?;
                    let token = v["job_token"].as_str().unwrap_or("");
                    if !token.is_empty() && !safe(token) {
                        return Err("Unexpected response from GarlicSaves.".into());
                    }
                    break (id.to_owned(), token.to_owned());
                }
                Ok((code, bytes)) if tries >= 4 || !retryable(code) || refusal(code, &bytes).contains("today") => {
                    return Err(refusal(code, &bytes));
                }
                Err(e) if tries >= 4 => return Err(e),
                _ => {}
            }
            tries += 1;
            ctl.wait(4)?;
        };
        let path = format!("/api/v1/jobs/{id}");
        let deadline = Instant::now() + Duration::from_secs(9 * 60);
        let mut last = None;
        loop {
            if Instant::now() > deadline {
                return Err("GarlicSaves took too long. Try again when its queue is shorter.".into());
            }
            let state = parse(&self.get(&path, &token, 1 << 20, ctl, deadline).map_err(|e| e.text)?)?;
            match state["status"].as_str() {
                Some("queued" | "running") => {
                    let q = state["queue_position"].as_u64().zip(state["queue_total"].as_u64()).filter(|(n, t)| *n > 0 && t >= n);
                    if q != last {
                        ctl.queue(q);
                        last = q;
                    }
                    ctl.wait(1)?;
                }
                Some("done") => break,
                Some("failed") => {
                    ctl.queue(None);
                    return Err(format!("GarlicSaves couldn't make the keys: {}", state["error"].as_str().unwrap_or("no reason given").chars().take(200).collect::<String>()));
                }
                _ => return Err("Unexpected job status from GarlicSaves.".into()),
            }
        }
        ctl.queue(None);
        let v = parse(&self.get(&format!("{path}/result"), &token, 65536, ctl, deadline).map_err(|e| e.text)?)?;
        let mut out = [0u8; 40];
        for (name, at, len) in [("key1", 0, 16), ("key2", 16, 16), ("nonce1", 32, 4), ("nonce2", 36, 4)] {
            let text = v[name].as_str().filter(|t| t.len() == len * 2 && t.bytes().all(|b| b.is_ascii_hexdigit()));
            let text = text.ok_or("GarlicSaves returned unusable transfer keys.")?;
            for i in 0..len {
                out[at + i] = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap();
            }
        }
        Ok(out)
    }
}

impl Remote for Garlic {
    fn encrypt(&self, slot: &str, workspace: &[u8], account: &str, ctl: &Control) -> Res<Vec<u8>> {
        let (kind, body) = super::guided::direct::multipart(account, workspace)?;
        ctl.say(format!("Encrypting {slot}…"));
        self.run(&format!("Encrypt {slot}"), &format!("encrypt-{}", hex(&sha(workspace))), &kind, &body, ctl)
    }
    fn decrypt(&self, image: &str, data: &[u8], ctl: &Control) -> Res<Vec<u8>> {
        let boundary = format!("----VIce{}", &hex(&sha(data))[..24]);
        let mut body = Vec::new();
        for (key, value) in [("operation", "decrypt"), ("include_sce_sys", "true"), ("platform", "ps5")] {
            write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n").unwrap();
        }
        write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{image}\"\r\nContent-Type: application/octet-stream\r\n\r\n").unwrap();
        body.extend_from_slice(data);
        write!(body, "\r\n--{boundary}--\r\n").unwrap();
        if body.len() > 10 << 20 {
            return Err(format!("{image} is too large for a single upload."));
        }
        ctl.say(format!("Decrypting {image}…"));
        self.run(&format!("Decrypt {image}"), &format!("decrypt-{}", hex(&sha(data))), &format!("multipart/form-data; boundary={boundary}"), &body, ctl)
    }
}

/// Check one encryption result against the library copy it replaces.
pub(super) fn check_result(bytes: &[u8], target: &str, library_image: &Path) -> Res<[u8; 32]> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| format!("The result for {target} is not a ZIP."))?;
    if zip.len() != 1 {
        return Err(format!("The result for {target} should hold one image, not {}.", zip.len()));
    }
    let mut entry = zip.by_index(0).map_err(|e| e.to_string())?;
    if entry.name() != target {
        return Err(format!("GarlicSaves returned {} instead of {target}.", entry.name()));
    }
    let size = fs::metadata(library_image).map_err(|e| e.to_string())?.len();
    if entry.size() != size {
        return Err(format!("The result for {target} has the wrong size."));
    }
    let mut data = Vec::with_capacity(size as usize);
    entry.by_ref().take(size + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    let mut header = [0; 4];
    File::open(library_image)
        .and_then(|mut f| f.read_exact(&mut header))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 != size || data.starts_with(b"PK") || data.starts_with(b"JSAV") || data[..4] != header {
        return Err(format!("The result for {target} is not an encrypted image."));
    }
    let hash = sha(&data);
    if hash == file_hash(library_image)? {
        return Err(format!("GarlicSaves returned the unchanged {target}."));
    }
    Ok(hash)
}

pub(super) struct Job {
    pub set: PathBuf,
    pub set_hash: [u8; 32],
    pub slots: Vec<String>,
    pub library: PathBuf,
    pub root: PathBuf,
}

pub(super) struct Prepared {
    pub built: Built,
    pub backup: PathBuf,
    pub edited_backup: PathBuf,
    pub slots: Vec<String>,
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%f").to_string()
}

/// True when the library image is exactly the encrypted result in `cache`.
fn in_place(cache: &Path, target: &str, image: &Path) -> bool {
    (|| {
        let mut zip = zip::ZipArchive::new(File::open(cache).ok()?).ok()?;
        let mut hash = Sha256::new();
        std::io::copy(&mut zip.by_name(target).ok()?.take(64 << 20), &mut hash).ok()?;
        Some(<[u8; 32]>::from(hash.finalize()) == file_hash(image).ok()?)
    })()
    .unwrap_or(false)
}

/// Remove VIce's own unfinished temporary files, left if the app was closed
/// mid-write. Only the exact names `tempfile` gives, and only old ones.
fn sweep(dir: &Path, age: Duration) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .and_then(|n| n.strip_prefix(".tmp"))
            .is_some_and(|n| n.len() == 6 && n.bytes().all(|b| b.is_ascii_alphanumeric()));
        let old = entry.metadata().is_ok_and(|m| {
            m.is_file() && m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t >= age)
        });
        if ours && old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn keep_copy(source: &Path, hash: [u8; 32], dir: &Path, prefix: &str) -> Res<PathBuf> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix))
            && file_hash(&p).ok() == Some(hash)
        {
            return Ok(p);
        }
    }
    let path = dir.join(format!("{prefix}{}.zip", timestamp()));
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    std::io::copy(&mut File::open(source).map_err(|e| e.to_string())?, temp.as_file_mut())
        .map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    if file_hash(temp.path())? != hash {
        return Err("The edited set changed while backing it up.".into());
    }
    temp.persist_noclobber(&path).map_err(|e| e.error.to_string())?;
    Ok(path)
}

/// Back up, encrypt every selected slot, and build one verified upload set.
/// Ok only when every slot succeeded; the library is not touched here. `None`
/// means the library already holds these exact edits from an earlier send.
pub(super) fn prepare(job: &Job, remote: &dyn Remote, ctl: &Control) -> Res<Option<Prepared>> {
    let dirs = |name: &str| {
        let d = job.root.join(name);
        if library::plain_dir(&d) { Ok(d) } else { Err(format!("Choose your VIce saves folder in Settings ({name} is missing).")) }
    };
    let (backups, encrypted, uploads) = (dirs(BACKUPS)?, dirs(ENCRYPTED)?, dirs(UPLOADS)?);
    if job.slots.is_empty() {
        return Err("Choose at least one edited slot.".into());
    }
    let unique: BTreeSet<_> = job.slots.iter().collect();
    if unique.len() != job.slots.len() {
        return Err("A slot was selected twice.".into());
    }

    ctl.stage(0, State::Active);
    ctl.say("Checking the edited set and the GarlicTransfer library…");
    if file_hash(&job.set)? != job.set_hash {
        return Err("The edited set changed. Open it again.".into());
    }
    let (folder, account) = library::title_folder(&job.library)?;
    let mut workspaces = BTreeMap::new();
    for slot in &job.slots {
        let (ws, owner) = slot_workspace(&job.set, slot)?;
        if !owner.eq_ignore_ascii_case(&account) {
            return Err(format!("{slot} belongs to another console account than the library."));
        }
        let target = slot_image(slot)?;
        if !folder.join(&target).is_file() {
            return Err(format!("{slot} is not in the downloaded library."));
        }
        workspaces.insert(slot.clone(), (target, ws));
    }
    for dir in [&encrypted, &uploads, &backups] {
        sweep(dir, Duration::from_secs(60 * 60));
    }
    // An edit that is already in the library needs no second job.
    let cached = |target: &str, ws: &[u8]| encrypted.join(format!("{target}-{}.zip", &hex(&sha(ws))[..16]));
    let mut placed = Vec::new();
    for (slot, (target, ws)) in &workspaces {
        if in_place(&cached(target, ws), target, &folder.join(target)) {
            ctl.say(format!("{slot}: already encrypted and in GarlicTransfer."));
            placed.push(slot.clone());
        }
    }
    workspaces.retain(|slot, _| !placed.contains(slot));
    if workspaces.is_empty() {
        for n in 0..3 {
            ctl.stage(n, State::Done);
        }
        return Ok(None);
    }
    let backup = library::backup_library(&job.library, &backups)?;
    ctl.say(format!("Original library backed up ({}).", crate::privacy::file(&backup)));
    let edited_backup = keep_copy(&job.set, job.set_hash, &backups, "GTA-VI-edited-")?;
    ctl.say("Edited set backed up.");
    ctl.stage(0, State::Done);

    ctl.stage(1, State::Active);
    let mut replacements = BTreeMap::new();
    let mut hashes = BTreeMap::new();
    for (n, (slot, (target, ws))) in workspaces.iter().enumerate() {
        ctl.check()?;
        let cache = cached(target, ws);
        let reused = fs::read(&cache).ok().and_then(|b| check_result(&b, target, &folder.join(target)).ok());
        let hash = if let Some(hash) = reused {
            ctl.say(format!("{slot}: reusing its earlier encrypted result."));
            hash
        } else {
            ctl.say(format!("{slot}: slot {} of {}.", n + 1, workspaces.len()));
            let bytes = remote
                .encrypt(slot, ws, &account, ctl)
                .map_err(|e| format!("{slot}: {e} No upload set was made; finished slots are kept for a retry."))?;
            let hash = check_result(&bytes, target, &folder.join(target))
                .map_err(|e| format!("{e} No upload set was made; finished slots are kept for a retry."))?;
            let mut temp = tempfile::NamedTempFile::new_in(&encrypted).map_err(|e| e.to_string())?;
            temp.write_all(&bytes).and_then(|_| temp.as_file().sync_all()).map_err(|e| e.to_string())?;
            if cache.exists() {
                // An older file under this name failed its checks; keep it for inspection.
                let aside = encrypted.join(format!("{target}-rejected-{}.zip", timestamp()));
                fs::rename(&cache, aside).map_err(|e| e.to_string())?;
            }
            temp.persist_noclobber(&cache).map_err(|e| e.error.to_string())?;
            ctl.say(format!("{slot}: encrypted and checked."));
            hash
        };
        if let Some(other) = hashes.insert(hash, slot.clone()) {
            return Err(format!("{slot} and {other} came back identical. No upload set was made."));
        }
        replacements.insert(target.clone(), cache);
    }
    ctl.stage(1, State::Done);

    ctl.stage(2, State::Active);
    ctl.say("Merging the encrypted slots into a complete copy of the original set…");
    let sent: Vec<String> = workspaces.keys().cloned().collect();
    let label = sent.join("-");
    let out = uploads.join(format!("GTA-VI-{label}-{}.zip", timestamp()));
    let built = crate::upload_zip::pack_set(&job.library, &account, &backup, &replacements, &out)?;
    if file_hash(&job.set)? != job.set_hash {
        return Err("The edited set changed during preparation. Discard the new upload ZIP.".into());
    }
    ctl.say(format!(
        "Upload set verified: {} edited, {} untouched files identical to the original.",
        sent.len(),
        built.count - sent.len()
    ));
    ctl.stage(2, State::Done);
    Ok(Some(Prepared { built, backup, edited_backup, slots: sent }))
}

/// Combine single-slot decrypt results into one readable set laid out like a
/// GarlicSaves export (one `sdimg_…/` folder per image).
pub(super) fn merge_decrypted(results: &[(String, Vec<u8>)], output: &Path) -> Res<()> {
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (image, bytes) in results {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|_| format!("The decrypt result for {image} is not a ZIP."))?;
        let names: Vec<String> = zip.file_names().filter(|n| !n.ends_with('/')).map(str::to_owned).collect();
        let prefix = format!("{image}/");
        let nested = names.iter().all(|n| n.starts_with(&prefix));
        let metas: Vec<_> = names.iter().filter(|n| n.ends_with("chives.json")).collect();
        let sfos = names.iter().filter(|n| n.ends_with("sce_sys/param.sfo")).count();
        if metas.len() != 1 || sfos != 1 || (!nested && names.iter().any(|n| n.contains(&format!("{image}/")))) {
            return Err(format!("GarlicSaves returned mismatched or duplicate data for {image}."));
        }
        let meta: serde_json::Value = {
            let mut m = zip.by_name(metas[0]).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            (&mut m).take(1 << 16).read_to_end(&mut buf).map_err(|e| e.to_string())?;
            serde_json::from_slice(&buf).map_err(|_| format!("Unreadable metadata for {image}."))?
        };
        if meta["encrypted_name"].as_str() != Some(image) || meta["title_id"] != "PPSA01547" {
            return Err(format!("GarlicSaves returned another save for {image}."));
        }
        for name in names {
            let target = if nested { name.clone() } else { format!("{prefix}{name}") };
            let data = {
                let mut m = zip.by_name(&name).map_err(|e| e.to_string())?;
                let size = m.size();
                if size > MEMBER_LIMIT {
                    return Err(format!("{name} is too large."));
                }
                let mut buf = Vec::new();
                (&mut m).take(size + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
                buf
            };
            out.start_file(target, opts).map_err(|e| e.to_string())?;
            out.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    let bytes = out.finish().map_err(|e| e.to_string())?.into_inner();
    let dir = output.parent().ok_or("Choose a folder.")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(&bytes).and_then(|_| temp.as_file().sync_all()).map_err(|e| e.to_string())?;
    temp.persist_noclobber(output).map_err(|e| e.error.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------- UI

/// Where the console transfer stands, from GarlicTransfer's own files.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Handoff {
    /// Nothing is being offered to the PS5 yet.
    #[default]
    Waiting,
    /// GarlicTransfer is hosting the verified save set.
    Hosting,
    Done,
    Ended,
}

#[derive(Default)]
pub(super) struct SendPanel {
    set: PathBuf,
    set_hash: [u8; 32],
    rows: Vec<SlotRow>,
    picked: BTreeSet<String>,
    access: Option<Arc<super::guided::direct::Access>>,
    remember: bool,
    confirmed: bool,
    rx: Option<Receiver<Note>>,
    stop: Arc<AtomicBool>,
    stages: [Option<State>; 4],
    queue: Option<(u64, u64)>,
    log: Vec<String>,
    url: Option<String>,
    prepared: Option<Arc<Prepared>>,
    installed: Option<Res<String>>,
    restored: Option<Res<String>>,
    console: StatusConsole,
    handoff: Handoff,
    progress: client::Progress,
    /// The upload selection was compared with the prepared set.
    checked: bool,
    /// Transfer through the GarlicTransfer window instead of inside VIce.
    window: bool,
    /// Edits just reached the library: start the transfer.
    begin: bool,
    /// The user agreed to use an engine version VIce wasn't tested with.
    untested_ok: bool,
    /// Uploads that ended after this moment belong to this send.
    since: Option<chrono::DateTime<chrono::Utc>>,
    notice: String,
    last_check: Option<Instant>,
    message: String,
}

impl Drop for SendPanel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl SendPanel {
    /// `edited` names the slot just exported from the editor; it is ticked.
    pub(super) fn new(set: &Path, folders: &Folders, edited: Option<&str>) -> Res<Self> {
        let reference = folders.root.as_ref().and_then(|r| reference_for(&r.join(ORIGINALS), set));
        let rows = read_set(set, reference.as_deref())?;
        let story = rows.iter().filter(|r| r.batch).count();
        let picked = rows
            .iter()
            .filter(|r| r.batch && (r.changed == Some(true) || edited == Some(r.slot.as_str()) || story == 1))
            .map(|r| r.slot.clone())
            .collect();
        let mut panel = Self::default();
        panel.set = set.into();
        panel.set_hash = file_hash(set)?;
        panel.rows = rows;
        panel.picked = picked;
        panel.remember = true;
        Ok(panel)
    }

    pub(super) fn busy(&self) -> bool {
        self.rx.is_some()
    }

    fn line(&mut self, s: String) {
        self.log.push(format!("{}  {s}", chrono::Local::now().format("%H:%M:%S")));
        if self.log.len() > 400 {
            self.log.drain(..100);
        }
    }

    fn start(&mut self, job: impl FnOnce(&Control) -> Res<Option<Note>> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        let ctl = Control::new(self.stop.clone(), tx.clone());
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let note = match job(&ctl) {
                Ok(Some(n)) => n,
                Ok(None) => return,
                Err(e) => Note::Failed(e),
            };
            let _ = tx.send(note);
        });
    }

    fn poll(&mut self, ui: &Ui) {
        while let Some(rx) = &self.rx {
            let note = match rx.try_recv() {
                Ok(n) => n,
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    break;
                }
            };
            match note {
                Note::Stage(n, s) => self.stages[n] = Some(s),
                Note::Line(s) => self.line(s),
                Note::Queue(q) => self.queue = q,
                Note::Url(u) => {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(u.clone()));
                    self.url = Some(u);
                    self.message = "Approve VIce Studio on GarlicSaves in your browser, then come back.".into();
                }
                Note::Connected(a) => {
                    self.message = if self.remember && !a.remember() {
                        "Connected for this session. Windows could not save the approval.".into()
                    } else {
                        "GarlicSaves connected.".into()
                    };
                    self.access = Some(Arc::new(a));
                    self.url = None;
                    self.rx = None;
                }
                Note::Prepared(p) => {
                    self.rx = None;
                    let p: Arc<Prepared> = Arc::from(p);
                    self.line(format!(
                        "Prepared {} · edited set kept as {}.",
                        p.slots.join(", "),
                        crate::privacy::file(&p.edited_backup)
                    ));
                    // The user confirmed replacing console data before sending.
                    let result = p.built.install_selected(&p.backup);
                    self.stages[3] = Some(if result.is_ok() { State::Active } else { State::Failed });
                    match &result {
                        Ok(m) => {
                            self.line(m.clone());
                            self.begin = true;
                        }
                        Err(e) => self.line(e.clone()),
                    }
                    self.message = result.clone().map(|_| String::new()).unwrap_or_else(|e| e);
                    if result.is_ok() {
                        self.hand_over();
                    }
                    self.installed = Some(result);
                    self.prepared = Some(p);
                }
                Note::InPlace => {
                    self.rx = None;
                    self.stages[3] = Some(State::Active);
                    self.message = "These edits are already in GarlicTransfer, so nothing was encrypted again.".into();
                    self.installed = Some(Ok(String::new()));
                    self.hand_over();
                    self.begin = true;
                }
                Note::Link(p) => {
                    if self.handoff != Handoff::Hosting {
                        self.handoff = Handoff::Hosting;
                        self.line("Ready for the PS5.".into());
                    }
                    self.follow(p);
                }
                Note::Sent => {
                    self.rx = None;
                    self.queue = None;
                    self.finish();
                }
                Note::Decrypted(_) => self.rx = None,
                Note::Failed(e) => {
                    self.rx = None;
                    self.queue = None;
                    for s in self.stages.iter_mut() {
                        if *s == Some(State::Active) {
                            *s = Some(State::Failed);
                        }
                    }
                    self.line(e.clone());
                    self.message = e;
                }
            }
        }
    }

    /// Offer the library to the PS5 from inside VIce.
    fn start_link(&mut self, engine: &link::Engine, library: &Path, root: &Path, access: Arc<super::guided::direct::Access>) {
        self.hand_over();
        self.window = false;
        self.message.clear();
        self.stages[3] = Some(State::Active);
        let edited = self.picked.iter().filter_map(|s| slot_image(s).ok()).collect();
        let job = link::Upload { engine: engine.clone(), library: library.into(), edited, ports: link::PORTS, find: true };
        let keys = Arc::new(Garlic::new(access, root));
        self.start(move |ctl| {
            let tx = ctl.tx.clone();
            link::upload(&job, keys, ctl, &move |p| {
                let _ = tx.send(Note::Link(p));
            })?;
            Ok(Some(Note::Sent))
        });
    }

    fn hand_over(&mut self) {
        self.handoff = Handoff::Waiting;
        self.progress = Default::default();
        self.checked = false;
        self.since = Some(chrono::Utc::now());
        self.notice.clear();
        self.last_check = None;
    }

    /// Edits are in GarlicTransfer's library and can go to the console.
    fn handed(&self) -> bool {
        self.installed.as_ref().is_some_and(Result::is_ok)
    }

    pub(super) fn finished(&self) -> bool {
        self.stages[3] == Some(State::Done)
    }

    fn follow_transfer(&mut self, ctx: &egui::Context) {
        if !self.window || !self.handed() || self.finished() {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if self.last_check.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.last_check = Some(Instant::now());
        let Some(since) = self.since else { return };
        // The live log first: it is gone once the upload closes, and it is the only
        // reliable sign that the PS5 took everything.
        if let Some(now) = client::upload_progress(&std::env::temp_dir(), since) {
            if self.handoff != Handoff::Hosting {
                self.handoff = Handoff::Hosting;
                self.line("GarlicTransfer started the upload.".into());
            }
            self.follow(now);
        }
        if self.took_everything() {
            self.finish();
            return;
        }
        if let Some(dir) = client::folder()
            && let Some(end) = client::upload_after(&dir, since)
        {
            self.ended(end);
            return;
        }
        if self.checked {
            return;
        }
        let Some(p) = &self.prepared else { return };
        match p.built.verified_session() {
            Ok(session) => {
                if let Ok(m) = self.console.follow(Ok(session)) {
                    self.line(m);
                    self.checked = true;
                    self.notice.clear();
                }
            }
            // "Not started yet" is the normal case and is already shown as a step.
            Err(e) if e.starts_with("No upload selection") => self.notice.clear(),
            Err(e) => {
                if self.notice != e {
                    self.line(e.clone());
                    self.notice = e;
                }
            }
        }
    }

    fn follow(&mut self, now: client::Progress) {
        if now.connected && !self.progress.connected {
            self.line("The PS5 connected.".into());
        }
        let new: Vec<_> = now.files.difference(&self.progress.files).cloned().collect();
        for name in new {
            self.line(format!("The PS5 received {name}."));
        }
        self.progress = now;
    }

    fn took_everything(&self) -> bool {
        self.progress.finished
            && self.picked.iter().all(|s| slot_image(s).is_ok_and(|i| self.progress.files.contains(&i)))
    }

    fn finish(&mut self) {
        self.handoff = Handoff::Done;
        self.stages[3] = Some(State::Done);
        self.message = "Transfer finished: your PS5 received every save. When it has restarted, load the save in the game to check. If you still see the old one, the PS5 kept its own copy: delete that and send again.".into();
        self.line("Transfer finished.".into());
    }

    fn ended(&mut self, end: client::Upload) {
        self.since = Some(end.finished);
        if end.outcome == "done" || self.took_everything() {
            self.finish();
            return;
        }
        self.handoff = Handoff::Ended;
        self.message = if end.outcome == "stopped" {
            // GarlicTransfer also writes "stopped" for uploads that went through.
            "GarlicTransfer closed the upload, but VIce didn't see it finish. If your PS5 restarted, check the save in the game first. Otherwise press Upload in GarlicTransfer again; nothing needs encrypting again.".into()
        } else {
            format!("GarlicTransfer reported: {} Press Upload there again to retry; nothing needs encrypting again.", end.message)
        };
        self.progress = Default::default();
        self.checked = false;
        self.line(self.message.clone());
    }

    /// The slots being replaced, as the PS5 lists them.
    fn replaced(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|r| self.picked.contains(&r.slot))
            .map(|r| format!("{}  ·  {}", r.mission, r.when))
            .collect()
    }

    fn delete_step(&self, ui: &mut Ui, console: &client::Console) {
        ui.label("The PS5 skips any save it already has, so the old copy has to go first. In Settings › Storage › Saved data:");
        if self.picked.len() > 1 {
            ui.label(RichText::new("Delete only the ones you actually edited. Leave the others: the PS5 keeps them as they are.").strong());
        }
        for row in self.replaced() {
            ui.label(format!("     {row}"));
        }
        let from = console.downloaded.map(|t| t.with_timezone(&chrono::Local).format("%b %d, %H:%M").to_string());
        ui.colored_label(PINK, match from {
            Some(t) => format!("Your backup is from {t}. Anything you played in these slots after that is lost when you delete them. If you did play, download again under Get your saves first, then redo the edit."),
            None => "Your backup is from your last download. Anything you played in these slots after that is lost when you delete them.".into(),
        });
    }

    fn transfer_steps(&self, ui: &mut Ui, console: &client::Console) {
        let heading = |ui: &mut Ui, text: &str| {
            ui.add_space(4.);
            ui.label(RichText::new(text).strong());
        };
        let start = if self.window { "Your PS5 can only find GarlicTransfer after you press Upload there." } else { "Getting ready for your PS5…" };
        let host = if self.window { "GarlicTransfer" } else { link::HOST_NAME };
        let failed = self.stages[3] == Some(State::Failed);
        let (color, status): (_, String) = match self.handoff {
            _ if failed => (PINK, "The transfer didn't finish. Your edits are safe and don't need encrypting again.".into()),
            Handoff::Hosting if !self.progress.files.is_empty() => (CYAN, format!("Sending to your PS5 · {} files received", self.progress.files.len())),
            Handoff::Hosting if self.progress.connected => (CYAN, format!("Your PS5 is connected. It may restart before the files are sent. Leave {} open.", if self.window { "GarlicTransfer" } else { "VIce" })),
            Handoff::Hosting => (CYAN, "Ready and waiting. Now do the steps on your PS5.".into()),
            Handoff::Ended => (PINK, "The upload closed. See the note below.".into()),
            _ => (if self.window { PINK } else { CYAN }, start.into()),
        };
        ui.colored_label(color, format!("●  {status}"));
        if self.progress.connected && !failed {
            // Only the edited saves count: the PS5 may skip or re-read the others.
            let got = self.picked.iter().filter(|s| slot_image(s).is_ok_and(|i| self.progress.files.contains(&i))).count();
            let all = self.picked.len().max(1);
            studio_ui::meter(ui, "ps5-received", "Edited saves received", got as f32 / all as f32, &format!("{got} of {all}"));
            if !self.window {
                ui.weak("This PC stays awake until the transfer ends.");
            }
            return;
        }
        heading(ui, "1.  On the PS5, delete the old save");
        self.delete_step(ui, console);
        let last = if self.window {
            heading(ui, "2.  In GarlicTransfer, start the upload");
            ui.label("On the Console page, choose your PS5. On the Upload page, choose your PS5 user and Grand Theft Auto VI, press Upload and confirm. Leave that window open.");
            3
        } else {
            2
        };
        heading(ui, &format!("{last}.  On the PS5, start the transfer"));
        ui.label(format!("Open Settings › System › System Software › Data Transfer and choose {host}, then follow the prompts. The PS5 restarts once in the middle; that's normal."));
        ui.add_space(4.);
        egui::CollapsingHeader::new(format!("PS5 can't find {host}?")).show(ui, |ui| {
            let ready = if self.window { "GarlicTransfer must be open with the upload already started before you search on the PS5." } else { "Wait until VIce says it's ready before you search on the PS5." };
            for tip in [
                ready,
                "Both must be on the same network. Guest Wi-Fi keeps devices apart.",
                "If Windows asks about python.exe, choose Allow. That is the part of GarlicTransfer that talks to the PS5.",
                "In GarlicTransfer, open Help › “The PS5 is not found?”, type the PS5's IP address and run the check. Its Repair button fixes the Windows firewall and asks for administrator approval.",
                "Turn off any VPN on this PC.",
            ] {
                ui.label(format!("•  {tip}"));
            }
        });
    }

    /// Returns true when GarlicTransfer should be opened.
    pub(super) fn show(&mut self, ui: &mut Ui, folders: &Folders, access: Option<Arc<super::guided::direct::Access>>, console: &client::Console, engine: Option<&link::Engine>) -> bool {
        let mut open = false;
        self.poll(ui);
        self.access = access;
        self.follow_transfer(ui.ctx());
        let library = library::configured_root();
        let console_ready = library.as_deref().map(library::title_folder).is_some_and(|r| r.is_ok());
        if std::mem::take(&mut self.begin) {
            match (engine, &self.access, &folders.root, &library) {
                (Some(e), Some(a), Some(root), Some(lib)) if e.tested || self.untested_ok => {
                    self.start_link(&e.clone(), &lib.clone(), &root.clone(), a.clone());
                }
                // A newer engine: ask below before using it.
                (Some(_), Some(_), Some(_), Some(_)) => {}
                _ => {
                    self.window = true;
                    open = true;
                }
            }
        }
        let running = self.busy();
        let started = self.stages.iter().any(Option::is_some);

        // Timeline, once something has started.
        if started {
            ui.horizontal_wrapped(|ui| {
                for (n, label) in STAGES.iter().enumerate() {
                    let (mark, color) = match self.stages[n] {
                        Some(State::Done) => ("✔", CYAN),
                        Some(State::Active) => ("●", PINK),
                        Some(State::Failed) => ("✖", PINK),
                        None => ("○", MUTED),
                    };
                    ui.colored_label(color, format!("{mark}  {label}      "));
                }
            });
            let done = self.stages.iter().filter(|s| **s == Some(State::Done)).count();
            studio_ui::meter(ui, "ps5-stages", "Steps", done as f32 / 4., &format!("{done} of 4"));
            if let Some((n, t)) = self.queue {
                ui.colored_label(CYAN, format!("Waiting in the GarlicSaves queue · {n} of {t}"));
            }
            ui.add_space(6.);
        }

        if self.prepared.is_none() && !self.handed() {
            // Which slots to send. Edited slots are ticked for you.
            let story: Vec<SlotRow> = self.rows.iter().filter(|r| r.batch).cloned().collect();
            ui.label(RichText::new(if story.len() == 1 { "Slot to send" } else { "Slots to send" }).strong());
            for row in &story {
                let mut on = self.picked.contains(&row.slot);
                let edited = match row.changed {
                    Some(true) => "  ·  edited",
                    Some(false) => "",
                    None => "",
                };
                let text = format!("{}  ·  {}  ·  {}{edited}", row.slot, row.mission, row.when);
                if ui.add_enabled(!running && story.len() > 1, egui::Checkbox::new(&mut on, text)).changed() {
                    if on { self.picked.insert(row.slot.clone()); } else { self.picked.remove(&row.slot); }
                    self.confirmed = false;
                }
            }
            if story.len() > 1 && story.iter().all(|r| r.changed.is_none()) {
                ui.label(RichText::new("VIce can't tell which slots were edited in this set. Tick only the ones you changed.").small().color(MUTED));
            }
            ui.label(RichText::new("Every other slot goes back exactly as it was downloaded.").small().color(MUTED));
            ui.add_space(6.);
            let n = self.picked.len();
            let ready = n > 0 && console_ready && folders.root.is_some() && self.access.is_some();
            ui.horizontal_wrapped(|ui| {
                if running {
                    ui.spinner();
                    if ui.button("Stop").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else if self.confirmed {
                    let names: Vec<_> = self.picked.iter().cloned().collect();
                    ui.label(format!("Replace {} on your PS5? Your originals are backed up first.", names.join(" and ")));
                    if ui.add(studio_ui::primary("Yes, send")).clicked()
                        && let (Some(root), Some(lib), Some(access)) = (folders.root.clone(), library.clone(), self.access.clone())
                    {
                        self.stages = Default::default();
                        self.log.clear();
                        self.confirmed = false;
                        let job = Job { set: self.set.clone(), set_hash: self.set_hash, slots: names, library: lib, root };
                        self.message = String::new();
                        self.start(move |ctl| prepare(&job, &Garlic::new(access, &job.root), ctl).map(|p| Some(p.map_or(Note::InPlace, |p| Note::Prepared(Box::new(p))))));
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirmed = false;
                    }
                } else {
                    let label = if self.stages.contains(&Some(State::Failed)) { "Try again" } else { "Send to PS5" };
                    if ui.add_enabled(ready, studio_ui::primary(label)).clicked() {
                        self.confirmed = true;
                    }
                }
            });
            if !ready && !running {
                ui.label(RichText::new(if self.access.is_none() || folders.root.is_none() {
                    "Finish setup above first."
                } else if !console_ready {
                    "Download your saves first (step 2)."
                } else {
                    "Choose at least one slot."
                }).small().color(MUTED));
            }
        } else if self.handed() {
            if !self.finished() {
                let ask = !self.window && !running && engine.is_some_and(|e| !e.tested) && !self.untested_ok;
                if ask {
                    ui.label(RichText::new("Your GarlicTransfer is a version VIce hasn't sent with before").strong());
                    ui.label("That's normal after GarlicTransfer updates itself. You can try it, or do this one in the GarlicTransfer window.");
                } else {
                    self.transfer_steps(ui, console);
                }
                if self.window && self.handoff == Handoff::Hosting {
                    ui.add_space(6.);
                    studio_ui::surface(9).show(ui, |ui| self.console.show(ui));
                }
                if !self.notice.is_empty() {
                    ui.label(crate::privacy::message(&self.notice));
                }
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    if running {
                        ui.spinner();
                        if ui.button("Stop").clicked() {
                            self.stop.store(true, Ordering::Relaxed);
                        }
                        return;
                    }
                    let inside = engine.zip(self.access.clone()).zip(folders.root.clone()).zip(library.clone());
                    if self.window {
                        if ui.add(studio_ui::primary("Open GarlicTransfer")).clicked() {
                            open = true;
                        }
                        if inside.is_some() && ui.button("Send from VIce instead").clicked() {
                            self.window = false;
                            self.begin = true;
                        }
                    } else {
                        if let Some((((e, access), root), lib)) = inside
                            && ui.add(studio_ui::primary(if ask { "Try it in VIce" } else { "Start the transfer" })).clicked()
                        {
                            self.untested_ok |= ask;
                            self.start_link(e, &lib, &root, access);
                        }
                        if ui.button("Use the GarlicTransfer window").clicked() {
                            self.window = true;
                            self.hand_over();
                            self.message.clear();
                            self.stages[3] = Some(State::Active);
                            open = true;
                        }
                    }
                    if self.prepared.is_some() && ui.small_button("Undo").on_hover_text("Put the previous saves back in GarlicTransfer").clicked() {
                        self.restore();
                    }
                });
            }
        } else if ui.small_button("Put the previous saves back in GarlicTransfer").clicked() {
            self.restore();
        }
        if !self.message.is_empty() {
            ui.label(crate::privacy::message(&self.message));
        }
        if let Some(r) = &self.restored {
            ui.label(crate::privacy::message(match r { Ok(m) | Err(m) => m }));
        }
        if !self.log.is_empty() {
            egui::CollapsingHeader::new("Details").default_open(false).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(200.).stick_to_bottom(true).show(ui, |ui| {
                    for line in &self.log {
                        ui.label(RichText::new(crate::privacy::message(line)).monospace().small());
                    }
                });
            });
        }
        open
    }

    fn restore(&mut self) {
        let Some(p) = &self.prepared else { return };
        let folder = p.built.original_folder();
        self.restored = Some(
            library::restore_from_backup(&p.backup, folder)
                .map(|n| format!("Put {n} save(s) back in GarlicTransfer from the backup made before this send."))
        );
        if let Some(Ok(m)) = &self.restored {
            let m = m.clone();
            self.line(m);
            // Nothing is waiting for the console any more; the send can start over.
            self.prepared = None;
            self.installed = None;
            self.stages = Default::default();
            self.message.clear();
        }
    }
}

// ---------------------------------------------------------------- decrypt

#[derive(Default)]
pub(super) struct DecryptPanel {
    picked: BTreeSet<String>,
    choose: bool,
    rx: Option<Receiver<Note>>,
    stop: Arc<AtomicBool>,
    message: String,
}

impl Drop for DecryptPanel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl DecryptPanel {
    fn running(&self) -> bool {
        self.rx.is_some()
    }

    /// Decrypt the downloaded story slots and hand back the readable set to open.
    fn show(&mut self, ui: &mut Ui, folders: &Folders, folder: &Path, access: Option<Arc<super::guided::direct::Access>>) -> Option<PathBuf> {
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(Note::Line(s)) => self.message = s,
                    Ok(Note::Queue(Some((n, t)))) => self.message = format!("Waiting in the GarlicSaves queue · {n} of {t}"),
                    Ok(Note::Decrypted(p)) => {
                        self.rx = None;
                        self.message = "Decrypted and opened. Edit away, then send it back below.".into();
                        return Some(p);
                    }
                    Ok(Note::Failed(e)) => {
                        self.rx = None;
                        self.message = e;
                        break;
                    }
                    Ok(_) => {}
                    Err(TryRecvError::Empty) => {
                        ui.ctx().request_repaint_after(Duration::from_millis(250));
                        break;
                    }
                    Err(_) => {
                        self.rx = None;
                        break;
                    }
                }
            }
        }
        let mut slots: Vec<String> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_prefix("sdimg_SAVEDATA").filter(|s| s.starts_with("SARC")).map(str::to_owned))
            .collect();
        slots.sort();
        let running = self.running();
        if self.choose {
            ui.horizontal_wrapped(|ui| {
                for slot in &slots {
                    let mut on = self.picked.contains(slot);
                    if ui.add_enabled(!running, egui::Checkbox::new(&mut on, slot)).changed() {
                        if on { self.picked.insert(slot.clone()); } else { self.picked.remove(slot); }
                    }
                }
            });
        }
        let wanted: Vec<String> = if self.choose { self.picked.iter().cloned().collect() } else { slots.clone() };
        ui.horizontal_wrapped(|ui| {
            let ok = !wanted.is_empty() && !running && folders.root.is_some() && access.is_some();
            let label = if self.choose { format!("Decrypt {} and open", wanted.len()) } else { "Decrypt and open".into() };
            if ui.add_enabled(ok, studio_ui::primary(&label))
                .on_hover_text("Sends the selected encrypted slots to GarlicSaves, then opens the readable copy here.")
                .clicked()
                && let (Some(root), Some(access)) = (folders.root.clone(), access.clone())
            {
                let (tx, rx) = mpsc::channel();
                self.stop = Arc::new(AtomicBool::new(false));
                let ctl = Control::new(self.stop.clone(), tx.clone());
                self.rx = Some(rx);
                let folder = folder.to_owned();
                std::thread::spawn(move || {
                    let note = decrypt_slots(&wanted, &folder, &root, &Garlic::new(access, &root), &ctl)
                        .map(Note::Decrypted)
                        .unwrap_or_else(Note::Failed);
                    let _ = tx.send(note);
                });
            }
            if running {
                ui.spinner();
                if ui.button("Stop").clicked() {
                    self.stop.store(true, Ordering::Relaxed);
                }
            } else if ui.small_button(if self.choose { "All slots" } else { "Choose slots" }).clicked() {
                self.choose = !self.choose;
            }
        });
        if !self.message.is_empty() {
            ui.label(crate::privacy::message(&self.message));
        }
        None
    }
}

// ---------------------------------------------------------------- home

/// What the page asks the app or the transfer panel to do.
pub(super) enum Action {
    None,
    OpenProvider,
    LocateProvider,
    Open(PathBuf),
    SendCurrent,
    Manual,
}


#[derive(Default)]
pub(super) struct Home {
    access: Option<Arc<super::guided::direct::Access>>,
    loaded: bool,
    connect: Option<Receiver<Note>>,
    stop: Arc<AtomicBool>,
    url: Option<String>,
    note: String,
    remember_off: bool,
    pull: DecryptPanel,
    setup_open: bool,
    pair_open: bool,
    console: client::Console,
    console_at: Option<Instant>,
    /// The engine beside the chosen GarlicTransfer, looked up once per path.
    engine: Option<(PathBuf, Option<link::Engine>)>,
    update: super::update::Updater,
}

impl Drop for Home {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// One step on the rail: a numbered dot that turns into a tick, a line down to the
/// next step, and the step's own controls beside it.
fn step(ui: &mut Ui, n: u8, title: &str, done: bool, body: impl FnOnce(&mut Ui)) {
    use studio_ui::{BG, EDGE, ICE, WHITE};
    let left = ui.cursor().min;
    let block = ui.horizontal_top(|ui| {
        ui.add_space(48.);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(860.));
            ui.add_space(4.);
            ui.label(RichText::new(title).font(studio_ui::display(20.)).color(WHITE));
            ui.add_space(4.);
            body(ui);
            ui.add_space(22.);
        });
    });
    let center = left + egui::vec2(18., 18.);
    let p = ui.painter();
    if n < 3 {
        p.vline(center.x, (center.y + 20.)..=block.response.rect.bottom(), egui::Stroke::new(1.5, if done { ICE } else { EDGE }));
    }
    let drawn = if studio_ui::still(ui.ctx()) { f32::from(done) } else { ui.ctx().animate_bool_with_time(ui.id().with(("step", n)), done, 0.25) };
    if done {
        p.circle_filled(center, 15., ICE);
        // The tick draws itself: down stroke first, then up.
        let (a, b, c) = (center + egui::vec2(-6., 0.5), center + egui::vec2(-1.5, 5.), center + egui::vec2(6.5, -5.));
        let line = egui::Stroke::new(2.4, BG);
        p.line_segment([a, a + (b - a) * (drawn * 2.5).min(1.)], line);
        if drawn > 0.4 {
            p.line_segment([b, b + (c - b) * ((drawn - 0.4) / 0.6)], line);
        }
    } else {
        p.circle(center, 15., EDGE, egui::Stroke::new(1.5, PINK));
        p.text(center, egui::Align2::CENTER_CENTER, n.to_string(), studio_ui::display(15.), WHITE);
    }
}

fn check(ui: &mut Ui, ok: bool, text: &str) {
    ui.label(RichText::new(format!("{}  {text}", if ok { "✔" } else { "○" })).color(if ok { studio_ui::ICE } else { MUTED }));
}

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    Garlic,
    Pc,
    /// Between this PC and the console.
    Road,
    Console,
}

/// One edited save on its way.
struct Traveller {
    title: String,
    at: Stop,
    locked: bool,
}

impl SendPanel {
    fn travellers(&self) -> Vec<Traveller> {
        let locked = self.stages[1] == Some(State::Done) || self.prepared.is_some();
        self.picked.iter().map(|slot| {
            let title = self.rows.iter().find(|r| r.slot == *slot).map(|r| r.mission.clone()).unwrap_or_default();
            let arrived = slot_image(slot).is_ok_and(|i| self.progress.files.contains(&i));
            let at = if arrived || self.finished() {
                Stop::Console
            } else if self.stages[3] == Some(State::Active) && self.progress.connected {
                Stop::Road
            } else if self.stages[1] == Some(State::Active) {
                Stop::Garlic
            } else {
                Stop::Pc
            };
            Traveller { title, at, locked }
        }).collect()
    }
}

/// Where the edited saves are: GarlicSaves, this PC or the console.
fn journey(ui: &mut Ui, cards: &[Traveller], done: bool) {
    use studio_ui::{Icon, ICE, PINK, SKY, WHITE};
    use egui::{Align2, Color32 as C, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
    let width = ui.available_width().min(760.);
    if width < 520. {
        return;
    }
    let ctx = ui.ctx().clone();
    let still = studio_ui::still(&ctx);
    let (r, response) = ui.allocate_exact_size(vec2(width, 166.), Sense::hover());
    let p = ui.painter_at(r.expand(6.));
    const BOX: f32 = 96.;
    let y = r.top() + 8. + BOX * 0.5;
    let xs = [r.left() + 66., r.left() + width * 0.52, r.right() - 66.];
    let place = |stop: Stop| match stop { Stop::Garlic => xs[0], Stop::Pc => xs[1], Stop::Road => (xs[1] + xs[2]) * 0.5, Stop::Console => xs[2] };
    let words = cards.iter().map(|c| format!("{} is {}", c.title, match c.at { Stop::Garlic => "at GarlicSaves", Stop::Pc => "on this PC", Stop::Road => "on the way", Stop::Console => "on your PS5" })).collect::<Vec<_>>().join(", ");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, if words.is_empty() { "No save on the way".into() } else { words.clone() }));
    // Two lanes to GarlicSaves and back, one to the console.
    let lane = |from: f32, to: f32, bend: f32| -> Vec<Pos2> {
        (0..=30).map(|i| { let t = i as f32 / 30.; pos2(from + (to - from) * t, y + bend * (std::f32::consts::PI * t).sin()) }).collect()
    };
    let half = BOX * 0.5 + 8.;
    let sending = cards.iter().any(|c| c.at == Stop::Garlic);
    let hosting = cards.iter().any(|c| c.at == Stop::Road);
    for (points, busy) in [(lane(xs[1] - half, xs[0] + half, -26.), sending), (lane(xs[0] + half, xs[1] - half, 26.), sending), (lane(xs[1] + half, xs[2] - half, 0.), hosting)] {
        p.add(egui::Shape::line(points.clone(), Stroke::new(2.5, C::from_rgb(38, 51, 74))));
        let run = if busy && !still { ctx.request_repaint(); (ctx.input(|i| i.time) * 34.) as f32 % 22. } else { 0. };
        let color = if busy { SKY } else { SKY.gamma_multiply(0.4) };
        p.extend(egui::Shape::dotted_line(&shift(&points, run), color, 22., if busy { 2.4 } else { 1.7 }));
    }
    for (n, (name, line, glyph)) in [("GarlicSaves", "Encrypts them", Icon::Cloud), ("This PC", "Your edited saves", Icon::Screen), ("Your PS5", "Receives them", Icon::Pad)].into_iter().enumerate() {
        let b = Rect::from_center_size(pos2(xs[n], y), vec2(BOX, BOX));
        let busy = [sending, cards.iter().any(|c| c.at == Stop::Pc), hosting || done][n];
        let lit = studio_ui::glow(&ctx, response.id.with(n), busy);
        if n == 2 && done {
            studio_ui::haze(&p, b.center(), vec2(92., 84.), C::from_rgb(125, 240, 178).gamma_multiply(0.32));
        }
        p.rect(b, 22, C::from_rgb(18, 28, 46), Stroke::new(1.4, C::from_rgb(58, 75, 103).lerp_to_gamma(if n == 2 && done { C::from_rgb(125, 240, 178) } else { ICE }, lit)), StrokeKind::Inside);
        studio_ui::icon_sized(&p, b.center(), glyph, ICE.gamma_multiply(0.65 + 0.35 * lit), 2.4);
        p.text(pos2(xs[n], b.bottom() + 9.), Align2::CENTER_TOP, name, studio_ui::display(15.), WHITE);
        p.text(pos2(xs[n], b.bottom() + 30.), Align2::CENTER_TOP, line, FontId::proportional(12.5), MUTED);
    }
    for (n, card) in cards.iter().take(3).enumerate() {
        let spread = (n as f32 - (cards.len().min(3) - 1) as f32 * 0.5) * 17.;
        // Each one leaves a little after the one before.
        let x = studio_ui::glide(&ctx, response.id.with(("card", n)), place(card.at) - r.left(), 0.9 + 0.22 * n as f32) + r.left();
        let way = ((x - xs[0]) / (xs[1] - xs[0])).clamp(0., 1.);
        let lift = (std::f32::consts::PI * way).sin() * 26. * if card.locked { 1. } else { -1. };
        let c = Rect::from_center_size(pos2(x + spread, y + lift + spread * 0.7), vec2(88., 56.));
        p.add(egui::epaint::Shadow { offset: [0, 6], blur: 16, spread: 0, color: C::from_black_alpha(150) }.as_shape(c, 9));
        p.rect_filled(c, 9, C::from_rgb(30, 43, 66));
        if let Some(tex) = studio_ui::mission_art(&ctx, &card.title).or_else(|| studio_ui::character_photo(&ctx, n == 1)) {
            studio_ui::tile_photo(&p, c, 9., &tex, studio_ui::cover_uv(c.size(), &tex, pos2(0.5, 0.4), 1.), |_| 1.);
            studio_ui::shade_card(&p, c.expand(0.4), 9., 0.55, 220);
        }
        p.rect_stroke(c, 9, Stroke::new(1.3, SKY), StrokeKind::Inside);
        let mut job = egui::text::LayoutJob::simple_singleline(card.title.clone(), studio_ui::display(10.5), WHITE);
        job.wrap = egui::text::TextWrapping::truncate_at_width(c.width() - 14.);
        let text = p.layout_job(job);
        p.galley(c.left_bottom() + vec2(7., -5. - text.size().y), text, WHITE);
        let on = studio_ui::glow(&ctx, response.id.with(("lock", n)), card.locked);
        if on > 0. {
            let k = c.right_top() + vec2(-13., 13.);
            p.circle_filled(k, 9.5 * on, PINK);
            studio_ui::icon_sized(&p, k, Icon::Lock, C::from_rgb(32, 10, 24), 0.6 * on);
        }
    }
    if cards.len() > 3 {
        p.text(pos2(place(cards[3].at), y + BOX * 0.5 - 10.), Align2::CENTER_CENTER, format!("+{} more", cards.len() - 3), FontId::proportional(12.), WHITE);
    }
    ui.add_space(6.);
}

/// The same line started `by` points further along, so its dots appear to travel.
fn shift(points: &[egui::Pos2], by: f32) -> Vec<egui::Pos2> {
    let mut left = by;
    for (n, pair) in points.windows(2).enumerate() {
        let step = pair[0].distance(pair[1]);
        if left <= step {
            let start = pair[0] + (pair[1] - pair[0]) * (left / step.max(0.001));
            return std::iter::once(start).chain(points[n + 1..].iter().copied()).collect();
        }
        left -= step;
    }
    points.to_vec()
}

impl Home {
    pub(super) fn paired(&self) -> bool {
        self.console.paired
    }
    fn poll_connect(&mut self, ui: &Ui) {
        let Some(rx) = &self.connect else { return };
        loop {
            match rx.try_recv() {
                Ok(Note::Url(u)) => {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(u.clone()));
                    self.url = Some(u);
                    self.note = "Approve VIce Studio in the browser page that just opened, then come back.".into();
                }
                Ok(Note::Connected(a)) => {
                    self.note = if !self.remember_off && !a.remember() {
                        "Connected for now. Windows could not remember it.".into()
                    } else {
                        String::new()
                    };
                    self.access = Some(Arc::new(a));
                    self.connect = None;
                    self.url = None;
                    return;
                }
                Ok(Note::Failed(e)) => {
                    self.note = e;
                    self.connect = None;
                    self.url = None;
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                    return;
                }
                Err(_) => {
                    self.connect = None;
                    return;
                }
            }
        }
    }

    fn start_connect(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        self.connect = Some(rx);
        self.note = "Opening the GarlicSaves approval page…".into();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let url_tx = tx.clone();
            let note = match super::guided::direct::connect(stop, &|url| {
                let _ = url_tx.send(Note::Url(url));
            }) {
                Ok(a) => Note::Connected(a),
                Err(e) => Note::Failed(e),
            };
            let _ = tx.send(note);
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        folders: &mut Folders,
        client: Option<&Path>,
        editing: Option<&Editing>,
        send: &mut Option<SendPanel>,
    ) -> Action {
        let mut action = Action::None;
        if !self.loaded {
            self.access = super::guided::direct::Access::load().map(Arc::new);
            self.loaded = true;
        }
        let provider = client.is_some();
        if self.engine.as_ref().map(|(p, _)| p.as_path()) != client {
            self.engine = client.map(|c| (c.to_owned(), link::Engine::beside(c)));
        }
        let engine = self.engine.as_ref().and_then(|(_, e)| e.clone());
        self.poll_connect(ui);
        if self.console_at.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            self.console = client::folder().map(|d| client::console(&d)).unwrap_or_default();
            self.console_at = Some(Instant::now());
        }
        let library = library::configured_root();
        let download = library.as_deref().map(library::title_folder);
        let downloaded = matches!(download, Some(Ok(_)));
        let account = self.access.is_some();
        let set_up = account && provider && folders.root.is_some();

        ui.label(RichText::new("Download, edit, send back. GarlicSaves handles the encryption.").color(MUTED));
        ui.add_space(8.);

        let cards = match (send.as_ref(), editing) {
            (Some(panel), _) => panel.travellers(),
            (None, Some(e)) => vec![Traveller { title: e.mission.clone(), at: Stop::Pc, locked: false }],
            _ => vec![],
        };
        journey(ui, &cards, send.as_ref().is_some_and(SendPanel::finished));

        // 1. Set up once.
        let all_set = set_up && self.console.paired;
        step(ui, 1, "Set up", all_set && !self.setup_open, |ui| {
            if all_set && !self.setup_open {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("GarlicSaves account, GarlicTransfer, your PS5 and your saves folder are ready.").color(MUTED));
                    if ui.small_button("Change").clicked() {
                        self.setup_open = true;
                    }
                });
                return;
            }
            ui.horizontal_wrapped(|ui| {
                check(ui, account, "GarlicSaves account");
                if self.connect.is_some() {
                    ui.spinner();
                    if let Some(url) = &self.url
                        && ui.small_button("Open approval page again").clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                    if ui.small_button("Cancel").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else if !account {
                    if ui.add(studio_ui::primary("Connect")).on_hover_text("Opens garlicsaves.com in your browser to approve VIce Studio. No saves are sent.").clicked() {
                        self.start_connect();
                    }
                    let mut remember = !self.remember_off;
                    if ui.checkbox(&mut remember, "Remember on this PC").changed() {
                        self.remember_off = !remember;
                    }
                } else if ui.small_button("Disconnect").clicked() {
                    super::guided::direct::Access::forget();
                    self.access = None;
                    self.note = "Disconnected on this PC. You can also revoke VIce on garlicsaves.com.".into();
                }
            });
            ui.horizontal_wrapped(|ui| {
                check(ui, provider, "GarlicTransfer app");
                if !provider && ui.button("Find GarlicTransfer…").clicked() {
                    action = Action::LocateProvider;
                }
                if let Some(exe) = client {
                    let busy = send.as_ref().is_some_and(SendPanel::busy);
                    if self.update.show(ui, exe, busy) {
                        self.engine = None;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let name = self.console.name.as_deref().map(|n| crate::privacy::label(n, "")).filter(|n| !n.is_empty());
                check(ui, self.console.paired, &match (self.console.paired, name) {
                    (true, Some(n)) => format!("Your PS5 · {n}"),
                    (true, None) => "Your PS5".into(),
                    _ => "Your PS5 (not paired yet)".to_string(),
                });
                if ui.small_button(if self.console.paired { "Pair again" } else { "Pair your PS5" }).clicked() {
                    self.pair_open = !self.pair_open;
                }
            });
            if self.pair_open {
                ui.label("1.  In GarlicTransfer, open the Console page, press Find PlayStations, choose your PS5 and pair it.");
                ui.label("2.  On the PS5, open Settings › System › System Software › Data Transfer and choose GarlicTransfer Pairing.");
                ui.label("3.  “Can't transfer data” on the PS5 is expected here. Wait until GarlicTransfer says it's paired. VIce notices by itself.");
                if provider && ui.button("Open GarlicTransfer").clicked() {
                    action = Action::OpenProvider;
                }
            }
            check(ui, folders.root.is_some(), "Saves folder");
            if folders.root.is_none() || self.setup_open {
                folders.settings(ui);
            }
            if all_set && ui.small_button("Done").clicked() {
                self.setup_open = false;
            }
            if !self.note.is_empty() {
                ui.label(crate::privacy::message(&self.note));
            }
        });

        // 2. Get saves from the PS5.
        step(ui, 2, "Get your saves", downloaded && send.is_some(), |ui| {
            match &download {
                Some(Ok((folder, _))) => {
                    // The folder's own date also changes when edits are copied in.
                    let when = self.console.downloaded
                        .map(|t| format!(" · {}", t.with_timezone(&chrono::Local).format("%b %d, %H:%M")))
                        .unwrap_or_default();
                    ui.label(format!("✔  Downloaded from your PS5{when}"));
                    if let Some(path) = self.pull.show(ui, folders, folder, self.access.clone()) {
                        action = Action::Open(path);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Played since? Download again in GarlicTransfer first.").small().color(MUTED));
                        if provider && ui.small_button("Open GarlicTransfer").clicked() {
                            action = Action::OpenProvider;
                        }
                    });
                }
                _ => {
                    ui.label("In GarlicTransfer, choose your PS5 and download your GTA VI saves. VIce notices as soon as they arrive.");
                    if ui.add_enabled(provider, studio_ui::primary("Open GarlicTransfer")).clicked() {
                        action = Action::OpenProvider;
                    }
                    if let Some(Err(e)) = &download {
                        ui.label(RichText::new(crate::privacy::message(e)).small().color(MUTED));
                    }
                }
            }
        });

        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_CAPTURE_HANDOFF").is_ok() && send.is_none() {
            let mut p = SendPanel::default();
            p.rows = ["SARC0012", "SARC0014"].map(|slot| SlotRow { slot: slot.into(), mission: "Caught Slipping".into(), when: "Dec 21, 2026  20:10".into(), kind: "Manual save", batch: true, changed: None }).to_vec();
            p.picked = p.rows.iter().map(|r| r.slot.clone()).collect();
            p.stages = [Some(State::Done), Some(State::Done), Some(State::Done), Some(State::Active)];
            p.installed = Some(Ok(String::new()));
            p.hand_over();
            p.handoff = Handoff::Hosting;
            // Kept open so the page shows a running transfer without starting one.
            let (tx, rx) = mpsc::channel();
            std::mem::forget(tx);
            p.rx = Some(rx);
            *send = Some(p);
        }

        // 3. Send edits back.
        let sent = send.as_ref().is_some_and(SendPanel::finished);
        let console = self.console.clone();
        step(ui, 3, "Send back to your PS5", sent, |ui| {
            if let Some(panel) = send.as_mut() {
                if panel.show(ui, folders, self.access.clone(), &console, engine.as_ref()) {
                    action = Action::OpenProvider;
                }
                if let Some(e) = editing
                    && !panel.busy()
                    && ui.small_button(format!("Start over with my latest edits to {}", e.slot)).clicked()
                {
                    action = Action::SendCurrent;
                }
            } else if let Some(e) = editing {
                ui.label(format!("{}  ·  {}", e.slot, e.mission));
                ui.label(RichText::new("VIce saves a copy of your edits, encrypts them and offers them to your PS5.").small().color(MUTED));
                if ui.add_enabled(set_up, studio_ui::primary("Continue")).clicked() {
                    action = Action::SendCurrent;
                }
            } else {
                ui.label(RichText::new("Open a save and make your edits. Then come back here from Transfer in the menu.").color(MUTED));
            }
        });

        if ui.link("Manual tools").on_hover_text("The older step-by-step tools, downloads and checks").clicked() {
            action = Action::Manual;
        }
        action
    }
}

/// Decrypt each selected slot (one job each) and save one combined readable set
/// in the originals folder. Nothing is written unless every slot succeeded.
pub(super) fn decrypt_slots(slots: &[String], folder: &Path, root: &Path, remote: &dyn Remote, ctl: &Control) -> Res<PathBuf> {
    let originals = root.join(ORIGINALS);
    if !library::plain_dir(&originals) {
        return Err("Choose your VIce saves folder in Settings.".into());
    }
    let mut results = Vec::new();
    for slot in slots {
        let image = slot_image(slot)?;
        let path = folder.join(&image);
        let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > 9 << 20 {
            return Err(format!("{slot} is too large for a single upload."));
        }
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        ctl.check()?;
        results.push((image.clone(), remote.decrypt(&image, &data, ctl).map_err(|e| format!("{slot}: {e} Nothing was saved."))?));
    }
    let out = originals.join(format!("GTA-VI-decrypted-{}.zip", timestamp()));
    merge_decrypted(&results, &out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const ACCOUNT: &str = "0011223344556677";
    const HEADER: &[u8; 4] = b"\x01PFS";

    fn image(seed: u8, size: usize) -> Vec<u8> {
        let mut v: Vec<u8> = (0..size).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect();
        v[..4].copy_from_slice(HEADER);
        v
    }

    /// A GarlicTransfer-style library with story slots, companions and a console profile.
    fn library(dir: &Path, slots: &[&str]) -> PathBuf {
        let lib = dir.join("lib");
        let title = lib.join("Saves").join(ACCOUNT).join("PPSA01547");
        fs::create_dir_all(&title).unwrap();
        let mut names: Vec<String> = slots.iter().map(|s| format!("sdimg_SAVEDATA{s}")).collect();
        names.extend(["sdimg_SAVEDATAPlayer", "sdimg_SAVEDATASettingsProfileSettings", "sdimg_sce_sdmemory"].map(String::from));
        for (i, n) in names.iter().enumerate() {
            fs::write(title.join(n), image(i as u8, 4096 + i * 16)).unwrap();
        }
        let meta = lib.join("Transfer-Metadata").join("entry1");
        fs::create_dir_all(&meta).unwrap();
        fs::write(meta.join("manifest.json"), serde_json::json!({
            "format": "garlic-console-manifest",
            "users": {"1a2b3c4d": {"accountId": ACCOUNT, "userId": "1a2b3c4d"}}
        }).to_string()).unwrap();
        lib
    }

    fn root(dir: &Path) -> PathBuf {
        let root = dir.join("vice");
        for d in [ORIGINALS, EDITS, BACKUPS, ENCRYPTED, UPLOADS] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        root
    }

    fn one(name: &str, data: &[u8]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
        z.finish().unwrap().into_inner()
    }

    fn ctl() -> (Control, Receiver<Note>) {
        let (tx, rx) = mpsc::channel();
        let mut c = Control::new(Arc::new(AtomicBool::new(false)), tx);
        c.pace = Duration::from_millis(1);
        (c, rx)
    }

    #[test]
    fn temporary_failures_are_retried_and_others_are_not() {
        for code in [429, 502, 503, 504, 524, 520] {
            assert!(retryable(code), "{code}");
        }
        for code in [200, 400, 401, 403, 404, 410, 413] {
            assert!(!retryable(code), "{code}");
        }
        assert_eq!((0..6).map(|a| backoff(502, a)).collect::<Vec<_>>(), [5, 10, 20, 30, 30, 30]);
        assert_eq!(backoff(429, 0), 15);
        assert_eq!(backoff(429, 5), 30);
    }

    #[test]
    fn results_must_be_the_requested_changed_image() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), &["SARC0012"]);
        let path = lib.join("Saves").join(ACCOUNT).join("PPSA01547").join("sdimg_SAVEDATASARC0012");
        let original = fs::read(&path).unwrap();
        let mut changed = original.clone();
        changed[100] ^= 0xff;
        assert!(check_result(&one("sdimg_SAVEDATASARC0012", &changed), "sdimg_SAVEDATASARC0012", &path).is_ok());
        let wrong = check_result(&one("sdimg_SAVEDATASARC0014", &changed), "sdimg_SAVEDATASARC0012", &path).unwrap_err();
        assert!(wrong.contains("instead of"), "{wrong}");
        assert!(check_result(&one("sdimg_SAVEDATASARC0012", &original), "sdimg_SAVEDATASARC0012", &path).unwrap_err().contains("unchanged"));
        assert!(check_result(&one("sdimg_SAVEDATASARC0012", &changed[..100]), "sdimg_SAVEDATASARC0012", &path).is_err());
        let mut plain = changed.clone();
        plain[..4].copy_from_slice(b"JSAV");
        assert!(check_result(&one("sdimg_SAVEDATASARC0012", &plain), "sdimg_SAVEDATASARC0012", &path).is_err());
        assert!(check_result(b"not a zip", "sdimg_SAVEDATASARC0012", &path).is_err());
    }

    fn encrypted(lib: &Path, target: &str, flip: u8) -> Vec<u8> {
        let mut data = fs::read(lib.join("Saves").join(ACCOUNT).join("PPSA01547").join(target)).unwrap();
        data[200] ^= flip;
        one(target, &data)
    }

    #[test]
    fn several_slots_pack_install_and_restore_with_untouched_files_intact() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), &["SARC0000", "SARC0012", "SARC0014"]);
        let root = root(dir.path());
        let folder = lib.join("Saves").join(ACCOUNT).join("PPSA01547");
        let before = crate::return_check::fingerprints(&folder).unwrap();
        let backup = library::backup_library(&lib, &root.join(BACKUPS)).unwrap();
        // A second backup request reuses the verified one instead of writing again.
        assert_eq!(library::backup_library(&lib, &root.join(BACKUPS)).unwrap(), backup);
        let mut replacements = BTreeMap::new();
        for (target, flip) in [("sdimg_SAVEDATASARC0012", 1), ("sdimg_SAVEDATASARC0014", 2)] {
            let p = root.join(ENCRYPTED).join(format!("{target}.zip"));
            fs::write(&p, encrypted(&lib, target, flip)).unwrap();
            replacements.insert(target.to_string(), p);
        }
        let out = root.join(UPLOADS).join("set.zip");
        let built = crate::upload_zip::pack_set(&lib, ACCOUNT, &backup, &replacements, &out).unwrap();
        assert_eq!(built.slot, "SARC0012 + SARC0014");
        assert_eq!(built.count, before.len());
        // Untouched files are byte-identical in the upload set.
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        for (name, (_, hash)) in &before {
            let mut m = zip.by_name(&format!("payload/{name}")).unwrap();
            let mut buf = Vec::new();
            m.read_to_end(&mut buf).unwrap();
            assert_eq!(sha(&buf) == *hash, !replacements.contains_key(name), "{name}");
        }
        assert!(crate::upload_zip::pack_set(&lib, ACCOUNT, &backup, &replacements, &out).is_err(), "never overwrites");

        built.install_selected(&backup).unwrap();
        let after = crate::return_check::fingerprints(&folder).unwrap();
        for (name, value) in &before {
            assert_eq!(after[name] == *value, !replacements.contains_key(name), "{name}");
        }
        assert_eq!(library::restore_from_backup(&backup, &folder).unwrap(), 2);
        assert_eq!(crate::return_check::fingerprints(&folder).unwrap(), before);
        assert_eq!(library::restore_from_backup(&backup, &folder).unwrap(), 0);
        // The backup itself was never touched.
        crate::upload_inventory::verify(&backup, &before).unwrap();
    }

    #[test]
    fn duplicate_or_identical_results_never_make_an_upload_set() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), &["SARC0012", "SARC0014"]);
        let root = root(dir.path());
        let backup = library::backup_library(&lib, &root.join(BACKUPS)).unwrap();
        let same = root.join(ENCRYPTED).join("a.zip");
        fs::write(&same, encrypted(&lib, "sdimg_SAVEDATASARC0012", 0)).unwrap();
        let out = root.join(UPLOADS).join("x.zip");
        let r = BTreeMap::from([("sdimg_SAVEDATASARC0012".to_string(), same)]);
        assert!(crate::upload_zip::pack_set(&lib, ACCOUNT, &backup, &r, &out).err().unwrap().contains("identical"));
        assert!(!out.exists());
    }

    #[test]
    fn install_puts_originals_back_when_the_library_changed() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), &["SARC0012", "SARC0014"]);
        let root = root(dir.path());
        let folder = lib.join("Saves").join(ACCOUNT).join("PPSA01547");
        let backup = library::backup_library(&lib, &root.join(BACKUPS)).unwrap();
        let mut r = BTreeMap::new();
        for (t, f) in [("sdimg_SAVEDATASARC0012", 1), ("sdimg_SAVEDATASARC0014", 1)] {
            let p = root.join(ENCRYPTED).join(format!("{t}.zip"));
            fs::write(&p, encrypted(&lib, t, f)).unwrap();
            r.insert(t.to_string(), p);
        }
        let built = crate::upload_zip::pack_set(&lib, ACCOUNT, &backup, &r, &root.join(UPLOADS).join("s.zip")).unwrap();
        // The library changes after packaging: install must refuse and leave it as found.
        let player = folder.join("sdimg_SAVEDATAPlayer");
        let mut changed = fs::read(&player).unwrap();
        changed[10] ^= 1;
        fs::write(&player, &changed).unwrap();
        let found = crate::return_check::fingerprints(&folder).unwrap();
        assert!(built.install_selected(&backup).is_err());
        assert_eq!(crate::return_check::fingerprints(&folder).unwrap(), found);
    }

    /// A fake service: answers from a script, records calls.
    struct Fake {
        answers: Mutex<Vec<Res<Vec<u8>>>>,
        calls: Mutex<Vec<String>>,
    }
    impl Remote for Fake {
        fn encrypt(&self, slot: &str, _: &[u8], account: &str, _: &Control) -> Res<Vec<u8>> {
            assert!(account.len() == 16 && account.bytes().all(|b| b.is_ascii_hexdigit()));
            self.calls.lock().unwrap().push(slot.to_owned());
            self.answers.lock().unwrap().remove(0)
        }
        fn decrypt(&self, image: &str, _: &[u8], _: &Control) -> Res<Vec<u8>> {
            self.calls.lock().unwrap().push(image.to_owned());
            self.answers.lock().unwrap().remove(0)
        }
    }

    type Script = Arc<Mutex<(Vec<Res<(u32, Vec<u8>)>>, Vec<String>)>>;
    /// The real job runner over a scripted service. Records "POST path" / "GET path token".
    fn service(root: &Path, answers: Vec<Res<(u32, &str)>>) -> (Garlic, Script) {
        let script: Script = Arc::new(Mutex::new((
            answers.into_iter().map(|a| a.map(|(c, b)| (c, b.as_bytes().to_vec()))).collect(),
            vec![],
        )));
        let inner = script.clone();
        let garlic = Garlic {
            send: Box::new(move |path, token, data, _| {
                let mut s = inner.lock().unwrap();
                s.1.push(if data.is_some() { format!("POST {path}") } else { format!("GET {path} {token}") });
                s.0.remove(0)
            }),
            journal: Journal(root.join("pending-jobs.json")),
        };
        (garlic, script)
    }
    fn posts(s: &Script) -> usize {
        s.lock().unwrap().1.iter().filter(|c| c.starts_with("POST")).count()
    }

    #[test]
    fn a_stopped_job_is_picked_up_again_and_never_sent_twice() {
        let dir = tempfile::tempdir().unwrap();
        let (mut c, rx) = ctl();
        // Accepted, then stopped while it runs.
        let (g, s) = service(dir.path(), vec![
            Ok((201, r#"{"job_id":"stop-1","job_token":"secret-token"}"#)),
            Ok((200, r#"{"status":"running"}"#)),
        ]);
        c.pace = Duration::from_secs(5);
        let stop = c.stop.clone();
        let e = std::thread::scope(|t| {
            let job = t.spawn(|| g.run("Encrypt SARC0012", "k", "x", b"body", &c));
            while rx.recv().is_ok_and(|n| !matches!(n, Note::Line(l) if l.contains("working"))) {}
            stop.store(true, Ordering::Relaxed);
            job.join().unwrap().unwrap_err()
        });
        assert!(e.contains("pick that one up"), "{e}");
        assert_eq!(posts(&s), 1);
        let saved = fs::read_to_string(dir.path().join("pending-jobs.json")).unwrap();
        assert!(saved.contains("stop-1") && !saved.contains("secret-token"));
        // Next try: only reads, with the same token, through a 502 and a 524.
        let (c, _rx) = ctl();
        let (g, s) = service(dir.path(), vec![
            Ok((502, "")), Ok((524, "")), Err("down".into()),
            Ok((200, r#"{"status":"done"}"#)),
            Ok((200, "result")),
        ]);
        assert_eq!(g.run("Encrypt SARC0012", "k", "x", b"body", &c).unwrap(), b"result");
        assert_eq!(posts(&s), 0);
        assert!(s.lock().unwrap().1.iter().all(|l| l.contains("stop-1") && l.ends_with("secret-token")));
        assert!(!dir.path().join("pending-jobs.json").exists(), "collected jobs are forgotten");
    }

    #[test]
    fn expired_and_failed_jobs_are_cleared_and_a_lost_submit_is_not_repeated() {
        let dir = tempfile::tempdir().unwrap();
        let (c, _rx) = ctl();
        let journal = Journal(dir.path().join("pending-jobs.json"));
        journal.add("k", "gone-1", "").unwrap();
        let (g, s) = service(dir.path(), vec![
            Ok((404, "")),
            Ok((201, r#"{"job_id":"new-1"}"#)),
            Ok((200, r#"{"status":"failed","error":"bad input"}"#)),
        ]);
        assert!(g.run("Encrypt", "k", "x", b"b", &c).unwrap_err().contains("bad input"));
        assert_eq!(posts(&s), 1);
        assert!(journal.find("k").is_none(), "a failed job must not be resumed");
        // No answer, or a gateway error, while submitting: stop, never resend.
        for answer in [Err("lost".to_string()), Ok((524, ""))] {
            let (g, s) = service(dir.path(), vec![answer]);
            assert!(g.run("Encrypt", "k", "x", b"b", &c).unwrap_err().contains("may still run"));
            assert_eq!(posts(&s), 1);
        }
        // Refused before acceptance: waiting and asking again is safe.
        let (g, s) = service(dir.path(), vec![
            Ok((429, "")), Ok((201, r#"{"job_id":"ok-1"}"#)), Ok((200, r#"{"status":"done"}"#)), Ok((200, "r")),
        ]);
        assert!(g.run("Encrypt", "k", "x", b"b", &c).is_ok());
        assert_eq!(posts(&s), 2);
        // Entries over a day old are dropped.
        fs::write(&journal.0, r#"{"k":["old-1",1000]}"#).unwrap();
        assert!(journal.find("k").is_none());
    }

    #[test]
    fn transfer_keys_are_asked_for_and_checked() {
        use super::super::link::Keys;
        let dir = tempfile::tempdir().unwrap();
        let (c, _rx) = ctl();
        let good = format!(r#"{{"key1":"{}","key2":"{}","nonce1":"01020304","nonce2":"05060708"}}"#, "aa".repeat(16), "bb".repeat(16));
        let accepted = r#"{"job_id":"ppr-1","job_token":"t"}"#;
        let (g, s) = service(dir.path(), vec![
            Ok((503, "")), Ok((201, accepted)), Ok((200, r#"{"status":"queued","queue_position":2,"queue_total":5}"#)),
            Ok((502, "")), Ok((200, r#"{"status":"done"}"#)), Ok((200, &good)),
        ]);
        let keys = g.derive(&[1; 16], &[2; 16], &c).unwrap();
        assert_eq!((&keys[..16], &keys[16..32], &keys[32..]), (&[0xaa; 16][..], &[0xbb; 16][..], &[1, 2, 3, 4, 5, 6, 7, 8][..]));
        assert_eq!(posts(&s), 2);
        assert!(!dir.path().join("pending-jobs.json").exists(), "keys are never kept");
        // Not allowed, daily limit, and a damaged answer.
        let (g, _) = service(dir.path(), vec![Ok((403, r#"{"error":"PPR is not enabled for this key"}"#))]);
        let e = g.derive(&[1; 16], &[2; 16], &c).unwrap_err();
        assert!(e.contains("not enabled") && e.contains("GarlicTransfer window"), "{e}");
        let (g, s) = service(dir.path(), vec![Ok((429, r#"{"error":"You used your free jobs for today"}"#))]);
        assert!(g.derive(&[1; 16], &[2; 16], &c).unwrap_err().contains("today"));
        assert_eq!(posts(&s), 1, "a used-up day is not retried");
        let (g, _) = service(dir.path(), vec![Ok((201, accepted)), Ok((200, r#"{"status":"done"}"#)), Ok((200, r#"{"key1":"zz"}"#))]);
        assert!(g.derive(&[1; 16], &[2; 16], &c).unwrap_err().contains("unusable"));
    }

    #[test]
    fn cleanup_only_touches_old_unfinished_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        for n in [".tmpAb12Cd", ".tmpAb12Cde", ".tmp-notes", "GTA-VI-original-1.zip"] {
            fs::write(dir.path().join(n), b"x").unwrap();
        }
        sweep(dir.path(), Duration::from_secs(3600));
        assert!(dir.path().join(".tmpAb12Cd").exists(), "a fresh one may be in use");
        sweep(dir.path(), Duration::ZERO);
        let mut left: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, [".tmp-notes", ".tmpAb12Cde", "GTA-VI-original-1.zip"]);
    }

    #[test]
    fn upload_results_move_the_page_on_only_when_the_console_finished() {
        let mut p = SendPanel::default();
        p.window = true;
        p.installed = Some(Ok(String::new()));
        p.stages[3] = Some(State::Active);
        p.hand_over();
        let end = |outcome: &str| client::Upload { finished: chrono::Utc::now(), outcome: outcome.into(), message: "x".into() };
        p.ended(end("stopped"));
        assert!(!p.finished() && p.handoff == Handoff::Ended && p.message.contains("check the save"));
        // "stopped" after the PS5 took the edited slot is a finished transfer.
        let mut q = SendPanel::default();
        q.picked.insert("SARC0012".into());
        q.progress = client::Progress { connected: true, files: ["sdimg_SAVEDATASARC0014".to_string()].into(), finished: true };
        assert!(!q.took_everything(), "the edited slot itself must have been read");
        q.progress.files.insert("sdimg_SAVEDATASARC0012".into());
        q.ended(end("stopped"));
        assert!(q.finished());
        p.ended(end("done"));
        assert!(p.finished() && p.handoff == Handoff::Done);
    }

    #[test]
    fn decrypt_results_are_checked_and_merged_into_one_set() {
        let dir = tempfile::tempdir().unwrap();
        let lib = library(dir.path(), &["SARC0012", "SARC0014"]);
        let root = root(dir.path());
        let folder = lib.join("Saves").join(ACCOUNT).join("PPSA01547");
        let decrypted = |image: &str, nested: bool| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let p = if nested { format!("{image}/") } else { String::new() };
            for (n, d) in [
                ("chives.json", serde_json::json!({"encrypted_name": image, "title_id": "PPSA01547"}).to_string().into_bytes()),
                ("sce_sys/param.sfo", b"sfo".to_vec()),
                ("SARC", b"data".to_vec()),
            ] {
                z.start_file(format!("{p}{n}"), zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(&d).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let (c, _rx) = ctl();
        let fake = Fake {
            answers: Mutex::new(vec![Ok(decrypted("sdimg_SAVEDATASARC0012", false)), Ok(decrypted("sdimg_SAVEDATASARC0014", true))]),
            calls: Mutex::new(vec![]),
        };
        let slots = ["SARC0012".to_string(), "SARC0014".to_string()];
        let out = decrypt_slots(&slots, &folder, &root, &fake, &c).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        for image in ["sdimg_SAVEDATASARC0012", "sdimg_SAVEDATASARC0014"] {
            assert!(zip.by_name(&format!("{image}/chives.json")).is_ok());
        }
        // A wrong save in the reply saves nothing.
        let fake = Fake {
            answers: Mutex::new(vec![Ok(decrypted("sdimg_SAVEDATASARC0012", false)), Ok(decrypted("sdimg_SAVEDATASARC0012", false))]),
            calls: Mutex::new(vec![]),
        };
        let count = fs::read_dir(root.join(ORIGINALS)).unwrap().count();
        assert!(decrypt_slots(&slots, &folder, &root, &fake, &c).is_err());
        assert_eq!(fs::read_dir(root.join(ORIGINALS)).unwrap().count(), count);
    }

    /// Integration on a working copy of a real decrypted set (two edited manual slots).
    /// VICE_TEST_SET points at the copy; nothing is sent anywhere.
    #[test]
    #[ignore = "local decrypted save set"]
    fn real_set_single_and_multi_slot_preparation_offline() {
        let source = PathBuf::from(std::env::var_os("VICE_TEST_SET").expect("VICE_TEST_SET"));
        let dir = tempfile::tempdir().unwrap();
        let set = dir.path().join("set.zip");
        fs::copy(&source, &set).unwrap();
        let set_hash = file_hash(&set).unwrap();
        let rows = read_set(&set, None).unwrap();
        println!("{} slots: {:?}", rows.len(), rows.iter().map(|r| (&r.slot, &r.mission, r.batch)).collect::<Vec<_>>());
        let story: Vec<String> = rows.iter().filter(|r| r.batch).map(|r| r.slot.clone()).collect();
        assert!(story.contains(&"SARC0012".into()) && story.contains(&"SARC0014".into()));
        let (_, account) = slot_workspace(&set, "SARC0012").unwrap();
        // A library of stand-in encrypted images, sized as each slot's metadata says.
        let lib = dir.path().join("lib");
        let folder = lib.join("Saves").join(&account).join("PPSA01547");
        fs::create_dir_all(&folder).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&set).unwrap()).unwrap();
        let metas: Vec<String> = zip.file_names().filter(|n| n.ends_with("/chives.json")).map(str::to_owned).collect();
        for (i, m) in metas.iter().enumerate() {
            let meta: serde_json::Value = serde_json::from_slice(&read_member(&mut zip, m).unwrap()).unwrap();
            let name = meta["encrypted_name"].as_str().unwrap();
            let size = meta["original_image_size_bytes"].as_u64().unwrap() as usize;
            fs::write(folder.join(name), image(i as u8, size)).unwrap();
        }
        let meta = lib.join("Transfer-Metadata").join("entry1");
        fs::create_dir_all(&meta).unwrap();
        fs::write(meta.join("manifest.json"), serde_json::json!({"format":"garlic-console-manifest","users":{"1a2b3c4d":{"accountId":account,"userId":"1a2b3c4d"}}}).to_string()).unwrap();
        let root = root(dir.path());
        let before = crate::return_check::fingerprints(&folder).unwrap();
        let reply = |slot: &str, flip: u8| {
            let t = slot_image(slot).unwrap();
            let mut d = fs::read(folder.join(&t)).unwrap();
            d[300] ^= flip;
            one(&t, &d)
        };
        let job = |slots: &[&str]| Job {
            set: set.clone(),
            set_hash,
            slots: slots.iter().map(|s| s.to_string()).collect(),
            library: lib.clone(),
            root: root.clone(),
        };
        let (c, _rx) = ctl();

        // Single slot.
        let fake = Fake { answers: Mutex::new(vec![Ok(reply("SARC0012", 1))]), calls: Mutex::new(vec![]) };
        let p = prepare(&job(&["SARC0012"]), &fake, &c).unwrap().unwrap();
        assert_eq!(p.built.count, before.len());

        // Two slots, the second fails: no upload set, the first is kept.
        let uploads = fs::read_dir(root.join(UPLOADS)).unwrap().count();
        let fake = Fake { answers: Mutex::new(vec![Err("Encryption failed.".into())]), calls: Mutex::new(vec![]) };
        // SARC0012 is reused from the single-slot run (same workspace), so only SARC0014 is asked.
        let e = prepare(&job(&["SARC0012", "SARC0014"]), &fake, &c).err().unwrap();
        assert!(e.contains("SARC0014") && e.contains("No upload set"), "{e}");
        assert_eq!(*fake.calls.lock().unwrap(), ["SARC0014"]);
        assert_eq!(fs::read_dir(root.join(UPLOADS)).unwrap().count(), uploads);

        // Wrong slot returned.
        let fake = Fake { answers: Mutex::new(vec![Ok(reply("SARC0012", 3))]), calls: Mutex::new(vec![]) };
        assert!(prepare(&job(&["SARC0012", "SARC0014"]), &fake, &c).err().unwrap().contains("instead of"));

        // Interrupted job: a stop before anything is sent leaves no upload set.
        let (tx, _r) = mpsc::channel();
        let stopped = Control::new(Arc::new(AtomicBool::new(true)), tx);
        let fake = Fake { answers: Mutex::new(vec![]), calls: Mutex::new(vec![]) };
        assert!(prepare(&job(&["SARC0014"]), &fake, &stopped).is_err());
        assert!(fake.calls.lock().unwrap().is_empty());

        // Retry: SARC0012 reused, SARC0014 encrypted; every untouched file intact.
        let fake = Fake { answers: Mutex::new(vec![Ok(reply("SARC0014", 4))]), calls: Mutex::new(vec![]) };
        let p = prepare(&job(&["SARC0012", "SARC0014"]), &fake, &c).unwrap().unwrap();
        assert_eq!(*fake.calls.lock().unwrap(), ["SARC0014"]);
        let mut out = zip::ZipArchive::new(File::open(&p.built.path).unwrap()).unwrap();
        for (name, (_, hash)) in &before {
            let mut m = out.by_name(&format!("payload/{name}")).unwrap();
            let mut buf = Vec::new();
            m.read_to_end(&mut buf).unwrap();
            let edited = name.ends_with("SARC0012") || name.ends_with("SARC0014");
            assert_eq!(sha(&buf) != *hash, edited, "{name}");
        }
        assert_eq!(file_hash(&p.edited_backup).unwrap(), set_hash);
        p.built.install_selected(&p.backup).unwrap();
        // Sending the same edits again asks the service for nothing and adds no files.
        let count = || [UPLOADS, BACKUPS, ENCRYPTED].map(|d| fs::read_dir(root.join(d)).unwrap().count());
        let files = count();
        let fake = Fake { answers: Mutex::new(vec![]), calls: Mutex::new(vec![]) };
        assert!(prepare(&job(&["SARC0012", "SARC0014"]), &fake, &c).unwrap().is_none());
        assert!(fake.calls.lock().unwrap().is_empty());
        assert_eq!(count(), files);
        assert_eq!(library::restore_from_backup(&p.backup, &folder).unwrap(), 2);
        assert_eq!(crate::return_check::fingerprints(&folder).unwrap(), before);
        assert_eq!(file_hash(&source).unwrap(), set_hash, "the source set is never changed");
        println!("verified single, multi, failure, wrong slot, stop, retry, install and restore");
    }
}
