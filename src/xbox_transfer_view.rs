//! Xbox account transfer presentation. This module has no file, codec, or network access.
use eframe::egui;
use crate::studio_ui;
use chrono::{Local, TimeZone, Utc};

pub(super) struct Model {
    pub busy: bool,
    pub can_send: bool,
    pub download_path: Option<String>,
    pub has_story: bool,
    pub needs_parameters: bool,
    pub ready: bool,
    pub selected_count: usize,
    pub story_path: Option<String>,
    pub notice: Option<String>,
    pub error: Option<String>,
    pub worker_label: Option<&'static str>,
    pub worker_progress: Option<String>,
    pub slots: Vec<Slot>,
}

pub(super) struct Slot {
    pub name: String,
    pub mission: String,
    pub when: u64,
    pub percent: f32,
    pub autosave: bool,
    pub edited: bool,
    pub selected: bool,
}

pub(super) enum Action {
    Download,
    Send,
    OpenLocal,
    OpenBackups,
    SelectEdited,
    SelectAll,
    ClearSelection,
    SelectSlot(usize, bool),
    Edit(usize),
    CopyPath(usize),
}

pub(super) fn show(ui: &mut egui::Ui, model: &Model) -> Vec<Action> {
    let mut actions = Vec::new();
    muted(ui, "Download, edit, send back. The Xbox app handles the sign-in.");
    ui.add_space(8.0);
    journey(ui, model);
    status(ui, model);

    step(ui, 1, "Set up", model.has_story && !model.needs_parameters, |ui| {
        muted(ui, "Sign in to the Xbox app on this PC. Download your story saves, edit a slot, then send the prepared copy back.");
        if model.needs_parameters {
            ui.horizontal_wrapped(|ui| {
                muted(ui, "First time? Save the ASAV reference file and select it when asked. VIce reads it as text.");
                ui.hyperlink_to("ASAV reference","https://github.com/alfizari/GTA-6-Save-decrypt/blob/ea3b8f4b83cd50c49c253016258994c5e912d7a9/gta6_save_tool.py");
            });
        }
    });

    step(ui, 2, "Get your saves", model.has_story, |ui| {
        if model.has_story { ui.label("✔  Story saves open"); }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!model.busy, studio_ui::primary("Download from Xbox…")).clicked() {
                actions.push(Action::Download);
            }
            if ui.add_enabled(!model.busy, egui::Button::new("Open Xbox story folder…")).clicked() {
                actions.push(Action::OpenLocal);
            }
        });
        if let Some(path) = &model.download_path { muted(ui, path); }
        if !model.has_story { muted(ui, "Already have them? Open a local folder of Xbox story saves."); }
        if !model.slots.is_empty() { ui.add_space(6.0); }
        for (index, slot) in model.slots.iter().enumerate() {
            ui.push_id(("xbox-story", index), |ui| slot_row(ui, model.ready, index, slot, &mut actions));
        }
        if model.ready {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edited only").clicked() { actions.push(Action::SelectEdited); }
                if ui.button("All story slots").clicked() { actions.push(Action::SelectAll); }
                if ui.button("Clear").clicked() { actions.push(Action::ClearSelection); }
                ui.label(format!("{} selected", model.selected_count));
            });
        }
    });

    // Never ticked: the model does not say whether a send finished.
    step(ui, 3, "Send back to your Xbox", false, |ui| {
        let stages = [
            ("Open", model.has_story),
            ("Edit", model.ready || model.slots.iter().any(|slot| slot.edited)),
            ("Prepare", model.ready),
        ];
        ui.horizontal_wrapped(|ui| {
            for (label, done) in stages {
                let (mark, color) = if done { ("✔", DONE) } else { ("○", studio_ui::MUTED) };
                ui.colored_label(color, format!("{mark}  {label}      "));
            }
        });
        let done = stages.iter().filter(|(_, done)| *done).count();
        studio_ui::meter(ui, "xbox-stages", "Steps", done as f32 / 3.0, &format!("{done} of 3"));
        ui.add_space(4.0);
        if model.ready { ui.colored_label(studio_ui::ICE, "Edited copies ready"); }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!model.busy && model.can_send,
                studio_ui::primary("Send edited saves to Xbox…")).clicked() {
                actions.push(Action::Send);
            }
            if model.ready && ui.button("Open backups").clicked() { actions.push(Action::OpenBackups); }
        });
        muted(ui, "Example: Download → Edit in VIce → Prepare for Xbox → Send edited saves to Xbox.");
        if model.has_story {
            muted(ui, "After editing, choose Prepare for Xbox. Each export keeps a new backup of the original and the complete edited story set.");
        }
        if model.ready {
            if let Some(path) = &model.story_path { muted(ui, path); }
            ui.collapsing("Manual file handoff", |ui| {
                ui.label("Copy the edited file path for each slot. In the file picker of your transfer tool, select that file and match its slot ID.");
            });
        }
    });
    actions
}

