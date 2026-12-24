//! Ocean Drive. Cards only select a record or stage a garment in the existing editor.
use crate::studio_ui::{self as skin, ICE, Icon, MUTED, PINK, SKY, WHITE, display};
use eframe::egui::{
    self, Align, Align2, Color32 as C, FontId, Layout, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, Ui, UiBuilder, pos2, vec2,
};
use std::collections::HashSet;
pub const NIGHT: C = C::from_rgb(11, 16, 28);
const LINE: C = C::from_rgb(57, 74, 94);
pub struct Card<'a> {
    pub id: u64,
    pub title: &'a str,
    pub detail: String,
    pub selected: bool,
    pub image: Option<u32>,
    /// Marks a car with saved damage or dirt.
    pub repair: bool,
}
#[derive(Default)]
pub struct Inventory {
    pub expanded: bool,
    pub favorites: bool,
    /// Fill a tall area with rows of cards instead of a one-row dock.
    pub grid: bool,
    stars: HashSet<u64>,
    /// Where the last clicked card was, so its picture can fly from there.
    pub from: Option<Rect>,
    page: usize,
    filter: Option<egui::Id>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_inspector_keeps_faces_visible_without_stretching() {
        for (width, height, edge) in [(446.,503.,174.), (658.,642.,220.), (962.,800.,250.)] {
            let ratio = (width/height)/(16./9.);
            for face in [0.39,0.54] {
                let center = 0.5 * (1. + edge / width);
                let uv = portrait_uv(ratio, face, center);
                let x = (face-uv.left())/uv.width();
                assert!(uv.left()>=0. && uv.right()<=1.);
                assert!((uv.aspect_ratio()-ratio).abs()<1e-5);
                assert!(x * width > edge + 50. && x * width < width - 50.);
                assert!(uv.left()==0. || (x-center).abs()<1e-5);
            }
        }
    }
}

