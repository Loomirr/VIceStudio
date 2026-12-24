//! Read-only discovery. Keep the verified source handle and revalidate before editing.
use crate::{
    session::{Draft, Source},
    studio_ui::{self, ICE, Icon, PINK, SaveCard, dollars},
};
use chrono::{Local, TimeZone};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

#[derive(Default)]
pub(crate) struct List {
    sources: Vec<(Source, PathBuf)>,
    rows: Vec<Row>,
    skipped: usize,
    issues: Vec<String>,
    limited: bool,
}
struct Row {
    source: usize,
    slot: usize,
    title: String,
    time: String,
    date: Option<i64>,
    wallets: String,
    cash: Vec<(String, i64)>,
    fingerprint: String,
    icon: Option<Vec<u8>>,
}
fn scan(paths: Vec<PathBuf>, cancel: &AtomicBool) -> List {
    let mut list = List::default();
    let mut pending: VecDeque<_> = paths.into_iter().map(|path| (path, 0)).collect();
    let mut seen = HashSet::new();
    let mut bytes = 0u64;
    let mut pixels = 0;
    while let Some((path, depth)) = pending.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if seen.len() >= 4096 || list.rows.len() >= 128 {
            list.limited = true;
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            list.skipped += 1;
            continue;
        };
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            list.skipped += 1;
            continue;
        }
        if meta.is_symlink() {
            list.skipped += 1;
            continue;
        }
        let Ok(canonical) = fs::canonicalize(&path) else {
            list.skipped += 1;
            continue;
        };
        if !seen.insert(canonical) {
            continue;
        }
        if meta.is_dir() {
            if depth >= 8 {
                list.limited = true;
                continue;
            }
            if let Ok(children) = fs::read_dir(&path) {
                for entry in children.flatten() {
                    if pending.len() >= 4096 {
                        list.limited = true;
                        break;
                    }
                    pending.push_back((entry.path(), depth + 1));
                }
            } else {
                list.skipped += 1
            }
            continue;
        }
        if !meta.is_file() || !(16..=512 << 20).contains(&meta.len()) {
            list.skipped += 1;
            continue;
        }
        let mut magic = [0; 4];
        if fs::File::open(&path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_err()
            || !(magic == *b"JSAV" || magic == *b"PK\x03\x04")
        {
            list.skipped += 1;
            continue;
        }
        bytes += meta.len();
        if bytes > 2 << 30 {
            list.limited = true;
            break;
        }
        let source = match Source::open(&path) {
            Ok(s) => s,
            Err(e) => {
                list.reject(&path, &e);
                continue;
            }
        };
        let si = list.sources.len();
        let before = list.rows.len();
        for (slot, meta) in source.package.slots.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if list.rows.len() >= 128 || slot >= 32 {
                list.limited = true;
                break;
            }
            let draft = match Draft::load(&source, slot) {
                Ok(d) => d,
                Err(e) => {
                    list.reject(&path, &e);
                    continue;
                }
            };
            let cash = draft.save.wallets();
            let wallets = cash
                .iter()
                .map(|(name, n)| format!("{name} {}", dollars(*n)))
                .collect::<Vec<_>>()
                .join("    ");
            let time = meta
                .timestamp
                .and_then(|t| Local.timestamp_opt(t, 0).single())
                .map(|d| d.format("%b %d, %Y   %H:%M:%S %:z").to_string())
                .unwrap_or_else(|| "No console time".into());
            let title = meta
                .mission
                .clone()
                .unwrap_or_else(|| "GTA VI story save".into());
            let hash = format!("{:x}", Sha256::digest(&draft.original));
            let icon = if pixels < 8 << 20 {
                source.package.slot_icon(slot)
            } else {
                None
            };
            pixels += icon.as_ref().map_or(0, Vec::len);
            list.rows.push(Row {
                source: si,
                slot,
                title,
                time,
                date: meta.timestamp,
                wallets,
                cash,
                fingerprint: hash[..12].to_string(),
                icon,
            });
        }
        if before < list.rows.len() {
            list.sources.push((source, path));
        }
    }
    list.rows
        .sort_by_key(|r| (std::cmp::Reverse(r.date), r.source, r.slot));
    list
}
/// "Dec 6, 2026 · 21:06"
pub(crate) fn when(timestamp: Option<i64>) -> String {
    timestamp
        .and_then(|t| Local.timestamp_opt(t, 0).single())
        .map_or_else(|| "No save time".into(), |d| d.format("%b %-d, %Y · %H:%M").to_string())
}
pub(crate) fn badge(slots: &[crate::package::SlotInfo], index: usize) -> &'static str {
    let s = &slots[index];
    if s.name == "memory.dat" {
        return "Autosave";
    }
    if !s.name.starts_with("SARC") {
        return "Story";
    }
    if s.timestamp.is_some()
        && !slots
            .iter()
            .enumerate()
            .any(|(i, t)| i != index && t.name.starts_with("SARC") && t.timestamp >= s.timestamp)
    {
        "Newest manual in ZIP"
    } else {
        "Manual"
    }
}
impl List {
    fn reject(&mut self, path: &std::path::Path, e: &str) {
        self.skipped += 1;
        if self.issues.len() < 5 {
            self.issues.push(format!(
                "{} · {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                e.chars().take(170).collect::<String>()
            ));
        }
    }
}
pub(crate) struct Picker {
    receiver: mpsc::Receiver<List>,
    stop: Arc<AtomicBool>,
    data: Option<List>,
    query: String,
}
impl Drop for Picker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
pub(crate) enum Choice {
    Waiting,
    Cancel,
    Open(Box<Source>, usize),
}
impl Picker {
    #[cfg(feature = "ui-capture")]
    pub(crate) fn is_loading(&self) -> bool { self.data.is_none() }
    pub fn start(paths: Vec<PathBuf>) -> Self {
        let (tx, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        std::thread::spawn(move || {
            let _ = tx.send(scan(paths, &flag));
        });
        Self {
            receiver,
            stop,
            data: None,
            query: String::new(),
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if self.data.is_none() {
            match self.receiver.try_recv() {
                Ok(v) => self.data = Some(v),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                Err(_) => {
                    self.data = Some(List {
                        issues: vec!["Scan stopped. Try one file at a time.".into()],
                        ..Default::default()
                    })
                }
            }
        }
    }

    /// The home screen shows only the selected archive, using the same sorted
    /// and validated rows as the full picker. Never guess on a timestamp tie.
    pub(crate) fn highlights(&mut self, ctx: &egui::Context) -> Option<(usize, Vec<Highlight<'_>>)> {
        self.poll(ctx);
        let data = self.data.as_ref()?;
        let mut cards = Vec::new();
        if data.sources.len() == 1 {
            // The scanner orders these by console time, with undated slots last.
            for row in &data.rows {
                let slot = &data.sources[row.source].0.package.slots[row.slot];
                cards.push(Highlight {
                    title: &row.title, time: &row.time, name: crate::privacy::slot(&slot.name), manual: slot.name != "memory.dat",
                    timestamp: row.date, latest: badge(&data.sources[0].0.package.slots, row.slot) == "Newest manual in ZIP",
                    icon: row.icon.as_deref(), fingerprint: &row.fingerprint, index: row.slot,
                });
            }
            return Some((data.rows.len(), cards));
        }
        Some((data.rows.len(), cards))
    }

    pub(crate) fn take_highlight(&mut self, slot: usize) -> Option<Box<Source>> {
        let data = self.data.as_mut()?;
        if data.sources.len() != 1 || !data.rows.iter().any(|row| row.slot == slot) { return None; }
        Some(Box::new(data.sources.pop()?.0))
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Choice {
        self.poll(ctx);
        let mut result = Choice::Waiting;
        let head = |line| studio_ui::Head { glyph: Icon::Folder, accent: ICE, title: "Choose a story save", line };
        let Some(data) = &mut self.data else {
            let shown = studio_ui::dialog(ctx, "drop-picker", 420., head("Reading your saves…"), |ui| {
                ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(30.).color(ICE)));
                studio_ui::actions(ui, |ui| ui.button("Cancel").clicked()) || ui.input(|i| i.key_pressed(egui::Key::Escape))
            });
            return if shown.inner { Choice::Cancel } else { Choice::Waiting };
        };
        let private = crate::privacy::enabled();
        let line = match data.rows.len() {
            0 => String::new(),
            1 => "1 save found. Times are your local time.".into(),
            n => format!("{n} saves found. Times are your local time."),
        };
        let cards: Vec<_> = data.rows.iter().enumerate().map(|(key, row)| {
            let (src, path) = &data.sources[row.source];
            let meta = &src.package.slots[row.slot];
            let tag = badge(&src.package.slots, row.slot);
            let from = if private { format!("File {}", row.source + 1) } else { src.name.clone() };
            SaveCard {
                key,
                title: row.title.clone(),
                tag,
                slot: crate::privacy::slot(&meta.name).to_string(),
                when: when(row.date),
                more: if private { format!("{tag}\n{}", row.time) } else {
                    format!("{tag}\n{}\n{} / {}\nFingerprint {}\n{}", row.time, src.name, meta.member, row.fingerprint, crate::privacy::path(path))
                },
                cash: row.cash.clone(),
                source: (data.sources.len() > 1).then_some(from),
                sample: src.sample,
                icon: row.icon.as_ref().and_then(|b| crate::catalog::texture(ctx, &format!("slot-icon-{}", row.fingerprint), b)),
                find: format!("{tag} {} {} {} {} {} {} {}", row.title, row.time, when(row.date), src.name, meta.member, row.fingerprint, row.wallets).to_lowercase(),
            }
        }).collect();
        let query = &mut self.query;
        let shown = studio_ui::dialog(ctx, "drop-picker", 720., head(&line), |ui| {
            if data.limited {
                ui.colored_label(PINK, "There were too many files to read them all. Drop a smaller folder to see the rest.");
            }
            let mut chosen = None;
            if cards.is_empty() {
                studio_ui::empty(ui, Icon::Folder, "No story saves here", "Drop a decrypted export, a loose save slot or a folder that holds them.");
            } else {
                let height = (ctx.screen_rect().height() - 330.).clamp(100., 520.);
                chosen = studio_ui::save_list(ui, "drop", &cards, query, height);
            }
            if data.skipped > 0 {
                let what = format!("{} skipped", if data.skipped == 1 { "1 file".into() } else { format!("{} files", data.skipped) });
                if private || data.issues.is_empty() {
                    ui.weak(what);
                } else {
                    ui.collapsing(what, |ui| for e in &data.issues { ui.weak(e); });
                }
            }
            let cancel = studio_ui::actions(ui, |ui| {
                let cancel = ui.button("Cancel").clicked();
                if cards.len() > 1 && ui.available_width() > 330. {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| studio_ui::key_hints(ui, &[("↑ ↓", "Move"), ("Enter", "Open"), ("Esc", "Close")]));
                }
                cancel
            });
            (chosen, cancel || ui.input(|i| i.key_pressed(egui::Key::Escape)))
        }).inner;
        if let Some(key) = shown.0 {
            let (source, slot) = (data.rows[key].source, data.rows[key].slot);
            result = Choice::Open(Box::new(data.sources.swap_remove(source).0), slot);
        } else if shown.1 {
            result = Choice::Cancel;
        }
        result
    }
}
pub(crate) struct Highlight<'a> {
    pub timestamp: Option<i64>,
    pub latest: bool,
    pub title: &'a str,
    pub name: &'a str,
    pub time: &'a str,
    pub manual: bool,
    pub icon: Option<&'a [u8]>,
    pub fingerprint: &'a str,
    pub index: usize,
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn recursive_drop_ignores_noise_and_validates_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("nested");
        fs::create_dir(&dir).unwrap();
        let p = dir.join("arbitrary.name");
        let bytes = include_bytes!("../fixtures/studio-wallet.jsav");
        fs::write(&p, bytes).unwrap();
        fs::write(
            dir.join("SARC0000"),
            b"JSAVbad payload containing a fake slot",
        )
        .unwrap();
        fs::write(dir.join("unrelated"), [0; 40]).unwrap();
        let list = scan(
            vec![tmp.path().to_owned(), p.clone()],
            &AtomicBool::new(false),
        );
        assert_eq!(list.rows.len(), 1);
        assert_eq!(list.skipped, 2);
        assert_eq!(list.rows[0].date, None);
        assert_eq!(fs::read(&p).unwrap(), bytes);
        fs::write(&p, b"changed").unwrap();
        assert!(Draft::load(&list.sources[0].0, 0).is_err());
    }
}
