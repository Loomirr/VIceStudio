//! The menu on the left: a few named groups, and a picture panel with the pages of
//! whichever group the pointer is on. It is the same on Home and in every editor.
use super::*;
use egui::{Align2, Area, Id, Order, StrokeKind, TextureHandle};

/// Space kept free for the menu at the left of the window.
pub(super) const SPACE: f32 = 112.;
const RAIL_WIDTH: f32 = 88.;
const PANEL_WIDTH: f32 = 340.;
const TOP: f32 = 56.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Group {
    Saves,
    Characters,
    Garage,
    Weapons,
    World,
    Catalogue,
    Transfer,
    Settings,
}
use Group::*;

impl Group {
    /// The editors sit together at the top, everything else at the bottom.
    const EDIT: [Self; 5] = [Saves, Characters, Garage, Weapons, World];
    const TOOLS: [Self; 3] = [Catalogue, Transfer, Settings];

    fn look(self) -> (&'static str, Icon) {
        match self {
            Saves => ("Saves", Icon::Home),
            Characters => ("Characters", Icon::Person),
            Garage => ("Garage", Icon::Car),
            Weapons => ("Weapons", Icon::Target),
            World => ("World", Icon::Globe),
            Catalogue => ("Catalogue", Icon::Library),
            Transfer => ("Transfer", Icon::Transfer),
            Settings => ("Settings", Icon::Gear),
        }
    }
    fn of(page: Page, loaded: bool) -> Self {
        match page {
            Page::Overview if !loaded => Saves,
            Page::Overview | Page::Appearance | Page::Wardrobe | Page::Character | Page::Pockets => Characters,
            Page::Garage => Garage,
            Page::Armory => Weapons,
            Page::World | Page::Stats | Page::Completion => World,
            Page::Catalogue => Catalogue,
            Page::Transfer | Page::XboxBackups | Page::SaveData => Transfer,
            Page::Settings => Settings,
        }
    }
}

