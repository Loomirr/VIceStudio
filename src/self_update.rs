//! Updates VIce from its own GitHub releases, only when the user asks.
//! The new version is unpacked beside the app and has to start before it takes over.
//! Only program files are replaced. Settings, artwork and previews are never touched.
use crate::github_release::{self as github, Asset, Res};
use eframe::egui::{self, RichText, Ui};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender, TryRecvError}},
    time::{Duration, Instant},
};

const REPO: &str = "Loomirr/VIceStudio";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "vice-studio.exe";
const FILES: [&str; 6] = ["LICENSE", "NOTICE", "THIRD-PARTY.txt", "README.md", "CREDITS.md", "CHANGELOG.md"];
const FOLDERS: [&str; 2] = ["assets", "notices"];
const MAX_ZIP: u64 = 600 << 20;
const MAX_UNPACKED: u64 = 1 << 30;

/// Prints the version, so an update can check a new EXE before using it.
pub(crate) const VERSION_ARG: &str = "--version";
pub(crate) fn version_line() -> String {
    format!("VIce Studio {CURRENT}")
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}
/// Ordered the usual way: 1.0.0-rc.2 is newer than -rc.1 and older than 1.0.0.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    number: [u32; 3],
    finished: bool,
    early: Vec<Part>,
}

fn version(text: &str) -> Option<Version> {
    let (number, early) = text.split_once('-').map_or((text, None), |(n, e)| (n, Some(e)));
    let mut parts = number.split('.').map(|p| p.parse().ok());
    let number = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() {
        return None;
    }
    let part = |p: &str| (!p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| p.parse().map_or_else(|_| Part::Word(p.into()), Part::Number));
    let early = early.map_or(Some(vec![]), |e| e.split('.').map(part).collect())?;
    Some(Version { number, finished: early.is_empty(), early })
}

#[derive(Clone, Debug, PartialEq)]
struct Release {
    name: String,
    version: Version,
    file: Asset,
}

fn release(doc: &serde_json::Value) -> Option<Release> {
    let name = doc["tag_name"].as_str()?.strip_prefix('v')?;
    let version = version(name)?;
    let file = github::asset(doc, REPO, &format!("VIce-Studio-v{name}-Windows-x64.zip"), MAX_ZIP)?;
    Some(Release { name: name.into(), version, file })
}

/// The newest release. Test versions are offered only to someone already on one.
fn newest(list: &serde_json::Value, have: &Version) -> Option<Release> {
    list.as_array()?.iter()
        .filter(|d| d["draft"] == false && (d["prerelease"] == false || !have.finished))
        .filter_map(release)
        .filter(|r| r.version.finished || !have.finished)
        .max_by(|a, b| a.version.cmp(&b.version))
}

struct Place {
    exe: PathBuf,
    root: PathBuf,
}
impl Place {
    fn here() -> Option<Self> {
        Self::of(std::env::current_exe().ok()?)
    }
    fn of(exe: PathBuf) -> Option<Self> {
        let root = exe.parent()?.to_owned();
        Some(Self { exe, root })
    }
    fn work(&self) -> PathBuf {
        self.root.join("vice-update")
    }
    fn new(&self) -> PathBuf {
        self.work().join("new")
    }
    fn previous(&self) -> PathBuf {
        self.work().join("previous")
    }
    /// There while a new version starts. The new version removes it.
    fn starting(&self) -> PathBuf {
        self.work().join("starting")
    }
    fn previous_version(&self) -> Option<String> {
        let name = fs::read_to_string(self.previous().join("version.txt")).ok()?;
        (version(&name).is_some() && self.previous().join(EXE).is_file()).then_some(name)
    }
}

fn disk(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        return "VIce can\u{2019}t change files in its own folder. Close other VIce windows, or move the folder somewhere like Documents.".into();
    }
    format!("The update could not be saved. {e}")
}
fn clear(dir: &Path) -> Res<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(disk(e)),
        _ => Ok(()),
    }
}

