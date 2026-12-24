//! The pop-ups, the list of saves and the tile lists, so they all look and move alike.
use super::*;
use egui::{TextureHandle, text::TextWrapping};

const DEEP: C = C::from_rgb(12, 17, 30);
const TILE: C = C::from_rgb(20, 28, 44);

/// 0 to 1 each time something comes back on screen, not only the first time.
fn appear(ctx: &egui::Context, id: egui::Id, seconds: f32) -> f32 {
    if still(ctx) {
        return 1.;
    }
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let start = ctx.data_mut(|d| {
        let (start, last) = d.get_temp::<(f64, u64)>(id).filter(|(_, last)| pass <= last + 2).unwrap_or((now, pass));
        d.insert_temp(id, (start, pass.max(last)));
        start
    });
    let t = ((now - start) as f32 / seconds).min(1.);
    if t < 1. {
        ctx.request_repaint();
    }
    ease_out(t)
}

pub(crate) struct Head<'a> {
    pub glyph: Icon,
    pub accent: C,
    pub title: &'a str,
    pub line: &'a str,
}

/// A pop-up: icon, title and one line, then the contents.
pub(crate) fn dialog<R>(ctx: &egui::Context, id: &'static str, width: f32, head: Head, contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::ModalResponse<R> {
    let t = appear(ctx, egui::Id::new((id, "appear")), 0.22);
    let screen = ctx.screen_rect();
    let pad = if screen.width() < 480. { 14 } else { 22 };
    let frame = Frame::NONE
        .fill(DEEP)
        .stroke(Stroke::new(1., C::from_rgb(52, 68, 94)))
        .corner_radius(20)
        .inner_margin(Margin::same(pad))
        .shadow(egui::epaint::Shadow { offset: [0, 18], blur: 48, spread: 2, color: C::from_black_alpha(190) })
        .multiply_with_opacity(t);
    egui::Modal::new(id.into()).frame(frame).backdrop_color(C::from_black_alpha((175. * t) as u8)).show(ctx, |ui| {
        ui.multiply_opacity(t.max(0.02));
        ui.set_width(width.min(screen.width() - 2. * f32::from(pad) - 24.).max(150.));
        // Lists size themselves to the window at once instead of growing a little every frame.
        ui.set_max_height((screen.height() - 2. * f32::from(pad) - 24.).max(120.));
        // A lit edge along the top.
        let top = ui.max_rect().min - vec2(0., f32::from(pad));
        let lit = ui.max_rect().width() * (0.35 + 0.65 * t);
        ui.painter().add(gradient_box(Rect::from_min_size(top, vec2(lit, 2.5)), 1.));
        ui.horizontal(|ui| {
            let (chip, _) = ui.allocate_exact_size(vec2(42., 42.), Sense::hover());
            ui.painter().rect_filled(chip, 12, head.accent.gamma_multiply(0.14));
            icon(ui.painter(), chip.center(), head.glyph, head.accent);
            ui.add_space(4.);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if head.line.is_empty() {
                    ui.add_space(8.);
                }
                ui.add(egui::Label::new(RichText::new(head.title).font(display(21.)).color(WHITE)).wrap());
                if !head.line.is_empty() {
                    ui.add(egui::Label::new(RichText::new(head.line).size(13.5).color(MUTED)).wrap());
                }
            });
        });
        ui.add_space(8.);
        contents(ui)
    })
}

/// Buttons along the bottom of a pop-up, the main one on the right. Add the main one first.
pub(crate) fn actions<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(6.);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.), egui::Layout::right_to_left(egui::Align::Center), contents).inner
}

/// A search box with its icon.
pub(crate) fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let field = egui::TextEdit::singleline(text)
        .hint_text(hint)
        .desired_width(width.min(ui.available_width()) - 48.)
        .margin(Margin { left: 36, right: 12, top: 9, bottom: 9 });
    let response = ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.extreme_bg_color = C::from_rgb(8, 12, 22);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = 12.into();
        }
        ui.add(field)
    }).inner;
    // The response leaves out the margin.
    icon(ui.painter(), response.rect.left_center() - vec2(18., 0.), Icon::Search, if response.has_focus() { ICE } else { MUTED });
    response
}

