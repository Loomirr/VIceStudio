//! Local, read-only discovery of the provider's GTA VI download. No network or account access.
use super::*;
use crate::return_check::{Fingerprints, fingerprints};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    time::SystemTime,
};

#[path = "autosave_recovery.rs"]
mod recovery;

const TITLE: &str = "PPSA01547";
const STORY: &str = "sdimg_SAVEDATASARC";
const COMPANIONS: [&str; 3] = [
    "sdimg_SAVEDATAPlayer",
    "sdimg_SAVEDATASettingsProfileSettings",
    "sdimg_sce_sdmemory",
];

pub(super) fn configured_root() -> Option<PathBuf> {
    let ini = PathBuf::from(std::env::var_os("APPDATA")?).join("garlic-transfer/config.ini");
    let file = File::open(ini).ok()?;
    if file.metadata().ok()?.len() > 128 * 1024 {
        return None;
    }
    let mut root = None;
    for line in BufReader::new(file).lines() {
        let line = line.ok()?;
        let Some(value) = line.trim().strip_prefix("output=") else {
            continue;
        };
        let value = value.trim();
        if root.is_some()
            || value.starts_with("\\\\")
            || value.starts_with("//")
            || !Path::new(value).is_absolute()
        {
            return None;
        }
        root = Some(PathBuf::from(value));
    }
    root
}

#[derive(PartialEq, Eq, Clone)]
struct Library {
    root: PathBuf,
    folder: PathBuf,
    slots: Vec<String>,
    latest: SystemTime,
    sizes: std::collections::BTreeMap<String, u64>,
}

pub(super) fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        m.is_dir()
    })
}

fn scan(root: &Path) -> Result<Library, String> {
    let saves = root.join("Saves");
    if !plain_dir(root) || !plain_dir(&saves) {
        return Err("Choose GarlicTransfer’s storage folder containing Saves.".into());
    }
    let mut found = None;
    let err = || "Could not read the local GTA VI library.".to_owned();
    for account in fs::read_dir(saves).map_err(|_| err())? {
        let dir = account.map_err(|_| err())?.path();
        if !plain_dir(&dir) {
            continue;
        }
        let folder = dir.join(TITLE);
        if !plain_dir(&folder) {
            continue;
        }
        if found.is_some() {
            return Err("Multiple GTA VI accounts found. Use a separate single-account download for quick backup.".into());
        }
        let mut sizes = std::collections::BTreeMap::new();
        let mut slots = vec![];
        let mut latest = SystemTime::UNIX_EPOCH;
        for entry in fs::read_dir(&folder).map_err(|_| err())? {
            let entry = entry.map_err(|_| err())?;
            let name = entry.file_name().into_string().map_err(|_| err())?;
            let info = entry.metadata().map_err(|_| err())?;
            if !info.is_file() || !(4..=64 << 20).contains(&info.len()) || sizes.len() >= 64 {
                return Err("The download looks incomplete or contains an unsupported entry. Finish the download and refresh.".into());
            }
            if let Some(n) = name
                .strip_prefix(STORY)
                .filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()))
            {
                slots.push(format!("SARC{n}"));
            } else if !COMPANIONS.contains(&name.as_str()) {
                return Err(
                    "Unexpected GTA VI file. Inspect this set manually before transfer.".into(),
                );
            }
            latest = latest.max(info.modified().map_err(|_| err())?);
            sizes.insert(name, info.len());
        }
        if slots.is_empty() || COMPANIONS.iter().any(|s| !sizes.contains_key(*s)) {
            return Err("Waiting for the complete download. Select all GTA VI files in GarlicTransfer, including the companions, then refresh.".into());
        }
        slots.sort();
        slots.push("memory.dat".into());
        found = Some(Library {
            root: root.to_owned(),
            folder,
            slots,
            latest,
            sizes,
        });
    }
    found.ok_or(
        "No local GTA VI download found. Finish Download in GarlicTransfer, then refresh.".into(),
    )
}

