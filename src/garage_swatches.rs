//! Body and highlight swatches share a layout, but their evidence differs.
use super::*;
use crate::studio_ui::{BG, EDGE, ICE, MUTED, PINK, WHITE, display};

const NEW: &[u32] = &[
    0x3662d502, 0xa468cf1e,
    0x1c74a012, 0x1c847ad3, 0x31db0629, 0x33080e24, 0x3dcb210c, 0x3f8f04f2, 0x527a5e25, 0x60eadf26,
    0x769a90de, 0x97f40061, 0x9f53df95, 0xa84c42b3, 0xb22f2d8d, 0xb8b46887, 0xd1ff5594, 0xd3df4c5d,
    0xea263db1, 0xf85d7a3e, 0xfa2c819c, 0x3b158e50, 0x83333758, 0xe21a4c37, 0x7fe3233b, 0xda24fc16,
];

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn new_color_factory_evidence_and_search() {
        let words: BTreeSet<_> = stock::glass_sources()
            .flat_map(|(_, _, words)| words.iter().copied())
            .collect();
        let mut known = 0;
        let mut exact = 0;
        let mut seen = 0;
        for &item in NEW {
            let product = shop::find(shop::BODY, item).unwrap();
            let key = product.stem.unwrap();
            assert_eq!(shop::named(key).unwrap().id, item);
            assert!(matches(key, &product.name.to_lowercase(), "New"));
            assert!(matches(
                key,
                &format!("0x{:08x}", product.model),
                product.family
            ));
            assert!(matches(key, &format!("{item:08x}"), ""));
            let mut hits = 0;
            for ch in 1..=5 {
                for (field, token) in [(Field::Color, "colour"), (Field::Specular, "specular")] {
                    let part = game_hash(&format!("cmn_paint{ch}_{token}_{key}"));
                    assert_eq!(component_id(ch, field, key), Some(part));
                    let recorded = words.contains(&part);
                    assert_eq!(
                        catalogue()[&part].evidence == Evidence::Recorded,
                        recorded,
                        "{key} {part:08x}"
                    );
                    hits += usize::from(recorded);
                }
            }
            known += hits;
            seen += usize::from(hits > 0);
            exact += usize::from(evidence(BODY, Field::Color, key) == Some(Evidence::Recorded));
        }
        assert_eq!((NEW.len(), known, seen, exact), (26, 56, 15, 6));
    }


}

fn matches(name: &str, query: &str, family: &str) -> bool {
    let product = shop::named(name);
    let keep = match family {
        "" => true,
        "Numbered" => crate::paint_palette::numbered(name).is_some(),
        "Metals" => trim::METALS.contains(&name),
        "New" => product.is_some_and(|p| NEW.contains(&p.id)),
        f => product.is_some_and(|p| p.family == f),
    };
    if !keep || query.is_empty() {
        return keep;
    }
    let mut terms = pretty(name).to_lowercase();
    if trim::METALS.contains(&name) {
        terms.push_str(&format!(" {name} metal"));
    }
    if crate::paint_palette::numbered(name).is_some() {
        terms.push_str(&format!(" {name} numbered"));
    }
    if let Some(p) = product {
        terms.push_str(&format!(
            " {name} {:08x} {:08x} {}",
            p.id,
            p.model,
            p.family.to_lowercase()
        ));
    }
    query
        .split_whitespace()
        .all(|term| terms.contains(term.trim_start_matches("0x")))
}

