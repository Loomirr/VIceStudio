//! The link to the Xbox app's own sign-in on this PC, and the one direct HTTPS request the cloud needs.
//!
//! Adapted from Save Garage's engine/xbox_cloud/native_bridge.py and transport.py (Copyright (C) 2026 LotteWS,
//! GNU GPL v3). assets/xbox-cloud/launch_xbox_app_broker.ps1 starts native_storage_broker.ps1 inside the Xbox app's
//! package (Invoke-CommandInDesktopPackage), as this Windows user and never elevated. The broker signs each request
//! with the Xbox app's sign-in and sends it. It only accepts GTA VI's Connected Storage for the signed-in account.
//! No password, token or cookie reaches VIce or is written to disk.
use super::{Reply, Result, Wire, b64_decode, b64_encode, random_hex};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const LAUNCHER: &str = include_str!("../assets/xbox-cloud/launch_xbox_app_broker.ps1");
const BROKER: &str = include_str!("../assets/xbox-cloud/native_storage_broker.ps1");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STARTUP: Duration = Duration::from_secs(90);
const MAX_LINE: usize = 96 << 20;

pub(crate) struct Broker {
    session: PathBuf,
    reader: BufReader<File>,
    writer: File,
    pub xuid: String,
}

fn powershell() -> Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let exe = root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if exe.is_file() {
        Ok(exe)
    } else {
        Err("Windows PowerShell is missing. Xbox cloud saves need Windows 10 or 11.".into())
    }
}

fn read_state(path: &Path) -> Option<Value> {
    let raw = fs::read(path).ok()?;
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    serde_json::from_slice(raw).ok()
}

/// What to tell the player when the broker stopped before it was ready. Only the broker's own reasons are read.
fn start_failure(state: &Value) -> String {
    let reason = state["reason"].as_str().unwrap_or_default();
    match reason {
        "No Xbox app account is signed in" => {
            "Sign in to the Xbox app on this PC with the account you play GTA VI on, then try again.".into()
        }
        "Native server profile verification failed" => {
            "Xbox Live didn't accept the Xbox app's sign-in. Open the Xbox app, check you're signed in, then try again."
                .into()
        }
        "Native authentication timed out" => "The Xbox app's sign-in didn't answer in time. Try again.".into(),
        _ if state["launcherError"].is_string() => format!(
            "Windows couldn't start the Xbox app link ({}). Install or update the Xbox app and Gaming Services.",
            state["hresult"].as_str().unwrap_or("unknown")
        ),
        _ if state["languageMode"].as_str().is_some_and(|m| m != "FullLanguage") => {
            "A PC policy restricts PowerShell, so the Xbox app link can't load the Xbox app's sign-in.".into()
        }
        _ => format!(
            "The Xbox app link stopped at {} ({}). Check the Xbox app is installed and signed in.",
            state["stage"].as_str().unwrap_or("start"),
            state["hresult"].as_str().unwrap_or("no code")
        ),
    }
}

/// Session folders older than an hour are leftovers of a VIce that closed without tidying up. They name the account.
fn clear_stale(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        let old = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() > 3600);
        if name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()) && meta.is_dir() && old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

impl Broker {
    /// Starts a broker for GTA VI's cloud storage and waits until it is signed in (up to 90 seconds).
    pub fn start(data: &Path, scid: &str) -> Result<Self> {
        let root = data.join("broker");
        fs::create_dir_all(&root)?;
        clear_stale(&root);
        let id = random_hex(16)?;
        let session = root.join(&id);
        fs::create_dir(&session)?;
        let result = Self::connect(&session, &id, scid);
        if result.is_err() {
            let _ = fs::remove_dir_all(&session);
        }
        result
    }

