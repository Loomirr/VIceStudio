use super::{Draft, Wardrobe, category_filter, garment_category, garment_name, state_name};
use crate::catalog;
use eframe::egui::{self, Key, Modifiers};
use std::{hash::Hash, ops::Range};

#[cfg(test)]
#[path = "wardrobe_browser_tests.rs"]
mod tests;

#[derive(Default)]
pub(super) struct Pager {
    index: usize,
    scope: Option<egui::Id>,
    controls: Vec<egui::Id>,
}

impl Pager {
    pub fn track(&mut self, response: &egui::Response) {
        self.controls.push(response.id);
        if response.clicked() {
            response.request_focus();
        }
    }

    pub fn range(
        &mut self,
        ui: &mut egui::Ui,
        count: usize,
        page_size: usize,
        scope: impl Hash,
    ) -> Range<usize> {
        let scope = egui::Id::new(scope);
        if self.scope != Some(scope) {
            self.index = 0;
            self.scope = Some(scope);
        }
        let last = count.saturating_sub(1) / page_size;
        self.index = self.index.min(last);
        let focused = ui.memory(|m| m.focused().is_some_and(|id| self.controls.contains(&id)))
            && !ui.memory(|m| m.any_popup_open());
        self.controls.clear();
        if last > 0 {
            let prev = self.index;
            if focused {
                ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::Home) {
                        self.index = 0;
                    }
                    if i.consume_key(Modifiers::NONE, Key::End) {
                        self.index = last;
                    }
                    if i.consume_key(Modifiers::NONE, Key::PageUp) {
                        self.index = self.index.saturating_sub(1);
                    }
                    if i.consume_key(Modifiers::NONE, Key::PageDown) {
                        self.index = (self.index + 1).min(last);
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                let previous = ui.add_enabled(self.index > 0, egui::Button::new("Previous"));
                if previous.clicked() {
                    self.index = self.index.saturating_sub(1);
                }
                ui.label(format!("{} / {}", self.index + 1, last + 1));
                let next = ui.add_enabled(self.index < last, egui::Button::new("Next"));
                if next.clicked() {
                    self.index = (self.index + 1).min(last);
                }
                self.track(&previous);
                self.track(&next);
                if (focused || previous.clicked() || next.clicked()) && prev != self.index {
                    if self.index == last {
                        previous.request_focus();
                    } else {
                        next.request_focus();
                    }
                }
                previous.on_hover_text("Previous page · Page Up");
                next.on_hover_text("Next page · Page Down");
            });
        }
        let start = self.index * page_size;
        start..(start + page_size).min(count)
    }
}

#[derive(Default)]
pub(super) struct Builder {
    pub(super) dock: crate::ocean::Inventory,
    search: String,
    additions: bool,
    photos_only: bool,
    category: Option<&'static str>,
    pieces: Pager,
    garments: Pager,
}

impl Builder {
    /// Show one kind of clothing in the closet.
    pub(super) fn show_only(&mut self, category: Option<&'static str>) {
        self.category = category;
    }