/// Small keys with what they do.
pub(crate) fn key_hints(ui: &mut egui::Ui, hints: &[(&str, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        for (key, what) in hints {
            let text = ui.painter().layout_no_wrap((*key).into(), display(11.5), WHITE);
            let (r, _) = ui.allocate_exact_size(vec2(text.size().x + 14., 21.), Sense::hover());
            ui.painter().rect(r, 6, TILE, Stroke::new(1., EDGE), StrokeKind::Inside);
            ui.painter().galley(r.center() - text.size() * 0.5, text, WHITE);
            ui.label(RichText::new(*what).size(12.5).color(MUTED));
            ui.add_space(8.);
        }
    });
}

fn line(p: &Painter, at: Pos2, text: &str, font: FontId, color: C, width: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(8.));
    let galley = p.layout_job(job);
    let size = galley.size();
    p.galley(at - vec2(0., size.y * 0.5), galley, color);
    size.x
}

/// The body of a tile or card: it lifts, and the chosen one has a lit rim.
pub(crate) fn plate(ui: &egui::Ui, r: Rect, response: &egui::Response, on: bool, radius: f32) -> (Rect, f32) {
    let lit = glow(ui.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
    let r = r.translate(vec2(0., if still(ui.ctx()) { 0. } else { -2. * lit }));
    let p = ui.painter();
    if on {
        p.add(gradient_box(r.expand(1.6), radius + 1.6));
    }
    p.rect_filled(r, radius, if on { C::from_rgb(29, 46, 64) } else { TILE.lerp_to_gamma(C::from_rgb(33, 45, 68), lit) });
    p.rect_stroke(r, radius, Stroke::new(1., EDGE.lerp_to_gamma(ICE, lit)), StrokeKind::Inside);
    (r, lit)
}

/// One save in a list.
pub(crate) struct SaveCard {
    pub key: usize,
    pub title: String,
    /// Newest, Manual, Autosave and so on.
    pub tag: &'static str,
    pub slot: String,
    pub when: String,
    /// Full time, file and fingerprint, on hover.
    pub more: String,
    pub cash: Vec<(String, i64)>,
    pub source: Option<String>,
    pub sample: bool,
    pub icon: Option<TextureHandle>,
    /// Lower case text the search looks through.
    pub find: String,
}
impl SaveCard {
    fn autosave(&self) -> bool {
        self.tag == "Autosave"
    }
}

fn save_card(ui: &mut egui::Ui, card: &SaveCard, on: bool) -> egui::Response {
    let wide = ui.available_width() > 430.;
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 88.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Edit {} {}", card.title, card.slot)));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let (r, lit) = plate(ui, r, &response, on, 14.);
    let p = ui.painter_at(r.expand(3.));
    // The mission's picture when there is one, else the save's own icon.
    let photo = Rect::from_min_size(r.min + vec2(7., 7.), vec2(if wide { 132. } else { 74. }, r.height() - 14.));
    p.rect_filled(photo, 10, C::from_rgb(31, 42, 64));
    let art = mission_art(ui.ctx(), &card.title).or_else(|| card.icon.clone()).filter(|_| !focus_mode(ui.ctx()));
    if let Some(tex) = &art {
        tile_photo(&p, photo, 10., tex, cover_uv(photo.size(), tex, pos2(0.5, 0.42), 1. + 0.06 * lit), |_| 1.);
        shade_card(&p, photo, 10., 0.55, 200);
    }
    let number = card.slot.strip_prefix("SARC").and_then(|n| n.parse::<u32>().ok()).map_or_else(|| if card.autosave() { "A".into() } else { String::new() }, |n| format!("{n:02}"));
    if art.is_some() {
        p.text(photo.left_bottom() + vec2(9., -6.), egui::Align2::LEFT_BOTTOM, number, display(16.), WHITE);
    } else if number.is_empty() {
        icon(&p, photo.center(), Icon::File, ICE);
    } else {
        p.text(photo.center(), egui::Align2::CENTER_CENTER, number, display(30.), ICE.gamma_multiply(0.8));
    }
    let x = photo.right() + 15.;
    let button = Rect::from_min_size(pos2(r.right() - 138., r.center().y - 16.), vec2(124., 32.));
    let room = if wide { button.left() } else { r.right() } - x - 14.;
    // The game puts "(Autosave)" and the progress into the name.
    let name = card.title.strip_prefix("(Autosave) ").unwrap_or(&card.title);
    let (name, done) = name.strip_suffix("%)").and_then(|t| t.rsplit_once(" (")).map_or((name, None), |(name, n)| (name, Some(n)));
    let end = x + line(&p, pos2(x, r.top() + 23.), name, display(18.), WHITE, room - if done.is_some() { 50. } else { 0. });
    if let Some(done) = done {
        line(&p, pos2(end + 9., r.top() + 24.), &format!("{done}%"), display(13.5), ICE, 44.);
    }
    let mut at = x;
    let ink = if card.autosave() { PINK } else { ICE };
    for (text, main) in [(card.tag, true), ("Practice", false)] {
        if !main && !card.sample {
            continue;
        }
        let newest = main && card.tag.starts_with("Newest");
        let text = if newest { "Newest" } else { text };
        let galley = p.layout_no_wrap(text.into(), display(11.5), if newest { C::from_rgb(16, 22, 36) } else { ink });
        let tag = Rect::from_min_size(pos2(at, r.center().y - 8.), vec2(galley.size().x + 14., 19.));
        if newest { p.add(gradient_box(tag, 7.)); } else { p.rect_filled(tag, 7, ink.gamma_multiply(0.15)); }
        p.galley(tag.center() - galley.size() * 0.5, galley, ink);
        at = tag.right() + 8.;
    }
    line(&p, pos2(at, r.center().y + 1.5), &format!("{}   ·   {}", card.when, card.slot), FontId::proportional(13.5), MUTED, x + room - at);
    let low = r.bottom() - 19.;
    let mut at = x;
    for (who, amount) in &card.cash {
        let lucia = who.eq_ignore_ascii_case("lucia");
        let mut name = who.clone();
        if let Some(first) = name.get_mut(0..1) { first.make_ascii_uppercase(); }
        p.circle_filled(pos2(at + 4., low), 3.5, if lucia { PINK } else { SKY });
        at += 14. + line(&p, pos2(at + 13., low), &format!("{name} {}", dollars(*amount)), FontId::proportional(13.5), WHITE, x + room - at - 13.) + 14.;
    }
    if let Some(source) = &card.source && at < x + room - 60. {
        line(&p, pos2(at, low), source, FontId::proportional(12.5), MUTED, x + room - at);
    }
    if wide {
        let hot = if on { 1. } else { lit };
        p.rect(button, 10, C::from_rgb(16, 23, 38), Stroke::new(1., EDGE.lerp_to_gamma(ICE, lit)), StrokeKind::Inside);
        if hot > 0. {
            let mut bright = p.clone();
            bright.multiply_opacity(hot);
            bright.add(gradient_box(button, 10.));
        }
        p.text(button.center(), egui::Align2::CENTER_CENTER, "Edit this slot", display(14.), WHITE.lerp_to_gamma(C::from_rgb(16, 22, 36), hot));
    }
    // File details sit on the picture, so they don't cover the next save.
    ui.interact(photo, response.id.with("more"), Sense::hover()).on_hover_text(&card.more);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Search, Manual / Autosave and the cards. Arrow keys and Enter work too.
pub(crate) fn save_list(ui: &mut egui::Ui, id: &str, cards: &[SaveCard], query: &mut String, height: f32) -> Option<usize> {
    let id = egui::Id::new((id, "saves"));
    let (mut at, mut kind): (usize, u8) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let before = (query.clone(), kind);
    let autos = cards.iter().filter(|c| c.autosave()).count();
    if cards.len() > 3 {
        search_field(ui, query, "Find a mission, date or slot…", f32::INFINITY);
    }
    if autos > 0 && autos < cards.len() {
        ui.horizontal_wrapped(|ui| {
            for (n, (label, count)) in [("All", cards.len()), ("Manual", cards.len() - autos), ("Autosave", autos)].into_iter().enumerate() {
                if pill(ui, kind == n as u8, label, &count.to_string()).clicked() {
                    kind = n as u8;
                }
            }
        });
    } else {
        kind = 0;
    }
    let term = query.trim().to_lowercase();
    let shown: Vec<_> = cards.iter().filter(|c| (kind == 0 || c.autosave() == (kind == 2)) && c.find.contains(&term)).collect();
    if before != (query.clone(), kind) {
        at = 0;
    }
    let (up, down, enter) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter)));
    if down { at += 1; }
    if up { at = at.saturating_sub(1); }
    at = at.min(shown.len().saturating_sub(1));
    let moving = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    let mut chosen = None;
    if shown.is_empty() {
        empty(ui, Icon::Search, "No matches", "Clear the search to see every save.");
    }
    vice_scroll(ui, egui::ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, true]), |ui| {
        ui.add_space(3.);
        ui.spacing_mut().item_spacing.y = 10.;
        let lit = at;
        for (n, card) in shown.iter().enumerate() {
            // Room for the lit rim.
            let r = ui.horizontal(|ui| {
                ui.add_space(3.);
                ui.allocate_ui(vec2(ui.available_width() - 5., 88.), |ui| save_card(ui, card, n == lit)).inner
            }).inner;
            if n == lit && (up || down) {
                r.scroll_to_me(None);
            }
            if moving && r.contains_pointer() {
                at = n;
            }
            if r.clicked() || n == lit && enter {
                chosen = Some(card.key);
            }
        }
        ui.add_space(3.);
    });
    ui.data_mut(|d| d.insert_temp(id, (at, kind)));
    chosen
}

