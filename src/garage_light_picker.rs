use super::*;
use crate::studio_ui::{AMBER, BG, EDGE, ICE, PINK, WHITE, display};
use egui::{Color32, Stroke, vec2};

#[derive(Default)]
pub(in crate::garage) struct Browser {
    target: Option<(u64, usize)>,
    page: usize,
    wide: bool,
    query: String,
}
fn tone(label: &str) -> Color32 {
    let s = label.to_ascii_lowercase();
    for (key, rgb) in [
        ("90%", 0x252635),
        ("70%", 0x484956),
        ("50%", 0x717784),
        ("30%", 0xa5aeba),
        ("10%", 0xcbd2d9),
        ("warm", 0xffbc73),
        ("cool white", 0xbeeaff),
        ("white", 0xfff9eb),
        ("halogen", 0xffdf99),
        ("cyan", 0x51e9f5),
        ("red", 0xff444b),
        ("blue", 0x5391ff),
        ("yellow", 0xffe345),
        ("green", 0x44e979),
        ("mint", 0x92ffd3),
        ("orange", 0xff873c),
        ("gold", 0xffc544),
        ("pink", 0xff7db7),
        ("purple", 0xbe84ff),
        ("no tint", 0xe4f4f6),
    ] {
        if s.contains(key) {
            return Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
        }
    }
    Color32::TRANSPARENT
}
fn order(def: &Definition, id: u32) -> usize {
    let Some(b) = BULBS.get(&id) else { return 0 };
    let order = [
        "led_cool_white",
        "led_coolwhite",
        "led_white",
        "halogen_white",
        "halogen",
        "halogen_warm",
        "red",
        "orange",
        "gold",
        "yellow",
        "green",
        "mint",
        "cyan",
        "blue",
        "purple",
        "pink",
    ];
    if def.suffix() == BULB {
        order
            .iter()
            .position(|&k| k == b.token)
            .unwrap_or(order.len())
    } else {
        0
    }
}
impl Browser {
    fn choices(&self, d: &Definition, saved: &Installed) -> Vec<u32> {
        let active = d.current(saved);
        let family = d.family(saved);
        let q = self.query.to_ascii_lowercase();
        let mut out: Vec<_> = d
            .options
            .iter()
            .copied()
            .filter(|&id| {
                if !self.wide && active != Some(id) {
                    if let Some(b) = BULBS.get(&id) {
                        if !d.is_factory(id) && (family.is_none() || b.family != family) {
                            return false;
                        }
                    } else if d.suffix() != FRONT && !OBSERVED.contains(&id) {
                        return false;
                    }
                }
                q.is_empty()
                    || d.option_label(Some(id))
                        .to_ascii_lowercase()
                        .replace('’', "'")
                        .contains(&q.replace('’', "'"))
                    || format!("{id:08x}").contains(&q)
                    || shop_item(id).is_some_and(|k| format!("{k:08x}").contains(&q))
                    || catalogue()
                        .technical_names
                        .get(&id)
                        .is_some_and(|v| v.contains(&q))
                    || BULBS.get(&id).is_some_and(|b| b.token.contains(&q))
            })
            .collect();
        if d.suffix() == BULB {
            out.sort_by_key(|id| {
                (
                    Some(*id) != active,
                    !d.is_factory(*id),
                    BULBS[id].family != family,
                    order(d, *id),
                    BULBS[id].family,
                )
            });
        }
        out
    }
    pub(in crate::garage) fn review(
        &self,
        ui: &mut egui::Ui,
        d: &Definition,
        saved: &Installed,
        word: Option<u32>,
    ) {
        if let Some(id) = word {
            ui.monospace(format!("{}  ·  {id:08X}", d.evidence(id)));
            if let Some(b) = BULBS.get(&id) {
                if !b.direct && b.family.is_some() {
                    ui.weak("Color inferred from two matching identifiers.");
                }
                if b.family.is_none() && !b.direct {
                    ui.colored_label(
                        AMBER,
                        "This bulb appears on Yago’s Elegy. Its color is unknown.",
                    );
                }
            }
            if d.evidence(id) == "Derived ID" {
                ui.colored_label(
                    AMBER,
                    "This exact tint ID has no factory example. The game may ignore it.",
                );
            }
        }
        let detail = match (saved.linked(), word) {
            (true, None) => "Removes the matching inventory entry.",
            (true, Some(_)) if saved.word.is_none() => "Only the existing inventory entry changes.",
            (true, _) => "Keeps the existing inventory link and updates its part.",
            (false, Some(_)) if d.suffix() == FRONT && saved.word.is_none() => {
                "Adds a matching shop item and front lens tint."
            }
            _ => "Only the vehicle record changes. Inventory stays intact.",
        };
        ui.label(detail);
        ui.colored_label(
            AMBER,
            "Appearance and fit need testing on a spare manual save.",
        );
    }
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        d: &Definition,
        saved: &Installed,
        guid: u64,
    ) -> Option<Option<u32>> {
        let bulb = d.suffix() == BULB;
        let family = d.family(saved);
        let active = d.current(saved);
        if self.target != Some((guid, d.kind)) {
            *self = Self {
                target: Some((guid, d.kind)),
                ..Default::default()
            };
        }
        if bulb {
            if let Some(f) = family {
                ui.colored_label(
                    ICE,
                    format!(
                        "Family {} · {}",
                        (b'A' + f as u8) as char,
                        if active.is_some_and(|id| BULBS[&id].family == family) {
                            "on this car"
                        } else {
                            "from a factory build"
                        }
                    ),
                );
            } else {
                ui.weak("No bulb family identified for this model.");
            }
        }
        if d.suffix() != FRONT {
            let label = if bulb {
                "All bulb families · experimental"
            } else {
                "Include derived tints · experimental"
            };
            if ui.checkbox(&mut self.wide, label).changed() {
                self.page = 0;
            }
        }
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(ui.available_width())
                    .hint_text("Search color or ID…"),
            )
            .changed()
        {
            self.page = 0;
        }
        let ids = self.choices(d, saved);
        let cols = if ui.available_width() >= 492. {
            3
        } else if ui.available_width() >= 323. {
            2
        } else {
            1
        };
        let per = cols * 4;
        let pages = ids.len().div_ceil(per).max(1);
        self.page = self.page.min(pages - 1);
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{} options", ids.len()));
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Back"))
                    .clicked()
                {
                    self.page -= 1
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1
                }
            }
            if d.nullable && saved.is_recorded() && ui.button("Remove override").clicked() {
                picked = Some(None)
            }
        });
        if ids.is_empty() {
            ui.weak(if !self.query.is_empty() {
                "No matches in this selection."
            } else if bulb {
                "Select all families to explore unverified options."
            } else {
                "No further factory tints found. Enable derived options to experiment."
            });
        }
        let width = ((ui.available_width() + 6.) / cols as f32 - 6.)
            .floor()
            .min(285.);
        for row in ids.chunks(per).nth(self.page).unwrap_or(&[]).chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for &id in row {
                    let title = d.option_label(Some(id));
                    let selected = active == Some(id);
                    let (r, button) =
                        ui.allocate_exact_size(vec2(width, 64.), egui::Sense::click());
                    button.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            &title,
                        )
                    });
                    let p = ui.painter_at(r);
                    let stroke = if selected {
                        PINK
                    } else if button.hovered() || button.has_focus() {
                        ICE
                    } else {
                        EDGE
                    };
                    p.rect(
                        r,
                        7,
                        BG,
                        Stroke::new(if selected { 2. } else { 1. }, stroke),
                        egui::StrokeKind::Inside,
                    );
                    let color = tone(&title);
                    let anchor = r.min + vec2(23., 32.);
                    if color == Color32::TRANSPARENT {
                        p.text(anchor, egui::Align2::CENTER_CENTER, "?", display(18.), ICE);
                    } else {
                        for radius in [19., 15., 12.] {
                            p.circle_filled(
                                anchor,
                                radius,
                                color.gamma_multiply(if bulb { 0.16 } else { 0.06 }),
                            );
                        }
                        p.circle_filled(anchor, 10., color);
                        p.circle_stroke(anchor, 10., Stroke::new(1., WHITE.gamma_multiply(0.5)));
                        if bulb {
                            p.circle_filled(anchor, 5., WHITE.gamma_multiply(0.72));
                        }
                    }
                    let left = r.min + vec2(44., 10.);
                    let mut size = 14.;
                    while size > 10.
                        && p.layout_no_wrap(title.clone(), display(size), WHITE)
                            .size()
                            .x
                            > width - 50.
                    {
                        size -= 0.5;
                    }
                    p.text(left, egui::Align2::LEFT_TOP, &title, display(size), WHITE);
                    p.text(
                        left + vec2(0., 23.),
                        egui::Align2::LEFT_TOP,
                        if selected { "Saved" } else { d.evidence(id) },
                        egui::FontId::proportional(12.),
                        if selected { PINK } else { ICE },
                    );
                    if button
                        .on_hover_ui(|ui| {
                            ui.strong(&title);
                            ui.monospace(format!("Part {id:08X}"));
                            if let Some(item) = shop_item(id) {
                                ui.monospace(format!("Item {item:08X}"));
                            }
                            if let Some(b) = BULBS.get(&id) {
                                if !b.direct && b.family.is_some() {
                                    ui.weak("Color inferred from the component and shop IDs.");
                                }
                            } else if let Some(name) = catalogue().technical_names.get(&id) {
                                ui.weak(name);
                            }
                        })
                        .clicked()
                        && !selected
                    {
                        picked = Some(Some(id));
                    }
                }
            });
        }
        picked
    }
}
