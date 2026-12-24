//! A user-controlled handoff to the published GarlicTransfer desktop application.
use crate::package::Package;
use std::{
    fs::File,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

use eframe::egui::{self, Color32, RichText, Ui};
use sha2::{Digest, Sha256};

#[path = "save_folders.rs"]
mod folders;
#[path = "garlic_status.rs"]
mod garlic_status;
#[path = "guided_return.rs"]
mod guided;
#[path = "transfer_library.rs"]
mod library;
#[path = "garlic_queue.rs"]
mod queue;
#[cfg(windows)]
#[path = "garlic_update.rs"]
mod update;
#[cfg(windows)]
#[path = "garlic_client.rs"]
mod client;
#[cfg(windows)]
#[path = "ps5_link.rs"]
mod link;
#[cfg(windows)]
#[path = "ps5_send.rs"]
mod send;
use folders::*;
const APP_426: &str = "ca57419c383c2112718f6cfdc770e1f542784729f8a02f1d21d4f3765bef94ec";
const ASAR_426: &str = "286b8eb0cec1a3d6cf11d9e12aa12b5406046c35f3f0e3ce3bf20c8026639ef4";
const CLIENT_DIR: &str = "GarlicTransfer";
const APP_HASH: &str = "daaa393be361f22a2c2f7d8097d70fbf55a75aca6a09dc47a58f97bc97356008";
const ASAR_HASH: &str = "6270a765cb081dac5caa0c149f847ca8b4e9e47bb8f5b62902a7dd5a4515fde3";
const CYAN: Color32 = Color32::from_rgb(100, 226, 222);
const PINK: Color32 = Color32::from_rgb(252, 107, 181);
const MUTED: Color32 = Color32::from_rgb(173, 175, 190);

#[cfg(windows)]
mod provider_window {
    use std::{
        ffi::OsString,
        os::windows::ffi::OsStringExt,
        path::{Path, PathBuf},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
        },
    };
    struct Search {
        path: PathBuf,
        window: HWND,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        // EnumWindows invokes this synchronously while the stack-owned Search is live.
        let search = unsafe { &mut *(data as *mut Search) };
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut title = [0u16; 96];
        let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) } as usize;
        if !title[..len]
            .iter()
            .copied()
            .eq("GarlicTransfer".encode_utf16())
        {
            return 1;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return 1;
        }
        let mut image = vec![0u16; 32768];
        let mut length = image.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, image.as_mut_ptr(), &mut length) };
        unsafe { CloseHandle(handle) };
        if ok != 0
            && PathBuf::from(OsString::from_wide(&image[..length as usize]))
                .canonicalize()
                .ok()
                .as_ref()
                == Some(&search.path)
        {
            search.window = hwnd;
            return 0;
        }
        1
    }
    pub(super) fn activate_existing(path: &Path) -> bool {
        let Ok(path) = path.canonicalize() else {
            return false;
        };
        let mut search = Search {
            path,
            window: std::ptr::null_mut(),
        };
        unsafe { EnumWindows(Some(visit), (&mut search as *mut Search) as LPARAM) };
        if search.window.is_null() {
            return false;
        }
        unsafe {
            if IsIconic(search.window) != 0 {
                ShowWindowAsync(search.window, SW_RESTORE);
            }
            SetForegroundWindow(search.window);
        }
        true
    }
}

/// The save open in the editor, when it can go back to a PS5.
pub struct Editing {
    pub slot: String,
    pub mission: String,
}

pub struct TransferPanel {
    guide: Option<guided::Guide>,
    #[cfg(windows)]
    send: Option<send::SendPanel>,
    #[cfg(windows)]
    home: send::Home,
    advanced: bool,
    send_request: bool,
    edited_slot: Option<String>,
    sent: Option<([u8; 32], PathBuf)>,
    manual: bool,
    console: garlic_status::StatusConsole,
    queues: queue::Panel,
    inbox: library::Inbox,
    folders: Folders,
    provider: Option<PathBuf>,
    opening: Option<Receiver<Result<(), OpenError>>>,
    approved: String,
    untested: Option<String>,
    open_failed: Option<String>,
    export: Option<(PathBuf, ExportKind)>,
    feedback: String,
    check: ReturnCheck,
    bundle: UploadBundle,
}

#[derive(Default)]
struct UploadBundle {
    open_requested: bool,
    original: Option<PathBuf>,
    reference: Option<PathBuf>,
    encrypted: Option<PathBuf>,
    running: Option<Receiver<Result<crate::upload_zip::Built, String>>>,
    result: Option<Result<crate::upload_zip::Built, String>>,
    selection: Option<Result<String, String>>,
}

