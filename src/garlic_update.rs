//! Checks GitHub for a newer GarlicTransfer and starts its own installer.
//! Nothing runs until the user presses a button. The download has to match the
//! size and SHA-256 that GitHub lists for the release.
use crate::github_release::{self as github, Asset, Res};
use eframe::egui::{RichText, Ui};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender, TryRecvError}},
    time::Duration,
};

type Version = [u32; 3];
const REPO: &str = "earthonion/GarlicTransfer";
const MAX: u64 = 400 << 20;

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: Version,
    file: Asset,
}

fn version(text: &str) -> Option<Version> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    // Windows adds a fourth number, always 0 here.
    parts.all(|p| p == Some(0)).then_some(found)
}
fn text(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

fn release(doc: &serde_json::Value) -> Option<Release> {
    if doc["draft"] != false || doc["prerelease"] != false {
        return None;
    }
    let version = version(doc["tag_name"].as_str()?)?;
    let file = github::asset(doc, REPO, &format!("GarlicTransfer.Setup.{}.exe", text(version)), MAX)?;
    Some(Release { version, file })
}

fn latest() -> Res<Release> {
    release(&github::api(&format!("/repos/{REPO}/releases/latest"))?).ok_or_else(|| github::ODD.into())
}

/// The version Windows shows in the file's properties.
fn installed(exe: &Path) -> Option<Version> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let name: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        // Eight-byte steps keep the block aligned.
        let mut data = vec![0u64; (size as usize).div_ceil(8)];
        let (mut info, mut len) = (std::ptr::null_mut(), 0u32);
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0
            || VerQueryValueW(data.as_ptr().cast(), windows_sys::core::w!("\\"), &mut info, &mut len) == 0
            || info.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let v = &*info.cast::<VS_FIXEDFILEINFO>();
        Some([v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xffff, v.dwFileVersionLS >> 16])
    }
}

/// Windows does not open a running program for writing.
fn running(exe: &Path) -> bool {
    const IN_USE: i32 = 32;
    fs::OpenOptions::new().append(true).open(exe).is_err_and(|e| e.raw_os_error() == Some(IN_USE))
}

enum Note {
    Latest(Release),
    Got(u64),
    Ready(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub(super) struct Updater {
    exe: Option<(PathBuf, Option<Version>)>,
    latest: Option<Release>,
    work: Option<Receiver<Note>>,
    stop: Arc<AtomicBool>,
    got: Option<u64>,
    ready: Option<PathBuf>,
    started: bool,
    note: String,
}

impl Drop for Updater {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Updater {
    fn start(&mut self, job: impl FnOnce(&Sender<Note>, &AtomicBool) -> Res<Note> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        self.work = Some(rx);
        self.note.clear();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let note = job(&tx, &stop).unwrap_or_else(Note::Failed);
            let _ = tx.send(note);
        });
    }

    fn poll(&mut self, ui: &Ui) {
        let Some(rx) = &self.work else { return };
        loop {
            match rx.try_recv() {
                Ok(Note::Got(n)) => {
                    self.got = Some(n);
                    continue;
                }
                Ok(Note::Latest(r)) => self.latest = Some(r),
                Ok(Note::Ready(path)) => self.ready = Some(path),
                Ok(Note::Failed(e)) => self.note = e,
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                    return;
                }
                Err(_) => {}
            }
            self.work = None;
            self.got = None;
            return;
        }
    }

    fn newer(&self) -> Option<&Release> {
        let have = self.exe.as_ref()?.1?;
        self.latest.as_ref().filter(|r| r.version > have)
    }

