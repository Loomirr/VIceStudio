//! Independent paint recovery. Map by channel and role, never by record offset.
use super::*;
#[path = "garage_sampler.rs"]
mod sampler;
pub(super) use sampler::{Mix, Sampler};

const N: usize = 15;
const MAIN: u16 = (1 << 9) - 1;
const COLUMNS: [&str; 3] = ["Base", "Highlight", "Finish"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot([Option<u32>; N]);

impl Snapshot {
    pub(super) fn read(words: &[u32]) -> Self {
        let mut result = Self::default();
        let mut blocked = 0u16;
        for &id in words {
            if let Some(p) = shop::mounted_product(id) {
                blocked |= match p.slot {
                    shop::BODY => 0b011_011_011,
                    shop::FINISH => 0b100_100_100,
                    _ => 0,
                };
            }
            if let Some(i) = paint::layer_slot(id)
                && result.0[i].replace(id).is_some()
            {
                blocked |= 1 << i;
            }
        }
        for (i, entry) in result.0.iter_mut().enumerate() {
            if blocked & (1 << i) != 0 {
                *entry = None;
            }
        }
        result
    }
    pub(super) fn is_empty(self) -> bool {
        self.0.iter().all(Option::is_none)
    }
    pub(super) fn search(self) -> String {
        self.0
            .into_iter()
            .flatten()
            .filter_map(paint::paint_key)
            .map(paint::pretty)
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub(super) fn available(self, source: Self, covered: bool) -> u16 {
        let mut bits = 0;
        for (i, (old, new)) in self.0.into_iter().zip(source.0).enumerate() {
            if let (Some(a), Some(b)) = (old, new)
                && a != b
                && paint::layer_slot(b) == Some(i)
            {
                bits |= 1 << i;
            }
        }
        if covered { bits & !MAIN } else { bits }
    }
}

pub(super) fn plan(
    words: &[u32],
    old: Purchases,
    source: Paint,
    mask: u16,
) -> Result<Refinish, String> {
    let before = Snapshot::read(words);
    let available = before.available(source.layers, old[2].is_some() || source.paid[2].is_some());
    if mask == 0 || mask & !available != 0 {
        return Err("Select changed layers shared by both vehicles.".into());
    }
    let mut next = words.to_vec();
    let mut written = 0u16;
    for word in &mut next {
        if let Some(i) = paint::layer_slot(*word)
            && mask & (1 << i) != 0
        {
            if written & (1 << i) != 0 || before.0[i] != Some(*word) {
                return Err(LAYOUT.into());
            }
            *word = source.layers.0[i].ok_or(LAYOUT)?;
            written |= 1 << i;
        }
    }
    let after = Snapshot::read(&next);
    if written != mask
        || (0..N).any(|i| {
            after.0[i]
                != if mask & (1 << i) != 0 {
                    source.layers.0[i]
                } else {
                    before.0[i]
                }
        })
    {
        return Err("Paint layer verification failed.".into());
    }
    let mut purchases = old;
    for (i, bits) in [0b011_011_011, 0b100_100_100].into_iter().enumerate() {
        if mask & bits == 0 {
            continue;
        }
        if let Some(id) = old[i] {
            if shop::find(SLOTS[i], id).is_none() {
                return Err("Unknown paint purchase.".into());
            }
            if !links::matches(&next, i + 1).is_some_and(|ids| ids.contains(&id)) {
                purchases[i] = None;
            }
        }
    }
    Ok(Refinish {
        words: next,
        purchases,
    })
}

fn name(id: Option<u32>) -> String {
    id.and_then(paint::paint_key)
        .map(paint::pretty)
        .unwrap_or_else(|| "Unavailable".into())
}

fn swatch(ui: &mut egui::Ui, i: usize, id: Option<u32>) {
    if i % 3 != 2
        && let Some([r, g, b]) = id
            .and_then(paint::paint_key)
            .and_then(crate::paint_palette::rgb)
    {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18., 13.), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 3, egui::Color32::from_rgb(r, g, b));
        ui.painter().rect_stroke(
            rect,
            3,
            egui::Stroke::new(1., egui::Color32::from_white_alpha(58)),
            egui::StrokeKind::Inside,
        );
    }
}

pub(super) fn comparison(ui: &mut egui::Ui, words: &[u32], from: Snapshot, mask: u16) {
    let old = Snapshot::read(words);
    for i in 0..N {
        if mask & (1 << i) == 0 {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, format!("Paint {}  ·  {}", 1 + i / 3, COLUMNS[i % 3]));
            swatch(ui, i, old.0[i]);
            ui.label(name(old.0[i]));
            ui.colored_label(ICE, "→");
            swatch(ui, i, from.0[i]);
            ui.strong(name(from.0[i]));
        });
    }
}

#[derive(Default)]
pub(super) struct Picker {
    selected: Option<(u64, usize, u64)>,
    mask: u16,
}

