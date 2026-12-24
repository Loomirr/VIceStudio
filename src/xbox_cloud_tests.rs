use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const XUID: &str = "2533274900000001";

// ---------------------------------------------------------------- fake cloud

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Map,
    List,
}

struct Slot {
    file_name: String,
    display_name: String,
    etag: u32,
    shape: Shape,
    files: Vec<(String, String)>,
}

type Hook = Box<dyn FnMut(&mut Cloud)>;

#[derive(Default)]
struct Cloud {
    slots: Vec<Slot>,
    atoms: HashMap<String, Vec<u8>>,
    blocks: HashMap<String, BTreeMap<u32, Vec<u8>>>,
    lock: Option<String>,
    busy: u32,
    busy_retry_after: Option<u32>,
    always_busy: bool,
    fail_atom_get: Option<String>,
    fail_blob: bool,
    on_commit: Option<Hook>,
    log: Vec<String>,
    lock_releases: Vec<String>,
}

impl Cloud {
    fn add(&mut self, file_name: &str, display: &str, shape: Shape, files: &[(&str, &[u8])]) {
        let mut list = Vec::new();
        for (n, d) in files {
            let g = new_guid();
            self.atoms.insert(g.clone(), d.to_vec());
            list.push((n.to_string(), g));
        }
        self.slots.push(Slot { file_name: file_name.into(), display_name: display.into(), etag: 1, shape, files: list });
    }

    fn manifest_json(&self, s: &Slot) -> Value {
        match s.shape {
            Shape::Map => {
                let m: Map<String, Value> = s.files.iter().map(|(n, g)| (n.clone(), json!(format!("{g},binary")))).collect();
                json!({"atoms": m, "version": 3, "extra": "keep me"})
            }
            Shape::List => {
                let l: Vec<Value> = s
                    .files
                    .iter()
                    .map(|(n, g)| json!({"Name": n, "Atom": format!("{g},binary"), "Size": self.atoms[g].len(), "Kind": "x"}))
                    .collect();
                json!({"Atoms": l, "other": true})
            }
        }
    }

    /// The game saving on another device.
    fn game_saves(&mut self, slot: usize, file: &str, data: &[u8]) {
        let g = new_guid();
        self.atoms.insert(g.clone(), data.to_vec());
        let s = &mut self.slots[slot];
        s.files.iter_mut().find(|f| f.0 == file).unwrap().1 = g;
        s.etag += 1;
    }

    fn file(&self, slot: usize, name: &str) -> (String, Vec<u8>) {
        let g = self.slots[slot].files.iter().find(|f| f.0 == name).unwrap().1.clone();
        let d = self.atoms[&g].clone();
        (g, d)
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn query(q: &str) -> BTreeMap<String, String> {
    q.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (k.to_string(), decode(v))
    }).collect()
}

fn reply(status: u16, body: Value) -> Reply {
    Reply { status, headers: BTreeMap::new(), body: if body.is_null() { vec![] } else { serde_json::to_vec(&body).unwrap() } }
}

struct Fake {
    xuid: String,
    cloud: Rc<RefCell<Cloud>>,
}

impl Transport for Fake {
    fn xuid(&self) -> String {
        self.xuid.clone()
    }

