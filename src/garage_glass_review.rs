//! A separate, glass-only review. Re-read the donor before touching the draft.
use super::*;

pub(super) struct Review {
    source: Paint,
    reference: tint::SavedGlass,
    glass: tint::SavedGlass,
    guid: u64,
    before: Vec<u32>,
    links: Vec<u32>,
    after: Vec<u32>,
    panes: u8,
    preview: usize,
    scroll: bool,
}

impl Review {
    #[cfg(test)]
    pub(super) fn selection(&self) -> u8 {
        self.panes
    }

    pub(super) fn new(row: &Row, car: &Vehicle) -> Option<Self> {
        let reference = row.glass.clone()?;
        let glass = reference.for_vehicle(car)?;
        let after = glass.plan(car).ok()?;
        Some(Self {
            source: row.source,
            reference,
            glass,
            guid: car.guid,
            before: car.words.clone(),
            links: car.appearance[shop::TINT].clone(),
            after,
            panes: 0,
            preview: 0,
            scroll: true,
        })
    }
    pub(super) fn open(row: &Row, car: &Vehicle) -> Option<Self> {
        let mut review = Self::new(row, car)?;
        if Some(row.source.model) != car.model {
            for mask in [3, 1, 2] {
                if review.choose(car, mask).is_some() {
                    break;
                }
            }
        }
        Some(review)
    }

    pub(super) fn choose(&mut self, car: &Vehicle, mask: u8) -> Option<()> {
        if car.guid != self.guid
            || car.words != self.before
            || car.appearance.get(shop::TINT) != Some(&self.links)
        {
            return None;
        }
        let glass = self.reference.select_panes(car, mask)?;
        let after = glass.plan(car).ok()?;
        self.glass = glass;
        self.after = after;
        self.panes = mask;
        self.preview = if mask == 0 {
            0
        } else {
            mask.trailing_zeros() as usize
        };
        Some(())
    }

    pub(super) fn verify(&self, package: &Package, car: &Vehicle) -> Result<(), String> {
        if car.guid != self.guid
            || car.words != self.before
            || car.appearance.get(shop::TINT) != Some(&self.links)
            || self.reference.select_panes(car, self.panes).as_ref() != Some(&self.glass)
            || self.glass.plan(car)? != self.after
        {
            return Err("The selected vehicle changed. Discard and review again.".into());
        }
        let (rows, _) = read(package, self.source.slot)?;
        if rows
            .iter()
            .filter(|r| r.source == self.source && r.glass.as_ref() == Some(&self.reference))
            .count()
            != 1
        {
            return Err("The reference glass changed. Reopen the source.".into());
        }
        Ok(())
    }
}

pub(super) fn card(ui: &mut egui::Ui, row: &Row, car: &Vehicle, pending: &mut Option<Review>) {
    let Some(glass) = row.glass.as_ref() else {
        ui.weak("No complete, consistent pane profile in this record.");
        return;
    };
    let cross_model = Some(row.source.model) != car.model;
    let Some(glass) = glass.for_vehicle(car) else {
        ui.weak("No different pane shades on a compatible layout.");
        return;
    };
    glass.show(ui);
    match glass.plan(car) {
        Ok(_) => {
            if ui
                .button(if cross_model {
                    "Compare tint"
                } else if glass.is_original() {
                    "Review tint removal"
                } else {
                    "Review tint recovery"
                })
                .clicked()
            {
                *pending = Review::open(row, car);
            }
        }
        Err(e) => {
            ui.weak(e);
        }
    }
}

