//! Stitching has its own packed component and (sometimes) an attached item.
//! Both hashes must agree with the compiled parts index before sharing a color.
use super::*;
use crate::studio_ui::{AMBER, BG, EDGE, ICE, MUTED, PINK, WHITE, display};

pub(super) struct Tone {
    pub(super) label: String,
    pub(super) key: String,
    pub(super) rgb: Option<[u8; 3]>,
}
const SLOT: &str = "respray_int_stitching";
impl Definition {
    pub(in crate::garage) fn stitching(&self) -> bool {
        self.suffix() == SLOT
    }
}
pub(super) fn tone(word: u32) -> Option<&'static Tone> {
    catalogue().threads.get(&word)
}
// Approximate family chips for numbered variants. These are display-only.
// Linked body paints and generic wear entries have no fixed RGB.
pub(super) const FAMILIES: [(&str, usize, u32); 16] = [
    ("black", 3, 0x232530),
    ("blue", 6, 0x4565aa),
    ("brown", 10, 0x754737),
    ("cream", 4, 0xe1d3b4),
    ("beige", 6, 0xb8a284),
    ("green", 8, 0x467550),
    ("grey", 4, 0x828897),
    ("orange", 5, 0xe0773c),
    ("pink", 5, 0xe289a5),
    ("purple", 4, 0x914db9),
    ("red", 8, 0xb13a47),
    ("worn", 4, 0),
    ("paint", 3, 0),
    ("off_white", 2, 0xeee9de),
    ("white", 4, 0xfafaef),
    ("yellow", 4, 0xf8d66e),
];

