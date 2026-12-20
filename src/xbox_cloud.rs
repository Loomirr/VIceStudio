//! Xbox cloud saves for GTA VI: download them, and send edited ones back, through the Xbox app's sign-in on this PC.
//!
//! Adapted from Save Garage's engine/xbox_cloud (storage.py, backup.py, workspaces.py, uploads.py; Copyright (C) 2026
//! LotteWS, GNU GPL v3). The folders it writes are Save Garage's (downloads/<time> with backup.json, workspace.json and
//! editable/, sent.json after a send), so xbox_backup, xbox_stage and xbox_sync read them unchanged.
//!
//! Requests go only to GTA VI's own Connected Storage for the signed-in account (through the broker, which signs them)
//! and to the single upload address the storage service returns for each new file. Account IDs stay out of messages.
use chrono::{Local, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[cfg(windows)]
#[path = "xbox_cloud_broker.rs"]
pub(crate) mod broker;

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(crate) const GTA6_TITLE_ID: &str = "2035456122";
pub(crate) const GTA6_SCID: &str = "00000000-0000-0000-0000-00007952987a";
pub(crate) const GTA6_PFN: &str = "RockstarGamesInc.28872443D20A7_k2ss7vbb13xte";
const STORAGE: &str = "https://titlestorage.xboxlive.com";
const MAX_REPLY: usize = 64 << 20;
const LOCK_WAITS: [u64; 4] = [30, 30, 60, 60];
const LOCK_MEMORY: i64 = 7 * 24 * 3600;
const BLOCK: usize = 4 << 20;

// ---------------------------------------------------------------- small helpers

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub(crate) fn b64_decode(text: &str) -> Result<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = B64.iter().position(|&b| b == c).ok_or("Invalid base64 from the Xbox app link.")? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

pub(crate) fn random_bytes(n: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
        if unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), n as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } != 0 {
            return Err("No random numbers available.".into());
        }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    }
    Ok(buf)
}

pub(crate) fn random_hex(n: usize) -> Result<String> {
    Ok(random_bytes(n)?.iter().map(|b| format!("{b:02x}")).collect())
}

fn uuid4() -> Result<String> {
    let mut b = random_bytes(16)?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]))
}

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Python's urllib.parse.quote: letters, digits and `_.-~` plus `safe` stay, the rest is %XX.
fn quote(text: &str, safe: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) || safe.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Python's urlencode (quote_plus for each key and value).
fn urlencode(pairs: &[(&str, &str)]) -> String {
    let plus = |s: &str| quote(s, " ").replace(' ', "+");
    pairs.iter().map(|(k, v)| format!("{}={}", plus(k), plus(v))).collect::<Vec<_>>().join("&")
}

/// The same bytes as Python's json.dumps(sort_keys=True, separators=(",", ":"), ensure_ascii=False).
fn canonical(v: &Value) -> Vec<u8> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<_> = m.keys().collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&m[k]))).collect())
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_vec(&sorted(v)).unwrap_or_default()
}

fn now_utc() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string()
}

/// A download folder's name, as Save Garage makes it (xbox_sync's timestamp check).
pub(crate) fn stamp() -> String {
    Local::now().format("%Y-%m-%d_%H-%M-%S_%6f").to_string()
}

fn write_json(path: &Path, v: &Value) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, serde_json::to_vec_pretty(v)?)?;
    Ok(())
}

fn read_json(path: &Path) -> Result<Value> {
    let raw = fs::read(path)?;
    Ok(serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw))?)
}

/// A path inside root from a relative name this module wrote: no climbing, no drive or root.
fn inside(root: &Path, relative: &str) -> Result<PathBuf> {
    if relative.is_empty() || relative.starts_with(['/', '\\']) || relative.contains(':')
        || relative.split(['/', '\\']).any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err("A file path escapes the download folder.".into());
    }
    Ok(root.join(relative))
}

