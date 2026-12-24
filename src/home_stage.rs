//! Home on a normal-sized window: the chosen save fills the page, the rest wait in a
//! fan of cards and a shelf. Small windows and Focus mode use the compact library.
use super::*;
use studio_ui::{band, ease_out, glide, mission_code, shade_card, still, tile_photo};
#[cfg(test)]
use studio_ui::MISSIONS;

/// What Home shows about one save, taken from the read-only scan.
#[derive(Clone)]
struct Entry {
    stamp: Option<i64>,
    latest: bool,
    mission: String,
    percent: Option<u8>,
    name: String,
    time: String,
    manual: bool,
    fingerprint: String,
    index: usize,
}

impl Entry {
    fn new(h: &Highlight<'_>) -> Self {
        let (mission, percent) = split_title(h.title);
        Self {
            stamp: h.timestamp,
            latest: h.latest,
            mission: mission.to_owned(),
            percent,
            name: h.name.to_owned(),
            time: h.time.to_owned(),
            manual: h.manual,
            fingerprint: h.fingerprint.to_owned(),
            index: h.index,
        }
    }
    fn accent(&self) -> C {
        if self.manual { ICE } else { PINK }
    }
    fn number(&self) -> String {
        self.name
            .strip_prefix("SARC")
            .and_then(|n| n.parse::<u32>().ok())
            .map_or_else(|| if self.manual { "—" } else { "A" }.to_owned(), |n| format!("{n:02}"))
    }
    fn kind(&self) -> &'static str {
        match (self.latest, self.manual) {
            (true, _) => "Latest manual",
            (_, true) => "Manual save",
            _ => "Autosave",
        }
    }
    /// Date and clock without seconds or zone.
    fn when(&self) -> (String, String) {
        match self.time.split_once("   ") {
            Some((date, clock)) => (date.to_owned(), clock.chars().take(5).collect()),
            None => (self.time.clone(), String::new()),
        }
    }
}

/// "Caught Slipping (57%)" holds the game's own progress figure.
fn split_title(title: &str) -> (&str, Option<u8>) {
    let title = title.strip_prefix("(Autosave) ").unwrap_or(title);
    let percent = title
        .strip_suffix("%)")
        .and_then(|t| t.rsplit_once(" ("))
        .and_then(|(name, n)| Some((name, n.parse::<u8>().ok().filter(|n| *n <= 100)?)));
    percent.map_or((title, None), |(name, n)| (name, Some(n)))
}

impl Art {
    /// The game's picture for a mission, from the optional vice-previews/missions folder.
    pub(super) fn mission(&mut self, ctx: &egui::Context, title: &str) -> Option<egui::TextureHandle> {
        let code = mission_code(split_title(title).0)?;
        if self.missions.len() > 24 && !self.missions.contains_key(code) {
            self.missions.clear();
        }
        self.missions
            .entry(code)
            .or_insert_with(|| {
                let bytes = catalog::stills::mission(code)?;
                catalog::local_art(ctx, code, &bytes)
            })
            .clone()
    }
}

fn ago(stamp: i64, now: i64) -> String {
    let some = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match now - stamp {
        ..0 => String::new(),
        0..60 => "just now".into(),
        s @ 60..3600 => some(s / 60, "minute"),
        s @ 3600..86400 => some(s / 3600, "hour"),
        s @ 86400..5_184_000 => some(s / 86400, "day"),
        s => some(s / 2_592_000, "month"),
    }
}

/// Shape of the save cards, close to the game's own mission pictures.
const ASPECT: f32 = 1.72;
/// Below this the hero shows editors as icons.
const TIGHT: f32 = 510.;
/// Corner radius of the save cards.
const RADIUS: f32 = 14.;

/// Corners of a rounded card turned by `angle`, clockwise from the top left.
fn outline(center: Pos2, size: egui::Vec2, angle: f32, radius: f32) -> Vec<Pos2> {
    let half = size * 0.5 - egui::Vec2::splat(radius);
    let turn = egui::emath::Rot2::from_angle(angle);
    let mut points = Vec::with_capacity(28);
    for (n, corner) in [vec2(-1., -1.), vec2(1., -1.), vec2(1., 1.), vec2(-1., 1.)].into_iter().enumerate() {
        for step in 0..7 {
            let a = std::f32::consts::FRAC_PI_2 * (n as f32 + 2. + step as f32 / 6.);
            points.push(center + turn * (half * corner + egui::Vec2::angled(a) * radius));
        }
    }
    points
}

/// A photo cut to a turned, rounded card, with a soft outer edge.
fn photo_card(p: &egui::Painter, center: Pos2, size: egui::Vec2, angle: f32, tex: &egui::TextureHandle, uv: Rect, tint: C) {
    let back = egui::emath::Rot2::from_angle(-angle);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let mut add = |pos: Pos2, color: C| {
        let at = (back * (pos - center)) / size + vec2(0.5, 0.5);
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: uv.min + at.clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.)) * uv.size(), color });
    };
    add(center, tint);
    let inner = outline(center, size - egui::Vec2::splat(1.), angle, RADIUS);
    let outer = outline(center, size + egui::Vec2::splat(1.), angle, RADIUS + 1.);
    inner.iter().for_each(|q| add(*q, tint));
    outer.iter().for_each(|q| add(*q, C::TRANSPARENT));
    let n = inner.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_triangle(0, i + 1, j + 1);
        mesh.add_triangle(i + 1, j + 1, n + i + 1);
        mesh.add_triangle(j + 1, n + j + 1, n + i + 1);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// A light that runs around the card's edge, blue at the tail and pink at the head.