/// A small mark on the right of a tile. Returns the room it takes.
fn tag(p: &Painter, r: Rect, mark: &str) -> f32 {
    if mark.is_empty() {
        return 0.;
    }
    let text = p.layout_no_wrap(mark.into(), display(11.5), ICE);
    let tag = Rect::from_min_size(pos2(r.right() - text.size().x - 24., r.center().y - 10.), vec2(text.size().x + 14., 20.));
    p.rect_filled(tag, 7, ICE.gamma_multiply(0.15));
    p.galley(tag.center() - text.size() * 0.5, text, ICE);
    tag.width() + 6.
}

/// A choice in a list: name, one line under it, and a mark on the right.
pub(crate) fn choice_tile(ui: &mut egui::Ui, width: f32, title: &str, detail: &str, mark: &str, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let (r, _) = plate(ui, r.shrink2(vec2(2., 2.)), &response, on, 11.);
    let p = ui.painter_at(r);
    let room = r.width() - 28. - tag(&p, r, mark);
    let middle = r.center().y;
    if detail.is_empty() {
        line(&p, pos2(r.left() + 14., middle), title, FontId::proportional(14.5), WHITE, room);
    } else {
        line(&p, pos2(r.left() + 14., middle - 9.), title, FontId::proportional(14.5), WHITE, room);
        line(&p, pos2(r.left() + 14., middle + 10.), detail, FontId::proportional(12.), MUTED, room);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
const TILE_HEIGHT: f32 = 52.;

/// Tiles in columns inside their own scroll area. Only the rows on screen are drawn.
pub(crate) fn tile_grid(ui: &mut egui::Ui, id: impl std::hash::Hash, count: usize, column: f32, tile: f32, height: f32, mut show: impl FnMut(&mut egui::Ui, usize, f32)) {
    let columns = ((ui.available_width() - 14.) / column).floor().max(1.) as usize;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(6., 5.);
        vice_scroll(ui, egui::ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, true]), |ui| {
            let width = (ui.available_width() - 6. * (columns - 1) as f32) / columns as f32;
            // Same as show_rows, which vice_scroll can't wrap.
            let step = tile + 5.;
            let rows = count.div_ceil(columns);
            let top = ui.cursor().top();
            let seen = ui.clip_rect();
            let first = (((seen.top() - top) / step).floor().max(0.) as usize).min(rows);
            let last = (((seen.bottom() - top) / step).ceil().max(0.) as usize).min(rows);
            ui.add_space(first as f32 * step);
            for row in first..last {
                ui.horizontal(|ui| {
                    for i in row * columns..((row + 1) * columns).min(count) {
                        show(ui, i, width);
                    }
                });
            }
            ui.add_space(rows.saturating_sub(last) as f32 * step);
        });
    });
}

