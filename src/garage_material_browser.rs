use super::*;
use egui::{Color32, Stroke, vec2};

#[derive(Default)]
pub(in crate::garage) struct Browser {
    target: Option<(u64, usize)>,
    shared: bool,
    family: usize,
    search: String,
    page: usize,
}

const FAMILIES: [&str; 6] = ["All", "Paint", "Anodized", "Carbon", "Gold", "Other"];
fn family(label: &str) -> usize {
    if label.contains("Gold") {
        4
    } else if label.contains("Carbon") {
        3
    } else if label.contains("Anodized") {
        2
    } else if label.contains("Paint") || label.starts_with("Body") || label.starts_with("Gloss") {
        1
    } else {
        5
    }
}
fn channel(label: &str, colors: [Option<&'static str>; 3]) -> Option<&'static str> {
    match label.split(" · ").next()? {
        "Body paint 1" => colors[0],
        "Body paint 2" => colors[1],
        "Body paint 3" => colors[2],
        _ => None,
    }
}
fn tint(label: &str, colors: [Option<&'static str>; 3]) -> Color32 {
    let [r, g, b] = channel(label, colors)
        .and_then(crate::paint_palette::rgb)
        .unwrap_or_else(|| {
            for (term, tone) in [
                ("Rose Gold", [236, 150, 133]),
                ("12K", [196, 174, 127]),
                ("18K", [227, 178, 79]),
                ("22K", [252, 191, 55]),
                ("24K", [255, 183, 15]),
                ("Red", [225, 48, 68]),
                ("Blue", [34, 107, 221]),
                ("Green", [25, 151, 97]),
                ("Lime", [158, 211, 39]),
                ("Pink", [234, 65, 149]),
                ("Orange", [250, 107, 17]),
                ("Yellow", [251, 208, 21]),
                ("Purple", [143, 65, 211]),
                ("White", [235, 237, 241]),
                ("Copper", [171, 90, 57]),
                ("Brass", [188, 143, 61]),
                ("Black", [44, 47, 56]),
                ("Carbon", [50, 52, 63]),
                ("Chrome", [187, 197, 214]),
                ("Titanium", [122, 129, 155]),
                ("Aluminum", [170, 175, 179]),
            ] {
                if label.contains(term) {
                    return tone;
                }
            }
            [122, 129, 139]
        });
    Color32::from_rgb(r, g, b)
}

fn swatch(p: &egui::Painter, r: egui::Rect, label: &str, c: Color32) {
    let gloss = if ["Matte", "Dry", "Plastic", "Satin"]
        .iter()
        .any(|k| label.contains(k))
    {
        0.13
    } else {
        0.48
    };
    for i in 0..22 {
        let t = i as f32 / 21.;
        let glint = (1. - (t - 0.29).abs() * 5.).max(0.) * gloss;
        let tone = |v: u8| (v as f32 * (0.98 - 0.36 * t) + (255. - v as f32) * glint) as u8;
        let y = r.top() + i as f32;
        p.line_segment(
            [egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
            Stroke::new(
                1.1,
                Color32::from_rgb(tone(c.r()), tone(c.g()), tone(c.b())),
            ),
        );
    }
    if label.contains("Carbon") {
        let clip = p.with_clip_rect(p.clip_rect().intersect(r));
        for i in -5..=(r.width() / 6.) as i32 {
            let a = r.left_bottom() + vec2(i as f32 * 6., 0.);
            clip.line_segment(
                [a, a + vec2(22., -22.)],
                Stroke::new(3., Color32::from_black_alpha(95)),
            );
        }
    }
}

impl Browser {
    pub(in crate::garage) fn review(
        &self,
        ui: &mut egui::Ui,
        def: &Definition,
        saved: &Installed,
        id: u32,
        colors: [Option<&'static str>; 3],
    ) {
        let name = def.option_label(Some(id));
        if let Some(key) = channel(&name, colors) {
            ui.colored_label(ICE, format!("Follows {}", paint::pretty(key)));
        }
        if !def.options.contains(&id) {
            ui.colored_label(
                AMBER,
                "Shared finish · Check fit on a spare save. This model may ignore it.",
            );
        }
        if saved.word.is_some() {
            ui.label(if saved.linked() {
                "Updates the finish and its existing inventory entry together."
            } else {
                "Only the recorded finish changes. Inventory stays untouched."
            });
            if saved.linked()
                && matches!(def.suffix(), FRAME | SECOND)
                && shop_item(id).is_some_and(|item| !observed_item(item))
            {
                ui.colored_label(AMBER, "The inventory ID for this finish is inferred.");
            }
        } else {
            ui.label("Adds a finish to the vehicle record and updates inventory.");
        }
    }
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        def: &Definition,
        saved: &Installed,
        guid: u64,
        colors: [Option<&'static str>; 3],
    ) -> Option<Option<u32>> {
        let mounted = saved.word.is_some();
        if self.target != Some((guid, def.kind)) {
            *self = Self {
                target: Some((guid, def.kind)),
                shared: mounted && def.options.is_empty(),
                ..Default::default()
            };
            #[cfg(feature = "ui-capture")]
            if mounted
                && std::env::var("VICE_STUDIO_PREVIEW_PAGE").is_ok_and(|s| s.ends_with(" finishes"))
            {
                self.shared = true;
            }
        }
        let mut result = None;
        let old = self.shared;
        ui.horizontal_wrapped(|ui| {
            if mounted && !def.options.is_empty() {
                ui.selectable_value(&mut self.shared, false, "For this car");
                ui.selectable_value(&mut self.shared, true, "Shared finishes");
            }
            if def.nullable && saved.is_recorded() && ui.button("Remove finish").clicked() {
                result = Some(None);
            }
        });
        if self.shared != old {
            self.page = 0;
            self.search.clear();
            self.family = 0;
        }
        if self.shared {
            ui.colored_label(AMBER, "Shared choices are experimental on this car.");
        }
        let mut ids = if self.shared && mounted {
            def.shared_finishes().to_vec()
        } else {
            def.options.clone()
        };
        let title = |id: u32| def.option_label(Some(id));
        let mut present = [false; 6];
        present[0] = true;
        for &id in &ids {
            present[family(&title(id))] = true;
        }
        if ids.len() > 5 {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in FAMILIES.iter().enumerate() {
                    if present[i] && ui.selectable_value(&mut self.family, i, *name).changed() {
                        self.page = 0;
                    }
                }
            });
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search finishes")
                        .desired_width(ui.available_width()),
                )
                .changed()
            {
                self.page = 0;
            }
        }
        let query = self.search.trim().to_lowercase();
        ids.retain(|&id| {
            let s = title(id);
            (self.family == 0 || self.family == family(&s))
                && (s.to_lowercase().contains(&query)
                    || channel(&s, colors)
                        .is_some_and(|k| paint::pretty(k).to_lowercase().contains(&query)))
        });
        ids.sort_by_key(|&id| {
            let s = title(id);
            (family(&s), s)
        });
        if ids.is_empty() {
            ui.weak("No finishes match.");
            return result;
        }
        let cols = (((ui.available_width() + 6.) / 158.) as usize).clamp(1, 4);
        let per = cols * 3;
        let pages = ids.len().div_ceil(per);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{} choices", ids.len()));
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Back"))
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
        let width = ((ui.available_width() + 6.) / cols as f32 - 6.)
            .floor()
            .min(240.);
        for row in ids.chunks(per).nth(self.page).unwrap().chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for &id in row {
                    let label = title(id);
                    let current = saved.word == Some(id);
                    let (r, response) =
                        ui.allocate_exact_size(vec2(width, 72.), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            current,
                            &label,
                        )
                    });
                    let p = ui.painter_at(r);
                    let hot = response.hovered() || response.has_focus();
                    p.rect(
                        r,
                        7,
                        BG,
                        Stroke::new(
                            if current { 2. } else { 1. },
                            if current {
                                PINK
                            } else if hot {
                                ICE
                            } else {
                                EDGE
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let strip =
                        egui::Rect::from_min_size(r.min + vec2(6., 6.), vec2(width - 12., 22.));
                    swatch(&p, strip, &label, tint(&label, colors));
                    let pos = r.min + vec2(7., 30.);
                    let mut size = 13.;
                    while size > 9.
                        && p.layout_no_wrap(label.clone(), display(size), WHITE)
                            .size()
                            .x
                            > width - 14.
                    {
                        size -= 0.5;
                    }
                    p.text(pos, egui::Align2::LEFT_TOP, &label, display(size), WHITE);
                    let mut detail = if current {
                        "Saved"
                    } else if def.options.contains(&id) {
                        "For this car"
                    } else {
                        "Shared"
                    }
                    .to_owned();
                    if let Some(key) = channel(&label, colors) {
                        detail.push_str(&format!(" · {}", paint::pretty(key)));
                    }
                    p.text(
                        pos + vec2(0., 19.),
                        egui::Align2::LEFT_TOP,
                        &detail,
                        egui::FontId::proportional(12.),
                        if current { PINK } else { ICE },
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.strong(&label);
                            ui.label(detail);
                            if let Some(item) = shop_item(id) {
                                ui.monospace(format!("Component {id:08X}  /  Item {item:08X}"));
                            } else {
                                ui.monospace(format!("Component {id:08X}"));
                            }
                        })
                        .clicked()
                        && !current
                    {
                        result = Some(Some(id));
                    }
                }
            });
        }
        ui.colored_label(MUTED, "Swatches approximate the material in neutral light.");
        result
    }
}