fn panel(ui: &mut Ui, rect: Rect, key: &str) -> Ui {
    let mut sub = ui.new_child(
        UiBuilder::new()
            .id_salt(key)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    sub.set_clip_rect(rect.intersect(ui.clip_rect()));
    sub
}
fn pad(width: f32) -> f32 {
    (width * 0.029).clamp(14., 48.)
}

pub fn layout(ui: &Ui, expanded: bool, with_dock: bool) -> (Rect, Rect) {
    let r = ui.max_rect();
    let h = if !with_dock {
        0.
    } else if expanded {
        r.height()
    } else {
        (r.height() * 0.302).clamp(142., 237.)
    };
    let y = r.bottom() - h;
    (
        Rect::from_min_max(r.min, pos2(r.right(), y)),
        Rect::from_min_max(pos2(r.left(), y), r.max),
    )
}

// Keep the face in the exposed part of the photo as the inspector grows.
fn portrait_uv(ratio: f32, face: f32, visible_center: f32) -> Rect {
    let width = ratio.min(1.);
    let height = ratio.recip().min(1.);
    let x = (face - visible_center * width).clamp(0., 1. - width);
    let y = (0.32 - 0.37 * height).clamp(0., 1. - height);
    Rect::from_min_size(pos2(x,y), vec2(width,height))
}

pub fn scene<R>(
    ui: &mut Ui,
    r: Rect,
    photo: Option<TextureHandle>,
    portrait: Option<f32>,
    caption: &str,
    title: &str,
    subtitle: &str,
    scroll: impl std::hash::Hash,
    details: bool,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let m = pad(r.width());
    let focus = skin::focus_mode(ui.ctx());
    let narrow = r.width() < 890. || focus;
    let width = if narrow {
        r.width() - m * 2.
    } else if details {
        (r.width() * 0.60).clamp(660., 955.).min(r.width() - 295.)
    } else {
        (r.width() * 0.43).clamp(538., 710.)
    };
    let p = ui.painter_at(r);
    p.rect_filled(r, 0, NIGHT);
    let img = Rect::from_min_max(
        pos2(
            r.left() + (width - r.height().min(700.) * 0.29).max(0.),
            r.top(),
        ),
        r.max,
    );
    if !narrow {
        if let Some(tex) = photo.as_ref() {
            let mut layer = panel(ui, img, "ocean-hero");
            layer.set_clip_rect(img);
            let center = (r.left() + width + m + r.right()) * 0.5;
            skin::crossfade(layer.painter(), egui::Id::new("stage-photo"), Some(tex), |p, tex| {
                let uv = if let Some(face) = portrait {
                    portrait_uv(img.aspect_ratio() / tex.aspect_ratio(), face, (center-img.left())/img.width())
                } else {
                    skin::cover_uv(img.size(), tex, pos2(0.5, 0.51), 1.)
                };
                p.image(tex.id(), img, uv, C::WHITE);
            });
            let fade = Rect::from_min_max(
                img.min,
                pos2((r.left() + width + 125.).min(img.right()), img.bottom()),
            );
            skin::contrast_overlay(&p, fade, 255, 0);
            skin::fade_down(&p, img, 0, 230);
        }
        let x = r.right() - m;
        let y = r.bottom() - m.min(24.);
        let limit = (r.width() - width - 3. * m).max(90.);
        let mut font = FontId::new(
            (limit * 0.118).clamp(32., 78.),
            egui::FontFamily::Name("ocean".into()),
        );
        let measured = p.layout_no_wrap(title.into(), font.clone(), WHITE).size().x;
        font.size *= (limit / measured.max(1.)).min(1.);
        let a = Align2::RIGHT_BOTTOM;
        let baseline = pos2(x, y - 43.);
        p.text(
            baseline + vec2(0., 3.),
            a,
            title,
            font.clone(),
            C::from_black_alpha(130),
        );
        p.text(baseline, a, title, font.clone(), WHITE);
        p.text(
            pos2(x, baseline.y - font.size * 1.33),
            a,
            caption,
            display(12.),
            ICE,
        );
        p.text(pos2(x, y - 20.), a, subtitle, display(15.), WHITE);
        p.text(
            pos2(x, y),
            a,
            if photo.is_some() {
                "Reference photo"
            } else {
                "No reference photo"
            },
            FontId::proportional(12.),
            MUTED,
        );
    }
    let y = (r.height() * 0.043).clamp(8., 26.);
    let card = Rect::from_min_size(r.min + vec2(m, y), vec2(width, r.height() - 2. * y));
    p.rect(
        card,
        16,
        C::from_rgba_unmultiplied(16, 24, 39, 248),
        Stroke::new(1., LINE),
        StrokeKind::Inside,
    );
    let mut sub = panel(ui, card.shrink2(vec2(19., 14.)), "ocean-inspector");
    sub.spacing_mut().scroll.bar_width = 6.;
    sub.spacing_mut().scroll.bar_inner_margin = 8.;
    sub.spacing_mut().interact_size.y = 28.;
    sub.spacing_mut().button_padding = vec2(9., 5.);
    sub.spacing_mut().item_spacing.y = 7.;
    skin::vice_scroll(
        &mut sub,
        egui::ScrollArea::vertical()
            .id_salt(("ocean-fields", scroll))
            .auto_shrink([false, false]),
        |ui| {
            ui.set_width(ui.available_width());
            if narrow {
                ui.label(
                    egui::RichText::new(format!("{title}   /   {subtitle}"))
                        .font(display(17.))
                        .color(ICE),
                );
            }
            contents(ui)
        },
    )
    .inner
}

pub fn tabs<T: Copy + PartialEq, const N: usize>(
    ui: &mut Ui,
    selected: &mut T,
    values: [(T, &str); N],
) {
    let id = ui.make_persistent_id(("ocean-tabs", values[0].1));
    let mut line = None;
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.spacing_mut().button_padding = vec2(3., 4.);
        for (key, title) in values {
            let active = *selected == key;
            let b = ui.add(
                egui::Button::new(
                    egui::RichText::new(title)
                        .font(display(13.))
                        .color(if active { SKY } else { MUTED }),
                )
                .frame(false),
            );
            if active {
                line = Some(b.rect);
            } else if b.has_focus() || b.hovered() {
                ui.painter().hline(b.rect.x_range(), b.rect.bottom() + 1., Stroke::new(1., SKY.gamma_multiply(0.6)));
            }
            if b.clicked() {
                *selected = key;
            }
        }
    });
    if let Some(on) = line {
        // The line slides along a row, and jumps when the tabs wrap onto another.
        let left = ui.max_rect().left();
        let x = skin::glide(ui.ctx(), id.with("x"), on.left() - left, 0.28);
        let w = skin::glide(ui.ctx(), id.with("w"), on.width(), 0.28);
        ui.painter().add(skin::gradient_box(Rect::from_min_size(pos2(left + x, on.bottom()), vec2(w, 2.5)), 1.));
    }
    let y = row.response.rect.bottom() + 2.;
    ui.painter()
        .hline(ui.max_rect().x_range(), y, Stroke::new(1., LINE));
}
impl Inventory {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        owner: Option<&str>,
        filter: impl std::hash::Hash,
        items: &[Card<'_>],
        enabled: bool,
        filters: impl FnOnce(&mut Ui),
    ) -> Option<u64> {
        let p = ui.painter_at(area);
        p.rect_filled(area, 0, NIGHT);
        p.add(skin::gradient_box(
            Rect::from_min_size(area.min, vec2(area.width(), 1.)),
            0.,
        ));
        let margin = pad(area.width());
        let body = area.shrink2(vec2(margin, 10.));
        let mut dock = panel(ui, body, "inventory");
        dock.set_clip_rect(area.intersect(ui.clip_rect()));
        dock.spacing_mut().button_padding = vec2(9., 4.);
        dock.spacing_mut().item_spacing = vec2(6., 6.);
        dock.spacing_mut().interact_size.y = 28.;
        let head = if self.grid { 76. } else { 34. };
        let cols = ((body.width() / if self.grid { 152. } else if owner.is_some() { 178. } else { 248. }).floor() as usize)
            .clamp(2, if owner.is_some() { 9 } else { 7 });
        let rows = if self.expanded || self.grid {
            ((body.height() - head - 12.) / if self.grid { 164. } else { 148. }).floor().max(1.) as usize
        } else {
            1
        };
        let count = rows * cols;
        let filtered: Vec<_> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| !self.favorites || self.stars.contains(&item.id))
            .collect();
        let total = filtered.len();
        let pages = total.div_ceil(count).max(1);
        let key = egui::Id::new((filter, owner, self.favorites, cols, rows));
        if self.filter != Some(key) {
            self.filter = Some(key);
            self.page = filtered.iter().position(|(_, i)| i.selected).unwrap_or(0) / count;
        }
        self.page = self.page.min(pages - 1);
        if dock.rect_contains_pointer(area) && !dock.ctx().wants_keyboard_input() {
            if self.page + 1 < pages
                && dock.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight))
            {
                self.page += 1;
            }
            if self.page > 0
                && dock.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft))
            {
                self.page -= 1;
            }
            if self.expanded
                && dock.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.expanded = false;
            }
        }
        if self.grid && dock.rect_contains_pointer(area) {
            let turn = dock.input(|i| i.raw_scroll_delta.y);
            if turn < -0.5 && self.page + 1 < pages {
                self.page += 1;
            } else if turn > 0.5 && self.page > 0 {
                self.page -= 1;
            }
        }
        let cramped = area.width() < 990.;
        let controls = if cramped { 120. } else { 216. };
        let mut left = panel(
            &mut dock,
            Rect::from_min_max(body.min, pos2(if self.grid { body.right() } else { body.right() - controls }, body.top() + head)),
            "inventory-options",
        );
        let row = |ui: &mut Ui, draw: &mut dyn FnMut(&mut Ui)| {
            if head > 34. { ui.horizontal_wrapped(|ui| draw(ui)); } else { ui.horizontal_centered(|ui| draw(ui)); }
        };
        let mut filters = Some(filters);
        row(&mut left, &mut |ui: &mut Ui| {
            if area.width() >= 1140. && (owner.is_none() || area.width() >= 1260.) {
                let (icon, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
                skin::icon(ui.painter(), icon.center(), Icon::Bag, SKY);
                ui.label(egui::RichText::new("Inventory").font(display(19.)));
                ui.add_space(12.);
            }
            if let Some(filters) = filters.take() {
                filters(ui);
            }
            ui.toggle_value(
                &mut self.favorites,
                if cramped { "★" } else { "★  Favorites" },
            )
            .on_hover_text("Show favorites for this session");
        });
        let mut right = panel(
            &mut dock,
            Rect::from_min_max(
                pos2(body.right() - controls, body.top() + head - 34.),
                pos2(body.right(), body.top() + head),
            ),
            "inventory-nav",
        );
        right.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !self.grid {
            let (rect, b) = ui.allocate_exact_size(vec2(29., 28.), Sense::click());
            ui.painter().rect(
                rect,
                6,
                if b.hovered() || self.expanded {
                    skin::ACTIVE
                } else {
                    NIGHT
                },
                Stroke::new(1., LINE),
                StrokeKind::Inside,
            );
            skin::icon(
                ui.painter(),
                rect.center(),
                if self.expanded {
                    Icon::Checks
                } else {
                    Icon::Grid
                },
                WHITE,
            );
            if b.on_hover_text(if self.expanded {
                "Return to editor"
            } else {
                "Expand inventory"
            })
            .clicked()
            {
                self.expanded = !self.expanded;
            }
            }
            if ui
                .add_enabled(self.page + 1 < pages, egui::Button::new("›"))
                .on_hover_text("Next page")
                .clicked()
            {
                self.page += 1;
            }
            if ui
                .add_enabled(self.page > 0, egui::Button::new("‹"))
                .on_hover_text("Previous page")
                .clicked()
            {
                self.page -= 1;
            }
            if !cramped {
                ui.colored_label(
                    MUTED,
                    format!(
                        "{}–{} / {}",
                        (self.page * count + 1).min(total),
                        ((self.page + 1) * count).min(total),
                        total
                    ),
                );
            }
        });
        let grid = Rect::from_min_max(body.min + vec2(0., head + 9.), body.max);
        let mut cards = panel(&mut dock, grid, "inventory-cards");
        // A new page or filter fades in.
        let fresh = skin::since_change(cards.ctx(), cards.id().with("fresh"), (self.page, key), 0.22);
        cards.set_opacity(0.25 + 0.75 * fresh);
        cards.set_clip_rect(ui.clip_rect().intersect(grid.expand(5.)));
        if total == 0 {
            cards.colored_label(
                MUTED,
                if self.favorites {
                    "No favorites match. Turn off Favorites to see all matches."
                } else {
                    "No matching items."
                },
            );
        }
        let gap = 10.;
        let size = vec2(
            (grid.width() + gap) / cols as f32 - gap,
            ((grid.height() + gap) / rows as f32 - gap).min(207.),
        );
        let mut clicked = None;
        for (n, &(index, item)) in filtered
            .iter()
            .skip(self.page * count)
            .take(count)
            .enumerate()
        {
            let rect = Rect::from_min_size(
                grid.min
                    + vec2(
                        (size.x + gap) * (n % cols) as f32,
                        (size.y + gap) * (n / cols) as f32,
                    ),
                size,
            );
            let key = cards.id().with((owner, item.id));
            let star = Rect::from_center_size(rect.right_top() + vec2(-21., 21.), vec2(28., 28.));
            let response = cards.interact(
                rect,
                key,
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let fav = cards.interact(star, key.with("star"), Sense::click());
            if fav.clicked() && !self.stars.remove(&item.id) {
                self.stars.insert(item.id);
            }
            let hover = response.hovered() || response.has_focus();
            let lift = cards
                .ctx()
                .animate_bool_with_time(key.with("lift"), hover, 0.12);
            let rect = rect.translate(vec2(0., -4. * if skin::still(cards.ctx()) { 0. } else { lift }));
            let p = cards.painter_at(rect.expand(3.));
            if item.selected {
                p.add(skin::gradient_box(rect.expand(2.), 13.));
            }
            p.rect_filled(
                rect,
                11,
                if hover {
                    skin::ACTIVE
                } else {
                    C::from_rgb(26, 37, 55)
                },
            );
            let photo = item
                .image
                .filter(|_| !skin::focus_mode(cards.ctx()))
                .and_then(|id| match owner {
                    Some(name) => crate::catalog::garment_texture(cards.ctx(), id, name),
                    None => crate::catalog::vehicle_texture(cards.ctx(), &format!("{id:08x}")),
                });
            if let Some(tex) = photo {
                if owner.is_some() {
                    let bounds =
                        Rect::from_min_max(rect.min + vec2(5., 4.), rect.max - vec2(5., 25.));
                    let scale = (bounds.width() / tex.size_vec2().x)
                        .min(bounds.height() / tex.size_vec2().y);
                    p.image(
                        tex.id(),
                        Rect::from_center_size(bounds.center(), tex.size_vec2() * scale),
                        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                        C::WHITE,
                    );
                } else {
                    let ratio = rect.aspect_ratio() / tex.aspect_ratio();
                    let uv = Rect::from_center_size(
                        pos2(0.5, 0.5),
                        vec2(ratio.min(1.), ratio.recip().min(1.)),
                    );
                    p.add(
                        egui::epaint::RectShape::filled(rect, 11, C::WHITE)
                            .with_texture(tex.id(), uv),
                    );
                    skin::fade_down(&p, rect.shrink(1.), 0, 234);
                }
            } else {
                skin::icon(
                    &p,
                    rect.center() - vec2(0., 10.),
                    if owner.is_some() {
                        Icon::Shirt
                    } else {
                        Icon::Car
                    },
                    ICE,
                );
            }
            p.rect_stroke(
                rect,
                11,
                Stroke::new(1., if hover { SKY } else { LINE }),
                StrokeKind::Inside,
            );
            let number = Rect::from_min_size(rect.min + vec2(9., 9.), vec2(29., 21.));
            p.rect_filled(number, 5, C::from_black_alpha(170));
            p.text(
                number.center(),
                Align2::CENTER_CENTER,
                format!("{:02}", index + 1),
                display(11.),
                WHITE,
            );
            p.circle_filled(star.center(), 12., C::from_black_alpha(184));
            let saved = self.stars.contains(&item.id);
            p.text(
                star.center(),
                Align2::CENTER_CENTER,
                if saved { "★" } else { "☆" },
                FontId::proportional(16.),
                if saved || fav.hovered() { PINK } else { WHITE },
            );
            if item.repair {
                let c = star.center() - vec2(31., 0.);
                let beat = if skin::still(cards.ctx()) { 0.5 } else {
                    cards.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                    0.5 + 0.5 * (cards.input(|i| i.time) * 2.6).sin() as f32
                };
                p.circle_filled(c, 13. + 2.5 * beat, skin::AMBER.gamma_multiply(0.22));
                p.circle_filled(c, 12., skin::AMBER);
                skin::icon_sized(&p, c, Icon::Wrench, NIGHT, 0.85);
            }
            fav.on_hover_text(if saved {
                "Remove favorite"
            } else {
                "Mark favorite"
            });
            let bottom = rect.left_bottom() + vec2(11., -8.);
            let detail = owner.is_none() && rect.height() > 90.;
            if detail {
                p.text(
                    bottom,
                    Align2::LEFT_BOTTOM,
                    &item.detail,
                    FontId::proportional(12.),
                    WHITE,
                );
            }
            let mut text = egui::text::LayoutJob::simple_singleline(
                item.title.into(),
                display(if detail { 16. } else { 13. }),
                WHITE,
            );
            text.wrap = egui::text::TextWrapping::truncate_at_width(
                rect.width() - if item.selected { 42. } else { 18. },
            );
            let galley = p.layout_job(text);
            p.galley(
                bottom - vec2(0., galley.size().y + if detail { 17. } else { 0. }),
                galley,
                WHITE,
            );
            if item.selected {
                let c = rect.right_bottom() - vec2(19., 19.);
                p.circle_filled(c, 9., SKY);
                p.line_segment(
                    [c + vec2(-4., 0.), c + vec2(-1., 3.)],
                    Stroke::new(1.6, NIGHT),
                );
                p.line_segment(
                    [c + vec2(-1., 3.), c + vec2(4., -3.)],
                    Stroke::new(1.6, NIGHT),
                );
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    enabled,
                    item.selected,
                    item.title,
                )
            });
            if response
                .on_hover_text(if enabled {
                    format!("{} · {}", item.title, item.detail)
                } else {
                    "Apply or discard your pending edit to switch.".into()
                })
                .clicked()
                && enabled
            {
                clicked = Some(item.id);
                self.from = Some(rect);
                self.expanded = false;
            }
        }
        clicked
    }
}

