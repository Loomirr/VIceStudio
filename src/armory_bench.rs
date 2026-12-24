//! The full-window gunsmith: the gun on a lit stage with its fitted parts under it, the
//! rack along the bottom and the edits on the right. Edits go through the same controls
//! as the narrow layout.
use super::smith::{Tab, shelf_tile, weapon_art};
use super::*;
use crate::studio_ui::{self as skin, EDGE, ICE, MUTED, PINK, SKY, WHITE, display};
use egui::{Align, Align2, Color32 as C, FontId, Layout, Rect, Sense, Stroke, StrokeKind, UiBuilder, pos2, vec2};

fn class(id: u32) -> &'static str {
    let spec = weapon_catalogue().get(&id).map_or("", |item| item.id.as_str());
    match spec.split('_').nth(1).unwrap_or_default() {
        "pistol" => "Pistol",
        "revolver" => "Revolver",
        "smg" => "SMG",
        "shotgun" => "Shotgun",
        "autorifle" | "tacrifle" => "Rifle",
        "sniper" => "Sniper",
        "heavy" => "Heavy",
        "launched" => "Launcher",
        "melee" => "Melee",
        "thrown" => "Thrown",
        "special" => "Special",
        _ => "Weapon",
    }
}

fn sub(ui: &mut egui::Ui, r: Rect, key: &str) -> egui::Ui {
    let mut inner = ui.new_child(UiBuilder::new().id_salt(key).max_rect(r).layout(Layout::top_down(Align::Min)));
    inner.set_clip_rect(r.expand(3.).intersect(ui.clip_rect()));
    inner
}

/// The room behind the gun: a blue light on the left, a pink one on the right.
pub(in crate::armory) fn room(ui: &egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0, crate::ocean::NIGHT);
    if !skin::focus_mode(ui.ctx()) && let Some(tex) = skin::page_art(ui.ctx(), "Weaponsmith") {
        p.image(tex.id(), r, skin::cover_uv(r.size(), &tex, pos2(0.5, 0.5), 1.), C::from_gray(88));
        skin::fade_down(&p, r, 90, 225);
    }
    skin::haze(&p, r.min + r.size() * vec2(0.10, 0.12), r.size() * vec2(0.52, 0.72), SKY.gamma_multiply(0.13));
    skin::haze(&p, r.min + r.size() * vec2(0.66, 0.78), r.size() * vec2(0.50, 0.66), PINK.gamma_multiply(0.12));
}

/// One fitted part: a sample, where it goes and what it is.
fn part_tile(ui: &mut egui::Ui, part: &loadout::Fitted, on: bool, width: f32) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, 54.), Sense::click());
    let spoken = format!("{}: {}", part.place, part.label);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &spoken));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let lit = skin::glow(ui.ctx(), response.id.with("lit"), on || response.hovered() || response.has_focus());
    if on {
        ui.painter().add(skin::gradient_box(r.expand(1.4), 11.4));
    }
    ui.painter().rect_filled(r, 10, C::from_rgb(18, 25, 40).lerp_to_gamma(skin::ACTIVE, lit * 0.8));
    if !on {
        ui.painter().rect_stroke(r, 10, Stroke::new(1., EDGE.lerp_to_gamma(ICE, lit)), StrokeKind::Inside);
    }
    let chip = Rect::from_center_size(r.left_center() + vec2(27., 0.), vec2(32., 32.));
    // Real materials get a sample; other parts get the first letter of where they go.
    let material = ["Wood", "Polymer", "Rubber"].iter().any(|m| part.label.contains(m));
    loadout::swatch(ui.painter(), chip, part.id, if material { &part.label } else { &part.place });
    // "Magazine Regular 01" under "Magazine" only needs the second half.
    let short = part.label.get(..part.place.len()).filter(|start| start.eq_ignore_ascii_case(&part.place))
        .map_or(part.label.as_str(), |_| part.label[part.place.len()..].trim_start());
    let short = if short.is_empty() { part.label.as_str() } else { short };
    let line = |text: &str, font: FontId, color| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 62.);
        ui.painter().layout_job(job)
    };
    ui.painter().galley(r.min + vec2(52., 9.), line(&part.place, FontId::proportional(12.), MUTED), MUTED);
    ui.painter().galley(r.min + vec2(52., 26.), line(short, display(14.), WHITE), WHITE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(spoken)
}

