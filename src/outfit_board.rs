use super::*;
use crate::studio_ui::{SKY, WHITE};
use egui::{Align2, Color32 as C, FontId, Rect, pos2, vec2};

pub(super) fn backdrop(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let key = egui::Id::new(("closet-backdrop", name));
    if let Some(tex) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return Some(tex);
    }
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(480, 480)
        .blur(4.)
        .to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    let handle = ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, handle.clone()));
    Some(handle)
}

impl WardrobePanel {
    pub(super) fn outfit_board(&self, ui: &mut egui::Ui) {
        let Some(Ok(view)) = &self.cached else { return };
        let (pieces, title) = if self.view == 0 {
            let Some(d) = &self.draft else { return };
            (&d.edit.pieces, outfit_name(d.edit.label))
        } else if let Some((_, worn)) = &view.active_record {
            (&worn.pieces, "Current look".into())
        } else {
            return;
        };
        let area = ui.max_rect();
        let p = ui.painter_at(area);
        p.text(
            area.min,
            Align2::LEFT_TOP,
            format!(
                "{}   /   {} pieces",
                self.who.name().to_uppercase(),
                pieces.len()
            ),
            FontId::proportional(14.),
            SKY,
        );
        let heading = p.layout(
            title,
            FontId::new(39., egui::FontFamily::Name("ocean".into())),
            WHITE,
            area.width(),
        );
        let y = area.top() + 22. + heading.size().y;
        p.galley(area.min + vec2(0., 22.), heading, WHITE);
        if pieces.is_empty() || area.bottom() - y < 90. {
            return;
        }
        let mut order: Vec<_> = pieces
            .iter()
            .map(|piece| {
                let id = piece.garment;
                let title = garment_name(id, self.who);
                let category = garment_category(id, self.who);
                let words = format!("{category} {title}").to_lowercase();
                let rank = if ["tank", "shirt", "jacket", "hoodie", "tops", "sweater"]
                    .iter()
                    .any(|w| words.contains(w))
                {
                    0
                } else if ["jeans", "trousers", "pants", "shorts", "skirt", "bottoms"]
                    .iter()
                    .any(|w| words.contains(w))
                {
                    1
                } else {
                    2
                };
                (rank, id, title, category)
            })
            .collect();
        order.sort_by_key(|e| e.0);
        let space = Rect::from_min_max(pos2(area.left(), y + 7.), area.max);
        let per = if space.height() < 255. { 3 } else { 5 };
        let key = ui.id().with((
            "rack",
            self.who.name(),
            self.view,
            self.draft.as_ref().map(|d| d.key),
        ));
        let pages = order.len().div_ceil(per);
        let mut page = ui
            .data_mut(|d| d.get_temp::<usize>(key))
            .unwrap_or(0)
            .min(pages - 1);
        if pages > 1 {
            let r = Rect::from_min_size(pos2(area.right() - 100., area.top()), vec2(98., 26.));
            if ui
                .put(
                    r,
                    egui::Button::new(format!("{} / {}   ›", page + 1, pages)),
                )
                .clicked()
            {
                page = (page + 1) % pages;
                ui.data_mut(|d| d.insert_temp(key, page));
            }
        }
        let shown = order.iter().skip(page * per).take(per);
        let n = shown.len();
        for (i, (_, id, title, category)) in shown.enumerate() {
            let (x, w, j, count) = if n <= 2 {
                (0., 1., i, n)
            } else if i < 2 {
                (0., 0.64, i, 2)
            } else {
                (0.66, 0.34, i - 2, n - 2)
            };
            let h = space.height() / count as f32;
            let r = Rect::from_min_size(
                space.min + vec2(x * space.width(), j as f32 * h),
                vec2(space.width() * w, h),
            )
            .shrink(4.);
            let (photo, shape) = catalog::garment_row(ui.ctx(), *id, self.who.name());
            let hint = if shape {
                format!("{title} · Shape only")
            } else {
                title.clone()
            };
            ui.interact(r, key.with((i, id)), egui::Sense::hover())
                .on_hover_text(hint);
            if i >= 2 || photo.is_none() {
                p.rect_filled(r, 9., C::from_black_alpha(52));
            }
            let hidden = self.view == 0
                && self
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.hidden.contains_key(id));
            if let Some(tex) = photo {
                let box_r = r.shrink(5.);
                let size = tex.size_vec2()
                    * (box_r.width() / tex.size_vec2().x).min(box_r.height() / tex.size_vec2().y);
                p.image(
                    tex.id(),
                    Rect::from_center_size(box_r.center(), size),
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    C::WHITE,
                );
                if shape || hidden {
                    p.rect_filled(
                        Rect::from_min_size(pos2(r.left(), r.bottom() - 19.), vec2(r.width(), 19.)),
                        4.,
                        C::from_black_alpha(210),
                    );
                    p.text(
                        r.center_bottom(),
                        Align2::CENTER_BOTTOM,
                        if hidden {
                            "Print hidden · reference"
                        } else {
                            "Shape only"
                        },
                        FontId::proportional(12.),
                        SKY,
                    );
                }
            } else {
                let label = p.layout(
                    title.clone(),
                    FontId::proportional(14.),
                    WHITE,
                    r.width() - 6.,
                );
                let label = if label.size().y > r.height() {
                    p.layout(
                        category.to_string(),
                        FontId::proportional(13.),
                        WHITE,
                        r.width(),
                    )
                } else {
                    label
                };
                p.with_clip_rect(r)
                    .galley(r.center() - label.size() * 0.5, label, WHITE);
            }
        }
    }
}
