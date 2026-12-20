//! Read only the user's selected batch directory. Save Garage writes sent.json
//! after adopting the post-send download (controller.py at 4232e85).
use super::*;
use std::sync::{Arc, mpsc};
use std::time::Duration;

#[derive(Clone)]
pub(crate) struct Inbox {
    folder: PathBuf,
    existing: BTreeSet<String>,
}

fn timestamp(s: &str) -> bool {
    s.len() == 26
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 | 16 => b == b'-',
            10 | 19 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

fn batches(folder: &Path) -> Result<BTreeSet<String>> {
    let metadata = fs::symlink_metadata(folder)?;
    if !metadata.is_dir() || !is_ordinary(&metadata) {
        return Err("Select the original downloads directory.".into());
    }
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some(name) = entry
            .file_name()
            .to_str()
            .filter(|s| timestamp(s))
            .map(str::to_owned)
        else {
            continue;
        };
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.is_dir() && is_ordinary(&meta) {
            names.insert(name);
        }
    }
    Ok(names)
}

fn json(root: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&read_limited(
        &mut original_file(root, name)?,
        MAX_INDEX,
    )?)?)
}

// Do not put the account ID in notices or logs.
fn identity(root: &Path) -> Result<(u64, String, Value)> {
    let target = json(root, "title_metadata.json")?;
    let id = &target["xuid"];
    let user = id
        .as_u64()
        .or_else(|| id.as_str()?.parse().ok())
        .filter(|&n| n != 0)
        .ok_or("This download has no verifiable Xbox account.")?;
    let scope = target["scid"]
        .as_str()
        .ok_or("No Xbox title scope.")?
        .to_ascii_lowercase();
    Ok((user, scope, target["pfn"].clone()))
}

impl Inbox {
    pub fn connect(folder: PathBuf) -> Result<Self> {
        if !folder
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("downloads"))
        {
            return Err(
                "Select the downloads folder inside xbox-cloud, one level above the dated folders."
                    .into(),
            );
        }
        Ok(Self {
            existing: batches(&folder)?,
            folder,
        })
    }

    pub fn before_stage(base: &Download) -> Result<Option<Self>> {
        let Some(parent) = base.root.parent() else {
            return Ok(None);
        };
        if !parent
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("downloads"))
            || !base
                .root
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(timestamp)
        {
            return Ok(None);
        }
        let inbox = Self::connect(parent.to_owned())?;
        let original = identity(&base.root)?;
        for name in inbox.existing.iter().rev() {
            let path = parent.join(name);
            if path == base.root {
                return Ok(Some(inbox));
            }
            if path.join("workspace.json").is_file() && identity(&path)?.0 == original.0 {
                return Err(
                    "A newer Xbox download exists for this account. Open it before staging.".into(),
                );
            }
        }
        Err("The original download directory is missing.".into())
    }

    fn next(&self, from: Option<&Path>) -> Result<Option<PathBuf>> {
        let names = batches(&self.folder)?;
        let mut found = None;
        for name in names.difference(&self.existing) {
            let root = self.folder.join(name);
            if !root.join("workspace.json").is_file() || !root.join("backup.json").is_file() {
                continue;
            }
            if let Some(base) = from {
                if !root.join("sent.json").is_file() {
                    continue;
                }
                let sent = json(&root, "sent.json")?;
                if sent["restore"] != false
                    || sent["from"].as_str() != base.file_name().and_then(|n| n.to_str())
                {
                    continue;
                }
            }
            if found.replace(root).is_some() {
                return Err(
                    "More than one new Xbox set found. Open the intended folder directly.".into(),
                );
            }
        }
        Ok(found)
    }
}

pub(crate) struct ReturnCheck {
    pub base: Arc<Download>,
    pub edited: Arc<Download>,
    pub changes: Vec<String>,
}

fn hashes<'a>(set: &'a Download, name: &str) -> Result<(&'a Fingerprint, &'a Fingerprint)> {
    let i = set
        .summary
        .slots
        .iter()
        .position(|slot| slot.name == name)
        .ok_or("A story slot is missing from the Xbox set.")?;
    let pair = &set.manifest.slots[i];
    let files = file_fingerprints(&set.manifest);
    Ok((files[pair.data.as_str()], files[pair.header.as_str()]))
}