/// A vehicle in a list, with its photo.
pub(crate) fn vehicle_tile(ui: &mut egui::Ui, width: f32, model: u32, title: &str, detail: &str, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, VEHICLE_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, title));
    let (r, lit) = plate(ui, r.shrink2(vec2(2., 2.)), &response, on, 12.);
    let p = ui.painter_at(r);
    let photo = Rect::from_min_size(r.min + vec2(5., 5.), vec2(94., r.height() - 10.));
    p.rect_filled(photo, 9, C::from_rgb(31, 42, 64));
    if let Some(tex) = crate::catalog::vehicle_texture(ui.ctx(), &format!("{model:08x}")).filter(|_| !focus_mode(ui.ctx())) {
        tile_photo(&p, photo, 9., &tex, cover_uv(photo.size(), &tex, pos2(0.5, 0.5), 1. + 0.07 * lit), |_| 1.);
    } else {
        icon(&p, photo.center(), Icon::Car, ICE.gamma_multiply(0.7));
    }
    let (x, room) = (photo.right() + 12., r.right() - photo.right() - 22.);
    line(&p, pos2(x, r.center().y - 9.), title, FontId::proportional(14.5), WHITE, room);
    line(&p, pos2(x, r.center().y + 11.), detail, FontId::proportional(12.), MUTED, room);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(title)
}
pub(crate) const VEHICLE_HEIGHT: f32 = 66.;
pub(crate) const CHOICE_HEIGHT: f32 = TILE_HEIGHT;

