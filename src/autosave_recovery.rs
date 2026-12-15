//! Prepare an autosave-only rollback against a fresh, full title download.
use super::*;
use crate::upload_inventory::{AUTO_IMAGE, read_autosave};

#[derive(Debug)]
struct Ready {
    backup: PathBuf,
    output: PathBuf,
    manuals: usize,
}

fn recover(lib: &Library, point: &Path, root: &Path) -> Result<Ready, String> {
    let backup_dir = root.join(BACKUPS);
    let uploads = root.join(UPLOADS);
    let library = lib.root.canonicalize().map_err(|e| e.to_string())?;
    for path in [&uploads, &backup_dir] {
        if !plain_dir(path)
            || path
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(&library)
        {
            return Err("Set a separate VIce saves folder in Settings.".into());
        }
    }
    if scan(&lib.root)? != *lib {
        return Err("Your download changed. Refresh and review it again.".into());
    }
    let account = lib
        .folder
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .ok_or("Missing account folder.")?;
    let current = fingerprints(&lib.folder)?;
    let &(_, hash) = current
        .get(AUTO_IMAGE)
        .ok_or("The download is missing its autosave.")?;
    let image = read_autosave(File::open(point).map_err(|e| e.to_string())?, account, &current)?;
    if <[u8; 32]>::from(Sha256::digest(&image)) == hash {
        return Err("This download already has the backed-up autosave. If your PS5 differs, download its current GTA VI files to a new folder first.".into());
    }
    let time = chrono::Local::now().format("%Y%m%d-%H%M%S-%f").to_string();
    let backup = backup_dir.join(format!("GTA-VI-original-{time}.zip"));
    let output = uploads.join(format!("GTA-VI-recover-autosave-{time}.zip"));
    snapshot(lib, &backup).map_err(|e| e.to_string())?;
    crate::upload_zip::restore_autosave(&lib.folder, &backup, current, &image, &output)?;
    Ok(Ready {
        backup,
        output,
        manuals: lib.slots.len() - 1,
    })
}

#[derive(Default)]
pub(super) struct Panel {
    point: Option<PathBuf>,
    fresh: bool,
    worker: Option<Receiver<Result<Ready, String>>>,
    result: Option<Result<Ready, String>>,
}

