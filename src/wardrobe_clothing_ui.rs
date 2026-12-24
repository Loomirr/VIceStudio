use super::browser::Pager;
use super::{category_filter, garment_category, garment_name, state_name};
use crate::{
    catalog,
    save::Save,
    wardrobe::{self, Piece, Wardrobe, clothing},
};
use eframe::egui;

#[derive(Default)]
pub(super) struct ClothesPanel {
    category: Option<&'static str>,
    search: String,
    pub(super) show_missing: bool,
    photos_only: bool,
    priced_only: bool,
    selected: Option<u32>,
    add_review: Option<clothing::ReviewGrant>,
    options: Vec<(u32, String)>,
    body: Option<wardrobe::Owner>,
    revision: Option<u64>,
    pub(super) npc_mode: bool,
    same_layer: Option<(u32, String)>,
    npc: npc_inventory::Picker,
    inventory_pages: Pager,
    worn_pages: Pager,
    replacement_search: String,
    base: Option<Piece>,
    replacement: Option<Piece>,
}
#[path = "npc_inventory.rs"]
mod npc_inventory;
#[path = "wardrobe_cleanliness.rs"]
mod cleanliness;
type Action = Option<Result<String, String>>;

impl ClothesPanel {
    pub fn pending(&self) -> bool {
        self.base != self.replacement
    }
    pub fn inventory(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &mut Save) -> Action {
        if self.body != Some(view.owner) || self.revision != Some(save.revision()) {
            self.add_review = None;
            self.revision = Some(save.revision());
            self.body = Some(view.owner);
            self.options = clothing::catalogue()
                .iter()
                .filter(|(_, g)| g.fits(view.owner))
                .map(|(&id, _)| (id, garment_name(id, view.owner)))
                .collect();
            self.options.extend(
                view.owned
                    .keys()
                    .filter(|id| {
                        !clothing::catalogue()
                            .get(id)
                            .is_some_and(|g| g.fits(view.owner))
                    })
                    .map(|&id| (id, garment_name(id, view.owner))),
            );
            self.options
                .sort_by_cached_key(|(id, n)| (n.to_lowercase(), *id));
        }
        ui.horizontal_wrapped(|ui| {

            if ui
                .selectable_label(!self.npc_mode && !self.show_missing, "My clothes")
                .clicked()
            {
                self.npc_mode = false;
                self.show_missing = false;
            }
            if ui
                .selectable_label(!self.npc_mode && self.show_missing, "Add clothes")
                .clicked()
            {
                self.npc_mode = false;
                self.show_missing = true;
            }
            ui.selectable_value(&mut self.npc_mode, true, "NPC pieces");
            if self.npc_mode {
                self.npc.launch_compare(ui, view, save);
            }
        });
        if self.npc_mode {
            let result = self.npc.show(ui, view, save);
            if let Some(layer) = self.npc.alternatives.take() {
                self.same_layer = Some(layer);
                self.npc_mode = false;
                self.show_missing = true;
                self.category = None;
                self.search.clear();
                self.photos_only = false;
                self.selected = None;
                ui.ctx().request_repaint();
            }
            return result;
        }
        if let Some((_, name)) = &self.same_layer {
            ui.colored_label(
                crate::studio_ui::ICE,
                format!("Player alternatives for {name}"),
            );
            ui.label("Same slot, different designs. Switch between inventory and add clothing to see both.");
            if ui.button("Show all slots").clicked() {
                self.same_layer = None;
            }
        }
        let narrow = ui.available_width() < 655.;
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 8.).clamp(140., 300.);
            crate::studio_ui::search_field(ui, &mut self.search, "Search clothes or item ID", width);
            if narrow { ui.end_row(); }
            category_filter(ui, &mut self.category);
            ui.checkbox(&mut self.photos_only, "Has image");
            ui.checkbox(&mut self.priced_only, "Shop prices")
                .on_hover_text("Only show items with a known clothing store list price.");
        });
        let query = self.search.trim().to_lowercase();
        let shown: Vec<_> = self
            .options
            .iter()
            .filter(|(id, name)| {
                let keep = if self.show_missing {
                    !view.owned.contains_key(id)
                        && clothing::catalogue().get(id).is_some_and(|g| g.ordinary)
                } else {
                    view.owned.contains_key(id)
                };
                keep && (!self.priced_only || clothing::catalogue().get(id).is_some_and(|c| c.shop_price.is_some()))
                    && self.same_layer.as_ref().is_none_or(|(slot, _)| {
                    clothing::catalogue()
                        .get(id)
                        .is_some_and(|c| c.slot == *slot && c.ordinary && c.fits(view.owner))
                }) && (!self.photos_only || catalog::has_render(*id, view.owner.name()))
                    && self
                        .category
                        .is_none_or(|c| c == garment_category(*id, view.owner))
                    && (name.to_lowercase().contains(&query)
                        || format!("{id:08x}").contains(&query))
            })
            .collect();
        if self.selected.is_some() && !shown.iter().any(|(id, _)| Some(*id) == self.selected) {
            self.selected = None;
        }
        ui.weak(format!("{} matching items", shown.len()));
        let scope = (
            "inventory",
            self.same_layer.as_ref().map(|v| v.0),
            view.owner.name(),
            self.show_missing,
            self.photos_only,
            self.priced_only,
            self.category,
            &query,
        );
        let range = self.inventory_pages.range(ui, shown.len(), 8, scope);
        crate::studio_ui::tile_rows(ui, &shown[range], 250., 3, |ui, (id, name), width| {
            ui.push_id(("inventory-item", id), |ui| {
                let (photo, shape) = catalog::garment_row(ui.ctx(), *id, view.owner.name());
                let mut caption = garment_category(*id, view.owner).to_owned();
                if let Some(price) = clothing::catalogue().get(id).and_then(|g| g.shop_price) {
                    caption.push_str(&format!(" · ${price}"));
                }
                if shape {
                    caption.push_str(" · Model only");
                }
                let response = crate::studio_ui::garment_tile(ui, width, photo.as_ref(), name, &caption, self.selected == Some(*id));
                self.inventory_pages.track(&response);
                if response.clicked() {
                    self.selected = Some(*id);
                }
                response.on_hover_text(format!("{name} · {id:08X}"));
            });
        });
        if self.selected.is_none() && !shown.is_empty() {
            ui.weak("Select a garment for details.");
        }
        if self.add_review.as_ref().map(|plan| plan.item()) != self.selected || !self.show_missing {
            self.add_review = None;
        }
        let id = self.selected?;
        let mut result = None;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let preview = egui::vec2(138., 138.);
            if !catalog::item_art(
                ui,
                "Clothing",
                &format!("{id:08x}"),
                view.owner.name(),
                preview,
            ) {
                catalog::glyph_preview(ui, "Clothing", preview);
            }
            ui.vertical(|ui| {
                ui.strong(garment_name(id, view.owner));
                if let Some(price) = clothing::catalogue().get(&id).and_then(|g| g.shop_price) {
                    ui.weak(format!("Shop list price · ${price}"));
                }
                if self.show_missing {
                    if self.add_review.is_some() {
                        ui.label(format!("{:?} · {} · {id:08X}", view.owner, garment_name(id, view.owner)));
                        ui.weak("Adds this item to inventory. It may stay hidden in the wardrobe.");
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Confirm addition").clicked()
                                && let Some(plan) = self.add_review.take() {
                                result = Some(plan.apply(save).map(|()| {
                                    format!("Added {} to inventory.", garment_name(id, view.owner))
                                }));
                            }
                            if ui.button("Cancel").clicked() { self.add_review = None; }
                        });
                    } else if ui.button("Review addition").clicked() {
                        match clothing::ReviewGrant::plan(save, view.owner, id) {
                            Ok(plan) => self.add_review = Some(plan),
                            Err(error) => result = Some(Err(error)),
                        }
                    }
                } else {
                    let rows: Vec<_> = view.rows.iter().filter(|r| r.garment == id).collect();
                    for r in rows {
                        ui.label(format!(
                            "Inventory slot {:08X} · {}",
                            r.slot,
                            if r.equipped {
                                "flagged as equipped"
                            } else {
                                "stored"
                            }
                        ));
                    }
                    if let Some((_, look)) = &view.active_record {
                        for p in look.pieces.iter().filter(|p| p.garment == id) {
                            ui.label(format!("Current look · {}", state_name(p.state)));
                        }
                    }
                }
            });
        });
        result
    }

    pub fn current(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &mut Save) -> Action {
        if !self.pending()
            && let Some(action) = wardrobe::npc_wear::tints::panel(ui, view, save, garment_name)
        {
            return Some(action);
        }
        if view.owner == wardrobe::Owner::Jason
            && !self.pending()
            && let Some(action) = wardrobe::npc_wear::panel(ui, save)
        {
            return Some(action);
        }
        if view.owner == wardrobe::Owner::Lucia
            && !self.pending()
            && let Some(action) = wardrobe::npc_wear::lucia_panel(ui, save)
        {
            return Some(action);
        }
        let Some((_, look)) = &view.active_record else {
            ui.label("This save points to a missing active outfit record.");
            return None;
        };
        if !self.pending()
            && let Some(action) = cleanliness::panel(ui, view, save)
        {
            return Some(action);
        }
        ui.strong(format!("{} pieces in the active outfit", look.pieces.len()));
        let saved = view.slots.iter().find(|s| s.key == view.active);
        ui.weak(if let Some(slot) = saved {
            format!(
                "Wearing saved outfit {}. Choose another outfit in-game before editing this one.",
                slot.number
            )
        } else {
            "Changes here apply to the clothes worn when this save loads.".to_string()
        });
        if !look.pieces.iter().any(|p| Some(*p) == self.base) {
            self.base = look.pieces.first().copied();
            self.replacement = self.base;
        }
        let prev = self.base;
        let dirty = self.pending();
        ui.add_enabled_ui(!dirty, |ui| {
            let range = self.worn_pages.range(
                ui,
                look.pieces.len(),
                8,
                ("worn", view.owner.name(), view.active),
            );
            for index in range {
                let piece = look.pieces[index];
                let flagged = view
                    .rows
                    .iter()
                    .any(|r| r.garment == piece.garment && r.equipped);
                let detail = if flagged {
                    "equipped in inventory"
                } else {
                    "outfit record"
                };
                let text = format!(
                    "{}  ·  {}",
                    garment_name(piece.garment, view.owner),
                    state_name(piece.state)
                );
                ui.push_id(("worn-piece", piece.garment), |ui| {
                    let response = ui.add(
                        egui::Button::new(text)
                            .selected(self.base == Some(piece))
                            .wrap(),
                    );
                    self.worn_pages.track(&response);
                    if response.clicked() {
                        self.base = Some(piece);
                    }
                    response.on_hover_text(format!("{detail} · {:08X}", piece.garment));
                });
            }
        });
        if self.base != prev {
            self.replacement = self.base;
            self.replacement_search.clear();
        }
        let extra: Vec<_> = view
            .rows
            .iter()
            .filter(|r| r.equipped && !look.pieces.iter().any(|p| p.garment == r.garment))
            .collect();
        if !extra.is_empty() {
            ui.collapsing(
                format!("{} additional equipped inventory rows", extra.len()),
                |ui| {
                    for r in extra {
                        ui.label(format!(
                            "{} · {:08X}",
                            garment_name(r.garment, view.owner),
                            r.slot
                        ));
                    }
                },
            );
        }
        let old = self.base?;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let preview = egui::vec2(82., 82.);
            if !catalog::item_art(
                ui,
                "Clothing",
                &format!("{:08x}", old.garment),
                view.owner.name(),
                preview,
            ) {
                catalog::glyph_preview(ui, "Clothing", preview);
            }
            ui.vertical(|ui| {
                ui.strong(garment_name(old.garment, view.owner));
                ui.label(format!(
                    "Item {:08X} · {} ({:08X})",
                    old.garment,
                    state_name(old.state),
                    old.state
                ));
            });
        });
        let slot = view.owned.get(&old.garment).copied();
        if !view.active_changes_allowed()
            || view.owned_wearable(old.garment) != slot
            || !view
                .rows
                .iter()
                .any(|r| r.garment == old.garment && r.equipped)
        {
            ui.weak("This piece is available for inspection.");
            return None;
        }
        let Some(slot) = slot else {
            return None;
        };
        let mut options: Vec<_> = view
            .owned
            .iter()
            .filter(|(id, s)| {
                **s == slot
                    && view.owned_wearable(**id) == Some(slot)
                    && view.states.contains_key(id)
            })
            .map(|(&id, _)| (id, garment_name(id, view.owner)))
            .collect();
        options.sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
        if options.is_empty() {
            ui.weak("No compatible owned replacement with a known wearing state.");
            return None;
        }
        if options.len() > 12 {
            ui.add(
                egui::TextEdit::singleline(&mut self.replacement_search)
                    .hint_text("Filter replacement garments")
                    .desired_width(ui.available_width().min(296.)),
            );
        }
        let query = if options.len() > 12 {
            self.replacement_search.trim().to_lowercase()
        } else {
            String::new()
        };
        let new = self.replacement.get_or_insert(old);
        ui.horizontal_wrapped(|ui| {
            let last = new.garment;
            ui.label("Wear");
            super::menu(ui, "active-replace")
                .selected_text(garment_name(new.garment, view.owner))
                .show_ui(ui, |ui| {
                    let mut matches = 0;
                    for (id, name) in &options {
                        if query.is_empty()
                            || name.to_lowercase().contains(&query)
                            || format!("{id:08x}").contains(&query)
                        {
                            matches += 1;
                            ui.selectable_value(&mut new.garment, *id, name);
                        }
                    }
                    if matches == 0 {
                        ui.weak("No matching garments.");
                    }
                });
            if last != new.garment
                && let Some(s) = view.states.get(&new.garment).and_then(wardrobe::preferred_style)
            {
                new.state = *s;
            }
            ui.label("State");
            super::menu(ui, "active-state")
                .selected_text(state_name(new.state))
                .show_ui(ui, |ui| {
                    if let Some(states) = view.states.get(&new.garment) {
                        for &s in states {
                            ui.selectable_value(&mut new.state, s, state_name(s));
                        }
                    }
                });
        });
        if ui
            .add_enabled(*new != old, egui::Button::new("Apply to current look"))
            .clicked()
        {
            let replacement = *new;
            return Some(view.change_worn(save, old, replacement).map(|()| {
                self.base = Some(replacement);
                format!(
                    "Applied {} to the current look.",
                    garment_name(replacement.garment, view.owner)
                )
            }));
        }
        if *new != old && ui.button("Discard current-look edit").clicked() {
            *new = old;
        }
        None
    }
}
