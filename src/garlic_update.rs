//! Checks GitHub for a newer GarlicTransfer and starts its own installer.
//! Nothing runs until the user presses a button. The download has to match the
//! size and SHA-256 that GitHub lists for the release.
use eframe::egui::{RichText, Ui};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender, TryRecvError}},
    time::Duration,
};

type Res<T> = Result<T, String>;
type Version = [u32; 3];
const LATEST: &str = "/repos/earthonion/GarlicTransfer/releases/latest";
const FILES: &str = "/earthonion/GarlicTransfer/releases/download/";
const OFFLINE: &str = "GitHub did not answer. Check your connection and try again.";
const ODD: &str = "GitHub\u{2019}s answer was not what VIce expected. Update from the GarlicTransfer page instead.";
const STOPPED: &str = "Stopped.";
const MAX: u64 = 400 << 20;

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: Version,
    path: String,
    size: u64,
    sha256: String,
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

fn release(body: &[u8]) -> Option<Release> {
    let doc: serde_json::Value = serde_json::from_slice(body).ok()?;
    if doc["draft"] != false || doc["prerelease"] != false {
        return None;
    }
    let tag = doc["tag_name"].as_str()?;
    let version = version(tag)?;
    let name = format!("GarlicTransfer.Setup.{}.exe", text(version));
    let asset = doc["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str())?;
    let path = format!("{FILES}{tag}/{name}");
    let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    let size = asset["size"].as_u64().filter(|s| (1..=MAX).contains(s))?;
    (asset["browser_download_url"].as_str()? == format!("https://github.com{path}")
        && sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| Release { version, path, size, sha256: sha256.to_ascii_lowercase() })
}

/// GitHub hands release files over to its own download hosts.
fn next_host(location: &str) -> Option<(String, String)> {
    let (host, path) = location.strip_prefix("https://")?.split_once('/')?;
    let plain = host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    (plain && host.ends_with(".githubusercontent.com")).then(|| (host.to_owned(), format!("/{path}")))
}

struct Page {
    code: u32,
    location: Option<String>,
}

/// One HTTPS GET. No cookies, sign-in or automatic redirects.
fn get(host: &str, path: &str, limit: u64, mut take: impl FnMut(&[u8]) -> Res<()>) -> Res<Page> {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::Networking::WinHttp::*, core::w};
    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    let open = |raw: *mut std::ffi::c_void| if raw.is_null() { Err(OFFLINE.to_owned()) } else { Ok(Handle(raw)) };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (host, path) = (wide(host), wide(path));
    unsafe {
        let session = open(WinHttpOpen(w!("VIceStudio"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        if WinHttpSetTimeouts(session.0, 5000, 8000, 30000, 30000) == 0 {
            return Err(OFFLINE.into());
        }
        let server = open(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let request = open(WinHttpOpenRequest(server.0, w!("GET"), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4) == 0
            || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(OFFLINE.into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        if WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut code).cast(), &mut n, null_mut()) == 0 {
            return Err(OFFLINE.into());
        }
        if (300..400).contains(&code) {
            let mut to = vec![0u16; 8192];
            let mut bytes = (to.len() * 2) as u32;
            let found = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, null(), to.as_mut_ptr().cast(), &mut bytes, null_mut()) != 0;
            let location = found.then(|| String::from_utf16_lossy(&to[..bytes as usize / 2]));
            return Ok(Page { code, location });
        }
        if code == 200 {
            let (mut buf, mut total) = (vec![0u8; 64 << 10], 0u64);
            loop {
                if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(OFFLINE.into());
                }
                if n == 0 {
                    break;
                }
                total += u64::from(n);
                if total > limit {
                    return Err(ODD.into());
                }
                take(&buf[..n as usize])?;
            }
        }
        Ok(Page { code, location: None })
    }
}

fn latest() -> Res<Release> {
    let mut body = Vec::new();
    let page = get("api.github.com", LATEST, 2 << 20, |b| {
        body.extend_from_slice(b);
        Ok(())
    })?;
    match page.code {
        200 => release(&body).ok_or_else(|| ODD.into()),
        403 | 429 => Err("GitHub is limiting requests from this connection. Try again in an hour.".into()),
        code => Err(format!("GitHub returned HTTP {code}. Try again later.")),
    }
}

fn matches(path: &Path, release: &Release) -> bool {
    let hash = || -> std::io::Result<String> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() != release.size {
            return Ok(String::new());
        }
        let (mut digest, mut buf) = (Sha256::new(), vec![0u8; 1 << 20]);
        loop {
            match file.read(&mut buf)? {
                0 => return Ok(format!("{:x}", digest.finalize())),
                n => digest.update(&buf[..n]),
            }
        }
    };
    hash().is_ok_and(|h| h == release.sha256)
}

fn download(release: &Release, dir: &Path, stop: &AtomicBool, mut progress: impl FnMut(u64)) -> Res<PathBuf> {
    let disk = |e: std::io::Error| format!("The download could not be saved. {e}");
    fs::create_dir_all(dir).map_err(disk)?;
    let mut file = tempfile::Builder::new().prefix("part-").tempfile_in(dir).map_err(disk)?;
    let (mut host, mut path) = ("github.com".to_owned(), release.path.clone());
    let mut got = 0u64;
    for _ in 0..4 {
        let page = get(&host, &path, release.size, |b| {
            if stop.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
            file.write_all(b).map_err(disk)?;
            got += b.len() as u64;
            progress(got);
            Ok(())
        })?;
        match (page.code, page.location) {
            (200, _) => {
                file.flush().map_err(disk)?;
                if !matches(file.path(), release) {
                    return Err("The download does not match GitHub\u{2019}s checksum, so VIce deleted it. Try again.".into());
                }
                let target = dir.join(format!("GarlicTransfer.Setup.{}.exe", text(release.version)));
                file.persist(&target).map_err(|e| disk(e.error))?;
                return Ok(target);
            }
            (300..400, Some(to)) => (host, path) = next_host(&to).ok_or(ODD)?,
            (code, _) => return Err(format!("GitHub returned HTTP {code}. Try again later.")),
        }
    }
    Err(ODD.into())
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
                ui.label(format!("{} of {} MB", got >> 20, r.size >> 20));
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
                .on_hover_text(format!("{} MB from GarlicTransfer\u{2019}s GitHub page. You start the installer afterwards.", r.size >> 20))
                .clicked()
            {
                self.got = Some(0);
                self.start(move |tx, stop| {
                    let dir = std::env::temp_dir().join("vice-garlic-update");
                    let mut shown = 0;
                    download(&r, &dir, stop, |n| {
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
        if !matches(setup, release) {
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

    fn answer(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut doc = serde_json::json!({"tag_name": "v0.4.31", "draft": false, "prerelease": false, "assets": [
            {"name": "GarlicTransfer.Portable.0.4.31.exe", "size": 5, "digest": format!("sha256:{}", "b".repeat(64)), "browser_download_url": "https://github.com/x"},
            {"name": "GarlicTransfer.Setup.0.4.31.exe", "size": 7, "digest": format!("sha256:{}", "a".repeat(64)),
             "browser_download_url": "https://github.com/earthonion/GarlicTransfer/releases/download/v0.4.31/GarlicTransfer.Setup.0.4.31.exe"}]});
        edit(&mut doc);
        doc.to_string().into_bytes()
    }

    #[test]
    fn garlic_update_reads_only_the_expected_installer() {
        let r = release(&answer(|_| {})).unwrap();
        assert_eq!((r.version, r.size), ([0, 4, 31], 7));
        assert!(release(&answer(|d| d["prerelease"] = true.into())).is_none());
        assert!(release(&answer(|d| d["assets"][1]["digest"] = serde_json::Value::Null)).is_none());
        assert!(release(&answer(|d| d["assets"][1]["size"] = (MAX + 1).into())).is_none());
        assert!(release(&answer(|d| d["assets"][1]["browser_download_url"] = "https://example.com/GarlicTransfer.Setup.0.4.31.exe".into())).is_none());
        assert!(release(&answer(|d| d["tag_name"] = "v0.4.31/../x".into())).is_none());
        assert!(release(b"no").is_none());
    }

    #[test]
    fn garlic_update_compares_versions_by_number() {
        assert!(version("v0.4.31") > version("0.4.9.0"));
        assert_eq!(version("0.4.30.0"), Some([0, 4, 30]));
        for bad in ["", "0.4", "0.4.x", "0.4.30.7", "0.4.30-beta"] {
            assert_eq!(version(bad), None, "{bad}");
        }
    }

    #[test]
    fn garlic_update_follows_github_download_hosts_only() {
        assert_eq!(next_host("https://release-assets.githubusercontent.com/a?b=c"),
            Some(("release-assets.githubusercontent.com".into(), "/a?b=c".into())));
        for bad in ["http://release-assets.githubusercontent.com/a", "https://evil.com/.githubusercontent.com/a",
            "https://me@x.githubusercontent.com/a", "https://githubusercontent.com.evil.com/a"] {
            assert_eq!(next_host(bad), None, "{bad}");
        }
    }

    #[test]
    fn garlic_update_refuses_a_changed_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup.exe");
        fs::write(&path, b"garlic!").unwrap();
        let mut r = release(&answer(|_| {})).unwrap();
        assert!(!matches(&path, &r));
        r.sha256 = format!("{:x}", Sha256::digest(b"garlic!"));
        assert!(matches(&path, &r));
        fs::write(&path, b"garlic?").unwrap();
        assert!(!matches(&path, &r));
    }

    /// Asks the real GitHub. Downloads nothing.
    #[test]
    #[ignore]
    fn garlic_update_reads_the_live_release() {
        let r = latest().unwrap();
        assert!(r.version >= [0, 4, 31], "{r:?}");
        let page = get("github.com", &r.path, r.size, |_| Ok(())).unwrap();
        assert!((300..400).contains(&page.code) && next_host(&page.location.unwrap()).is_some());
        if let Some(exe) = std::env::var_os("VICE_GARLIC_CLIENT") {
            assert!(installed(Path::new(&exe)).unwrap() >= [0, 4, 0]);
        }
    }
}