fn new_file(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

// ---------------------------------------------------------------- wire

pub(crate) struct Reply {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Result<Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// How requests leave this PC: `signed` through the Xbox app's sign-in (only titlestorage), `blob_put` directly to
/// an upload address. Tests use an in-memory cloud.
pub(crate) trait Wire {
    fn signed(&mut self, method: &str, url: &str, headers: &[(String, String)], body: &[u8], refresh: bool) -> Result<Reply>;
    fn blob_put(&mut self, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<u16>;
}

#[derive(Debug)]
pub(crate) struct ServiceError {
    pub stage: &'static str,
    pub status: u16,
    pub code: Option<String>,
    pub retry_after: Option<f64>,
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match (self.stage, self.status) {
            ("AcquireLock", 409) => write!(f, "GTA VI's cloud saves are in use on another device. Fully quit GTA VI on your Xbox, wait for it to sync, then try again."),
            ("UpdateSavedGame", 412) => write!(f, "The Xbox cloud save changed while sending. Nothing more was written. Download again before editing."),
            (_, 401 | 403) => write!(f, "Xbox Live refused the Xbox app's sign-in ({}). Open the Xbox app, check the account, then try again.", self.stage),
            (_, 404) if self.stage == "ListContainers" => write!(f, "The Xbox app's account has no GTA VI cloud saves. Check the Xbox app is signed in to the account you play GTA VI on, or save on the Xbox and let it sync."),
            _ => write!(f, "{}: Xbox cloud storage answered HTTP {}{}.", self.stage, self.status, self.code.as_ref().map(|c| format!(", code {c}")).unwrap_or_default()),
        }
    }
}
impl std::error::Error for ServiceError {}

fn service_error(stage: &'static str, r: &Reply) -> ServiceError {
    let code = r.json().ok().and_then(|p| {
        ["code", "Code", "XErr", "error"].iter().find_map(|k| match &p[k] {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    });
    let code = code
        .or_else(|| r.header("x-ms-error-code").or(r.header("x-err")).map(str::to_owned))
        .filter(|c| c.len() <= 80 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)));
    let retry_after = r.header("retry-after").and_then(|s| s.trim().parse().ok()).filter(|s: &f64| (0.0..=86400.0).contains(s));
    ServiceError { stage, status: r.status, code, retry_after }
}

/// An upload address must be an Azure storage blob over HTTPS on the default port, with a plain path.
fn blob_address(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let Some(slash) = rest.find('/') else { return false };
    let (host, path) = rest.split_at(slash);
    let path = path.split('?').next().unwrap_or_default().to_ascii_lowercase();
    let account = host.to_ascii_lowercase();
    let Some(account) = account.strip_suffix(".blob.core.windows.net") else { return false };
    (3..=24).contains(&account.len())
        && account.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && !url.contains(['\\', '#', ' ', '\t', '\r', '\n', '@'])
        && !["..", "//", "%2e", "%2f", "%5c", "%00"].iter().any(|bad| path.contains(bad))
}

// ---------------------------------------------------------------- manifests

/// A container's file list, as [(name, atom)], whichever shape the service gave (a name→atom map or a list).
pub(crate) fn atoms_of(manifest: &Value) -> Result<Vec<(String, String, Option<u64>)>> {
    let raw = manifest.get("atoms").or_else(|| manifest.get("Atoms")).ok_or("Unknown manifest shape from Xbox cloud storage.")?;
    let mut out = Vec::new();
    match raw {
        Value::Object(m) => {
            for (name, atom) in m {
                out.push((name.clone(), atom.as_str().unwrap_or_default().to_owned(), None));
            }
        }
        Value::Array(list) => {
            for item in list {
                let name = item.get("name").or_else(|| item.get("Name")).and_then(Value::as_str).unwrap_or_default();
                let atom = item.get("atom").or_else(|| item.get("Atom")).and_then(Value::as_str).unwrap_or_default();
                let size = item.get("size").or_else(|| item.get("Size")).and_then(Value::as_u64);
                out.push((name.to_owned(), atom.to_owned(), size));
            }
        }
        _ => return Err("Unknown manifest shape from Xbox cloud storage.".into()),
    }
    let mut names = BTreeSet::new();
    for (name, atom, _) in &out {
        if name.is_empty() || !names.insert(name.clone()) {
            return Err("A cloud save lists a missing or duplicate file name.".into());
        }
        let id = atom.strip_suffix(",binary").unwrap_or(atom);
        let ok = id.len() == 36 && id.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
        if !ok {
            return Err("A cloud save lists an invalid file identifier.".into());
        }
    }
    Ok(out)
}

fn reference_fingerprint(manifest: &Value) -> Result<String> {
    let mut pairs: Vec<_> = atoms_of(manifest)?.into_iter().map(|(n, a, _)| json!([n, a])).collect();
    pairs.sort_by(|a, b| canonical(a).cmp(&canonical(b)));
    Ok(sha(&canonical(&Value::Array(pairs))))
}

/// The manifest with only the replaced files' references (and sizes) changed; every other field kept as it was.
fn rebuild_manifest(manifest: &Value, replacements: &BTreeMap<String, (String, u64)>) -> Result<Value> {
    let mut out = manifest.clone();
    let key = if out.get("atoms").is_some() { "atoms" } else { "Atoms" };
    let mut found = BTreeSet::new();
    match &mut out[key] {
        Value::Object(m) => {
            for (name, (atom, _)) in replacements {
                let slot = m.get_mut(name).ok_or("A send would add a file the cloud save doesn't have.")?;
                *slot = Value::String(atom.clone());
                found.insert(name.clone());
            }
        }
        Value::Array(list) => {
            for item in list.iter_mut() {
                let name = item.get("name").or_else(|| item.get("Name")).and_then(Value::as_str).unwrap_or_default().to_owned();
                if let Some((atom, size)) = replacements.get(&name) {
                    let a = if item.get("Atom").is_some() { "Atom" } else { "atom" };
                    let s = if item.get("Size").is_some() { "Size" } else { "size" };
                    item[a] = Value::String(atom.clone());
                    item[s] = json!(size);
                    found.insert(name);
                }
            }
        }
        _ => return Err("Unknown manifest shape from Xbox cloud storage.".into()),
    }
    if found.len() != replacements.len() {
        return Err("A send would add a file the cloud save doesn't have.".into());
    }
    atoms_of(&out)?;
    Ok(out)
}

// ---------------------------------------------------------------- storage

pub(crate) struct Storage<'w> {
    wire: &'w mut dyn Wire,
    xuid: String,
    root: String,
    lock_ext: Option<String>,
    lock_file: Option<PathBuf>,
    pub sleep: fn(u64),
}

fn real_sleep(seconds: u64) {
    std::thread::sleep(std::time::Duration::from_secs(seconds));
}

impl<'w> Storage<'w> {
    pub fn new(wire: &'w mut dyn Wire, xuid: &str, lock_file: Option<PathBuf>) -> Result<Self> {
        if xuid.is_empty() || !xuid.bytes().all(|b| b.is_ascii_digit()) {
            return Err("No verified Xbox account.".into());
        }
        let root = format!("{STORAGE}/connectedstorage/users/xuid({xuid})/scids/{GTA6_SCID}");
        Ok(Self { wire, xuid: xuid.into(), root, lock_ext: None, lock_file, sleep: real_sleep })
    }

    pub fn target(&self) -> Value {
        json!({"name": "Grand Theft Auto VI", "title_id": GTA6_TITLE_ID, "scid": GTA6_SCID, "pfn": GTA6_PFN,
               "xuid": self.xuid, "raw_titlehub_entry": {}})
    }

    /// One Connected Storage request. Reads (`retry`) are asked again when the service is busy; any request is asked
    /// again once with a renewed sign-in when Xbox Live says the sign-in ran out (401).
    fn call(&mut self, method: &str, suffix: &str, stage: &'static str, body: Option<&Value>, expected: &[u16], retry: bool, extra: &[(&str, &str)]) -> Result<Reply> {
        let url = format!("{}{}", self.root, suffix);
        let payload = body.map(serde_json::to_vec).transpose()?.unwrap_or_default();
        let mut headers: Vec<(String, String)> = vec![
            ("x-xbl-contract-version".into(), "107".into()),
            ("accept".into(), "application/json, */*".into()),
            ("accept-language".into(), "en-US".into()),
            ("x-xbl-pfn".into(), GTA6_PFN.into()),
            ("accept-encoding".into(), "identity".into()),
            ("ms-cv".into(), format!("{}.0", b64_encode(&random_bytes(16)?).trim_end_matches('='))),
        ];
        if body.is_some() {
            headers.push(("content-type".into(), "application/json".into()));
        }
        if let Some(ext) = &self.lock_ext {
            headers.push(("x-xbl-lock-ext".into(), ext.clone()));
        }
        headers.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let mut refresh = false;
        let mut busy = 0;
        loop {
            let r = self.wire.signed(method, &url, &headers, &payload, refresh)?;
            if r.body.len() > MAX_REPLY {
                return Err("Xbox cloud storage answered with too much data.".into());
            }
            if expected.contains(&r.status) {
                return Ok(r);
            }
            if r.status == 401 && !refresh {
                refresh = true;
                continue;
            }
            if retry && matches!(r.status, 429 | 500 | 502 | 503 | 504) && busy < 2 {
                let wait = r.header("retry-after").and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(1.0);
                if wait > 30.0 {
                    return Err(Box::new(service_error(stage, &r)));
                }
                busy += 1;
                (self.sleep)(wait.ceil().max(1.0) as u64);
                continue;
            }
            return Err(Box::new(service_error(stage, &r)));
        }
    }

    /// Every container in the cloud's list, page by page; container-index.json keeps the pages as they came.
    pub fn list_containers(&mut self) -> Result<(Vec<Value>, Vec<Value>)> {
        let (mut pages, mut containers, mut seen) = (vec![], vec![], BTreeSet::new());
        let mut by_name: BTreeMap<String, Value> = BTreeMap::new();
        let mut token: Option<String> = None;
        for _ in 0..1000 {
            let mut query = vec![("maxItems", "100")];
            if let Some(t) = &token {
                query.push(("continuationToken", t));
            }
            let r = self.call("GET", &format!("?{}", urlencode(&query)), "ListContainers", None, &[200], true, &[])?;
            let p = r.json()?;
            pages.push(json!({"payload": p, "raw_body_hex": r.body.iter().map(|b| format!("{b:02x}")).collect::<String>()}));
            let batch = p["blobs"].as_array().ok_or("The cloud's container list has no entries array.")?;
            for c in batch {
                let name = c["fileName"].as_str().filter(|n| !n.is_empty()).ok_or("A cloud container has no file name.")?;
                if let Some(old) = by_name.get(name) {
                    if canonical(old) == canonical(c) {
                        continue;
                    }
                    return Err(format!("{name}: the Xbox cloud lists two different saves with this name. Nothing was guessed.").into());
                }
                by_name.insert(name.into(), c.clone());
                containers.push(c.clone());
            }
            match p["pagingInfo"]["continuationToken"].as_str().filter(|t| !t.is_empty()) {
                None => return Ok((containers, pages)),
                Some(t) if !seen.insert(t.to_owned()) => return Err("The cloud repeated a page of its container list.".into()),
                Some(t) => token = Some(t.to_owned()),
            }
        }
        Err("The cloud's container list has too many pages.".into())
    }

    pub fn manifest(&mut self, filename: &str) -> Result<(Value, Reply)> {
        let r = self.call("GET", &format!("/{}", quote(filename, ",._-")), "ReadManifest", None, &[200], true, &[])?;
        let p = r.json()?;
        atoms_of(&p)?;
        Ok((p, r))
    }

    pub fn download(&mut self, atom: &str) -> Result<Vec<u8>> {
        let id = if atom.contains(',') { atom.to_owned() } else { format!("{atom},binary") };
        Ok(self.call("GET", &format!("/{}", quote(&id, ",-")), "DownloadAtom", None, &[200], true, &[])?.body)
    }

    fn upload_atom(&mut self, atom: &str, data: &[u8]) -> Result<()> {
        let r = self.call("POST", &format!("/atoms/{atom}"), "GetBlobUri", Some(&json!({"size": data.len()})), &[200, 201], false, &[])?;
        let p = r.json()?;
        let uri = p.get("blobUri").or_else(|| p.get("BlobUri")).and_then(Value::as_str).unwrap_or_default().to_owned();
        if !blob_address(&uri) {
            return Err("Xbox cloud storage gave an unexpected upload address. Nothing was sent.".into());
        }
        let mut ids = vec![];
        for (index, chunk) in data.chunks(BLOCK).enumerate() {
            let id = b64_encode(&(index as u32).to_le_bytes());
            let sep = if uri.contains('?') { "&" } else { "?" };
            let url = format!("{uri}{sep}{}", urlencode(&[("comp", "block"), ("blockid", &id)]));
            let mut tries = 0;
            loop {
                let status = self.wire.blob_put(&url, &[("Content-Type", "application/octet-stream"), ("x-ms-blob-type", "BlockBlob")], chunk);
                let again = match &status {
                    Ok(s) => matches!(s, 429 | 500 | 502 | 503 | 504),
                    Err(_) => true,
                };
                match status {
                    Ok(200 | 201) => break,
                    _ if again && tries < 2 => {
                        tries += 1;
                        (self.sleep)(tries);
                    }
                    Ok(s) => return Err(format!("UploadBlocks: the upload address answered HTTP {s}.").into()),
                    Err(e) => return Err(e),
                }
            }
            ids.push(id);
        }
        self.call("POST", &format!("/atoms/{atom}?commit=true"), "CommitAtom", Some(&json!({"blockIds": ids, "size": data.len()})), &[200, 201, 204], false, &[])?;
        Ok(())
    }

    fn update(&mut self, container: &Value, manifest: &Value, etag: &str) -> Result<()> {
        let name = container["fileName"].as_str().unwrap_or_default();
        if !name.to_ascii_lowercase().ends_with(",savedgame") {
            return Err("This cloud container doesn't use the save format VIce can update.".into());
        }
        let name = &name[..name.len() - ",savedGame".len()];
        let display = container["displayName"].as_str().unwrap_or(name);
        let query = urlencode(&[("clientFileTime", &now_utc()), ("displayName", display)]);
        let wire = json!({"atoms": atoms_of(manifest)?.into_iter().map(|(n, a, _)| json!({"name": n, "atom": a.split(',').next().unwrap_or_default()})).collect::<Vec<_>>()});
        self.call("PUT", &format!("/savedgames/{}?{query}", quote(name, "")), "UpdateSavedGame", Some(&wire), &[200, 201, 204], false, &[("If-Match", etag)])?;
        Ok(())
    }

    // The cloud's lock. A send takes it (PUT /lock with our own id in x-xbl-lock-ext) and gives it back (DELETE /lock).
    // The id is kept on disk from before the PUT until a DELETE is answered, so a send that never got its answer gives
    // that lock back next time.
    fn lock_key(&self) -> String {
        format!("{}/{}", self.xuid, GTA6_SCID)
    }
    fn locks(&self) -> serde_json::Map<String, Value> {
        self.lock_file.as_ref().and_then(|p| read_json(p).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
    }
    fn write_locks(&self, data: serde_json::Map<String, Value>) {
        if let Some(p) = &self.lock_file {
            let _ = write_json(p, &Value::Object(data));
        }
    }
    fn remembered_lock(&self) -> Option<(String, bool)> {
        let e = self.locks().get(&self.lock_key())?.clone();
        let ext = e["ext"].as_str()?.to_owned();
        let since = e["since"].as_i64()?;
        (ext.len() == 24 && Utc::now().timestamp() - since <= LOCK_MEMORY).then(|| (ext, e["uploaded"] == true))
    }
    fn remember_lock(&self, ext: &str, uploaded: bool) {
        let mut data = self.locks();
        let old = data.get(&self.lock_key()).cloned().unwrap_or(Value::Null);
        let same = old["ext"].as_str() == Some(ext);
        let since = if same { old["since"].as_i64().unwrap_or(Utc::now().timestamp()) } else { Utc::now().timestamp() };
        data.insert(self.lock_key(), json!({"ext": ext, "since": since, "uploaded": uploaded || (same && old["uploaded"] == true)}));
        self.write_locks(data);
    }
    fn forget_lock(&self) {
        let mut data = self.locks();
        if data.remove(&self.lock_key()).is_some() {
            self.write_locks(data);
        }
    }

    fn acquire_lock(&mut self) -> Result<()> {
        let left = self.remembered_lock();
        let ext = match &left {
            Some((ext, _)) => ext.clone(),
            None => b64_encode(&random_bytes(16)?),
        };
        self.lock_ext = Some(ext.clone());
        self.remember_lock(&ext, false);
        let query = urlencode(&[("friendlyName", "VIce Studio")]);
        match self.call("PUT", &format!("/lock?{query}"), "AcquireLock", None, &[200, 201], false, &[("x-xbl-lock-ver", "1")]) {
            Ok(_) => Ok(()),
            Err(e) => {
                if e.downcast_ref::<ServiceError>().is_some() {
                    self.lock_ext = None;
                    if left.is_none() {
                        self.forget_lock();
                    }
                }
                Err(e)
            }
        }
    }

    fn release_lock(&mut self, uploaded: bool) -> Result<()> {
        let mut uploaded = uploaded;
        if let Some(ext) = self.lock_ext.clone() {
            self.remember_lock(&ext, uploaded);
            uploaded |= self.remembered_lock().is_some_and(|(_, u)| u);
        }
        let mut result = Ok(());
        for attempt in 0..2 {
            let r = self.call("DELETE", &format!("/lock?newSavesUploaded={uploaded}"), "ReleaseLock", None, &[200, 204], false, &[]);
            match r {
                Ok(_) => {
                    self.forget_lock();
                    result = Ok(());
                    break;
                }
                Err(e) => {
                    let answered = e.downcast_ref::<ServiceError>().is_some_and(|s| s.status != 429 && !(500..=599).contains(&s.status));
                    if answered {
                        self.forget_lock();
                    }
                    result = Err(e);
                    if answered || attempt == 1 {
                        break;
                    }
                    (self.sleep)(1);
                }
            }
        }
        self.lock_ext = None;
        result
    }

    fn release_leftover(&mut self) {
        if let Some((ext, uploaded)) = self.remembered_lock() {
            self.lock_ext = Some(ext);
            let _ = self.release_lock(uploaded);
        }
    }

    /// Takes the lock, waiting up to three minutes while another device (the Xbox, with GTA VI running) holds it.
    fn take_lock(&mut self, progress: &mut dyn FnMut(&str)) -> Result<()> {
        for attempt in 0..=LOCK_WAITS.len() {
            match self.acquire_lock() {
                Ok(()) => return Ok(()),
                Err(e) => {
                    let Some(s) = e.downcast_ref::<ServiceError>() else { return Err(e) };
                    if s.status != 409 || attempt == LOCK_WAITS.len() {
                        return Err(e);
                    }
                    let wait = s.retry_after.map_or(LOCK_WAITS[attempt], |a| (a.ceil() as u64).clamp(5, 120));
                    progress(&format!("GTA VI's cloud saves are in use on another device. Waiting {wait} s (try {} of {})…", attempt + 1, LOCK_WAITS.len()));
                    (self.sleep)(wait);
                }
            }
        }
        unreachable!()
    }
}

// ---------------------------------------------------------------- download

fn safe_name(value: &str) -> String {
    let mut name: String = value.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    name = name.trim_matches([' ', '.']).chars().take(100).collect();
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0');
    if name.is_empty() || reserved { format!("file_{name}") } else { name }
}

/// Downloads every GTA VI cloud container into `out` (which must not exist yet), in Save Garage's backup layout.
/// Refuses a set that changed while it was read.
pub(crate) fn backup(storage: &mut Storage, out: &Path) -> Result<Value> {
    fs::create_dir_all(out.parent().ok_or("No download folder.")?)?;
    fs::create_dir(out)?;
    let target = storage.target();
    let mut inventory = serde_json::Map::new();
    let mut save = |relative: &str, data: &[u8]| -> Result<()> {
        new_file(&inside(out, relative)?, data)?;
        inventory.insert(relative.into(), json!({"size": data.len(), "sha256": sha(data)}));
        Ok(())
    };
    save("title_metadata.json", &serde_json::to_vec_pretty(&target)?)?;
    let (containers, pages) = storage.list_containers()?;
    save("container-index.json", &serde_json::to_vec_pretty(&pages)?)?;
    let mut records = vec![];
    for (index, container) in containers.iter().enumerate() {
        let filename = container["fileName"].as_str().unwrap_or_default().to_owned();
        let named = |e: Box<dyn std::error::Error + Send + Sync>, what: &str| -> Box<dyn std::error::Error + Send + Sync> {
            format!("{e} (in {filename}, container {} of {}, {what})", index + 1, containers.len()).into()
        };
        let (manifest, response) = storage.manifest(&filename).map_err(|e| named(e, "its file list"))?;
        let prefix = format!("containers/{index:04}");
        let manifest_path = format!("{prefix}/manifest.raw.json");
        save(&manifest_path, &response.body)?;
        let etag = response.header("etag").map(str::to_owned).or_else(|| container["etag"].as_str().map(str::to_owned));
        let mut atoms = vec![];
        let listed = atoms_of(&manifest)?;
        for (ai, (name, atom, size)) in listed.iter().enumerate() {
            let data = storage.download(atom).map_err(|e| named(e, &format!("piece {} of {} ({name})", ai + 1, listed.len())))?;
            if size.is_some_and(|s| s != data.len() as u64) {
                return Err("A downloaded file's size differs from the cloud's list. The download is incomplete.".into());
            }
            let relative = format!("{prefix}/atoms/{ai:04}.bin");
            save(&relative, &data)?;
            atoms.push(json!({"name": name, "atom": atom, "path": relative, "size": data.len(), "sha256": sha(&data)}));
        }
        let (again, rr) = storage.manifest(&filename).map_err(|e| named(e, "its file list, read again"))?;
        if canonical(&again) != canonical(&manifest) || matches!((&etag, rr.header("etag")), (Some(a), Some(b)) if a != b) {
            return Err("A cloud save changed while downloading. Quit GTA VI on the Xbox, let it sync, and download again.".into());
        }
        records.push(json!({"container": container, "manifest_path": manifest_path, "etag": etag,
                            "manifest_fingerprint": reference_fingerprint(&manifest)?, "atoms": atoms}));
    }
    let (latest, _) = storage.list_containers()?;
    if latest.iter().map(canonical).collect::<Vec<_>>() != containers.iter().map(canonical).collect::<Vec<_>>() {
        return Err("The cloud's save list changed while downloading. Quit GTA VI on the Xbox and download again.".into());
    }
    let result = json!({"schema": 1, "complete": true, "created_utc": now_utc(), "target": target,
                        "environment": "microsoft-live", "containers": records, "files": inventory});
    new_file(&out.join("backup.json"), &serde_json::to_vec_pretty(&result)?)?;
    verify(out)?;
    Ok(result)
}

/// Checks every file of a download against its backup.json.
pub(crate) fn verify(root: &Path) -> Result<Value> {
    let b = read_json(&root.join("backup.json"))?;
    if b["schema"] != 1 || b["complete"] != true {
        return Err("This Xbox download is incomplete.".into());
    }
    for (relative, item) in b["files"].as_object().ok_or("This Xbox download has no file list.")? {
        let raw = fs::read(inside(root, relative)?)?;
        if Some(raw.len() as u64) != item["size"].as_u64() || item["sha256"].as_str() != Some(&sha(&raw)) {
            return Err(format!("A file of this Xbox download changed: {relative}").into());
        }
    }
    if read_json(&root.join("title_metadata.json"))? != b["target"] {
        return Err("This Xbox download's account details changed.".into());
    }
    Ok(b)
}

/// Makes the editable copy next to a fresh download (workspace.json and editable/), as Save Garage does.
pub(crate) fn create_workspace(root: &Path) -> Result<()> {
    let b = verify(root)?;
    let mut entries = vec![];
    for (i, c) in b["containers"].as_array().into_iter().flatten().enumerate() {
        let label = c["container"]["displayName"].as_str().or(c["container"]["fileName"].as_str()).unwrap_or_default();
        let mut files = vec![];
        for (j, a) in c["atoms"].as_array().into_iter().flatten().enumerate() {
            let name = a["name"].as_str().unwrap_or_default();
            let relative = format!("editable/{i:04}-{}/{j:04}-{}", safe_name(label), safe_name(name));
            new_file(&inside(root, &relative)?, &fs::read(inside(root, a["path"].as_str().unwrap_or_default())?)?)?;
            files.push(json!({"name": name, "path": relative}));
        }
        entries.push(json!({"name": c["container"]["fileName"], "files": files}));
    }
    let workspace = json!({"schema": 1, "backup_sha256": sha(&fs::read(root.join("backup.json"))?), "target": b["target"], "containers": entries});
    new_file(&root.join("workspace.json"), &serde_json::to_vec_pretty(&workspace)?)?;
    Ok(())
}

/// A complete download into `<data>/downloads/<time>`: it appears under its final name only once it is complete.
pub(crate) fn download(storage: &mut Storage, data: &Path) -> Result<PathBuf> {
    download_marked(storage, data, None)
}

fn download_marked(storage: &mut Storage, data: &Path, sent: Option<&Value>) -> Result<PathBuf> {
    let downloads = data.join("downloads");
    let incoming = downloads.join(format!(".incoming-{}", random_hex(8)?));
    let made = backup(storage, &incoming).and_then(|_| create_workspace(&incoming)).and_then(|_| match sent {
        Some(v) => Ok(fs::write(incoming.join("sent.json"), serde_json::to_vec(v)?)?),
        None => Ok(()),
    });
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&incoming);
        return Err(e);
    }
    let folder = downloads.join(stamp());
    fs::rename(&incoming, &folder)?;
    Ok(folder)
}