impl Panel {
    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub(super) fn show(&mut self, ui: &mut Ui, lib: &Library, folders: &Folders) -> bool {
        let mut launch = false;
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.worker = None;
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
                Err(TryRecvError::Disconnected) => {
                    self.result = Some(Err(
                        "Autosave recovery stopped. Check the Backups folder before trying again."
                            .into(),
                    ));
                    self.worker = None;
                }
            }
        }
        ui.separator();
        ui.strong("Autosave recovery");
        ui.weak("Return an earlier autosave while keeping the manual slots and settings from this download.");
        let Some(root) = &folders.root else {
            ui.weak("Choose your VIce saves folder in Settings first.");
            return false;
        };
        ui.add_enabled_ui(!self.busy(), |ui| {
            if ui.button("Choose a restore point…").clicked()
                && let Some(file) = folders.dialog(BACKUPS).add_filter("VIce backup", &["zip"]).pick_file() {
                self.point = Some(file);
                self.fresh = false;
                self.result = None;
            }
            if let Some(point) = &self.point {
                ui.label(format!("From backup   ·   {}", crate::privacy::file(point)));
                if !matches!(self.result, Some(Ok(_))) {
                    ui.label(format!("Keep all {} manual slots from the selected download. VIce backs it up before building the return ZIP.", lib.slots.len()-1));
                    ui.checkbox(&mut self.fresh, "I just downloaded the complete GTA VI set from this PS5.");
                    if ui.add_enabled(self.fresh, crate::studio_ui::primary("Prepare autosave recovery")).clicked() {
                        let (tx, rx) = mpsc::channel();
                        self.worker = Some(rx);
                        self.result = None;
                        self.fresh = false;
                        let (lib, point, root) = (lib.clone(), point.clone(), root.clone());
                        std::thread::spawn(move || { let _ = tx.send(recover(&lib, &point, &root)); });
                        ui.ctx().request_repaint();
                    }
                }
            }
        });
        if self.busy() {
            ui.label("Checking the autosave and backing up the current download…");
        }
        match &self.result {
            Some(Err(msg)) => {
                ui.colored_label(PINK, crate::privacy::message(msg));
            }
            Some(Ok(ok)) => {
                ui.colored_label(
                    CYAN,
                    format!(
                        "Recovery ZIP verified · {} manual slots unchanged",
                        ok.manuals
                    ),
                );
                ui.label(format!(
                    "Current backup   ·   {}",
                    crate::privacy::file(&ok.backup)
                ));
                ui.label(format!(
                    "Return ZIP   ·   {}",
                    crate::privacy::file(&ok.output)
                ));
                ui.label("In GarlicTransfer choose Upload → Add save ZIP. Review the account and all GTA VI files before starting. If you’ve played since the download, start again with a fresh copy.");
                if ui
                    .button("Copy recovery ZIP path & open GarlicTransfer")
                    .clicked()
                {
                    ui.ctx().copy_text(ok.output.to_string_lossy().into_owned());
                    launch = true;
                }
                ui.weak("After loading the recovered autosave, save your progress in a new manual slot before testing mods.");
            }
            None => {}
        }
        launch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::ZipArchive;
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, Library) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("vice");
        for sub in [BACKUPS, UPLOADS] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let library = tmp.path().join("download");
        let folder = library.join("Saves/0011223344556677").join(TITLE);
        fs::create_dir_all(&folder).unwrap();
        for name in COMPANIONS {
            fs::write(folder.join(name), b"testbefore").unwrap();
        }
        fs::write(folder.join("sdimg_SAVEDATASARC0012"), b"old-manual").unwrap();
        let point = dir.join(BACKUPS).join("sample.zip");
        snapshot(&scan(&library).unwrap(), &point).unwrap();
        fs::write(folder.join(AUTO_IMAGE), b"testafter!").unwrap();
        fs::write(folder.join("sdimg_SAVEDATASARC0012"), b"new-manual").unwrap();
        fs::write(folder.join("sdimg_SAVEDATASARC0002"), b"additional-slot").unwrap();
        fs::write(folder.join(COMPANIONS[1]), b"new-settings").unwrap();
        (tmp, dir, point, scan(&library).unwrap())
    }
    #[test]
    fn recovery_replaces_only_autosave_and_keeps_newer_manual_slots() {
        let (_tmp, dir, point, lib) = setup();
        let before = fingerprints(&lib.folder).unwrap();
        let done = recover(&lib, &point, &dir).unwrap();
        assert_eq!(done.manuals, 2);
        assert_eq!(fingerprints(&lib.folder).unwrap(), before);
        crate::upload_inventory::verify(&done.backup, &before).unwrap();
        let mut zip = ZipArchive::new(File::open(done.output).unwrap()).unwrap();
        assert_eq!(zip.len(), before.len() + 1);
        for (name, (_, hash)) in before {
            let mut value = Vec::new();
            zip.by_name(&format!("payload/{name}"))
                .unwrap()
                .read_to_end(&mut value)
                .unwrap();
            if name == AUTO_IMAGE {
                assert_eq!(value, b"testbefore");
            } else {
                assert_eq!(<[u8; 32]>::from(Sha256::digest(value)), hash);
            }
        }
    }
    #[test]
    fn stale_duplicate_tampered_and_wrong_account_points_cannot_produce_a_return() {
        let (_tmp, dir, point, lib) = setup();
        let open = || File::open(&point).unwrap();
        let mut files = fingerprints(&lib.folder).unwrap();
        assert!(read_autosave(open(), "ff11223344556677", &files).is_err());
        files.get_mut(AUTO_IMAGE).unwrap().0 += 1;
        assert!(read_autosave(open(), "0011223344556677", &files).is_err());
        files.get_mut(AUTO_IMAGE).unwrap().0 -= 1;
        files.remove("sdimg_SAVEDATASARC0012");
        assert!(read_autosave(open(), "0011223344556677", &files).unwrap_err().contains("missing"));
        fs::write(lib.folder.join(AUTO_IMAGE), b"testbefore").unwrap();
        let same = scan(&lib.root).unwrap();
        assert!(
            recover(&same, &point, &dir)
                .unwrap_err()
                .contains("already")
        );
        fs::write(lib.folder.join(AUTO_IMAGE), b"testafter!").unwrap();
        fs::write(lib.folder.join("sdimg_SAVEDATASARC0003"), b"unexpected").unwrap();
        assert!(recover(&lib, &point, &dir).is_err());
        let mut bad = fs::read(&point).unwrap();
        let text = format!("{:x}", Sha256::digest(b"testbefore"));
        let i = bad
            .windows(text.len())
            .position(|w| w == text.as_bytes())
            .unwrap();
        bad[i] = b'X';
        fs::write(&point, bad).unwrap();
        assert!(recover(&scan(&lib.root).unwrap(), &point, &dir).is_err());
        assert_eq!(fs::read_dir(dir.join(UPLOADS)).unwrap().count(), 0);
    }
    #[test]
    #[ignore = "Local restore point and provider folder, read-only"]
    fn check_local_point_without_export() {
        let lib = scan(&PathBuf::from(
            std::env::var_os("VICE_RECOVERY_LIBRARY").unwrap(),
        ))
        .unwrap();
        let account = lib
            .folder
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        let point = File::open(std::env::var_os("VICE_RECOVERY_POINT").unwrap()).unwrap();
        let current = fingerprints(&lib.folder).unwrap();
        let (_, hash) = current[AUTO_IMAGE];
        let value = read_autosave(point, account, &current).unwrap();
        assert_eq!(<[u8; 32]>::from(Sha256::digest(&value)), hash);
    }
}
