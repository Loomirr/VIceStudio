//! Moving parts shared by the menus: photos that fade over each other, tiles that
//! lift, numbers that count, and the pictures behind each page.
use super::*;
use crate::catalog;
use egui::TextureHandle;

/// Pictures that come with VIce, captured in game by Loomirr.
fn bundled(file: &str) -> Option<&'static [u8]> {
    // Jason is the one in the Wardrobe picture.
    let file = if file == "wardrobe-jason" { "wardrobe" } else { file };
    // Written by build.rs. A checkout without these pictures uses the older photos.
    include!(concat!(env!("OUT_DIR"), "/pages.rs"))
}

/// Where the person stands in an "Overview" or "Wardrobe" picture, left to right.
/// The owner's own picture is expected to be framed like the old portraits.
pub(crate) fn person_at(ctx: &egui::Context, page: &str, jason: bool) -> f32 {
    let file = format!("{page}-{}", if jason { "jason" } else { "lucia" });
    let own = ctx.data(|d| d.get_temp(egui::Id::new(("page-own", file)))).unwrap_or(false);
    match (own, page, jason) {
        (true, _, true) => 0.39,
        (true, _, false) => 0.54,
        (_, "wardrobe", true) => 0.68,
        (_, "wardrobe", false) => 0.51,
        _ => 0.27,
    }
}

/// The picture behind a menu: the owner's own file first (vice-previews/pages/<name>),
/// then the one that comes with VIce.
pub(crate) fn page_art(ctx: &egui::Context, page: &str) -> Option<TextureHandle> {
    let id = egui::Id::new(("page-art", page));
    if let Some(saved) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return saved;
    }
    let file = page.to_lowercase().replace(' ', "-");
    let own = catalog::stills::page(&file).and_then(|b| catalog::local_art(ctx, &file, &b));
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("page-own", file.clone())), own.is_some()));
    let art = own.or_else(|| catalog::local_art(ctx, &file, bundled(&file)?));
    ctx.data_mut(|d| d.insert_temp(id, art.clone()));
    art
}

/// The owner's picture of an item, from vice-previews/items.
pub(crate) fn item_art(ctx: &egui::Context, key: &str) -> Option<TextureHandle> {
    let id = egui::Id::new(("item-art", key));
    if let Some(saved) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return saved;
    }
    let art = catalog::stills::item_file(key).and_then(|b| catalog::local_art(ctx, key, &b));
    ctx.data_mut(|d| d.insert_temp(id, art.clone()));
    art
}

/// Eased 0 to 1 since `key` last changed under `id`. The very first value counts as a change.
pub(crate) fn since_change<K: PartialEq + Clone + Send + Sync + 'static>(ctx: &egui::Context, id: egui::Id, key: K, seconds: f32) -> f32 {
    if still(ctx) {
        return 1.;
    }
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(|d| {
        let saved = d.get_temp_mut_or(id, (key.clone(), now));
        if saved.0 != key {
            *saved = (key, now);
        }
        saved.1
    });
    let t = ((now - start) as f32 / seconds).clamp(0., 1.);
    if t < 1. {
        ctx.request_repaint();
    }
    ease_out(t)
}

/// A photo that fades in over whichever one was here before. `draw` paints one photo.
pub(crate) fn crossfade(p: &Painter, id: egui::Id, photo: Option<&TextureHandle>, draw: impl Fn(&Painter, &TextureHandle)) {
    let ctx = p.ctx().clone();
    let key = photo.map(|t| t.id());
    let t = since_change(&ctx, id, key, 0.45);
    let slot = id.with("shown");
    let (now, before): (Option<TextureHandle>, Option<TextureHandle>) = ctx.data(|d| d.get_temp(slot)).unwrap_or_default();
    let before = if now.as_ref().map(|n| n.id()) == key { before } else { now };
    if t < 1. && let Some(old) = &before {
        draw(p, old);
    }
    if let Some(new) = photo {
        let mut top = p.clone();
        top.multiply_opacity(if before.is_some() { t } else { t.max(0.15) });
        draw(&top, new);
    }
    ctx.data_mut(|d| d.insert_temp(slot, (photo.cloned(), before)));
}