    pub(super) fn inventory(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        view: &Wardrobe,
        draft: &mut Draft,
        owned: &[(u32, String)],
        available: &[(u32, String)],
        notice: &mut String,
    ) {
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Wardrobe catalogue") {
            self.additions = true;
            self.category = Some("Tops");
        }
        let additions = self.additions;
        let query = self.search.trim().to_lowercase();
        let who = view.owner.name();
        let mut items: Vec<_> = (if additions { available } else { owned })
            .iter()
            .filter_map(|(id, name)| {
                let category = garment_category(*id, view.owner);
                if self.category.is_some_and(|v| v != category)
                    || self.photos_only && !catalog::has_render(*id, who)
                    || !query.is_empty()
                        && !name.to_lowercase().contains(&query)
                        && !format!("{id:08x}").contains(&query)
                {
                    return None;
                }
                Some(crate::ocean::Card {
                    repair: false,
                    id: *id as u64,
                    title: name,
                    detail: category.into(),
                    image: Some(*id),
                    selected: draft.edit.pieces.iter().any(|p| p.garment == *id),
                })
            })
            .collect();
        items.sort_by_cached_key(|item| !catalog::has_render(item.id as u32, who));
        let filter = (
            draft.key,
            additions,
            self.category,
            self.photos_only,
            &query,
        );
        let wide = rect.width() >= 1090. || self.dock.grid;
        let picked = self
            .dock
            .show(ui, rect, Some(who), filter, &items, true, |ui| {
                ui.selectable_value(&mut self.additions, false, "Owned");
                ui.selectable_value(&mut self.additions, true, "Catalogue");
                ui.separator();
                if wide {
                    for (key, name) in [
                        (None, "All"),
                        (Some("Tops"), "Tops"),
                        (Some("Bottoms"), "Bottoms"),
                        (Some("Shoes"), "Shoes"),
                        (Some("Jewellery"), "Jewelry"),
                    ] {
                        ui.selectable_value(&mut self.category, key, name);
                    }
                }
                ui.menu_button(
                    if !wide {
                        self.category.unwrap_or("Category")
                    } else {
                        "Other"
                    },
                    |ui| {
                        for name in [
                            "All",
                            "Tops",
                            "Bottoms",
                            "Shoes",
                            "Jewellery",
                            "Hats",
                            "Bags",
                            "Glasses",
                            "Piercings",
                            "Costume",
                            "Underwear",
                            "Other",
                            "Unidentified",
                        ] {
                            if ui
                                .selectable_value(
                                    &mut self.category,
                                    (name != "All").then_some(name),
                                    name,
                                )
                                .clicked()
                            {
                                ui.close_menu();
                            }
                        }
                        ui.checkbox(&mut self.photos_only, "With item renders");
                    },
                );
                if ui.available_width() > 215. {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .desired_width(105.)
                            .hint_text("Name or ID"),
                    );
                } else {
                    ui.menu_button(
                        if self.search.is_empty() {
                            "Find"
                        } else {
                            "Filtered"
                        },
                        |ui| {
                            ui.text_edit_singleline(&mut self.search);
                            if ui.button("Clear").clicked() {
                                self.search.clear();
                            }
                        },
                    );
                }
            });
        if let Some(item) = picked.and_then(|id| items.iter().find(|i| i.id == id))
            && !item.selected
        {
            let id = item.id as u32;
            match view.stage_piece(&mut draft.edit, id) {
                Ok(previous) => {
                    if additions {
                        draft.grants.insert(id);
                    }
                    draft.template = None;
                    if let Some(from) = self.dock.from.take() {
                        super::board::send(ui.ctx(), id, from);
                    }
                    *notice = if let Some(prev) = previous {
                        format!(
                            "Replaced {} with {}.",
                            garment_name(prev, view.owner),
                            item.title
                        )
                    } else {
                        format!("Added {} to the outfit draft.", item.title)
                    };
                }
                Err(error) => *notice = error,
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &Wardrobe,
        draft: &mut Draft,
        owned: &[(u32, String)],
        available: &[(u32, String)],
        notice: &mut String,
    ) {
        crate::model_view::show(ui, ("outfit-mesh", view.owner.name(), draft.key), None);
        if ui.available_width() >= 680.0 {
            ui.columns(2, |cols| {
                crate::studio_ui::surface(11).show(&mut cols[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    self.pieces(ui, view, draft);
                });
                crate::studio_ui::surface(11).show(&mut cols[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    self.garments(ui, view, draft, owned, available, notice);
                });
            });
        } else {
            crate::studio_ui::surface(11).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.pieces(ui, view, draft);
            });
            crate::studio_ui::surface(11).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.garments(ui, view, draft, owned, available, notice);
            });
        }
    }

    pub(super) fn pieces(&mut self, ui: &mut egui::Ui, view: &Wardrobe, draft: &mut Draft) {
        let section = if draft.dirty() || draft.original.empty() {
            "Draft outfit"
        } else {
            "Saved outfit"
        };
        ui.strong(format!("{section} · {} pieces", draft.edit.pieces.len()));
        if draft.edit.pieces.is_empty() {
            ui.weak("Choose a garment to start this outfit.");
            return;
        }
        let mut remove = None;
        let range = self.pieces.range(
            ui,
            draft.edit.pieces.len(),
            4,
            ("outfit-pieces", view.owner.name(), draft.key),
        );
        for index in range {
            let p = &mut draft.edit.pieces[index];
            ui.push_id(("piece", p.garment), |ui| {
                ui.horizontal_top(|ui| {
                    let size = egui::vec2(37., 37.);
                    if !catalog::item_art(
                        ui,
                        "Clothing",
                        &format!("{:08x}", p.garment),
                        view.owner.name(),
                        size,
                    ) {
                        catalog::glyph_preview(ui, "Clothing", size);
                    }
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width());
                        ui.add(egui::Label::new(super::outfit_piece_name(view,p.garment)).wrap());
                        ui.weak(garment_category(p.garment, view.owner));
                        ui.horizontal_wrapped(|ui| {
                            let response = super::menu(ui, "wear")
                                .selected_text(state_name(p.state))
                                .show_ui(ui, |ui| {
                                    if let Some(states) = view.states.get(&p.garment) {
                                        for &s in states {
                                            ui.selectable_value(&mut p.state, s, state_name(s));
                                        }
                                    }
                                })
                                .response;
                            self.pieces.track(&response);
                            let button = ui.small_button("Remove");
                            self.pieces.track(&button);
                            if button.clicked() {
                                remove = Some(index);
                            }
                        });
                    });
                });
                ui.separator();
            });
        }
        if let Some(i) = remove {
            draft.edit.pieces.remove(i);
        }
    }

    fn garments(
        &mut self,
        ui: &mut egui::Ui,
        view: &Wardrobe,
        draft: &mut Draft,
        owned: &[(u32, String)],
        available: &[(u32, String)],
        notice: &mut String,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.additions, false, "Owned garments");
            ui.selectable_value(&mut self.additions, true, "Add from catalogue");
            ui.checkbox(&mut self.photos_only, "With item renders");
        });
        category_filter(ui, &mut self.category);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .desired_width(ui.available_width())
                .hint_text("Search names or item IDs"),
        );
        let term = self.search.trim().to_lowercase();
        let choices = if self.additions { available } else { owned };
        let filtered: Vec<_> = choices
            .iter()
            .filter(|(id, name)| {
                (!self.photos_only || catalog::has_render(*id, view.owner.name()))
                    && self
                        .category
                        .is_none_or(|cat| garment_category(*id, view.owner) == cat)
                    && (term.is_empty()
                        || name.to_lowercase().contains(&term)
                        || format!("{id:08x}").contains(&term))
            })
            .collect();
        if filtered.is_empty() {
            ui.weak("No matching garments with a known wearing state.");
            return;
        }
        ui.weak(format!("{} matching garments", filtered.len()));
        let range = self.garments.range(
            ui,
            filtered.len(),
            6,
            (
                "garment-pages",
                view.owner.name(),
                self.additions,
                self.photos_only,
                self.category,
                &term,
            ),
        );
        for i in range {
            let (id, name) = filtered[i];
            ui.push_id(("choice", id), |ui| {
                ui.horizontal_top(|ui| {
                    let included = draft.edit.pieces.iter().any(|p| p.garment == *id);
                    let category = garment_category(*id, view.owner);
                    let detail = if included { "In outfit" } else { category };
                    let response = ui
                        .add_enabled_ui(!included, |ui| {
                            let (photo,shape) = catalog::garment_row(ui.ctx(), *id, view.owner.name());
                            let caption = if shape {format!("{detail} · Model only")} else {detail.to_string()};
                            crate::studio_ui::record_row_with_photo(
                                ui,
                                name,
                                &caption,
                                crate::studio_ui::Icon::Shirt,
                                included,
                                photo.as_ref(),
                            )
                        })
                        .inner;
                    self.garments.track(&response);
                    if response.clicked() {
                        match view.stage_piece(&mut draft.edit, *id) {
                            Ok(previous) => {
                                if self.additions {
                                    draft.grants.insert(*id);
                                }
                                draft.template = None;
                                *notice = previous
                                    .map(|prior| {
                                        format!(
                                            "Replaced {} with {name}.",
                                            garment_name(prior, view.owner)
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        format!("Added {name} to this outfit draft.")
                                    });
                            }
                            Err(e) => *notice = e,
                        }
                    }
                });
            });
        }
    }
}