impl UploadBundle {
    fn reset(&mut self) {
        let original = self.original.take();
        let reference = self.reference.take();
        *self = Self {
            original,
            reference,
            ..Default::default()
        };
    }
    fn show(&mut self, ui: &mut Ui, workspace: Option<&Path>, folders: &Folders) {
        if let Some(job) = &self.running {
            match job.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.running = None;
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(80))
                }
                Err(TryRecvError::Disconnected) => {
                    self.result = Some(Err("The packaging task stopped. Try again.".into()));
                    self.running = None;
                }
            }
        }
        let Some(workspace) = workspace else {
            ui.weak("Choose a readable, edited PS5 slot ZIP above to prepare a return.");
            return;
        };
        ui.label("After encryption, VIce can combine the returned image with every companion from your original download. Your library stays available for recovery.");
        ui.add_enabled_ui(self.running.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose original library…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title(
                            "Choose the original GarlicTransfer storage folder containing Saves",
                        )
                        .pick_folder()
                {
                    if self.original.as_ref() != Some(&path) { self.reference = None; }
                    self.original = Some(path);
                    self.result = None;
                }
                if let Some(path) = &self.original {
                    ui.weak(crate::privacy::path(&path));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose original backup or receipt…").clicked()
                    && let Some(path) = folders.dialog(BACKUPS)
                        .add_filter("Original download backup or receipt", &["zip", "json"])
                        .set_title("Choose the independent backup ZIP or verified timestamps receipt for this download")
                        .pick_file()
                {
                    self.reference = Some(path);
                    self.result = None;
                }
                if let Some(path) = &self.reference {
                    ui.weak(crate::privacy::file(&path));
                } else {
                    ui.weak("Checks that the original library includes every save from your download.");
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose encrypted result…").clicked()
                    && let Some(path) = folders.dialog(ENCRYPTED)
                        .set_title("Choose the returned one-image ZIP or protected sdimg file")
                        .pick_file()
                {
                    self.encrypted = Some(path);
                    self.result = None;
                }
                if let Some(path) = &self.encrypted {
                    ui.weak(crate::privacy::file(&path));
                }
            });
            if ui
                .add_enabled(
                    self.original.is_some() && self.encrypted.is_some() && self.reference.is_some(),
                    egui::Button::new("Build complete upload ZIP…"),
                )
                .clicked()
                && let (Some(library), Some(reference), Some(encrypted)) =
                    (self.original.clone(), self.reference.clone(), self.encrypted.clone())
                && let Some(output) = folders.dialog(UPLOADS)
                    .add_filter("ZIP", &["zip"])
                    .set_title("Create a new verified PS5 upload")
                    .set_file_name("GTA-VI-return.zip")
                    .save_file()
            {
                let workspace = workspace.to_owned();
                let (tx, rx) = mpsc::channel();
                self.result = None;
                self.running = Some(rx);
                self.selection = None;
                std::thread::spawn(move || {
                    let _ = tx.send(crate::upload_zip::build(
                        &workspace, &library, &reference, &encrypted, &output,
                    ));
                });
                ui.ctx().request_repaint();
            }
        });
        if self.running.is_some() {
            ui.label("Packing and verifying every protected file…");
        }
        match &self.result {
            Some(Ok(built)) => {
                ui.colored_label(
                    CYAN,
                    format!(
                        "{} files verified. Only {} differs from the original library.",
                        built.count, built.slot
                    ),
                );
                ui.label("In GarlicTransfer, choose Upload → Prepare Upload → Add save ZIP…, select this file and review the destination account.");
                ui.horizontal_wrapped(|ui| {
                    ui.weak(crate::privacy::file(&built.path));
                    if ui.button("Copy upload ZIP path").clicked() {
                        ui.ctx().copy_text(built.path.display().to_string());
                    }
                    if ui.button("Continue in GarlicTransfer").clicked() {
                        ui.ctx().copy_text(built.path.display().to_string());
                        self.open_requested = true;
                    }
                    if ui.button("Verify GarlicTransfer selection").clicked() {
                        self.selection = Some(built.check_provider_selection());
                    }
                });
                if let Some(result) = &self.selection {
                    match result {
                        Ok(msg) => {
                            ui.colored_label(CYAN, msg);
                        }
                        Err(msg) => {
                            ui.colored_label(PINK, crate::privacy::message(&msg));
                        }
                    }
                }
            }
            Some(Err(error)) => {
                ui.colored_label(PINK, crate::privacy::message(&error));
            }
            None => {}
        }
    }
}
#[derive(Default)]
struct ReturnCheck {
    original: Option<PathBuf>,
    staged: Option<PathBuf>,
    slot: String,
    running: Option<Receiver<Result<String, String>>>,
    result: Option<Result<String, String>>,
}

