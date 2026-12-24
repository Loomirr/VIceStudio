//! Sample a set of trim fields from a factory recipe or a read-only source save.
use super::*;

use crate::studio_ui::{BG, EDGE, ICE, MUTED, PINK};
use paint::trim::{Area, Plan as TrimPlan, Sample as TrimSample};

#[derive(Default)]
pub(in crate::garage) struct TrimBrowser {
    source: Option<String>,
    origin: Origin,
    donor: Donor,
    manual: ManualDonor,
    area: Area,
    query: String,
    same: bool,
    page: usize,
}

fn swatches(ui: &mut egui::Ui, sample: TrimSample, area: Area) {
    let slots = sample.chips(area).collect::<Vec<_>>();
    let finishes: Vec<_> = slots
        .iter()
        .filter(|(i, _, _)| *i < 9 && *i % 3 == 2)
        .map(|(i, s, _)| format!("R{}  {}", i / 3 + 1, s))
        .collect();
    let groups = [("Rims", 0..9), ("Cabin", 9..13)];
    for (caption, range) in groups {
        let colors = slots
            .iter()
            .filter(|(i, _, _)| range.contains(i) && (*i >= 9 || *i % 3 != 2))
            .collect::<Vec<_>>();
        if colors.is_empty() {
            continue;
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                [43., 21.],
                egui::Label::new(egui::RichText::new(caption).color(MUTED).size(12.)),
            );
            let count = colors.len() as f32;
            let width = ((ui.available_width() - 3. * (count - 1.)) / count)
                .floor()
                .clamp(6., 72.);
            ui.spacing_mut().item_spacing.x = 3.;
            for (i, label, color) in colors {
                let (r, response) =
                    ui.allocate_exact_size(egui::vec2(width, 18.), egui::Sense::hover());
                let tint = color
                    .map(|[r, g, b]| egui::Color32::from_rgb(r, g, b))
                    .unwrap_or(BG);
                ui.painter().rect(
                    r,
                    4,
                    tint,
                    egui::Stroke::new(1., egui::Color32::from_white_alpha(62)),
                    egui::StrokeKind::Inside,
                );
                if color.is_none() {
                    ui.painter().line_segment(
                        [r.left_bottom(), r.right_top()],
                        egui::Stroke::new(1., MUTED),
                    );
                }
                let field = if *i >= 9 {
                    format!("Cabin {}", i - 8)
                } else {
                    format!(
                        "Rim {} {}",
                        i / 3 + 1,
                        if i % 3 == 1 { "highlight" } else { "color" }
                    )
                };
                response.on_hover_text(format!("{field}   ·   {label}"));
            }
        });
    }
    if !finishes.is_empty() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(finishes.join("  ·  "))
                    .size(12.)
                    .color(ICE),
            )
            .wrap(),
        );
    }
}