/// An editor in the quick search: icon, name and what it does.
pub(crate) fn command_row(ui: &mut egui::Ui, title: &str, detail: &str, glyph: Icon, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
    let lit = glow(ui.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
    let p = ui.painter_at(r);
    if on || lit > 0. {
        p.rect_filled(r, 11, if on { C::from_rgb(29, 46, 64) } else { TILE.gamma_multiply(lit) });
    }
    if on {
        p.add(gradient_box(Rect::from_min_size(r.min + vec2(0., 11.), vec2(3., r.height() - 22.)), 1.5));
    }
    let chip = Rect::from_center_size(r.left_center() + vec2(27., 0.), vec2(32., 32.));
    p.rect_filled(chip, 9, ICE.gamma_multiply(if on { 0.18 } else { 0.08 }));
    icon(&p, chip.center(), glyph, if on { ICE } else { MUTED });
    let room = r.width() - 66.;
    line(&p, pos2(r.left() + 54., r.center().y - 9.), title, display(15.), WHITE, room);
    line(&p, pos2(r.left() + 54., r.center().y + 10.), detail, FontId::proportional(12.5), MUTED, room);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One item in a long list, on its own card.
pub(crate) fn item_card<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::NONE.fill(TILE).stroke(Stroke::new(1., EDGE)).corner_radius(12).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.;
        contents(ui)
    }).inner
}

/// Tiles side by side, for lists that are already split into pages.
pub(crate) fn tile_rows<T>(ui: &mut egui::Ui, items: &[T], column: f32, most: usize, mut show: impl FnMut(&mut egui::Ui, &T, f32)) {
    let columns = (((ui.available_width() + 6.) / column).floor().max(1.) as usize).min(most);
    let width = ((ui.available_width() - 6. * (columns - 1) as f32) / columns as f32).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(6., 5.);
        for row in items.chunks(columns) {
            ui.horizontal(|ui| {
                for item in row {
                    show(ui, item, width);
                }
            });
        }
    });
}

