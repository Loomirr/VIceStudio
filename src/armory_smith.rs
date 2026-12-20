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

fn photo(ui: &mut egui::Ui, id: u32, size: egui::Vec2) -> bool {
    let Some(item) = weapon_catalogue().get(&id) else {
        catalog::glyph_preview(ui, "Weapons", size);
        return false;
    };
    if let Some(texture) = catalog::model_texture(ui.ctx(), &item.id) {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let pixels = texture.size_vec2();
        let scale = (size.x / pixels.x).min(size.y / pixels.y);
        ui.painter().image(
            texture.id(),
            egui::Rect::from_center_size(rect.center(), pixels * scale),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        true
    } else if matches!(item.id.as_str(), "weaponspec_pistol_service_default"
        | "weaponspec_pistol_civilian_default" | "weaponspec_pistol_military_default")
        && catalog::paint_item(ui, item, size)
    {
        true
    } else {
        catalog::glyph_preview(ui, "Weapons", size);
        false
    }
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
    let size = egui::vec2(width.max(1.), (width * 0.52).clamp(118., if compact {184.} else {360.}));
    if photo(ui, weapon.id, size) {
        ui.label(egui::RichText::new("Reference photo").small().color(MUTED));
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
        ui.add_space(18.);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("{}’s weapons", OWNER[view.owner])).size(20.).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!pending && !self.has_pending(), egui::Button::new(
                    egui::RichText::new("+  Add weapon").color(crate::studio_ui::SKY)
                )).clicked() {
                    self.add_mode = true;
                    self.query.clear();
                    self.page = 0;
                    self.selected = None;
                    self.spares = Default::default();
                }
            });
        });
        let enabled = !pending && !self.has_pending();
        crate::studio_ui::vice_scroll(ui, egui::ScrollArea::horizontal().id_salt("smith-weapons"), |ui| {
            ui.horizontal(|ui| {
                for (key, label) in options {
                    let Some(weapon) = instances.iter().find(|w| w.guid == *key) else { continue };
                    let active = self.selected == Some(*key);
                    let card = egui::Frame::new().fill(CARD).inner_margin(8).show(ui, |ui| {
                        ui.vertical(|ui| {
                        let size = egui::vec2(160., 84.);
                        photo(ui, weapon.id, size);
                        ui.add_sized([160., 24.], egui::Label::new(egui::RichText::new(label).strong()).truncate());
                        });
                    });
                    let rect = card.response.rect;
                    ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(
                        if active { 2. } else { 1. },
                        if active { crate::studio_ui::SKY } else { egui::Color32::DARK_GRAY },
                    ));
                    let card = ui.interact(rect, ui.id().with(("smith-owned", key)), egui::Sense::click());
                    if enabled && card.on_hover_text(label).clicked() {
                        self.selected = Some(*key);
                        self.spares = Default::default();
                        self.components = Default::default();
                    }
                }
            });
        });
        action
    }

    fn smith_inspector(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        weapon: &WeaponInstance,
        pending: bool,
    ) -> Option<Action> {
        use crate::studio_ui::{MUTED, PINK, SKY};
        if self.components.has_pending() { self.smith_tab = Tab::Loadout; }
        let busy = pending || self.has_pending();
        let card = egui::Frame::new().fill(CARD).inner_margin(16).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [
                    (Tab::Parts, "Parts"), (Tab::Finish, "Kit finish"),
                    (Tab::Loadout, "Loadout"), (Tab::Spares, "Spares"),
                ] {
                    let active = self.smith_tab == tab;
                    let text = if active {
                        egui::RichText::new(label).font(script(29.)).color(PINK)
                    } else {
                        egui::RichText::new(label).color(MUTED)
                    };
                    if ui.add_enabled(!busy, egui::Button::new(text).frame(false)).clicked() {
                        self.smith_tab = tab;
                    }
                }
                if ui.add_enabled(!busy, egui::Button::new(
                    egui::RichText::new("Ammo").color(SKY)
                ).frame(false)).clicked() {
                    self.ammo_requested = true;
                }
            });
            ui.separator();
            crate::studio_ui::vice_scroll(
                ui, egui::ScrollArea::vertical().id_salt(("smith-inspector", weapon.guid, self.smith_tab as u8, self.appearance.has_pending(), self.components.has_pending())).max_height(440.).min_scrolled_height(320.),
                |ui| {
                    ui.set_min_width(ui.available_width());
                    if self.appearance.has_pending() {
                        return self.appearance.confirm(ui, pending);
                    }
                    match self.smith_tab {
                        Tab::Parts => self.appearance.show_parts(ui, weapon, view, busy),
                        Tab::Finish => {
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
        });
        let r = card.response.rect;
        ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(3., PINK));
        card.inner
    }
}
