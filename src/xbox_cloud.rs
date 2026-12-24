//! GTA VI saves in the signed-in user's Xbox cloud storage (Connected Storage, contract 107):
//! full verified downloads with an editable copy, and sending edited files back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(crate) const TITLE_NAME: &str = "Grand Theft Auto VI";
pub(crate) const TITLE_ID: u64 = 2035456122;
pub(crate) const SCID: &str = "00000000-0000-0000-0000-00007952987a";
pub(crate) const PFN: &str = "RockstarGamesInc.28872443D20A7_k2ss7vbb13xte";
const HOST_BASE: &str = "https://titlestorage.xboxlive.com/connectedstorage/users";
const BLOCK_SIZE: usize = 4 * 1024 * 1024;
const LOCK_MAX_AGE_SECS: i64 = 7 * 24 * 3600;
const MAX_LIST_PAGES: usize = 1000;

// == transport ==

/// One HTTP answer. Header names are lowercase.
pub(crate) struct Reply {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

/// What `Storage` needs from the network.
pub(crate) trait Transport {
    fn xuid(&self) -> String;
    /// A request signed with the user's Xbox sign-in. HTTP error statuses are `Ok`.
    fn signed(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
        refresh: bool,
    ) -> Result<Reply>;
    /// A plain unsigned PUT (blob blocks). Returns the status.
    fn put_blob(&mut self, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<u16>;
}

#[cfg(windows)]
struct LinkTransport(crate::xbox_link::XboxLink);

#[cfg(windows)]
impl Transport for LinkTransport {
    fn xuid(&self) -> String {
        self.0.xuid.clone()
    }
    fn signed(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
        refresh: bool,
    ) -> Result<Reply> {
        let r = self.0.send(method, url, headers, body, refresh)?;
        Ok(Reply { status: r.status, headers: r.headers, body: r.body })
    }
    fn put_blob(&mut self, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<u16> {
        crate::xbox_upload::put(url, headers, body)
    }
}

pub(crate) fn data_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or("Cannot find the program folder.")?
        .join("Local")
        .join("xbox-cloud");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(windows)]
pub(crate) fn with_xbox<T>(job: impl FnOnce(&mut Storage, &Path) -> Result<T>) -> Result<T> {
    let dir = data_dir()?;
    let link = crate::xbox_link::XboxLink::start(&dir, SCID)?;
    let mut storage = Storage::new(
        Box::new(LinkTransport(link)),
        SCID,
        dir.join("locks.json"),
        Box::new(std::thread::sleep),
    );
    job(&mut storage, &dir)
}

// == storage ==

pub(crate) struct Storage {
    transport: Box<dyn Transport>,
    xuid: String,
    scid: String,
    lock_file: PathBuf,
    lock: Option<String>,
    uploaded: bool,
    sleep: Box<dyn FnMut(Duration)>,
}

impl Drop for Storage {
    fn drop(&mut self) {
        if self.lock.is_some() {
            let _ = self.release_lock();
        }
    }
}

impl Storage {
    pub(crate) fn new(
        transport: Box<dyn Transport>,
        scid: &str,
        lock_file: PathBuf,
        sleep: Box<dyn FnMut(Duration)>,
    ) -> Storage {
        let xuid = transport.xuid();
        Storage { transport, xuid, scid: scid.into(), lock_file, lock: None, uploaded: false, sleep }
    }

    fn base(&self) -> String {
        format!("{HOST_BASE}/xuid({})/scids/{}", self.xuid, self.scid)
    }

    fn headers(&self, json_body: bool, lock_ext: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("x-xbl-contract-version".to_string(), "107".to_string()),
            ("accept".into(), "application/json, */*".into()),
            ("accept-language".into(), "en-US".into()),
            ("x-xbl-pfn".into(), PFN.into()),
            ("accept-encoding".into(), "identity".into()),
            ("ms-cv".into(), format!("{}.0", base64(&random_bytes::<12>()))),
        ];
        if json_body {
            h.push(("content-type".into(), "application/json".into()));
        }
        if let Some(l) = lock_ext.or(self.lock.as_deref()) {
            h.push(("x-xbl-lock-ext".into(), l.into()));
        }
        h
    }

    /// Sends one signed request; retries once on 401 (fresh token) and, for reads, 429/5xx.
    fn request(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&Value>,
        extra: &[(String, String)],
        lock_ext: Option<&str>,
    ) -> Result<Reply> {
        let bytes = match body {
            Some(v) => serde_json::to_vec(v)?,
            None => Vec::new(),
        };
        let read = method == "GET";
        let mut refreshed = false;
        let mut retries = 0;
        loop {
            let mut h = self.headers(body.is_some(), lock_ext);
            h.extend_from_slice(extra);
            let reply = self.transport.signed(method, url, &h, &bytes, refreshed)?;
            if reply.status == 401 && !refreshed {
                refreshed = true;
                continue;
            }
            if read && retries < 2 && (reply.status == 429 || reply.status >= 500) {
                let wait = retry_after(&reply).unwrap_or(1 << retries);
                if wait <= 30 {
                    retries += 1;
                    (self.sleep)(Duration::from_secs(wait));
                    continue;
                }
            }
            return Ok(reply);
        }
    }

