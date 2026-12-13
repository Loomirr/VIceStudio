//! Sample fitted layers from one saved car. Each destination resolves its
//! own ID, even when several destinations share the same named swatch.
use super::*;
#[cfg(test)]
#[path = "garage_sampler_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in super::super) struct Mix {
    assignments: [Option<u8>; N],
    derived: bool,
}

fn translate(source: Paint, src: u8, dst: usize) -> Option<(u32, bool)> {
    let src = usize::from(src);
    let id = source.layers.0.get(src).copied().flatten()?;
    if paint::layer_slot(id) != Some(src) || (src < 9 && source.paid[2].is_some()) {
        return None;
    }
    paint::project_layer(id, dst)
}

impl Mix {
    fn resolve(self, source: Paint) -> Result<(Snapshot, u16, u16), String> {
        let mut after = Snapshot::default();
        let mut mask = 0;
        let mut inferred = 0;
        for (dst, src) in self.assignments.into_iter().enumerate() {
            let Some(src) = src else { continue };
            let (word, recorded) =
                translate(source, src, dst).ok_or("This paint cannot be used in that position.")?;
            if !recorded {
                if !self.derived {
                    return Err("Experimental paint is off.".into());
                }
                inferred |= 1 << dst;
            }
            after.0[dst] = Some(word);
            mask |= 1 << dst;
        }
        if mask == 0 {
            return Err("Choose at least one target.".into());
        }
        Ok((after, mask, inferred))
    }

    pub(in super::super) fn plan(
        self,
        words: &[u32],
        old: Purchases,
        source: Paint,
    ) -> Result<Refinish, String> {
        let (layers, mask, _) = self.resolve(source)?;
        // Source coverage was checked per sampled field. A hidden source base
        // cannot be sampled. A visible source trim can supply an uncovered body.
        let mut projected = source;
        projected.layers = layers;
        projected.paid[2] = None;
        super::plan(words, old, projected, mask)
    }

    pub(in super::super) fn review(self, ui: &mut egui::Ui, before: &[u32], source: Paint) -> bool {
        let Ok((after, mask, inferred)) = self.resolve(source) else {
            return false;
        };
        if inferred != 0 {
            ui.colored_label(
                PINK,
                format!(
                    "{} experimental values. The game may ignore them. Test on a spare copy.",
                    inferred.count_ones()
                ),
            );
        }
        for (dst, src) in self.assignments.into_iter().enumerate() {
            if let Some(src) = src {
                ui.colored_label(
                    MUTED,
                    format!(
                        "From Paint {} {}{}",
                        1 + src / 3,
                        COLUMNS[src as usize % 3],
                        if inferred & (1 << dst) != 0 {
                            "  ·  Derived target"
                        } else {
                            ""
                        }
                    ),
                );
                comparison(ui, before, after, mask & (1 << dst));
            }
        }
        true
    }
}

fn choices(current: Snapshot, old: Purchases, from: Paint, src: u8, derived: bool) -> u16 {
    let mut mask = 0;
    for (dst, fitted) in current.0.into_iter().enumerate() {
        if fitted.is_none() || (dst < 9 && old[2].is_some()) {
            continue;
        }
        if let Some((id, known)) = translate(from, src, dst)
            && (known || derived)
            && Some(id) != fitted
        {
            mask |= 1 << dst;
        }
    }
    mask
}

#[derive(Default)]
pub(in super::super) struct Sampler {
    derived: bool,
    selected: Option<(u64, Snapshot, Purchases, Paint)>,
    brush: Option<u8>,
    mix: Mix,
}

impl Sampler {
    pub(in super::super) fn settings(&mut self, ui: &mut egui::Ui) {
        if ui.checkbox(&mut self.derived,"Include derived targets").on_hover_text("Allow experimental component IDs inferred from other positions. They may be ignored in game.").changed(){
            self.selected=None;
        }
    }

    pub(in super::super) fn compatible(
        &self,
        current: Snapshot,
        old: Purchases,
        from: Paint,
    ) -> bool {
        (0..N as u8).any(|src| choices(current, old, from, src, self.derived) != 0)
    }

