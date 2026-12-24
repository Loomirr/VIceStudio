//! A local one-slot return. Only foreground UI actions can open the provider or
//! replace a library image. A file event never initiates an upload.
use super::{garlic_status::StatusConsole, *};
use crate::{return_check::slot_image, studio_ui, upload_zip::Built};
use std::{
    collections::BTreeMap,
    fs,
    sync::Arc,
    time::{Instant, SystemTime},
};

type Stamp = (u64, SystemTime);
#[cfg(windows)]
#[path = "garlic_direct.rs"]
pub(super) mod direct;
fn list(dir: &Path, target: &str) -> Result<BTreeMap<PathBuf, Stamp>, String> {
    if !library::plain_dir(dir) {
        return Err("Select a VIce saves folder in Settings first.".into());
    }
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if !(p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            || entry.file_name() == target)
        {
            continue;
        }
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if let Ok(modified) = meta.modified() {
            files.insert(p, (meta.len(), modified));
        }
    }
    Ok(files)
}
fn digest(path: &Path) -> Result<[u8; 32], String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    if f.metadata().map_err(|e| e.to_string())?.len() > 128 << 20 {
        return Err("Unexpected single-slot file size.".into());
    }
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(h.finalize().into())
}
fn candidate(path: &Path, target: &str) -> bool {
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && (4..=128 << 20).contains(&m.len()))
    {
        return false;
    }
    if path.file_name().is_some_and(|s| s == target) {
        return true;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return false;
    };
    zip.len() == 1
        && zip
            .by_index(0)
            .is_ok_and(|m| m.name() == target && m.is_file() && (4..=64 << 20).contains(&m.size()))
}
struct Watch {
    dir: PathBuf,
    start: BTreeMap<PathBuf, Stamp>,
    previous: BTreeMap<PathBuf, Stamp>,
    tick: Instant,
}
impl Watch {
    fn new(dir: PathBuf, target: &str) -> Result<Self, String> {
        Ok(Self {
            start: list(&dir, target)?,
            dir,
            previous: Default::default(),
            tick: Instant::now(),
        })
    }
    fn poll(&mut self, target: &str) -> Result<Vec<PathBuf>, String> {
        let current = list(&self.dir, target)?;
        let ready = current
            .iter()
            .filter(|(p, s)| {
                self.start.get(*p) != Some(*s)
                    && self.previous.get(*p) == Some(*s)
                    && candidate(p, target)
            })
            .map(|(p, _)| p.clone())
            .collect();
        self.previous = current;
        self.tick = Instant::now();
        Ok(ready)
    }
}
struct Ready {
    staged: bool,
    built: Built,
    backup: PathBuf,
    library: PathBuf,
}
struct Request {
    export: PathBuf,
    exported: [u8; 32],
    encrypted: PathBuf,
    protected: [u8; 32],
    library: PathBuf,
    root: PathBuf,
}
impl Request {
    fn prepare(self) -> Result<Ready, String> {
        self.prepare_against(None)
    }

    fn prepare_against(self, pinned: Option<PathBuf>) -> Result<Ready, String> {
        if digest(&self.export)? != self.exported || digest(&self.encrypted)? != self.protected {
            return Err(
                "A selected file changed. Choose the export and encrypted result again.".into(),
            );
        }
        let (slot, _) = Package::open(&self.export)?.return_identity()?;
        let uploads = self.root.join(UPLOADS);
        if !library::plain_dir(&uploads)
            || uploads
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(self.library.canonicalize().map_err(|e| e.to_string())?)
        {
            return Err("Keep Uploads in the separate VIce saves folder.".into());
        }
        let current = library::current_image(&self.export, &self.library)?;
        let staged =
            crate::upload_zip::matches_library(&self.encrypted, &current, &slot_image(&slot)?)?;
        let modified = |p: &Path| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .map_err(|e| e.to_string())
        };
        let exported_at = modified(&self.export)?;
        let backups = self.root.join(BACKUPS);
        let backup = if let Some(prior) = pinned {
            if staged {
                return Err("The library changed during encryption. Check the protected result in Encrypted.".into());
            }
            prior
        } else if staged {
            if modified(&current)? < exported_at {
                return Err(format!(
                    "{slot} matches the library, but that copy predates this export. Encrypt the new ZIP and save the result in Encrypted."
                ));
            }
            library::previous_backup(&backups, exported_at)?
        } else {
            if modified(&self.encrypted)? < exported_at {
                return Err("This result predates your edited ZIP. Check the newer result in the library or encrypt this export again.".into());
            }
            library::backup_for_return(&self.export, &self.library, &backups)?
        };
        let out = uploads.join(format!(
            "GTA-VI-{slot}-{}.zip",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
        ));
        let built = if staged {
            crate::upload_zip::pack_staged(
                &self.export,
                &self.library,
                &backup,
                &self.encrypted,
                &out,
            )?
        } else {
            crate::upload_zip::build(&self.export, &self.library, &backup, &self.encrypted, &out)?
        };
        if digest(&self.export)? != self.exported
            || digest(&self.encrypted)? != self.protected
            || built.slot != slot
        {
            return Err(
                "A selected file changed during packaging. Discard the newly created ZIP.".into(),
            );
        }
        Ok(Ready {
            staged,
            built,
            backup,
            library: self.library,
        })
    }
}