fn field(
    ui: &mut egui::Ui,
    i: usize,
    old: Option<u32>,
    new: Option<u32>,
    allowed: u16,
    mask: &mut u16,
) {
    let enabled = allowed & (1 << i) != 0;
    let active = *mask & (1 << i) != 0;
    let style = if active { ICE } else { MUTED };
    let frame = egui::Frame::new()
        .corner_radius(7)
        .inner_margin(8)
        .fill(if active {
            egui::Color32::from_rgb(30, 53, 79)
        } else {
            studio_ui::BG
        })
        .stroke(egui::Stroke::new(
            1.,
            if active { ICE } else { studio_ui::EDGE },
        ));
    let r = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.set_min_height(61.);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(style, COLUMNS[i % 3]);
            if active {
                ui.colored_label(PINK, "✓");
            }
        });
        ui.horizontal_wrapped(|ui| {
            swatch(ui, i, new);
            ui.strong(name(new));
        });
        let detail = if old == new {
            "Already fitted".into()
        } else if old.is_none() {
            "Absent on target".into()
        } else if !enabled {
            "Unavailable".into()
        } else {
            format!("Now  ·  {}", name(old))
        };
        ui.colored_label(MUTED, detail);
    });
    if enabled {
        let click = ui
            .interact(
                r.response.rect,
                ui.id().with(("recover-layer", i)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "Paint {}   ·   {}\n{}  →  {}",
                i / 3 + 1,
                COLUMNS[i % 3],
                name(old),
                name(new)
            ));
        if click.hovered() {
            ui.painter().rect_stroke(
                click.rect,
                7,
                egui::Stroke::new(1., PINK),
                egui::StrokeKind::Inside,
            );
        }
        if click.clicked() {
            *mask ^= 1 << i;
        }
    }
}

impl Picker {
    pub(super) fn card(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        from: Paint,
        old: Purchases,
    ) -> Option<Request> {
        let current = Snapshot::read(&car.words);
        let covered = old[2].is_some() || from.paid[2].is_some();
        let allowed = current.available(from.layers, covered);
        let key = (car.guid, from.slot, from.guid);
        let mut mask = if self.selected == Some(key) {
            self.mask & allowed
        } else {
            0
        };
        let was = mask;
        if covered {
            ui.colored_label(
                PINK,
                "Pay ’n’ Spray covers Paint 1–3. Independent layers remain available.",
            );
        }
        if allowed == 0 {
            ui.weak(
                "No different layers in shared positions. For single presets use the Paint tab.",
            );
            return None;
        }
        ui.horizontal_wrapped(|ui| {
            for (label, bits) in [
                ("All changes", 0x7fff),
                ("Bases", 0x1249),
                ("Highlights", 0x2492),
                ("Finishes", 0x4924),
                ("Paint 4–5", 0x7e00),
            ] {
                let set = bits & allowed;
                if set == 0 {
                    continue;
                }
                let active = mask & set == set;
                if ui.selectable_label(active, label).clicked() {
                    if active {
                        mask &= !set;
                    } else {
                        mask |= set;
                    }
                }
            }
            if mask != 0 && ui.small_button("Clear").clicked() {
                mask = 0;
            }
        });
        for channel in 0..5 {
            let start = channel * 3;
            let row = allowed & (7 << start);
            if row == 0 {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ICE, format!("Paint {}", channel + 1));
                let all = mask & row == row;
                if ui
                    .small_button(if all { "Clear row" } else { "Select row" })
                    .clicked()
                {
                    if all {
                        mask &= !row;
                    } else {
                        mask |= row;
                    }
                }
            });
            if ui.available_width() >= 480. {
                ui.columns(3, |cols| {
                    for (col, ui) in cols.iter_mut().enumerate() {
                        let i = start + col;
                        field(ui, i, current.0[i], from.layers.0[i], allowed, &mut mask);
                    }
                });
            } else {
                for i in start..start + 3 {
                    if allowed & (1 << i) != 0 {
                        field(ui, i, current.0[i], from.layers.0[i], allowed, &mut mask);
                    }
                }
            }
        }
        if mask != was {
            self.selected = Some(key);
            self.mask = mask;
        }
        ui.add_space(5.);
        let mut review = false;
        ui.horizontal_wrapped(|ui| {
            review = ui
                .add_enabled(mask != 0, studio_ui::primary("Review layers"))
                .clicked();
            ui.colored_label(
                ICE,
                format!(
                    "{} of {} changes selected",
                    mask.count_ones(),
                    allowed.count_ones()
                ),
            );
        });
        review.then_some(Request {
            from,
            scope: Scope::Layers(mask),
        })
    }
}

#[cfg(feature = "ui-capture")]
impl Browser {
    pub(in super::super) fn preview_layers(&mut self) {
        self.mode = if std::env::var("VICE_PREVIEW_LAYER_HISTORY").as_deref() == Ok("sampler") {
            Mode::Sampler
        } else { Mode::Layers };
        self.all_models = true;
    }
}

#[cfg(test)]
#[path = "garage_layer_history_tests.rs"]
mod tests;
