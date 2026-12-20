//! An in-memory Xbox cloud (Connected Storage plus the blob upload address) to drive download and send end to end.
use super::*;
use crate::xbox_asav::fixture_with_payload;

const XUID: &str = "2535400000000001";

struct Saved {
    display: String,
    etag: u32,
    atoms: Vec<(String, String)>,
}

#[derive(Default)]
struct Cloud {
    containers: BTreeMap<String, Saved>,
    atoms: BTreeMap<String, Vec<u8>>,
    blocks: BTreeMap<String, Vec<(String, Vec<u8>)>>,
    locked: Option<String>,
    busy_locks: u32,
    lock_puts: u32,
    lock_deletes: u32,
    updates: u32,
    /// Bump this container's version the next time its manifest is read (the game saved meanwhile).
    sync_on_read: Option<String>,
    unsigned_requests: Vec<String>,
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn query(q: &str) -> BTreeMap<String, String> {
    q.split('&').filter(|p| !p.is_empty()).filter_map(|p| p.split_once('=')).map(|(k, v)| (unquote(k), unquote(v))).collect()
}

fn reply(status: u16, body: Vec<u8>, headers: &[(&str, String)]) -> Reply {
    Reply { status, body, headers: headers.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
}

impl Cloud {
    fn new(slots: &[(u32, u8)]) -> Self {
        let mut cloud = Self::default();
        for (i, &(n, payload)) in slots.iter().enumerate() {
            let (data, head) = fixture_with_payload(n, payload);
            let mut atoms = vec![];
            for (name, bytes) in [("Save Game Data", data), ("Save Game Header", head.to_vec())] {
                let id = format!("{:08X}-0000-4000-8000-{:012X}", i, cloud.atoms.len());
                cloud.atoms.insert(id.to_ascii_lowercase(), bytes);
                atoms.push((name.to_owned(), format!("{id},binary")));
            }
            cloud.containers.insert(format!("SARC{n:04},savedgame"), Saved { display: format!("SARC{n:04}"), etag: 1, atoms });
        }
        // Real downloads also hold ASAV profile containers that aren't story slots.
        let mut profile = b"ASAV\x02\x00\x00\x00".to_vec();
        profile.resize(2012, 7);
        let mut atoms = vec![];
        for (k, (name, bytes)) in [("Save Game Data", profile), ("Save Game Header", vec![6; 296])].into_iter().enumerate() {
            let id = format!("FFFFFFFF-0000-4000-8000-{k:012X}");
            cloud.atoms.insert(id.to_ascii_lowercase(), bytes);
            atoms.push((name.to_owned(), format!("{id},binary")));
        }
        cloud.containers.insert("Player,savedgame".into(), Saved { display: "Player".into(), etag: 1, atoms });
        cloud
    }

    fn data_of(&self, container: &str, file: &str) -> Vec<u8> {
        let c = &self.containers[container];
        let id = &c.atoms.iter().find(|(n, _)| n == file).unwrap().1;
        self.atoms[&id.split(',').next().unwrap().to_ascii_lowercase()].clone()
    }
}

impl Wire for Cloud {
    fn signed(&mut self, method: &str, url: &str, headers: &[(String, String)], body: &[u8], _refresh: bool) -> Result<Reply> {
        let root = format!("{STORAGE}/connectedstorage/users/xuid({XUID})/scids/{GTA6_SCID}");
        let Some(rest) = url.strip_prefix(&root) else {
            self.unsigned_requests.push(url.into());
            return Ok(reply(403, vec![], &[]));
        };
        let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
        let (path, q) = rest.split_once('?').map_or((rest, ""), |(p, q)| (p, q));
        let q = query(q);
        let ours = |cloud: &Cloud| cloud.locked.is_some() && header("x-xbl-lock-ext") == cloud.locked;
        match (method, path) {
            ("GET", "") => {
                let blobs: Vec<_> = self.containers.iter().map(|(name, c)| json!({"fileName": name, "displayName": c.display, "etag": format!("\"{}\"", c.etag)})).collect();
                Ok(reply(200, serde_json::to_vec(&json!({"blobs": blobs, "pagingInfo": {}}))?, &[]))
            }
            ("PUT", "/lock") => {
                self.lock_puts += 1;
                if self.busy_locks > 0 {
                    self.busy_locks -= 1;
                    return Ok(reply(409, br#"{"code":"2019"}"#.to_vec(), &[]));
                }
                self.locked = header("x-xbl-lock-ext");
                Ok(reply(200, b"{}".to_vec(), &[]))
            }
            ("DELETE", "/lock") => {
                self.lock_deletes += 1;
                self.locked = None;
                Ok(reply(200, vec![], &[]))
            }
            ("POST", p) if p.starts_with("/atoms/") => {
                assert!(ours(self), "an upload without our lock");
                let id = p["/atoms/".len()..].to_owned();
                if q.get("commit").map(String::as_str) == Some("true") {
                    let order: Value = serde_json::from_slice(body)?;
                    let blocks = self.blocks.remove(&id).unwrap_or_default();
                    let mut data = vec![];
                    for want in order["blockIds"].as_array().unwrap() {
                        data.extend(&blocks.iter().find(|(b, _)| b == want.as_str().unwrap()).unwrap().1);
                    }
                    assert_eq!(Some(data.len() as u64), order["size"].as_u64());
                    self.atoms.insert(id.to_ascii_lowercase(), data);
                    return Ok(reply(201, vec![], &[]));
                }
                Ok(reply(200, serde_json::to_vec(&json!({"blobUri": format!("https://mockstore01.blob.core.windows.net/saves/{id}?sv=2020&sig=abc%2Bdef")}))?, &[]))
            }
            ("PUT", p) if p.starts_with("/savedgames/") => {
                assert!(ours(self), "an update without our lock");
                let name = format!("{},savedgame", unquote(&p["/savedgames/".len()..]));
                let c = self.containers.get_mut(&name).unwrap();
                if header("If-Match") != Some(format!("\"{}\"", c.etag)) {
                    return Ok(reply(412, vec![], &[]));
                }
                let wire: Value = serde_json::from_slice(body)?;
                c.atoms = wire["atoms"].as_array().unwrap().iter().map(|a| (a["name"].as_str().unwrap().to_owned(), format!("{},binary", a["atom"].as_str().unwrap()))).collect();
                c.etag += 1;
                assert_eq!(q.get("displayName"), Some(&c.display));
                self.updates += 1;
                Ok(reply(200, vec![], &[]))
            }
            ("GET", p) if p.ends_with(",binary") => {
                let id = unquote(&p[1..]).split(',').next().unwrap().to_ascii_lowercase();
                Ok(self.atoms.get(&id).map_or_else(|| reply(404, vec![], &[]), |d| reply(200, d.clone(), &[])))
            }
            ("GET", p) => {
                let name = unquote(&p[1..]);
                if self.sync_on_read.as_deref() == Some(name.as_str()) {
                    self.sync_on_read = None;
                    self.containers.get_mut(&name).unwrap().etag += 1;
                }
                let Some(c) = self.containers.get(&name) else { return Ok(reply(404, vec![], &[])) };
                let atoms: serde_json::Map<_, _> = c.atoms.iter().map(|(n, a)| (n.clone(), json!(a))).collect();
                Ok(reply(200, serde_json::to_vec(&json!({"atoms": atoms}))?, &[("etag", format!("\"{}\"", c.etag))]))
            }
            _ => panic!("unexpected request {method} {rest}"),
        }
    }

    fn blob_put(&mut self, url: &str, _headers: &[(&str, &str)], body: &[u8]) -> Result<u16> {
        assert!(blob_address(url), "{url}");
        let path = url.strip_prefix("https://mockstore01.blob.core.windows.net/saves/").unwrap();
        let (id, q) = path.split_once('?').unwrap();
        assert!(q.starts_with("sv=2020&sig=abc%2Bdef&comp=block&blockid="), "SAS query must be kept byte for byte: {q}");
        let block = query(q)["blockid"].clone();
        self.blocks.entry(id.to_owned()).or_default().push((block, body.to_vec()));
        Ok(201)
    }
}

fn storage<'a>(cloud: &'a mut Cloud, data: &Path) -> Storage<'a> {
    let mut s = Storage::new(cloud, XUID, Some(data.join("locks.json"))).unwrap();
    s.sleep = |_| {};
    s
}

/// Edits one story slot's editable copy the way staging does: a valid ASAV file with new contents.
fn edit(batch: &Path, slot: u32, payload: u8) {
    let w = read_json(&batch.join("workspace.json")).unwrap();
    let c = w["containers"].as_array().unwrap().iter().find(|c| c["name"] == format!("SARC{slot:04},savedgame")).unwrap();
    let (data, head) = fixture_with_payload(slot, payload);
    for (name, bytes) in [("Save Game Data", data.as_slice()), ("Save Game Header", head.as_slice())] {
        let f = c["files"].as_array().unwrap().iter().find(|f| f["name"] == name).unwrap();
        fs::write(batch.join(f["path"].as_str().unwrap()), bytes).unwrap();
    }
}

#[test]
fn helpers_match_python() {
    assert_eq!(b64_encode(b""), "");
    assert_eq!(b64_encode(&0u32.to_le_bytes()), "AAAAAA==");
    assert_eq!(b64_encode(&7u32.to_le_bytes()), "BwAAAA==");
    for n in 0..40u8 {
        let data: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
        assert_eq!(b64_decode(&b64_encode(&data)).unwrap(), data);
    }
    assert_eq!(quote("SARC0001,savedgame", ",._-"), "SARC0001,savedgame");
    assert_eq!(quote("a b/c", ""), "a%20b%2Fc");
    assert_eq!(urlencode(&[("blockid", "AAAAAA=="), ("displayName", "Slot 1 + 2")]), "blockid=AAAAAA%3D%3D&displayName=Slot+1+%2B+2");
    assert_eq!(canonical(&json!({"b": 1, "a": [2, {"d": "é", "c": null}]})), r#"{"a":[2,{"c":null,"d":"é"}],"b":1}"#.as_bytes());
    assert!(stamp().len() == 26);
    assert_eq!(safe_name("CON"), "file_CON");
    assert_eq!(safe_name("Save Game Data"), "Save Game Data");
    assert_eq!(safe_name("a:b?"), "a_b_");
}

#[test]
fn upload_addresses_are_only_azure_blobs() {
    assert!(blob_address("https://abc123.blob.core.windows.net/c/x?sv=1&sig=a%2Bb"));
    for bad in [
        "http://abc123.blob.core.windows.net/c/x",
        "https://abc123.blob.core.windows.net.evil.com/c/x",
        "https://evil.com/abc123.blob.core.windows.net/x",
        "https://user@abc123.blob.core.windows.net/c/x",
        "https://abc123.blob.core.windows.net:8443/c/x",
        "https://abc123.blob.core.windows.net/c/../x",
        "https://abc123.blob.core.windows.net/c/%2e%2e/x",
        "https://ab.blob.core.windows.net/c/x",
    ] {
        assert!(!blob_address(bad), "{bad}");
    }
}

#[test]
fn manifests_keep_their_shape_when_rebuilt() {
    let id = |n: u8| format!("{n:08X}-0000-4000-8000-000000000000,binary");
    let map = json!({"atoms": {"Save Game Data": id(1), "Save Game Header": id(2)}, "version": 9});
    let list = json!({"Atoms": [{"Name": "Save Game Data", "Atom": id(1), "Size": 10}, {"Name": "Save Game Header", "Atom": id(2), "Size": 5}]});
    let change = BTreeMap::from([("Save Game Data".to_owned(), (id(3), 12u64))]);
    let a = rebuild_manifest(&map, &change).unwrap();
    assert_eq!(a, json!({"atoms": {"Save Game Data": id(3), "Save Game Header": id(2)}, "version": 9}));
    let b = rebuild_manifest(&list, &change).unwrap();
    assert_eq!(b["Atoms"][0], json!({"Name": "Save Game Data", "Atom": id(3), "Size": 12}));
    assert_eq!(b["Atoms"][1], list["Atoms"][1]);
    assert!(rebuild_manifest(&map, &BTreeMap::from([("Other".to_owned(), (id(3), 1))])).is_err());
    assert!(atoms_of(&json!({"atoms": {"x": "not-an-id"}})).is_err());
    assert_eq!(reference_fingerprint(&map).unwrap(), reference_fingerprint(&json!({"atoms": [{"name": "Save Game Header", "atom": id(2)}, {"name": "Save Game Data", "atom": id(1)}]})).unwrap());
}

#[test]
fn download_writes_a_set_vice_opens() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10), (2, 20), (3, 30)]);
    let folder = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    assert_eq!(folder.parent().unwrap(), dir.path().join("downloads"));
    let opened = crate::xbox_backup::Download::open(folder.clone()).unwrap();
    assert!(opened.summary.indexed);
    assert_eq!(opened.summary.slots.len(), 3);
    assert!(folder.join("workspace.json").is_file());
    assert!(!folder.join("sent.json").exists());
    let target = read_json(&folder.join("title_metadata.json")).unwrap();
    assert_eq!(target["xuid"], XUID);
    assert_eq!(target["title_id"], GTA6_TITLE_ID);
    assert!(cloud.unsigned_requests.is_empty());
    assert_eq!(cloud.lock_puts, 0, "a download never locks or writes");
    // No half-made folder is left behind.
    assert_eq!(fs::read_dir(dir.path().join("downloads")).unwrap().count(), 1);
}