/// Finished-stage colour on the PS5 transfer page.
const DONE: egui::Color32 = egui::Color32::from_rgb(100, 226, 222);

fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(studio_ui::MUTED));
}

fn status(ui: &mut egui::Ui, model: &Model) {
    let any = model.worker_label.is_some() || model.notice.is_some() || model.error.is_some();
    if let Some(label) = model.worker_label {
        ui.horizontal(|ui| { ui.spinner(); ui.label(label); });
        if let Some(progress) = &model.worker_progress {
            muted(ui, progress);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    if let Some(notice) = &model.notice { ui.colored_label(studio_ui::ICE, notice); }
    if let Some(error) = &model.error { ui.colored_label(studio_ui::PINK, error); }
    if any { ui.add_space(14.0); }
}

fn slot_row(ui: &mut egui::Ui, ready: bool, index: usize, slot: &Slot, actions: &mut Vec<Action>) {
    ui.horizontal_wrapped(|ui| {
        if ready {
            let mut picked = slot.selected;
            if ui.checkbox(&mut picked, "").changed() {
                actions.push(Action::SelectSlot(index, picked));
            }
        }
        ui.colored_label(studio_ui::ICE, slot_title(&slot.name, slot.autosave));
        ui.label(&slot.mission);
        muted(ui, &slot_details(slot.when, slot.percent));
        if slot.autosave { ui.label(&slot.name); }
        if slot.edited { ui.colored_label(studio_ui::ICE, "Edited"); }
        if ui.button("Edit in VIce").clicked() { actions.push(Action::Edit(index)); }
        if ready && slot.selected && ui.button("Copy file path").clicked() {
            actions.push(Action::CopyPath(index));
        }
    });
}

/// The step rail from the PS5 transfer page.
fn step(ui: &mut egui::Ui, n: u8, title: &str, done: bool, body: impl FnOnce(&mut egui::Ui)) {
    use studio_ui::{BG, EDGE, ICE, PINK, WHITE};
    let left = ui.cursor().min;
    let block = ui.horizontal_top(|ui| {
        ui.add_space(48.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(860.0));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(title).font(studio_ui::display(20.0)).color(WHITE));
            ui.add_space(4.0);
            body(ui);
            ui.add_space(22.0);
        });
    });
    let center = left + egui::vec2(18.0, 18.0);
    let p = ui.painter();
    if n < 3 {
        p.vline(center.x, (center.y + 20.0)..=block.response.rect.bottom(),
            egui::Stroke::new(1.5, if done { ICE } else { EDGE }));
    }
    if done {
        p.circle_filled(center, 15.0, ICE);
        p.line(vec![center + egui::vec2(-6.0, 0.5), center + egui::vec2(-1.5, 5.0), center + egui::vec2(6.5, -5.0)],
            egui::Stroke::new(2.4, BG));
    } else {
        p.circle(center, 15.0, EDGE, egui::Stroke::new(1.5, PINK));
        p.text(center, egui::Align2::CENTER_CENTER, n, studio_ui::display(15.0), WHITE);
    }
}