    fn signed(&mut self, method: &str, url: &str, headers: &[(String, String)], body: &[u8], _: bool) -> Result<Reply> {
        let h: BTreeMap<String, String> = headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.clone())).collect();
        assert_eq!(h["x-xbl-contract-version"], "107");
        assert_eq!(h["x-xbl-pfn"], PFN);
        assert!(h["ms-cv"].ends_with(".0"));
        let base = format!("{HOST_BASE}/xuid({})/scids/{SCID}", self.xuid);
        let rest = url.strip_prefix(&base).expect("url under base");
        let (path, q) = rest.split_once('?').unwrap_or((rest, ""));
        let q = query(q);
        let mut c = self.cloud.borrow_mut();
        c.log.push(format!("{method} {path}"));
        let lock_ok = |c: &Cloud| c.lock.is_some() && h.get("x-xbl-lock-ext") == c.lock.as_ref();
        let r = match (method, path) {
            ("GET", "") => {
                let start: usize = q.get("continuationToken").map(|t| t.parse().unwrap()).unwrap_or(0);
                let blobs: Vec<Value> = c.slots.iter().skip(start).take(2).map(|s| json!({
                    "fileName": s.file_name, "displayName": s.display_name, "etag": format!("\"{}\"", s.etag), "size": 1
                })).collect();
                let mut paging = json!({});
                if start + 2 < c.slots.len() {
                    paging["continuationToken"] = json!((start + 2).to_string());
                }
                reply(200, json!({"blobs": blobs, "pagingInfo": paging}))
            }
            ("PUT", "/lock") => {
                assert_eq!(h["x-xbl-lock-ver"], "1");
                if c.always_busy || c.busy > 0 {
                    c.busy = c.busy.saturating_sub(1);
                    let mut r = reply(409, json!({"code": "LockHeld"}));
                    if let Some(s) = c.busy_retry_after {
                        r.headers.insert("retry-after".into(), s.to_string());
                    }
                    r
                } else {
                    c.lock = Some(h["x-xbl-lock-ext"].clone());
                    reply(200, Value::Null)
                }
            }
            ("DELETE", "/lock") => {
                c.lock_releases.push(q["newSavesUploaded"].clone());
                if lock_ok(&c) {
                    c.lock = None;
                }
                reply(200, Value::Null)
            }
            ("POST", p) if p.starts_with("/atoms/") => {
                assert!(lock_ok(&c), "write without lock");
                let guid = p["/atoms/".len()..].to_string();
                assert!(valid_guid(&guid) && guid == guid.to_ascii_uppercase());
                let v: Value = serde_json::from_slice(body).unwrap();
                if q.get("commit").map(String::as_str) == Some("true") {
                    if let Some(mut hook) = c.on_commit.take() {
                        hook(&mut *c);
                    }
                    let blocks = c.blocks.remove(&guid).unwrap_or_default();
                    let ids: Vec<u32> = v["blockIds"].as_array().unwrap().iter().map(|b| {
                        let raw = base64_decode(b.as_str().unwrap()).unwrap();
                        u32::from_le_bytes(raw.try_into().unwrap())
                    }).collect();
                    let data: Vec<u8> = ids.iter().flat_map(|i| blocks[i].clone()).collect();
                    assert_eq!(data.len() as u64, v["size"].as_u64().unwrap());
                    assert!(!c.atoms.contains_key(&guid));
                    c.atoms.insert(guid, data);
                    reply(200, Value::Null)
                } else {
                    reply(200, json!({"blobUri": format!("https://fakeacct01.blob.core.windows.net/atoms/{guid}?sv=1&sig=abc")}))
                }
            }
            ("PUT", p) if p.starts_with("/savedgames/") => {
                assert!(lock_ok(&c), "write without lock");
                let name = decode(&p["/savedgames/".len()..]);
                assert!(q.contains_key("clientFileTime") && q.contains_key("displayName"));
                let v: Value = serde_json::from_slice(body).unwrap();
                let files: Vec<(String, String)> = v["atoms"].as_array().unwrap().iter()
                    .map(|a| (a["name"].as_str().unwrap().to_string(), a["atom"].as_str().unwrap().to_string()))
                    .collect();
                for (_, g) in &files {
                    assert!(c.atoms.contains_key(g), "unknown atom");
                }
                let i = c.slots.iter().position(|s| s.file_name.eq_ignore_ascii_case(&format!("{name},savedGame"))).unwrap();
                if h.get("if-match") != Some(&format!("\"{}\"", c.slots[i].etag)) {
                    reply(412, json!({"code": "PreconditionFailed"}))
                } else {
                    c.slots[i].files = files;
                    c.slots[i].etag += 1;
                    reply(200, Value::Null)
                }
            }
            ("GET", p) if p.ends_with(",binary") => {
                let g = p[1..p.len() - 7].to_string();
                if c.fail_atom_get.as_ref() == Some(&g) {
                    reply(503, json!({"code": "Busy"}))
                } else {
                    match c.atoms.get(&g) {
                        Some(d) => Reply { status: 200, headers: BTreeMap::new(), body: d.clone() },
                        None => reply(404, Value::Null),
                    }
                }
            }
            ("GET", p) => {
                let name = decode(&p[1..]);
                match c.slots.iter().find(|s| s.file_name == name) {
                    Some(s) => {
                        let mut r = reply(200, c.manifest_json(s));
                        r.headers.insert("etag".into(), format!("\"{}\"", s.etag));
                        r
                    }
                    None => reply(404, Value::Null),
                }
            }
            _ => panic!("unexpected {method} {path}"),
        };
        Ok(r)
    }

    fn put_blob(&mut self, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<u16> {
        assert!(allowed_upload_url(url.split("&comp=").next().unwrap()));
        assert!(headers.iter().any(|(k, v)| k == "x-ms-blob-type" && v == "BlockBlob"));
        let mut c = self.cloud.borrow_mut();
        if c.fail_blob {
            return Ok(500);
        }
        let (path, q) = url.split_once('?').unwrap();
        let q = query(q);
        assert_eq!(q["comp"], "block");
        let guid = path.rsplit('/').next().unwrap().to_string();
        let idx = u32::from_le_bytes(base64_decode(&q["blockid"]).unwrap().try_into().unwrap());
        c.blocks.entry(guid).or_default().insert(idx, body.to_vec());
        Ok(201)
    }
}