fn border_beam(p: &egui::Painter, rect: Rect, time: f64, alpha: f32) {
    let mut points = outline(rect.center(), rect.size(), 0., RADIUS);
    points.push(points[0]);
    let lengths: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f32 = lengths.iter().sum();
    let at = |mut d: f32| {
        d = d.rem_euclid(total);
        for (w, l) in points.windows(2).zip(&lengths) {
            if d <= *l {
                return w[0] + (w[1] - w[0]) * (d / l.max(0.001));
            }
            d -= l;
        }
        points[0]
    };
    const PIECES: usize = 64;
    let head = (time / 6.).fract() as f32 * total;
    let trail: Vec<Pos2> = (0..=PIECES).map(|i| at(head + total * 0.3 * i as f32 / PIECES as f32)).collect();
    // One path coloured by position, so the glow has no seams.
    for (width, strength) in [(8., 0.13), (2.4, 1.)] {
        let track = trail.clone();
        let stroke = egui::epaint::PathStroke::new_uv(width, move |_, pos| {
            let near = track.iter().enumerate().min_by(|a, b| a.1.distance_sq(pos).total_cmp(&b.1.distance_sq(pos))).map_or(0, |n| n.0);
            let t = near as f32 / PIECES as f32;
            ICE.lerp_to_gamma(PINK, t).gamma_multiply(t * strength * alpha)
        });
        p.add(egui::Shape::Path(egui::epaint::PathShape { points: trail.clone(), closed: false, fill: C::TRANSPARENT, stroke }));
    }
}

/// Story progress as a ring that fills while the number counts up. Track and fill
/// share one centre line.
fn ring(p: &egui::Painter, center: Pos2, radius: f32, percent: u8, t: f32) {
    const WIDTH: f32 = 5.;
    let start = -std::f32::consts::FRAC_PI_2;
    band(p, center, radius, WIDTH, start, std::f32::consts::TAU, |_| C::from_white_alpha(26));
    let share = f32::from(percent) / 100. * t;
    if share > 0.004 {
        let sweep = std::f32::consts::TAU * share;
        for (angle, color) in [(start, ICE), (start + sweep, PINK)] {
            p.circle_filled(center + egui::Vec2::angled(angle) * radius, WIDTH * 0.5, color);
        }
        band(p, center, radius, WIDTH, start, sweep, |t| ICE.lerp_to_gamma(PINK, t));
    }
    p.text(center, egui::Align2::CENTER_CENTER, format!("{:.0}%", f32::from(percent) * t), display(radius * 0.56), WHITE);
}

/// Seconds since `key` last changed under this id.
fn since(ctx: &egui::Context, id: egui::Id, key: usize) -> f32 {
    let now = ctx.input(|i| i.time);
    let (_, start) = ctx.data_mut(|d| {
        let saved = d.get_temp_mut_or(id, (key, now));
        if saved.0 != key {
            *saved = (key, now);
        }
        *saved
    });
    (now - start) as f32
}

/// beUI's content reveal: fade in while rising 8 points, later items a beat behind.
fn reveal(ctx: &egui::Context, age: f32, order: usize) -> (f32, egui::Vec2) {
    if still(ctx) {
        return (1., egui::Vec2::ZERO);
    }
    let t = (age - order as f32 * 0.045) / 0.26;
    if t < 1. {
        ctx.request_repaint();
    }
    let t = ease_out(t);
    (t, vec2(0., 8. * (1. - t)))
}