// ---------------------------------------------------------------- send

struct Change {
    name: String,
    data: Vec<u8>,
    atom: String,
}

struct Planned {
    name: String,
    changes: Vec<Change>,
}

/// What a send would write: the editable files that differ from the download, per container.
/// `resend` names one container whose files are sent again unchanged (the live send test: every write step, no new
/// save contents).
fn plan(batch: &Path, resend: Option<&str>) -> Result<(Value, Vec<Planned>)> {
    let b = verify(batch)?;
    let w = read_json(&batch.join("workspace.json"))?;
    if w["schema"] != 1 || w["target"] != b["target"] || w["backup_sha256"].as_str() != Some(&sha(&fs::read(batch.join("backup.json"))?)) {
        return Err("The editable files don't belong to this download.".into());
    }
    let originals: BTreeMap<&str, &Value> = b["containers"].as_array().into_iter().flatten()
        .filter_map(|c| Some((c["container"]["fileName"].as_str()?, c))).collect();
    let mut planned = vec![];
    for container in w["containers"].as_array().into_iter().flatten() {
        let name = container["name"].as_str().unwrap_or_default();
        let original = originals.get(name).ok_or("The editable files list a save the download doesn't have.")?;
        let mut changes = vec![];
        for f in container["files"].as_array().into_iter().flatten() {
            let fname = f["name"].as_str().unwrap_or_default();
            let path = f["path"].as_str().unwrap_or_default();
            if !path.starts_with("editable/") {
                return Err("An editable file path is invalid.".into());
            }
            let atom = original["atoms"].as_array().into_iter().flatten().find(|a| a["name"] == fname)
                .ok_or("An editable file isn't in the download.")?;
            let raw = fs::read(inside(batch, path)?)?;
            if atom["sha256"].as_str() == Some(&sha(&raw)) && resend != Some(name) {
                continue;
            }
            changes.push(Change { name: fname.into(), data: raw, atom: format!("{},binary", uuid4()?.to_ascii_uppercase()) });
        }
        if !changes.is_empty() {
            if !name.to_ascii_lowercase().ends_with(",savedgame") {
                return Err("This cloud container doesn't use the save format VIce can update.".into());
            }
            planned.push(Planned { name: name.into(), changes });
        }
    }
    if planned.is_empty() {
        return Err("Nothing to send: no story slot differs from the download. Stage your edits first.".into());
    }
    Ok((b, planned))
}