    // ---- reads

    fn list_pages(&mut self) -> Result<Vec<(Value, Vec<u8>)>> {
        let mut pages = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut url = format!("{}?maxItems=100", self.base());
            if let Some(t) = &token {
                url.push_str("&continuationToken=");
                url.push_str(&encode(t, b"-_.~"));
            }
            let reply = self.request("GET", &url, None, &[], None)?;
            if reply.status == 404 {
                return Err("No GTA VI cloud saves were found on this Xbox account.".into());
            }
            ensure_ok("list saves", &reply)?;
            let payload: Value = serde_json::from_slice(&reply.body)
                .map_err(|_| "The Xbox save list could not be read (stage: list saves).")?;
            token = payload["pagingInfo"]["continuationToken"]
                .as_str()
                .filter(|t| !t.is_empty())
                .map(String::from);
            pages.push((payload, reply.body));
            if token.is_none() {
                return Ok(pages);
            }
            if pages.len() >= MAX_LIST_PAGES {
                return Err("The Xbox save list is too long.".into());
            }
        }
    }

    fn manifest(&mut self, file_name: &str) -> Result<Manifest> {
        let url = format!("{}/{}", self.base(), encode(file_name, b",._-"));
        let reply = self.request("GET", &url, None, &[], None)?;
        ensure_ok("read save", &reply)?;
        let json: Value = serde_json::from_slice(&reply.body)
            .map_err(|_| "A cloud save's file list could not be read (stage: read save).")?;
        let files = manifest_files(&json)?;
        Ok(Manifest { etag: reply.headers.get("etag").cloned(), raw: reply.body, json, files })
    }

    fn atom(&mut self, guid: &str) -> Result<Vec<u8>> {
        let url = format!("{}/{},binary", self.base(), guid);
        let reply = self.request("GET", &url, None, &[], None)?;
        ensure_ok("read save data", &reply)?;
        Ok(reply.body)
    }

    // ---- writes

    fn upload_atom(&mut self, guid: &str, data: &[u8]) -> Result<()> {
        self.uploaded = true;
        self.remember_uploaded();
        let base = self.base();
        let reply = self.request("POST", &format!("{base}/atoms/{guid}"), Some(&json!({"size": data.len()})), &[], None)?;
        ensure_ok("start upload", &reply)?;
        let v: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
        let uri = v["blobUri"].as_str().or(v["BlobUri"].as_str()).unwrap_or("").to_string();
        if !allowed_upload_url(&uri) {
            return Err("The Xbox service gave an upload address that is not allowed.".into());
        }
        let sep = if uri.contains('?') { '&' } else { '?' };
        let mut ids = Vec::new();
        for (i, chunk) in data.chunks(BLOCK_SIZE).enumerate() {
            let id = base64(&(i as u32).to_le_bytes());
            let url = format!("{uri}{sep}comp=block&blockid={}", encode(&id, b""));
            let headers = [
                ("Content-Type".to_string(), "application/octet-stream".to_string()),
                ("x-ms-blob-type".to_string(), "BlockBlob".to_string()),
            ];
            let status = self.transport.put_blob(&url, &headers, chunk)?;
            if !(200..300).contains(&status) {
                return Err(format!("Uploading save data failed (stage: upload block, status: {status}).").into());
            }
            ids.push(id);
        }
        let body = json!({"blockIds": ids, "size": data.len()});
        let reply = self.request("POST", &format!("{base}/atoms/{guid}?commit=true"), Some(&body), &[], None)?;
        ensure_ok("finish upload", &reply)
    }

    fn update_saved_game(&mut self, entry: &Value, etag: &str, files: &[(String, String)]) -> Result<()> {
        let file_name = entry["fileName"].as_str().unwrap_or("");
        let name = strip_suffix_ci(file_name, ",savedGame").ok_or("Only saved games can be changed.")?;
        let display = entry["displayName"].as_str().unwrap_or(name);
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let url = format!(
            "{}/savedgames/{}?clientFileTime={}&displayName={}",
            self.base(),
            encode(name, b""),
            encode(&now, b"-_.~"),
            encode(display, b"-_.~")
        );
        let atoms: Vec<Value> = files.iter().map(|(n, a)| json!({"name": n, "atom": a})).collect();
        let reply = self.request("PUT", &url, Some(&json!({ "atoms": atoms })), &[("If-Match".into(), etag.into())], None)?;
        if reply.status == 412 {
            return Err("The save changed in the cloud while sending (the game may have saved). Nothing more was sent.".into());
        }
        ensure_ok("update save", &reply)
    }

    // ---- lock

    fn lock_key(&self) -> String {
        hex(&Sha256::digest(format!("{}|{}", self.xuid, self.scid)))
    }