/// The PS5 page's journey picture. The PC trades saves with the cloud; the console syncs from it.
fn journey(ui: &mut egui::Ui, model: &Model) {
    use studio_ui::{Icon, ICE, MUTED, SKY, WHITE};
    use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
    const BOX: f32 = 96.0;
    let width = ui.available_width().min(760.0);
    if width < 520.0 { return; }
    let ctx = ui.ctx().clone();
    let (r, response) = ui.allocate_exact_size(vec2(width, 166.0), Sense::hover());
    let p = ui.painter_at(r.expand(6.0));
    let y = r.top() + 8.0 + BOX * 0.5;
    let xs = [r.left() + 66.0, r.left() + width * 0.52, r.right() - 66.0];
    let half = BOX * 0.5 + 8.0;
    let moving = model.worker_label.is_some();
    let run = if moving && !studio_ui::still(&ctx) {
        ctx.request_repaint();
        (ctx.input(|input| input.time) * 34.0) as f32 % 22.0
    } else { 0.0 };
    let lanes = [
        (xs[0] + half, xs[1] - half, -26.0, moving),
        (xs[1] - half, xs[0] + half, 26.0, moving),
        (xs[1] + half, xs[2] - half, 0.0, false),
    ];
    for (from, to, bend, busy) in lanes {
        let at = |t: f32| pos2(from + (to - from) * t, y + bend * (std::f32::consts::PI * t).sin());
        let points: Vec<Pos2> = (0..=30).map(|i| at(i as f32 / 30.0)).collect();
        p.line(points, Stroke::new(2.5, Color32::from_rgb(38, 51, 74)));
        let start = if busy { run / (to - from).abs() } else { 0.0 };
        let dots: Vec<Pos2> = (0..=30).map(|i| at(start + (1.0 - start) * i as f32 / 30.0)).collect();
        let color = if busy { SKY } else { SKY.gamma_multiply(0.4) };
        p.extend(egui::Shape::dotted_line(&dots, color, 22.0, if busy { 2.4 } else { 1.7 }));
    }
    let edited: Vec<&Slot> = model.slots.iter().filter(|slot| slot.edited).collect();
    let stops = [
        ("This PC", "Your edited saves", Icon::Screen, !edited.is_empty()),
        ("Xbox cloud", "Holds your saves", Icon::Cloud, moving),
        ("Your Xbox", "Syncs from the cloud", Icon::Pad, false),
    ];
    for (n, (name, line, glyph, busy)) in stops.into_iter().enumerate() {
        let b = Rect::from_center_size(pos2(xs[n], y), vec2(BOX, BOX));
        let lit = studio_ui::glow(&ctx, response.id.with(n), busy);
        p.rect(b, 22, Color32::from_rgb(18, 28, 46),
            Stroke::new(1.4, Color32::from_rgb(58, 75, 103).lerp_to_gamma(ICE, lit)), StrokeKind::Inside);
        studio_ui::icon_sized(&p, b.center(), glyph, ICE.gamma_multiply(0.65 + 0.35 * lit), 2.4);
        p.text(pos2(xs[n], b.bottom() + 9.0), Align2::CENTER_TOP, name, studio_ui::display(15.0), WHITE);
        p.text(pos2(xs[n], b.bottom() + 30.0), Align2::CENTER_TOP, line, FontId::proportional(12.5), MUTED);
    }
    let shown = edited.len().min(3);
    for (n, slot) in edited.iter().take(3).enumerate() {
        let spread = (n as f32 - (shown - 1) as f32 * 0.5) * 17.0;
        let c = Rect::from_center_size(pos2(xs[0] + spread, y + spread * 0.7), vec2(88.0, 56.0));
        p.add(egui::epaint::Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(150) }.as_shape(c, 9));
        p.rect_filled(c, 9, Color32::from_rgb(30, 43, 66));
        if let Some(tex) = studio_ui::mission_art(&ctx, &slot.mission).or_else(|| studio_ui::character_photo(&ctx, n == 1)) {
            studio_ui::tile_photo(&p, c, 9.0, &tex, studio_ui::cover_uv(c.size(), &tex, pos2(0.5, 0.4), 1.0), |_| 1.0);
            studio_ui::shade_card(&p, c.expand(0.4), 9.0, 0.55, 220);
        }
        p.rect_stroke(c, 9, Stroke::new(1.3, SKY), StrokeKind::Inside);
        let mut job = egui::text::LayoutJob::simple_singleline(slot.mission.clone(), studio_ui::display(10.5), WHITE);
        job.wrap = egui::text::TextWrapping::truncate_at_width(c.width() - 14.0);
        let text = p.layout_job(job);
        p.galley(c.left_bottom() + vec2(7.0, -5.0 - text.size().y), text, WHITE);
    }
    if edited.len() > 3 {
        p.text(pos2(xs[0], y + BOX * 0.5 - 10.0), Align2::CENTER_CENTER,
            format!("+{} more", edited.len() - 3), FontId::proportional(12.0), WHITE);
    }
    ui.add_space(6.0);
}
pub(super) fn slot_title(name: &str, autosave: bool) -> &str {
    if autosave { "Autosave" } else { name }
}