/// How far a control is lit: quick when the pointer arrives, slower when it leaves.
pub(crate) fn glow(ctx: &egui::Context, id: egui::Id, on: bool) -> f32 {
    if still(ctx) { f32::from(on) } else { ctx.animate_bool_with_time(id, on, if on { 0.1 } else { 0.22 }) }
}

/// A number on its way to `value`: counts up when first shown, then follows changes.
pub(crate) fn counted(ctx: &egui::Context, id: egui::Id, value: f64) -> f64 {
    let first = entrance(ctx, id.with("first"), 0.8);
    let now = f64::from(glide(ctx, id, value as f32, 0.5));
    // Large totals lose their last digits in f32, so land on the exact value.
    if first >= 1. && (now - value).abs() <= value.abs() * 1e-5 + 0.5 { value } else { now * f64::from(first) }
}

/// A photo in a rounded tile whose brightness changes from left to right.
pub(crate) fn tile_photo(p: &Painter, r: Rect, radius: f32, tex: &TextureHandle, uv: Rect, light: impl Fn(f32) -> f32) {
    // One column per point in the corners, wider ones between them.
    let edge = radius.ceil().max(1.) as usize;
    let across = (0..=edge).map(|i| i as f32 * radius / edge as f32)
        .chain((1..16).map(|i| radius + (r.width() - 2. * radius) * i as f32 / 16.))
        .chain((0..=edge).map(|i| r.width() - radius + i as f32 * radius / edge as f32));
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for (n, x) in across.enumerate() {
        let into = (radius - x.min(r.width() - x)).max(0.);
        let inset = radius - (radius * radius - into * into).max(0.).sqrt();
        let share = x / r.width();
        let color = C::from_gray((255. * light(share).clamp(0., 1.)) as u8);
        let clear = C::TRANSPARENT;
        // A half-point fade above and below keeps the corners smooth.
        for (y, c) in [(r.top() + inset - 0.5, clear), (r.top() + inset + 0.5, color), (r.bottom() - inset - 0.5, color), (r.bottom() - inset + 0.5, clear)] {
            let at = vec2(share, ((y - r.top()) / r.height()).clamp(0., 1.));
            mesh.vertices.push(egui::epaint::Vertex { pos: pos2(r.left() + x, y), uv: uv.min + at * uv.size(), color: c });
        }
        if n > 0 {
            let k = n as u32 * 4;
            for q in 0..3 {
                mesh.add_triangle(k - 4 + q, k - 3 + q, k + q);
                mesh.add_triangle(k - 3 + q, k + q, k + 1 + q);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Darken the lower part of a card, following its rounded corners.
pub(crate) fn shade_card(p: &Painter, r: Rect, radius: f32, share: f32, alpha: u8) {
    const ROWS: u32 = 24;
    let top = r.bottom() - r.height() * share;
    let mut mesh = egui::Mesh::default();
    for i in 0..=ROWS {
        let t = i as f32 / ROWS as f32;
        // Rows bunch up toward the bottom, where the corners curve.
        let y = top + (r.bottom() - top) * (1. - (1. - t).powi(2));
        let into = (y - (r.bottom() - radius)).max(0.);
        let inset = radius - (radius * radius - into * into).max(0.).sqrt();
        let color = C::from_rgba_unmultiplied(8, 9, 18, (f32::from(alpha) * ((y - top) / (r.bottom() - top)).powf(0.8)) as u8);
        mesh.colored_vertex(pos2(r.left() + inset, y), color);
        mesh.colored_vertex(pos2(r.right() - inset, y), color);
        if i > 0 {
            let k = i * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The part of a photo that fills `size`, around a point of interest and zoomed a little.
pub(crate) fn cover_uv(size: Vec2, tex: &TextureHandle, focus: Pos2, zoom: f32) -> Rect {
    let ratio = size.x / size.y / tex.aspect_ratio();
    let part = vec2(ratio.min(1.), ratio.recip().min(1.)) / zoom;
    let min = pos2((focus.x - part.x * 0.5).clamp(0., 1. - part.x), (focus.y - part.y * 0.5).clamp(0., 1. - part.y));
    Rect::from_min_size(min, part)
}

/// A photo that fills its tile, name at the bottom. It lifts and zooms under the pointer.
pub(crate) fn feature_tile(ui: &mut egui::Ui, size: Vec2, photo: Option<&TextureHandle>, title: &str, detail: &str, glyph: Icon, big: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let lit = glow(ui.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
    let dip = if response.is_pointer_button_down_on() && !still(ui.ctx()) { 0.012 } else { 0. };
    let r = r.translate(vec2(0., if still(ui.ctx()) { 0. } else { -4. * lit })).shrink2(r.size() * dip);
    if lit > 0. {
        let mut p = ui.painter().clone();
        p.multiply_opacity(lit);
        p.add(gradient_box(r.expand(1.6), 12.5));
    }
    ui.painter().rect_filled(r, 11, C::from_rgb(24, 33, 50));
    if let Some(tex) = photo.filter(|_| !focus_mode(ui.ctx())) {
        tile_photo(ui.painter(), r, 11., tex, cover_uv(r.size(), tex, pos2(0.5, 0.58), 1. + 0.05 * lit), |_| 1.);
        shade_card(ui.painter(), r.expand(0.4), 11., 0.62, 225);
    } else {
        icon(ui.painter(), r.center() - vec2(0., 14.), glyph, ICE.gamma_multiply(0.7));
    }
    let fonts = if big { (display(28.), 15.) } else { (display(16.), 12.5) };
    let p = ui.painter();
    let mut job = egui::text::LayoutJob::simple_singleline(title.into(), fonts.0, WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 28.);
    let text = p.layout_job(job);
    p.text(r.left_bottom() + vec2(15., -11.), egui::Align2::LEFT_BOTTOM, detail, FontId::proportional(fonts.1), MUTED);
    p.galley(r.left_bottom() + vec2(15., -15. - fonts.1 * 1.35 - text.size().y), text, WHITE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A name in the script lettering, blue to pink.
pub(crate) fn script_name(p: &Painter, pos: Pos2, text: &str, size: f32) {
    let mut galley = p.layout_no_wrap(text.to_owned(), FontId::new(size, FontFamily::Name("ocean".into())), WHITE);
    let shadow = galley.clone();
    p.galley_with_override_text_color(pos + vec2(0., 2.5), shadow, C::from_black_alpha(150));
    let width = galley.size().x.max(1.);
    for row in &mut std::sync::Arc::make_mut(&mut galley).rows {
        for v in &mut row.visuals.mesh.vertices {
            v.color = dusk(v.pos.x / width);
        }
    }
    p.galley(pos, galley, WHITE);
}

/// An on/off switch with its name and a line about it.
pub(crate) fn switch(ui: &mut egui::Ui, on: &mut bool, title: &str, line: &str) -> egui::Response {
    let (r, mut response) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, title));
    let p = ui.painter();
    p.text(r.left_top() + vec2(0., 10.), egui::Align2::LEFT_TOP, title, FontId::proportional(15.5), WHITE);
    let mut job = egui::text::LayoutJob::simple_singleline(line.into(), FontId::proportional(13.), MUTED);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 78.);
    let text = p.layout_job(job);
    p.galley(r.left_top() + vec2(0., 31.), text, MUTED);
    p.hline(r.x_range(), r.bottom(), Stroke::new(1., EDGE.gamma_multiply(0.7)));
    let track = Rect::from_min_size(pos2(r.right() - 50., r.center().y - 13.), vec2(48., 26.));
    let t = glide(ui.ctx(), response.id.with("knob"), f32::from(*on), 0.2);
    p.rect_filled(track, 13, C::from_rgb(43, 52, 72));
    if t > 0. {
        let mut lit = p.clone();
        lit.multiply_opacity(t);
        lit.add(gradient_box(track, 13.));
    }
    p.circle_filled(pos2(track.left() + 13. + 22. * t, track.center().y), 9.5, WHITE);
    if response.has_focus() {
        p.rect_stroke(track.expand(2.), 15, Stroke::new(1.5, WHITE), StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The time of day on an arc you can drag, in minutes after midnight.
pub(crate) fn day_dial(ui: &mut egui::Ui, minutes: &mut u32, enabled: bool) -> bool {
    let width = ui.available_width().min(470.);
    let radius = width * 0.44;
    let (r, response) = ui.allocate_exact_size(vec2(width, radius + 44.), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let center = pos2(r.center().x, r.top() + radius + 16.);
    let mut changed = false;
    if let Some(at) = response.interact_pointer_pos().filter(|_| enabled) {
        let d = at - center;
        let share = 1. - ((-d.y).atan2(d.x) / std::f32::consts::PI).clamp(0., 1.);
        // Straight below the arc keeps the nearer end.
        let share = if d.y > 0. { f32::from(d.x > 0.) } else { share };
        let picked = ((share * 1439.) as u32 / 5 * 5).min(1435);
        changed = picked != *minutes;
        *minutes = picked;
    }
    response.widget_info(|| egui::WidgetInfo::slider(enabled, f64::from(*minutes), "Time of day"));
    let shown = follow(ui.ctx(), response.id.with("sun"), *minutes as f32 / 1439., 0.4, response.dragged());
    let p = ui.painter();
    use std::f32::consts::PI;
    band(p, center, radius, 6., PI, PI, |_| C::from_rgb(51, 67, 92));
    band(p, center, radius, 6., PI, (PI * shown).max(0.001), |t| ICE.lerp_to_gamma(PINK, t));
    let sun = center + Vec2::angled(PI + PI * shown) * radius;
    let hot = glow(ui.ctx(), response.id.with("hot"), response.hovered() || response.dragged());
    p.circle_filled(sun, 18. + 4. * hot, C::from_white_alpha(28));
    p.circle_filled(sun, 12. + 2. * hot, WHITE);
    p.text(center - vec2(0., radius * 0.42), egui::Align2::CENTER_CENTER, format!("{:02}:{:02}", *minutes / 60, *minutes % 60), display(44.), WHITE);
    let part = match *minutes { 0..330 | 1200.. => "Night", 330..690 => "Morning", 690..1020 => "Afternoon", _ => "Sunset" };
    p.text(center - vec2(0., radius * 0.42 - 34.), egui::Align2::CENTER_CENTER, part, FontId::proportional(15.), MUTED);
    changed
}

/// Two shares of one total, side by side in pink and blue.
pub(crate) fn split_bar(ui: &mut egui::Ui, id: impl std::hash::Hash, label: &str, left: f64, right: f64, value: &str) {
    let id = ui.make_persistent_id(id);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
    let p = ui.painter_at(r);
    let mut job = egui::text::LayoutJob::simple_singleline(label.into(), FontId::proportional(14.5), WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() * 0.27);
    let text = p.layout_job(job);
    p.galley(pos2(r.left(), r.center().y - text.size().y * 0.5), text, WHITE);
    p.text(r.right_center(), egui::Align2::RIGHT_CENTER, value, display(13.5), MUTED);
    let track = Rect::from_min_max(pos2(r.left() + r.width() * 0.29, r.center().y - 5.5), pos2(r.right() - r.width() * 0.16, r.center().y + 5.5));
    p.rect_filled(track, 5.5, EDGE);
    let grow = entrance(ui.ctx(), id, 0.9);
    let total = (left + right).max(f64::MIN_POSITIVE);
    let cut = track.width() * (left / total) as f32 * grow;
    let end = track.width() * ((left + right) / total) as f32 * grow;
    if end > 2. {
        p.rect_filled(Rect::from_min_size(track.min, vec2(end, 11.)), 5.5, SKY);
        if cut > 1. {
            let corner = egui::CornerRadius { nw: 5, sw: 5, ne: 0, se: 0 };
            p.rect_filled(Rect::from_min_size(track.min, vec2(cut, 11.)), corner, PINK);
        }
    }
    p.hline(r.x_range(), r.bottom(), Stroke::new(1., EDGE.gamma_multiply(0.6)));
}

/// Part of a ring as one smooth band. `color` gets 0 to 1 along it.
pub(crate) fn band(p: &Painter, center: Pos2, radius: f32, width: f32, from: f32, sweep: f32, color: impl Fn(f32) -> C) {
    let steps = (sweep.abs() * 26.).ceil().max(2.) as u32;
    let half = width * 0.5;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let out = Vec2::angled(from + sweep * t);
        let c = color(t);
        for (r, c) in [(radius - half - 0.5, C::TRANSPARENT), (radius - half + 0.5, c), (radius + half - 0.5, c), (radius + half + 0.5, C::TRANSPARENT)] {
            mesh.colored_vertex(center + out * r, c);
        }
        if i > 0 {
            let k = i * 4;
            for q in 0..3 {
                mesh.add_triangle(k - 4 + q, k - 3 + q, k + q);
                mesh.add_triangle(k - 3 + q, k + q, k + 1 + q);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A soft oval of light (or shadow) that fades to nothing at its edge.
pub(crate) fn haze(p: &Painter, center: Pos2, radius: Vec2, color: C) {
    const RINGS: u32 = 7;
    const STEPS: u32 = 56;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let fade = (1. - t * t).powi(2);
        for n in 0..STEPS {
            let a = n as f32 / STEPS as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * radius * t, color.gamma_multiply(fade));
            let next = (n + 1) % STEPS;
            let at = 1 + (ring - 1) * STEPS;
            if ring == 1 {
                mesh.add_triangle(0, at + n, at + next);
            } else {
                mesh.add_triangle(at - STEPS + n, at + n, at + next);
                mesh.add_triangle(at - STEPS + n, at + next, at - STEPS + next);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Mission titles with the name of the game's picture for each.
pub(crate) const MISSIONS: &str = include_str!("../assets/mission-cards.tsv");
pub(crate) fn mission_code(title: &str) -> Option<&'static str> {
    MISSIONS.lines().filter_map(|l| l.split_once('\t')).find(|(name, _)| *name == title).map(|(_, code)| code)
}

/// The game's picture for a mission, from the optional vice-previews/missions folder.
/// At most one is read from disk in a frame, so a long row never stalls the window.
pub(crate) fn mission_art(ctx: &egui::Context, title: &str) -> Option<TextureHandle> {
    type Shelf = std::collections::HashMap<&'static str, Option<TextureHandle>>;
    // Save titles can carry "(Autosave)" in front and the progress behind.
    let title = title.strip_prefix("(Autosave) ").unwrap_or(title);
    let title = title.strip_suffix("%)").and_then(|t| t.rsplit_once(" (")).map_or(title, |(name, _)| name);
    let code = mission_code(title)?;
    let (shelf, last) = (egui::Id::new("mission-art"), egui::Id::new("mission-art-frame"));
    if let Some(found) = ctx.data(|d| d.get_temp::<Shelf>(shelf)).and_then(|s| s.get(code).cloned()) {
        return found;
    }
    let frame = ctx.cumulative_pass_nr();
    if ctx.data(|d| d.get_temp::<u64>(last)) == Some(frame) {
        ctx.request_repaint();
        return None;
    }
    let art = catalog::stills::mission(code).and_then(|b| catalog::local_art(ctx, code, &b));
    ctx.data_mut(|d| {
        d.insert_temp(last, frame);
        let shelf = d.get_temp_mut_or_default::<Shelf>(shelf);
        if shelf.len() > 48 {
            shelf.clear();
        }
        shelf.insert(code, art.clone());
    });
    art
}

/// A ring that fills clockwise from the top, blue to pink. `share` is 0 to 1.
pub(crate) fn dial(p: &Painter, center: Pos2, radius: f32, width: f32, share: f32) {
    let start = -std::f32::consts::FRAC_PI_2;
    band(p, center, radius, width, start, std::f32::consts::TAU, |_| C::from_rgb(42, 53, 74));
    if share > 0.004 {
        let sweep = std::f32::consts::TAU * share.min(1.);
        for (angle, color) in [(start, SKY), (start + sweep, PINK)] {
            if share < 0.995 {
                p.circle_filled(center + Vec2::angled(angle) * radius, width * 0.5, color);
            }
        }
        band(p, center, radius, width, start, sweep, |t| SKY.lerp_to_gamma(PINK, t));
    }
}

/// Strength and weight on one pad: across is stronger, up is heavier. Pairs the game
/// doesn't save are striped and can't be picked.
pub(crate) fn body_pad(ui: &mut egui::Ui, id: impl std::hash::Hash, choice: &mut [u32; 2], columns: u32, allowed: impl Fn([u32; 2]) -> bool) -> bool {
    const ROWS: u32 = 4;
    let id = ui.make_persistent_id(id);
    let width = ui.available_width().min(430.);
    let gap = 7.;
    let left = 22.;
    let cell = vec2(((width - left + gap) / columns as f32 - gap).min(74.), 40.);
    let step = cell + vec2(gap, gap);
    let (r, _) = ui.allocate_exact_size(vec2(width, ROWS as f32 * step.y + 22.), Sense::hover());
    let grid = Rect::from_min_size(r.min + vec2(left, 0.), vec2(columns as f32 * step.x - gap, ROWS as f32 * step.y - gap));
    let place = |c: [u32; 2]| Rect::from_min_size(grid.min + vec2(c[0] as f32 * step.x, (ROWS - 1 - c[1]) as f32 * step.y), cell);
    let response = ui.interact(grid, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let before = *choice;
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.clicked() || response.dragged()) {
        let d = at - grid.min;
        let pick = [((d.x / step.x).max(0.) as u32).min(columns - 1), ROWS - 1 - ((d.y / step.y).max(0.) as u32).min(ROWS - 1)];
        if allowed(pick) {
            *choice = pick;
        }
    }
    if response.has_focus() {
        for (key, dx, dy) in [(egui::Key::ArrowRight, 1, 0), (egui::Key::ArrowLeft, -1, 0), (egui::Key::ArrowUp, 0, 1), (egui::Key::ArrowDown, 0, -1)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                let pick = [choice[0].saturating_add_signed(dx).min(columns - 1), choice[1].saturating_add_signed(dy).min(ROWS - 1)];
                if allowed(pick) {
                    *choice = pick;
                }
            }
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, format!("Body shape, strength {} of {columns}, weight {} of {ROWS}", choice[0] + 1, choice[1] + 1)));
    let p = ui.painter();
    let hover = response.hover_pos();
    for x in 0..columns {
        for y in 0..ROWS {
            let c = place([x, y]);
            if allowed([x, y]) {
                let lit = glow(ui.ctx(), id.with((x, y)), hover.is_some_and(|at| c.contains(at)));
                p.rect(c, 8, C::from_rgb(25, 36, 55).lerp_to_gamma(ACTIVE, lit), Stroke::new(1., C::from_rgb(42, 56, 80).lerp_to_gamma(ICE, lit)), StrokeKind::Inside);
            } else {
                let clip = p.with_clip_rect(c.intersect(p.clip_rect()));
                clip.rect_filled(c, 8, C::from_rgb(17, 24, 38));
                let mut s = -c.height();
                while s < c.width() {
                    clip.line_segment([pos2(c.left() + s, c.bottom()), pos2(c.left() + s + c.height(), c.top())], Stroke::new(1.5, C::from_rgb(33, 43, 63)));
                    s += 9.;
                }
            }
        }
    }
    // The dot glides to its new place and leaves a short trail.
    let to = place(*choice).center() - grid.min;
    let dragging = response.dragged();
    let at = vec2(follow(ui.ctx(), id.with("x"), to.x, 0.34, dragging), follow(ui.ctx(), id.with("y"), to.y, 0.34, dragging));
    let dot = grid.min + at;
    let end = grid.min + to;
    if dot.distance(end) > 2. {
        p.line_segment([dot, end], Stroke::new(3., PINK.gamma_multiply(0.35)));
    }
    let hot = glow(ui.ctx(), id.with("hot"), response.hovered() || response.has_focus());
    haze(p, dot, Vec2::splat(30. + 6. * hot), PINK.gamma_multiply(0.32));
    p.circle_filled(dot, 16.5, C::from_rgb(11, 16, 28));
    p.add(gradient_box(Rect::from_center_size(dot, Vec2::splat(26. + 2. * hot)), 14.));
    if response.has_focus() {
        p.circle_stroke(dot, 18., Stroke::new(1.5, WHITE));
    }
    p.text(pos2(grid.left(), r.bottom() - 1.), egui::Align2::LEFT_BOTTOM, "Strength →", FontId::proportional(12.5), MUTED);
    let up = p.layout_no_wrap("Weight →".into(), FontId::proportional(12.5), MUTED);
    p.add(egui::epaint::TextShape::new(pos2(r.left(), grid.bottom()), up, MUTED).with_angle(-std::f32::consts::FRAC_PI_2));
    *choice != before
}

/// A level as steps that climb.
pub(crate) fn stairs(ui: &mut egui::Ui, label: &str, choice: &mut u32, count: u32, limit: u32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let width = ((ui.available_width() - 58.) / count as f32 - 6.).clamp(22., 62.);
        for level in 0..count {
            let open = level <= limit;
            let (r, response) = ui.allocate_exact_size(vec2(width, 46.), if open { Sense::click() } else { Sense::hover() });
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, open, *choice == level, format!("{label} level {}", level + 1)));
            let height = 15. + 29. * (level + 1) as f32 / count as f32;
            let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - height), r.max);
            let lit = glow(ui.ctx(), response.id.with("lit"), open && (response.hovered() || response.has_focus()));
            ui.painter().rect_filled(bar, 6, C::from_rgb(36, 48, 70).lerp_to_gamma(HOVER.lerp_to_gamma(ICE, 0.2), lit).gamma_multiply(if open { 1. } else { 0.4 }));
            let on = glow(ui.ctx(), response.id.with("on"), level <= *choice);
            if on > 0. {
                let t = level as f32 / (count - 1).max(1) as f32;
                ui.painter().rect_filled(bar, 6, SKY.lerp_to_gamma(PINK, t).gamma_multiply(on));
            }
            if response.has_focus() {
                ui.painter().rect_stroke(bar.expand(2.), 7, Stroke::new(1., WHITE), StrokeKind::Outside);
            }
            if response.clicked() {
                *choice = level;
            }
            if open { response.on_hover_cursor(egui::CursorIcon::PointingHand); } else { response.on_hover_text("The game doesn't save this level for this character."); }
        }
        ui.add_space(4.);
        ui.label(RichText::new(format!("{} of {count}", *choice + 1)).font(display(14.)).color(WHITE));
    });
}

/// A value on a ring. Drag around it, use the arrow keys, or type the number.
pub(crate) fn dial_slider(ui: &mut egui::Ui, id: impl std::hash::Hash, label: &str, value: &mut u8, max: u8) {
    let id = ui.make_persistent_id(id);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(104., 104.), Sense::hover());
        let response = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if let Some(at) = response.interact_pointer_pos().filter(|at| at.distance(r.center()) > 14.) {
            let d = at - r.center();
            let turn = d.x.atan2(-d.y) / std::f32::consts::TAU;
            let share = if turn < 0. { turn + 1. } else { turn };
            let old = f32::from(*value) / f32::from(max);
            // Going past the top stops there instead of jumping to the other end.
            let share = if response.dragged() && !response.drag_started() && (share - old).abs() > 0.5 { old.round() } else { share };
            *value = (share * f32::from(max)).round() as u8;
        }
        if response.has_focus() {
            for (key, by) in [(egui::Key::ArrowRight, 1i16), (egui::Key::ArrowUp, 1), (egui::Key::ArrowLeft, -1), (egui::Key::ArrowDown, -1)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                    *value = (i16::from(*value) + by).clamp(0, i16::from(max)) as u8;
                }
            }
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        }
        response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*value), label));
        let share = f32::from(*value) / f32::from(max);
        let shown = follow(ui.ctx(), id.with("v2"), share, 0.45, response.dragged()) * entrance(ui.ctx(), id.with("in"), 0.8);
        let hot = glow(ui.ctx(), id.with("hot"), response.hovered() || response.dragged() || response.has_focus());
        dial(ui.painter(), r.center(), 42., 9. + 1.5 * hot, shown);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{:.0}", shown * f32::from(max)), display(24.), WHITE);
        if response.has_focus() {
            ui.painter().circle_stroke(r.center(), 50., Stroke::new(1., WHITE));
        }
        ui.label(RichText::new(label).size(13.5).color(MUTED));
        ui.add(egui::DragValue::new(value).range(0..=max).speed(0.4));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Shape};

    /// Drags from `a` to `b`, lets go, and returns the marker before and after that.
    fn drag(a: Pos2, b: Pos2, mut show: impl FnMut(&mut egui::Ui), mark: impl Fn(&Shape) -> Option<Pos2>) -> (Pos2, Vec<Pos2>) {
        let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);
        let mut frame = 0;
        let mut paint = |events: Vec<Event>| {
            let time = f64::from(frame) / 60.;
            frame += 1;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600., 500.))), time: Some(time), events, ..Default::default() };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| show(ui));
            });
            let mut stack: Vec<_> = out.shapes.into_iter().map(|s| s.shape).collect();
            let mut found = None;
            while let Some(shape) = stack.pop() {
                found = found.or(mark(&shape));
                if let Shape::Vec(inner) = shape {
                    stack.extend(inner);
                }
            }
            found.expect("marker")
        };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for _ in 0..90 {
            paint(vec![Event::PointerMoved(a)]);
        }
        paint(vec![button(a, true)]);
        for n in 1..=40 {
            paint(vec![Event::PointerMoved(a + (b - a) * (n as f32 / 40.))]);
        }
        let held = paint(vec![]);
        let mut after = vec![paint(vec![button(b, false)])];
        after.extend((0..40).map(|_| paint(vec![])));
        (held, after)
    }

    #[test]
    fn dragged_controls_stay_put_when_let_go() {
        let circle = |fits: fn(&egui::epaint::CircleShape) -> bool| move |s: &Shape| if let Shape::Circle(c) = s && fits(c) { Some(c.center) } else { None };
        let mut minutes = 800;
        let mut cell = [0, 0];
        let (mut ring, mut bar) = (50, 20);
        let runs = [
            ("sun", drag(pos2(60., 120.), pos2(430., 170.), |ui| { day_dial(ui, &mut minutes, true); }, circle(|c| c.fill == WHITE && c.radius >= 12.))),
            ("body pad", drag(pos2(60., 170.), pos2(240., 30.), |ui| { ui.set_max_width(320.); body_pad(ui, "pad", &mut cell, 5, |_| true); }, circle(|c| c.radius == 16.5))),
            ("ring", drag(pos2(338., 52.), pos2(260., 62.), |ui| dial_slider(ui, "ring", "Health", &mut ring, 100),
                // The large number in the ring, not the box under it.
                |s| if let Shape::Text(t) = s && t.galley.size().y > 24. { t.galley.text().parse::<f32>().ok().map(|n| pos2(n, 0.)) } else { None })),
            ("bar", drag(pos2(150., 15.), pos2(420., 15.), |ui| meter_slider(ui, "bar", "Health", &mut bar, 100), circle(|c| c.fill == WHITE && c.stroke.width == 2.))),
        ];
        let jumps: Vec<_> = runs.iter().map(|(name, (held, after))| (name, after.iter().map(|at| at.distance(*held)).fold(0., f32::max))).filter(|(_, far)| *far > 1.5).collect();
        assert!(jumps.is_empty(), "{jumps:?}");
        assert!(minutes > 1200 && cell[0] > 1 && ring > 60 && bar > 60, "{minutes} {cell:?} {ring} {bar}");
    }
}
