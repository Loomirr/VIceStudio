//! Public service statistics only. Never consult the client's private account or session.
use eframe::egui;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(serde::Deserialize, Debug)]
struct Counts {
    priority_queued: Option<u32>,
    priority_running: Option<u32>,
    free_queued: Option<u32>,
    free_running: Option<u32>,
    workers_online: Option<u32>,
    free_queue_closed: Option<bool>,
}

fn parse(bytes: &[u8]) -> Option<Counts> {
    let c: Counts = serde_json::from_slice(bytes).ok()?;
    (c.priority_queued.is_some() || c.free_queued.is_some()).then_some(c)
}

#[cfg(windows)]
fn fetch() -> Option<Counts> {
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
    };
    use windows_sys::{Win32::Networking::WinHttp::*, core::w};
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn handle(raw: *mut c_void) -> Option<Handle> {
        if raw.is_null() {
            None
        } else {
            Some(Handle(raw))
        }
    }
    // Synchronous handles are owned here and closed in reverse order. No cookies,
    // redirects, proxy credentials, request body, local identifiers or user input.
    unsafe {
        let session = handle(WinHttpOpen(
            w!("VIceStudio"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 6000) == 0 {
            return None;
        }
        let connection = handle(WinHttpConnect(session.0, w!("garlicsaves.com"), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            w!("/api/v1/stats"),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&raw const policy).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let (mut status, mut size) = (0u32, 4u32);
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut body = vec![];
        let start = Instant::now();
        let mut buf = [0u8; 8192];
        while start.elapsed() < Duration::from_secs(12) {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                return parse(&body);
            }
            if body.len() + n as usize > 512 * 1024 {
                return None;
            }
            body.extend_from_slice(&buf[..n as usize]);
        }
        None
    }
}

#[cfg(not(windows))]
fn fetch() -> Option<Counts> {
    None
}

#[derive(Default)]
pub(super) struct Panel {
    pending: Option<mpsc::Receiver<Option<Counts>>>,
    counts: Option<Counts>,
    checked: Option<Instant>,
    live: bool,
}

fn count(value: Option<u32>) -> String {
    value.map_or_else(|| "—".into(), |v| v.to_string())
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(250))
                }
                result => {
                    self.pending = None;
                    self.checked = Some(Instant::now());
                    self.counts = result.ok().flatten();
                }
            }
        }
        let age = self.checked.map(|t| t.elapsed().as_secs());
        let mut refresh = false;
        crate::studio_ui::surface(9).show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.strong("GarlicSaves queues");
                refresh=ui.add_enabled(self.pending.is_none() && age.is_none_or(|s|s>=10),egui::Button::new("Check queues")).on_hover_text("Fetch public stats from garlicsaves.com. No save or sign-in needed.").clicked();
                ui.checkbox(&mut self.live,"Live · 60s").on_hover_text("Refresh while PS5 transfer is open.");
                if self.pending.is_some(){ui.spinner();}
                if let Some(s)=age { ui.weak(format!("Checked {s}s ago")); }
            });
            if let Some(c)=&self.counts {
                ui.horizontal_wrapped(|ui|{
                    ui.colored_label(super::PINK,format!("Priority   {} waiting · {} running",count(c.priority_queued),count(c.priority_running)));
                    ui.separator();
                    ui.colored_label(super::CYAN,format!("Free   {} waiting · {} running{}",count(c.free_queued),count(c.free_running),if c.free_queue_closed==Some(true){" · closed"}else{""}));
                    ui.weak(format!("{} workers online",count(c.workers_online)));
                });
                ui.weak("Service totals only. Check your membership and job position in GarlicTransfer.");
            }else if age.is_some() {
                ui.weak("Queue stats unavailable. Editing and transfers still work independently.");
            }else{
                ui.weak("See priority and free queue counts without sharing a save.");
            }
        });
        if age.is_some() {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        if self.pending.is_none() && (refresh || self.live && age.is_none_or(|s| s >= 60)) {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let _ = std::thread::Builder::new()
                .name("queue-stats".into())
                .spawn(move || {
                    let _ = tx.send(fetch());
                });
            ui.ctx().request_repaint();
        }
        ui.add_space(8.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_totals_are_not_zero() {
        let stats = parse(br#"{"priority_queued":0,"free_queue_closed":true}"#).unwrap();
        assert_eq!(count(stats.priority_queued), "0");
        assert_eq!(count(stats.free_queued), "—");
        assert_eq!(stats.free_queue_closed, Some(true));
        assert!(parse(br#"{"queued":18}"#).is_none());
        assert!(parse(br#"{"priority_queued":-1}"#).is_none());
        assert!(parse(b"<html>").is_none());
    }
    #[test]
    fn public_stats_opt_in() {
        if std::env::var_os("VICE_TEST_PUBLIC_STATS").is_some() {
            let counts = fetch().expect("public queue response");
            assert!(counts.priority_queued.is_some() && counts.free_queued.is_some());
            println!("{counts:?}");
        }
    }
}