impl ReturnCheck {
    fn show(&mut self, ui: &mut Ui) {
        if let Some(worker) = &self.running {
            match worker.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.running = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.result = Some(Err("The folder check stopped. Try again.".into()));
                    self.running = None;
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
            }
        }
        ui.label("Compare the two save storage folders before uploading the GTA VI entry.");
        ui.add_enabled_ui(self.running.is_none(), |ui| {
            for (label, folder) in [
                ("Original library…", &mut self.original),
                ("Return library…", &mut self.staged),
            ] {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(label).clicked()
                        && let Some(path) = rfd::FileDialog::new().set_title(label).pick_folder()
                    {
                        *folder = Some(path);
                        self.result = None;
                    }
                    if let Some(path) = folder {
                        ui.label(crate::privacy::path(&path));
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Edited slot");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.slot)
                            .hint_text("SARC####")
                            .desired_width(100.),
                    )
                    .changed()
                {
                    self.result = None;
                }
                if ui
                    .add_enabled(
                        self.original.is_some() && self.staged.is_some() && !self.slot.is_empty(),
                        egui::Button::new("Compare files"),
                    )
                    .clicked()
                    && let (Some(original), Some(staged)) =
                        (self.original.clone(), self.staged.clone())
                {
                    let (tx, rx) = mpsc::channel();
                    let slot = self.slot.trim().to_owned();
                    self.running = Some(rx);
                    self.result = None;
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::return_check::compare(&original, &staged, &slot));
                    });
                    ui.ctx().request_repaint();
                }
            });
        });
        if self.running.is_some() {
            ui.label("Checking protected files…");
        }
        if let Some(result) = &self.result {
            match result {
                Ok(message) => {
                    ui.colored_label(CYAN, message);
                }
                Err(message) => {
                    ui.colored_label(PINK, crate::privacy::message(&message));
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ExportKind {
    LooseSlot,
    SinglePackage,
    CompleteSet,
    OtherWorkspace,
}

impl Default for TransferPanel {
    fn default() -> Self {
        let saved = Client::load().filter(|c| c.path.is_file());
        let approved = saved.as_ref().map(|c| c.approved.clone()).unwrap_or_default();
        let provider = saved.map(|c| c.path).or_else(|| {
            let exe = std::env::current_exe().ok()?;
            locate_provider(&exe)
        });
        Self {
            provider,
            guide: None,
            #[cfg(windows)]
            send: None,
            #[cfg(windows)]
            home: Default::default(),
            advanced: false,
            send_request: false,
            edited_slot: None,
            sent: None,
            manual: false,
            console: Default::default(),
            queues: Default::default(),
            folders: Folders::load(),
            inbox: Default::default(),
            opening: None,
            approved,
            untested: None,
            open_failed: None,
            export: None,
            feedback: String::new(),
            check: ReturnCheck::default(),
            bundle: UploadBundle::default(),
        }
    }
}

fn locate_provider(editor_executable: &Path) -> Option<PathBuf> {
    // Support a portable bundle beside the editor as well as the sibling project
    // in development and release layouts. Do not search PATH or launch by name.
    let base = editor_executable.parent()?;
    let portable = base.join("transfer-client/GarlicTransfer-0.4.23/app/GarlicTransfer.exe");
    if portable.is_file() {
        return Some(portable);
    }
    base.ancestors()
        .take(5)
        .map(|dir| dir.join(CLIENT_DIR).join("GarlicTransfer.exe"))
        .find(|path| path.is_file())
}

/// A client the user located, and the version they agreed to open.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Client {
    path: PathBuf,
    approved: String,
}
impl Client {
    fn file() -> Option<PathBuf> {
        Some(std::env::current_exe().ok()?.parent()?.join("vice-garlictransfer.json"))
    }
    fn load() -> Option<Self> {
        let bytes = std::fs::read(Self::file()?).ok().filter(|b| b.len() < 16384)?;
        serde_json::from_slice(&bytes).ok()
    }
    fn save(&self) {
        if let (Some(file), Ok(bytes)) = (Self::file(), serde_json::to_vec(self)) {
            let _ = std::fs::write(file, bytes);
        }
    }
}

enum OpenError {
    /// A GarlicTransfer that is neither a known release nor approved: its fingerprint.
    Untested(String),
    Failed(String),
}

fn file_digest(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|_| format!("Missing {} in the selected installation.", crate::privacy::file(path)))?;
    let mut digest = Sha256::new();
    std::io::copy(&mut file, &mut digest).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", digest.finalize()))
}

/// Known releases open directly. Any other version opens only after the user
/// agreed to exactly these files; an update asks again.
fn verify_client(path: &Path, approved: &str) -> Result<(), OpenError> {
    let asar = path
        .parent()
        .ok_or_else(|| OpenError::Failed("Missing client folder.".into()))?
        .join("resources/app.asar");
    if !path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("GarlicTransfer.exe")) {
        return Err(OpenError::Failed("Choose GarlicTransfer.exe.".into()));
    }
    let app = file_digest(path).map_err(OpenError::Failed)?;
    let bundle = file_digest(&asar).map_err(OpenError::Failed)?;
    let known = [(APP_426, ASAR_426), (APP_HASH, ASAR_HASH)].contains(&(app.as_str(), bundle.as_str()));
    let print = format!("{app}:{bundle}");
    if known || print == approved { Ok(()) } else { Err(OpenError::Untested(print)) }
}
fn open_provider(path: &Path, approved: &str) -> Result<(), OpenError> {
    let parent = path
        .parent()
        .ok_or_else(|| OpenError::Failed("Choose the installed GarlicTransfer executable.".into()))?;
    verify_client(path, approved)?;
    #[cfg(windows)]
    if provider_window::activate_existing(path) {
        return Ok(());
    }
    Command::new(path)
        .current_dir(parent)
        .spawn()
        .map_err(|e| OpenError::Failed(format!("Could not open GarlicTransfer. {e}")))?;
    Ok(())
}

