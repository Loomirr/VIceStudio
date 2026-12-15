use std::collections::VecDeque;

use eframe::egui::{Button, Event, ScrollArea, Ui, ViewportCommand};

const MAX_ACTIVITY_BYTES: usize = 32 * 1024;
const MAX_EVENTS: usize = 48;
const LOCAL_EVENTS: &[&str] = &[
    "Opening GarlicTransfer",
    "GarlicTransfer opened",
    "GarlicTransfer window focused",
    "GarlicTransfer could not open",
    "GarlicTransfer launch failed",
    "Edited slot ready",
    "Edited slot exported",
    "Library copy verified",
    "Library copy failed",
    "Selection verified",
    "Selection mismatch",
    "Watching Encrypted folder",
    "Encrypted result selected",
    "Backup verified",
    "Returned slot matches",
    "Upload ZIP verified",
    "Upload ZIP could not be prepared",
];

#[derive(Default)]
pub(super) struct StatusConsole {
    pub(super) position: Option<(u32, u32)>,
    feed: Option<(crate::upload_zip::VerifiedFeed, std::time::Instant)>,
    history: VecDeque<&'static str>,
    paste_feedback: Option<&'static str>,
}

impl StatusConsole {
    pub(super) fn follow(
        &mut self,
        selection: Result<(String, crate::upload_zip::VerifiedFeed), String>,
    ) -> Result<String, String> {
        self.feed = None;
        self.position = None;
        match selection {
            Ok((msg, feed)) => {
                self.feed = Some((feed, std::time::Instant::now()));
                self.note("Selection verified");
                Ok(msg)
            }
            Err(e) => {
                self.note("Selection mismatch");
                Err(e)
            }
        }
    }
    pub(super) fn show(&mut self, ui: &mut Ui) {
        if let Some((mut feed, mut next)) = self.feed.take() {
            let mut watching = true;
            if std::time::Instant::now() >= next {
                watching = feed
                    .read_new(|line| {
                        self.observe(line);
                    })
                    .is_ok();
                next = std::time::Instant::now() + std::time::Duration::from_millis(900);
            }
            if watching {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                self.feed = Some((feed, next));
            } else {
                self.push("Upload log closed or changed · check the result in GarlicTransfer");
            }
        }
        let paste = ui
            .horizontal_wrapped(|ui| {
                ui.colored_label(super::CYAN,"TRANSFER LOG");
                if self.feed.is_some() && ui.button("Stop watching").clicked(){self.feed=None;}
                let paste = ui.button("Paste activity").on_hover_text("Copy GarlicTransfer’s Activity Log or Save activity first. Only recognized status messages appear here.");
                if paste.clicked() {
                    paste.request_focus();
                    ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                    ui.ctx().request_repaint();
                }
                if ui
                    .add_enabled(!self.history.is_empty(), Button::new("Clear history"))
                    .clicked()
                {
                    self.history.clear();
                    self.position = None;
                    self.paste_feedback = None;
                }
                paste
            })
            .inner;

        if paste.has_focus() {
            ui.input_mut(|input| {
                input.events.retain(|event| match event {
                    Event::Paste(text) => {
                        self.ingest(text);
                        false
                    }
                    _ => true,
                });
            });
        }
        if let Some(message) = self.paste_feedback {
            ui.weak(message);
        }
        if let Some(last) = self.history.back() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(super::PINK, "●");
                ui.label(*last);
                ui.weak(if self.feed.is_some() {
                    "·  Following verified upload"
                } else {
                    "·  Local steps and imported activity"
                });
            });
        } else {
            ui.weak("Copy GarlicTransfer’s Activity Log, then choose Paste activity.");
        }
        if self.history.len() > 1 {
            ui.collapsing("Show history", |ui| {
                ScrollArea::vertical()
                    .id_salt("garlic_transfer_status")
                    .max_height(144.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for label in &self.history {
                            ui.label(*label);
                        }
                    });
            });
        }
    }

    pub(super) fn note(&mut self, label: &'static str) {
        if label == "Library copy verified" || label == "Library copy failed" {
            self.feed = None;
            self.position = None;
        }
        if matches!(
            label,
            "Edited slot ready" | "Edited slot exported" | "Encrypted result selected"
        ) {
            self.position = None;
        }
        if LOCAL_EVENTS.contains(&label) {
            self.push(label);
        }
    }

    fn push(&mut self, label: &'static str) {
        if self.history.back() == Some(&label) {
            return;
        }
        if self.history.len() == MAX_EVENTS {
            self.history.pop_front();
        }
        self.history.push_back(label);
    }

    fn observe(&mut self, line: &str) -> bool {
        let Some(label) = classify(line) else {
            return false;
        };
        // Only keep the two bounded counters from the client's own activity format.
        self.position = if label == "Waiting for a GarlicTransfer worker" {
            queue_position(line)
        } else {
            None
        };
        self.push(label);
        true
    }

    fn ingest(&mut self, text: &str) {
        let mut matched = false;
        for line in recent_lines(text).lines() {
            matched |= self.observe(line);
        }
        self.paste_feedback = if matched {
            None
        } else {
            Some("No recognized GarlicTransfer status messages in the pasted text.")
        };
    }
}