    fn read_locks(&self) -> Map<String, Value> {
        fs::read(&self.lock_file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    fn write_locks(&self, map: &Map<String, Value>) -> Result<()> {
        let tmp = self.lock_file.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(map)?)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.lock_file)?;
        Ok(())
    }

    fn remember_lock(&self, id: &str) -> Result<()> {
        let mut m = self.read_locks();
        m.insert(self.lock_key(), json!({"lock_id": id, "taken_utc": chrono::Utc::now().to_rfc3339(), "uploaded": false}));
        self.write_locks(&m)
    }

    fn remember_uploaded(&self) {
        let mut m = self.read_locks();
        if let Some(e) = m.get_mut(&self.lock_key()) {
            e["uploaded"] = json!(true);
            let _ = self.write_locks(&m);
        }
    }

    fn forget_lock(&self) {
        let mut m = self.read_locks();
        if m.remove(&self.lock_key()).is_some() {
            let _ = self.write_locks(&m);
        }
    }

    fn release_request(&mut self, id: &str, uploaded: bool) -> Result<Reply> {
        let url = format!("{}/lock?newSavesUploaded={uploaded}", self.base());
        let mut reply = self.request("DELETE", &url, None, &[], Some(id))?;
        if reply.status == 429 || reply.status >= 500 {
            (self.sleep)(Duration::from_secs(retry_after(&reply).unwrap_or(2).clamp(1, 30)));
            reply = self.request("DELETE", &url, None, &[], Some(id))?;
        }
        Ok(reply)
    }

    /// Releases a lock left behind by an earlier run that did not finish.
    fn release_remembered(&mut self) -> Result<()> {
        let m = self.read_locks();
        let Some(e) = m.get(&self.lock_key()) else { return Ok(()) };
        let id = e["lock_id"].as_str().unwrap_or("").to_string();
        let fresh = e["taken_utc"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .is_some_and(|t| (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds() < LOCK_MAX_AGE_SECS);
        if fresh && !id.is_empty() {
            let uploaded = e["uploaded"].as_bool().unwrap_or(true);
            self.release_request(&id, uploaded)?;
        }
        self.forget_lock();
        Ok(())
    }

    fn take_lock(&mut self, progress: &mut dyn FnMut(&str)) -> Result<()> {
        let id = base64(&random_bytes::<16>());
        self.remember_lock(&id)?;
        let url = format!("{}/lock?friendlyName=VIce%20Studio", self.base());
        let defaults = [30u64, 30, 60, 60];
        let mut waits = 0;
        loop {
            let extra = [("x-xbl-lock-ver".to_string(), "1".to_string())];
            let reply = match self.request("PUT", &url, None, &extra, Some(&id)) {
                Ok(r) => r,
                Err(e) => return Err(e), // outcome unknown: keep the record for later release
            };
            if (200..300).contains(&reply.status) {
                self.lock = Some(id);
                self.uploaded = false;
                return Ok(());
            }
            if reply.status == 409 && waits < defaults.len() {
                let secs = retry_after(&reply).map(|s| s.clamp(5, 120)).unwrap_or(defaults[waits]);
                waits += 1;
                progress(&format!("Another device is using these cloud saves; waiting {secs} s (try {waits} of 4)..."));
                (self.sleep)(Duration::from_secs(secs));
                continue;
            }
            self.forget_lock();
            if reply.status == 409 {
                return Err("Another device (probably a console or PC running GTA VI) is using these cloud saves. \
                            Close the game there and try again."
                    .into());
            }
            return Err(http_error("lock", &reply));
        }
    }

    fn release_lock(&mut self) -> Result<()> {
        let Some(id) = self.lock.take() else { return Ok(()) };
        let reply = self.release_request(&id, self.uploaded)?;
        self.forget_lock();
        if (200..300).contains(&reply.status) || reply.status == 404 {
            Ok(())
        } else {
            Err(http_error("release lock", &reply))
        }
    }
}

// == manifests ==

pub(crate) struct Manifest {
    pub raw: Vec<u8>,
    pub json: Value,
    pub etag: Option<String>,
    /// (name, atom GUID without ",binary", size if given)
    pub files: Vec<(String, String, Option<u64>)>,
}

impl Manifest {
    fn fingerprint(&self) -> String {
        fingerprint(&self.files)
    }
}

fn fingerprint(files: &[(String, String, Option<u64>)]) -> String {
    let mut lines: Vec<String> = files.iter().map(|(n, a, _)| format!("{n}\0{}", a.to_ascii_uppercase())).collect();
    lines.sort();
    hex(&Sha256::digest(lines.join("\n")))
}

fn atoms_key(json: &Value) -> Option<&'static str> {
    if json.get("atoms").is_some() {
        Some("atoms")
    } else if json.get("Atoms").is_some() {
        Some("Atoms")
    } else {
        None
    }
}

fn pick<'a>(v: &'a Value, a: &str, b: &str) -> Option<&'a Value> {
    v.get(a).or_else(|| v.get(b))
}