    /// Draws the line for the app at `exe`. True when that app was just replaced.
    pub(super) fn show(&mut self, ui: &mut Ui, exe: &Path, busy: bool) -> bool {
        self.poll(ui);
        let mut replaced = false;
        if self.exe.as_ref().is_none_or(|(p, _)| p != exe) {
            self.exe = Some((exe.to_owned(), installed(exe)));
        } else if self.started {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            let now = installed(exe);
            if now.is_some() && self.exe.as_ref().is_some_and(|(_, v)| *v != now) {
                self.exe = Some((exe.to_owned(), now));
                self.started = false;
                self.ready = None;
                self.note = "GarlicTransfer is updated. VIce may ask before it uses a version it has not been tested with.".into();
                replaced = true;
            }
        }
        let have = self.exe.as_ref().and_then(|(_, v)| *v);
        if let Some(v) = have {
            ui.label(RichText::new(text(v)).weak());
        }
        if self.work.is_some() {
            ui.spinner();
            if let (Some(got), Some(r)) = (self.got, &self.latest) {
                ui.label(format!("{} of {} MB", got >> 20, r.file.size >> 20));
                if ui.small_button("Stop").clicked() {
                    self.stop.store(true, Ordering::Relaxed);
                }
            }
        } else if let (Some(path), Some(r)) = (self.ready.clone(), self.newer().cloned()) {
            let label = format!("Install {}", text(r.version));
            if ui.add_enabled(!busy, crate::studio_ui::primary(&label))
                .on_hover_text("Opens GarlicTransfer\u{2019}s own installer.")
                .on_disabled_hover_text("Wait for the current transfer to finish.")
                .clicked()
            {
                self.note = self.install(&path, &r, exe);
            }
        } else if let Some(r) = self.newer().cloned() {
            let label = format!("Download {}", text(r.version));
            if ui.add(crate::studio_ui::primary(&label))
                .on_hover_text(format!("{} MB from GarlicTransfer\u{2019}s GitHub page. You start the installer afterwards.", r.file.size >> 20))
                .clicked()
            {
                self.got = Some(0);
                self.start(move |tx, stop| {
                    let dir = std::env::temp_dir().join("vice-garlic-update");
                    let mut shown = 0;
                    github::download(&r.file, &dir, stop, |n| {
                        if n >> 20 > shown {
                            shown = n >> 20;
                            let _ = tx.send(Note::Got(n));
                        }
                    }).map(Note::Ready)
                });
            }
        } else if self.latest.is_some() && have.is_some() {
            ui.label("Up to date");
        } else if have.is_some() && ui.small_button("Check for update").on_hover_text("Asks GitHub for the newest GarlicTransfer.").clicked() {
            self.start(|_, _| latest().map(Note::Latest));
        }
        if !self.note.is_empty() {
            ui.label(crate::privacy::message(&self.note));
        }
        replaced
    }

    fn install(&mut self, setup: &Path, release: &Release, exe: &Path) -> String {
        if running(exe) {
            return "Close GarlicTransfer first, then press Install again.".into();
        }
        // It sat in the temp folder, so check it once more.
        if !github::matches(setup, &release.file) {
            self.ready = None;
            return "The downloaded installer changed. Download it again.".into();
        }
        match std::process::Command::new(setup).spawn() {
            Ok(_) => {
                self.started = true;
                "Finish the installer. Keep the same folder so VIce finds the new version.".into()
            }
            Err(e) => format!("The installer did not start. {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(edit: impl FnOnce(&mut serde_json::Value)) -> serde_json::Value {
        let mut doc = serde_json::json!({"tag_name": "v0.4.31", "draft": false, "prerelease": false, "assets": [
            {"name": "GarlicTransfer.Portable.0.4.31.exe", "size": 5, "digest": format!("sha256:{}", "b".repeat(64)), "browser_download_url": "https://github.com/x"},
            {"name": "GarlicTransfer.Setup.0.4.31.exe", "size": 7, "digest": format!("sha256:{}", "a".repeat(64)),
             "browser_download_url": "https://github.com/earthonion/GarlicTransfer/releases/download/v0.4.31/GarlicTransfer.Setup.0.4.31.exe"}]});
        edit(&mut doc);
        doc
    }

    #[test]
    fn garlic_update_reads_only_the_expected_installer() {
        let r = release(&answer(|_| {})).unwrap();
        assert_eq!((r.version, r.file.size), ([0, 4, 31], 7));
        assert!(release(&answer(|d| d["prerelease"] = true.into())).is_none());
        assert!(release(&answer(|d| d["assets"][1]["digest"] = serde_json::Value::Null)).is_none());
        assert!(release(&answer(|d| d["assets"][1]["size"] = (MAX + 1).into())).is_none());
        assert!(release(&answer(|d| d["assets"][1]["browser_download_url"] = "https://example.com/GarlicTransfer.Setup.0.4.31.exe".into())).is_none());
        assert!(release(&answer(|d| d["tag_name"] = "v0.4.31/../x".into())).is_none());
    }

    #[test]
    fn garlic_update_compares_versions_by_number() {
        assert!(version("v0.4.31") > version("0.4.9.0"));
        assert_eq!(version("0.4.30.0"), Some([0, 4, 30]));
        for bad in ["", "0.4", "0.4.x", "0.4.30.7", "0.4.30-beta"] {
            assert_eq!(version(bad), None, "{bad}");
        }
    }

    /// Asks the real GitHub. Downloads nothing.
    #[test]
    #[ignore]
    fn garlic_update_reads_the_live_release() {
        let r = latest().unwrap();
        assert!(r.version >= [0, 4, 31], "{r:?}");
        let page = github::get("github.com", &r.file.path, r.file.size, |_| Ok(())).unwrap();
        assert!((300..400).contains(&page.code) && github::next_host(&page.location.unwrap()).is_some());
        if let Some(exe) = std::env::var_os("VICE_GARLIC_CLIENT") {
            assert!(installed(Path::new(&exe)).unwrap() >= [0, 4, 0]);
        }
    }
}