// ---------------------------------------------------------------- fixtures

struct Env {
    dir: PathBuf,
    cloud: Rc<RefCell<Cloud>>,
    sleeps: Rc<RefCell<Vec<u64>>>,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn env() -> Env {
    let dir = std::env::temp_dir().join(format!("xbox-cloud-test-{}", hex(&random_bytes::<8>())));
    fs::create_dir_all(&dir).unwrap();
    let mut cloud = Cloud::default();
    cloud.add("Slot1,savedGame", "Slot 1", Shape::Map, &[("save.dat", b"slot one data"), ("thumb.png", b"PNG1")]);
    cloud.add("Slot2,savedGame", "Slot: 2?", Shape::List, &[("save.dat", b"slot two data"), ("meta", b"{}")]);
    cloud.add("Settings", "", Shape::Map, &[("prefs", b"prefs")]);
    Env { dir, cloud: Rc::new(RefCell::new(cloud)), sleeps: Rc::default() }
}

impl Env {
    fn storage_as(&self, xuid: &str) -> Storage {
        let sleeps = self.sleeps.clone();
        Storage::new(
            Box::new(Fake { xuid: xuid.into(), cloud: self.cloud.clone() }),
            SCID,
            self.dir.join("locks.json"),
            Box::new(move |d: Duration| sleeps.borrow_mut().push(d.as_secs())),
        )
    }
    fn storage(&self) -> Storage {
        self.storage_as(XUID)
    }
    fn download(&self) -> PathBuf {
        download(&mut self.storage(), &self.dir).unwrap()
    }
    fn send(&self, batch: &Path) -> Result<PathBuf> {
        send(&mut self.storage(), &self.dir, batch, &mut |_| {})
    }
    fn snapshot(&self) -> Vec<(String, u32, Vec<(String, String)>)> {
        self.cloud.borrow().slots.iter().map(|s| (s.file_name.clone(), s.etag, s.files.clone())).collect()
    }
}

fn editable(batch: &Path, container: usize, file: &str) -> PathBuf {
    let ws: Value = serde_json::from_slice(&fs::read(batch.join("workspace.json")).unwrap()).unwrap();
    let f = ws["containers"][container]["files"].as_array().unwrap().iter().find(|f| f["name"] == file).unwrap().clone();
    batch.join(f["path"].as_str().unwrap())
}

fn edit(batch: &Path, container: usize, file: &str, data: &[u8]) {
    fs::write(editable(batch, container, file), data).unwrap();
}

fn err_text(r: Result<PathBuf>) -> String {
    match r {
        Ok(p) => panic!("expected an error, got {}", p.display()),
        Err(e) => e.to_string(),
    }
}

fn downloads(e: &Env) -> Vec<String> {
    fs::read_dir(e.dir.join("downloads")).map(|r| r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------- tests

#[test]
fn download_layout_and_verification() {
    let e = env();
    let batch = e.download();
    let name = batch.file_name().unwrap().to_str().unwrap();
    assert_eq!(name.len(), "2026-01-01_00-00-00_000000".len());
    for f in ["title_metadata.json", "container-index.json", "backup.json", "workspace.json",
              "containers/0000/manifest.raw.json", "containers/0001/atoms/0001.bin", "containers/0002/atoms/0000.bin"] {
        assert!(batch.join(f).is_file(), "{f}");
    }
    let meta: Value = serde_json::from_slice(&fs::read(batch.join("title_metadata.json")).unwrap()).unwrap();
    assert_eq!(meta["title_id"], TITLE_ID);
    assert_eq!(meta["xuid"], XUID);
    let index: Value = serde_json::from_slice(&fs::read(batch.join("container-index.json")).unwrap()).unwrap();
    assert_eq!(index.as_array().unwrap().len(), 2, "two list pages");
    assert!(index[0]["raw_body_hex"].as_str().unwrap().len() > 10);

    let (backup, bytes) = verify_backup(&batch).unwrap();
    assert_eq!(backup["environment"], "microsoft-live");
    assert_eq!(backup["containers"].as_array().unwrap().len(), 3);
    assert!(backup["files"].get("backup.json").is_none());
    assert_eq!(backup["files"].as_object().unwrap().len(), 2 + 3 + 5);
    let ws: Value = serde_json::from_slice(&fs::read(batch.join("workspace.json")).unwrap()).unwrap();
    assert_eq!(ws["backup_sha256"], sha256_hex(&bytes));
    assert_eq!(ws["containers"][1]["files"][0]["path"], "editable/0001-Slot_ 2_/0000-save.dat");
    assert_eq!(fs::read(editable(&batch, 0, "thumb.png")).unwrap(), b"PNG1");
    // Raw manifest is byte-exact.
    let raw = fs::read(batch.join("containers/0000/manifest.raw.json")).unwrap();
    let c = e.cloud.borrow();
    assert_eq!(raw, serde_json::to_vec(&c.manifest_json(&c.slots[0])).unwrap());
    drop(c);
    assert_eq!(downloads(&e).len(), 1, "no temp folders left");
}

#[test]
fn send_replaces_only_edited_files_and_reads_back() {
    let e = env();
    let batch = e.download();
    let before = e.snapshot();
    let big: Vec<u8> = (0..(BLOCK_SIZE + 12345)).map(|i| (i * 7) as u8).collect();
    edit(&batch, 1, "save.dat", &big);
    let mut msgs = Vec::new();
    let fresh = send(&mut e.storage(), &e.dir, &batch, &mut |m| msgs.push(m.to_string())).unwrap();
    let after = e.snapshot();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[1].2[1], before[1].2[1], "unedited file keeps its atom");
    assert_ne!(after[1].2[0].1, before[1].2[0].1);
    assert_eq!(e.cloud.borrow().file(1, "save.dat").1, big);
    assert!(e.cloud.borrow().lock.is_none());
    assert_eq!(e.cloud.borrow().lock_releases, vec!["true"]);
    let sent: Value = serde_json::from_slice(&fs::read(fresh.join("sent.json")).unwrap()).unwrap();
    assert_eq!(sent, json!({"restore": false, "from": batch.file_name().unwrap().to_str().unwrap()}));
    assert_eq!(fs::read(editable(&fresh, 1, "save.dat")).unwrap(), big);
    let locks: Value = serde_json::from_slice(&fs::read(e.dir.join("locks.json")).unwrap()).unwrap();
    assert!(locks.as_object().unwrap().is_empty());
    let transfers: Vec<_> = fs::read_dir(e.dir.join("transfers")).unwrap().collect();
    let t = transfers[0].as_ref().unwrap().path();
    let j: Value = serde_json::from_slice(&fs::read(t.join("journal.json")).unwrap()).unwrap();
    assert_eq!(j["outcome"], "verified");
    assert!(t.join("before-upload/backup.json").is_file());
    // List-shaped manifest kept its shape.
    let c = e.cloud.borrow();
    let m = c.manifest_json(&c.slots[1]);
    assert!(m["Atoms"].is_array());
}

#[test]
fn nothing_changed_is_an_error() {
    let e = env();
    let batch = e.download();
    assert!(err_text(e.send(&batch)).contains("Nothing to send"));
}

#[test]
fn refuses_cloud_changed_since_download() {
    let e = env();
    let batch = e.download();
    e.cloud.borrow_mut().game_saves(0, "save.dat", b"newer game save");
    let snap = e.snapshot();
    edit(&batch, 0, "save.dat", b"my edit");
    let msg = err_text(e.send(&batch));
    assert!(msg.contains("changed since this download"), "{msg}");
    assert!(msg.contains("Nothing was written"), "{msg}");
    assert_eq!(e.snapshot(), snap);
    assert!(!e.cloud.borrow().log.iter().any(|l| l.starts_with("POST")));
    assert!(e.cloud.borrow().lock.is_none());
}

#[test]
fn stops_if_game_saves_mid_send() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "save.dat", b"my edit");
    e.cloud.borrow_mut().on_commit = Some(Box::new(|c: &mut Cloud| c.game_saves(0, "save.dat", b"game wrote this")));
    let msg = err_text(e.send(&batch));
    assert!(msg.contains("while sending"), "{msg}");
    assert!(msg.contains("may have been written") && msg.contains("backup from just before sending"), "{msg}");
    assert_eq!(e.cloud.borrow().file(0, "save.dat").1, b"game wrote this");
    assert!(!e.cloud.borrow().log.iter().any(|l| l.starts_with("PUT /savedgames")));
    assert_eq!(e.cloud.borrow().lock_releases, vec!["true"]);
}