impl Browser {
    pub(in super::super) fn glass_pending(&self) -> bool {
        self.glass_review.is_some()
    }
    pub(in super::super) fn glass_preview(&self, words: &[u32]) -> Option<Vec<u32>> {
        let r = self.glass_review.as_ref()?;
        (r.before == words).then(|| r.after.clone())
    }
    #[cfg(feature = "ui-capture")]
    pub(in super::super) fn preview_glass_tab(&mut self) {
        self.mode = Mode::Glass;
    }
    pub(in super::super) fn review_glass(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Vehicle,
        input: Input<'_>,
    ) -> Option<Result<(), String>> {
        let r = self.glass_review.as_mut()?;
        let mut discard = false;
        let mut apply = false;
        studio_ui::accent_card(ui, ICE, |ui| {
            let cross_model = Some(r.source.model) != car.model;
            let title = ui.heading(format!("Window tint  ·  {}", car.title));
            if r.scroll {
                title.scroll_to_me(Some(egui::Align::Min));
                r.scroll = false;
            }
            let row = self.rows.iter().find(|row| row.source == r.source);
            if let Some(row) = row {
                let model = row.title.split('·').next().unwrap_or(&row.title).trim();
                ui.colored_label(MUTED, format!("From {model}  ·  {}", row.plate))
                    .on_hover_text(format!("{}\n{}", row.title, row.slot));
            }
            let current = tint::SavedGlass::read(car);
            let available = [1u8, 2, 4].map(|bit| r.reference.select_panes(car, bit).is_some());
            ui.add_space(4.);
            if available[0] || available[1] {
                ui.horizontal_wrapped(|ui| {
                    for (mask, label) in [(1, "Front only"), (2, "Rear only"), (3, "Both")] {
                        if mask & 1 != 0 && !available[0] || mask & 2 != 0 && !available[1] {
                            continue;
                        }
                        if ui.selectable_label(r.panes == mask, label).clicked() {
                            let _ = r.choose(car, mask);
                        }
                    }
                });
            }
            let source = r.reference.shade_labels();
            let before = current.as_ref().and_then(|g| g.shade_labels());
            let advanced = egui::CollapsingHeader::new("Advanced")
                .id_salt(("glass-advanced",r.guid,r.source.guid))
                .show(ui,|ui| {
                    if let Some(row) = row {ui.label(&row.slot);}
                    ui.weak("Full profile includes extra glass settings. The extra shade has no confirmed window.");
                    ui.horizontal_wrapped(|ui| {
                        if available.iter().any(|&x|x) && ui.selectable_label(r.panes == 0,"Full profile").clicked() {
                            let _ = r.choose(car,0);
                        }
                        if available[2] {
                            for (mask,label) in [(4,"Extra shade only"), (5,"Front + extra"), (6,"Rear + extra"), (7,"All three shades")] {
                                if mask & 1 != 0 && !available[0] || mask & 2 != 0 && !available[1] {continue;}
                                if ui.selectable_label(r.panes == mask,label).clicked(){let _=r.choose(car,mask);}
                            }
                        }
                    });
                    if let Some(g)=&current {ui.label(format!("Current  ·  {}",g.label()));}
                    ui.label(format!("Proposed  ·  {}",r.glass.label()));
                    if let Some([_,_,third])=&source {ui.weak(format!("Extra shade on source car  ·  {third}"));}
                });
            let after = r.glass.shade_labels();
            if let (Some(old), Some(new)) = (&before, &after) {
                let third = old[2] != new[2] || advanced.fully_open();
                if r.panes == 0 {
                    ui.colored_label(ICE, "Full profile selected");
                }
                ui.add_space(3.);
                let space = (ui.available_width() * 0.20).clamp(62., 152.);
                egui::Grid::new(("glass-compare", r.guid))
                    .min_col_width(space)
                    .spacing(egui::vec2(10., 8.))
                    .show(ui, |ui| {
                        for title in ["Window", "Current", "After"] {
                            ui.colored_label(MUTED, title);
                        }
                        ui.end_row();
                        for (i, name) in ["Front", "Rear", "Extra shade"].iter().enumerate() {
                            if i == 2 && !third {
                                continue;
                            }
                            let changed = old[i] != new[i];
                            ui.strong(*name);
                            ui.colored_label(MUTED, &old[i]);
                            if changed {
                                ui.label(egui::RichText::new(&new[i]).strong().color(ICE));
                            } else {
                                ui.colored_label(MUTED, "No change");
                            }
                            ui.end_row();
                        }
                    });
                if new.iter().chain(old).any(|s| s.contains('*')) {
                    ui.weak("* Estimated shade");
                }
                ui.add_space(5.);
                egui::CollapsingHeader::new("Photo preview")
                    .id_salt(("glass-photo", r.guid, r.source.guid))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (i, name) in
                                ["Front", "Rear", "Unknown window"].into_iter().enumerate()
                            {
                                if i != 2 || third {
                                    ui.selectable_value(&mut r.preview, i, name);
                                }
                            }
                        });
                        if !third && r.preview == 2 {
                            r.preview = 0;
                        }
                        ui.columns(2, |cols| {
                            cols[0].label(format!("Current  ·  {}", old[r.preview]));
                            cols[1].label(format!("After  ·  {}", new[r.preview]));
                            if let Some(g) = &current {
                                g.photo(&mut cols[0], r.preview);
                            }
                            r.glass.photo(&mut cols[1], r.preview);
                        });
                        ui.weak("Approximate appearance in night lighting.");
                    });
            } else {
                if let Some(g) = &current {
                    ui.strong("Current");
                    g.show(ui);
                }
                ui.strong("After");
                r.glass.show(ui);
            }
            if r.glass.changes_purchase(&r.links) {
                ui.colored_label(PINK, r.glass.purchase_change(&r.links));
            }
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                let label = if r.glass.is_original() {
                    "Remove added tint"
                } else if r.panes == 1 {
                    "Apply front tint"
                } else if r.panes == 2 {
                    "Apply rear tint"
                } else if r.panes == 3 {
                    "Apply both tints"
                } else if r.panes != 0 {
                    "Apply selected shades"
                } else if cross_model {
                    "Apply full profile"
                } else {
                    "Recover tint"
                };
                apply = ui.add(studio_ui::primary(label)).clicked();
                discard = ui.button("Cancel").clicked();
            });
        });
        if discard {
            self.glass_review = None;
            return None;
        }
        if !apply {
            return None;
        }
        let r = self.glass_review.as_ref()?;
        let result = self
            .input(input)
            .ok_or_else(|| LAYOUT.to_string())
            .and_then(|pkg| r.verify(pkg, car))
            .and_then(|_| r.glass.apply(save, car));
        if result.is_ok() {
            self.glass_review = None;
        }
        Some(result)
    }
}