impl ReturnCheck {
    fn verify(&self, returned: &Download) -> Result<String> {
        let base = &self.base;
        if !returned.summary.indexed
            || !base.summary.indexed
            || identity(&base.root)? != identity(&returned.root)?
        {
            return Err(
                "The returned Xbox account or game differs. Check Save Garage before continuing."
                    .into(),
            );
        }
        base.recheck()?;
        self.edited.recheck()?;
        returned.recheck()?;
        if base.summary.slots.len() != returned.summary.slots.len() || self.changes.is_empty() {
            return Err(
                "The returned story slot count differs or there are no edits to verify.".into(),
            );
        }
        let mut changed = 0;
        for slot in &base.summary.slots {
            let name = &slot.name;
            let expected = if self.changes.contains(name) {
                changed += 1;
                let pair = hashes(&self.edited, name)?;
                if pair == hashes(base, name)? {
                    return Err("Expected an edit but the original and draft match.".into());
                }
                pair
            } else {
                hashes(base, name)?
            };
            if expected != hashes(returned, name)? {
                return Err(format!("{name} differs from the expected {}. Keep your backups and check the returned set.",if self.changes.contains(name) {"edit"} else {"untouched original"}).into());
            }
        }
        if changed != self.changes.len() {
            return Err("Incomplete Xbox edit list.".into());
        }
        Ok(format!(
            "Read-back from the cloud matches · {changed} edited · {} untouched story slots. Check in-game.",
            base.summary.slots.len() - changed
        ))
    }
}

pub(crate) enum Event {
    Download(Arc<Download>),
    Matched(String),
}

pub(crate) struct Watch {
    events: mpsc::Receiver<std::result::Result<Event, String>>,
    _stop: mpsc::Sender<()>,
}