fn strip_binary(atom: &str) -> &str {
    strip_suffix_ci(atom, ",binary").unwrap_or(atom)
}

pub(crate) fn manifest_files(json: &Value) -> Result<Vec<(String, String, Option<u64>)>> {
    let bad = || -> Box<dyn std::error::Error + Send + Sync> { "A cloud save's file list is not in the expected format.".into() };
    let key = atoms_key(json).ok_or_else(bad)?;
    let mut out = Vec::new();
    match &json[key] {
        Value::Object(map) => {
            for (name, v) in map {
                let atom = v.as_str().ok_or_else(bad)?;
                out.push((name.clone(), strip_binary(atom).to_string(), None));
            }
        }
        Value::Array(list) => {
            for e in list {
                let name = pick(e, "name", "Name").and_then(Value::as_str).ok_or_else(bad)?;
                let atom = pick(e, "atom", "Atom").and_then(Value::as_str).ok_or_else(bad)?;
                let size = pick(e, "size", "Size").and_then(Value::as_u64);
                out.push((name.to_string(), strip_binary(atom).to_string(), size));
            }
        }
        _ => return Err(bad()),
    }
    let mut seen = BTreeSet::new();
    for (name, atom, _) in &out {
        if name.is_empty() || !seen.insert(name.to_lowercase()) {
            return Err("A cloud save lists the same file name twice; it will not be used.".into());
        }
        if !valid_guid(atom) {
            return Err("A cloud save refers to an invalid data id; it will not be used.".into());
        }
    }
    Ok(out)
}

/// Builds the new manifest: only the entries in `replace` (name -> (GUID, size)) change.
pub(crate) fn rebuild_manifest(original: &Value, replace: &BTreeMap<String, (String, u64)>) -> Result<Value> {
    let mut out = original.clone();
    let key = atoms_key(original).ok_or("A cloud save's file list is not in the expected format.")?;
    let mut done = BTreeSet::new();
    match &mut out[key] {
        Value::Object(map) => {
            for (name, v) in map.iter_mut() {
                if let Some((guid, _)) = replace.get(name) {
                    *v = json!(format!("{guid},binary"));
                    done.insert(name.clone());
                }
            }
        }
        Value::Array(list) => {
            for e in list.iter_mut() {
                let Some(name) = pick(e, "name", "Name").and_then(Value::as_str).map(String::from) else { continue };
                let Some((guid, size)) = replace.get(&name) else { continue };
                let obj = e.as_object_mut().ok_or("Invalid file list entry.")?;
                let akey = if obj.contains_key("atom") { "atom" } else { "Atom" };
                let had_suffix = obj.get(akey).and_then(Value::as_str).is_some_and(|a| strip_suffix_ci(a, ",binary").is_some());
                obj.insert(akey.into(), json!(if had_suffix { format!("{guid},binary") } else { guid.clone() }));
                for sk in ["size", "Size"] {
                    if obj.contains_key(sk) {
                        obj.insert(sk.into(), json!(size));
                    }
                }
                done.insert(name);
            }
        }
        _ => return Err("A cloud save's file list is not in the expected format.".into()),
    }
    if done.len() != replace.len() {
        return Err("A file to replace is not in the cloud save.".into());
    }
    Ok(out)
}

// == download ==

pub(crate) fn download(storage: &mut Storage, data: &Path) -> Result<PathBuf> {
    let parent = data.join("downloads");
    fetch_backup(storage, &parent, &timestamp_name(), None)
}

fn timestamp_name() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S_%6f").to_string()
}

struct TempGuard(Option<PathBuf>);
impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_dir_all(p);
        }
    }
}

/// Downloads everything into `parent/<name>`, building it in a hidden temp folder first.
fn fetch_backup(storage: &mut Storage, parent: &Path, name: &str, sent_from: Option<&str>) -> Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let target = parent.join(name);
    if target.exists() {
        return Err(format!("{} already exists.", crate::privacy::path(&target)).into());
    }
    let tmp = parent.join(format!(".partial-{}", hex(&random_bytes::<8>())));
    fs::create_dir(&tmp)?;
    let guard = TempGuard(Some(tmp.clone()));
    hide(&tmp);
    build_backup(storage, &tmp)?;
    if let Some(from) = sent_from {
        write_new(&tmp, "sent.json", &serde_json::to_vec_pretty(&json!({"restore": false, "from": from}))?)?;
    }
    verify_backup(&tmp)?;
    fs::rename(&tmp, &target)?;
    std::mem::forget(guard);
    Ok(target)
}

fn title_metadata(xuid: &str) -> Value {
    json!({"name": TITLE_NAME, "title_id": TITLE_ID, "scid": SCID, "pfn": PFN, "xuid": xuid, "raw_titlehub_entry": {}})
}

