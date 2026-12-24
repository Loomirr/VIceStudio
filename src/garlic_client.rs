//! What GarlicTransfer's own local files say: the console it knows, and how its
//! last transfers ended. Read only. Nothing here drives or changes GarlicTransfer.
use chrono::{DateTime, Utc};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Console {
    pub name: Option<String>,
    pub paired: bool,
    /// When the last finished download ended.
    pub downloaded: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Upload {
    pub finished: DateTime<Utc>,
    pub outcome: String,
    pub message: String,
}

pub(super) fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("garlic-transfer"))
}

fn history(dir: &Path) -> Vec<serde_json::Value> {
    let read = || {
        let file = File::open(dir.join("transfer-history.json")).ok()?;
        if file.metadata().ok()?.len() > 4 << 20 {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(4 << 20).read_to_end(&mut bytes).ok()?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        v["entries"].as_array().cloned()
    };
    read().unwrap_or_default()
}

fn finished(entry: &serde_json::Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(entry["finished"].as_str()?)
        .ok()
        .map(|t| t.to_utc())
}

pub(super) fn console(dir: &Path) -> Console {
    let entries = history(dir);
    let name = entries
        .iter()
        .filter_map(|e| Some((finished(e)?, e["consoleName"].as_str().filter(|n| !n.is_empty() && n.len() <= 64)?)))
        .max_by_key(|(t, _)| *t)
        .map(|(_, n)| n.to_owned());
    let downloaded = entries
        .iter()
        .filter(|e| e["kind"] == "download" && e["outcome"] == "done")
        .filter_map(finished)
        .max();
    // Only the presence of a saved pairing matters; its key is never read.
    let paired = std::fs::read_dir(dir.join("pairings"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().join("pairing-prefix.bin").is_file());
    Console { name, paired, downloaded }
}

/// The newest upload that ended after `since`, if any.
pub(super) fn upload_after(dir: &Path, since: DateTime<Utc>) -> Option<Upload> {
    history(dir)
        .iter()
        .filter(|e| e["kind"] == "upload")
        .filter_map(|e| {
            Some(Upload {
                finished: finished(e).filter(|t| *t > since)?,
                outcome: e["outcome"].as_str()?.to_owned(),
                message: e["message"].as_str().unwrap_or_default().chars().take(240).collect(),
            })
        })
        .max_by_key(|u| u.finished)
}

/// Live progress of one upload, from the log GarlicTransfer writes while it runs.
/// Its history can say "stopped, 0 bytes" for an upload the PS5 took completely,
/// and the log is deleted at the end, so this is read while the upload is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Progress {
    pub connected: bool,
    /// Images the PS5 read to the end.
    pub files: std::collections::BTreeSet<String>,
    /// The PS5 said it has everything it asked for.
    pub finished: bool,
}

/// The engine reads commands from its input and prints a prompt without a line
/// break, which then sits in front of whatever it logs next.
pub(super) fn unprompted(mut line: &str) -> &str {
    while let Some(rest) = line.strip_prefix("[dt] ") {
        line = rest;
    }
    line
}

/// Follows the engine's log line by line.
#[derive(Default)]
pub(super) struct LogReader {
    pub progress: Progress,
    current: Option<String>,
}
impl LogReader {
    pub(super) fn line(&mut self, line: &str) {
        let line = unprompted(line);
        let p = &mut self.progress;
        if line.starts_with("[tcp] connection from") {
            p.connected = true;
        } else if let Some(rest) = line.strip_prefix("[data] GFP5 ") {
            if let Some((_, path)) = rest.split_once(" path=") {
                self.current = path.split(" size=").next().and_then(|p| p.rsplit('/').next()).map(str::to_owned);
            } else if rest.starts_with("file complete")
                && let Some(name) = self.current.take()
            {
                p.files.insert(name);
            }
        } else if line.starts_with("[cmd] response complete cmd=0xb3") {
            p.finished = !p.files.is_empty();
        }
    }
}

fn parse_log(text: &str) -> Progress {
    let mut log = LogReader::default();
    text.lines().for_each(|l| log.line(l));
    log.progress
}

/// Progress of the newest upload opened after `since`; None when none is open.
pub(super) fn upload_progress(temp: &Path, since: DateTime<Utc>) -> Option<Progress> {
    let since: std::time::SystemTime = since.into();
    let (_, dir) = std::fs::read_dir(temp)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("garlic-upload-"))
        .filter_map(|e| {
            let made = e.path().join("generated-upload-manifest.json").symlink_metadata().ok()?;
            Some((made.modified().ok().filter(|t| *t >= since)?, e.path()))
        })
        .max_by_key(|(t, _)| *t)?;
    let mut bytes = Vec::new();
    if let Ok(file) = File::open(dir.join("dt-source.log")) {
        file.take(8 << 20).read_to_end(&mut bytes).ok()?;
    }
    Some(parse_log(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_upload_is_recognised_from_the_log() {
        let file = |n: &str| format!("[data] GFP5 id=65536 type=2 path=/user/home/x/savedata_prospero/PPSA01547/{n} size=4\n[data] GFP5 chunk id=65536 offset=4 bytes=4\n[data] GFP5 file complete id=65536 bytes=4\n");
        assert!(parse_log("[dt] [dt] [tcp] connection from ('10.0.0.2', 1)").connected, "a prompt may precede any line");
        let hosting = "[tcp] source listening on 1004\n[ddp] 10.0.0.2: SRCH\n";
        assert_eq!(parse_log(hosting), Progress::default());
        let joined = format!("{hosting}[tcp] connection from ('10.0.0.2', 1)\n[cmd] response complete cmd=0xb0\n");
        assert!(parse_log(&joined).connected && !parse_log(&joined).finished);
        let partial = format!("{joined}{}[data] GFP5 id=65536 type=2 path=/x/sdimg_B size=4\n", file("sdimg_A"));
        let p = parse_log(&partial);
        assert_eq!((p.files.len(), p.finished), (1, false));
        let p = parse_log(&format!("{joined}{}{}[cmd] response complete cmd=0xb3\n", file("sdimg_A"), file("sdimg_B")));
        assert!(p.finished && p.files.contains("sdimg_A") && p.files.contains("sdimg_B"));

        let temp = tempfile::tempdir().unwrap();
        let since = Utc::now() - chrono::Duration::seconds(5);
        assert_eq!(upload_progress(temp.path(), since), None);
        let dir = temp.path().join("garlic-upload-x");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("generated-upload-manifest.json"), b"{}").unwrap();
        assert_eq!(upload_progress(temp.path(), since), Some(Progress::default()));
        assert_eq!(upload_progress(temp.path(), Utc::now() + chrono::Duration::seconds(60)), None, "older sessions are ignored");
    }

    #[test]
    fn reads_console_and_only_newer_upload_results() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(console(dir.path()), Console::default());
        std::fs::write(dir.path().join("transfer-history.json"), serde_json::json!({"version":1,"entries":[
            {"kind":"upload","outcome":"stopped","finished":"2026-12-22T07:01:08.917Z","message":"Transfer stopped.","consoleName":"PS5-1"},
            {"kind":"download","outcome":"done","finished":"2026-12-22T01:23:20.126Z","consoleName":"PS5-1"},
            {"kind":"download","outcome":"error","finished":"2026-12-22T09:00:00Z","consoleName":""},
        ]}).to_string()).unwrap();
        let c = console(dir.path());
        assert_eq!((c.name.as_deref(), c.paired), (Some("PS5-1"), false));
        assert_eq!(c.downloaded.unwrap().to_rfc3339(), "2026-12-22T01:23:20.126+00:00");
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
        assert_eq!(upload_after(dir.path(), at("2026-12-22T07:00:00Z")).unwrap().outcome, "stopped");
        assert_eq!(upload_after(dir.path(), at("2026-12-22T08:00:00Z")), None);
        let p = dir.path().join("pairings/ABC-1");
        std::fs::create_dir_all(&p).unwrap();
        assert!(!console(dir.path()).paired, "an empty folder is not a pairing");
        std::fs::write(p.join("pairing-prefix.bin"), b"x").unwrap();
        assert!(console(dir.path()).paired);
        std::fs::write(dir.path().join("transfer-history.json"), b"{broken").unwrap();
        assert_eq!(console(dir.path()).name, None);
    }
}