#[test]
fn send_replaces_only_edited_files_and_reads_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10), (2, 20)]);
    let untouched = cloud.data_of("SARC0002,savedgame", "Save Game Data");
    let header = cloud.data_of("SARC0001,savedgame", "Save Game Header");
    let batch = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    edit(&batch, 1, 99);
    let mut notes = vec![];
    let after = send(&mut storage(&mut cloud, dir.path()), dir.path(), &batch, &mut |s| notes.push(s.to_owned())).unwrap();

    assert_eq!(cloud.data_of("SARC0001,savedgame", "Save Game Data"), fixture_with_payload(1, 99).0);
    assert_eq!(cloud.data_of("SARC0001,savedgame", "Save Game Header"), fixture_with_payload(1, 99).1.to_vec());
    assert_ne!(header, fixture_with_payload(1, 99).1.to_vec());
    assert_eq!(cloud.data_of("SARC0002,savedgame", "Save Game Data"), untouched);
    assert_eq!(cloud.updates, 1);
    assert_eq!((cloud.lock_puts, cloud.lock_deletes, cloud.locked.clone()), (1, 1, None));
    assert!(!read_json(&dir.path().join("locks.json")).unwrap().as_object().unwrap().contains_key(&format!("{XUID}/{GTA6_SCID}")));

    // The read-back is a normal download with sent.json, which xbox_sync's return check looks for.
    let sent = read_json(&after.join("sent.json")).unwrap();
    assert_eq!(sent, json!({"restore": false, "from": batch.file_name().unwrap().to_str().unwrap()}));
    crate::xbox_backup::Download::open(after.clone()).unwrap();
    let journal = fs::read_dir(dir.path().join("transfers")).unwrap().next().unwrap().unwrap().path().join("journal.json");
    assert_eq!(read_json(&journal).unwrap()["outcome"], "verified");
    assert!(notes.iter().any(|n| n.starts_with("Sending SARC0001")));

    // Sending the same download again finds nothing new to write... and the read-back has nothing to send.
    assert!(send(&mut storage(&mut cloud, dir.path()), dir.path(), &after, &mut |_| {}).unwrap_err().to_string().starts_with("Nothing to send"));
}