/// The wardrobe on a wide window: the character with their outfit slots, the outfit
/// being built, and room on the right for the closet. Returns the closet's area.
pub fn dressing_room(area: Rect, building: bool) -> (Rect, Rect, Rect) {
    let photo = Rect::from_min_size(area.min, vec2((area.width() * 0.255).clamp(300., 430.), area.height()));
    let rest = Rect::from_min_max(pos2(photo.right(), area.top()), area.max);
    if !building {
        return (photo, rest, Rect::NOTHING);
    }
    let middle = Rect::from_min_size(rest.min, vec2((rest.width() * 0.44).clamp(380., 560.), rest.height()));
    (photo, middle, Rect::from_min_max(pos2(middle.right(), rest.top()), rest.max))
}

/// Paint the dressing room's photo and hand out its parts: controls, outfit slots
/// under the name, and the board of worn pieces.
pub fn dress<R>(ui: &mut Ui, (image, middle): (Rect, Rect), building: bool, photo: Option<TextureHandle>, name: &str,
    key: impl std::hash::Hash, draw: impl FnOnce(&mut Ui, &mut Ui, &mut Ui) -> R) -> R {
    let p = ui.painter_at(image);
    p.rect_filled(image, 0, skin::PANEL);
    let face = skin::person_at(ui.ctx(), "wardrobe", name.eq_ignore_ascii_case("Jason"));
    skin::crossfade(&p, egui::Id::new("dress-photo"), photo.as_ref(), |p, tex| {
        p.image(tex.id(), image, skin::cover_uv(image.size(), tex, pos2(face, 0.4), 1.), C::WHITE);
    });
    let rail = (image.height() * 0.44).clamp(300., 380.);
    let top = image.bottom() - rail;
    if !building {
        p.rect_filled(image, 0, C::from_rgba_unmultiplied(8, 15, 30, 120));
    }
    skin::fade_down(&p, Rect::from_min_max(pos2(image.left(), top - 110.), pos2(image.right(), top + 40.)), 0, 222);
    skin::fade_down(&p, Rect::from_min_max(pos2(image.left(), top + 40.), image.max), 222, 252);
    let pad = vec2(22., 16.);
    let inner = middle.shrink2(vec2(26., 16.));
    let board_height = if !building { 0. } else { (inner.height() * 0.5).clamp(230., 470.) };
    let board_area = if building { Rect::from_min_size(inner.min, vec2(inner.width(), board_height)) } else { Rect::from_min_max(image.min + pad, pos2(image.right() - pad.x, top - 12.)) };
    let mut board = panel(ui, board_area, "dress-board");
    let mut side = panel(ui, Rect::from_min_max(pos2(image.left() + pad.x, top), image.max - pad), "dress-options");
    let mut main = panel(ui, Rect::from_min_max(pos2(inner.left(), inner.top() + if building { board_height + 12. } else { 0. }), inner.max), "dress-items");
    for sub in [&mut main, &mut side] {
        sub.spacing_mut().item_spacing = vec2(10., 8.);
        sub.spacing_mut().interact_size.y = 29.;
        sub.spacing_mut().scroll.bar_width = 6.;
    }
    skin::vice_scroll(&mut side, egui::ScrollArea::vertical().id_salt("dress-slots").auto_shrink([false, false]), |side| {
        side.set_width(side.available_width());
        skin::vice_scroll(&mut main, egui::ScrollArea::vertical().id_salt(("dress-fields", key)).auto_shrink([false, false]), |main| {
            main.set_width(main.available_width());
            draw(main, side, &mut board)
        })
    }).inner.inner
}