fn list_signature(pages: &[(Value, Vec<u8>)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = pages
        .iter()
        .flat_map(|(p, _)| p["blobs"].as_array().cloned().unwrap_or_default())
        .map(|b| (b["fileName"].as_str().unwrap_or("").to_string(), b["etag"].as_str().unwrap_or("").to_string()))
        .collect();
    v.sort();
    v
}

fn changed_while_reading() -> Box<dyn std::error::Error + Send + Sync> {
    "The cloud saves changed while downloading (the game may be running). Try again.".into()
}

fn build_backup(storage: &mut Storage, dir: &Path) -> Result<()> {
    let mut files = Map::new();
    let mut put = |rel: &str, bytes: &[u8]| -> Result<()> {
        write_new(dir, rel, bytes)?;
        files.insert(rel.into(), json!({"size": bytes.len(), "sha256": sha256_hex(bytes)}));
        Ok(())
    };
    let target = title_metadata(&storage.xuid);
    put("title_metadata.json", &serde_json::to_vec_pretty(&target)?)?;
    let pages = storage.list_pages()?;
    let index: Vec<Value> = pages.iter().map(|(p, raw)| json!({"payload": p, "raw_body_hex": hex(raw)})).collect();
    put("container-index.json", &serde_json::to_vec_pretty(&index)?)?;

    let entries: Vec<Value> = pages.iter().flat_map(|(p, _)| p["blobs"].as_array().cloned().unwrap_or_default()).collect();
    let mut names = BTreeSet::new();
    for e in &entries {
        let n = e["fileName"].as_str().unwrap_or("");
        if n.is_empty() || !names.insert(n.to_lowercase()) {
            return Err("The cloud save list has a missing or repeated name; it will not be used.".into());
        }
    }

    let mut containers = Vec::new();
    let mut work = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let file_name = entry["fileName"].as_str().unwrap_or("").to_string();
        let m = storage.manifest(&file_name)?;
        let cdir = format!("containers/{i:04}");
        let manifest_path = format!("{cdir}/manifest.raw.json");
        put(&manifest_path, &m.raw)?;
        let mut atoms = Vec::new();
        let mut wfiles = Vec::new();
        let label = entry["displayName"].as_str().filter(|s| !s.is_empty()).unwrap_or(&file_name);
        let edir = format!("editable/{i:04}-{}", safe_name(label));
        for (j, (name, guid, size)) in m.files.iter().enumerate() {
            let bytes = storage.atom(guid)?;
            if size.is_some_and(|s| s != bytes.len() as u64) {
                return Err("A cloud save file has the wrong size; download refused.".into());
            }
            let path = format!("{cdir}/atoms/{j:04}.bin");
            put(&path, &bytes)?;
            atoms.push(json!({"name": name, "atom": guid, "path": path, "size": bytes.len(), "sha256": sha256_hex(&bytes)}));
            let epath = format!("{edir}/{j:04}-{}", safe_name(name));
            wfiles.push((name.clone(), epath, bytes));
        }
        let again = storage.manifest(&file_name)?;
        if again.etag != m.etag || again.fingerprint() != m.fingerprint() {
            return Err(changed_while_reading());
        }
        containers.push(json!({
            "container": entry, "manifest_path": manifest_path, "etag": m.etag,
            "manifest_fingerprint": m.fingerprint(), "atoms": atoms,
        }));
        work.push((file_name, wfiles));
    }
    if list_signature(&storage.list_pages()?) != list_signature(&pages) {
        return Err(changed_while_reading());
    }
    let backup = json!({
        "schema": 1, "complete": true, "created_utc": chrono::Utc::now().to_rfc3339(),
        "target": target, "environment": "microsoft-live", "containers": containers, "files": files,
    });
    let backup_bytes = serde_json::to_vec_pretty(&backup)?;
    write_new(dir, "backup.json", &backup_bytes)?;

    // Editable copy.
    let mut dests = BTreeSet::new();
    let mut wcontainers = Vec::new();
    for (name, wfiles) in work {
        let mut list = Vec::new();
        for (fname, path, bytes) in wfiles {
            if !dests.insert(path.to_lowercase()) {
                return Err("Two files would be saved under the same name; download refused.".into());
            }
            write_new(dir, &path, &bytes)?;
            list.push(json!({"name": fname, "path": path}));
        }
        wcontainers.push(json!({"name": name, "files": list}));
    }
    let ws = json!({"schema": 1, "backup_sha256": sha256_hex(&backup_bytes), "target": target, "containers": wcontainers});
    write_new(dir, "workspace.json", &serde_json::to_vec_pretty(&ws)?)?;
    Ok(())
}

fn tampered() -> Box<dyn std::error::Error + Send + Sync> {
    "This download's files were changed or damaged, so it cannot be used.".into()
}