    pub(in super::super) fn card(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        from: Paint,
        old: Purchases,
    ) -> Option<Request> {
        let current = Snapshot::read(&car.words);
        let key = (car.guid, current, old, from);
        let mut brushes = Vec::new();
        let mut unique = BTreeSet::new();
        for (src, word) in from.layers.0.into_iter().enumerate() {
            let Some(id) = word else { continue };
            let mask = choices(current, old, from, src as u8, self.derived);
            if mask != 0 && unique.insert((src % 3 == 2, paint::paint_key(id))) {
                brushes.push((src as u8, id, mask));
            }
        }
        if brushes.is_empty() {
            ui.weak("No compatible changes. Try another car or check for a covering respray.");
            return None;
        }
        #[cfg(feature = "ui-capture")]
        if self.selected.is_none()
            && std::env::var("VICE_PREVIEW_LAYER_HISTORY").as_deref() == Ok("sampler")
        {
            self.selected = Some(key);
            let sample = brushes.iter().find(|v| v.0 % 3 != 2).unwrap_or(&brushes[0]);
            self.brush = Some(sample.0);
            self.mix.assignments[sample.2.trailing_zeros() as usize] = self.brush;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ICE, "Sample");
            for &(src, id, mask) in &brushes {
                let active = self.selected == Some(key) && self.brush == Some(src);
                let label = name(Some(id));
                let title = if src % 3 == 2 {
                    format!("Finish · {label}")
                } else {
                    label
                };
                let mut chip = egui::text::LayoutJob::default();
                if src % 3 != 2
                    && let Some([r, g, b]) =
                        paint::paint_key(id).and_then(crate::paint_palette::rgb)
                {
                    chip.append(
                        "   ",
                        0.,
                        egui::TextFormat {
                            background: egui::Color32::from_rgb(r, g, b),
                            ..Default::default()
                        },
                    );
                }
                chip.append(
                    &title,
                    if chip.text.is_empty() { 0. } else { 7. },
                    egui::TextFormat {
                        font_id: egui::TextStyle::Button.resolve(ui.style()),
                        color: if active { ICE } else { studio_ui::WHITE },
                        ..Default::default()
                    },
                );
                if ui
                    .selectable_label(active, chip)
                    .on_hover_text(format!(
                        "Paint {} {} · {} possible changes",
                        1 + src / 3,
                        COLUMNS[src as usize % 3],
                        mask.count_ones()
                    ))
                    .clicked()
                {
                    if self.selected != Some(key) {
                        self.mix = Mix {
                            derived: self.derived,
                            ..Default::default()
                        };
                    }
                    self.selected = Some(key);
                    self.brush = Some(src);
                }
            }
        });
        if self.selected != Some(key) {
            return None;
        }
        let &(src, _, allowed) = brushes.iter().find(|&&(i, _, _)| Some(i) == self.brush)?;
        if self.derived {
            ui.colored_label(PINK, "* Derived component ID. Appearance unverified.");
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ICE, "Apply to");
            for (text, group) in [
                ("All bases", 0x1249),
                ("All highlights", 0x2492),
                ("Both", 0x36db),
                ("All finishes", 0x4924),
            ] {
                let set = allowed & group;
                if set == 0 || (text == "Both" && (allowed & 0x1249 == 0 || allowed & 0x2492 == 0))
                {
                    continue;
                }
                if ui.button(text).clicked() {
                    for dst in 0..N {
                        if set & (1 << dst) != 0 {
                            self.mix.assignments[dst] = Some(src);
                        }
                    }
                }
            }
            if ui.small_button("Clear").clicked() {
                self.mix.assignments = [None; N];
            }
        });
        let count = self.mix.assignments.iter().flatten().count();
        let mut review = false;
        ui.horizontal_wrapped(|ui| {
            review = ui
                .add_enabled(count > 0, studio_ui::primary("Review sampled paint"))
                .clicked();
            ui.colored_label(ICE, format!("Selected layers  ·  {count}"));
            if ui.button("Cancel").clicked() {
                self.selected = None;
            }
        });
        for ch in 0..5 {
            let start = ch * 3;
            if current.0[start..start + 3].iter().all(Option::is_none) {
                continue;
            }
            let mut tile = |ui: &mut egui::Ui, dst: usize| {
                let fitted = current.0[dst];
                let present = self.mix.assignments[dst];
                let can_set = allowed & (1 << dst) != 0;
                let active = present.is_some();
                let preview = present.and_then(|s| translate(from, s, dst));
                let title = format!("P{}  ·  {}", ch + 1, COLUMNS[dst % 3]);
                let color = if active { ICE } else { studio_ui::EDGE };
                let card = egui::Frame::new()
                    .inner_margin(8)
                    .corner_radius(7)
                    .stroke(egui::Stroke::new(1., color))
                    .fill(if active {
                        egui::Color32::from_rgb(29, 48, 73)
                    } else {
                        studio_ui::BG
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.colored_label(if active { ICE } else { MUTED }, title);
                        ui.horizontal_wrapped(|ui| {
                            swatch(ui, dst, fitted);
                            ui.label(name(fitted));
                        });
                        if let Some((new, known)) = preview {
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(PINK, "→");
                                swatch(ui, dst, Some(new));
                                ui.strong(format!(
                                    "{}{}",
                                    name(Some(new)),
                                    if known { "" } else { " *" }
                                ));
                            });
                        } else if can_set {
                            let (new, known) = translate(from, src, dst).unwrap();
                            ui.colored_label(
                                ICE,
                                format!("Use {}{}", name(Some(new)), if known { "" } else { " *" }),
                            );
                        } else {
                            ui.weak("Keep");
                        }
                    });
                if active || can_set {
                    let r = ui
                        .interact(
                            card.response.rect,
                            ui.id().with(("sample-dst", dst)),
                            egui::Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if can_set && present != Some(src) {
                            "Use selected sample"
                        } else {
                            "Undo this selection"
                        });
                    if r.hovered() {
                        ui.painter().rect_stroke(
                            r.rect,
                            7,
                            egui::Stroke::new(1., PINK),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if r.clicked() {
                        self.mix.assignments[dst] = if can_set && present != Some(src) {
                            Some(src)
                        } else {
                            None
                        };
                    }
                }
            };
            if ui.available_width() >= 480. {
                ui.columns(3, |cols| {
                    for (col, ui) in cols.iter_mut().enumerate() {
                        tile(ui, start + col);
                    }
                });
            } else {
                for dst in start..start + 3 {
                    if current.0[dst].is_some() {
                        tile(ui, dst);
                    }
                }
            }
        }
        review.then_some(Request {
            from,
            scope: Scope::Sampler(self.mix),
        })
    }
}
