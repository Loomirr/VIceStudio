use super::*;

const CARD: egui::Color32 = egui::Color32::from_rgb(17, 20, 29);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Parts,
    Finish,
    Loadout,
    Spares,
}

fn script(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("ocean".into()))
}

/// Draw a weapon inside `r`, at most `lift` times its own size. True when it's a clean
/// model picture, false for a photo taken in the game's shop.
pub(super) fn weapon_art(p: &egui::Painter, id: u32, r: egui::Rect, lift: f32) -> Option<bool> {
    let (texture, uv, clear) = catalog::weapon_photo(p.ctx(), weapon_catalogue().get(&id)?)?;
    let pixels = texture.size_vec2() * uv.size();
    let scale = (r.width() / pixels.x).min(r.height() / pixels.y).min(lift);
    let place = egui::Rect::from_center_size(r.center(), pixels * scale);
    p.image(texture.id(), place, uv, egui::Color32::WHITE);
    Some(clear)
}

/// A weapon on the shelf: photo, name, and a dot when it's equipped.
pub(super) fn shelf_tile(ui: &mut egui::Ui, id: u32, equipped: bool, label: &str, on: bool, size: egui::Vec2) -> egui::Response {
    use crate::studio_ui::{self as skin, ICE, WHITE};
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), on, label));
    // Fifty weapons can sit on the shelf, so only draw the ones in view.
    if !ui.is_rect_visible(r) {
        return response;
    }
    let lit = skin::glow(ui.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
    if on {
        ui.painter().add(skin::gradient_box(r.expand(1.5), 11.));
    }
    ui.painter().rect_filled(r, 10, CARD.lerp_to_gamma(skin::ACTIVE, if on { 0.55 } else { lit * 0.7 }));
    let picture = egui::Rect::from_min_max(r.min + egui::vec2(8., 6.), r.max - egui::vec2(8., 26.));
    let p = ui.painter_at(r.shrink(1.));
    if on || lit > 0. {
        skin::haze(&p, picture.center(), picture.size() * egui::vec2(0.6, 0.8), ICE.gamma_multiply(0.16 * if on { 1. } else { lit }));
    }
    if weapon_art(&p, id, picture.scale_from_center(1. + 0.06 * lit), 1.).is_none() {
        skin::icon(&p, picture.center(), skin::Icon::Target, ICE.gamma_multiply(0.7));
    }
    let mut text = egui::text::LayoutJob::simple_singleline(label.into(), egui::FontId::proportional(13.5), WHITE);
    text.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - if equipped { 34. } else { 18. });
    let galley = ui.painter().layout_job(text);
    ui.painter().galley(r.left_bottom() + egui::vec2(9., -6. - galley.size().y), galley, WHITE);
    if equipped {
        ui.painter().circle_filled(r.right_bottom() + egui::vec2(-13., -14.), 4., ICE);
    }
    if !on {
        ui.painter().rect_stroke(r, 10, egui::Stroke::new(1., skin::EDGE.lerp_to_gamma(ICE, lit)), egui::StrokeKind::Inside);
    }
    response
}

fn hero(ui: &mut egui::Ui, view: &Armory, weapon: &WeaponInstance, label: &str, compact: bool) {
    use crate::studio_ui::{MUTED, PINK, WHITE};
    let width = ui.available_width();
    let title_size = (width * 0.10).clamp(30., 58.);
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(label).font(script(title_size)).color(WHITE));
        if let Some(model) = weapon_catalogue().get(&weapon.id).filter(|m| !m.category.is_empty()) {
            ui.label(egui::RichText::new(&model.category).strong().color(PINK));
        }
    });
    let condition = if weapon.equipped { "Equipped" } else { "Owned" };
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(format!("{}   /   {condition}", OWNER[view.owner])).color(MUTED));
        if let Some(kit) = loadout::active_kit_caption(weapon) {
            ui.label(egui::RichText::new(format!("/   {kit}")).color(MUTED));
        }
    });
    ui.add_space(12.);
    let size = egui::vec2(width.max(1.), (width * 0.52).clamp(118., if compact {184.} else {(ui.ctx().screen_rect().height() - 470.).clamp(190., 360.)}));
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    crate::studio_ui::haze(ui.painter(), r.center(), r.size() * egui::vec2(0.5, 0.6), crate::studio_ui::SKY.gamma_multiply(0.12));
    match weapon_art(ui.painter(), weapon.id, r, 2.) {
        Some(clear) => {
            ui.label(egui::RichText::new(if clear { "Model reference" } else { "Reference photo" }).small().color(MUTED));
        }
        None => crate::studio_ui::icon(ui.painter(), r.center(), crate::studio_ui::Icon::Target, crate::studio_ui::ICE),
    }
}