pub(super) fn slot_details(when: u64, percent: f32) -> String {
    let stamp = i64::try_from(when).ok()
        .and_then(|secs| Utc.timestamp_opt(secs, 0).single())
        .map(|time| time.with_timezone(&Local).format("%b %d, %Y · %H:%M").to_string())
        .unwrap_or_else(|| "Time unavailable".into());
    format!("{percent:.1}% · {stamp}")
}

pub(super) struct LocalModel {
    pub busy: bool,
    pub source: Option<String>,
    pub archive: Option<String>,
    pub parameters: bool,
    pub pc_zip: Option<String>,
    pub pc_slots: Vec<(String, bool)>,
    pub pc_error: Option<String>,
    pub xbox_slot: Option<String>,
    pub ps5_zip: Option<String>,
    pub pc_ready: bool,
    pub recover_pc: bool,
    pub xbox_ready: bool,
    pub both_ready: bool,
    pub result: Option<LocalResult>,
}

pub(super) enum LocalResult {
    Summary { message: String, files: usize, slots: Vec<(String, String)> },
    Comparison(Vec<String>),
    Error(String),
}

pub(super) enum LocalAction {
    Parameters,
    PcZip,
    PcSlot(usize),
    ExtractPc,
    RebuildPc,
    RecoverPc,
    XboxSlot,
    Ps5Zip,
    DecodeXbox,
    EditXbox,
    PrepareXbox,
    PreparePs5,
    Source,
    Backup,
    Archive,
    Compare,
    Restore,
    RecoverSlot(usize),
}