#[test]
fn send_refuses_a_cloud_that_changed_since_download() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10)]);
    let batch = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    edit(&batch, 1, 77);
    cloud.containers.get_mut("SARC0001,savedgame").unwrap().etag += 1;
    let before = cloud.data_of("SARC0001,savedgame", "Save Game Data");
    let err = send(&mut storage(&mut cloud, dir.path()), dir.path(), &batch, &mut |_| {}).unwrap_err().to_string();
    assert!(err.contains("changed since this download"), "{err}");
    assert!(err.contains("Nothing was written"), "{err}");
    assert_eq!(cloud.updates, 0);
    assert_eq!(cloud.data_of("SARC0001,savedgame", "Save Game Data"), before);
    assert_eq!(cloud.locked, None, "the lock is given back after a refusal");
}

#[test]
fn send_stops_when_the_game_saves_during_the_send() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10)]);
    let batch = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    edit(&batch, 1, 55);
    // The fresh backup reads the manifest twice; the third read (just before writing) sees a new version.
    struct Late<'a>(&'a mut Cloud, u32);
    impl Wire for Late<'_> {
        fn signed(&mut self, m: &str, u: &str, h: &[(String, String)], b: &[u8], r: bool) -> Result<Reply> {
            if m == "GET" && u.ends_with("/SARC0001,savedgame") {
                self.1 += 1;
                if self.1 == 3 {
                    self.0.sync_on_read = Some("SARC0001,savedgame".into());
                }
            }
            self.0.signed(m, u, h, b, r)
        }
        fn blob_put(&mut self, u: &str, h: &[(&str, &str)], b: &[u8]) -> Result<u16> {
            self.0.blob_put(u, h, b)
        }
    }
    let mut late = Late(&mut cloud, 0);
    let mut s = Storage::new(&mut late, XUID, None).unwrap();
    s.sleep = |_| {};
    let err = send(&mut s, dir.path(), &batch, &mut |_| {}).unwrap_err().to_string();
    assert!(err.contains("changed during the send") && err.contains("Nothing was written"), "{err}");
    drop(s);
    assert_eq!(cloud.updates, 0);
    assert_eq!(cloud.locked, None);
}

