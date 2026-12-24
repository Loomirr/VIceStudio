//! Presentation only. Never change the path used for an export, validation or clipboard action.
use std::{cell::Cell, path::Path};

thread_local! {
    static MASK: Cell<bool> = const { Cell::new(true) };
}

pub(crate) fn enabled() -> bool {
    MASK.get()
}

pub(crate) fn settings(ui: &mut eframe::egui::Ui) {
    let mut on = enabled();
    if crate::studio_ui::switch(ui, &mut on, "Privacy mode", "Hides file names and folders. On again every time you start.").changed() {
        MASK.set(on);
    }
    ui.weak("File pickers, copied paths and GarlicTransfer can still show personal information.");
    ui.add_space(12.);
}

pub(crate) fn path(p: &Path) -> String {
    if enabled() {
        "Path hidden".into()
    } else {
        p.display().to_string()
    }
}

pub(crate) fn file(p: &Path) -> String {
    if enabled() {
        "File selected".into()
    } else {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) fn label<'a>(text: &'a str, fallback: &'a str) -> &'a str {
    if enabled() { fallback } else { text }
}

pub(crate) fn slot(name: &str) -> &str {
    if !enabled()
        || name == "memory.dat"
        || name
            .strip_prefix("SARC")
            .is_some_and(|id| id.len() == 4 && id.bytes().all(|b| b.is_ascii_digit()))
    {
        name
    } else {
        "Story slot"
    }
}

pub(crate) fn message(text: &str) -> &str {
    if enabled()
        && (text.contains('\\')
            || text.contains(":/")
            || text.starts_with('/')
            || text.contains(" /Users/")
            || text.contains(" /home/"))
    {
        "File details hidden. Turn off Privacy mode in Settings to inspect them."
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_paths_and_untrusted_labels_but_keeps_slot_ids() {
        let p = Path::new("D:/Example/PrivateName.zip");
        assert!(enabled());
        assert_eq!(path(p), "Path hidden");
        assert_eq!(file(p), "File selected");
        for text in ["SARC0004", "memory.dat"] {
            assert_eq!(slot(text), text);
        }
        for text in ["SARC0004/person", "private.jsav", "SARC00x4"] {
            assert_eq!(slot(text), "Story slot");
        }
        for text in [
            r"Read error C:\personal\save",
            r"\\server\share",
            "D:/Example/PrivateName.zip",
        ] {
            assert_ne!(message(text), text);
        }
        assert_eq!(message("Choose a slot."), "Choose a slot.");
        MASK.set(false);
        assert_eq!(path(p), "D:/Example/PrivateName.zip");
        assert_eq!(file(p), "PrivateName.zip");
        assert_eq!(slot("private.jsav"), "private.jsav");
        MASK.set(true);
    }
}