/// A paint, finish or glass choice with its round sample.
pub(crate) fn paint_tile(ui: &mut egui::Ui, width: f32, title: &str, detail: &str, mark: &str, sample: paint_sample::Sample, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let (r, lit) = plate(ui, r.shrink2(vec2(2., 2.)), &response, on, 11.);
    let p = ui.painter_at(r);
    paint_sample::ball(&p, response.id.with("sample"), r.left_center() + vec2(25., 0.), 16., sample, lit);
    let room = r.width() - 60. - tag(&p, r, mark);
    let (x, middle) = (r.left() + 50., r.center().y);
    let drop = if detail.is_empty() { 0. } else { 9. };
    line(&p, pos2(x, middle - drop), title, FontId::proportional(14.5), WHITE, room);
    line(&p, pos2(x, middle + 10.), detail, FontId::proportional(12.), MUTED, room);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A picture inside a rounded box, whole when it is square and cropped when it is wide.
fn boxed(p: &Painter, r: Rect, photo: Option<&TextureHandle>, glyph: Icon) {
    p.rect_filled(r, 9, C::from_rgb(31, 42, 64));
    match photo.filter(|_| !focus_mode(p.ctx())) {
        Some(tex) if tex.size()[0] == tex.size()[1] => {
            p.image(tex.id(), Rect::from_center_size(r.center(), Vec2::splat(r.height() - 4.)), Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), C::WHITE);
        }
        Some(tex) => tile_photo(p, r, 9., tex, cover_uv(r.size(), tex, pos2(0.5, 0.5), 1.), |_| 1.),
        None => icon(p, r.center(), glyph, ICE.gamma_multiply(0.7)),
    }
}

/// A car's reference photo at a fixed size.
pub(crate) fn car_photo(ui: &mut egui::Ui, model: u32, size: Vec2) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let photo = crate::catalog::vehicle_texture(ui.ctx(), &format!("{model:08x}"));
    boxed(&ui.painter_at(r), r, photo.as_ref(), Icon::Car);
}

/// A piece of clothing with its picture.
pub(crate) fn garment_tile(ui: &mut egui::Ui, width: f32, photo: Option<&TextureHandle>, title: &str, detail: &str, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, 72.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let (r, _) = plate(ui, r.shrink2(vec2(2., 2.)), &response, on, 12.);
    let p = ui.painter_at(r);
    let picture = Rect::from_min_size(r.min + vec2(5., 5.), Vec2::splat(r.height() - 10.));
    boxed(&p, picture, photo, Icon::Shirt);
    let (x, room) = (picture.right() + 12., r.right() - picture.right() - 22.);
    line(&p, pos2(x, r.center().y - 9.), title, FontId::proportional(14.5), WHITE, room);
    line(&p, pos2(x, r.center().y + 11.), detail, FontId::proportional(12.), MUTED, room);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An arrow that turns down as its section opens.
fn arrow(p: &Painter, at: Pos2, open: f32, color: C) {
    let turn = egui::emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-2.5, -5.), vec2(2.5, 0.), vec2(-2.5, 5.)].map(|v| at + turn * v);
    p.add(Shape::line(points.to_vec(), Stroke::new(1.8, color)));
}

/// An outfit with pictures of its first pieces. `open` adds an arrow for lists that unfold.
pub(crate) fn outfit_tile(ui: &mut egui::Ui, width: f32, title: &str, detail: &str, pieces: &[TextureHandle], on: bool, open: Option<bool>) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, 66.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on || open == Some(true), title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let turn = glow(ui.ctx(), response.id.with("open"), open == Some(true));
    let (r, _) = plate(ui, r.shrink2(vec2(2., 2.)), &response, on, 12.);
    let p = ui.painter_at(r);
    let mut left = r.left() + 14.;
    if open.is_some() {
        arrow(&p, pos2(left + 4., r.center().y), turn, ICE);
        left += 20.;
    }
    let side = r.height() - 14.;
    let fit = (((r.width() - 200.) / (side + 4.)).floor().max(0.) as usize).min(pieces.len());
    let mut right = r.right() - 7.;
    for photo in pieces[..fit].iter().rev() {
        let spot = Rect::from_min_size(pos2(right - side, r.top() + 7.), Vec2::splat(side));
        boxed(&p, spot, Some(photo), Icon::Shirt);
        right -= side + 4.;
    }
    let room = right - left - 8.;
    line(&p, pos2(left, r.center().y - 9.), title, FontId::proportional(14.5), WHITE, room);
    line(&p, pos2(left, r.center().y + 11.), detail, FontId::proportional(12.), MUTED, room);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A field that unfolds its list in place. `waiting` keeps it open until there is a choice.