fn when(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| {
            chrono::DateTime::<chrono::Local>::from(t)
                .format("%b %d, %Y  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| "Time unavailable".into())
}

#[derive(Default)]
pub(super) struct Guide {
    #[cfg(windows)]
    direct: direct::Panel,
    export: PathBuf,
    exported: [u8; 32],
    slot: String,
    target: String,
    summary: String,
    watch: Option<Watch>,
    candidates: Vec<PathBuf>,
    encrypted: Option<(PathBuf, [u8; 32])>,
    confirmed: bool,
    preparing: Option<Receiver<Result<Ready, String>>>,
    ready: Option<Arc<Ready>>,
    copying: Option<Receiver<Result<String, String>>>,
    copied: bool,
    replace: bool,
    selection: Option<Result<String, String>>,
    error: String,
    comparison: Option<Result<String, String>>,
}
impl Guide {
    pub(super) fn new(path: &Path) -> Result<Self, String> {
        let pkg = Package::open(path)?;
        let (slot, _) = pkg.return_identity()?;
        let target = slot_image(&slot)?;
        let info = &pkg.slots[0];
        let time = info
            .timestamp
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %d, %Y   %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let summary = format!(
            "{}    /    {slot}    /    {time}",
            info.mission.as_deref().unwrap_or("Story save")
        );
        Ok(Self {
            export: path.to_owned(),
            exported: digest(path)?,
            slot,
            target,
            summary,
            ..Default::default()
        })
    }
    fn choose(&mut self, p: PathBuf, console: &mut StatusConsole) {
        self.error.clear();
        self.encrypted = None;
        self.confirmed = false;
        if !candidate(&p, &self.target) {
            self.error = format!("Choose the one-image encryption result for {}.", self.slot);
            return;
        }
        match digest(&p) {
            Ok(hash) => {
                self.encrypted = Some((p, hash));
                self.confirmed = false;
                self.watch = None;
                self.candidates.clear();
                console.note("Encrypted result selected");
            }
            Err(e) => self.error = e,
        }
    }
    fn update(&mut self, ui: &mut Ui, console: &mut StatusConsole) {
        if let Some(rx) = &self.preparing {
            match rx.try_recv() {
                Ok(Ok(r)) => {
                    self.ready = Some(Arc::new(r));
                    self.preparing = None;
                    console.note("Backup verified");
                    console.note("Upload ZIP verified");
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(150))
                }
                other => {
                    self.error = if let Ok(Err(e)) = other {
                        e
                    } else {
                        "Packaging stopped.".into()
                    };
                    self.preparing = None;
                    console.note("Upload ZIP could not be prepared");
                }
            }
        }
        if let Some(rx) = &self.copying {
            match rx.try_recv() {
                Ok(Ok(_)) => {
                    self.copied = true;
                    self.selection = None;
                    self.copying = None;
                    console.note("Library copy verified");
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(150))
                }
                other => {
                    self.error = if let Ok(Err(e)) = other {
                        e
                    } else {
                        "Copy stopped. Recheck the library.".into()
                    };
                    self.copying = None;
                    console.note("Library copy failed");
                }
            }
        }
        if let Some(w) = self.watch.as_mut() {
            if w.tick.elapsed() >= Duration::from_secs(2) {
                match w.poll(&self.target) {
                    Ok(paths) => self.candidates = paths,
                    Err(e) => {
                        self.watch = None;
                        self.error = e;
                    }
                }
            }
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        folders: &Folders,
        console: &mut StatusConsole,
        can_open: bool,
    ) -> bool {
        self.update(ui, console);
        let mut open = false;
        let library = library::configured_root();
        let active = if self.selection.as_ref().is_some_and(Result::is_ok) {
            3
        } else if self.ready.is_some() {
            2
        } else if self.encrypted.is_some() {
            1
        } else {
            0
        };
        card(ui, "PS5   /   Return a single slot", CYAN, |ui| {
            ui.label(RichText::new(&self.summary).size(18.).strong());
            ui.horizontal_wrapped(|ui| {
                for (n, label) in ["Encrypt", "Back up & pack", "Upload", "PS5"]
                    .iter()
                    .enumerate()
                {
                    ui.colored_label(
                        if n < active {
                            CYAN
                        } else if active == n {
                            PINK
                        } else {
                            MUTED
                        },
                        format!("0{}   {label}    ", n + 1),
                    );
                }
            });
            ui.add(
                egui::ProgressBar::new((active + 1) as f32 / 4.)
                    .fill(PINK)
                    .desired_height(4.),
            );
            ui.weak("Your edited ZIP is saved. Use GarlicTransfer for the final PS5 transfer.");
        });
        ui.add_space(8.);
        if self.ready.is_none() {
            #[cfg(windows)]
            if self.preparing.is_none() && self.encrypted.is_none() {
                if let Some(ready) = self.direct.show(
                    ui,
                    &self.export,
                    self.exported,
                    &self.slot,
                    folders.root.as_deref(),
                    library.as_deref(),
                ) {
                    self.ready = Some(Arc::new(ready));
                    self.watch = None;
                    self.candidates.clear();
                    self.error.clear();
                    console.note("Backup verified");
                    console.note("Upload ZIP verified");
                    ui.ctx().request_repaint();
                    return false;
                }
                if self.direct.busy() {
                    return false;
                }
            }
            card(
                ui,
                "Manual   /   GarlicTransfer or existing result",
                PINK,
                |ui| {
                    ui.label(RichText::new(crate::privacy::file(&self.export)).strong());
                    ui.weak(format!("Exported   /   {}", when(&self.export)));
                    ui.label("Choose Encrypt Your Save, paste the ZIP path and approve. Save the result in Encrypted, outside the library. A remote worker receives the selected data if enabled.");
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                can_open && self.preparing.is_none(),
                                studio_ui::primary("Copy ZIP path & open GarlicTransfer"),
                            )
                            .clicked()
                        {
                            if digest(&self.export).ok() != Some(self.exported) {
                                self.error =
                                    "Edited ZIP changed. Open the correct export again.".into();
                                return;
                            }
                            ui.ctx().copy_text(self.export.display().to_string());
                            self.error.clear();
                            if let Some(root) = &folders.root {
                                match Watch::new(root.join(ENCRYPTED), &self.target) {
                                    Ok(w) => {
                                        self.watch = Some(w);
                                        self.encrypted = None;
                                        self.candidates.clear();
                                        self.confirmed = false;
                                        console.note("Watching Encrypted folder");
                                    }
                                    Err(e) => self.error = e,
                                }
                            }
                            open = true;
                        }
                        if let Some(root) = &folders.root
                            && ui.button("Copy Encrypted folder").clicked()
                        {
                            ui.ctx()
                                .copy_text(root.join(ENCRYPTED).display().to_string());
                        }
                    });
                    if self.watch.is_some() {
                        if self.candidates.is_empty() {
                            ui.weak(
                            "Watching Encrypted for a fresh result with the matching slot name…",
                        );
                        }
                        for (index, p) in self.candidates.clone().into_iter().enumerate() {
                            if ui
                                .button(format!(
                                    "Use new result   /   {}",
                                    if crate::privacy::enabled() {
                                        format!("Result {}", index + 1)
                                    } else {
                                        crate::privacy::file(&p)
                                    }
                                ))
                                .clicked()
                            {
                                self.choose(p, console);
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            self.preparing.is_none(),
                            egui::Button::new("Choose an encrypted result…"),
                        )
                        .clicked()
                        && let Some(path) = folders.dialog(ENCRYPTED).pick_file()
                    {
                        self.choose(path, console);
                    }
                    if let Some(lib) = &library
                        && ui
                            .add_enabled(
                                self.preparing.is_none(),
                                egui::Button::new("Already saved into the library? Use that slot"),
                            )
                            .clicked()
                    {
                        match library::current_image(&self.export, lib) {
                            Ok(path) => self.choose(path, console),
                            Err(e) => self.error = e,
                        }
                    }
                },
            );
            if let Some((path, protected)) = &self.encrypted {
                card(ui, "02    Protect the current library", CYAN, |ui| {
                    ui.label(format!(
                        "{}    /    {}",
                        self.slot,
                        crate::privacy::file(&path)
                    ));
                    let (Some(lib), Some(root)) = (library.as_ref(), &folders.root) else {
                        ui.label("Set your saves folder and GarlicTransfer storage, or use Downloads & manual tools.");
                        return;
                    };
                    ui.label(format!("Encrypted result   /   {}", when(path)));
                    ui.label(format!("Library   /   {}", crate::privacy::file(&lib)))
                        .on_hover_text(crate::privacy::path(&lib));
                    ui.weak("If the library already contains this result, VIce checks it against the last backup before export. Otherwise VIce protects the current set first. Only a new ZIP is written.");
                    ui.checkbox(&mut self.confirmed,"I encrypted this exact export. The filename alone cannot verify its contents.");
                    if ui
                        .add_enabled(
                            self.preparing.is_none() && self.confirmed,
                            studio_ui::primary("Back up & prepare return"),
                        )
                        .clicked()
                    {
                        self.error.clear();
                        let req = Request {
                            export: self.export.clone(),
                            exported: self.exported,
                            encrypted: path.clone(),
                            protected: *protected,
                            library: lib.clone(),
                            root: root.clone(),
                        };
                        let (tx, rx) = mpsc::channel();
                        self.preparing = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(req.prepare());
                        });
                        ui.ctx().request_repaint();
                    }
                    if self.preparing.is_some() {
                        ui.spinner();
                        ui.label("Checking protected files and verifying the return ZIP…");
                    }
                });
            }
        } else if let Some(ready) = self.ready.clone() {
            let b = &ready.built;
            card(ui, "03    Choose your return method", CYAN, |ui| {
                if b.slot != "memory.dat" {
                    ui.label("Manual saves share one autosave. Before testing this slot, save your main progress in a separate manual slot in-game. If you’ve played since downloading, refresh the full set before uploading.");
                }
                ui.strong(format!(
                    "{} files verified    /    Only {} changed",
                    b.count, b.slot
                ));
                ui.weak(format!(
                    "Backup    /    {}",
                    crate::privacy::file(&ready.backup)
                ));
                if ready.staged {
                    ui.colored_label(CYAN, "Already in your library. No files were replaced.");
                    ui.label("In GarlicTransfer, refresh the library and select the complete GTA VI entry, or add the verified ZIP under Upload.");
                    if ui
                        .add_enabled(
                            can_open,
                            studio_ui::primary("Copy return ZIP path & open GarlicTransfer"),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(b.path.display().to_string());
                        open = true;
                    }
                } else if self.copied {
                    ui.colored_label(
                        CYAN,
                        format!(
                            "{} copied into the PC library. Every other file matched.",
                            b.slot
                        ),
                    );
                    ui.label("In GarlicTransfer refresh the library, then choose the complete GTA VI entry for upload.");
                } else {
                    ui.label("Keep the library as is and use Upload → Prepare Upload → Add save ZIP in GarlicTransfer.");
                    if ui
                        .add_enabled(
                            can_open && self.copying.is_none(),
                            studio_ui::primary("Copy return ZIP path & open GarlicTransfer"),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(b.path.display().to_string());
                        open = true;
                    }
                    ui.separator();
                    ui.strong(format!(
                        "Or update   /   {}",
                        crate::privacy::file(&ready.library)
                    ))
                    .on_hover_text(crate::privacy::path(&ready.library));
                    ui.label("Finish any active job and close GarlicTransfer first. This replaces one protected file locally. It does not start a console transfer.");
                    ui.checkbox(
                        &mut self.replace,
                        format!("Replace only {} in the PC library backed up above", b.slot),
                    );
                    if ui
                        .add_enabled(
                            self.replace && self.copying.is_none(),
                            egui::Button::new("Replace one library slot"),
                        )
                        .clicked()
                    {
                        self.error.clear();
                        let task = ready.clone();
                        let (tx, rx) = mpsc::channel();
                        self.copying = Some(rx);
                        self.replace = false;
                        std::thread::spawn(move || {
                            let _ = tx.send(task.built.install_selected(&task.backup));
                        });
                        ui.ctx().request_repaint();
                    }
                    if self.copying.is_some() {
                        ui.label("Rechecking the backup and library…");
                        ui.spinner();
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if self.copied
                        && ui
                            .add_enabled(can_open, studio_ui::primary("Open GarlicTransfer"))
                            .clicked()
                    {
                        open = true;
                    }
                    if ui
                        .add_enabled(
                            self.copying.is_none(),
                            egui::Button::new("Verify prepared selection"),
                        )
                        .clicked()
                    {
                        self.selection = Some(console.follow(b.verified_session()));
                        ui.ctx().request_repaint();
                    }
                });
                if let Some(result) = &self.selection {
                    match result {
                        Ok(s) => ui.colored_label(CYAN, s),
                        Err(e) => ui.colored_label(PINK, e),
                    };
                }
            });
            card(ui, "04    Finish on PS5", PINK, |ui| {
                ui.label("1   Review the GTA VI account and the complete set in GarlicTransfer. If it asks to remove existing saves, stop and check you have a current backup of all console progress. Your PC backup covers only the last download.");
                ui.label("2   Once hosting starts, use Verify prepared selection to check the account and files and follow the local upload log. Stop on any mismatch.");
                ui.label("3   On PS5, open Settings → System → System Software → Data Transfer → Continue. Select GarlicTransfer and check the destination before starting.");
                ui.label("4   During upload, GarlicTransfer handles the source power signal. Leave the PS5 powered on and follow its prompts until completion.");
                ui.weak("Afterward, download into separate storage and decrypt a fresh copy before playing to check the returned slot.");
                if ui.button("Compare fresh download…").clicked()
                    && let Some(path) = folders.dialog(ORIGINALS).pick_file()
                {
                    let check = verify_return(&self.export, &path);
                    if check.is_ok() {
                        console.note("Returned slot matches");
                    }
                    self.comparison = Some(check);
                }
                if let Some(result) = &self.comparison {
                    match result {
                        Ok(s) => ui.colored_label(CYAN, s),
                        Err(e) => ui.colored_label(PINK, e),
                    };
                }
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(PINK, crate::privacy::message(&self.error));
        }
        open
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn output(p: &Path, name: &str) {
        let mut zip = zip::ZipWriter::new(File::create(p).unwrap());
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"protected").unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn guided_watch_requires_fresh_stable_matching_results() {
        let t = tempfile::tempdir().unwrap();
        let target = "sdimg_SAVEDATASARC0012";
        output(&t.path().join("old.zip"), target);
        let mut w = Watch::new(t.path().to_owned(), target).unwrap();
        output(&t.path().join("other.zip"), "sdimg_SAVEDATASARC0014");
        let p = t.path().join("result.zip");
        fs::write(&p, b"partial").unwrap();
        assert!(w.poll(target).unwrap().is_empty());
        assert!(w.poll(target).unwrap().is_empty());
        output(&p, target);
        assert!(w.poll(target).unwrap().is_empty());
        assert_eq!(w.poll(target).unwrap(), vec![p.clone()]);
        output(&t.path().join("another.zip"), target);
        assert_eq!(w.poll(target).unwrap(), vec![p.clone()]);
        assert_eq!(w.poll(target).unwrap().len(), 2);
        fs::remove_file(&p).unwrap();
        assert_eq!(w.poll(target).unwrap().len(), 1);
    }
}