impl TrimBrowser {
    pub(in crate::garage) fn clear_attribution(&mut self) {
        self.source = None;
    }
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        (overview, guid): (&Overview, u64),
        target: TrimSample,
        staged: &mut TrimPlan,
    ) -> Option<TrimPlan> {
        let model = overview.car(guid).and_then(|c| c.model);
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Trim preview")
            && staged.count() == 0
        {
            if let Some(row) = FACTORY.iter().find(|r| r.title.contains("Class Act Comet")) {
                self.source = Some(row.title.clone());
                *staged = target.borrow(row.trim, Area::Both);
            }
        }
        if staged.count() > 0 {
            let mut apply = false;
            if let Some(label) = &self.source {
                ui.colored_label(ICE, format!("Sampled from  /  {label}"));
            }
            ui.horizontal_wrapped(|ui| {
                apply = ui.add(ui_style::primary("Apply trim colors")).clicked();
                if ui.button("Discard trim changes").clicked() {
                    *staged = TrimPlan::default();
                }
                ui.colored_label(PINK, format!("{} changes", staged.count()));
            });
            ui.weak("Remove a row to keep that saved value. Body paint, wheel hardware and shop entries stay unchanged.");
            staged.review(ui);
            return (apply && staged.count() > 0).then_some(*staged);
        }
        self.source = None;
        ui.horizontal_wrapped(|ui| {
            for (o, text) in [
                (Origin::Factory, "Factory builds"),
                (Origin::Current, "This save"),
                (Origin::Archive, "Another save"),
                (Origin::Manual, "Local builds"),
            ] {
                if ui.selectable_value(&mut self.origin, o, text).changed() {
                    self.page = 0;
                    self.query.clear();
                }
            }
            if ui.checkbox(&mut self.same, "Same model").changed() {
                self.page = 0;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (a, text) in [
                (Area::Both, "Wheels + cabin"),
                (Area::Wheels, "All rims"),
                (Area::Colors, "Rim colors"),
                (Area::Highlights, "Highlights"),
                (Area::Finishes, "Rim finishes"),
                (Area::Cabin, "Cabin only"),
            ] {
                if ui.selectable_value(&mut self.area, a, text).changed() {
                    self.page = 0;
                }
            }
        });
        let local;
        let rows = match self.origin {
            Origin::Factory => FACTORY.as_slice(),
            Origin::Current => {
                local = entries(overview, Some(guid));
                local.as_slice()
            }
            Origin::Archive => self.donor.show(ui, &mut self.page)?,
            Origin::Manual => self.manual.show(ui, &mut self.page)?,
        };
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Car, plate, color or finish")
                        .desired_width(219.),
                )
                .changed()
            {
                self.page = 0;
            }
            if !self.query.is_empty() && ui.small_button("Clear").clicked() {
                self.query.clear();
                self.page = 0;
            }
        });
        let query = self.query.to_lowercase();
        let mut matches: Vec<_> = rows
            .iter()
            .filter(|row| !self.same || Some(row.model) == model)
            .filter_map(|row| {
                if !query.is_empty() {
                    let mut terms = row.title.to_lowercase();
                    for (_, s, _) in row.trim.chips(self.area) {
                        terms.push(' ');
                        terms.push_str(&s.to_lowercase());
                    }
                    if !query.split_whitespace().all(|s| terms.contains(s)) {
                        return None;
                    }
                }
                let plan = target.borrow(row.trim, self.area);
                (plan.count() > 0).then_some((row, plan))
            })
            .collect();
        matches
            .sort_by_key(|(row, plan)| (Some(row.model) != model, std::cmp::Reverse(plan.count())));
        if matches.is_empty() {
            ui.weak("No different matching layers. Try a different source, category or search.");
            return None;
        }
        let cols = if ui.available_width() >= 538. { 2 } else { 1 };
        let pages = matches.len().div_ceil(4);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ICE, format!("{} sources", matches.len()));
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            }
        });
        ui.weak("Preview the source colors below. Only matching layers can change. Check the result on a spare copy.");
        for cells in matches.chunks(4).nth(self.page).unwrap().chunks(cols) {
            ui.columns(cols, |uis| {
                for (ui, (src, plan)) in uis.iter_mut().zip(cells) {
                    egui::Frame::new()
                        .stroke(egui::Stroke::new(1., EDGE))
                        .inner_margin(10)
                        .corner_radius(9)
                        .fill(BG)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                if let Some(tex) = catalog::vehicle_texture(
                                    ui.ctx(),
                                    &format!("{:08x}", src.model),
                                ) {
                                    ui.add(
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(egui::vec2(67., 42.))
                                            .corner_radius(4),
                                    );
                                }
                                ui.vertical(|ui| {
                                    ui.set_max_width(ui.available_width());
                                    ui.strong(&src.title);
                                    ui.colored_label(
                                        PINK,
                                        format!(
                                            "{} {}",
                                            plan.count(),
                                            if plan.count() == 1 {
                                                "change"
                                            } else {
                                                "changes"
                                            }
                                        ),
                                    );
                                });
                            });
                            swatches(ui, src.trim, self.area);
                            if ui
                                .add_sized(
                                    [ui.available_width(), 29.],
                                    egui::Button::new(format!("Review  ·  {}", src.title))
                                        .truncate(),
                                )
                                .on_hover_text(&src.title)
                                .clicked()
                            {
                                self.source = Some(src.title.clone());
                                *staged = *plan;
                            }
                        });
                }
            });
            ui.add_space(4.);
        }
        if self.origin == Origin::Archive
            && let (Some(title), Some((label, _))) = (&mut self.source, &self.donor.selected)
        {
            title.push_str("  ·  ");
            title.push_str(label);
        }
        None
    }
}