#[test]
fn waits_while_lock_held_then_succeeds() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "thumb.png", b"PNG2");
    {
        let mut c = e.cloud.borrow_mut();
        c.busy = 2;
        c.busy_retry_after = Some(1);
    }
    let mut msgs = Vec::new();
    send(&mut e.storage(), &e.dir, &batch, &mut |m| msgs.push(m.to_string())).unwrap();
    assert_eq!(*e.sleeps.borrow(), vec![5, 5], "Retry-After clamped to 5");
    assert_eq!(msgs.iter().filter(|m| m.contains("waiting")).count(), 2);
    assert_eq!(e.cloud.borrow().file(0, "thumb.png").1, b"PNG2");
}

#[test]
fn gives_up_when_lock_stays_held_and_leaves_cloud_intact() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "save.dat", b"x");
    let snap = e.snapshot();
    e.cloud.borrow_mut().always_busy = true;
    let msg = err_text(e.send(&batch));
    assert!(msg.contains("Another device"), "{msg}");
    assert!(msg.contains("Nothing was written"));
    assert_eq!(*e.sleeps.borrow(), vec![30, 30, 60, 60]);
    assert_eq!(e.snapshot(), snap);
}

#[test]
fn failed_upload_leaves_originals_and_other_slots_intact() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "save.dat", b"edit 0");
    edit(&batch, 1, "meta", b"edit 1");
    let snap = e.snapshot();
    e.cloud.borrow_mut().fail_blob = true;
    let msg = err_text(e.send(&batch));
    assert!(msg.contains("upload block"), "{msg}");
    assert_eq!(e.snapshot(), snap);
    assert!(e.cloud.borrow().lock.is_none());
    let t = fs::read_dir(e.dir.join("transfers")).unwrap().next().unwrap().unwrap().path();
    let j: Value = serde_json::from_slice(&fs::read(t.join("journal.json")).unwrap()).unwrap();
    assert_eq!(j["outcome"], "partial-or-uncertain");
}