/// A quiet button over the artwork.
fn ghost(ui: &mut egui::Ui, icon: Option<studio_ui::Icon>, label: &str) -> egui::Response {
    ghost_button(ui, icon, label, false)
}
fn ghost_button(ui: &mut egui::Ui, icon: Option<studio_ui::Icon>, label: &str, icon_only: bool) -> egui::Response {
    let text = ui.painter().layout_no_wrap(if icon_only { String::new() } else { label.to_owned() }, FontId::proportional(14.5), WHITE);
    let lead = if icon.is_some() { 27. } else { 0. };
    let (r, response) = ui.allocate_exact_size(vec2(if icon_only { 46. } else { text.size().x + lead + 26. }, 40.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hot = response.hovered() || response.has_focus();
    let lit = if still(ui.ctx()) { f32::from(hot) } else { ui.ctx().animate_bool_with_time(response.id.with("lit"), hot, if hot { 0.1 } else { 0.22 }) };
    let dip = if response.is_pointer_button_down_on() && !still(ui.ctx()) { 0.015 } else { 0. };
    let r = r.shrink2(r.size() * dip);
    ui.painter().rect(r, 8, C::from_black_alpha(130).lerp_to_gamma(studio_ui::ACTIVE, lit), Stroke::new(1., EDGE.lerp_to_gamma(ICE, lit)), egui::StrokeKind::Inside);
    if let Some(icon) = icon {
        studio_ui::icon(ui.painter(), r.left_center() + vec2(23., 0.), icon, ICE);
    }
    ui.painter().galley(pos2(r.left() + 13. + lead, r.center().y - text.size().y * 0.5), text, WHITE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the user did this frame.
#[derive(Default)]
struct Did {
    open: Option<(usize, Page)>,
    photo: Option<String>,
    browse: bool,
    refresh: bool,
}

impl Studio {
    pub(in crate::app) fn home_stage_fits(&self, ctx: &egui::Context) -> bool {
        let screen = ctx.screen_rect();
        self.page == Page::Overview
            && self.draft.is_none()
            && !studio_ui::focus_mode(ctx)
            && screen.width() >= 1000.
            && screen.height() >= 640.
    }

    /// The backdrop, a few points larger than the page so it can drift with the pointer.
    fn stage_backdrop(&mut self, ui: &mut egui::Ui, area: Rect) {
        let drift = if still(ui.ctx()) {
            egui::Vec2::ZERO
        } else {
            let want = ui.ctx().pointer_hover_pos().map_or(egui::Vec2::ZERO, |at| {
                let t = (at - area.center()) / area.size();
                vec2(-14. * t.x.clamp(-0.5, 0.5), -9. * t.y.clamp(-0.5, 0.5))
            });
            let ease = |name: &str, v: f32| ui.ctx().animate_value_with_time(ui.id().with(name), v, 0.5);
            vec2(ease("drift-x", want.x), ease("drift-y", want.y))
        };
        // The picture runs on behind the side menu.
        let full = if self.menu_fits(ui.ctx()) { Rect::from_min_max(pos2(0., area.top()), area.max) } else { area };
        let mut wide = ui.new_child(egui::UiBuilder::new().id_salt("backdrop").max_rect(full));
        wide.set_clip_rect(full);
        self.header_art(ui).backdrop(&wide, full.expand2(vec2(9., 7.)).translate(drift));
        studio_ui::fade_down(wide.painter(), full, 0, 215);
    }

    pub(in crate::app) fn home_stage(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        self.stage_backdrop(ui, area);
        let pad = (area.width() * 0.045).clamp(34., 72.);
        if self.transfer.home_archives().is_empty() {
            self.home.clear_scan();
            self.first_run(ui, area, pad);
            return;
        }
        // Where Customize previews the wordmark, which the side bar shows on this page.
        let sign = Rect::from_min_size(area.min + vec2(pad, 70.), vec2(480., 110.));
        let top = Rect::from_min_max(area.min + vec2(pad, 20.), pos2(area.right() - pad, area.top() + 62.));
        #[cfg(feature = "ui-capture")]
        match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            Ok("Home Timeline") => self.home.view = LibraryView::Timeline,
            Ok("Home Gallery") => self.home.view = LibraryView::Gallery,
            _ => {}
        }
        if self.home.view != LibraryView::Latest {
            // Every save at once: the same page, dimmed, with the library on top.
            ui.painter().rect_filled(area, 0, C::from_rgba_unmultiplied(9, 10, 20, 150));
            let [open, scan, customize] = self.stage_bar(ui, top, false);
            self.home_actions(ui, open, scan, customize, area, sign);
            let body = Rect::from_min_max(pos2(area.left() + pad, top.bottom() + 12.), pos2(area.right() - pad + 16., area.bottom() - 14.));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                studio_ui::vice_scroll(ui, egui::ScrollArea::vertical().id_salt(("home-all", self.home.view as u8)).auto_shrink([false, false]), |ui| {
                    ui.set_width(body.width() - 18.);
                    self.home_library(ui);
                });
            });
            return;
        }
        self.home.selected = self.home.selected.min(self.transfer.home_archives().len() - 1);
        self.start_home_scan();
        #[cfg(feature = "ui-capture")]
        if let Some(slot) = std::env::var("VICE_STUDIO_CAPTURE_SLOT").ok().and_then(|s| s.parse().ok()) {
            self.home.manual_index = Some(slot);
        }
        let entries: Option<Vec<Entry>> = self
            .home
            .scan
            .as_mut()
            .and_then(|(_, scan)| scan.highlights(ui.ctx()))
            .map(|(_, slots)| slots.iter().map(Entry::new).collect());
        let shelf = Rect::from_min_max(pos2(area.left() + pad, area.bottom() - 152.), area.max - vec2(pad, 18.));
        let hero = Rect::from_min_max(pos2(area.left() + pad, top.bottom() + 6.), pos2(area.right() - pad, shelf.top() - 14.));
        let [open, scan, customize] = self.stage_bar(ui, top, false);
        self.home_actions(ui, open, scan, customize, area, sign);
        let mut did = Did::default();
        match entries {
            None => {
                ui.put(Rect::from_center_size(hero.center(), vec2(240., 30.)), egui::Label::new(RichText::new("Reading your saves…").font(display(18.)).color(WHITE)));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            }
            Some(entries) if entries.is_empty() => {
                ui.scope_builder(egui::UiBuilder::new().max_rect(hero), |ui| {
                    ui.add_space(hero.height() * 0.2);
                    studio_ui::empty(ui, studio_ui::Icon::File, "No story saves in this ZIP", "Try a decrypted export, or open another file.");
                });
                self.stage_shelf(ui, shelf, &entries, 0, &mut did);
            }
            Some(entries) => {
                let chosen = self.home.manual_index
                    .and_then(|i| entries.iter().position(|e| e.index == i))
                    .or_else(|| entries.iter().position(|e| e.latest))
                    .unwrap_or(0);
                let next = self.stage_shelf(ui, shelf, &entries, chosen, &mut did);
                let picked = self.stage_hero(ui, hero, &entries, chosen, &mut did);
                if let Some(at) = picked.or(next) {
                    self.home.manual_index = Some(entries[at].index);
                }
            }
        }
        self.finish_home(ui.ctx(), did.photo, did.refresh, did.browse, did.open);
    }

    /// File buttons on the right, the artwork switch beside them.
    fn stage_bar(&mut self, ui: &mut egui::Ui, bar: Rect, first: bool) -> [bool; 3] {
        let (mut open, mut scan, mut customize) = (false, false, false);
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            if !first {
                open = ghost(ui, Some(studio_ui::Icon::File), "Open save…").clicked();
                scan = ghost(ui, Some(studio_ui::Icon::Folder), "Scan folder…").clicked();
            }
            customize = ghost(ui, Some(studio_ui::Icon::Sparkle), "Customize").clicked();
            ui.add_space(10.);
            let art = self.home.art.as_mut().expect("backdrop loaded");
            if art.scenes.len() > 1 {
                for (step, mark, label) in [(1, "›", "Next backdrop"), (art.scenes.len() - 1, "‹", "Previous backdrop")] {
                    let (r, hit) = ui.allocate_exact_size(vec2(28., 34.), Sense::click());
                    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
                    ui.painter().text(r.center() - vec2(0., 2.), egui::Align2::CENTER_CENTER, mark, display(24.), if hit.hovered() || hit.has_focus() { PINK } else { ICE });
                    if hit.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        art.current = (art.current + step) % art.scenes.len();
                    }
                    if step == 1 {
                        ui.add_sized([108., 30.], egui::Label::new(RichText::new(art.scenes[art.current].0).font(display(13.)).color(WHITE)).truncate());
                    }
                }
            }
        });
        [open, scan, customize]
    }

    fn stage_hero(&mut self, ui: &mut egui::Ui, hero: Rect, entries: &[Entry], chosen: usize, did: &mut Did) -> Option<usize> {
        let ctx = ui.ctx().clone();
        let e = &entries[chosen];
        let age = since(&ctx, ui.id().with("hero-age"), chosen);
        let accent = e.accent();
        // The deck keeps the right side; words get what is left.
        let width = (hero.width() * 0.425).min((hero.height() - 40.) * ASPECT).clamp(300., 640.);
        let card = vec2(width, width / ASPECT);
        let center = pos2(hero.right() - card.x * 0.5 - card.x * 0.17, hero.center().y - 4.);
        let words = Rect::from_min_max(hero.min, pos2(center.x - card.x * 0.5 - card.x * 0.17 - 26., hero.bottom()));

        let line = |order: usize| reveal(&ctx, age, order);
        let mut p = ui.painter().clone();
        let wrapped = |size: f32| {
            let script = FontId::new(size, egui::FontFamily::Name("ocean".into()));
            let mut job = egui::text::LayoutJob::simple(e.mission.clone(), script, WHITE, words.width());
            job.wrap.max_rows = 2;
            job
        };
        let title_size = (words.width() * 0.135).clamp(42., 80.);
        let title = p.layout_job(wrapped(title_size));
        let title = if title.elided || title.rows.len() > 1 { p.layout_job(wrapped(title_size * 0.74)) } else { title };
        let block = 46. + title.size().y + 14. + 78. + 28. + 46. + if words.width() < TIGHT { 0. } else { 52. };
        let mut y = words.top() + ((words.height() - block) * 0.46).max(0.);

        // Where this save came from.
        let (a, d) = line(0);
        p.set_opacity(a);
        let tag = p.layout_no_wrap(if e.manual { format!("{}   {}", e.kind(), e.name) } else { e.kind().to_owned() }, display(13.), accent);
        let chip = Rect::from_min_size(pos2(words.left(), y) + d, tag.size() + vec2(24., 11.));
        p.rect(chip, chip.height() / 2., C::from_black_alpha(140), Stroke::new(1., accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        p.galley(chip.min + vec2(12., 5.5), tag, accent);
        y += 46.;

        // The mission.
        let (a, d) = line(1);
        p.set_opacity(a);
        let at = pos2(words.left() - 1., y) + d;
        p.galley_with_override_text_color(at + vec2(0., 2.), title.clone(), C::from_black_alpha(140));
        y += title.size().y + 14.;
        p.galley(at, title, WHITE);

        // Progress and time.
        let (a, d) = line(2);
        p.set_opacity(a);
        let mut x = words.left();
        if let Some(percent) = e.percent {
            let t = if still(&ctx) { 1. } else { ease_out(age / 0.8) };
            if t < 1. {
                ctx.request_repaint();
            }
            ring(&p, pos2(x + 37., y + 39.) + d, 34., percent, t);
            x += 94.;
        }
        let (date, clock) = e.when();
        let now = chrono::Utc::now().timestamp();
        p.text(pos2(x, y + 27.) + d, egui::Align2::LEFT_CENTER, if clock.is_empty() { date.clone() } else { format!("{date}   {clock}") }, display(19.), WHITE);
        let mut second = e.stamp.map(|s| ago(s, now)).unwrap_or_default();
        if !e.manual
            && let Some((manual, auto)) = entries.iter().find(|m| m.latest).and_then(|m| m.stamp).zip(e.stamp)
        {
            second = save_interval(manual, auto);
        }
        p.text(pos2(x, y + 52.) + d, egui::Align2::LEFT_CENTER, second, FontId::proportional(14.5), MUTED);
        y += 78. + 28.;

        // Open it, or go straight to an editor.
        let (a, d) = line(3);
        let row = Rect::from_min_size(pos2(words.left(), y) + d, vec2(words.width(), 110.));
        ui.scope_builder(egui::UiBuilder::new().id_salt("hero-actions").max_rect(row), |ui| {
            ui.set_opacity(a);
            ui.spacing_mut().item_spacing = vec2(9., 9.);
            // Narrow pages keep everything on one row, with icons for the editors.
            let tight = words.width() < TIGHT;
            let editors = |ui: &mut egui::Ui, did: &mut Did| {
                for page in [Page::Garage, Page::Wardrobe, Page::Appearance, Page::Armory] {
                    if ghost_button(ui, Some(page.icon()), page.name(), tight).on_hover_text(format!("Open this save in {}", page.name())).clicked() {
                        did.open = Some((e.index, page));
                    }
                }
            };
            ui.horizontal(|ui| {
                if ui.add_sized([if tight { 150. } else { 176. }, 46.], studio_ui::primary("Open this save")).clicked() {
                    did.open = Some((e.index, Page::Overview));
                }
                if tight {
                    editors(ui, did);
                }
            });
            if !tight {
                ui.horizontal(|ui| editors(ui, did));
            }
        });
        self.stage_fan(ui, center, card, entries, chosen, did)
    }

    /// Saves as a fan of cards. The chosen one faces you; click another to deal it in.
    fn stage_fan(&mut self, ui: &mut egui::Ui, center: Pos2, card: egui::Vec2, entries: &[Entry], chosen: usize, did: &mut Did) -> Option<usize> {
        let ctx = ui.ctx().clone();
        let place = glide(&ctx, ui.id().with("fan"), chosen as f32, 0.34);
        let prefer = self.home.prefer_slot_photo;
        let art = self.home.art.as_mut().expect("backdrop loaded");
        if art.photos.len() > 32 {
            art.photos.clear();
        }
        self.home.card_aspect = Some(card.x / card.y);
        let mut order: Vec<usize> = (0..entries.len()).filter(|i| (*i as f32 - place).abs() < 2.7).collect();
        order.sort_by(|a, b| (*b as f32 - place).abs().total_cmp(&(*a as f32 - place).abs()));
        let mut picked = None;
        for i in order {
            let e = &entries[i];
            let away = i as f32 - place;
            let front = i == chosen;
            let id = ui.make_persistent_id(("fan-card", e.index, &e.fingerprint));
            let size = card * (1. - 0.10 * away.abs());
            let mut middle = center + vec2(away * card.x * 0.135, away.abs().powf(1.5) * 7.);
            let hit = Rect::from_center_size(middle, size);
            let response = ui.interact(hit, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} {}", e.mission, e.name)));
            let hot = response.hovered() || response.has_focus();
            let lift = if still(&ctx) { 0. } else { ctx.animate_bool_with_time(id.with("lift"), hot, if hot { 0.1 } else { 0.22 }) };
            middle.y -= 7. * lift;
            let angle = (away * 3.4).to_radians();
            let mut p = ui.painter().clone();
            p.set_opacity((2.7 - away.abs()).clamp(0., 1.));
            // Soft shadow, then the photo.
            p.add(egui::epaint::Shadow { offset: [0, 10], blur: 28, spread: 0, color: C::from_black_alpha(120) }.as_shape(Rect::from_center_size(middle, size), RADIUS));
            let own = art.slot_photo(&ctx, &e.fingerprint);
            let missing = own.is_none();
            let shot = own.filter(|_| prefer);
            let side = usize::from(!e.manual);
            let shot = shot.or_else(|| art.mission(&ctx, &e.mission));
            let crop = if shot.is_some() { Framing { zoom: 1., x: 0.5, y: 0.5 } } else { art.card_crop(side) };
            let dim = (255. - 105. * away.abs().min(1.)) as u8;
            let pictured = shot.is_some();
            let shot = shot.or_else(|| art.cards[side].clone());
            let flying = shot.clone();
            if let Some(tex) = shot {
                let uv = crop.uv(size.x / size.y / tex.aspect_ratio(), false);
                photo_card(&p, middle, size, angle, &tex, uv, C::from_gray(dim));
            } else {
                p.add(egui::Shape::convex_polygon(outline(middle, size, angle, RADIUS), PANEL, Stroke::NONE));
            }
            p.add(egui::Shape::closed_line(outline(middle, size, angle, RADIUS), Stroke::new(1.3, if front { e.accent().gamma_multiply(0.75) } else { EDGE.lerp_to_gamma(ICE, lift) })));
            if front && away.abs() < 0.5 {
                if let Some(tex) = &flying {
                    self.menu.card = Some((tex.clone(), Rect::from_center_size(middle, size)));
                }
                let r = Rect::from_center_size(middle, size);
                let calm = 1. - away.abs() * 2.;
                p.set_opacity(calm);
                shade_card(&p, r.shrink(0.7), RADIUS, 0.36, 205);
                p.text(r.left_bottom() + vec2(18., -13.), egui::Align2::LEFT_BOTTOM, e.number(), display(34.), WHITE);
                p.text(r.right_bottom() + vec2(-18., -21.), egui::Align2::RIGHT_BOTTOM, if e.manual { "manual" } else { "autosave" }, FontId::proportional(13.), e.accent());
                if !still(&ctx) && (cfg!(feature = "ui-capture") || ctx.input(|i| i.focused)) {
                    border_beam(&p, r, ctx.input(|i| i.time), calm);
                    ctx.request_repaint_after(std::time::Duration::from_millis(33));
                }
                // A save with a picture only offers its own cover on hover.
                if missing && (!pictured || ui.rect_contains_pointer(r)) {
                    let chip = Rect::from_min_size(r.right_top() + vec2(-90., 12.), vec2(78., 28.));
                    let add = ui.interact(chip, id.with("photo"), Sense::click())
                        .on_hover_text("Give this save its own cover. VIce keeps a small copy on this PC.")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    add.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Add photo to {}", e.name)));
                    let over = add.hovered() || add.has_focus();
                    p.rect(chip, 14, if over { ICE } else { C::from_black_alpha(150) }, Stroke::new(1., ICE.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                    p.text(chip.center(), egui::Align2::CENTER_CENTER, "+ Photo", display(12.5), if over { BG } else { ICE });
                    if add.clicked() {
                        did.photo = Some(e.fingerprint.clone());
                        continue;
                    }
                }
            }
            if response.clicked() {
                if front {
                    did.open = Some((e.index, Page::Overview));
                } else {
                    picked = Some(i);
                }
            }
        }
        picked
    }

    /// Every save in the archive, newest first, with an outline that glides to the chosen one.
    fn stage_shelf(&mut self, ui: &mut egui::Ui, shelf: Rect, entries: &[Entry], chosen: usize, did: &mut Did) -> Option<usize> {
        let ctx = ui.ctx().clone();
        let head = Rect::from_min_size(shelf.min, vec2(shelf.width(), 38.));
        ui.scope_builder(egui::UiBuilder::new().id_salt("shelf-head").max_rect(head).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.label(RichText::new("Your saves").font(display(19.)).color(WHITE));
            ui.label(RichText::new(entries.len().to_string()).color(MUTED));
            ui.add_space(8.);
            studio_ui::segmented(ui, "home-view", &mut self.home.view, &[(LibraryView::Latest, "Latest"), (LibraryView::Gallery, "Gallery"), (LibraryView::Timeline, "Timeline")]);
            ui.add_space(4.);
            self.archive_picker(ui, 230.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                did.browse = ui.button(if entries.is_empty() { "See scan results" } else { "Browse all slots" }).clicked();
                ui.add_space(4.);
                did.refresh = ui.link("Refresh").clicked();
            });
        });
        if entries.is_empty() {
            return None;
        }
        let row = Rect::from_min_max(pos2(shelf.left(), head.bottom() + 8.), shelf.max);
        let gap = 9.;
        let wanted = 206.;
        let fit = ((row.width() + gap) / (wanted + gap)).floor().max(1.) as usize;
        let tile = vec2((row.width() + gap) / fit as f32 - gap, row.height());
        let last = entries.len().saturating_sub(fit);
        // Follow the choice; the wheel looks around without changing it.
        let seen = ui.id().with("shelf-choice");
        if ctx.data(|d| d.get_temp::<usize>(seen)) != Some(chosen) {
            ctx.data_mut(|d| d.insert_temp(seen, chosen));
            self.home.manual_start = self.home.manual_start.clamp((chosen + 1).saturating_sub(fit), chosen);
        }
        if ui.rect_contains_pointer(row) {
            let turn = ctx.input(|i| i.raw_scroll_delta.y + i.raw_scroll_delta.x);
            if turn < -0.5 {
                self.home.manual_start += 1;
            } else if turn > 0.5 {
                self.home.manual_start = self.home.manual_start.saturating_sub(1);
            }
        }
        self.home.manual_start = self.home.manual_start.min(last);
        let slide = glide(&ctx, ui.id().with("shelf-slide"), self.home.manual_start as f32, 0.28);
        let spot = glide(&ctx, ui.id().with("shelf-spot"), chosen as f32, 0.28);
        let clip = row.expand(3.).intersect(ui.clip_rect());
        let p = ui.painter().with_clip_rect(clip);
        let at = |n: f32| Rect::from_min_size(row.min + vec2((n - slide) * (tile.x + gap), 0.), tile);
        p.add(studio_ui::gradient_box(at(spot).expand(2.), 12.));
        let mut picked = None;
        for (i, e) in entries.iter().enumerate() {
            let r = at(i as f32);
            if !r.intersects(clip) {
                continue;
            }
            let on = i == chosen;
            let response = ui.interact(r.intersect(clip), ui.id().with(("shelf", e.index, &e.fingerprint)), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{} {} {}", e.mission, e.name, e.time)));
            let hot = response.hovered() || response.has_focus();
            let lit = if still(&ctx) { f32::from(hot) } else { ctx.animate_bool_with_time(response.id.with("lit"), hot, if hot { 0.1 } else { 0.22 }) };
            p.rect_filled(r, 10, C::from_rgb(20, 26, 42).lerp_to_gamma(studio_ui::ACTIVE, if on { 1. } else { lit }));
            let accent = e.accent();
            let art = self.home.art.as_mut().expect("backdrop loaded");
            let own = art.slot_photo(&ctx, &e.fingerprint).filter(|_| self.home.prefer_slot_photo);
            if let Some(tex) = own.or_else(|| art.mission(&ctx, &e.mission)) {
                let uv = Framing { zoom: 1., x: 0.5, y: 0.5 }.uv(r.aspect_ratio() / tex.aspect_ratio(), false);
                // Dark on the left, where the words are.
                let bright = 0.62 + 0.3 * if on { 1. } else { lit };
                tile_photo(&p, r, 10., &tex, uv, |x| 0.13 + (bright - 0.13) * ((x - 0.12) / 0.88).clamp(0., 1.).powf(1.25));
            }
            p.text(r.left_center() + vec2(31., 0.), egui::Align2::CENTER_CENTER, e.number(), display(25.), if on || hot { WHITE } else { accent });
            let mut job = egui::text::LayoutJob::simple_singleline(e.mission.clone(), display(14.5), WHITE);
            job.wrap = egui::text::TextWrapping::truncate_at_width(tile.x - 72.);
            let words = p.layout_job(job);
            p.galley(r.left_center() + vec2(60., -21.), words, WHITE);
            let (date, clock) = e.when();
            let short = date.split_once(',').map_or(date.as_str(), |(d, _)| d);
            p.text(r.left_center() + vec2(60., 13.), egui::Align2::LEFT_CENTER, format!("{short}  {clock}"), FontId::proportional(13.), if on { WHITE } else { MUTED });
            if let Some(percent) = e.percent {
                let text = p.layout_no_wrap(format!("{percent}%"), display(12.5), accent);
                let chip = Rect::from_min_size(r.right_bottom() - text.size() - vec2(20., 13.), text.size() + vec2(12., 5.));
                p.rect_filled(chip, 6, C::from_rgba_unmultiplied(10, 13, 26, 190));
                p.galley(chip.min + vec2(6., 2.5), text, accent);
            }
            if response.double_clicked() {
                did.open = Some((e.index, Page::Overview));
            } else if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(i);
            }
        }
        let free = ctx.memory(|m| m.focused().is_none()) && !self.command_open && self.imports.is_none() && !self.home.customizing;
        if free {
            for (key, to) in [(egui::Key::ArrowRight, chosen + 1), (egui::Key::ArrowLeft, chosen.wrapping_sub(1))] {
                if to < entries.len() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                    picked = Some(to);
                }
            }
        }
        picked
    }

    /// No saves yet: one clear first step, and practice saves to try.
    fn first_run(&mut self, ui: &mut egui::Ui, area: Rect, pad: f32) {
        let ctx = ui.ctx().clone();
        let age = since(&ctx, ui.id().with("first-age"), 0);
        let [_, _, customize] = self.stage_bar(ui, Rect::from_min_max(area.min + vec2(pad, 20.), pos2(area.right() - pad, area.top() + 62.)), true);
        let shelf_top = area.bottom() - 146.;
        let width = (area.width() * 0.44).clamp(380., 560.);
        let title = Rect::from_min_size(pos2(area.left() + pad, area.top() + ((shelf_top - area.top() - 300.) * 0.5).max(66.)), vec2(width, width * 0.23));
        let art = self.home.art.as_ref().expect("backdrop loaded");
        art.lettering.paint(ui, title, art.logo.as_ref(), art.steady_neon);
        let (a, d) = reveal(&ctx, age, 1);
        let (mut open, mut scan) = (false, false);
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(title.left(), title.bottom() + 12.) + d, pos2(area.right() - pad, shelf_top))), |ui| {
            ui.set_opacity(a);
            ui.label(RichText::new("Drop a save or decrypted ZIP anywhere to start.").size(18.).color(WHITE));
            ui.add_space(14.);
            ui.horizontal(|ui| {
                open = ui.add_sized([176., 46.], studio_ui::primary("Open save…")).clicked();
                ui.add_space(4.);
                scan = ghost(ui, Some(studio_ui::Icon::Folder), "Scan folder…").clicked();
                if ghost(ui, Some(studio_ui::Icon::Transfer), "Get saves from PS5").clicked() {
                    self.go_to(Page::Transfer);
                }
            });
            ui.add_space(12.);
            ui.horizontal(|ui| {
                if !self.home.hide_guide {
                    if ui.link("Try a practice save").clicked() {
                        self.request(Action::Sample(Example::Set));
                    }
                    if ui.link("Full guide").clicked() {
                        self.guide_open = true;
                    }
                }
                if ui.link("Save folder").clicked() {
                    self.go_to(Page::Settings);
                }
                if ui.link("Refresh").clicked() {
                    self.transfer.refresh_archives();
                }
            });
        });
        self.home_actions(ui, open, scan, customize, area, title);

        // Practice saves, one tile per editor.
        let (a, d) = reveal(&ctx, age, 3);
        let shelf = Rect::from_min_max(pos2(area.left() + pad, shelf_top), area.max - vec2(pad, 20.)).translate(d);
        ui.scope_builder(egui::UiBuilder::new().id_salt("practice").max_rect(shelf), |ui| {
            ui.set_opacity(a);
            ui.label(RichText::new("Practice saves").font(display(17.)).color(WHITE));
            ui.add_space(6.);
            let tiles = PRACTICE;
            let gap = 8.;
            let size = vec2((shelf.width() + gap) / tiles.len() as f32 - gap, 80.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (name, example, icon) in tiles {
                    let (r, response) = ui.allocate_exact_size(size, Sense::click());
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                    let hot = response.hovered() || response.has_focus();
                    let lit = if still(&ctx) { f32::from(hot) } else { ctx.animate_bool_with_time(response.id, hot, if hot { 0.1 } else { 0.22 }) };
                    let r = r.translate(vec2(0., -4. * lit * f32::from(!still(&ctx))));
                    if lit > 0. {
                        ui.painter().add(studio_ui::gradient_box(r.expand(1.5), 11.));
                    }
                    ui.painter().rect(r, 10, C::from_rgba_unmultiplied(18, 24, 40, if lit > 0. { 255 } else { 205 }).lerp_to_gamma(studio_ui::ACTIVE, lit), Stroke::new(1., EDGE.gamma_multiply(1. - lit)), egui::StrokeKind::Inside);
                    studio_ui::icon(ui.painter(), r.center() - vec2(0., 13.), icon, ICE.lerp_to_gamma(WHITE, lit));
                    let mut job = egui::text::LayoutJob::simple(name.into(), FontId::proportional(if size.x < 100. { 12. } else { 13. }), WHITE, size.x - 8.);
                    job.wrap.max_rows = 2;
                    job.halign = Align::Center;
                    let text = ui.painter().layout_job(job);
                    ui.painter().galley(pos2(r.center().x, r.bottom() - 21. - text.size().y * 0.5), text, WHITE);
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.request(Action::Sample(example));
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_give_mission_and_progress() {
        assert_eq!(split_title("Caught Slipping (57%)"), ("Caught Slipping", Some(57)));
        assert_eq!(split_title("(Autosave) Hey Arnold! (8%)"), ("Hey Arnold!", Some(8)));
        assert_eq!(mission_code("Caught Slipping"), Some("BIL_RED"));
        assert_eq!(mission_code("Not a mission"), None);
        assert_eq!(MISSIONS.lines().filter(|l| !l.starts_with('#')).count(), 97);
        // Anything that isn't a plain 0 to 100 stays part of the name.
        for title in ["Prologue", "Take (Two)", "Odd (300%)", "Odd (5.5%)", "(57%)", ""] {
            assert_eq!(split_title(title), (title, None), "{title}");
        }
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 60), "1 minute ago");
        assert_eq!(ago(0, 7200), "2 hours ago");
        assert_eq!(ago(0, 86400 * 17), "17 days ago");
        assert_eq!(ago(0, 86400 * 90), "3 months ago");
        assert_eq!(ago(500, 100), "", "a console clock ahead of this PC says nothing");
    }

    #[test]
    fn a_turned_card_keeps_its_size() {
        let center = pos2(50., 80.);
        for angle in [0., 0.2, -0.4] {
            let back = egui::emath::Rot2::from_angle(-angle);
            let flat: Vec<_> = outline(center, vec2(200., 300.), angle, 16.).into_iter().map(|q| center + back * (q - center)).collect();
            let r = Rect::from_points(&flat);
            assert!((r.width() - 200.).abs() < 0.1 && (r.height() - 300.).abs() < 0.1);
            assert!((r.center() - center).length() < 0.1);
        }
    }
}