/// Checks every file listed in backup.json. Returns (backup json, backup bytes).
fn verify_backup(dir: &Path) -> Result<(Value, Vec<u8>)> {
    let bytes = fs::read(dir.join("backup.json")).map_err(|_| tampered())?;
    let backup: Value = serde_json::from_slice(&bytes).map_err(|_| tampered())?;
    if backup["schema"] != 1 || backup["complete"] != true {
        return Err(tampered());
    }
    let files = backup["files"].as_object().ok_or_else(tampered)?;
    for (rel, info) in files {
        let data = fs::read(safe_join(dir, rel)?).map_err(|_| tampered())?;
        if Some(data.len() as u64) != info["size"].as_u64() || info["sha256"].as_str() != Some(&sha256_hex(&data)) {
            return Err(tampered());
        }
    }
    for c in backup["containers"].as_array().ok_or_else(tampered)? {
        for a in c["atoms"].as_array().ok_or_else(tampered)? {
            let p = a["path"].as_str().ok_or_else(tampered)?;
            if files.get(p).map(|f| &f["sha256"]) != Some(&a["sha256"]) {
                return Err(tampered());
            }
        }
    }
    Ok((backup, bytes))
}

// == send ==

struct Change {
    container: Value, // backup container record
    /// name -> new bytes
    files: BTreeMap<String, Vec<u8>>,
}