fn find<'a>(backup: &'a Value, name: &str, cloud: bool) -> Result<&'a Value> {
    let all = backup["containers"].as_array().ok_or("A download has no container list.")?;
    let exact: Vec<_> = all.iter().filter(|c| c["container"]["fileName"] == name).collect();
    let folded: Vec<_> = all.iter().filter(|c| c["container"]["fileName"] != name
        && c["container"]["fileName"].as_str().is_some_and(|n| n.to_lowercase() == name.to_lowercase())).collect();
    match (exact.len(), folded.len()) {
        (1, 0) => Ok(exact[0]),
        (0, 1) if cloud => Ok(folded[0]),
        (0, 0) if cloud => Err(format!("{name} is no longer in the Xbox cloud. It may have been deleted or saved again under another name. Download again.").into()),
        _ => Err(format!("{name}: more than one cloud save matches this name. Nothing was guessed.").into()),
    }
}

/// Sends a download's edited story files back to Xbox cloud storage, then reads them back to check them. The result
/// is a new download folder (the cloud as read back), with sent.json, so VIce's return check can compare it.
///
/// Before writing, it takes the cloud's lock, downloads a fresh backup to `<data>/transfers/<id>/before-upload`, and
/// refuses if any edited save changed in the cloud since the download. Only edited files are replaced.
pub(crate) fn send(storage: &mut Storage, data: &Path, batch: &Path, progress: &mut dyn FnMut(&str)) -> Result<PathBuf> {
    send_with(storage, data, batch, progress, None)
}