    fn connect(session: &Path, id: &str, scid: &str) -> Result<Self> {
        let launcher = session.join("launch_xbox_app_broker.ps1");
        fs::write(&launcher, LAUNCHER)?;
        fs::write(session.join("native_storage_broker.ps1"), BROKER)?;
        let metadata = session.join("metadata.json");
        // The broker fills in "xuid" (the signed-in account), so the key must be there.
        fs::write(&metadata, serde_json::to_vec(&json!({ "scid": scid, "xuid": "" }))?)?;
        let ready = session.join("state.json");
        for p in [&launcher, &metadata, &ready] {
            if p.to_string_lossy().contains(['"', '\r', '\n']) {
                return Err("VIce's folder path holds a character the Xbox app link can't use.".into());
            }
        }
        let pipe = format!("VIceXboxCloud-{id}");
        let mut child = Command::new(powershell()?)
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&launcher)
            .arg("-Metadata")
            .arg(&metadata)
            .arg("-Output")
            .arg(&ready)
            .args(["-PipeName", &pipe])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let start = Instant::now();
        let mut launcher_done = false;
        loop {
            if let Some(state) = read_state(&ready) {
                if state["ready"] == true {
                    break;
                }
                if state["complete"] == true || state["launcherError"].is_string() {
                    let _ = child.kill();
                    return Err(start_failure(&state).into());
                }
            }
            if !launcher_done && let Some(status) = child.try_wait()? {
                launcher_done = true;
                if !status.success() && read_state(&ready).is_none() {
                    return Err("Windows couldn't start the Xbox app link. Install or update the Xbox app.".into());
                }
            }
            if start.elapsed() > STARTUP {
                let _ = child.kill();
                return Err("The Xbox app link didn't sign in within 90 seconds. Open the Xbox app and try again.".into());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let state = read_state(&ready).ok_or("The Xbox app link state is unreadable.")?;
        let xuid = state["xuid"].as_str().filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()));
        let xuid = xuid.ok_or("The Xbox app link returned no account.")?.to_owned();
        let path = format!(r"\\.\pipe\{pipe}");
        let mut opened = None;
        for _ in 0..40 {
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(file) => {
                    opened = Some(file);
                    break;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
        let writer = opened.ok_or("Couldn't open the link to the Xbox app.")?;
        let reader = BufReader::new(writer.try_clone()?);
        Ok(Self { session: session.to_owned(), reader, writer, xuid })
    }

    fn exchange(&mut self, command: &Value) -> Result<Value> {
        let mut line = serde_json::to_vec(command)?;
        line.push(b'\n');
        self.writer
            .write_all(&line)
            .map_err(|_| "The link to the Xbox app closed. Nothing more was sent.")?;
        let mut answer = Vec::new();
        let read = (&mut self.reader).take(MAX_LINE as u64).read_until(b'\n', &mut answer);
        if read.map_err(|_| "The link to the Xbox app closed before it answered.")? == 0 {
            return Err("The link to the Xbox app closed before it answered.".into());
        }
        Ok(serde_json::from_slice(&answer)?)
    }
}

impl Wire for Broker {
    fn signed(&mut self, method: &str, url: &str, headers: &[(String, String)], body: &[u8], refresh: bool) -> Result<Reply> {
        let headers: serde_json::Map<String, Value> = headers
            .iter()
            .filter(|(k, _)| !matches!(k.to_ascii_lowercase().as_str(), "authorization" | "signature" | "host" | "content-length" | "cookie"))
            .map(|(k, v)| (k.to_ascii_lowercase(), Value::String(v.clone())))
            .collect();
        let mut command = json!({"command": "http", "method": method, "url": url, "headers": headers, "body_base64": b64_encode(body)});
        if refresh {
            command["force_refresh"] = Value::Bool(true);
        }
        let reply = self.exchange(&command)?;
        if let Some(kind) = reply["native_error"].as_str() {
            let stage = reply["stage"].as_str().unwrap_or("request");
            let code = reply["hresult"].as_str().unwrap_or("no code");
            return Err(format!("The Xbox app couldn't send the request ({stage}, {kind} {code}).").into());
        }
        let status = reply["status"].as_u64().ok_or("The Xbox app link answered without a status.")? as u16;
        let headers = reply["headers"]
            .as_object()
            .map(|m| m.iter().filter_map(|(k, v)| Some((k.to_ascii_lowercase(), v.as_str()?.to_owned()))).collect())
            .unwrap_or_default();
        let body = b64_decode(reply["body_base64"].as_str().unwrap_or_default())?;
        Ok(Reply { status, headers, body })
    }

    fn blob_put(&mut self, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<u16> {
        https_put(url, headers, body)
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        let _ = self.writer.write_all(b"{\"command\":\"close\"}\n");
        std::thread::sleep(Duration::from_millis(200));
        let _ = fs::remove_dir_all(&self.session);
    }
}

/// One PUT to an upload address Xbox title storage returned (an Azure blob SAS URL). TLS verified by Windows, no proxy,
/// cookies, redirects or Windows credentials. The caller has already checked the host.
fn https_put(url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<u16> {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::Networking::WinHttp::*, w};
    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    fn handle(raw: *mut std::ffi::c_void) -> Result<Handle> {
        if raw.is_null() { Err("Couldn't reach Xbox cloud storage.".into()) } else { Ok(Handle(raw)) }
    }
    let rest = url.strip_prefix("https://").ok_or("Refused an unexpected upload address.")?;
    let (host, path) = rest.split_at(rest.find('/').ok_or("Refused an unexpected upload address.")?);
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (host, path) = (wide(host), wide(path));
    let mut text = String::new();
    for (k, v) in headers {
        if k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']) {
            return Err("Refused an unexpected upload header.".into());
        }
        text.push_str(&format!("{k}: {v}\r\n"));
    }
    let text = wide(&text);
    let len = u32::try_from(body.len()).map_err(|_| "Upload piece too large.")?;
    let failed = || -> Box<dyn std::error::Error + Send + Sync> { "The upload to Xbox cloud storage failed to connect.".into() };
    unsafe {
        let s = handle(WinHttpOpen(w!("VIceStudio"), WINHTTP_ACCESS_TYPE_NO_PROXY, null(), null(), 0))?;
        if WinHttpSetTimeouts(s.0, 10000, 15000, 60000, 60000) == 0 {
            return Err(failed());
        }
        let c = handle(WinHttpConnect(s.0, host.as_ptr(), 443, 0))?;
        let r = handle(WinHttpOpenRequest(c.0, w!("PUT"), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let disabled = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        let ptr = if len == 0 { null() } else { body.as_ptr().cast() };
        if WinHttpSetOption(r.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const disabled).cast(), 4) == 0
            || WinHttpSendRequest(r.0, text.as_ptr(), (text.len() - 1) as u32, ptr, len, len, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return Err(failed());
        }
        let (mut code, mut n) = (0u32, 4u32);
        if WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut code).cast(), &mut n, null_mut()) == 0 {
            return Err(failed());
        }
        let mut buf = [0u8; 4096];
        while WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0 && n != 0 {}
        Ok(code as u16)
    }
}