fn readable_kind(path: &Path) -> Result<ExportKind, String> {
    let package = Package::open(path)?;
    if !package.is_zip() {
        return Ok(ExportKind::LooseSlot);
    }
    if package.slots.len() > 1 {
        return Ok(ExportKind::CompleteSet);
    }
    Ok(if package.is_return_workspace()? {
        ExportKind::SinglePackage
    } else {
        ExportKind::OtherWorkspace
    })
}

fn card(ui: &mut Ui, section: &str, color: Color32, contents: impl FnOnce(&mut Ui)) {
    crate::studio_ui::surface(15).show(ui, |ui| {
        ui.set_min_width((ui.available_width() - 1.0).max(0.0));
        ui.label(RichText::new(section).size(17.0).strong().color(color));
        ui.add_space(5.0);
        contents(ui);
    });
}

pub(crate) fn verify_return(edited: &Path, download: &Path) -> Result<String, String> {
    if edited.canonicalize().ok() == download.canonicalize().ok() {
        return Err("Choose a fresh export, separate from the edited ZIP.".into());
    }
    let original = Package::open(edited)?;
    let (name, account) = original.return_identity()?;
    let latest = Package::open(download)?;
    let mut slots = latest
        .slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.name == name);
    let (index, _) = slots
        .next()
        .ok_or("The returned set does not contain the edited slot.")?;
    if slots.next().is_some() {
        return Err("Several matching slots. Choose an individual export.".into());
    }
    let data = latest.read_slot(index)?;
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let check = scratch.path().join("check.zip");
    latest.export_selected_workspace(index, &data, &check)?;
    if Package::open(&check)?.return_identity()? != (name.clone(), account) {
        return Err("The exported slot or console account differs.".into());
    }
    let old = original.read_slot(0)?;
    if old != data {
        let report = crate::appearance::compare_reload(&old, &data);
        return Err(format!(
            "The {name} bytes differ. Playing or saving again can change them. No files were replaced.\n{report}"
        ));
    }
    Ok(format!(
        "{name} matches the edited story data byte for byte. This compares the files you chose."
    ))
}
impl TransferPanel {
    pub fn settings(&mut self, ui: &mut Ui) {
        self.folders.settings(ui)
    }
    pub fn open_dialog(&self) -> rfd::FileDialog {
        self.folders.dialog(ORIGINALS)
    }
    pub fn edit_dialog(&self) -> rfd::FileDialog {
        self.folders.dialog(EDITS)
    }
    pub(crate) fn home_archives(&self) -> &[PathBuf] {
        self.folders.recent_paths()
    }
    #[cfg(any(test, feature="ui-capture"))]
    pub(crate) fn use_test_archive(&mut self, path: &Path) {
        self.folders.root = path.parent().and_then(Path::parent).map(Path::to_path_buf);
        self.folders.refresh();
    }
    #[cfg(any(test, feature = "ui-capture"))]
    pub(crate) fn preview_untested(&mut self) {
        self.untested = Some("test".into());
    }
    #[cfg(test)]
    pub(crate) fn asks_to_open(&self) -> bool {
        self.untested.is_some()
    }
    pub(crate) fn refresh_archives(&mut self) {
        self.folders.refresh();
    }

    fn activate_provider(&mut self, ctx: &egui::Context) {
        let Some(path) = self.provider.clone() else {
            self.feedback = "Choose Locate client to connect GarlicTransfer.".into();
            return;
        };
        if self.opening.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let approved = self.approved.clone();
        self.untested = None;
        self.open_failed = None;
        self.opening = Some(rx);
        self.console.note("Opening GarlicTransfer");
        self.feedback.clear();
        std::thread::spawn(move || {
            let _ = tx.send(open_provider(&path, &approved));
        });
        ctx.request_repaint();
    }
    pub fn has_return_workspace(&self) -> bool {
        self.export
            .as_ref()
            .is_some_and(|(_, kind)| *kind == ExportKind::SinglePackage)
    }
    pub fn clear_export(&mut self) {
        self.guide = None;
        #[cfg(windows)]
        {
            self.send = None;
        }
        self.console = Default::default();
        self.manual = false;
        self.export = None;
        self.feedback.clear();
        self.check = ReturnCheck::default();
        self.bundle.reset();
    }
    pub fn set_export(&mut self, path: PathBuf) {
        self.clear_export();
        match readable_kind(&path) {
            Ok(kind) => {
                #[cfg(windows)]
                if matches!(kind, ExportKind::CompleteSet | ExportKind::SinglePackage) {
                    match send::SendPanel::new(&path, &self.folders, self.edited_slot.as_deref()) {
                        Ok(panel) => {
                            self.send = Some(panel);
                            self.console.note("Edited set ready");
                        }
                        Err(e) => self.feedback = e,
                    }
                }
                if kind == ExportKind::SinglePackage {
                    match guided::Guide::new(&path) {
                        Ok(guide) => {
                            self.guide = Some(guide);
                            self.console.note("Edited slot ready");
                        }
                        Err(e) => self.feedback = e,
                    }
                }
                self.export = Some((path, kind))
            }
            Err(reason) => {
                self.export = None;
                self.feedback = reason;
            }
        }
    }