fn snapshot(lib: &Library, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if path.exists()
        || path
            .parent()
            .ok_or("Missing destination")?
            .canonicalize()?
            .starts_with(lib.root.join("Saves").canonicalize()?)
    {
        return Err("Choose a new ZIP outside the provider’s Saves folder.".into());
    }
    if scan(&lib.root)? != *lib {
        return Err("Library changed. Refresh before backing up.".into());
    }
    let original: Fingerprints = fingerprints(&lib.folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    {
        let mut out = zip::ZipWriter::new(temp.as_file_mut());
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let mut index = std::collections::BTreeMap::new();
        for (name, (len, hash)) in &original {
            if lib.sizes.get(name) != Some(len) {
                return Err("Download changed during backup.".into());
            }
            let member = format!("original-images/{name}");
            out.start_file(&member, opt)?;
            let mut src = File::open(lib.folder.join(name))?.take(len + 1);
            if std::io::copy(&mut src, &mut out)? != *len {
                return Err("Download changed during backup.".into());
            }
            index.insert(
                member,
                format!("{:x}", sha2::digest::Output::<Sha256>::from(*hash)),
            );
        }
        let account = lib.folder.parent().and_then(Path::file_name)
            .and_then(|n| n.to_str()).ok_or("Missing account folder.")?;
        let tag = crate::upload_inventory::autosave_binding(
            account, &original[crate::upload_inventory::AUTO_IMAGE].1);
        out.start_file("backup.json", opt)?;
        out.write_all(&serde_json::to_vec(
            &serde_json::json!({"title":TITLE,"version":1,"files":index,"autosave_binding":tag}),
        )?)?;
        out.finish()?;
    }
    temp.as_file().sync_all()?;
    crate::upload_inventory::verify(temp.path(), &original)?;
    if scan(&lib.root)? != *lib || fingerprints(&lib.folder)? != original {
        return Err("Download changed. Wait until transfer finishes and refresh.".into());
    }
    temp.persist_noclobber(path)?;
    Ok(())
}

// Reuse a backup only after reading every protected file. Older backups are
// intentionally left in place when a previous return changed the library.
pub(super) fn current_image(workspace: &Path, root: &Path) -> Result<PathBuf, String> {
    let lib = scan(root)?;
    let (slot, _) = Package::open(workspace)?.return_identity()?;
    matches_slot(workspace, &lib, &slot)?;
    Ok(lib.folder.join(crate::return_check::slot_image(&slot)?))
}

// Never look past a conflicting backup for a more convenient match.
pub(super) fn previous_backup(backups: &Path, export_time: SystemTime) -> Result<PathBuf, String> {
    if !plain_dir(backups) {
        return Err("Choose your VIce Backups folder first.".into());
    }
    let mut latest = None;
    for entry in fs::read_dir(backups).map_err(|e| e.to_string())? {
        let e = entry.map_err(|e| e.to_string())?;
        let name = e.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("GTA-VI-original-") || !name.ends_with(".zip") {
            continue;
        }
        let modified = e
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|e| e.to_string())?;
        if modified < export_time && latest.as_ref().is_none_or(|(t, _)| modified > *t) {
            latest = Some((modified, e.path()));
        }
    }
    latest.map(|(_,path)|path).ok_or_else(||"This slot is already in the library. No pre-export backup was found to verify the other files. Keep the library intact.".into())
}

pub(super) fn backup_for_return(
    workspace: &Path,
    root: &Path,
    backups: &Path,
) -> Result<PathBuf, String> {
    let lib = scan(root)?;
    let (slot, _) = Package::open(workspace)?.return_identity()?;
    matches_slot(workspace, &lib, &slot)?;
    backup_library(root, backups)
}