fn plan_changes(storage: &Storage, batch: &Path, only: Option<&str>) -> Result<Vec<Change>> {
    let (backup, backup_bytes) = verify_backup(batch)?;
    let ws: Value = fs::read(batch.join("workspace.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(tampered)?;
    if ws["schema"] != 1 || ws["backup_sha256"].as_str() != Some(&sha256_hex(&backup_bytes)) {
        return Err("workspace.json does not belong to this download.".into());
    }
    if backup["target"]["xuid"].as_str() != Some(storage.xuid.as_str()) {
        return Err("This download belongs to a different Xbox account than the one signed in.".into());
    }
    if backup["target"]["scid"].as_str() != Some(storage.scid.as_str()) {
        return Err("This download is for a different game.".into());
    }
    let mut out = Vec::new();
    for c in backup["containers"].as_array().ok_or_else(tampered)? {
        let name = c["container"]["fileName"].as_str().unwrap_or("");
        if only.is_some_and(|o| o != name) {
            continue;
        }
        let wc = ws["containers"]
            .as_array()
            .and_then(|l| l.iter().find(|w| w["name"].as_str() == Some(name)))
            .ok_or_else(tampered)?;
        let mut files = BTreeMap::new();
        for a in c["atoms"].as_array().ok_or_else(tampered)? {
            let fname = a["name"].as_str().ok_or_else(tampered)?;
            let wf = wc["files"]
                .as_array()
                .and_then(|l| l.iter().find(|f| f["name"].as_str() == Some(fname)))
                .ok_or_else(tampered)?;
            let path = safe_join(batch, wf["path"].as_str().ok_or_else(tampered)?)?;
            let bytes = fs::read(&path).map_err(|_| "An edited file is missing from the download folder.")?;
            if only.is_some() || a["sha256"].as_str() != Some(&sha256_hex(&bytes)) {
                files.insert(fname.to_string(), bytes);
            }
        }
        if files.is_empty() {
            continue;
        }
        if strip_suffix_ci(name, ",savedGame").is_none() {
            return Err("Only saved-game slots can be changed; an edited file belongs to another kind of cloud item.".into());
        }
        out.push(Change { container: c.clone(), files });
    }
    if out.is_empty() {
        return Err("Nothing to send: no editable file differs from the download.".into());
    }
    Ok(out)
}

struct Journal {
    path: PathBuf,
    doc: Value,
}

impl Journal {
    fn stage(&mut self, stage: &str) {
        self.doc["stages"].as_array_mut().unwrap().push(json!({"stage": stage, "utc": chrono::Utc::now().to_rfc3339()}));
        let _ = fs::write(&self.path, serde_json::to_vec_pretty(&self.doc).unwrap_or_default());
    }
    fn outcome(&mut self, outcome: &str) {
        self.doc["outcome"] = json!(outcome);
        self.stage(outcome);
    }
}

pub(crate) fn send(storage: &mut Storage, data: &Path, batch: &Path, progress: &mut dyn FnMut(&str)) -> Result<PathBuf> {
    send_inner(storage, data, batch, None, progress)
}

/// Test-only: sends one container's files again unchanged (for the opt-in live test).
#[cfg(test)]
pub(crate) fn resend_unchanged(
    storage: &mut Storage,
    data: &Path,
    batch: &Path,
    container: &str,
    progress: &mut dyn FnMut(&str),
) -> Result<PathBuf> {
    send_inner(storage, data, batch, Some(container), progress)
}

fn send_inner(
    storage: &mut Storage,
    data: &Path,
    batch: &Path,
    only: Option<&str>,
    progress: &mut dyn FnMut(&str),
) -> Result<PathBuf> {
    let plan = plan_changes(storage, batch, only)?;
    let batch_name = batch.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let tdir = data.join("transfers").join(hex(&random_bytes::<8>()));
    fs::create_dir_all(&tdir)?;
    let mut journal = Journal {
        path: tdir.join("journal.json"),
        doc: json!({"schema": 1, "from": batch_name, "stages": [], "outcome": "not-written"}),
    };
    journal.stage("planned");
    let before = tdir.join("before-upload");

    progress("Taking the cloud save lock...");
    storage.uploaded = false;
    let result = storage
        .release_remembered()
        .and_then(|()| storage.take_lock(progress))
        .and_then(|()| {
            journal.stage("locked");
            send_locked(storage, &tdir, &plan, &mut journal, progress)
        });
    let wrote = storage.uploaded;
    let released = storage.release_lock();
    let result = result.and_then(|()| released);
    match result {
        Ok(()) => {
            journal.outcome("verified");
            progress("Sent and verified. Downloading a fresh copy...");
            let fresh = fetch_backup(storage, &data.join("downloads"), &timestamp_name(), Some(&batch_name))?;
            journal.stage("fresh download");
            Ok(fresh)
        }
        Err(e) => {
            if wrote {
                journal.outcome("partial-or-uncertain");
                let where_ = if before.exists() {
                    format!(" A backup from just before sending is in {}.", crate::privacy::path(&before))
                } else {
                    String::new()
                };
                Err(format!("{e} Some data may have been written to the cloud.{where_}").into())
            } else {
                journal.outcome("not-written");
                Err(format!("{e} Nothing was written to the cloud.").into())
            }
        }
    }
}

fn since_download() -> Box<dyn std::error::Error + Send + Sync> {
    "The cloud save has changed since this download (the game may have saved). Download again and redo the edits.".into()
}

fn names(files: &[(String, String, Option<u64>)]) -> BTreeSet<String> {
    files.iter().map(|f| f.0.clone()).collect()
}

fn send_locked(
    storage: &mut Storage,
    tdir: &Path,
    plan: &[Change],
    journal: &mut Journal,
    progress: &mut dyn FnMut(&str),
) -> Result<()> {
    progress("Backing up the current cloud saves...");
    let before = fetch_backup(storage, tdir, "before-upload", None)?;
    journal.stage("backup before upload");
    let (now, _) = verify_backup(&before)?;
    let mut existing = BTreeSet::new();
    for c in now["containers"].as_array().into_iter().flatten() {
        for a in c["atoms"].as_array().into_iter().flatten() {
            existing.insert(a["atom"].as_str().unwrap_or("").to_ascii_uppercase());
        }
    }
    for ch in plan {
        let name = ch.container["container"]["fileName"].as_str().unwrap_or("");
        let cur = now["containers"]
            .as_array()
            .and_then(|l| l.iter().find(|c| c["container"]["fileName"].as_str() == Some(name)))
            .ok_or_else(since_download)?;
        let atom_names = |c: &Value| -> BTreeSet<String> {
            c["atoms"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect()
        };
        if cur["etag"] != ch.container["etag"]
            || cur["manifest_fingerprint"] != ch.container["manifest_fingerprint"]
            || atom_names(cur) != atom_names(&ch.container)
        {
            return Err(since_download());
        }
    }

    for ch in plan {
        let entry = &ch.container["container"];
        let name = entry["fileName"].as_str().unwrap_or("").to_string();
        progress(&format!("Sending {}...", entry["displayName"].as_str().unwrap_or(&name)));
        let expect_fp = ch.container["manifest_fingerprint"].as_str().unwrap_or("").to_string();
        let expect_etag = ch.container["etag"].as_str().map(String::from);
        let check = |m: &Manifest| -> Result<()> {
            if m.fingerprint() != expect_fp || m.etag != expect_etag {
                return Err("The save changed in the cloud while sending (the game may have saved). Stopped.".into());
            }
            Ok(())
        };
        let m = storage.manifest(&name)?;
        check(&m)?;
        let mut replace = BTreeMap::new();
        for (fname, bytes) in &ch.files {
            let guid = loop {
                let g = new_guid();
                if existing.insert(g.clone()) {
                    break g;
                }
            };
            storage.upload_atom(&guid, bytes)?;
            replace.insert(fname.clone(), (guid, bytes.len() as u64));
        }
        journal.stage(&format!("uploaded data for {name}"));
        let m2 = storage.manifest(&name)?;
        check(&m2)?;
        let rebuilt = rebuild_manifest(&m2.json, &replace)?;
        let new_files = manifest_files(&rebuilt)?;
        let list: Vec<(String, String)> = new_files.iter().map(|(n, a, _)| (n.clone(), a.clone())).collect();
        let etag = m2.etag.clone().ok_or("The cloud save has no version tag, so it cannot be updated safely.")?;
        storage.update_saved_game(entry, &etag, &list)?;
        journal.stage(&format!("updated {name}"));

        // Read back and check every file.
        let back = storage.manifest(&name)?;
        if names(&back.files) != names(&new_files) {
            return Err("Read-back check failed: the cloud save's file list is not what was sent.".into());
        }
        for (fname, guid, _) in &back.files {
            let want: (u64, String) = match ch.files.get(fname) {
                Some(b) => (b.len() as u64, sha256_hex(b)),
                None => {
                    let a = ch.container["atoms"]
                        .as_array()
                        .and_then(|l| l.iter().find(|a| a["name"].as_str() == Some(fname)))
                        .ok_or("Read-back check failed.")?;
                    (a["size"].as_u64().unwrap_or(0), a["sha256"].as_str().unwrap_or("").to_string())
                }
            };
            let got = storage.atom(guid)?;
            if (got.len() as u64, sha256_hex(&got)) != want {
                return Err("Read-back check failed: a file in the cloud differs from what was sent.".into());
            }
        }
        journal.stage(&format!("verified {name}"));
    }
    Ok(())
}

// == errors ==

fn retry_after(reply: &Reply) -> Option<u64> {
    reply.headers.get("retry-after")?.trim().parse().ok()
}

fn service_code(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let code = ["code", "errorCode", "error", "Code", "ErrorCode"]
        .iter()
        .find_map(|k| match &v[*k] {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })?;
    let safe = !code.is_empty() && code.len() <= 40 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    safe.then_some(code)
}

fn http_error(stage: &str, reply: &Reply) -> Box<dyn std::error::Error + Send + Sync> {
    let code = service_code(&reply.body).map(|c| format!(", code: {c}")).unwrap_or_default();
    let detail = format!("(stage: {stage}, status: {}{code})", reply.status);
    match reply.status {
        401 | 403 => format!("Xbox Live refused access to the cloud saves. Open the Xbox app, check you are signed in \
                              with the account that owns GTA VI, then try again. {detail}")
        .into(),
        409 => format!("Another device is using these cloud saves. Close the game there and try again. {detail}").into(),
        412 => format!("The save changed in the cloud while sending. {detail}").into(),
        _ => format!("The Xbox cloud request failed {detail}.").into(),
    }
}

fn ensure_ok(stage: &str, reply: &Reply) -> Result<()> {
    if (200..300).contains(&reply.status) { Ok(()) } else { Err(http_error(stage, reply)) }
}

// == helpers ==

pub(crate) fn allowed_upload_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    if url.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || b"\\@#".contains(&b)) || !url.is_ascii() {
        return false;
    }
    let Some(slash) = rest.find('/') else { return false };
    let (host, path) = rest.split_at(slash);
    let Some(account) = host.strip_suffix(".blob.core.windows.net") else { return false };
    if !(3..=24).contains(&account.len()) || !account.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    if ["%2f", "%5c", "%2e", "%00", "%40", "%23"].iter().any(|s| lower.contains(s)) {
        return false;
    }
    let p = path.split('?').next().unwrap_or("");
    if p.len() < 2 || p.split('/').skip(1).any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return false;
    }
    true
}