/// A sideways row without a bar: the wheel moves it, and round arrows show when there's more.
fn row_scroll(ui: &mut egui::Ui, salt: impl std::hash::Hash, contents: impl FnOnce(&mut egui::Ui)) {
    ui.style_mut().always_scroll_the_only_direction = true;
    let area = ui.available_rect_before_wrap();
    let out = egui::ScrollArea::horizontal().id_salt(salt).auto_shrink([false, false])
        .drag_to_scroll(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, contents);
    let far = (out.content_size.x - out.inner_rect.width()).max(0.);
    let pull = out.id.with("pull");
    let mut left: f32 = ui.ctx().data(|d| d.get_temp(pull)).unwrap_or_default();
    let height = out.content_size.y.min(area.height());
    for (right, more) in [(false, out.state.offset.x > 2.), (true, out.state.offset.x < far - 2.)] {
        if !more {
            continue;
        }
        let x = if right { area.right() - 17. } else { area.left() + 17. };
        let edge = Rect::from_min_max(pos2(if right { area.right() - 46. } else { area.left() - 3. }, area.top() - 3.), pos2(if right { area.right() + 3. } else { area.left() + 46. }, area.top() + height + 3.));
        let night = crate::ocean::NIGHT.gamma_multiply(0.94);
        let (a, b) = if right { (C::TRANSPARENT, night) } else { (night, C::TRANSPARENT) };
        let mut shade = egui::Mesh::default();
        for (at, color) in [(edge.left_top(), a), (edge.right_top(), b), (edge.right_bottom(), b), (edge.left_bottom(), a)] {
            shade.colored_vertex(at, color);
        }
        shade.add_triangle(0, 1, 2);
        shade.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(shade));
        let knob = Rect::from_center_size(pos2(x, area.top() + height * 0.5), vec2(28., 28.));
        let hit = ui.interact(knob, pull.with(right), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if right { "Scroll right" } else { "Scroll left" }));
        let lit = skin::glow(ui.ctx(), hit.id, hit.hovered() || hit.has_focus());
        ui.painter().circle(knob.center(), 14., C::from_rgb(28, 38, 58).lerp_to_gamma(skin::ACTIVE, lit), Stroke::new(1., EDGE.lerp_to_gamma(ICE, lit)));
        let d = if right { 1. } else { -1. };
        ui.painter().add(egui::Shape::line([vec2(-2.5, -5.), vec2(2.5, 0.), vec2(-2.5, 5.)].map(|v| knob.center() + vec2(v.x * d, v.y)).to_vec(), Stroke::new(1.8, WHITE)));
        if hit.clicked() {
            left = d * area.width() * 0.75;
        }
    }
    if left.abs() > 0.5 {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let step = if skin::still(ui.ctx()) { left } else { left * (1. - (-dt * 12.).exp()) };
        let mut state = out.state;
        state.offset.x = (state.offset.x + step).clamp(0., far);
        state.store(ui.ctx(), out.id);
        left -= step;
        ui.ctx().request_repaint();
    } else {
        left = 0.;
    }
    ui.ctx().data_mut(|d| d.insert_temp(pull, left));
}

fn tag(ui: &mut egui::Ui, text: &str, color: C) {
    egui::Frame::new().fill(color.gamma_multiply(0.14)).stroke(Stroke::new(1., color.gamma_multiply(0.45)))
        .corner_radius(11).inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| ui.label(egui::RichText::new(text).size(12.5).color(color)));
}

impl WeaponPicker {
    fn choose(&mut self, key: u64) {
        if self.selected != Some(key) {
            self.selected = Some(key);
            self.spares = Default::default();
            self.components = Default::default();
        }
    }