impl WeaponPicker {
    pub(super) fn smith_owned(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        instances: &[WeaponInstance],
        options: &[(u64, String)],
        pending: bool,
    ) -> Option<Action> {
        let enabled = !pending && !self.has_pending();
        self.appearance.parts_on_stage(false);
        crate::studio_ui::vice_scroll(ui, egui::ScrollArea::horizontal().id_salt("smith-weapons"), |ui| {
            ui.horizontal(|ui| {
                for (key, label) in options {
                    let Some(weapon) = instances.iter().find(|w| w.guid == *key) else { continue };
                    let active = self.selected == Some(*key);
                    let card = shelf_tile(ui, weapon.id, weapon.equipped, label, active, egui::vec2(158., 104.));
                    if enabled && card.on_hover_text(label).clicked() {
                        self.selected = Some(*key);
                        self.spares = Default::default();
                        self.components = Default::default();
                    }
                }
            });
        });
        ui.add_space(12.);
        let selected = self.selected?;
        let weapon = instances.iter().find(|w| w.guid == selected)?;
        let (_, label) = options.iter().find(|(key, _)| *key == selected)?;
        let width = ui.available_width();
        let action = if width >= 720. {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 22.;
                let right = (width * 0.39).clamp(340., 510.);
                let left = width - right - 22.;
                let layout = egui::Layout::top_down(egui::Align::Min);
                ui.allocate_ui_with_layout(egui::vec2(left, 0.), layout, |ui| {
                    ui.set_width(left);
                    hero(ui, view, weapon, label, width < 720.);
                });
                ui.allocate_ui_with_layout(egui::vec2(right, 528.), layout, |ui| {
                    ui.set_width(right);
                    self.smith_inspector(ui, view, weapon, pending)
                }).inner
            }).inner
        } else {
            hero(ui, view, weapon, label, width < 720.);
            ui.add_space(8.);
            self.smith_inspector(ui, view, weapon, pending)
        };
        action
    }

    fn smith_inspector(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        weapon: &WeaponInstance,
        pending: bool,
    ) -> Option<Action> {
        let busy = pending || self.has_pending();
        let card = egui::Frame::new().fill(CARD).inner_margin(16).corner_radius(11).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.smith_tabs(ui, busy, true);
            let height = (ui.clip_rect().bottom() - ui.cursor().top() - 32.).clamp(200., 520.);
            self.smith_body(ui, view, weapon, pending, height)
        });
        card.inner
    }

    pub(super) fn smith_tabs(&mut self, ui: &mut egui::Ui, busy: bool, ammo: bool) {
        if self.components.has_pending() { self.smith_tab = Tab::Loadout; }
        ui.add_enabled_ui(!busy, |ui| {
            if ammo && ui.add(egui::Button::new(egui::RichText::new("Ammo").color(crate::studio_ui::SKY)).frame(false)).clicked() {
                self.ammo_requested = true;
            }
            crate::ocean::tabs(ui, &mut self.smith_tab, [
                (Tab::Parts, "Parts"), (Tab::Finish, "Kit finish"), (Tab::Loadout, "Loadout"), (Tab::Spares, "Spares"),
            ]);
        });
    }

    pub(super) fn smith_body(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        weapon: &WeaponInstance,
        pending: bool,
        height: f32,
    ) -> Option<Action> {
            let busy = pending || self.has_pending();
            crate::studio_ui::vice_scroll(
                ui, egui::ScrollArea::vertical().id_salt(("smith-inspector", weapon.guid, self.smith_tab as u8, self.appearance.has_pending(), self.components.has_pending())).max_height(height).min_scrolled_height(180.),
                |ui| {
                    ui.set_min_width(ui.available_width());
                    if self.appearance.has_pending() {
                        return self.appearance.confirm(ui, pending);
                    }
                    match self.smith_tab {
                        Tab::Parts => self.appearance.show_parts(ui, weapon, view, busy),
                        Tab::Finish => {
                            if let Some(from) = weapon.weathering {
                                let key = (view.owner, weapon.guid, from);
                                if self.weathering_draft.map(|(old, _)| old) != Some(key) {
                                    self.weathering_draft = Some((key, from));
                                }
                                let (_, to) = self.weathering_draft.as_mut()?;
                                // Every gun the game sells is saved clean; only found or taken ones carry wear.
                                if from > 0 && ui.add_enabled(!busy, crate::studio_ui::primary("Clean this gun"))
                                    .on_hover_text("Sets the saved wear to zero, like a gun from the shop.").clicked()
                                {
                                    return Some(Action::Weathering { weapon: weapon.guid, model: weapon.id, from, to: 0 });
                                }
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Condition").strong());
                                    let (text, color) = if from == 0 { ("Clean".into(), crate::studio_ui::ICE) } else { (format!("Wear {from} of 255"), crate::studio_ui::AMBER) };
                                    ui.label(egui::RichText::new(text).color(color));
                                });
                                let apply = ui.horizontal_wrapped(|ui| {
                                    ui.label("Add wear · Experimental")
                                        .on_hover_text("Saved value from 0 to 255. Its visible effect may vary.");
                                    ui.add_enabled(!busy, egui::DragValue::new(to).range(0..=255));
                                    ui.add_enabled(!busy && *to != from, egui::Button::new("Apply")).clicked()
                                }).inner;
                                if apply {
                                    return Some(Action::Weathering {
                                        weapon: weapon.guid, model: weapon.id, from, to: *to,
                                    });
                                }
                                ui.separator();
                            }
                            self.appearance.show_kit(ui, weapon, view, busy);
                            if !self.appearance.has_pending() {
                                return Self::legendary_options(ui, weapon, pending);
                            }
                        }
                        Tab::Spares => return self.spares.show(ui, view.owner, weapon, pending),
                        Tab::Loadout => {
                            if self.components.has_pending() {
                                return self.components.confirm(ui, pending);
                            }
                            if self.appearance.has_pending() {
                                return self.appearance.confirm(ui, pending);
                            }
                            return loadout::show(ui, weapon, &mut self.components, view, pending, &mut self.appearance);
                        }
                    }
                    self.appearance.confirm(ui, pending)
                },
            ).inner
    }
}