fn queue_position(line: &str) -> Option<(u32, u32)> {
    let text = line.trim().to_ascii_lowercase();
    let (place, total) = text
        .strip_prefix("[oracle] queue position ")?
        .split_once(" of ")?;
    let number = |s: &str| {
        if s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<u32>().ok()
    };
    let (place, total) = (number(place)?, number(total)?);
    (place > 0 && place <= total).then_some((place, total))
}

fn recent_lines(text: &str) -> &str {
    if text.len() <= MAX_ACTIVITY_BYTES {
        return text;
    }

    let mut start = text.len() - MAX_ACTIVITY_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..]
        .split_once('\n')
        .map_or("", |(_, lines)| lines)
}

fn classify(line: &str) -> Option<&'static str> {
    let line = line.trim_start().to_ascii_lowercase();
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| line.starts_with(prefix));
    let operation = starts(&["[encrypt]", "encrypt:", "[decrypt]", "decrypt:", "resign:"]);
    let worker = starts(&["[worker]", "[oracle]", "worker:", "garlicworker "]);
    let error = starts(&[
        "[error]",
        "error:",
        "ps5 error ",
        "stopped:",
        "[data] gfp5 stream error ",
    ]);
    let http_error = error || operation || worker || starts(&["http ", "garlicsaves returned "]);

    if http_error {
        for (code, label) in [
            ("502", "GarlicTransfer reported HTTP 502"),
            ("524", "GarlicTransfer reported HTTP 524"),
        ] {
            let words = line
                .split_ascii_whitespace()
                .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()));
            if words
                .clone()
                .zip(words.skip(1))
                .any(|pair| pair == ("http", code))
            {
                return Some(label);
            }
        }
    }

    if (error || operation || worker || starts(&["[ddp]", "[tcp]", "[local]", "timed out "]))
        && (line.contains("timed out") || line.contains("timeout"))
    {
        return Some("GarlicTransfer timed out");
    }
    if error || (operation && line.contains(" failed")) {
        return Some("GarlicTransfer reported an error");
    }
    if starts(&[
        "encrypt: done",
        "encrypted copy:",
        "encrypted save updated:",
        "encrypted save exported",
        "encryption complete",
    ]) {
        return Some("Encryption completed");
    }
    if starts(&[
        "save upload completed",
        "save upload and reboot authentication completed",
        "transfer completed",
    ]) {
        return Some("PS5 transfer completed");
    }
    if starts(&["[done] entry "]) {
        return Some("PS5 save download completed");
    }
    if starts(&["decrypted files are ready to edit", "decrypt: done"]) {
        return Some("Decryption completed");
    }
    if starts(&["transfer stopped", "save operation canceled"]) {
        return Some("GarlicTransfer stopped");
    }
    if starts(&["reboot authentication acknowledged", "reboot requested"]) {
        return Some("PS5 reboot in progress");
    }
    if starts(&[
        "[power] press the source console power button",
        "sending the source power signal",
        "[dt] power-button simulation signalled",
    ]) {
        return Some("PS5 Data Transfer power step");
    }
    if starts(&[
        "[ddp] listening on ",
        "[dt] [tcp] source listening on ",
        "[tcp] source listening on ",
        "[tcp] waiting for the next command connection",
        "[compat] ipv6 data listener ready",
        "listening on ",
        "waiting for the ps5",
    ]) {
        return Some("Listening for PS5 Data Transfer");
    }
    if starts(&[
        "[tcp] connection from ",
        "[data] connection from ",
        "ps5 connected",
    ]) {
        return Some("PS5 connected");
    }
    if starts(&["save data sent"]) {
        return Some("PS5 save data sent");
    }
    if starts(&["[data] gfp5 chunk ", "[data] gfp5 file complete "]) {
        return Some("Sending save data to PS5");
    }
    if starts(&[
        "[oracle] queue position ",
        "job pending",
        "job queued",
        "pending ",
    ]) || line == "pending"
        || (operation || worker) && (line.contains(" pending") || line.contains(" queued"))
    {
        return Some("Waiting for a GarlicTransfer worker");
    }
    if worker || starts(&["encrypt: running", "decrypt: running", "resign: running"]) {
        return Some("GarlicTransfer worker activity");
    }
    if starts(&[
        "preparing encrypt",
        "encrypting ",
        "uploading save files",
        "[encrypt]",
        "encrypt:",
    ]) {
        return Some("Preparing or encrypting save");
    }
    if starts(&[
        "preparing decrypt",
        "decrypting ",
        "uploading encrypted save",
        "[decrypt]",
        "decrypt:",
    ]) {
        return Some("Preparing or decrypting save");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn job_position_is_distinct_from_public_totals_and_clears_on_progress() {
        let mut c = StatusConsole::default();
        c.ingest("[oracle] Queue position 11 of 20\n[oracle] Queue position 3 of 9");
        assert_eq!(c.position, Some((3, 9)));
        c.ingest("[worker] running");
        assert_eq!(c.position, None);
        for bad in [
            "[oracle] Queue position 3 of 1",
            "[oracle] Queue position 0 of 9",
            "[oracle] Queue position 2 of 3 token",
            "[oracle] Queue position 12 of 123456789",
        ] {
            assert_eq!(queue_position(bad), None);
        }
    }

    #[test]
    fn garlic_status_classifies_supported_lines_without_using_their_details() {
        let mut console = StatusConsole::default();
        console.ingest(concat!(
            "Preparing encrypt…\r\n",
            "encrypt: queued\r\n",
            "[worker] opened C:\\Users\\private\\save.dat\r\n",
            "Error: GarlicSaves returned HTTP 502: example.invalid/private\r\n",
            "encrypt: HTTP 524: worker at 192.0.2.7\r\n",
            "[ddp] LAUNCH4 timed out; trying the existing Data Transfer listener\r\n",
            "Encrypted copy: C:\\Users\\private\\save.dat\r\n",
            "[tcp] source listening on 1004; select the source on the PS5\r\n",
            "[tcp] connection from 192.0.2.3\r\n",
            "Reboot authentication acknowledged. Finishing the transfer.\r\n",
            "Save upload completed. The client may reboot to finish.\r\n",
        ));
        assert_eq!(
            console.history.into_iter().collect::<Vec<_>>(),
            [
                "Preparing or encrypting save",
                "Waiting for a GarlicTransfer worker",
                "GarlicTransfer worker activity",
                "GarlicTransfer reported HTTP 502",
                "GarlicTransfer reported HTTP 524",
                "GarlicTransfer timed out",
                "Encryption completed",
                "Listening for PS5 Data Transfer",
                "PS5 connected",
                "PS5 reboot in progress",
                "PS5 transfer completed",
            ]
        );
    }

    #[test]
    fn garlic_status_rejects_unrecognized_text_and_notes() {
        let mut console = StatusConsole::default();
        console.ingest("C:\\private\\worker.txt\n192.0.2.5\n[cmd] body: example\n");
        console.note("Unrecognized local log detail");
        assert!(console.history.is_empty());
        assert!(console.paste_feedback.is_some());
        assert_eq!(classify("GarlicSaves returned HTTP 5020"), None);
    }

    #[test]
    fn garlic_status_bounds_history_and_ignores_partial_utf8_lines() {
        let mut console = StatusConsole::default();
        console.note("Opening GarlicTransfer");
        let activity = format!(
            "[worker] {}\n{}",
            "€".repeat(MAX_ACTIVITY_BYTES),
            "encrypt: queued\n[worker] running\n".repeat(MAX_EVENTS)
        );
        assert!(recent_lines(&activity).starts_with("encrypt: queued"));
        console.ingest(&activity);
        assert_eq!(console.history.len(), MAX_EVENTS);
        assert_eq!(
            console.history.back(),
            Some(&"GarlicTransfer worker activity")
        );
        assert!(!console.history.contains(&"Opening GarlicTransfer"));
    }
}