#[test]
fn refuses_another_account() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "save.dat", b"x");
    let msg = err_text(send(&mut e.storage_as("2533274999999999"), &e.dir, &batch, &mut |_| {}));
    assert!(msg.contains("different Xbox account"), "{msg}");
    assert!(!msg.contains("2533274"));
    assert!(e.cloud.borrow().lock_releases.is_empty());
}

#[test]
fn refuses_non_saved_game_container() {
    let e = env();
    let batch = e.download();
    edit(&batch, 2, "prefs", b"x");
    assert!(err_text(e.send(&batch)).contains("saved-game"));
}

#[test]
fn corrupted_or_tampered_download_refused() {
    let e = env();
    let batch = e.download();
    edit(&batch, 0, "save.dat", b"x");
    let atom = batch.join("containers/0001/atoms/0000.bin");
    let good = fs::read(&atom).unwrap();
    fs::write(&atom, b"corrupt").unwrap();
    assert!(err_text(e.send(&batch)).contains("changed or damaged"));
    fs::write(&atom, &good).unwrap();

    let ws = batch.join("workspace.json");
    let orig = fs::read(&ws).unwrap();
    let mut v: Value = serde_json::from_slice(&orig).unwrap();
    v["backup_sha256"] = json!("00");
    fs::write(&ws, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(err_text(e.send(&batch)).contains("does not belong"));

    let mut v: Value = serde_json::from_slice(&orig).unwrap();
    v["containers"][0]["files"][0]["path"] = json!("../../outside");
    fs::write(&ws, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(err_text(e.send(&batch)).contains("escapes"));
    assert!(e.cloud.borrow().lock_releases.is_empty());
}

#[test]
fn interrupted_download_leaves_no_half_download() {
    let e = env();
    let g = e.cloud.borrow().slots[1].files[1].1.clone();
    e.cloud.borrow_mut().fail_atom_get = Some(g);
    let msg = err_text(download(&mut e.storage(), &e.dir));
    assert!(msg.contains("status: 503") && msg.contains("Busy"), "{msg}");
    assert_eq!(*e.sleeps.borrow(), vec![1, 2]);
    assert!(downloads(&e).is_empty(), "{:?}", downloads(&e));
}

#[test]
fn duplicate_names_refused() {
    let e = env();
    e.cloud.borrow_mut().add("dup,savedGame", "d", Shape::List, &[("Data", b"1"), ("data", b"2")]);
    assert!(err_text(download(&mut e.storage(), &e.dir)).contains("same file name"));
    let e = env();
    e.cloud.borrow_mut().add("SLOT1,savedGame", "d", Shape::Map, &[("a", b"1")]);
    assert!(err_text(download(&mut e.storage(), &e.dir)).contains("repeated name"));
    assert!(downloads(&e).is_empty());
}

#[test]
fn stale_lock_released_at_start_of_send() {
    let e = env();
    let batch = e.download();
    let s = e.storage();
    s.remember_lock("OLDLOCKID").unwrap();
    drop(s);
    edit(&batch, 0, "save.dat", b"x");
    e.send(&batch).unwrap();
    assert_eq!(e.cloud.borrow().lock_releases, vec!["false", "true"]);
}

#[test]
fn upload_url_filter() {
    let ok = ["https://abc.blob.core.windows.net/c/x?sv=1&sig=a%2Bb", "https://abcdefghijklmnopqrstuvwx.blob.core.windows.net/a/b"];
    for u in ok {
        assert!(allowed_upload_url(u), "{u}");
    }
    let bad = [
        "http://abc.blob.core.windows.net/c/x",
        "https://ab.blob.core.windows.net/c/x",
        "https://abcdefghijklmnopqrstuvwxy.blob.core.windows.net/c/x",
        "https://ABC.blob.core.windows.net/c/x",
        "https://abc.blob.core.windows.net.evil.com/c/x",
        "https://abc.blob.core.windows.net:443/c/x",
        "https://abc.blob.core.windows.net",
        "https://abc.blob.core.windows.net/c/../x",
        "https://abc.blob.core.windows.net/c/%2e%2e/x",
        "https://abc.blob.core.windows.net/c%2Fx",
        "https://abc.blob.core.windows.net/c%5cx",
        "https://user@abc.blob.core.windows.net/c",
        "https://abc.blob.core.windows.net/c#frag",
        "https://abc.blob.core.windows.net/c x",
        "https://abc.blob.core.windows.net/c\\x",
        "https://evil.com/abc.blob.core.windows.net/x",
        "",
    ];
    for u in bad {
        assert!(!allowed_upload_url(u), "{u}");
    }
}

#[test]
fn manifest_rebuild_keeps_shape() {
    let a = "11111111-1111-1111-1111-111111111111";
    let b = "22222222-2222-2222-2222-222222222222";
    let n = "33333333-3333-3333-3333-333333333333".to_string();
    let replace: BTreeMap<_, _> = [("x".to_string(), (n.clone(), 9u64))].into();

    let map = json!({"atoms": {"x": format!("{a},binary"), "y": format!("{b},binary")}, "v": 1});
    let out = rebuild_manifest(&map, &replace).unwrap();
    assert_eq!(out, json!({"atoms": {"x": format!("{n},binary"), "y": format!("{b},binary")}, "v": 1}));

    let list = json!({"Atoms": [{"Name": "x", "Atom": a, "Size": 3, "Z": [1]}, {"Name": "y", "Atom": format!("{b},binary"), "Size": 4}], "q": null});
    let out = rebuild_manifest(&list, &replace).unwrap();
    assert_eq!(out, json!({"Atoms": [{"Name": "x", "Atom": n, "Size": 9, "Z": [1]}, {"Name": "y", "Atom": format!("{b},binary"), "Size": 4}], "q": null}));

    let missing: BTreeMap<_, _> = [("nope".to_string(), (n, 1u64))].into();
    assert!(rebuild_manifest(&map, &missing).is_err());
}

#[test]
fn helpers() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"foob"), "Zm9vYg==");
    assert_eq!(base64(&0u32.to_le_bytes()), "AAAAAA==");
    assert_eq!(base64_decode("Zm9vYmFy").unwrap(), b"foobar");
    assert_eq!(safe_name("CON"), "_CON");
    assert_eq!(safe_name("com1.txt"), "_com1.txt");
    assert_eq!(safe_name("a<b>:c. "), "a_b__c");
    assert_eq!(safe_name(&"x".repeat(300)).len(), 100);
    assert_eq!(encode("Slot 1,savedGame", b",._-"), "Slot%201,savedGame");
    assert!(safe_join(Path::new("r"), "a/../b").is_err());
    assert!(safe_join(Path::new("r"), "C:/x").is_err());
    assert!(safe_join(Path::new("r"), "/x").is_err());
    assert!(valid_guid(&new_guid()));
}

#[test]
#[ignore = "needs a real signed-in Windows PC with GTA VI cloud saves"]
fn live_download() {
    let p = with_xbox(|s, d| download(s, d)).unwrap();
    verify_backup(&p).unwrap();
}

#[test]
#[ignore = "needs a real signed-in Windows PC; rewrites one save slot with identical data"]
fn live_resend_unchanged() {
    with_xbox(|s, d| {
        let batch = download(s, d)?;
        let (backup, _) = verify_backup(&batch)?;
        let slot = backup["containers"]
            .as_array()
            .and_then(|l| l.iter().find(|c| c["container"]["fileName"].as_str().is_some_and(|n| n.to_lowercase().ends_with(",savedgame"))))
            .and_then(|c| c["container"]["fileName"].as_str().map(String::from))
            .ok_or("no saved game")?;
        resend_unchanged(s, d, &batch, &slot, &mut |m| println!("{m}"))
    })
    .unwrap();
}