/// The program files an update may replace.
fn allowed(rel: &Path) -> bool {
    let parts: Option<Vec<&str>> = rel.components().map(|c| match c {
        Component::Normal(n) => n.to_str().filter(|n| !n.contains(':')),
        _ => None,
    }).collect();
    match parts.as_deref() {
        Some([one]) => *one == EXE || FILES.contains(one),
        Some([first, ..]) => FOLDERS.contains(first),
        _ => false,
    }
}

/// Unpacks the program files into `dir`. The ZIP may keep them in one folder.
fn unpack(zip: &Path, dir: &Path) -> Res<()> {
    let bad = |_| "The download is not a VIce Studio ZIP.".to_owned();
    let mut archive = zip::ZipArchive::new(fs::File::open(zip).map_err(disk)?).map_err(bad)?;
    let mut roots = archive.file_names()
        .filter_map(|n| n.strip_suffix(EXE))
        .filter(|p| p.is_empty() || (p.ends_with('/') && p.matches('/').count() == 1))
        .map(str::to_owned);
    let (Some(root), None) = (roots.next(), roots.next()) else {
        return Err("The download is not a VIce Studio ZIP.".into());
    };
    drop(roots);
    clear(dir)?;
    let mut left = MAX_UNPACKED;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(bad)?;
        let Some(path) = entry.enclosed_name() else { continue };
        let Ok(rel) = path.strip_prefix(&root) else { continue };
        if !entry.is_file() || !allowed(rel) {
            continue;
        }
        let to = dir.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(disk)?;
        let mut file = fs::File::create(&to).map_err(disk)?;
        let n = std::io::copy(&mut entry.take(left + 1), &mut file).map_err(disk)?;
        left = left.checked_sub(n).ok_or("The download is larger than VIce expected.")?;
        file.sync_all().map_err(disk)?;
    }
    Ok(())
}

fn finish(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Starts the EXE just to ask for its version.
fn answers(exe: &Path, name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let Ok(mut child) = Command::new(exe).arg(VERSION_ARG).stdin(Stdio::null()).stdout(Stdio::piped())
        .stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn() else { return false };
    let good = finish(&mut child, Duration::from_secs(60)).is_some_and(|s| s.success());
    let mut said = String::new();
    good && child.stdout.take().is_some_and(|out| out.take(200).read_to_string(&mut said).is_ok())
        && said.trim() == format!("VIce Studio {name}")
}

/// Virus scanners can hold a new file for a moment.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to.parent().unwrap_or(to))?;
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(_) if tries < 10 && from.exists() => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(150));
            }
            done => return done,
        }
    }
}

fn program_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let (mut found, mut folders) = (vec![], vec![dir.to_owned()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) && allowed(rel) {
                found.push(rel.to_owned());
            }
        }
    }
    // The app goes last, so the folder has one until the final step.
    found.sort_by_key(|p| p == Path::new(EXE));
    Ok(found)
}

/// Every rename so far, so a failed update can be taken back.
#[derive(Default)]
struct Moves(Vec<(PathBuf, PathBuf)>);
impl Moves {
    fn go(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        rename(from, to)?;
        self.0.push((from.to_owned(), to.to_owned()));
        Ok(())
    }
    fn undo(self) -> Res<()> {
        let mut failed = false;
        for (from, to) in self.0.into_iter().rev() {
            failed |= rename(&to, &from).is_err();
        }
        if failed {
            return Err("Some files could not be put back. Your previous version is in the vice-update folder.".into());
        }
        Ok(())
    }
}