/// The single-account GTA VI title folder and its account ID.
pub(super) fn title_folder(root: &Path) -> Result<(PathBuf, String), String> {
    let lib = scan(root)?;
    let account = lib
        .folder
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .filter(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("The local library has an invalid account folder.")?
        .to_owned();
    Ok((lib.folder, account))
}

/// A verified backup of the complete protected set. A recent backup is reused only
/// when every file matches; otherwise a new one is written. Never overwrites a file.
pub(super) fn backup_library(root: &Path, backups: &Path) -> Result<PathBuf, String> {
    let lib = scan(root)?;
    if !plain_dir(backups)
        || backups
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("Choose a separate VIce saves folder for backups.".into());
    }
    let before = fingerprints(&lib.folder)?;
    let mut choices: Vec<_> = fs::read_dir(backups)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_file())
                && e.file_name()
                    .to_string_lossy()
                    .starts_with("GTA-VI-original-")
                && e.path()
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
        })
        .map(|e| e.path())
        .collect();
    choices.sort();
    let account = lib.folder.parent().and_then(Path::file_name)
        .and_then(|n| n.to_str()).ok_or("Missing account folder.")?;
    for path in choices.into_iter().rev().take(4) {
        if File::open(&path)
            .is_ok_and(|file| crate::upload_inventory::verify_backup(file, &before).is_ok())
            && File::open(&path).is_ok_and(|file| crate::upload_inventory::read_autosave(
                file, account, &before).is_ok())
        {
            return Ok(path);
        }
    }
    let path = backups.join(format!(
        "GTA-VI-original-{}.zip",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
    ));
    snapshot(&lib, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Put every protected file back exactly as a VIce original backup recorded it.
/// The folder must hold the same file names; each restored file is staged, hashed
/// and then moved into place. Returns the number of files replaced.
pub(super) fn restore_from_backup(backup: &Path, folder: &Path) -> Result<usize, String> {
    use sha2::Digest;
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let account_dir = folder.parent().ok_or("Missing account folder.")?;
    if !plain_dir(folder) || !plain_dir(account_dir) {
        return Err("The library folder changed or is linked.".into());
    }
    let mut zip = zip::ZipArchive::new(File::open(backup).map_err(|e| err(&e))?)
        .map_err(|_| "Choose a VIce original backup ZIP.")?;
    let index: serde_json::Value = {
        let entry = zip.by_name("backup.json").map_err(|_| "This backup has no index.")?;
        if entry.size() > 1 << 20 {
            return Err("The backup index is too large.".into());
        }
        serde_json::from_reader(entry.take((1 << 20) + 1)).map_err(|_| "The backup index is unreadable.")?
    };
    if index["title"] != TITLE {
        return Err("This backup belongs to another title.".into());
    }
    let files = index["files"].as_object().ok_or("The backup index has no files.")?;
    let mut wanted = Fingerprints::new();
    for (member, hex) in files {
        let name = member
            .strip_prefix("original-images/")
            .filter(|n| n.starts_with("sdimg_") && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
            .ok_or("The backup lists an unexpected file.")?;
        let mut entry = zip.by_name(member).map_err(|_| "The backup is missing a listed file.")?;
        let size = entry.size();
        if size > 64 << 20 {
            return Err("A backup file is too large.".into());
        }
        let mut hash = Sha256::new();
        if std::io::copy(&mut entry.by_ref().take(size + 1), &mut hash).map_err(|e| err(&e))? != size {
            return Err("A backup file is incomplete.".into());
        }
        let hash: [u8; 32] = hash.finalize().into();
        if hex.as_str() != Some(format!("{:x}", sha2::digest::Output::<Sha256>::from(hash)).as_str()) {
            return Err(format!("The backup copy of {name} fails its recorded checksum."));
        }
        wanted.insert(name.to_owned(), (size, hash));
    }
    let current = fingerprints(folder)?;
    if current.keys().ne(wanted.keys()) {
        return Err("The library holds different files from this backup. Restore it manually.".into());
    }
    let mut restored = 0;
    for (name, (size, hash)) in &wanted {
        if current.get(name) == Some(&(*size, *hash)) {
            continue;
        }
        let mut entry = zip.by_name(&format!("original-images/{name}")).map_err(|e| err(&e))?;
        let mut staged = tempfile::NamedTempFile::new_in(account_dir).map_err(|e| err(&e))?;
        std::io::copy(&mut entry.by_ref().take(size + 1), staged.as_file_mut()).map_err(|e| err(&e))?;
        staged.as_file().sync_all().map_err(|e| err(&e))?;
        let check = {
            let mut f = File::open(staged.path()).map_err(|e| err(&e))?;
            let mut h = Sha256::new();
            let n = std::io::copy(&mut f, &mut h).map_err(|e| err(&e))?;
            (n, <[u8; 32]>::from(h.finalize()))
        };
        if check != (*size, *hash) {
            return Err(format!("Staging {name} failed verification. The library is unchanged for that file."));
        }
        staged.persist(folder.join(name)).map_err(|e| err(&e.error))?;
        restored += 1;
    }
    if fingerprints(folder)? != wanted {
        return Err("The library does not match the backup after restoring. Keep the backup and inspect the library.".into());
    }
    Ok(restored)
}

#[derive(Default)]
pub(super) struct Inbox {
    recovery: recovery::Panel,
    library: Option<Result<Library, String>>,
    working: Option<Receiver<Result<(PathBuf, PathBuf), String>>>,
    report: Option<Result<String, String>>,
    chosen: Option<String>,
}

fn matches_slot(path: &Path, library: &Library, slot: &str) -> Result<(), String> {
    let (actual, account) = Package::open(path)?.return_identity()?;
    if actual != slot
        || !library.slots.iter().any(|s| s == slot)
        || !library
            .folder
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .is_some_and(|id| id.eq_ignore_ascii_case(&account))
    {
        return Err("This export belongs to another slot or account. Check the selection in GarlicTransfer.".into());
    }
    Ok(())
}

impl Inbox {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        bundle: &mut UploadBundle,
        chosen: &mut Option<PathBuf>,
        folders: &Folders,
    ) -> bool {
        let mut launch = false;
        if let Some(worker) = &self.working {
            match worker.try_recv() {
                Ok(result) => {
                    self.working = None;
                    self.report = Some(result.map(|(root, zip)| {
                        *bundle = UploadBundle {
                            original: Some(root),
                            reference: Some(zip),
                            ..Default::default()
                        };
                        "Backup verified. You can recover this autosave separately."
                            .to_owned()
                    }));
                }
                Err(TryRecvError::Disconnected) => {
                    self.working = None;
                    self.report = Some(Err("Backup interrupted.".into()));
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
            }
        }
        if self.library.is_none() {
            self.library = configured_root().map(|root| scan(&root));
        }
        ui.label("Download the full GTA VI set in GarlicTransfer. Refresh after it finishes, then back up before editing.");
        ui.add_enabled_ui(self.working.is_none() && bundle.running.is_none() && !self.recovery.busy(),|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.button("Download in GarlicTransfer").clicked(){launch=true}
                let refresh=ui.button("Refresh downloads").clicked();
                let manual=ui.button("Choose storage…").clicked().then(||rfd::FileDialog::new().set_title("GarlicTransfer storage containing Saves").pick_folder()).flatten();
                if refresh||manual.is_some(){
                    let root=manual.or_else(configured_root).or_else(||self.library.as_ref()?.as_ref().ok().map(|lib|lib.root.clone()));
                    self.library=root.map(|path|scan(&path));
                    self.report=None;
                    self.chosen=None;
                    self.recovery=Default::default();
                    *bundle=UploadBundle::default();
                }
            });
            let Some(result)=&self.library else {ui.weak("Select a storage folder to see your protected saves.");return};
            let lib=match result{Ok(lib)=>lib,Err(e)=>{ui.weak(e);return}};
            let dt:chrono::DateTime<chrono::Local>=lib.latest.into();
            ui.strong(format!("GTA VI   ·   {} manual + autosave   /   {} files   /   {:.1} MiB",lib.slots.len()-1,lib.sizes.len(),lib.sizes.values().sum::<u64>() as f64/1048576.));
            ui.weak(format!("Last local write {}. Mission and game time appear after decryption.",dt.format("%b %d, %Y  %H:%M")));
            if ui.button("Back up all slots…").clicked() &&
                let Some(path)=folders.dialog(BACKUPS).add_filter("ZIP",&["zip"]).set_file_name(format!("GTA-VI-original-{}.zip",dt.format("%Y%m%d-%H%M%S"))).save_file(){
                let lib=lib.clone();
                let(tx,rx)=mpsc::channel();
                self.working=Some(rx);
                self.report=None;
                std::thread::spawn(move||{let _=tx.send(snapshot(&lib,&path).map(|_|(lib.root,path)).map_err(|e|e.to_string()));});
            }
            ui.horizontal_wrapped(|ui|{
                for slot in &lib.slots{
                    ui.selectable_value(&mut self.chosen,Some(slot.clone()),if slot=="memory.dat" { "Autosave" } else { slot.as_str() });
                }
            });
            if let Some(slot)=&self.chosen{
                ui.label(format!("Library → Browse Saves → {slot} → More → Decrypt and export. A remote worker receives the selected save if enabled."));
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Copy slot & open client").clicked(){ui.ctx().copy_text(slot.clone());launch=true}
                    if ui.button("Open matching decrypted ZIP…").clicked()&&let Some(path)=folders.dialog(ORIGINALS).add_filter("ZIP",&["zip"]).pick_file(){
                        match matches_slot(&path,lib,slot){Ok(())=>{*chosen=Some(path);self.report=None},Err(e)=>self.report=Some(Err(e))}
                    }
                });
            }
        });
        if let Some(Ok(lib)) = &self.library {
            ui.add_enabled_ui(self.working.is_none() && bundle.running.is_none(), |ui| {
                launch |= self.recovery.show(ui, lib, folders);
            });
        }
        if self.working.is_some() {
            ui.label("Copying and verifying GTA VI files…");
        }
        if let Some(result) = &self.report {
            match result {
                Ok(text) => ui.colored_label(CYAN, text),
                Err(text) => ui.colored_label(PINK, crate::privacy::message(text)),
            };
        }
        launch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_snapshot_is_exact_and_refuses_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("Saves/test").join(TITLE);
        fs::create_dir_all(&dir).unwrap();
        for name in COMPANIONS {
            fs::write(dir.join(name), b"protected").unwrap()
        }
        assert!(scan(root).is_err());
        fs::write(dir.join("sdimg_SAVEDATASARC0012"), b"protected-slot").unwrap();
        let lib = scan(root).unwrap();
        assert_eq!(lib.slots, ["SARC0012", "memory.dat"]);
        let zip = root.join("backup.zip");
        snapshot(&lib, &zip).unwrap();
        assert!(snapshot(&lib, &zip).is_err());
        assert!(snapshot(&lib, &dir.join("invalid.zip")).is_err());
        fs::write(dir.join(COMPANIONS[0]), b"changed").unwrap();
        assert!(snapshot(&lib, &root.join("changed.zip")).is_err());
        assert!(crate::upload_inventory::verify(&zip, &fingerprints(&dir).unwrap()).is_err());
        fs::create_dir_all(root.join("Saves/second").join(TITLE)).unwrap();
        assert!(scan(root).is_err());
    }
}