pub(super) fn title(key: &str) -> String {
    if key == "tanker_red_oxide" {
        return "Earthy".to_owned();
    }
    if let Some(ch) = key.strip_prefix("paint") {
        return format!("Body paint {ch}");
    }
    key.split('_')
        .map(|s| {
            let mut s = s.to_owned();
            s[..1].make_ascii_uppercase();
            if let Some(ix) = s.find(|c: char| c.is_ascii_digit()) {
                s.insert(ix, ' ')
            }
            s
        })
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn resolve(data: &mut Catalogue) {
    let kind = data.slots.iter().position(|(s, _)| s == SLOT).unwrap();
    let mut keys: Vec<_> = paint::color_keys()
        .chain(["dark_beechwood_brown"])
        .map(|key| (key.to_owned(), crate::paint_palette::rgb(key)))
        .collect();
    for (family, n, rgb) in FAMILIES {
        let [_, r, g, b] = rgb.to_be_bytes();
        keys.extend((1..=n).map(|i| (format!("{family}{i}"), (rgb != 0).then_some([r, g, b]))));
    }
    for (key, rgb) in keys {
        let packed = format!("cmn_respray_int_stitching_colour_{key}");
        let id = game_hash(&packed);
        if data.loose.get(&id) != Some(&kind)
            || data.items.get(&id) != Some(&game_hash(&format!("vehiclemod_{packed}")))
        {
            continue;
        }
        let label = title(&key);
        data.technical_names.insert(id, packed);
        data.threads.insert(id, Tone { label, key, rgb });
    }
}
#[derive(Default)]
pub(in crate::garage) struct Browser {
    shared: bool,
    search: String,
    page: usize,
    guid: Option<u64>,
}
impl Browser {
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        def: &Definition,
        saved: &Installed,
        guid: u64,
    ) -> Option<Option<u32>> {
        if self.guid != Some(guid) {
            *self = Self {
                guid: Some(guid),
                ..Self::default()
            };
        }
        let current = def.current(saved);
        let mut result = None;
        let roof = def.roof_color();
        if roof {
            ui.colored_label(
                AMBER,
                "Experimental roof paint. The roof material can hide the color.",
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_value(&mut self.shared, false, "For this car")
                    .changed()
                {
                    self.page = 0;
                    self.search.clear();
                }
                if saved.word.is_some()
                    && ui
                        .selectable_value(&mut self.shared, true, "Shared colors")
                        .changed()
                {
                    self.page = 0;
                    self.search.clear();
                }
                if def.nullable
                    && saved.is_recorded()
                    && ui.small_button("Restore unmodified").clicked()
                {
                    result = Some(None);
                }
            });
        }
        let shared = !roof && self.shared && saved.word.is_some();
        if shared {
            ui.colored_label(AMBER,"Experimental on this car. Only colors with matching part and inventory IDs are shown.");
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(ui.available_width().min(240.))
                        .hint_text("Color, shop name or ID"),
                )
                .changed()
            {
                self.page = 0;
            }
            if !self.search.is_empty() && ui.small_button("Clear").clicked() {
                self.search.clear();
                self.page = 0;
            }
        });
        let data = catalogue();
        let tones = if roof { &data.roofs } else { &data.threads };
        let search = self.search.to_lowercase();
        let mut choices: Vec<_> = if shared {
            data.threads.keys().copied().collect()
        } else {
            def.options.clone()
        };
        choices.retain(|&id| {
            let Some(t) = tones.get(&id) else {
                return false;
            };
            let alias = data.names.get(&id).map_or("", String::as_str);
            let shop = crate::respray_catalog::named(&t.key).map_or("", |p| p.name);
            let text = format!(
                "{} {} {alias} {shop} {id:08x} {:08x}",
                t.label, t.key, data.items[&id]
            )
            .to_lowercase();
            search
                .split_whitespace()
                .all(|q| text.contains(q.trim_start_matches("0x")))
        });
        choices.sort_by_cached_key(|&id| {
            let t = &tones[&id];
            (
                current != Some(id),
                roof && !def.is_factory(id),
                !t.key.starts_with("paint"),
                t.label.clone(),
            )
        });
        if choices.is_empty() {
            ui.weak("No matching colors. Clear the filter to see all choices.");
            return result;
        }
        let cols = ((ui.available_width() + 6.) / 132.).floor().clamp(1., 5.) as usize;
        let per_page = cols * 3;
        let pages = choices.len().div_ceil(per_page);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ICE, format!("{} colors", choices.len()));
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
        let width = ((ui.available_width() - 6. * (cols - 1) as f32) / cols as f32)
            .floor()
            .min(200.);
        for row in choices
            .chunks(per_page)
            .nth(self.page)
            .unwrap()
            .chunks(cols)
        {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for &id in row {
                    let active = current == Some(id);
                    let t = &tones[&id];
                    let (r, response) =
                        ui.allocate_exact_size(egui::vec2(width, 68.), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            active,
                            &t.label,
                        )
                    });
                    let p = ui.painter_at(r);
                    let hot = response.hovered() || response.has_focus();
                    p.rect(
                        r,
                        7,
                        BG,
                        egui::Stroke::new(
                            if active { 2. } else { 1. },
                            if active {
                                PINK
                            } else if hot {
                                ICE
                            } else {
                                EDGE
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let band = egui::Rect::from_min_max(
                        r.min + egui::vec2(5., 5.),
                        r.right_top() + egui::vec2(-5., 23.),
                    );
                    let color = t
                        .rgb
                        .map(|[r, g, b]| egui::Color32::from_rgb(r, g, b))
                        .unwrap_or(MUTED);
                    p.rect_filled(band, 4, egui::Color32::from_rgb(44, 44, 62));
                    if roof {
                        if t.rgb.is_some() {
                            p.rect_filled(band, 4, color);
                        } else {
                            p.text(
                                band.center(),
                                egui::Align2::CENTER_CENTER,
                                "—",
                                display(13.),
                                MUTED,
                            );
                        }
                    } else {
                        for i in 0..((band.width() - 5.) / 9.) as usize {
                            let at = band.left_center() + egui::vec2(5. + 9. * i as f32, 1.5);
                            p.line_segment(
                                [at, at + egui::vec2(5., -3.)],
                                egui::Stroke::new(2.5, color),
                            );
                        }
                    }
                    let pos = r.min + egui::vec2(8., 26.);
                    let mut size = 13.;
                    while size > 9.
                        && p.layout_no_wrap(t.label.clone(), display(size), WHITE)
                            .size()
                            .x
                            > width - 14.
                    {
                        size -= 0.5;
                    }
                    p.text(pos, egui::Align2::LEFT_TOP, &t.label, display(size), WHITE);
                    let note = if active {
                        "Saved"
                    } else if roof {
                        if def.is_factory(id) {
                            "Factory"
                        } else {
                            "Roof paint"
                        }
                    } else if def.options.contains(&id) {
                        "For this car"
                    } else {
                        "Shared"
                    };
                    p.text(
                        pos + egui::vec2(0., 18.),
                        egui::Align2::LEFT_TOP,
                        note,
                        egui::FontId::proportional(12.),
                        if active { PINK } else { ICE },
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.strong(&t.label);
                            if !roof && let Some(alias) = data.names.get(&id) {
                                ui.label(format!("Stitching label · {alias}"));
                            }
                            if let Some(shop) = crate::respray_catalog::named(&t.key) {
                                ui.label(format!("Paint name · {}", shop.name));
                            }
                            ui.monospace(format!(
                                "Component {id:08X}  /  Item {:08X}",
                                data.items[&id]
                            ));
                            if let Some(key) = data.technical_names.get(&id) {
                                ui.label(key);
                            } else {
                                ui.label("Color name unknown");
                            }
                        })
                        .clicked()
                        && !active
                    {
                        result = Some(Some(id));
                    }
                }
            });
        }
        if roof {
            ui.weak("Swatches are approximate. A dash means no fixed preview.");
        } else {
            ui.weak(
                "Thread colors are approximate. Gray samples can represent body paint or wear.",
            );
        }
        result
    }
}
#[cfg(test)]
#[path = "garage_stitching_tests.rs"]
mod tests;