/// Local backup and conversion controls use display values and return intents only.
pub(super) fn show_local(ui: &mut egui::Ui, model: &LocalModel) -> Vec<LocalAction> {
    let mut actions = Vec::new();
    let id = ui.make_persistent_id("xbox-manual-tools");
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
    if ui.link("Manual tools").clicked() { open = !open; }
    ui.data_mut(|data| data.insert_temp(id, open));
    if open { ui.indent(id, |ui| {
        ui.weak("Open, edit, and back up local save copies.");
        ui.add_enabled_ui(!model.busy, |ui| {
            egui::CollapsingHeader::new("Local story conversion").show(ui, |ui| {
                ui.weak("Select a PC ZIP to list slots. Choose ASAV parameters to export or rebuild a copy.");
                if ui.button("Choose ASAV parameters…").clicked() { actions.push(LocalAction::Parameters); }
                if model.parameters { ui.weak("ASAV parameter file selected"); }
                ui.separator();
                ui.strong("PC port • VIctory ZIP");
                if ui.button("Choose a PC port save ZIP…").clicked() { actions.push(LocalAction::PcZip); }
                if let Some(path) = &model.pc_zip { ui.weak(path); }
                if let Some(error) = &model.pc_error { ui.colored_label(studio_ui::PINK, error); }
                for (index, (label, selected)) in model.pc_slots.iter().enumerate() {
                    if ui.selectable_label(*selected, label).clicked() { actions.push(LocalAction::PcSlot(index)); }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(model.pc_ready, egui::Button::new("Export PC slot as JSAV…")).clicked() { actions.push(LocalAction::ExtractPc); }
                    if ui.add_enabled(model.pc_ready, egui::Button::new("Rebuild PC ZIP from edited JSAV…")).clicked() { actions.push(LocalAction::RebuildPc); }
                    if ui.add_enabled(model.recover_pc, egui::Button::new("Copy autosave to free manual slot…")).clicked() { actions.push(LocalAction::RecoverPc); }
                });
                ui.weak("Importing a PC ZIP can replace the entire save set. Back up the current profile first.");
                ui.separator();
                if ui.button("Choose an Xbox slot folder…").clicked() { actions.push(LocalAction::XboxSlot); }
                if let Some(slot) = &model.xbox_slot { ui.weak(slot); }
                if ui.button("Choose a PS5 slot ZIP…").clicked() { actions.push(LocalAction::Ps5Zip); }
                if let Some(path) = &model.ps5_zip { ui.weak(path); }
                ui.horizontal_wrapped(|ui| {
                    for (enabled, label, action) in [
                        (model.xbox_ready, "Export readable Xbox slot…", LocalAction::DecodeXbox),
                        (model.xbox_ready, "Write edited Xbox copy…", LocalAction::EditXbox),
                        (model.both_ready, "Prepare PS5 → Xbox…", LocalAction::PrepareXbox),
                        (model.both_ready, "Prepare Xbox → PS5…", LocalAction::PreparePs5),
                    ] {
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() { actions.push(action); }
                    }
                });
            });
            studio_ui::group(ui, "Create a backup", |ui| {
                ui.weak("Use a folder with Save Game Data and Save Game Header for each story slot.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose Xbox save folder…").clicked() { actions.push(LocalAction::Source); }
                    if ui.add_enabled(model.source.is_some(), studio_ui::primary("Create backup ZIP…")).clicked() { actions.push(LocalAction::Backup); }
                });
                if let Some(path) = &model.source { ui.weak(path); }
            });
            studio_ui::group(ui, "Verify or restore", |ui| {
                ui.weak("Restore creates a separate local copy. Console sync is a separate step.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open backup ZIP…").clicked() { actions.push(LocalAction::Archive); }
                    if ui.add_enabled(model.archive.is_some() && model.source.is_some(), egui::Button::new("Compare with selected folder")).clicked() { actions.push(LocalAction::Compare); }
                    if ui.add_enabled(model.archive.is_some(), studio_ui::primary("Restore to new folder…")).clicked() { actions.push(LocalAction::Restore); }
                });
                if let Some(path) = &model.archive { ui.weak(path); }
            });
        });
        if let Some(result) = &model.result {
            match result {
                LocalResult::Summary { message, files, slots } => {
                    ui.strong(message);
                    ui.weak(format!("Story files · {files} files · {} story slots", slots.len()));
                    for (index, (name, details)) in slots.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(studio_ui::ICE, name);
                            ui.label(details);
                            if model.archive.is_some() && ui.button("Recover this slot…").clicked() {
                                actions.push(LocalAction::RecoverSlot(index));
                            }
                        });
                    }
                }
                LocalResult::Comparison(rows) => {
                    ui.strong("Verified story-slot comparison");
                    for row in rows { ui.label(row); }
                }
                LocalResult::Error(message) => { ui.colored_label(studio_ui::PINK, message); }
            }
        }
    }); }
    actions
}
