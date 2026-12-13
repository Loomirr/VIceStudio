use super::*;
use std::{fs, io::Write};
pub(super) const ORIGINALS: &str = "decryptedPS5saves";
pub(super) const EDITS: &str = "Edited";
pub(super) const BACKUPS: &str = "Backups";
pub(super) const ENCRYPTED: &str = "Encrypted";
pub(super) const UPLOADS: &str = "Uploads";
const GROUPS: [(&str, &str); 5] = [
    (ORIGINALS, "Original decrypted PS5 downloads"),
    (BACKUPS, "Verified copies of protected downloads"),
    (EDITS, "Edited readable ZIPs to encrypt"),
    (ENCRYPTED, "Protected results from GarlicTransfer"),
    (UPLOADS, "Complete title ZIPs for console return"),
];

#[derive(Default)]
pub(super) struct Folders {
    pub(super) root: Option<PathBuf>,
    message: String,
    recent: Vec<PathBuf>,
}

fn config() -> Option<PathBuf> {
    Some(
        std::env::current_exe()
            .ok()?
            .parent()?
            .join("vice-folders.json"),
    )
}
fn read_root(path: &Path) -> Option<PathBuf> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > 16384 {
        return None;
    }
    let root: PathBuf = serde_json::from_reader(file).ok()?;
    (root.is_absolute() && root.is_dir()).then_some(root)
}
fn setup(root: &Path, settings: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !root.is_absolute() || !root.is_dir() || root.parent().is_none() {
        return Err("Select a dedicated saves folder.".into());
    }
    if root.join("Transfer-Metadata").exists()
        || root.join("Saves").exists()
        || root.join("PPSA01547").exists()
        || root.file_name().is_some_and(|n| n == "PPSA01547")
    {
        return Err("Choose a folder separate from GarlicTransfer’s protected library.".into());
    }
    if let Some(lib) = super::library::configured_root().filter(|p| p.exists())
        && root.canonicalize()?.starts_with(lib.canonicalize()?)
    {
        return Err("Keep VIce folders outside the protected download library.".into());
    }
    for (dir, _) in GROUPS {
        let dst = root.join(dir);
        if !dst.exists() {
            fs::create_dir(&dst)?;
        }
        if !super::library::plain_dir(&dst) {
            return Err(format!("Choose a regular directory for {dir}.").into());
        }
    }
    let mut tmp =
        tempfile::NamedTempFile::new_in(settings.parent().ok_or("Missing settings directory")?)?;
    tmp.write_all(&serde_json::to_vec(root)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(settings)?;
    Ok(())
}

impl Folders {
    pub(super) fn load() -> Self {
        let root = config().and_then(|p| read_root(&p)).or_else(|| {
            let exe = std::env::current_exe().ok()?;
            exe.ancestors()
                .skip(1)
                .take(4)
                .map(|p| p.join("Saves"))
                .find(|p| p.join(ORIGINALS).is_dir())
        });
        let mut folders = Self {
            root,
            ..Self::default()
        };
        folders.refresh();
        folders
    }
    pub(super) fn dialog(&self, dir: &str) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        if let Some(root) = &self.root {
            let path = root.join(dir);
            return dialog.set_directory(if path.is_dir() { path } else { root.clone() });
        }
        dialog
    }
    pub(super) fn refresh(&mut self) {
        self.recent.clear();
        let Some(root) = &self.root else { return };
        let Ok(reader) = fs::read_dir(root.join(ORIGINALS)) else {
            return;
        };
        let mut files: Vec<_> = reader
            .flatten()
            .filter_map(|f| {
                let path = f.path();
                if !f.file_type().ok()?.is_file() || !path.extension()?.eq_ignore_ascii_case("zip")
                {
                    return None;
                }
                Some((f.metadata().ok()?.modified().ok()?, path))
            })
            .collect();
        files.sort_unstable_by(|a, b| b.cmp(a));
        self.recent = files.into_iter().take(6).map(|(_, p)| p).collect();
    }
    pub(super) fn recent_paths(&self) -> &[PathBuf] { &self.recent }
    pub(super) fn recent(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Decrypted PS5 saves");
            if ui.small_button("Refresh ZIPs").clicked() {
                self.refresh()
            }
            if let Some(root) = &self.root
                && ui.small_button("Copy export folder").clicked()
            {
                ui.ctx()
                    .copy_text(root.join(ORIGINALS).display().to_string());
            }
        });
        if self.recent.is_empty() {
            ui.weak("Choose your Saves folder in Settings, then export decrypted ZIPs into decryptedPS5saves.");
        }
        for (index, file) in self.recent.iter().enumerate() {
            if ui
                .button(format!(
                    "Select slot   /   {}",
                    if crate::privacy::enabled() { format!("Archive {}", index+1) } else { crate::privacy::file(file) }
                ))
                .on_hover_text(crate::privacy::path(&file))
                .clicked()
            {
                pick = Some(file.clone())
            }
        }
        pick
    }
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        card(ui, "Saves folder", CYAN, |ui| {
            ui.label("Choose a private folder outside GarlicTransfer. Existing files stay in place.");
            if let Some(root) = &self.root {
                ui.add(egui::Label::new(crate::privacy::path(&root)).truncate()).on_hover_text(crate::privacy::path(root));
            }
            let mut path = None;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose saves folder…").clicked() {
                    path = rfd::FileDialog::new().pick_folder()
                }
                if self.root.as_ref().is_some_and(|r| GROUPS.iter().any(|(dir,_)| !r.join(dir).is_dir())) && ui.button("Create missing folders").clicked() {
                    path = self.root.clone()
                }
            });
            if let Some(path) = path {
                self.message = match config()
                    .ok_or("Cannot locate VIce settings.".to_owned())
                    .and_then(|p| setup(&path, &p).map_err(|e| e.to_string()))
                {
                    Ok(()) => {
                        self.root = Some(path);
                        self.refresh();
                        "Folders ready. Only the root path was saved.".into()
                    }
                    Err(e) => e,
                };
            }
            if !self.message.is_empty() {
                ui.label(crate::privacy::message(&self.message));
            }
            if let Some(root) = &self.root {
                for (dir, label) in GROUPS {
                    let path = root.join(dir);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(CYAN, dir);
                        ui.label(label);
                        if path.is_dir() {
                            if ui.small_button("Copy path").clicked() {
                                ui.ctx().copy_text(path.display().to_string())
                            }
                            if ui.small_button("Open folder").clicked()
                                && let Err(e) = Command::new("explorer.exe").arg(path).spawn()
                            {
                                self.message = e.to_string()
                            }
                        } else {
                            ui.weak("Pending setup");
                        }
                    });
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saves_folder_preserves_existing_and_remembers_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("user");
        let conf = tmp.path().join("test.json");
        let orig = root.join(ORIGINALS);
        fs::create_dir_all(&orig).unwrap();
        fs::write(orig.join("one.zip"), b"intact").unwrap();
        setup(&root, &conf).unwrap();
        setup(&root, &conf).unwrap();
        assert_eq!(read_root(&conf), Some(root.clone()));
        assert_eq!(fs::read(orig.join("one.zip")).unwrap(), b"intact");
        assert!(GROUPS.iter().all(|(d, _)| root.join(d).is_dir()));
    }
}