#[test]
fn send_waits_while_the_xbox_holds_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10)]);
    let batch = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    edit(&batch, 1, 42);
    cloud.busy_locks = 2;
    let mut waits = 0;
    send(&mut storage(&mut cloud, dir.path()), dir.path(), &batch, &mut |s| waits += s.contains("in use on another device") as u32).unwrap();
    assert_eq!(waits, 2);
    assert_eq!(cloud.updates, 1);

    // A lock held the whole time ends the send without writing.
    let batch = fs::read_dir(dir.path().join("downloads")).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).max().unwrap();
    edit(&batch, 1, 43);
    cloud.busy_locks = 99;
    let err = send(&mut storage(&mut cloud, dir.path()), dir.path(), &batch, &mut |_| {}).unwrap_err().to_string();
    assert!(err.contains("in use on another device"), "{err}");
    assert_eq!(cloud.updates, 1);
}

#[test]
fn send_refuses_another_account() {
    let dir = tempfile::tempdir().unwrap();
    let mut cloud = Cloud::new(&[(1, 10)]);
    let batch = download(&mut storage(&mut cloud, dir.path()), dir.path()).unwrap();
    edit(&batch, 1, 1);
    let mut s = Storage::new(&mut cloud, "2535400000000002", None).unwrap();
    let err = send(&mut s, dir.path(), &batch, &mut |_| {}).unwrap_err().to_string();
    assert!(err.contains("different account"), "{err}");
}