impl Watch {
    pub fn start(inbox: Inbox, check: Option<ReturnCheck>) -> Result<Self> {
        let (tx, events) = mpsc::channel();
        let (stop, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("vice-xbox-readback".into())
            .spawn(move || {
                let poll = || -> Result<Option<Event>> {
                    let Some(root) = inbox.next(check.as_ref().map(|c| c.base.path()))? else {
                        return Ok(None);
                    };
                    let download = Download::open(root)?;
                    if !download.summary.indexed {
                        return Err("No indexed Xbox download found.".into());
                    }
                    Ok(Some(match &check {
                        Some(c) => Event::Matched(c.verify(&download)?),
                        None => Event::Download(Arc::new(download)),
                    }))
                };
                // Allow transient sharing errors while the provider finishes writing.
                let mut failures = 0;
                loop {
                    match poll() {
                        Ok(None) => failures = 0,
                        Ok(Some(event)) => {
                            let _ = tx.send(Ok(event));
                            break;
                        }
                        Err(_) if failures < 2 => failures += 1,
                        Err(e) => {
                            let _ = tx.send(Err(e.to_string()));
                            break;
                        }
                    }
                    if !matches!(
                        rx.recv_timeout(Duration::from_secs(2)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            events,
            _stop: stop,
        })
    }
    pub fn poll(&self) -> Option<std::result::Result<Event, String>> {
        match self.events.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Xbox folder monitoring stopped unexpectedly.".into())),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox_asav::fixture_with_payload;
    use serde_json::json;
    const ORIGINAL: &str = "2026-12-12_21-32-56_123456";
    const RETURNED: &str = "2026-12-12_21-43-56_987654";

    fn fixture(root: &Path, user: u64, pairs: &[(u32, u8)]) {
        fs::create_dir_all(root).unwrap();
        let target =
            json!({"xuid":user,"title_id":TITLE,"scid":"00000000-0000-0000-0000-00007952987a"});
        let mut files = BTreeMap::new();
        let mut put = |name: &str, data: &[u8]| {
            fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            fs::write(root.join(name), data).unwrap();
            let fp = source_fingerprint(root, name).unwrap();
            files.insert(name.to_owned(), fp.clone());
            fp
        };
        put("title_metadata.json", &serde_json::to_vec(&target).unwrap());
        put("container-index.json", b"[]");
        let mut containers = vec![];
        for (i, &(n, payload)) in pairs.iter().enumerate() {
            let manifest = format!("containers/{i:04}/manifest.raw.json");
            put(&manifest, b"{}");
            let (data, head) = fixture_with_payload(n, payload);
            let mut atoms = vec![];
            for (j, (name, bytes)) in [(DATA, data.as_slice()), (HEADER, head.as_slice())]
                .into_iter()
                .enumerate()
            {
                let path = format!("containers/{i:04}/atoms/{j:04}.bin");
                let fp = put(&path, bytes);
                atoms.push(json!({"name":name,"path":path,"size":fp.size,"sha256":fp.sha256}));
            }
            containers.push(json!({"container":{"fileName":format!("opaque-{i},savedGame")},"manifest_path":manifest,"atoms":atoms}));
        }
        fs::write(root.join("backup.json"),serde_json::to_vec(&json!({"schema":1,"complete":true,"target":target,"files":files,"containers":containers})).unwrap()).unwrap();
        fs::write(root.join("workspace.json"), b"{}").unwrap();
    }

    #[test]
    fn readback_checks_account_changed_and_untouched_pairs_even_if_reordered() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("downloads");
        let a = folder.join(ORIGINAL);
        let b = temp.path().join("edited");
        let c = folder.join(RETURNED);
        fixture(&a, 123, &[(1, 1), (15, 1)]);
        fixture(&b, 123, &[(1, 2), (15, 2)]);
        let check = ReturnCheck {
            base: Arc::new(Download::open(a).unwrap()),
            edited: Arc::new(Download::open(b).unwrap()),
            changes: vec!["SARC0001".into()],
        };
        let inbox = Inbox::before_stage(&check.base).unwrap().unwrap();
        assert!(inbox.next(None).unwrap().is_none());
        fixture(&c, 123, &[(15, 1), (1, 2)]);
        assert!(Inbox::before_stage(&check.base).is_err());
        assert_eq!(inbox.next(None).unwrap(), Some(c.clone()));
        for (from, restore) in [("another", false), (ORIGINAL, true)] {
            fs::write(
                c.join("sent.json"),
                json!({"from":from,"restore":restore}).to_string(),
            )
            .unwrap();
            assert!(inbox.next(Some(check.base.path())).unwrap().is_none());
        }
        fs::write(
            c.join("sent.json"),
            json!({"from":ORIGINAL,"restore":false}).to_string(),
        )
        .unwrap();
        assert_eq!(
            inbox.next(Some(check.base.path())).unwrap(),
            Some(c.clone())
        );
        assert!(
            Inbox::connect(folder)
                .unwrap()
                .next(Some(check.base.path()))
                .unwrap()
                .is_none()
        );
        assert!(
            check
                .verify(&Download::open(c.clone()).unwrap())
                .unwrap()
                .contains("1 edited · 1 untouched")
        );
        for (user, pairs) in [
            (123, vec![(1, 2), (15, 2)]),
            (123, vec![(1, 1), (15, 1)]),
            (456, vec![(1, 2), (15, 1)]),
            (123, vec![(1, 2)]),
        ] {
            fixture(&c, user, &pairs);
            assert!(check.verify(&Download::open(c.clone()).unwrap()).is_err());
        }
    }

    #[test]
    fn watcher_loads_new_batch_only_and_rejects_duplicate_ids() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("downloads");
        fixture(&folder.join(ORIGINAL), 123, &[(1, 1), (1, 2)]);
        assert!(Download::open(folder.join(ORIGINAL)).is_err());
        let inbox = Inbox::connect(folder.clone()).unwrap();
        let dest = folder.join(RETURNED);
        fixture(&dest, 123, &[(3, 1)]);
        let watch = Watch::start(inbox, None).unwrap();
        let event = watch
            .events
            .recv_timeout(Duration::from_secs(8))
            .unwrap()
            .unwrap();
        let Event::Download(set) = event else {
            panic!()
        };
        assert_eq!(set.path(), dest);
        assert_eq!(set.summary.slots[0].name, "SARC0003");
    }
}