/// Puts the files from `new` in place and keeps the ones they replace in `previous`.
/// Windows lets a running program be renamed, so VIce can stay open for this.
fn swap(place: &Place, have: &str) -> Res<Moves> {
    let (new, previous) = (place.new(), place.previous());
    let files = program_files(&new).map_err(disk)?;
    if files.last().is_none_or(|f| f != Path::new(EXE)) {
        return Err("The update is incomplete. Download it again.".into());
    }
    // A window still running the kept version stops this before anything moves.
    match fs::remove_file(previous.join(EXE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err("Close your other VIce windows first.".into()),
        _ => clear(&previous)?,
    }
    let mut moves = Moves::default();
    let result = (|| {
        for rel in &files {
            let target = if rel == Path::new(EXE) { place.exe.clone() } else { place.root.join(rel) };
            if target.exists() {
                moves.go(&target, &previous.join(rel))?;
            }
            moves.go(&new.join(rel), &target)?;
        }
        fs::write(previous.join("version.txt"), have)
    })();
    match result {
        Ok(()) => Ok(moves),
        Err(e) => {
            moves.undo()?;
            Err(disk(e))
        }
    }
}

/// Swaps, starts the other version and waits for its window. Puts everything back if it never shows.
fn switch(place: &Place, have: &str, name: &str, limit: Duration) -> Res<Child> {
    if !answers(&place.new().join(EXE), name) {
        return Err(format!("VIce Studio {name} did not start on this PC, so nothing was changed."));
    }
    let moves = swap(place, have)?;
    let back = |moves: Moves| -> Res<Child> {
        let _ = fs::remove_file(place.starting());
        moves.undo()?;
        let _ = fs::remove_file(place.previous().join("version.txt"));
        Err(format!("VIce Studio {name} did not open, so VIce put {have} back."))
    };
    if fs::write(place.starting(), name).is_err() {
        return back(moves);
    }
    let Ok(mut child) = Command::new(&place.exe).current_dir(&place.root).spawn() else { return back(moves) };
    let end = Instant::now() + limit;
    while place.starting().exists() {
        if Instant::now() > end || !matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
            return back(moves);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = clear(&place.new());
    Ok(child)
}

/// Takes the kept version back. The current one is kept instead.
fn go_back(place: &Place, have: &str, name: &str, limit: Duration) -> Res<Child> {
    clear(&place.new())?;
    rename(&place.previous(), &place.new()).map_err(|_| "Close your other VIce windows first.")?;
    switch(place, have, name, limit).inspect_err(|_| {
        // Still there to go back to later.
        if clear(&place.previous()).is_ok() && rename(&place.new(), &place.previous()).is_ok() {
            let _ = fs::write(place.previous().join("version.txt"), name);
        }
    })
}

/// Tells the version that started this one that its window is up.
pub(crate) fn opened(ctx: &egui::Context) {
    static TOLD: AtomicBool = AtomicBool::new(false);
    if TOLD.load(Ordering::Relaxed) {
        return;
    }
    // The first frames have been drawn by now.
    if ctx.cumulative_pass_nr() < 3 {
        ctx.request_repaint();
    } else {
        TOLD.store(true, Ordering::Relaxed);
        if let Some(place) = Place::here() {
            let _ = fs::remove_file(place.starting());
        }
    }
}

enum Note {
    Checked(Option<Release>),
    Got(u64),
    Unpacking,
    Ready,
    Opened,
    Failed(String),
}

#[derive(Default)]
pub(crate) struct Updater {
    /// Filled on the first look, `None` inside when nothing is kept.
    previous: Option<Option<String>>,
    checked: bool,
    latest: Option<Release>,
    work: Option<Receiver<Note>>,
    stop: Arc<AtomicBool>,
    doing: String,
    downloading: bool,
    ready: bool,
    opened: bool,
    note: String,
}

impl Drop for Updater {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Updater {
    fn start(&mut self, doing: String, job: impl FnOnce(&Place, &Sender<Note>, &AtomicBool) -> Res<Note> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        self.work = Some(rx);
        self.doing = doing;
        self.note.clear();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let note = Place::here().ok_or_else(|| "VIce could not find its own folder.".to_owned())
                .and_then(|place| job(&place, &tx, &stop))
                .unwrap_or_else(Note::Failed);
            let _ = tx.send(note);
        });
    }

    /// True once, when the other version is open.
    pub(crate) fn poll(&mut self, ctx: &egui::Context) -> bool {
        let Some(rx) = &self.work else { return false };
        loop {
            match rx.try_recv() {
                Ok(Note::Got(n)) => {
                    let all = self.latest.as_ref().map_or(0, |r| r.file.size);
                    self.doing = format!("{} of {} MB", n >> 20, all >> 20);
                    continue;
                }
                Ok(Note::Unpacking) => {
                    self.downloading = false;
                    self.doing = "Checking the new version".into();
                    continue;
                }
                Ok(Note::Checked(r)) => (self.checked, self.latest) = (true, r),
                Ok(Note::Ready) => self.ready = true,
                Ok(Note::Opened) => self.opened = true,
                Ok(Note::Failed(e)) => {
                    self.note = e;
                    self.ready = false;
                    self.previous = None;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return false;
                }
                Err(_) => {}
            }
            self.work = None;
            self.downloading = false;
            return self.opened;
        }
    }

    /// `wait` says why VIce can't restart right now.
    pub(crate) fn show(&mut self, ui: &mut Ui, wait: Option<&str>) {
        let previous = self.previous.get_or_insert_with(|| Place::here().and_then(|p| p.previous_version())).clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("VIce Studio {CURRENT}"));
            if self.opened {
                ui.weak("The other version is open. You can close this window.");
                return;
            }
            if self.work.is_some() {
                ui.spinner();
                ui.label(&self.doing);
                if self.downloading && ui.small_button("Stop").clicked() {
                    self.stop.store(true, Ordering::Relaxed);
                }
                return;
            }
            let newer = self.latest.clone().filter(|r| version(CURRENT).is_some_and(|have| r.version > have));
            if let Some(r) = newer {
                if self.ready {
                    let button = ui.add_enabled(wait.is_none(), crate::studio_ui::primary("Restart to update"))
                        .on_hover_text(format!("Opens VIce Studio {} and closes this window.", r.name))
                        .on_disabled_hover_text(wait.unwrap_or_default());
                    if button.clicked() {
                        self.start(format!("Opening {}", r.name), move |place, _, _| {
                            switch(place, CURRENT, &r.name, Duration::from_secs(90)).map(|_| Note::Opened)
                        });
                    } else if let Some(why) = wait {
                        ui.weak(why);
                    }
                    return;
                }
                let page = format!("https://github.com/{REPO}/releases/tag/v{}", r.name);
                if ui.add(crate::studio_ui::primary(&format!("Download {}", r.name)))
                    .on_hover_text(format!("{} MB from VIce\u{2019}s GitHub page.", r.file.size >> 20))
                    .clicked()
                {
                    self.start("Starting the download".into(), move |place, tx, stop| {
                        let mut shown = 0;
                        let zip = github::download(&r.file, &place.work(), stop, |n| {
                            if n >> 20 > shown {
                                shown = n >> 20;
                                let _ = tx.send(Note::Got(n));
                            }
                        })?;
                        let _ = tx.send(Note::Unpacking);
                        let unpacked = unpack(&zip, &place.new());
                        let _ = fs::remove_file(&zip);
                        unpacked?;
                        if !answers(&place.new().join(EXE), &r.name) {
                            clear(&place.new())?;
                            return Err(format!("VIce Studio {} did not start on this PC, so nothing was changed.", r.name));
                        }
                        Ok(Note::Ready)
                    });
                    self.downloading = true;
                }
                ui.hyperlink_to("What\u{2019}s new", page);
            } else if self.checked {
                ui.weak("Up to date");
            } else if ui.button("Check for update").on_hover_text("Asks GitHub for the newest VIce Studio.").clicked() {
                self.start("Asking GitHub".into(), |_, _, _| {
                    let have = version(CURRENT).ok_or(github::ODD)?;
                    let list = github::api(&format!("/repos/{REPO}/releases?per_page=20"))?;
                    Ok(Note::Checked(newest(&list, &have)))
                });
            }
            if let Some(name) = previous
                && ui.add_enabled(wait.is_none(), egui::Button::new(format!("Go back to {name}")).small())
                    .on_hover_text("Swaps the two versions. Your settings stay.")
                    .on_disabled_hover_text(wait.unwrap_or_default())
                    .clicked()
            {
                self.start(format!("Opening {name}"), move |place, _, _| {
                    go_back(place, CURRENT, &name, Duration::from_secs(90)).map(|_| Note::Opened)
                });
            }
        });
        if !self.note.is_empty() {
            ui.label(crate::privacy::message(&self.note));
        }
        ui.label(RichText::new("Your settings and artwork stay. VIce keeps the version you had, so you can go back.").weak());
    }
}

#[cfg(test)]
#[path = "self_update_tests.rs"]
mod tests;
