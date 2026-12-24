//! A message and a small log when VIce stops, instead of a window that vanishes.
use std::{panic::PanicHookInfo, path::PathBuf, sync::atomic::{AtomicBool, Ordering}};

const LOG: &str = "vice-crash.txt";

/// Call once from the thread that draws the window. Trouble on a background
/// thread is logged only, because its own page reports it.
pub(crate) fn install() {
    static SHOWN: AtomicBool = AtomicBool::new(false);
    let window = std::thread::current().id();
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let saved = store(&note(info));
        if std::thread::current().id() == window && !SHOWN.swap(true, Ordering::SeqCst) {
            show(&closing_text(saved));
        }
    }));
}

pub(crate) fn window_failed(error: &str) {
    let saved = store(&entry("The window could not open", error));
    show(&format!(
        "VIce couldn\u{2019}t open its window. Update your graphics driver, then try again.\n\n{}",
        log_line(saved)
    ));
}

fn note(info: &PanicHookInfo) -> String {
    let text = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "No message".into());
    let place = info.location().map_or_else(|| "unknown place".into(), |l| format!("{}:{}", l.file(), l.line()));
    entry(&place, &text)
}

fn entry(place: &str, text: &str) -> String {
    format!("{}  VIce Studio {}\r\n{place}\r\n{text}\r\n\r\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), env!("CARGO_PKG_VERSION"))
}

fn closing_text(saved: Option<PathBuf>) -> String {
    format!("VIce ran into a problem and has to close.\n\n\
        The save you opened was not changed. Edits you haven\u{2019}t exported are lost.\n\n{}", log_line(saved))
}

fn log_line(saved: Option<PathBuf>) -> String {
    match saved {
        Some(path) => format!("Details are in:\n{}\n\nCheck it for private file names before you share it.", path.display()),
        None => "The details could not be saved.".into(),
    }
}

/// Beside the app, or in the temp folder when that one is read-only.
fn store(text: &str) -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name(LOG));
    beside.into_iter().chain([std::env::temp_dir().join(LOG)]).find(|p| add(p, text).is_ok())
}

fn add(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    // Start over once the file gets long.
    let long = std::fs::metadata(path).is_ok_and(|m| m.len() > 256 * 1024);
    let mut file = std::fs::OpenOptions::new().create(true).write(true).append(!long).truncate(long).open(path)?;
    file.write_all(text.as_bytes())
}

#[cfg(windows)]
fn show(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("VIce Studio"));
    // On its own thread, so the stopped window gets no more events.
    let _ = std::thread::Builder::new().spawn(move || unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }).map(|t| t.join());
}

#[cfg(not(windows))]
fn show(text: &str) {
    eprintln!("{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_log_keeps_earlier_notes_and_starts_over_when_long() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOG);
        add(&path, &entry("one.rs:1", "first")).unwrap();
        add(&path, &entry("two.rs:2", "second")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("one.rs:1\r\nfirst") && text.contains("two.rs:2\r\nsecond") && text.contains(env!("CARGO_PKG_VERSION")));
        add(&path, &"x".repeat(300 * 1024)).unwrap();
        add(&path, "fresh").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fresh");
    }

    #[test]
    fn crash_message_says_what_happened_to_the_save() {
        let text = closing_text(Some(PathBuf::from(LOG)));
        assert!(text.contains("was not changed") && text.contains("lost") && text.contains(LOG));
        assert!(closing_text(None).contains("could not be saved"));
    }

    /// Opens the real message box. Run by hand.
    #[test]
    #[ignore]
    fn crash_box_by_hand() {
        install();
        let _ = std::thread::spawn(|| panic!("background test")).join();
        panic!("window test");
    }
}