    pub(in crate::armory) fn bench(&mut self, ui: &mut egui::Ui, area: Rect, view: &Armory, pending: bool) -> Option<Action> {
        let instances = match &view.instances {
            Ok(list) => list,
            Err(e) => {
                sub(ui, area.shrink(24.), "bench-error").label(format!("Weapon loadout unavailable. {e}"));
                return None;
            }
        };
        let editing = self.has_pending();
        let margin = (area.width() * 0.024).clamp(14., 40.);
        let side = (area.width() * 0.31).clamp(350., 520.);
        let panel = Rect::from_min_max(pos2(area.right() - margin - side, area.top() + 4.), area.max - vec2(margin, 16.));
        let rack = if area.height() < 560. { 128. } else { 160. };
        let left = Rect::from_min_max(area.min, pos2(panel.left(), area.bottom()));
        let dock = Rect::from_min_max(pos2(left.left() + margin, left.bottom() - rack), left.max - vec2(18., 10.));
        let stage = Rect::from_min_max(pos2(left.left() + margin, left.top()), pos2(left.right() - 18., dock.top() - 8.));

        let mut shelf = sub(ui, dock, "bench-rack");
        self.filters(&mut shelf, instances.len(), editing, true);
        let options = self.options(view, instances);
        if options.is_empty() {
            shelf.add_space(18.);
            shelf.label(egui::RichText::new(if self.query.trim().is_empty() { "No weapons here yet." } else { "No matching weapons." }).color(MUTED));
        } else {
            if !options.iter().any(|(id, _)| Some(*id) == self.selected) {
                self.choose(options[0].0);
            }
            shelf.add_space(4.);
            self.rack(&mut shelf, instances, &options, !pending && !editing);
        }

        ui.painter().add(egui::epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color: C::from_black_alpha(110) }.as_shape(panel, 14));
        ui.painter().rect(panel, 14, C::from_rgba_unmultiplied(15, 21, 35, 244), Stroke::new(1., EDGE), StrokeKind::Inside);
        ui.painter().add(skin::gradient_box(Rect::from_min_size(panel.min + vec2(18., 0.), vec2(panel.width() - 36., 2.5)), 1.2));
        let mut inspector = sub(ui, panel.shrink2(vec2(18., 16.)), "bench-inspector");
        if self.confirm_create.is_some() {
            let action = self.confirm_new(&mut inspector, view, pending);
            if let Some((_, label)) = options.iter().find(|(key, _)| Some(*key) == self.selected) {
                self.stage(ui, stage, view, instances, label, true);
            }
            return action;
        }
        let selected = self.selected.filter(|_| !options.is_empty());
        let label = selected.and_then(|s| options.iter().find(|(key, _)| *key == s)).map(|(_, label)| label.as_str());
        let (Some(selected), Some(label)) = (selected, label) else {
            skin::empty(&mut inspector, skin::Icon::Target, "Nothing selected", "Add a weapon or clear the search.");
            return None;
        };
        self.stage(ui, stage, view, instances, label, pending || editing);
        if self.add_mode {
            let id = u32::try_from(selected).ok()?;
            let action = skin::vice_scroll(&mut inspector, egui::ScrollArea::vertical().id_salt(("bench-add", id)).auto_shrink([false, false]), |ui| {
                ui.set_width(ui.available_width() - 6.);
                ui.label(egui::RichText::new("Build it").font(display(19.)).color(WHITE));
                ui.label(egui::RichText::new("Choose the starting parts, then add it to the draft.").color(MUTED));
                ui.add_space(6.);
                if !view.discovered.contains(&id) {
                    ui.colored_label(PINK, "Experimental story weapon. Check vehicle trunk storage after loading.");
                }
                self.assembly_picker.show(ui, view, id, pending).or_else(|| native_builds::choose(ui, id, pending))
            }).inner;
            return self.review(view, action?);
        }
        let weapon = instances.iter().find(|w| w.guid == selected)?;
        self.appearance.parts_on_stage(true);
        self.smith_tabs(&mut inspector, pending || editing, false);
        inspector.add_space(8.);
        let height = inspector.available_height();
        self.smith_body(&mut inspector, view, weapon, pending, height)
    }

    fn rack(&mut self, ui: &mut egui::Ui, instances: &[WeaponInstance], options: &[(u64, String)], enabled: bool) {
        let size = vec2(152., (ui.available_height() - 10.).clamp(70., 104.));
        let shown = self.selected;
        let moved = ui.ctx().data(|d| d.get_temp::<Option<u64>>(egui::Id::new("rack-at"))).flatten() != shown;
        row_scroll(ui, ("bench-rack", self.add_mode), |ui| {
            ui.add_enabled_ui(enabled, |ui| ui.horizontal(|ui| {
                ui.add_space(2.);
                for (key, label) in options {
                    let owned = instances.iter().find(|w| w.guid == *key).filter(|_| !self.add_mode);
                    let id = owned.map(|w| w.id).or_else(|| u32::try_from(*key).ok()).unwrap_or_default();
                    let on = self.selected == Some(*key);
                    let tile = shelf_tile(ui, id, owned.is_some_and(|w| w.equipped), label, on, size);
                    if on && moved {
                        ui.scroll_to_rect(tile.rect.expand2(vec2(50., 0.)), None);
                    }
                    if tile.on_hover_text(label).clicked() {
                        self.choose(*key);
                    }
                }
            }));
        });
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("rack-at"), shown));
    }

    fn stage(&mut self, ui: &mut egui::Ui, r: Rect, view: &Armory, instances: &[WeaponInstance], label: &str, locked: bool) {
        let Some(key) = self.selected else { return };
        let weapon = instances.iter().find(|w| w.guid == key).filter(|_| !self.add_mode);
        let id = weapon.map(|w| w.id).or_else(|| u32::try_from(key).ok()).unwrap_or_default();
        let ctx = ui.ctx().clone();
        let arrive = skin::since_change(&ctx, egui::Id::new("bench-gun"), key, 0.42);
        let parts = weapon.map(|w| self.appearance.sheet(w, view)).unwrap_or_default();
        let sheet = if parts.is_empty() { 0. } else { 64. };
        // A short window puts the tags beside the name to leave room for the gun.
        let short = r.height() < 350.;
        let title = if short { 36. } else { (r.width() * 0.085).clamp(34., 66.) };

        // The gun first, so the lettering stays on top of long barrels.
        let gun = Rect::from_min_max(r.min + vec2(0., title * 1.25 + if short { 0. } else { 22. }), pos2(r.right(), r.bottom() - sheet - 14.));
        let p = ui.painter_at(r.expand2(vec2(30., 0.)));
        let ghost = class(id).to_uppercase();
        let size = (gun.height() * 0.86).min(gun.width() / ghost.len() as f32 * 1.95).max(20.);
        p.text(gun.center(), Align2::CENTER_CENTER, &ghost, FontId::new(size, egui::FontFamily::Name("poster".into())), ICE.gamma_multiply(0.045));
        let lean = if skin::still(&ctx) { vec2(0., 0.) } else {
            let aim = ctx.pointer_hover_pos().filter(|at| r.contains(*at)).map_or(vec2(0., 0.), |at| (at - r.center()) / r.size() * 14.);
            vec2(skin::glide(&ctx, egui::Id::new("lean-x"), aim.x.round(), 0.35), skin::glide(&ctx, egui::Id::new("lean-y"), aim.y.round(), 0.35))
        };
        let floor = pos2(gun.center().x, gun.bottom() - gun.height() * 0.06);
        skin::haze(&p, gun.center(), gun.size() * vec2(0.52, 0.62), C::from_rgb(110, 160, 230).gamma_multiply(0.13));
        skin::haze(&p, floor, vec2(gun.width() * 0.42, 20.), C::from_black_alpha(190));
        let mut art = p.clone();
        art.multiply_opacity(arrive.max(0.05));
        let place = gun.shrink2(gun.size() * vec2(0.05, 0.06)).translate(lean + vec2(46. * (1. - arrive), 0.));
        let shown = weapon_art(&art, id, place, 2.);
        if shown.is_none() {
            skin::icon(&art, gun.center(), skin::Icon::Target, ICE);
        }

        let mut head = sub(ui, Rect::from_min_max(r.min, pos2(r.right(), gun.top() + 26.)), "bench-head");
        let limit = if short { r.width() * 0.5 } else { r.width() - 8. };
        let wide = head.painter().layout_no_wrap(label.into(), FontId::new(title, egui::FontFamily::Name("ocean".into())), WHITE).size().x;
        let fitted = title * (limit / wide.max(1.)).min(1.);
        let (name, _) = head.allocate_exact_size(vec2(limit, title * 1.22), Sense::hover());
        let mut ink = head.painter().clone();
        ink.multiply_opacity(arrive);
        if short {
            let beside = Rect::from_min_max(pos2(r.left() + (wide * fitted / title).min(limit) + 26., r.top() + 10.), pos2(r.right(), r.top() + title * 1.3));
            head = sub(ui, beside, "bench-tags");
        }
        skin::script_name(&ink, name.min + vec2(4. - 14. * (1. - arrive), 0.), label, fitted);
        head.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            tag(ui, class(id), PINK);
            if let Some(item) = weapon_catalogue().get(&id).filter(|i| !short && !i.category.is_empty() && !i.category.eq_ignore_ascii_case(class(id))) {
                tag(ui, &item.category, MUTED);
            }
            if let Some(weapon) = weapon {
                tag(ui, if weapon.equipped { "Equipped" } else { "Owned" }, ICE);
                if let Some(kit) = loadout::active_kit_caption(weapon).filter(|_| !short) {
                    tag(ui, &kit, MUTED);
                }
                match weapon.weathering {
                    Some(0) => tag(ui, "Clean", MUTED),
                    Some(wear) => tag(ui, &format!("Wear {wear}"), skin::AMBER),
                    None => {}
                }
                if ui.add_enabled(!locked, egui::Button::new(egui::RichText::new("Ammo").color(SKY)).corner_radius(11)).on_hover_text("Rounds for each weapon type").clicked() {
                    self.ammo_requested = true;
                }
            } else {
                tag(ui, if view.discovered.contains(&id) { "Available to add" } else { "Not discovered" }, ICE);
            }
        });
        if let Some(clear) = shown {
            ui.painter().text(pos2(r.right() - 4., gun.bottom()), Align2::RIGHT_BOTTOM, if clear { "Model reference" } else { "Reference photo" }, FontId::proportional(11.5), MUTED.gamma_multiply(0.75));
        }
        if parts.is_empty() {
            return;
        }
        let mut strip = sub(ui, Rect::from_min_max(pos2(r.left(), r.bottom() - sheet), r.max), "bench-parts");
        let width = ((r.width() + 8.) / parts.len() as f32 - 8.).clamp(172., 250.);
        row_scroll(&mut strip, ("bench-parts", key), |ui| {
            ui.add_enabled_ui(!locked, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                ui.add_space(2.);
                for part in &parts {
                    let on = match part.opens {
                        loadout::Opens::Part => self.smith_tab == Tab::Parts && self.appearance.at(part.slot),
                        loadout::Opens::Finish => self.smith_tab == Tab::Finish && self.appearance.at(part.slot),
                        loadout::Opens::List => false,
                    };
                    if part_tile(ui, part, on, width).clicked() {
                        self.smith_tab = match part.opens {
                            loadout::Opens::Part => Tab::Parts,
                            loadout::Opens::Finish => Tab::Finish,
                            loadout::Opens::List => Tab::Loadout,
                        };
                        if let Some(weapon) = weapon.filter(|_| part.opens != loadout::Opens::List) {
                            self.appearance.focus(weapon, part.slot);
                        }
                    }
                }
            }));
        });
    }
}