#[derive(Clone, Copy)]
enum Go {
    Page(Page),
    Garage(crate::garage::Tool),
    Weapons(usize),
    Items(&'static str),
    Story(&'static str),
    Open,
    Slots,
    Home,
    Guide,
    Credits,
}

#[derive(Clone, Copy)]
enum Photo {
    City,
    Lucia,
    Jason,
    Car(&'static str),
    Page(&'static str),
    /// A mission picture from the optional folder, all from the first two chapters.
    Mission(&'static str),
}

struct Entry {
    name: &'static str,
    line: String,
    photo: Photo,
    go: Go,
}

#[derive(Default)]
pub(super) struct Menu {
    open: Option<Group>,
    /// What the panel shows while it folds away.
    shown: Option<Group>,
    item: usize,
    wants: Option<(Group, f64)>,
    left: Option<f64>,
    /// The group just clicked: its panel stays shut until the pointer moves on.
    quiet: Option<Group>,
    /// Opened by a click or the keyboard, so it waits for a choice.
    held: bool,
    last: [Option<Page>; 3],
    /// The picture of the save on Home, on its way into the menu.
    pub(super) card: Option<(TextureHandle, Rect)>,
    flight: Option<(TextureHandle, Rect, f64)>,
    document: u64,
}

fn photo(ctx: &egui::Context, which: Photo) -> Option<TextureHandle> {
    let city = || catalog::texture(ctx, "studio-vice-city-night", SCREENSHOT);
    match which {
        Photo::City => city(),
        Photo::Lucia => studio_ui::character_photo(ctx, false),
        Photo::Jason => studio_ui::character_photo(ctx, true),
        Photo::Car(id) => catalog::vehicle_texture(ctx, id).or_else(city),
        Photo::Page(name) => studio_ui::page_art(ctx, name).or_else(city),
        Photo::Mission(code) => {
            let id = Id::new(("menu-art", code));
            if let Some(found) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
                return found.or_else(city);
            }
            let art = catalog::stills::mission(code).and_then(|b| catalog::local_art(ctx, code, &b));
            ctx.data_mut(|d| d.insert_temp(id, art.clone()));
            art.or_else(city)
        }
    }
}

impl Studio {
    /// The new menu needs room for its panel; small windows keep the older sidebar.
    pub(super) fn menu_fits(&self, ctx: &egui::Context) -> bool {
        ctx.screen_rect().width() >= 900. && ctx.screen_rect().height() >= 540.
    }

    fn entries(&mut self, group: Group) -> Vec<Entry> {
        let entry = |name, line: &str, photo, go| Entry { name, line: line.into(), photo, go };
        match group {
            Saves => {
                let mut list = vec![entry("Open a save", "Pick a file or a ZIP", Photo::City, Go::Open)];
                if self.source.as_ref().is_some_and(|s| s.package.slots.len() > 1) && self.draft.is_some() {
                    list.push(entry("Other slots", "Every slot in this file", Photo::Lucia, Go::Slots));
                }
                if self.draft.is_some() {
                    list.push(entry("Home", "Close this save and see them all", Photo::Jason, Go::Home));
                } else {
                    list.push(entry("Quick guide", "Three steps to a first edit", Photo::Jason, Go::Guide));
                }
                list
            }
            Characters => vec![
                entry("Overview", "Lucia, Jason and their cash", Photo::Jason, Go::Page(Page::Overview)),
                entry("Appearance", "Hair, looks and tattoos", Photo::Lucia, Go::Page(Page::Appearance)),
                entry("Wardrobe", "Outfits and closet", Photo::Mission("MTL_DRIVE"), Go::Page(Page::Wardrobe)),
                entry("Character", "Strength, weight and bars", Photo::Mission("MTL_PAIN"), Go::Page(Page::Character)),
                entry("Pockets", "What they carry", Photo::Page("Pockets"), Go::Page(Page::Pockets)),
            ],
            Garage => {
                use crate::garage::Tool;
                let worn = self.draft.as_ref().map_or(0, |d| self.garage.needs_repair(&d.save));
                let mut list = vec![
                    entry("Paint", "Color, finish and glass", Photo::Car("4dc079d7"), Go::Garage(Tool::Paint)),
                    entry("Parts", "Body, wheels and lights", Photo::Car("23ca25f2"), Go::Garage(Tool::Parts)),
                    entry("Performance", "Engine, turbo and nitrous", Photo::Car("c1e908d2"), Go::Garage(Tool::Performance)),
                    entry("Condition", "Repair, wash and plates", Photo::Car("39da2754"), Go::Garage(Tool::Condition)),
                ];
                if worn > 0 {
                    list[3].line = if worn == 1 { "1 car needs repair".into() } else { format!("{worn} cars need repair") };
                }
                list
            }
            Weapons => vec![
                entry("Loadout", "Guns, parts and finishes", Photo::Mission("FT_AMUCO"), Go::Weapons(0)),
                entry("Ammunition", "Rounds for every gun", Photo::Jason, Go::Weapons(1)),
                entry("Throwables", "Grenades and more", Photo::Lucia, Go::Weapons(2)),
            ],
            World => vec![
                entry("Story", "Missions and side activities", Photo::Page("Completion"), Go::Story("story")),
                entry("Contacts", "Who is on which phone", Photo::Jason, Go::Story("contact")),
                entry("Homes", "Safehouses and garages", Photo::Mission("BIL_HOUSE"), Go::Story("home")),
                entry("Time & map", "Clock, health and fog", Photo::Page("World"), Go::Page(Page::World)),
                entry("Stats", "Who did what", Photo::Page("Stats"), Go::Page(Page::Stats)),
            ],
            Catalogue => vec![
                entry("Vehicles", "Cars, bikes and boats", Photo::Car("7b8ab45f"), Go::Items("Vehicles")),
                entry("Clothing", "With pictures", Photo::Lucia, Go::Items("Clothing")),
                entry("Weapons", "Names and builds", Photo::Mission("FT_AMUCO"), Go::Items("Weapons")),
                entry("Hair", "Styles and colors", Photo::Jason, Go::Items("Hair")),
            ],
            Transfer => {
                let mut list = vec![
                    entry("PS5 transfer", "Download, edit, send back", Photo::City, Go::Page(Page::Transfer)),
                    entry("Xbox transfer", "Download, edit, send back", Photo::Mission("FT_KMODSHP"), Go::Page(Page::XboxBackups)),
                ];
                if self.draft.is_some() {
                    list.push(entry("Save data", "Look inside the file", Photo::Jason, Go::Page(Page::SaveData)));
                }
                list
            }
            Settings => vec![
                entry("Settings", "Updates, motion and privacy", Photo::City, Go::Page(Page::Settings)),
                entry("Quick guide", "Three steps to a first edit", Photo::Lucia, Go::Guide),
                entry("Credits", BUILD_LABEL, Photo::Jason, Go::Credits),
            ],
        }
    }

    fn menu_go(&mut self, go: Go) {
        match go {
            Go::Page(page) => self.go_to(page),
            Go::Garage(tool) => {
                self.go_to(Page::Garage);
                if self.page == Page::Garage && self.pending().is_none() {
                    self.garage.open_tool(tool);
                }
            }
            Go::Weapons(view) => {
                self.go_to(Page::Armory);
                if self.page == Page::Armory && self.pending().is_none() {
                    self.armory.open_view(view);
                }
            }
            Go::Items(category) => {
                self.go_to(Page::Catalogue);
                if self.page == Page::Catalogue {
                    self.category = category.into();
                    self.query.clear();
                }
            }
            Go::Story(section) => {
                self.go_to(Page::Completion);
                if self.page == Page::Completion {
                    self.completion.find_category(section);
                }
            }
            Go::Open => self.open_dialog(),
            Go::Slots => self.request(Action::SelectSlot),
            Go::Home => self.request(Action::Home),
            Go::Guide => self.guide_open = true,
            Go::Credits => self.credits = true,
        }
    }

    /// Where a click on the group itself leads: the page used last, or its main one.
    fn menu_main(&mut self, group: Group) -> Option<Go> {
        Some(match group {
            Saves if self.draft.is_some() => return None,
            Saves => Go::Page(Page::Overview),
            Characters => Go::Page(self.menu.last[0].unwrap_or(Page::Overview)),
            Garage => Go::Page(Page::Garage),
            Weapons => Go::Page(Page::Armory),
            World => Go::Page(self.menu.last[1].unwrap_or(Page::Completion)),
            Catalogue => Go::Page(Page::Catalogue),
            Transfer => Go::Page(self.menu.last[2].filter(|p| *p != Page::SaveData || self.draft.is_some()).unwrap_or(Page::Transfer)),
            Settings => Go::Page(Page::Settings),
        })
    }

    pub(super) fn side_menu(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("menu-space").exact_width(SPACE).resizable(false).show_separator_line(false)
            .frame(Frame::NONE.fill(crate::ocean::NIGHT)).show(ctx, |_| {});
        let screen = ctx.screen_rect();
        let bottom = screen.bottom() - if crate::privacy::enabled() { 24. } else { 4. };
        let rail = Rect::from_min_max(pos2(14., TOP + 12.), pos2(14. + RAIL_WIDTH, bottom - 8.));
        let panel = Rect::from_min_size(rail.right_top() + vec2(9., 0.), vec2(PANEL_WIDTH, rail.height()));
        let now = ctx.input(|i| i.time);
        let loaded = self.draft.is_some();
        let current = Group::of(self.page, loaded);
        match current {
            Characters => self.menu.last[0] = Some(self.page),
            World => self.menu.last[1] = Some(self.page),
            Transfer => self.menu.last[2] = Some(self.page),
            _ => {}
        }
        // A save was opened from Home: its picture travels into the menu.
        if self.menu.document != self.document_view {
            self.menu.document = self.document_view;
            self.menu.last = Default::default();
            self.menu.flight = self.menu.card.take().filter(|_| !studio_ui::still(ctx)).map(|(t, r)| (t, r, now));
        }

        let edit: Vec<Group> = Group::EDIT.into_iter().filter(|g| loaded || *g == Saves).collect();
        let step = ((rail.height() - 26.) / 8.).clamp(46., 80.);
        let tile = vec2(RAIL_WIDTH - 16., step - 7.);
        let mut places: Vec<(Group, Rect)> = edit.iter().enumerate()
            .map(|(n, g)| (*g, Rect::from_min_size(rail.min + vec2(8., 8. + n as f32 * step), tile))).collect();
        places.extend(Group::TOOLS.iter().rev().enumerate()
            .map(|(n, g)| (*g, Rect::from_min_size(pos2(rail.left() + 8., rail.bottom() - 8. - tile.y - n as f32 * step), tile))));

        let blocked = self.confirm.is_some() || self.error.is_some() || self.picking || self.imports.is_some()
            || self.detail.is_some() || self.command_open || self.guide_open || self.credits;
        let mut clicked = None;
        let mut focused = None;
        Area::new("side-menu".into()).order(Order::Middle).fixed_pos(rail.min).constrain(false).show(ctx, |ui| {
            let (_, _) = ui.allocate_exact_size(rail.size(), Sense::hover());
            let p = ui.painter().with_clip_rect(rail.expand(24.));
            p.add(egui::epaint::Shadow { offset: [0, 12], blur: 30, spread: 0, color: C::from_black_alpha(130) }.as_shape(rail, 20));
            p.rect(rail, 20, C::from_rgb(12, 19, 34), Stroke::new(1., C::from_rgb(51, 66, 90)), StrokeKind::Inside);
            let on = self.menu.open.unwrap_or(current);
            if let Some((_, r)) = places.iter().find(|(g, _)| *g == on) {
                let y = studio_ui::glide(ctx, Id::new("menu-mark"), r.top() - rail.top(), 0.3);
                let spot = Rect::from_min_size(pos2(r.left(), rail.top() + y), r.size());
                p.rect(spot, 14, studio_ui::SKY.gamma_multiply(0.14), Stroke::new(1., studio_ui::SKY.gamma_multiply(0.55)), StrokeKind::Inside);
                p.add(studio_ui::gradient_box(Rect::from_min_size(spot.left_top() + vec2(0., spot.height() * 0.26), vec2(3., spot.height() * 0.48)), 1.5));
            }
            for (n, (group, r)) in places.iter().enumerate() {
                let (name, glyph) = group.look();
                let response = ui.interact(*r, Id::new(("menu", name)), if blocked { Sense::hover() } else { Sense::click() });
                response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, *group == current, name));
                let lit = studio_ui::glow(ctx, response.id, response.hovered() || response.has_focus() || on == *group);
                // The editors drop in one after another when a save opens.
                let drop = if Group::EDIT[1..].contains(group) {
                    let age = studio_ui::since_change(ctx, Id::new(("menu-drop", n)), self.document_view, 0.45 + 0.09 * n as f32);
                    ((age - 0.12 * n as f32 * 0.4) / (1. - 0.12 * n as f32 * 0.4)).clamp(0., 1.)
                } else { 1. };
                let mut p = p.clone();
                p.multiply_opacity(drop);
                let r = r.translate(vec2(0., -26. * (1. - drop)));
                let color = C::from_rgb(208, 216, 232).lerp_to_gamma(WHITE, lit);
                let mission = (*group == Saves && loaded).then(|| self.open_mission_photo(ctx)).flatten();
                if let Some(tex) = &mission {
                    let inner = r.shrink(2.);
                    studio_ui::tile_photo(&p, inner, 12., tex, studio_ui::cover_uv(inner.size(), tex, pos2(0.5, 0.35), 1. + 0.06 * lit), |_| 1.);
                    studio_ui::shade_card(&p, inner.expand(0.4), 12., 0.62, 235);
                    p.rect_stroke(inner, 12, Stroke::new(1.2, PINK.gamma_multiply(0.65)), StrokeKind::Inside);
                    p.text(inner.center_bottom() - vec2(0., 5.), Align2::CENTER_BOTTOM, name, display(12.), WHITE);
                } else {
                    let tall = r.height() > 52.;
                    studio_ui::icon_sized(&p, r.center() - vec2(0., if tall { 10. } else { 8. }), glyph, color, if tall { 1.45 } else { 1.15 });
                    p.text(r.center() + vec2(0., if tall { 17. } else { 13. }), Align2::CENTER_CENTER, name, display(12.), color);
                }
                if *group == Transfer && self.transfer.console_ready() {
                    let c = r.right_top() + vec2(-15., 13.);
                    let beat = if studio_ui::still(ctx) { 1. } else { 0.72 + 0.28 * (now * 2.4).sin() as f32 };
                    p.circle_filled(c, 7.5, C::from_rgb(125, 240, 178).gamma_multiply(0.16 * beat));
                    p.circle_filled(c, 3.6, C::from_rgb(125, 240, 178).gamma_multiply(beat));
                }
                if response.has_focus() {
                    p.rect_stroke(r, 14, Stroke::new(1.5, WHITE), StrokeKind::Inside);
                    if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
                        focused = Some(*group);
                    }
                }
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(*group);
                }
            }
        });

        // Which panel should be open.
        let pointer = ctx.pointer_hover_pos();
        let over = pointer.and_then(|at| places.iter().find(|(_, r)| r.expand2(vec2(8., 3.5)).contains(at)).map(|(g, _)| *g));
        let inside = pointer.is_some_and(|at| rail.contains(at) || (self.menu.open.is_some() && panel.expand2(vec2(12., 8.)).contains(at)));
        if !inside || (over.is_some() && over != self.menu.quiet) {
            self.menu.quiet = None;
        }
        if let Some(group) = clicked {
            let main = self.menu_main(group);
            let here = group == current && group != Saves;
            // A second click, or a group without a page of its own, holds the panel open.
            if main.is_none() || here {
                if self.menu.open == Some(group) && self.menu.held {
                    self.menu.open = None;
                    self.menu.quiet = Some(group);
                } else {
                    self.menu.show(group, now);
                    self.menu.held = true;
                }
            } else if let Some(go) = main {
                self.menu.shut();
                self.menu.quiet = Some(group);
                self.menu_go(go);
            }
        } else if blocked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.menu.open = None;
        } else if let Some(group) = focused {
            self.menu.show(group, now);
            self.menu.held = true;
        } else if self.menu.quiet.is_none() && !ctx.input(|i| i.pointer.any_down()) {
            match over {
                Some(group) if self.menu.open != Some(group) => {
                    // On the way to the panel the pointer may cross other groups.
                    let slope = ctx.input(|i| i.pointer.velocity());
                    let wait = if self.menu.open.is_none() { 0.11 } else if slope.x > slope.y.abs() * 0.35 && slope.x > 40. { 0.3 } else { 0.05 };
                    let since = match self.menu.wants { Some((g, t)) if g == group => t, _ => now };
                    self.menu.wants = Some((group, since));
                    if now - since >= wait {
                        self.menu.show(group, now);
                    } else {
                        ctx.request_repaint();
                    }
                }
                _ => self.menu.wants = None,
            }
            if self.menu.open.is_some() && !inside && !self.menu.held {
                let since = *self.menu.left.get_or_insert(now);
                if now - since > 0.18 { self.menu.open = None } else { ctx.request_repaint() }
            } else {
                self.menu.left = None;
            }
        }
        if self.menu.held && !inside && ctx.input(|i| i.pointer.any_pressed()) {
            self.menu.open = None;
        }
        if self.menu.open.is_none() {
            self.menu.held = false;
        }
        #[cfg(feature = "ui-capture")]
        if let Some(n) = std::env::var("VICE_CAPTURE_MENU").ok().and_then(|v| v.parse::<usize>().ok()) {
            self.menu.show(places[n % places.len()].0, now);
            self.menu.item = std::env::var("VICE_CAPTURE_MENU_ITEM").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
        if let Some(go) = self.menu_panel(ctx, panel) {
            self.menu.shut();
            self.menu_go(go);
        }
        self.fly_save(ctx, places[0].1, now);
    }