pub(super) fn palette(
    ui: &mut egui::Ui,
    enabled: bool,
    channels: &[u8],
    field: Field,
    names: &[&'static str],
    choice: &mut Option<&'static str>,
    search: &mut String,
    family: &mut &'static str,
    page: &mut usize,
    derived: bool,
    trim_site: Option<usize>,
) {
    let numbered = names.iter().any(|key| crate::paint_palette::numbered(key).is_some());
    let metals = names.iter().any(|key| trim::METALS.contains(key));
    if (!numbered && *family == "Numbered") || (!metals && *family == "Metals") {
        *family = "";
        *page = 0;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(7., 4.);
        ui.spacing_mut().interact_size.y = 25.;
        ui.spacing_mut().item_spacing = egui::vec2(5., 4.);
        if ui
            .add(
                egui::TextEdit::singleline(search)
                    .id_salt(("paint-filter", field as usize))
                    .hint_text("Name, code or item ID")
                    .desired_width(175.),
            )
            .changed()
        {
            *page = 0;
        }
        if !search.is_empty() && ui.small_button("Clear").clicked() {
            search.clear();
            *page = 0;
        }
        if ui.selectable_value(family, "", "All").changed() {
            *page = 0;
        }
        if ui
            .selectable_value(family, "New", "New colors")
            .on_hover_text(
                "Newly identified colors. Enable derived colors to include unobserved channels.",
            )
            .changed()
        {
            *page = 0;
        }
        if numbered && ui.selectable_value(family, "Numbered", "Numbered").changed() {
            *page = 0;
        }
        if metals && ui.selectable_value(family, "Metals", "Metals").changed() {
            *page = 0;
        }
        for tab in shop::FAMILIES {
            if ui.selectable_value(family, tab, tab).changed() {
                *page = 0;
            }
        }
    });
    if numbered {
        ui.weak("Numbered highlights use factory IDs. Swatches approximate the color family only.");
    }
    let q = search.trim().to_lowercase();
    let mut swatches: Vec<_> = names
        .iter()
        .copied()
        .filter(|k| matches(k, &q, family))
        .collect();
    swatches.sort_by_cached_key(|key| {
        let family = shop::named(key).map_or("", |p| p.family);
        let index = [
            "Black", "Gray", "White", "Beige", "Brown", "Red", "Orange", "Yellow", "Green", "Blue",
            "Purple", "Pink",
        ]
        .iter()
        .position(|&f| f == family)
        .unwrap_or(12);
        let [r, g, b] = crate::paint_palette::rgb(key)
            .unwrap_or([128; 3])
            .map(u32::from);
        (*key != q, index, 299 * r + 587 * g + 114 * b)
    });
    if swatches.is_empty() {
        if q == "earthy" && !derived {
            ui.colored_label(ICE,"Show derived colors to try Earthy. Its individual layers are experimental.");
        } else if !derived {
            ui.weak("No alternative in the recorded colors. Try clearing filters or showing derived colors.");
        } else {
            ui.weak("No alternative matches. Try removing the search or choosing All.");
        }
        return;
    }
    let cols = ((ui.available_width() + 8.) / 139.).floor().clamp(1., 7.) as usize;
    let per = cols * 3;
    let total = swatches.len();
    let pages = total.div_ceil(per);
    *page = (*page).min(pages - 1);
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(
            ICE,
            format!("{total} {}", if total == 1 { "match" } else { "matches" }),
        );
        if pages > 1 {
            if ui
                .add_enabled(*page > 0, egui::Button::new("Previous colors"))
                .clicked()
            {
                *page -= 1;
            }
            ui.label(format!("{} / {pages}", *page + 1));
            if ui
                .add_enabled(*page + 1 < pages, egui::Button::new("Next colors"))
                .clicked()
            {
                *page += 1;
            }
        }
    });
    let w = ((ui.available_width() - 8. * (cols - 1) as f32) / cols as f32)
        .floor()
        .min(215.);
    for row in swatches.chunks(per).nth(*page).unwrap().chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            for &key in row {
                let part = trim_site.and_then(|site| trim::part(site, key));
                let evidence = part.map(|p|p.evidence).unwrap_or_else(|| evidence(channels, field, key).unwrap());
                let selected = *choice == Some(key);
                let caption = format!("{}{}", pretty(key), evidence.mark());
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(w, 69.),
                    if enabled {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &caption)
                });
                let hot = enabled && (response.hovered() || response.has_focus());
                let p = ui.painter_at(rect);
                let border = if selected {
                    PINK
                } else if hot {
                    ICE
                } else {
                    EDGE
                };
                p.rect(
                    rect,
                    8,
                    BG,
                    egui::Stroke::new(if selected { 2. } else { 1. }, border),
                    egui::StrokeKind::Inside,
                );
                let [r, g, b] = crate::paint_palette::rgb(key).unwrap_or([128; 3]);
                let color = egui::Color32::from_rgb(r, g, b);
                let strip = egui::Rect::from_min_size(
                    rect.min + egui::vec2(5., 5.),
                    egui::vec2(w - 10., 23.),
                );
                p.rect_filled(strip, 5, color);
                if selected {
                    let center = strip.right_center() - egui::vec2(13., 0.);
                    p.circle_filled(center, 8., BG);
                    p.circle_filled(center, 4., PINK);
                }
                let origin = rect.min + egui::vec2(9., 29.);
                let size = if p
                    .layout_no_wrap(caption.clone(), display(13.), WHITE)
                    .size()
                    .x
                    > w - 16.
                {
                    11.5
                } else {
                    13.
                };
                p.text(
                    origin,
                    egui::Align2::LEFT_TOP,
                    &caption,
                    display(size),
                    if enabled { WHITE } else { MUTED },
                );
                let (detail, ink) = match evidence {
                    Evidence::Recorded => ("Recorded", ICE),
                    Evidence::Parallel => ("Other channels", MUTED),
                    Evidence::ShopOnly if part.is_some() => ("Derived", PINK),
                    Evidence::ShopOnly => ("Shop ID only", PINK),
                };
                p.text(
                    origin + egui::vec2(0., 18.),
                    egui::Align2::LEFT_TOP,
                    detail,
                    egui::FontId::proportional(11.5),
                    ink,
                );
                let response = if enabled {
                    response.on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    response
                };
                if response
                    .on_hover_ui(|ui| {
                        ui.strong(pretty(key));
                        if let Some(p) = part {
                            ui.monospace(format!("{:08X}   {}", game_hash(&p.name), p.name));
                        } else if let Some(product) = shop::named(key) {
                            ui.monospace(format!(
                                "Item {:08X}  /  Model {:08X}",
                                product.id, product.model
                            ));
                        }
                        for &ch in channels {
                            if let Some(id) = component_id(ch, field, key) {
                                let component = &catalogue()[&id];
                                ui.monospace(format!("{id:08X}   {}", component.name));
                            }
                        }
                        ui.weak("Approximate swatch. In-game results need testing.");
                    })
                    .clicked()
                    && enabled
                {
                    *choice = (!selected).then_some(key);
                }
            }
        });
    }
}
