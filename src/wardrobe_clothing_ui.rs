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
    show_missing: bool,
    photos_only: bool,
    selected: Option<u32>,
    options: Vec<(u32, String)>,
    body: Option<wardrobe::Owner>,
    inventory_pages: Pager,
    worn_pages: Pager,
    replacement_search: String,
    base: Option<Piece>,
    replacement: Option<Piece>,
}
type Action = Option<Result<String, String>>;

impl ClothesPanel {
    pub fn pending(&self) -> bool {
        self.base != self.replacement
    }
    pub fn inventory(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &mut Save) -> Action {
        if self.body != Some(view.owner) {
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
            ui.selectable_value(&mut self.show_missing, false, "In inventory");
            ui.selectable_value(&mut self.show_missing, true, "Add clothing");
            ui.checkbox(&mut self.photos_only, "With item renders");
        });
        category_filter(ui, &mut self.category);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search garments or item IDs")
                .desired_width(ui.available_width().min(285.)),
        );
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
                keep && (!self.photos_only || catalog::has_render(*id, view.owner.name()))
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
            view.owner.name(),
            self.show_missing,
            self.photos_only,
            self.category,
            &query,
        );
        let range = self.inventory_pages.range(ui, shown.len(), 8, scope);
        for i in range {
            let (id, name) = shown[i];
            ui.push_id(("inventory-item", id), |ui| {
                let photo = catalog::garment_texture(ui.ctx(), *id, view.owner.name());
                let response = crate::studio_ui::record_row_with_photo(
                    ui,
                    name,
                    garment_category(*id, view.owner),
                    crate::studio_ui::Icon::Shirt,
                    self.selected == Some(*id),
                    photo.as_ref(),
                );
                self.inventory_pages.track(&response);
                if response.clicked() {
                    self.selected = Some(*id);
                }
                response.on_hover_text(format!("{name} · {id:08X}"));
            });
        }
        if self.selected.is_none() && !shown.is_empty() {
            ui.weak("Select a garment for details.");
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
                if self.show_missing {
                    ui.weak("Adds this garment to the selected character’s wardrobe.");
                    if ui.button("Add to wardrobe").clicked() {
                        result = Some(clothing::grant(save, view.owner, id).map(|()| {
                            format!("Added {} to the wardrobe.", garment_name(id, view.owner))
                        }));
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
        let Some((_, look)) = &view.active_record else {
            ui.label("This save points to a missing active outfit record.");
            return None;
        };
        ui.strong(format!("{} pieces in the active outfit", look.pieces.len()));
        let saved = view.slots.iter().find(|s| s.key == view.active);
        ui.weak(if let Some(slot) = saved {
            format!(
                "Wearing saved outfit {}. Choose another outfit in-game before editing this one.",
                slot.number
            )
        } else {
            format!("Game outfit · {:08X}", view.active)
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
            || !clothing::catalogue()
                .get(&old.garment)
                .is_some_and(|e| e.ordinary && e.fits(view.owner))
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
                    && clothing::catalogue()
                        .get(id)
                        .is_some_and(|e| e.ordinary && e.slot == slot && e.fits(view.owner))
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
                && let Some(s) = view.states.get(&new.garment).and_then(|v| v.first())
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