/// The list returns true once something is picked.
pub(crate) fn chooser(ui: &mut egui::Ui, id: impl std::hash::Hash, title: &str, detail: &str, waiting: bool, list: impl FnOnce(&mut egui::Ui) -> bool) {
    let id = egui::Id::new(("chooser", id));
    let mut open = waiting || ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), TILE_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::ComboBox, true, open, title));
    if response.clicked() {
        open = waiting || !open;
    }
    let turn = glow(ui.ctx(), id.with("turn"), open);
    let (r, _) = plate(ui, r.shrink2(vec2(2., 2.)), &response, false, 11.);
    let p = ui.painter_at(r);
    let (middle, room) = (r.center().y, r.width() - 50.);
    let drop = if detail.is_empty() { 0. } else { 9. };
    line(&p, pos2(r.left() + 14., middle - drop), title, FontId::proportional(14.5), WHITE, room);
    line(&p, pos2(r.left() + 14., middle + 10.), detail, FontId::proportional(12.), MUTED, room);
    arrow(&p, pos2(r.right() - 20., middle), turn, ICE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if open {
        Frame::NONE.fill(DEEP).stroke(Stroke::new(1., EDGE)).corner_radius(12).inner_margin(8).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if list(ui) {
                open = false;
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(id, open));
}

/// Page buttons with the page number between them.
pub(crate) fn pager(ui: &mut egui::Ui, page: &mut usize, pages: usize) {
    *page = (*page).min(pages.saturating_sub(1));
    if pages < 2 {
        return;
    }
    if ui.add_enabled(*page > 0, egui::Button::new("Previous")).clicked() {
        *page -= 1;
    }
    ui.label(format!("{} / {pages}", *page + 1));
    if ui.add_enabled(*page + 1 < pages, egui::Button::new("Next")).clicked() {
        *page += 1;
    }
}

#[cfg(test)]
#[test]
fn a_chooser_waits_for_a_pick_then_folds_and_opens_again() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.);
    let mut picked: Option<usize> = None;
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 500.))), events, ..Default::default() };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let title = picked.map_or("Choose a car".to_owned(), |n| format!("Now {n}"));
                chooser(ui, "test-chooser", &title, "", picked.is_none(), |ui| {
                    let mut done = false;
                    tile_grid(ui, "test-cars", 3, 220., CHOICE_HEIGHT, 200., |ui, i, width| {
                        if choice_tile(ui, width, &format!("Car {i}"), "", "", picked == Some(i)).clicked() {
                            picked = Some(i);
                            done = true;
                        }
                    });
                    done
                });
            });
        });
        out.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let mut click = |label: &str| {
        frame(vec![]);
        let at = frame(vec![]).iter().find(|(text, _)| text == label).unwrap_or_else(|| panic!("{label} is on screen")).1;
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![]).into_iter().map(|(text, _)| text).collect::<Vec<_>>()
    };
    let has = |labels: &[String], label: &str| labels.iter().any(|text| text == label);
    assert!(has(&click("Choose a car"), "Car 1"), "stays open until there is a choice");
    let after = click("Car 1");
    assert!(has(&after, "Now 1") && !has(&after, "Car 2"), "folds after a pick");
    assert!(has(&click("Now 1"), "Car 2"));
    assert!(!has(&click("Now 1"), "Car 2"));
}