    fn menu_panel(&mut self, ctx: &egui::Context, area: Rect) -> Option<Go> {
        let open = self.menu.open.is_some();
        let t = if studio_ui::still(ctx) { f32::from(open) } else { ctx.animate_bool_with_time(Id::new("menu-panel-open"), open, if open { 0.34 } else { 0.2 }) };
        if t <= 0. {
            self.menu.shown = None;
            return None;
        }
        let t = if open { studio_ui::ease_out(t) } else { t * t };
        let group = self.menu.shown?;
        let entries = self.entries(group);
        let item = self.menu.item.min(entries.len() - 1);
        // The page behind steps back.
        let shade = ctx.layer_painter(egui::LayerId::new(Order::Background, Id::new("menu-shade")));
        let page = Rect::from_min_max(pos2(0., TOP), ctx.screen_rect().max);
        let mut mesh = egui::Mesh::default();
        for (x, a) in [(page.left(), 215.), (area.right(), 200.), (page.right(), 70.)] {
            for y in [page.top(), page.bottom()] {
                mesh.colored_vertex(pos2(x, y), C::from_black_alpha((a * t) as u8));
            }
        }
        for k in [0, 2] {
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
        shade.add(mesh);

        let mut go = None;
        Area::new("side-menu-panel".into()).order(Order::Middle).fixed_pos(area.min).constrain(false).show(ctx, |ui| {
            ui.allocate_exact_size(area.size(), Sense::hover());
            let slide = vec2(-24. * (1. - t), 0.);
            let body = area.translate(slide);
            let seen = Rect::from_min_size(area.min, vec2(area.width() * t, area.height()));
            ui.set_clip_rect(seen.expand(1.));
            let p = ui.painter().clone();
            p.rect_filled(body, 20, C::from_rgb(11, 16, 28));
            if !studio_ui::focus_mode(ctx) {
                let tex = photo(ctx, entries[item].photo);
                let key = Id::new("menu-photo");
                // Each picture settles from slightly too close.
                let zoom = 1.14 - 0.14 * studio_ui::since_change(ctx, key.with("zoom"), (group as u8, item), 1.4);
                studio_ui::crossfade(&p, key, tex.as_ref(), |p, tex| {
                    studio_ui::tile_photo(p, body, 20., tex, studio_ui::cover_uv(body.size(), tex, pos2(0.55, 0.45), zoom), |x| 0.17 + 0.62 * x * x);
                });
                studio_ui::shade_card(&p, body, 20., 0.45, 190);
            }
            p.rect_stroke(body, 20, Stroke::new(1., C::from_rgb(51, 66, 90)), StrokeKind::Inside);
            p.text(body.min + vec2(28., 26.), Align2::LEFT_TOP, group.look().0, display(14.), ICE);
            let gap = ((body.height() - 78.) / entries.len() as f32).min(96.);
            let big = (gap * 0.36).clamp(23., 32.);
            for (n, e) in entries.iter().enumerate() {
                let r = Rect::from_min_size(body.min + vec2(14., 60. + n as f32 * gap), vec2(body.width() - 28., gap - 4.));
                let response = ui.interact(r, Id::new(("menu-item", e.name)), if open { Sense::click() } else { Sense::hover() });
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, e.name));
                if response.hovered() || response.has_focus() {
                    self.menu.item = n;
                }
                let lit = studio_ui::glow(ctx, response.id.with(group as u8), item == n);
                let arrive = studio_ui::since_change(ctx, Id::new(("menu-line", n)), (group as u8, open), 0.28 + 0.06 * n as f32);
                let mut p = p.clone();
                p.multiply_opacity(arrive.max(0.02));
                let at = r.min + vec2(14. + 9. * lit - 20. * (1. - arrive), 6.);
                let text = p.layout_no_wrap(e.name.into(), display(big), WHITE);
                p.galley_with_override_text_color(at + vec2(0., 1.5), text.clone(), C::from_black_alpha(150));
                let below = at.y + text.size().y;
                if lit > 0. {
                    let mut hot = text.clone();
                    let width = hot.size().x.max(1.);
                    for row in &mut std::sync::Arc::make_mut(&mut hot).rows {
                        for v in &mut row.visuals.mesh.vertices {
                            v.color = WHITE.lerp_to_gamma(studio_ui::SKY.lerp_to_gamma(PINK, (v.pos.x / width).clamp(0., 1.)), lit);
                        }
                    }
                    p.galley(at, hot, WHITE);
                } else {
                    p.galley(at, text, WHITE);
                }
                p.text(pos2(at.x + 1., below + 1.), Align2::LEFT_TOP, &e.line, FontId::proportional(14.), MUTED.gamma_multiply(0.75 + 0.25 * lit));
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(e.go);
                }
            }
        });
        go
    }

    /// The game's picture for the open save's mission.
    fn open_mission_photo(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let (src, draft) = self.source.as_ref().zip(self.draft.as_ref())?;
        let title = src.package.slots[draft.slot].mission.clone();
        title.and_then(|t| studio_ui::mission_art(ctx, &t)).or_else(|| studio_ui::character_photo(ctx, false))
    }

    fn fly_save(&mut self, ctx: &egui::Context, to: Rect, now: f64) {
        let Some((tex, from, start)) = &self.menu.flight else { return };
        let t = ((now - start) / 0.62) as f32;
        if t >= 1. {
            self.menu.flight = None;
            return;
        }
        // Slow, fast, slow, like the other things that move on screen.
        let t = if t < 0.5 { 8. * t.powi(4) } else { 1. - (-2. * t + 2.).powi(4) / 2. };
        let to = to.shrink(2.);
        let r = Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t));
        let p = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("menu-flight")));
        studio_ui::tile_photo(&p, r, 13., tex, studio_ui::cover_uv(r.size(), tex, pos2(0.5, 0.5 - 0.15 * t), 1.), |_| 1.);
        ctx.request_repaint();
    }

    /// Name, status and the save buttons in one line across the top.
    pub(super) fn top_strip(&mut self, ctx: &egui::Context) {
        use crate::ocean::NIGHT;
        let wide = ctx.screen_rect().width();
        let zipped = self.source.as_ref().is_some_and(|s| s.package.is_zip());
        let one_line = self.draft.is_none() || wide >= if zipped { 1480. } else { 1090. };
        egui::TopBottomPanel::top("menu-top").exact_height(TOP).show_separator_line(false)
            .frame(Frame::NONE.fill(NIGHT).inner_margin(Margin::symmetric(18, 0)))
            .show(ctx, |ui| {
                let line = ui.max_rect().expand2(vec2(18., 0.));
                ui.painter().hline(line.x_range(), line.bottom(), Stroke::new(1., C::from_rgb(29, 39, 57)));
                ui.horizontal_centered(|ui| {
                    let (logo, home) = ui.allocate_exact_size(vec2(if wide >= 1160. { 160. } else { 128. }, 42.), Sense::click());
                    self.wordmark(ui, logo);
                    if home.on_hover_text(if self.draft.is_some() { "Back to overview" } else { "Home" }).clicked() {
                        self.go_to(Page::Overview);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        if ui.button("Search").on_hover_text("Find tools   Ctrl K").clicked() {
                            self.open_commands();
                        }
                        self.view_menu(ui, false);
                        if self.draft.is_some() || self.page != Page::Overview {
                            if ui.button("Open save…").clicked() {
                                self.open_dialog();
                            }
                            if self.source.as_ref().is_some_and(|s| s.package.slots.len() > 1) && ui.button("Choose slot…").clicked() {
                                self.request(Action::SelectSlot);
                            }
                        }
                        if one_line && self.draft.is_some() {
                            self.export_buttons(ui);
                            self.changes_chip(ui);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.save_name(ui));
                    });
                });
            });
        if !one_line {
            egui::TopBottomPanel::top("menu-save").show_separator_line(false)
                .frame(Frame::NONE.fill(NIGHT).inner_margin(Margin { left: SPACE as i8, right: 18, top: 6, bottom: 4 }))
                .show(ctx, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 7.;
                        self.export_buttons(ui);
                        self.changes_chip(ui);
                    });
                });
        }
    }

    fn save_name(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.);
        let width = ui.available_width();
        if width < 90. {
            return;
        }
        let Some((src, draft)) = self.source.as_ref().zip(self.draft.as_ref()) else {
            let title = if self.page == Page::Overview { "Your saves" } else { self.page.name() };
            ui.label(RichText::new(title).font(display(16.)).color(WHITE));
            if self.page == Page::Overview && width > 340. {
                ui.add_space(8.);
                if ui.link("Getting started").clicked() {
                    self.guide_open = true;
                }
                if ui.link("Credits").clicked() {
                    self.credits = true;
                }
                ui.label(RichText::new(BUILD_LABEL).font(FontId::monospace(11.)).color(MUTED)).on_hover_text("VIce Studio by Loomirr");
            }
            return;
        };
        let slot = &src.package.slots[draft.slot];
        let title = slot.mission.clone().unwrap_or_else(|| if src.sample { "Practice save".into() } else { "Story save".into() });
        ui.allocate_ui_with_layout(vec2(width.min(420.), 40.), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.add_space(1.);
            ui.add(egui::Label::new(RichText::new(&title).font(display(15.)).color(WHITE)).truncate()).on_hover_text(&title);
            self.status_label(ui);
        });
    }

    /// How many edits this save has, and a list to look through or step back in.
    fn changes_chip(&mut self, ui: &mut egui::Ui) {
        let Some(draft) = &self.draft else { return };
        let count = draft.count();
        if count == 0 {
            return;
        }
        let ctx = ui.ctx().clone();
        let since = studio_ui::since_change(&ctx, Id::new("changes-bump"), count, 0.5);
        let text = if count == 1 { "1 change".to_owned() } else { format!("{count} changes") };
        let fill = C::from_rgb(24, 36, 56).lerp_to_gamma(studio_ui::SKY.gamma_multiply(0.55), 1. - since);
        let chip = ui.add(egui::Button::new(RichText::new(text).font(display(13.5)).color(ICE)).fill(fill).stroke(Stroke::new(1., ICE.gamma_multiply(0.45))).corner_radius(14));
        let popup = Id::new("changes-list");
        if chip.on_hover_text("See your edits").clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_CAPTURE_CHANGES").is_ok() {
            ui.memory_mut(|m| m.open_popup(popup));
        }
        if !ui.memory(|m| m.is_popup_open(popup)) {
            return;
        }
        let steps: Vec<_> = draft.steps().map(|(place, what)| (place, what.to_owned())).collect();
        let hidden = count - steps.len();
        let right = ctx.screen_rect().right() - 18.;
        let top = ui.max_rect().bottom() + 6.;
        let mut keep = None;
        let mut all = false;
        let list = Area::new(popup).order(Order::Foreground).pivot(Align2::RIGHT_TOP).fixed_pos(pos2(right, top)).show(&ctx, |ui| {
            Frame::NONE.fill(C::from_rgb(13, 20, 34)).stroke(Stroke::new(1., C::from_rgb(51, 66, 90))).corner_radius(16).inner_margin(16)
                .shadow(egui::epaint::Shadow { offset: [0, 14], blur: 36, spread: 0, color: C::from_black_alpha(170) }).show(ui, |ui| {
                ui.set_width(372.);
                ui.label(RichText::new("Your changes").font(display(19.)).color(WHITE));
                ui.add_space(4.);
                if hidden > 0 {
                    ui.label(RichText::new(format!("{hidden} earlier {} too old to step back to", if hidden == 1 { "change is" } else { "changes are" })).size(12.5).color(MUTED));
                }
                for (n, (place, what)) in steps.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::hover());
                    ui.painter().rect_filled(r, 11, C::from_rgb(23, 34, 58));
                    let page = Page::ALL.into_iter().find(|p| p.name() == *place);
                    studio_ui::icon_sized(ui.painter(), r.left_center() + vec2(24., 0.), page.map_or(Icon::File, |p| p.icon()), ICE, 1.15);
                    let p = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 108., r.bottom())));
                    let (first, second) = if what.is_empty() { (*place, "") } else { (what.as_str(), *place) };
                    p.text(r.left_center() + vec2(48., if second.is_empty() { 0. } else { -9. }), Align2::LEFT_CENTER, first, display(14.5), WHITE);
                    p.text(r.left_center() + vec2(48., 10.), Align2::LEFT_CENTER, second, FontId::proportional(12.5), MUTED);
                    if n + 1 < steps.len() {
                        let button = Rect::from_center_size(pos2(r.right() - 58., r.center().y), vec2(96., 26.));
                        if ui.put(button, egui::Button::new(RichText::new("Go back here").size(12.5).color(ICE)).frame(false))
                            .on_hover_text("Undo everything after this one").clicked()
                        {
                            keep = Some(n + 1);
                        }
                    } else {
                        ui.painter().text(r.right_center() - vec2(14., 0.), Align2::RIGHT_CENTER, "Latest", FontId::proportional(12.5), MUTED);
                    }
                }
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    if !steps.is_empty() && ui.button("Undo last").clicked() {
                        keep = Some(steps.len() - 1);
                    }
                    if ui.button("Back to the original").on_hover_text("Puts the save back as you opened it. You can undo this too.").clicked() {
                        all = true;
                    }
                });
            });
        });
        let outside = ctx.input(|i| i.pointer.any_click()) && ctx.pointer_interact_pos().is_some_and(|at| !list.response.rect.contains(at) && !ui.max_rect().contains(at));
        if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || keep.is_some() || all {
            ui.memory_mut(|m| m.close_popup());
        }
        if let Some(keep) = keep {
            self.step_back(Some(keep));
        } else if all {
            self.step_back(None);
        }
    }
}

impl Menu {
    fn show(&mut self, group: Group, _now: f64) {
        if self.shown != Some(group) {
            self.item = 0;
        }
        self.open = Some(group);
        self.shown = Some(group);
        self.wants = None;
        self.left = None;
    }
    fn shut(&mut self) {
        self.open = None;
        self.held = false;
        self.wants = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_in_the_menu_and_belongs_to_the_group_that_lists_it() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Studio::new_with_arg(&cc, None);
        app.run_action(Action::Sample(Example::Garage));
        let mut found = Vec::new();
        for group in Group::EDIT.into_iter().chain(Group::TOOLS) {
            let entries = app.entries(group);
            assert!(!entries.is_empty());
            for entry in entries {
                let page = match entry.go {
                    Go::Page(page) => page,
                    Go::Garage(_) => Page::Garage,
                    Go::Weapons(_) => Page::Armory,
                    Go::Items(_) => Page::Catalogue,
                    Go::Story(_) => Page::Completion,
                    _ => continue,
                };
                assert_eq!(Group::of(page, true), group, "{}", entry.name);
                found.push(page);
            }
        }
        assert!(Page::ALL.iter().all(|page| found.contains(page)));
    }
}