fn send_with(storage: &mut Storage, data: &Path, batch: &Path, progress: &mut dyn FnMut(&str), resend: Option<&str>) -> Result<PathBuf> {
    let (source, planned) = plan(batch, resend)?;
    if source["target"]["xuid"].as_str() != Some(&storage.xuid) {
        return Err("The Xbox app is signed in to a different account than this download's.".into());
    }
    let id = random_hex(16)?;
    let transfer = data.join("transfers").join(&id);
    fs::create_dir_all(&transfer)?;
    let mut journal = json!({"schema": 1, "from": batch.file_name().and_then(|n| n.to_str()), "startedAt": now_utc(),
                             "outcome": "in-progress", "containers": [], "events": []});
    let record = |journal: &mut Value, stage: &str| {
        journal["events"].as_array_mut().map(|e| e.push(json!({"time": now_utc(), "stage": stage})));
        journal["stage"] = json!(stage);
        let _ = write_json(&transfer.join("journal.json"), journal);
    };
    record(&mut journal, "Preflight");
    storage.release_leftover();
    progress("Taking the cloud's lock…");
    let taken = storage.take_lock(progress);
    if let Err(e) = taken {
        journal["outcome"] = json!("not-written");
        record(&mut journal, "AcquireLockFailed");
        if storage.lock_ext.is_some() {
            let _ = storage.release_lock(false);
        }
        return Err(e);
    }
    record(&mut journal, "AcquireLock");
    let mut written = false;
    let result = (|| -> Result<()> {
        progress("Backing up the cloud before writing…");
        let fresh = backup(storage, &transfer.join("before-upload"))?;
        record(&mut journal, "IndependentBackupVerified");
        let existing: BTreeSet<String> = fresh["containers"].as_array().into_iter().flatten()
            .flat_map(|c| c["atoms"].as_array().into_iter().flatten())
            .filter_map(|a| Some(a["atom"].as_str()?.split(',').next()?.to_ascii_lowercase())).collect();
        let mut checked = vec![];
        for entry in &planned {
            let before = find(&fresh, &entry.name, true)?;
            let old = find(&source, &entry.name, false)?;
            let names = |c: &Value| c["atoms"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(str::to_owned)).collect::<BTreeSet<_>>();
            if names(before) != names(old) {
                return Err("The cloud save's file set differs from the download. Download again.".into());
            }
            let original = read_json(&inside(batch, old["manifest_path"].as_str().unwrap_or_default())?)?;
            let latest = read_json(&inside(&transfer.join("before-upload"), before["manifest_path"].as_str().unwrap_or_default())?)?;
            if before["etag"].as_str().is_none() || before["etag"] != old["etag"] || canonical(&original) != canonical(&latest) {
                return Err("The cloud save changed since this download (the game saved or synced). Download again before editing.".into());
            }
            if entry.changes.iter().any(|c| existing.contains(&c.atom.split(',').next().unwrap_or_default().to_ascii_lowercase())) {
                return Err("A new file identifier clashes with the cloud. Try again.".into());
            }
            checked.push(before.clone());
        }
        for (entry, before) in planned.iter().zip(&checked) {
            let name = before["container"]["fileName"].as_str().unwrap_or_default().to_owned();
            let etag = before["etag"].as_str().unwrap_or_default().to_owned();
            progress(&format!("Sending {name}…"));
            let (current, response) = storage.manifest(&name)?;
            let old = read_json(&inside(&transfer.join("before-upload"), before["manifest_path"].as_str().unwrap_or_default())?)?;
            if canonical(&current) != canonical(&old) || response.header("etag").unwrap_or(&etag) != etag {
                return Err("The cloud save changed during the send. No further save was written.".into());
            }
            let mut replacements = BTreeMap::new();
            for c in &entry.changes {
                storage.upload_atom(c.atom.split(',').next().unwrap_or_default(), &c.data)?;
                replacements.insert(c.name.clone(), (c.atom.clone(), c.data.len() as u64));
            }
            record(&mut journal, "FilesUploaded");
            let intended = rebuild_manifest(&current, &replacements)?;
            let (again, rr) = storage.manifest(&name)?;
            if canonical(&again) != canonical(&current) || rr.header("etag").is_some_and(|e| e != etag) {
                return Err("The cloud save changed while preparing files. Its file list wasn't updated.".into());
            }
            let mut expected: BTreeMap<String, (u64, String)> = before["atoms"].as_array().into_iter().flatten()
                .filter_map(|a| Some((a["name"].as_str()?.to_owned(), (a["size"].as_u64()?, a["sha256"].as_str()?.to_owned())))).collect();
            for c in &entry.changes {
                expected.insert(c.name.clone(), (c.data.len() as u64, sha(&c.data)));
            }
            journal["containers"].as_array_mut().map(|l| l.push(json!({"name": name, "state": "index-update-started", "intended": intended})));
            record(&mut journal, "BeforeUpdateSavedGame");
            written = true;
            storage.update(&before["container"], &intended, &etag)?;
            record(&mut journal, "UpdateSavedGame");
            progress(&format!("Reading {name} back…"));
            let (returned, _) = storage.manifest(&name)?;
            if reference_fingerprint(&returned)? != reference_fingerprint(&intended)? {
                return Err("The cloud's file list after the send isn't the one sent.".into());
            }
            for (fname, atom, _) in atoms_of(&returned)? {
                let raw = storage.download(&atom)?;
                if expected.get(&fname) != Some(&(raw.len() as u64, sha(&raw))) {
                    return Err("A file read back from the cloud differs from the one sent.".into());
                }
            }
            if let Some(last) = journal["containers"].as_array_mut().and_then(|l| l.last_mut()) {
                last["state"] = json!("verified");
            }
            record(&mut journal, "CloudReadbackVerified");
        }
        Ok(())
    })();
    let released = storage.release_lock(written);
    record(&mut journal, if released.is_ok() { "ReleaseLock" } else { "ReleaseLockFailed" });
    if let Err(e) = result {
        journal["outcome"] = json!(if written { "partial-or-uncertain" } else { "not-written" });
        record(&mut journal, "Failed");
        let kept = transfer.join("before-upload");
        return Err(if written {
            format!("{e} The send may be partly written. A backup of the cloud from just before it is in {}.", crate::privacy::path(&kept)).into()
        } else {
            format!("{e} Nothing was written to the Xbox cloud.").into()
        });
    }
    journal["outcome"] = json!("verified");
    record(&mut journal, "Verified");
    progress("Sent and verified. Downloading the cloud as it is now…");
    let from = batch.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let after = download_marked(storage, data, Some(&json!({"restore": false, "from": from})))?;
    record(&mut journal, "Complete");
    Ok(after)
}

/// Signs in through the Xbox app (a broker for this call only) and runs `job` against GTA VI's cloud storage.
pub(crate) fn with_xbox<T>(job: impl FnOnce(&mut Storage, &Path) -> Result<T>) -> Result<T> {
    let data = data_dir()?;
    let mut link = broker::Broker::start(&data, GTA6_SCID)?;
    let xuid = link.xuid.clone();
    let mut storage = Storage::new(&mut link, &xuid, Some(data.join("locks.json")))?;
    job(&mut storage, &data)
}

/// VIce's own data folder for Xbox cloud saves (next to the program, under Local, like the ASAV reference).
pub(crate) fn data_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().ok_or("No program folder.")?.join("Local").join("xbox-cloud"))
}

#[cfg(test)]
#[path = "xbox_cloud_tests.rs"]
mod tests;