/// A real, read-only download through this PC's Xbox app: no lock, nothing written to the cloud. Run with
/// VICE_XBOX_LIVE_DIR set to an empty folder outside the repository:
/// cargo test --release live_download -- --ignored --nocapture
#[test]
#[ignore = "signs in through this PC's Xbox app and downloads real cloud saves (read-only)"]
fn live_download() {
    let data = PathBuf::from(std::env::var_os("VICE_XBOX_LIVE_DIR").expect("set VICE_XBOX_LIVE_DIR"));
    let started = std::time::Instant::now();
    let mut link = broker::Broker::start(&data, GTA6_SCID).unwrap_or_else(|e| panic!("sign-in: {e}"));
    println!("signed in through the Xbox app in {:.1} s", started.elapsed().as_secs_f32());
    let xuid = link.xuid.clone();
    let mut s = Storage::new(&mut link, &xuid, None).unwrap();
    let folder = download(&mut s, &data).unwrap_or_else(|e| panic!("download: {e}"));
    let b = read_json(&folder.join("backup.json")).unwrap();
    println!("downloaded {} containers, {} files, in {:.1} s", b["containers"].as_array().unwrap().len(),
             b["files"].as_object().unwrap().len(), started.elapsed().as_secs_f32());
    let opened = crate::xbox_backup::Download::open(folder).unwrap_or_else(|e| panic!("VIce couldn't open it: {e}"));
    println!("VIce opened it: {} story slots", opened.summary.slots.len());
    for slot in &opened.summary.slots {
        println!("  {} · {} · {:.2}%", slot.name, slot.mission, slot.percent);
    }
}