pub fn closet<R>(ui:&mut Ui, area:Rect, photo:Option<TextureHandle>, name:&str,
    key:impl std::hash::Hash, draw:impl FnOnce(&mut Ui,&mut Ui,&mut Ui)->R)->R {
    let mut image=area;
    image.set_width((area.width()*0.326).clamp(350.,560.));
    let p=ui.painter_at(image);
    let face=if name=="Jason"{0.39}else{0.54};
    if let Some(tex)=photo {
        let uv=portrait_uv(image.aspect_ratio()/tex.aspect_ratio(),face,0.5);
        p.image(tex.id(),image,uv,C::WHITE);
    }
    p.rect_filled(image,0.,C::from_rgba_unmultiplied(8,15,30,154));
    let rail_height=(image.height()*0.40).clamp(310.,365.);
    let top=image.bottom()-rail_height;
    skin::fade_down(&p,Rect::from_min_max(pos2(image.left(),top-125.),pos2(image.right(),top+50.)),0,226);
    skin::fade_down(&p,Rect::from_min_max(pos2(image.left(),top+50.),image.max),226,255);
    let mut board=panel(ui,Rect::from_min_max(image.min+vec2(18.,16.),pos2(image.right()-18.,top-12.)),"closet-board");
    let mut side=panel(ui,Rect::from_min_max(pos2(image.left()+22.,top),image.max-vec2(22.,12.)),"closet-options");
    let margin=pad(area.width());
    let mut main=panel(ui,Rect::from_min_max(pos2(image.right()+margin,area.top()+16.),area.max-vec2(margin,16.)),"closet-items");
    for sub in [&mut main,&mut side]{
        sub.spacing_mut().item_spacing=vec2(10.,8.);
        sub.spacing_mut().interact_size.y=29.;
        sub.spacing_mut().scroll.bar_width=6.;
    }
    skin::vice_scroll(&mut side,egui::ScrollArea::vertical().id_salt("closet-slots").auto_shrink([false,false]),|side|{
        side.set_width(side.available_width());
        skin::vice_scroll(&mut main,egui::ScrollArea::vertical().id_salt(("closet-fields",key)).auto_shrink([false,false]),|main|{
            main.set_width(main.available_width());
            draw(main,side,&mut board)
        })
    }).inner.inner
}