/// Percent-encodes everything except ASCII alphanumerics and `keep`.
pub(crate) fn encode(s: &str, keep: &[u8]) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || keep.contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=');
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::new();
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        bits = bits << 6 | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

pub(crate) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = s.len().checked_sub(suffix.len())?;
    (s.is_char_boundary(cut) && s[cut..].eq_ignore_ascii_case(suffix)).then(|| &s[..cut])
}

pub(crate) fn valid_guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn new_guid() -> String {
    let mut b = random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b).to_ascii_uppercase();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[cfg(windows)]
fn random_bytes<const N: usize>() -> [u8; N] {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; N];
    // SAFETY: pointer and length describe `b`.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    assert_eq!(status, 0, "system random generator failed");
    b
}

#[cfg(not(windows))]
fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b))
        .expect("random");
    b
}

#[cfg(windows)]
fn hide(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
    let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL-terminated path.
    unsafe { SetFileAttributesW(w.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
}

#[cfg(not(windows))]
fn hide(_: &Path) {}

/// Windows-safe file name, at most 100 characters.
pub(crate) fn safe_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .take(100)
        .collect();
    while s.ends_with(['.', ' ']) {
        s.pop();
    }
    if s.is_empty() {
        s = "_".into();
    }
    let stem = s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        s.insert(0, '_');
        if s.chars().count() > 100 {
            s.pop();
        }
    }
    s
}

/// Joins a relative '/'-separated path, refusing anything that could leave `root`.
pub(crate) fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let bad = || -> Box<dyn std::error::Error + Send + Sync> { "A path in the download escapes its folder.".into() };
    if rel.is_empty() || rel.contains('\\') || rel.contains(':') {
        return Err(bad());
    }
    let p = Path::new(rel);
    for c in p.components() {
        if !matches!(c, Component::Normal(_)) {
            return Err(bad());
        }
    }
    Ok(root.join(p))
}

/// Creates a new file (never overwriting) and flushes it to disk.
fn write_new(root: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    let path = safe_join(root, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[path = "xbox_cloud_tests.rs"]
mod tests;