/// A real send through this PC's Xbox app that changes no save contents: it downloads, then sends one manual slot
/// (VICE_XBOX_LIVE_SLOT, e.g. SARC0004) back byte for byte. Every write step runs (lock, fresh backup, upload, file list
/// swap, read-back). Fully quit GTA VI on the Xbox first: a send closes it.
/// VICE_XBOX_LIVE_DIR=<empty folder> VICE_XBOX_LIVE_SLOT=SARC0004 cargo test --release live_resend -- --ignored --nocapture
#[test]
#[ignore = "writes to real Xbox cloud saves (the same bytes back) through this PC's Xbox app"]
fn live_resend() {
    let data = PathBuf::from(std::env::var_os("VICE_XBOX_LIVE_DIR").expect("set VICE_XBOX_LIVE_DIR"));
    let slot = std::env::var("VICE_XBOX_LIVE_SLOT").expect("set VICE_XBOX_LIVE_SLOT");
    assert!(crate::xbox_asav::slot_number(&slot).is_some_and(|n| n < 15), "pick a manual SARC slot, not the autosave");
    let mut link = broker::Broker::start(&data, GTA6_SCID).unwrap_or_else(|e| panic!("sign-in: {e}"));
    let xuid = link.xuid.clone();
    let mut s = Storage::new(&mut link, &xuid, Some(data.join("locks.json"))).unwrap();
    let batch = download(&mut s, &data).unwrap_or_else(|e| panic!("download: {e}"));
    let before = crate::xbox_backup::Download::open(batch.clone()).unwrap();
    println!("downloaded; {} story slots", before.summary.slots.len());
    let container = read_json(&batch.join("backup.json")).unwrap()["containers"].as_array().unwrap().iter()
        .map(|c| c["container"]["fileName"].as_str().unwrap().to_owned())
        .find(|n| n.to_ascii_lowercase() == format!("{},savedgame", slot.to_ascii_lowercase()))
        .unwrap_or_else(|| panic!("{slot} isn't in this cloud"));
    let started = std::time::Instant::now();
    let after = send_with(&mut s, &data, &batch, &mut |p| println!("  {p}"), Some(&container)).unwrap_or_else(|e| panic!("send: {e}"));
    println!("sent and read back in {:.1} s", started.elapsed().as_secs_f32());
    let after_set = crate::xbox_backup::Download::open(after.clone()).unwrap();
    assert_eq!(after_set.summary.slots, before.summary.slots, "every story slot reads the same after the send");
    let old = read_json(&batch.join("backup.json")).unwrap();
    let new = read_json(&after.join("backup.json")).unwrap();
    for (a, b) in old["containers"].as_array().unwrap().iter().zip(new["containers"].as_array().unwrap()) {
        let hashes = |c: &Value| c["atoms"].as_array().unwrap().iter().map(|x| x["sha256"].clone()).collect::<Vec<_>>();
        let ids = |c: &Value| c["atoms"].as_array().unwrap().iter().map(|x| x["atom"].clone()).collect::<Vec<_>>();
        let name = a["container"]["fileName"].as_str().unwrap();
        assert_eq!(hashes(a), hashes(b), "{name}: contents unchanged");
        if name == container {
            assert_ne!(ids(a), ids(b), "{name}: written as new cloud files");
            println!("  {name}: new cloud files, identical contents");
        } else {
            assert_eq!(ids(a), ids(b), "{name}: untouched");
        }
    }
    println!("other containers untouched");
}