    fn poll_opening(&mut self, ui: &Ui) {
        if let Some(worker) = &self.opening {
            match worker.try_recv() {
                Ok(result) => {
                    self.console.note(if result.is_ok() {
                        "GarlicTransfer opened"
                    } else {
                        "GarlicTransfer could not open"
                    });
                    self.feedback = match result {
                        Ok(()) => String::new(),
                        Err(OpenError::Failed(e)) => {
                            self.open_failed = Some(e);
                            String::new()
                        }
                        Err(OpenError::Untested(print)) => {
                            self.untested = Some(print);
                            String::new()
                        }
                    };
                    self.opening = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.feedback = "Could not complete the local client check.".into();
                    self.opening = None;
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
            }
        }
    }

    fn locate_provider(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose GarlicTransfer.exe")
            .add_filter("Windows application", &["exe"])
            .pick_file()
        {
            self.choose_provider(path);
        }
    }

    fn choose_provider(&mut self, path: PathBuf) {
        Client { path: path.clone(), approved: self.approved.clone() }.save();
        self.provider = Some(path);
        self.untested = None;
        self.feedback.clear();
    }

    /// Opening GarlicTransfer answers in the middle of the window, so the result
    /// is visible from any scroll position.
    fn open_dialog_window(&mut self, ctx: &egui::Context) {
        if self.opening.is_none() && self.untested.is_none() && self.open_failed.is_none() {
            return;
        }
        let (mut approve, mut close, mut locate) = (false, false, false);
        let (title, line) = if self.opening.is_some() {
            ("Opening GarlicTransfer…", "")
        } else if self.open_failed.is_some() {
            ("GarlicTransfer didn’t open", "")
        } else {
            ("Open this version of GarlicTransfer?", "VIce hasn’t been tested with it.")
        };
        let head = crate::studio_ui::Head { glyph: crate::studio_ui::Icon::Transfer, accent: crate::studio_ui::ICE, title, line };
        crate::studio_ui::dialog(ctx, "open-garlictransfer", 450., head, |ui| {
                if self.opening.is_some() {
                    ui.vertical_centered(|ui| ui.spinner());
                } else if let Some(e) = &self.open_failed {
                    ui.label(crate::privacy::message(e));
                    crate::studio_ui::actions(ui, |ui| {
                        locate = ui.add(crate::studio_ui::primary("Find GarlicTransfer…")).clicked();
                        close = ui.button("Close").clicked();
                    });
                } else {
                    ui.label("That's normal after GarlicTransfer updates itself. If you installed it from its official page, it's fine to go on.");
                    crate::studio_ui::actions(ui, |ui| {
                        approve = ui.add(crate::studio_ui::primary("Open GarlicTransfer and remember")).clicked();
                        close = ui.button("Cancel").clicked();
                    });
                }
            });
        if approve {
            self.approve_provider(ctx);
        } else if close || locate {
            self.untested = None;
            self.open_failed = None;
            if locate {
                self.locate_provider();
            }
        }
    }

    /// Remember the version the user agreed to and open it.
    fn approve_provider(&mut self, ctx: &egui::Context) {
        if let (Some(print), Some(path)) = (self.untested.take(), self.provider.clone()) {
            self.approved = print;
            Client { path, approved: self.approved.clone() }.save();
            self.activate_provider(ctx);
        }
    }

    /// A send is running and must not be replaced.
    /// A PS5 is paired, so saves can go straight to it.
    pub(crate) fn console_ready(&self) -> bool {
        #[cfg(windows)]
        return self.home.paired();
        #[cfg(not(windows))]
        false
    }
    pub(crate) fn sending(&self) -> bool {
        #[cfg(windows)]
        return self.send.as_ref().is_some_and(send::SendPanel::busy);
        #[cfg(not(windows))]
        false
    }

    /// The copy already exported for these exact edits, if it is still there.
    pub(crate) fn sent_copy(&self, edits: [u8; 32]) -> Option<PathBuf> {
        self.sent.as_ref().filter(|(e, p)| *e == edits && p.is_file()).map(|(_, p)| p.clone())
    }
    pub(crate) fn note_sent(&mut self, edits: [u8; 32], path: &Path) {
        self.sent = Some((edits, path.to_owned()));
    }

    /// The VIce folder where edited copies are kept, once chosen.
    pub(crate) fn edited_folder(&self) -> Option<PathBuf> {
        let dir = self.folders.root.as_ref()?.join(EDITS);
        library::plain_dir(&dir).then_some(dir)
    }
    /// Hand an edited copy made for sending; `slot` is ticked.
    pub(crate) fn set_export_for_send(&mut self, path: PathBuf, slot: &str) {
        self.edited_slot = Some(slot.to_owned());
        self.set_export(path);
        self.edited_slot = None;
        self.advanced = false;
    }
    /// True once when the page asked to send the editor's current save.
    pub(crate) fn take_send_request(&mut self) -> bool {
        std::mem::take(&mut self.send_request)
    }

    pub fn show(&mut self, ui: &mut Ui, editing: Option<&Editing>) -> Option<PathBuf> {
        #[cfg(windows)]
        if !self.advanced {
            let action = self.home.show(ui, &mut self.folders, self.provider.clone().as_deref(), editing, &mut self.send);
            match action {
                send::Action::OpenProvider => self.activate_provider(ui.ctx()),
                send::Action::LocateProvider => self.locate_provider(),
                send::Action::Open(path) => return Some(path),
                send::Action::SendCurrent => self.send_request = true,
                send::Action::Manual => self.advanced = true,
                send::Action::None => {}
            }
            self.poll_opening(ui);
        self.open_dialog_window(ui.ctx());
            if !self.feedback.is_empty() {
                ui.label(crate::privacy::message(&self.feedback));
            }
            return None;
        }
        #[cfg(not(windows))]
        let _ = editing;
        #[cfg(windows)]
        if ui.link("‹  Back to the PS5 steps").clicked() {
            self.advanced = false;
        }
        self.queues.show(ui);
        if let Some((position, total)) = self.console.position {
            ui.colored_label(
                CYAN,
                format!(
                    "Last reported job position   {position} of {total}  ·  GarlicTransfer activity"
                ),
            );
        }
        self.poll_opening(ui);
        self.open_dialog_window(ui.ctx());
        let mut chosen = None;
        if let Some(guide) = &mut self.guide {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.manual, false, "Return this slot");
                ui.selectable_value(&mut self.manual, true, "Downloads & manual tools");
            });
            ui.add_space(8.);
            if !self.manual {
                crate::studio_ui::surface(9).show(ui, |ui| self.console.show(ui));
                let open = guide.show(
                    ui,
                    &self.folders,
                    &mut self.console,
                    self.provider.is_some() && self.opening.is_none(),
                );
                if open {
                    self.activate_provider(ui.ctx());
                }
                if self.provider.is_none() {
                    ui.label("Select Locate client in Downloads & manual tools to connect GarlicTransfer.");
                }
                if !self.feedback.is_empty() {
                    ui.label(crate::privacy::message(&self.feedback));
                }
                return None;
            }
        }
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, ready) in [
                    ("Client selected", self.provider.is_some()),
                    ("Edited slot ready", self.export.is_some()),
                    (
                        "Upload ZIP built",
                        self.bundle.result.as_ref().is_some_and(Result::is_ok),
                    ),
                ] {
                    let color = if ready {
                        crate::studio_ui::ICE
                    } else {
                        crate::studio_ui::MUTED
                    };
                    ui.label(
                        RichText::new(if ready {
                            format!("✓  {label}")
                        } else {
                            format!("○  {label}")
                        })
                        .color(color),
                    );
                }
            });
        });
        card(ui, "GarlicTransfer", CYAN, |ui| {
            ui.label("Open the connected client for account approval, encryption and the console transfer.");
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                let open = ui.add_enabled(
                    self.provider.is_some() && self.opening.is_none(),
                    egui::Button::new(if self.opening.is_some() {
                        "Verifying client…"
                    } else {
                        "Open GarlicTransfer"
                    }),
                );
                if open.clicked() {
                    self.activate_provider(ui.ctx());
                }
                if ui
                    .add_enabled(self.opening.is_none(), egui::Button::new("Locate client…"))
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title("Choose GarlicTransfer.exe")
                        .add_filter("Windows application", &["exe"])
                        .pick_file()
                {
                    self.choose_provider(path);
                }
            });
            if let Some(exe) = &self.provider {
                ui.label(
                    RichText::new("Checked each time it opens")
                        .small()
                        .color(MUTED),
                )
                .on_hover_text(crate::privacy::path(&exe));
            } else {
                ui.label(
                    RichText::new("Locate your installed GarlicTransfer executable.")
                        .small()
                        .color(MUTED),
                );
            }
        });
        ui.add_space(8.0);
        card(ui, "1   /   Get a GTA VI download", CYAN, |ui| {
            if self
                .inbox
                .show(ui, &mut self.bundle, &mut chosen, &self.folders)
            {
                self.activate_provider(ui.ctx())
            }
        });
        card(ui, "2   /   Decrypt and choose a save", CYAN, |ui| {
            if let Some(file) = self.folders.recent(ui) {
                chosen = Some(file)
            }

            ui.label("1. In GarlicTransfer, open Library → Browse Saves.");
            ui.label("2. Choose GTA VI or a single slot, then More → Decrypt and export.");
            ui.label("3. Save the ZIP in decryptedPS5saves and refresh the list here.");
            ui.label(RichText::new("With a remote worker enabled, that operation sends the selected save to the provider.").small().color(MUTED));
            ui.add_space(5.0);
            if ui.button("Choose readable export…").clicked()
                && let Some(path) = self
                    .open_dialog()
                    .set_title("Open a readable story slot or save-set ZIP")
                    .pick_file()
            {
                match readable_kind(&path) {
                    Ok(_) => {
                        self.feedback.clear();
                        chosen = Some(path);
                    }
                    Err(err) => self.feedback = err,
                }
            }
        });
        ui.add_space(8.0);
        card(ui, "3   /   Encrypt the edited slot", PINK, |ui| {
            if ui
                .add_enabled(
                    self.bundle.running.is_none(),
                    egui::Button::new("Use an existing edited ZIP…"),
                )
                .clicked()
                && let Some(path) = self
                    .edit_dialog()
                    .set_title("Resume with the readable edited slot ZIP")
                    .add_filter("ZIP", &["zip"])
                    .pick_file()
            {
                self.set_export(path);
            }
            if let Some((path, kind)) = &self.export {
                ui.label(RichText::new(crate::privacy::file(&path)).strong());
                ui.label(match kind {
                    ExportKind::SinglePackage => "This readable ZIP contains one verified story slot and its console metadata. Use Encrypt Your Save to create the protected library file.",
                    ExportKind::CompleteSet => "This ZIP contains the complete readable set. For a console return, use the selected slot’s individual workspace and its own sidecars.",
                    ExportKind::LooseSlot => "This is an individual story file. Console encryption needs the selected slot’s readable workspace with its original sidecars.",
                    ExportKind::OtherWorkspace => "For a transfer, export one slot at the ZIP root with its own original console metadata showing the mission and save time.",
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(root) = &self.folders.root
                        && ui.button("Copy Encrypted folder").clicked()
                    {
                        ui.ctx()
                            .copy_text(root.join(ENCRYPTED).display().to_string());
                    }
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(path.display().to_string());
                        self.feedback = "Export path copied.".into();
                    }
                    if *kind == ExportKind::SinglePackage
                        && ui.button("Continue to encryption").clicked()
                    {
                        ui.ctx().copy_text(path.display().to_string());
                        self.bundle.open_requested = true;
                    }
                    if ui.button("Show folder").clicked()
                        && let Some(parent) = path.parent()
                    {
                        if let Err(e) = Command::new("explorer.exe").arg(parent).spawn() {
                            self.feedback = format!("Could not open the export folder. {e}");
                        }
                    }
                });
            } else {
                ui.label(
                    RichText::new("Export an edited copy in the editor to see its file here.")
                        .color(MUTED),
                );
            }
        });
        ui.add_space(8.0);
        card(ui, "4   /   Build a complete PS5 upload", PINK, |ui| {
            let workspace = self
                .export
                .as_ref()
                .filter(|(_, kind)| *kind == ExportKind::SinglePackage)
                .map(|(p, _)| p.as_path());
            self.bundle.show(ui, workspace, &self.folders);
        });
        ui.collapsing("Compare two existing storage folders", |ui| {
            self.check.show(ui)
        });
        if let Some((edited, ExportKind::SinglePackage)) = &self.export {
            card(ui, "5   /   Check the returned save", CYAN, |ui| {
                ui.label("Optional after transfer. Keep the original backup. Download GTA VI into separate storage, decrypt and export again under a new name before playing. Compare just the edited slot.");
                if ui.button("Compare a fresh decrypted ZIP…").clicked()
                    && let Some(path) = self
                        .folders
                        .dialog(ORIGINALS)
                        .add_filter("ZIP", &["zip"])
                        .pick_file()
                {
                    self.feedback = verify_return(edited, &path).unwrap_or_else(|e| e);
                }
            });
        }
        if std::mem::take(&mut self.bundle.open_requested) {
            self.activate_provider(ui.ctx());
        }
        if !self.feedback.is_empty() {
            ui.add_space(6.0);
            ui.label(crate::privacy::message(&self.feedback));
        }
        self.console.show(ui);
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Cursor, Read, Write},
    };
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    #[test]
    fn provider_is_found_from_release_and_portable_layouts() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp
            .path()
            .join("VIceStudio/target/release/vice-studio.exe");
        let app = temp.path().join(CLIENT_DIR).join("GarlicTransfer.exe");
        assert!(locate_provider(&exe).is_none());
        fs::create_dir_all(app.parent().unwrap()).unwrap();
        fs::write(&app, b"placeholder").unwrap();
        assert_eq!(locate_provider(&exe), Some(app.clone()));
        // An unknown version is never opened until its exact files are approved.
        assert!(matches!(verify_client(&app, ""), Err(OpenError::Failed(_))), "no app bundle");
        let bundle = app.parent().unwrap().join("resources/app.asar");
        fs::create_dir_all(bundle.parent().unwrap()).unwrap();
        fs::write(&bundle, b"one").unwrap();
        let Err(OpenError::Untested(print)) = verify_client(&app, "") else { panic!("untested") };
        assert!(verify_client(&app, &print).is_ok());
        fs::write(&bundle, b"two").unwrap();
        assert!(matches!(verify_client(&app, &print), Err(OpenError::Untested(_))), "an update asks again");
        let portable = exe
            .parent()
            .unwrap()
            .join("transfer-client/GarlicTransfer-0.4.23/app/GarlicTransfer.exe");
        fs::create_dir_all(portable.parent().unwrap()).unwrap();
        fs::write(&portable, b"placeholder").unwrap();
        assert_eq!(locate_provider(&exe), Some(portable));
    }

    #[test]
    fn picker_distinguishes_readable_slots_and_protected_backups() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("readable.export");
        fs::write(&path, include_bytes!("../fixtures/studio-wallet.jsav")).unwrap();
        assert_eq!(readable_kind(&path).unwrap(), ExportKind::LooseSlot);
        fs::write(&path, b"protected image bytes").unwrap();
        assert!(readable_kind(&path).is_err());
        // A distinct local test identity that isn't one of Studio's packaged samples.
        let mut independent =
            crate::save::Save::load(include_bytes!("../fixtures/studio-wallet.jsav")).unwrap();
        independent
            .replace_section(
                0xffce0007,
                br#"{"test":"independent classification"}"#.to_vec(),
            )
            .unwrap();
        let independent = independent.bytes();
        let story = independent.as_slice();
        let mut sample = ZipArchive::new(Cursor::new(include_bytes!(
            "../fixtures/two-slot-outfits.zip"
        )))
        .unwrap();
        let meta = sample
            .file_names()
            .find(|n| n.ends_with("sce_sys/param.sfo"))
            .unwrap()
            .to_owned();
        let mut sfo = Vec::new();
        sample
            .by_name(&meta)
            .unwrap()
            .read_to_end(&mut sfo)
            .unwrap();
        let meta = sfo.as_slice();
        for (entries, kind) in [
            (
                vec![("original-images/sdimg_SAVEDATASARC0003", story)],
                None,
            ),
            (vec![("SARC0003", story)], None),
            (
                vec![
                    ("SARC0003", story),
                    ("sce_sys/param.sfo", meta),
                    ("chives.dat", b"save companion"),
                ],
                Some(ExportKind::SinglePackage),
            ),
            (
                vec![("slot/SARC0003", story), ("slot/sce_sys/param.sfo", meta)],
                Some(ExportKind::OtherWorkspace),
            ),
            (
                vec![
                    ("sdimg_SAVEDATASARC0003/SARC0003", story),
                    ("sdimg_SAVEDATASARC0003/sce_sys/param.sfo", meta),
                    (
                        "sdimg_SAVEDATASARC0003/chives.json",
                        br#"{"encrypted_name":"sdimg_SAVEDATASARC0003"}"#,
                    ),
                ],
                Some(ExportKind::SinglePackage),
            ),
            (
                vec![
                    ("SARC0003", story),
                    ("sce_sys/param.sfo", meta),
                    ("other/sce_sys/param.sfo", meta),
                ],
                Some(ExportKind::OtherWorkspace),
            ),
            (
                vec![
                    ("SARC0003", story),
                    ("sce_sys/param.sfo", meta),
                    ("sdimg_SAVEDATASARC0004", b"protected sibling"),
                ],
                Some(ExportKind::OtherWorkspace),
            ),
            (
                vec![("SARC0003", story), ("sce_sys/param.sfo", b"bad sidecar")],
                Some(ExportKind::OtherWorkspace),
            ),
            (
                vec![
                    ("SARC0003", b"JSAV\x03\0\0\0invalid"),
                    ("sce_sys/param.sfo", meta),
                ],
                None,
            ),
            (
                vec![
                    ("slot/SARC0003", story),
                    ("slot/sce_sys/param.sfo", meta),
                    ("other/memory.dat", story),
                    ("other/sce_sys/param.sfo", meta),
                ],
                Some(ExportKind::CompleteSet),
            ),
        ] {
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            for (name, bytes) in entries {
                zip.start_file(name, SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
            assert_eq!(readable_kind(&path).ok(), kind);
        }
    }
}
