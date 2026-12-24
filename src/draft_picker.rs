//! Document-owned native composition controls for Garage Add and Replace.
use crate::studio_ui;
use super::*;
use crate::draft_composer::{Draft, Group, PartChoice};
use std::collections::BTreeSet;

#[path = "range_choice.rs"]
mod range_choice;
#[path = "range_picker.rs"]
mod range_picker;
#[path="vehicle_file.rs"]
mod vehicle_file;
#[cfg(test)]
#[path = "range_tests.rs"]
mod range_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Add(Space),
    Replace { space: Space, guid: u64, key: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Binding {
    document: u64,
    revision: u64,
    location: Destination,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PartOperation {
    #[default]
    Remove,
    Move,
    Add,
}

#[derive(Default)]
pub(super) struct Picker {
    binding: Option<Binding>,
    model: Option<u32>,
    configuration: Option<u32>,
    draft: Option<Draft>,
    ranges: range_picker::Picker,
    use_ranges: bool,
    import_review: bool,
    prepared: Option<draft_bridge::PreparedDraft>,
    preview_version: u64,
    part_scope: BTreeSet<u32>,
    child_scope: BTreeSet<u32>,
    operation: PartOperation,
    existing: Option<u32>,
    part: Option<u32>,
    position: u32,
    child: Option<u32>,
    offset: u32,
    advanced: bool,
    review_part: bool,
    review_child: bool,

    part_query: String,
    child_query: String,
    title: String,
    error: String,
}

fn has(value: &str, query: &str) -> bool {
    let value = value.to_lowercase();
    query.split_whitespace().all(|term| value.contains(term))
}

fn part_label(word: u32) -> String {
    format!("{} · {word:08X}", equipment::record_word_name(word))
}

pub(super) fn fitted_choice_label(item: u32, mount: &str) -> String {
    if let Some(name) = mounts::attached_item_name(item) {
        format!("{name} · {mount} · {item:08X}")
    } else {
        format!("{mount} · {item:08X}")
    }
}

pub(super) fn configuration_label(
    model: u32,
    (spec, config): (u32, u32),
    backing: &crate::draft_composer::NativeBacking,
) -> String {
    let native = &backing.configurations[&(model, spec, config)];
    if spec == game_hash(&format!("{}_base_spec", backing.models[&model].name))
        && assembly::configurations().get(&model).is_some_and(|rows| {
            assembly::default_configuration(rows, spec) == Ok(config)
        })
    {
        return format!("Factory default · Configuration {config:08X}");
    }
    native.kit_title.as_ref().map_or_else(
        || format!("Configuration {config:08X}"),
        |title| format!("{title} · Configuration {config:08X}"),
    )
}


#[derive(Clone, Copy)]
enum QueuedEdit { Omit(usize), Move(usize), Insert(usize), Fitted(usize) }

fn unqueue(draft: &mut Draft, edit: QueuedEdit) {
    match edit {
        QueuedEdit::Omit(i) => { draft.remove.remove(i); }
        QueuedEdit::Move(i) => { draft.moves.remove(i); }
        QueuedEdit::Insert(i) => {
            if let (_, PartChoice::Typed(id)) = draft.insert.remove(i)
                && let Some(j) = draft.review_parts.iter().position(|&n| n == id)
            {
                draft.review_parts.remove(j);
            }
        }
        QueuedEdit::Fitted(i) => {
            let (id, _) = draft.children.remove(i);
            if let Some(j) = draft.review_children.iter().position(|&n| n == id) {
                draft.review_children.remove(j);
            }
        }
    }
}

fn queue_row(ui: &mut egui::Ui, label: String) -> bool {
    ui.horizontal_wrapped(|ui| {
        let remove = ui.small_button("Remove").on_hover_text("Remove just this choice").clicked();
        ui.label(label);
        remove
    }).inner
}


fn matching_options(count: usize, scope: &BTreeSet<u32>, all: bool, query: &str,
                    label: &impl Fn(u32) -> String) -> Vec<u32> {
    let matches = |id: &u32| query.is_empty() || has(&label(*id), query);
    if all {
        (0..count as u32).filter(matches).collect()
    } else {
        scope.iter().copied().filter(|&id| (id as usize) < count).filter(matches).collect()
    }
}

/// Returns true once something is picked.
fn browse_options(ui: &mut egui::Ui, selected: &mut Option<u32>, scope: &BTreeSet<u32>,
                  all: bool, count: usize, query: &str, label: impl Fn(u32) -> String) -> bool {
    let ids = matching_options(count, scope, all, query, &label);
    if ids.is_empty() {
        ui.weak("No matches. Try a name or ID.");
        return false;
    }
    ui.weak(format!("{} matches", ids.len()));
    let mut done = false;
    studio_ui::tile_grid(ui, (query, all, ids.first(), ids.len()), ids.len(), 330., studio_ui::CHOICE_HEIGHT, 230., |ui, i, width| {
        let text = label(ids[i]);
        if studio_ui::choice_tile(ui, width, &text, "", "", *selected == Some(ids[i])).on_hover_text(&text).clicked() {
            *selected = Some(ids[i]);
            done = true;
        }
    });
    done
}

impl Picker {
    fn bind(&mut self, binding: Binding) {
        if self.binding != Some(binding) {
            *self = Self { binding: Some(binding), offset: 1, ..Self::default() };
        }
    }

    pub(super) fn prepared(&self, save: &Save, document: u64, location: Destination)
        -> Option<&draft_bridge::PreparedDraft> {
        let binding = Binding { document, revision: save.revision(), location };
        (!self.import_review && self.binding == Some(binding)).then_some(self.prepared.as_ref()).flatten()
    }

    fn invalidate_preview(&mut self) {
        self.prepared = None;
        self.error.clear();
    }

    pub(super) fn review_version(&self) -> u64 { self.preview_version }

    fn show_model(&mut self, ui: &mut egui::Ui, document: u64, query: &str, menu: &crate::draft_composer::menu::SourceMenus,
                  backing: &crate::draft_composer::NativeBacking) {
        let old = self.model;
        let matches = matching_models(query, menu, backing);
        if matches.is_empty() {
            ui.weak("No matching configurations. Try another vehicle name.");
        }
        let title = self.model.map_or_else(|| "Choose a vehicle".into(), |key| model_label(&backing.models[&key]));
        studio_ui::chooser(ui, ("native-draft-model", document), &title, if self.model.is_some() { "Vehicle" } else { "" }, self.model.is_none(), |ui| {
            let mut done = false;
            studio_ui::tile_grid(ui, ("draft-models", query), matches.len(), 270., studio_ui::VEHICLE_HEIGHT, 280., |ui, i, width| {
                let key = matches[i];
                let count = menu.models.iter().find(|row| row.model == key).map_or(0, |row| row.configurations.len());
                let detail = if count == 1 { "1 configuration".to_owned() } else { format!("{count} configurations") };
                if studio_ui::vehicle_tile(ui, width, key, &model_label(&backing.models[&key]), &detail, self.model == Some(key)).clicked() {
                    self.model = Some(key);
                    done = true;
                }
            });
            done
        });
        if self.model != old {
            self.configuration = None;
            self.draft = None;
            self.part_scope.clear();
            self.child_scope.clear();
            self.invalidate_preview();
        }
    }

    fn set_configuration(&mut self, model: u32, configuration: u32,
                         menu: &crate::draft_composer::menu::SourceMenus, backing: &crate::draft_composer::NativeBacking) {
        let options = menu.models.iter().find(|row| row.model == model).expect("known menu model");
        let (spec, config) = options.configurations[configuration as usize];
        let native = &backing.configurations[&(model, spec, config)];
        let wanted = &backing.models[&model];
        let extra: BTreeSet<_> = options.additions.iter().chain(options.pools.iter()
            .flat_map(|&pool| menu.pools[pool as usize].1.iter()))
            .map(|&part| menu.typed_parts[part as usize].0).collect();
        let in_scope = |word| wanted.installed_words.contains(&word) || extra.contains(&word);
        self.part_scope = menu.typed_parts.iter().enumerate().filter_map(|(index, &(word, _))| {
            let ambiguous = index.checked_sub(1).and_then(|prior| menu.typed_parts.get(prior)).is_some_and(|row| row.0 == word)
                || menu.typed_parts.get(index + 1).is_some_and(|row| row.0 == word);
            (!ambiguous && in_scope(word)).then_some(index as u32)
        }).collect();
        let wear: BTreeSet<_> = ["bodywork", "engine", "interior", "wheels", "tires"].into_iter()
            .map(|part| game_hash(&format!("vehiclemod_cmn_wearstate_{part}_clean"))).collect();
        self.child_scope = backing.child_mounts.iter().enumerate().filter_map(|(index, (item, suffix))| {
            let bound = menu.item_bindings.binary_search_by_key(item, |row| row.0).ok()
                .is_some_and(|row| menu.item_bindings[row].1.iter().any(|&part| in_scope(menu.typed_parts[part as usize].0)));
            (suffix == "@registration" || wear.contains(item) || bound).then_some(index as u32)
        }).collect();
        self.draft = Some(Draft { menu_revision: backing.menu_revision, model, configuration,
            source_fingerprint: native.fingerprint, remove: Vec::new(), moves: Vec::new(), insert: Vec::new(),
            review_parts: Vec::new(), children: Vec::new(), review_children: Vec::new(), title: None,
            item: None, preset: None, group: Group::Unassigned });
        self.ranges.choose(range_choice::Selection::original(menu, backing, self.draft.as_ref().unwrap())
            .expect("selected native configuration exists"));
        self.import_review = false;
        self.title.clear();
        self.part = None;
        self.child = None;
        self.existing = None;
        self.review_part = false;
        self.review_child = false;
        self.position = 0;
        self.offset = 1;
        self.invalidate_preview();
    }

    #[cfg(test)]
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &Save, document: u64, location: Destination) {
        self.show_filtered(ui, save, document, location, &mut String::new());
    }

    pub(super) fn show_filtered(&mut self, ui: &mut egui::Ui, save: &Save, document: u64, location: Destination, query: &mut String) {
        self.bind(Binding { document, revision: save.revision(), location });
        let (menu, backing) = match draft_bridge::backing() {
            Ok(data) => data,
            Err(error) => { ui.label(error); return; }
        };
        self.open_vehicle_button(ui, menu, backing, query);
        if ui.button("Open packed configuration…").clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("Packed configuration", &["json"]).pick_file()
        {
            match self.import_packed(menu, backing, &path) {
                Ok(()) => query.clear(),
                Err(error) => {
                    self.invalidate_preview();
                    self.error = error;
                }
            }
        }
        self.show_model(ui, document, query, menu, backing);
        let Some(model) = self.model else {
            if !self.error.is_empty() { ui.label(&self.error); }
            return;
        };
        let active = &backing.models[&model];
        if !model_matches(active.title.as_deref().unwrap_or(&active.name), &active.name, &normalize_search(query)) {
            self.invalidate_preview();
            if ui.button("Clear search and resume draft").clicked() { query.clear(); }
            return;
        }
        let options = menu.models.iter().find(|row| row.model == model).expect("known menu model");
        let old_config = self.configuration;
        let config_label = |ordinal: u32| {
            configuration_label(model, options.configurations[ordinal as usize], backing)
        };
        let title = self.configuration.map_or_else(|| "Choose a configuration".into(), config_label);
        studio_ui::chooser(ui, ("native-draft-config", document, model), &title, if self.configuration.is_some() { "Configuration" } else { "" }, self.configuration.is_none(), |ui| {
            let mut done = false;
            studio_ui::tile_grid(ui, ("draft-configs", model), options.configurations.len(), 330., studio_ui::CHOICE_HEIGHT, 230., |ui, i, width| {
                let ordinal = i as u32;
                let title = config_label(ordinal);
                if studio_ui::choice_tile(ui, width, &title, "", "", self.configuration == Some(ordinal)).on_hover_text(&title).clicked() {
                    self.configuration = Some(ordinal);
                    done = true;
                }
            });
            done
        });
        let Some(configuration) = self.configuration else { return };
        if old_config != Some(configuration) || self.draft.is_none() {
            self.set_configuration(model, configuration, menu, backing);
        }
        let (spec, config) = options.configurations[configuration as usize];
        let native = &backing.configurations[&(model, spec, config)];
        let draft = self.draft.as_mut().expect("selected configuration creates a draft");
        let mut changed = ui.add(egui::TextEdit::singleline(&mut self.title).hint_text("Custom name (optional)")).changed();
        if changed { draft.title = (!self.title.trim().is_empty()).then(|| self.title.trim().to_owned()); }
        ui.collapsing("Vehicle identity", |ui| {
            let before = (draft.item, draft.preset, draft.group);
            let pick = |ui: &mut egui::Ui, id: &str, title: &str, detail: &str, rows: &[(String, bool)]| {
                let mut picked = None;
                studio_ui::chooser(ui, (id, document, model), title, detail, false, |ui| {
                    studio_ui::tile_grid(ui, (id, model), rows.len(), 220., studio_ui::CHOICE_HEIGHT, 175., |ui, i, width| {
                        if studio_ui::choice_tile(ui, width, &rows[i].0, "", "", rows[i].1).clicked() { picked = Some(i); }
                    });
                    picked.is_some()
                });
                picked
            };
            let shown = |id: Option<u32>, empty: &str| match id { None => empty.to_owned(), Some(0) => "No preset".to_owned(), Some(id) => format!("{id:08X}") };
            let items: Vec<_> = std::iter::once(None).chain(backing.models[&model].item_choices.iter().map(|&item| Some(item))).collect();
            let rows: Vec<_> = items.iter().map(|&item| (item.map_or_else(|| "Factory inventory item".into(), |item| format!("{item:08X}")), item == draft.item)).collect();
            if let Some(i) = pick(ui, "native-draft-item", &draft.item.map_or_else(|| "Factory inventory item".into(), |item| format!("{item:08X}")), "Inventory item", &rows) { draft.item = items[i]; }
            let presets: Vec<_> = [None, Some(0)].into_iter().chain(options.configurations.iter().map(|&(_, key)| Some(key))).collect();
            let rows: Vec<_> = presets.iter().map(|&id| (shown(id, "Factory preset"), id == draft.preset)).collect();
            if let Some(i) = pick(ui, "native-draft-preset", &shown(draft.preset, "Factory preset"), "Preset", &rows) { draft.preset = presets[i]; }
            const GROUPS: [(Group, &str); 5] = [(Group::Unassigned, "No category"), (Group::Stock, "Stock models"),
                (Group::Special, "Special vehicles"), (Group::PoliceAndEmergency, "Police and emergency"),
                (Group::MissionAndStandout, "Mission and standout builds")];
            let label = GROUPS.iter().find(|(value, _)| *value == draft.group).map_or("No category", |row| row.1);
            let rows: Vec<_> = GROUPS.iter().map(|&(value, label)| (label.to_owned(), value == draft.group)).collect();
            if let Some(i) = pick(ui, "native-draft-group", label, "Category", &rows) { draft.group = GROUPS[i].0; }
            changed |= before != (draft.item, draft.preset, draft.group);
        });
        let _ = draft;
        if changed { self.invalidate_preview(); }
        ui.checkbox(&mut self.advanced, "Show globally typed choices for individual review");
        if ui.checkbox(&mut self.use_ranges, "Arrange ordered native ranges").changed() { self.invalidate_preview(); }
        if self.use_ranges {
            ui.collapsing("Ordered native ranges", |ui| {
                if self.ranges.show(ui, menu, backing, &self.part_scope) { self.invalidate_preview(); }
                if ui.button("Save part order only…").on_hover_text("Excludes fitted equipment, category, inventory item and preset.").clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("Packed configuration", &["json"])
                        .set_file_name("packed-configuration.json").save_file()
                {
                    match self.export_packed(menu, backing, &path) {
                        Ok(()) => self.error.clear(),
                        Err(error) => self.error = error,
                    }
                }
            });
        } else {
            ui.collapsing("Ordered parts", |ui| self.show_parts(ui, menu, &native.ordered_words));
        }
        ui.collapsing("Fitted equipment", |ui| self.show_children(ui, backing));
        if self.review_vehicle(ui, menu, backing) && ui.button("Review composed vehicle").clicked() {
            let selected = self.resolved_draft(menu, backing);
            match selected.and_then(|draft| draft_bridge::PreparedDraft::from_document_choice(save, document, &draft)) {
                Ok(draft) => {
                    self.prepared = Some(draft);
                    self.preview_version = self.preview_version.wrapping_add(1);
                    self.error.clear();
                }
                Err(error) => { self.prepared = None; self.error = error; }
            }
        }
        if let Some(prepared) = &self.prepared {
            let recipe = prepared.recipe_view();
            ui.strong(&recipe.title);
            ui.label(format!("{} ordered components · {} fitted items", recipe.parts.len(), recipe.children.len()));
            ui.collapsing("Review component order", |ui| {
                egui::ScrollArea::vertical().id_salt("composed-order-review").max_height(175.).show(ui, |ui| {
                    for (index, &word) in recipe.parts.iter().enumerate() {
                        ui.label(format!("{index} · {}", part_label(word)));
                    }
                });
            });
            ui.collapsing("Review fitted items and identity", |ui| {
                ui.label(format!("{} · item {:08X} · preset {:08X}", recipe.name, recipe.item, recipe.preset));
                if !recipe.group.is_empty() {
                    ui.label(&recipe.group);
                }
                egui::ScrollArea::vertical().id_salt("composed-fitted-review").max_height(175.).show(ui, |ui| {
                    for (index, &(item, mount)) in recipe.children.iter().enumerate() {
                        let label = assembly::fitted_label(&recipe.name, item, mount)
                            .map_or_else(|| format!("Mount {mount:08X}"), |label| format!("{label} · {mount:08X}"));
                        ui.label(format!("{} · {}", recipe.child_offset(index), fitted_choice_label(item, &label)));
                    }
                });
            });
        }
        if !self.error.is_empty() { ui.label(&self.error); }
    }

    fn resolved_draft(&self, menu: &crate::draft_composer::menu::SourceMenus,
                      backing: &crate::draft_composer::NativeBacking) -> Result<Draft, String> {
        let draft = self.draft.as_ref().ok_or("Choose a starting configuration")?;
        if !self.use_ranges { return Ok(draft.clone()); }
        let selection = self.ranges.selection.as_ref().ok_or("Choose an ordered packed configuration")?;
        selection.lower(menu, backing, draft).map(|(draft, _)| draft)
    }

    fn import_packed(&mut self, menu: &crate::draft_composer::menu::SourceMenus, backing: &crate::draft_composer::NativeBacking,
                     path: &std::path::Path) -> Result<(), String> {
        let stored = range_choice::Stored::read(path)?;
        let selected = &stored.packed;
        range_choice::configuration(menu, backing, selected.model, selected.configuration)?;
        let mut reset = Self { binding: self.binding, model: Some(selected.model), configuration: Some(selected.configuration),
                              use_ranges: true, offset: 1, ..Self::default() };
        reset.set_configuration(selected.model, selected.configuration, menu, backing);
        reset.title = stored.label;
        reset.draft.as_mut().unwrap().title = (!reset.title.trim().is_empty()).then(|| reset.title.trim().to_owned());
        reset.ranges.choose(stored.packed);
        let choice = reset.resolved_draft(menu, backing)?;
        crate::draft_composer::compose(menu, backing, &choice).map_err(|problem| format!("Invalid packed configuration: {problem:?}"))?;
        reset.import_review = true;
        *self = reset;
        Ok(())
    }

    fn export_packed(&self, menu: &crate::draft_composer::menu::SourceMenus, backing: &crate::draft_composer::NativeBacking,
                     path: &std::path::Path) -> Result<(), String> {
        let mut draft = self.resolved_draft(menu, backing)?;
        draft.children.clear();
        draft.review_children.clear();
        draft.item = None;
        draft.preset = None;
        draft.group = Group::Unassigned;
        crate::draft_composer::compose(menu, backing, &draft).map_err(|problem| format!("Invalid packed configuration: {problem:?}"))?;
        let selection = self.ranges.selection.clone().ok_or("Choose a packed configuration first")?;
        range_choice::Stored::new(self.title.clone(), selection).write(path)
    }

    fn show_parts(&mut self, ui: &mut egui::Ui, menu: &crate::draft_composer::menu::SourceMenus, base: &[u32]) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.operation, PartOperation::Remove, "Omit");
            ui.selectable_value(&mut self.operation, PartOperation::Move, "Move");
            ui.selectable_value(&mut self.operation, PartOperation::Add, "Insert");
        });
        if self.operation != PartOperation::Remove {
            ui.add(egui::DragValue::new(&mut self.position).range(0..=u32::MAX).prefix("Final index "));
        }
        ui.add(egui::TextEdit::singleline(&mut self.part_query).hint_text("Filter parts by label or ID"));
        let needle = self.part_query.trim().to_lowercase();
        let old = self.part;
        if self.operation == PartOperation::Add {
            let title = self.part.map_or_else(|| "Choose a typed part".into(), |i| part_label(menu.typed_parts[i as usize].0));
            studio_ui::chooser(ui, "native-draft-part-add", &title, "", false, |ui| {
                browse_options(ui, &mut self.part, &self.part_scope, self.advanced, menu.typed_parts.len(), &needle, |ordinal| {
                    let (word, slot) = menu.typed_parts[ordinal as usize];
                    format!("{} · slot {:08X}", part_label(word), menu.slots[slot as usize])
                })
            });
            if old != self.part { self.review_part = false; }
            if self.part.is_some_and(|ordinal| !self.part_scope.contains(&ordinal)) {
                ui.checkbox(&mut self.review_part, "Review this exact typed part choice");
            }
        } else {
            let title = self.existing.map_or_else(|| "Choose an installed part".into(), |i| part_label(base[i as usize]));
            studio_ui::chooser(ui, "native-draft-part-existing", &title, "", false, |ui| {
                let all = (0..base.len() as u32).collect();
                browse_options(ui, &mut self.existing, &all, true, base.len(), &needle, |i| format!("{i} · {}", part_label(base[i as usize])))
            });
        }
        let can_stage = if self.operation == PartOperation::Add {
            self.part.is_some_and(|ordinal| self.part_scope.contains(&ordinal) || self.advanced && self.review_part)
        } else { self.existing.is_some() };
        let mut edited = false;
        let draft = self.draft.as_mut().unwrap();
        if ui.add_enabled(can_stage, egui::Button::new("Queue part choice")).clicked() {
            match self.operation {
                PartOperation::Remove => draft.remove.push(self.existing.unwrap()),
                PartOperation::Move => draft.moves.push((self.position, self.existing.unwrap())),
                PartOperation::Add => {
                    let ordinal = self.part.unwrap();
                    draft.insert.push((self.position, PartChoice::Typed(ordinal)));
                    if !self.part_scope.contains(&ordinal) { draft.review_parts.push(ordinal); }
                    self.review_part = false;
                }
            }
            edited = true;
        }
        let count = draft.remove.len() + draft.moves.len() + draft.insert.len();
        if count != 0 {
            ui.label(format!("{count} queued part choices"));
            let mut drop_row = None;
            egui::ScrollArea::vertical().id_salt("queued-native-draft-parts").max_height(180.0).show(ui, |ui| {
                for (i, &ordinal) in draft.remove.iter().enumerate() {
                    if queue_row(ui, format!("Omit {}", part_label(base[ordinal as usize]))) {
                        drop_row = Some(QueuedEdit::Omit(i));
                    }
                }
                for (i, &(position, ordinal)) in draft.moves.iter().enumerate() {
                    if queue_row(ui, format!("Move {} to {position}", part_label(base[ordinal as usize]))) {
                        drop_row = Some(QueuedEdit::Move(i));
                    }
                }
                for (i, &(position, choice)) in draft.insert.iter().enumerate() {
                    let label = match choice {
                        PartChoice::Typed(ordinal) => {
                            let (word, slot) = menu.typed_parts[ordinal as usize];
                            format!("{} · slot {:08X}", part_label(word), menu.slots[slot as usize])
                        }
                        PartChoice::SameModelConfig { configuration, position: source } =>
                            format!("Configuration {configuration} · part {source}"),
                    };
                    if queue_row(ui, format!("Insert at {position} · {label}")) {
                        drop_row = Some(QueuedEdit::Insert(i));
                    }
                }
            });
            if let Some(edit) = drop_row {
                unqueue(draft, edit);
                edited = true;
            }
            if ui.button("Clear queued part choices").clicked() {
                draft.remove.clear(); draft.moves.clear(); draft.insert.clear(); draft.review_parts.clear();
                edited = true;
            }
        }
        if edited { self.invalidate_preview(); }
    }

    fn show_children(&mut self, ui: &mut egui::Ui, backing: &crate::draft_composer::NativeBacking) {
        ui.add(egui::TextEdit::singleline(&mut self.child_query).hint_text("Filter by mount or item ID"));
        let needle = self.child_query.trim().to_lowercase();
        let old = self.child;
        let title = self.child.map_or_else(|| "Choose a fitted item".into(), |i| {
            let (item, mount) = &backing.child_mounts[i as usize];
            fitted_choice_label(*item, mount)
        });
        studio_ui::chooser(ui, "native-draft-child", &title, "", false, |ui| {
            browse_options(ui, &mut self.child, &self.child_scope, self.advanced, backing.child_mounts.len(), &needle, |ordinal| {
                let (item, mount) = &backing.child_mounts[ordinal as usize];
                fitted_choice_label(*item, mount)
            })
        });
        if old != self.child { self.review_child = false; }
        if self.child.is_some_and(|ordinal| !self.child_scope.contains(&ordinal)) {
            ui.checkbox(&mut self.review_child, "Review this item without receiving-model evidence");
        }
        ui.add(egui::DragValue::new(&mut self.offset).range(1..=u32::MAX).prefix("Relative offset "));
        let can_stage = self.child.is_some_and(|ordinal| self.child_scope.contains(&ordinal) || self.advanced && self.review_child);
        let draft = self.draft.as_mut().unwrap();
        let mut edited = false;
        if ui.add_enabled(can_stage, egui::Button::new("Queue fitted item")).clicked() {
            let ordinal = self.child.unwrap();
            draft.children.push((ordinal, self.offset));
            if !self.child_scope.contains(&ordinal) { draft.review_children.push(ordinal); }
            self.offset = self.offset.saturating_add(1);
            self.review_child = false;
            edited = true;
        }
        if ui.button("Use clean wear set").clicked() {
            draft.children.clear(); draft.review_children.clear();
            for (index, part) in ["bodywork", "engine", "interior", "wheels", "tires"].into_iter().enumerate() {
                let item = game_hash(&format!("vehiclemod_cmn_wearstate_{part}_clean"));
                if let Ok(choice) = backing.child_mounts.binary_search_by_key(&item, |&(id, _)| id) {
                    draft.children.push((choice as u32, index as u32 + 1));
                }
            }
            self.offset = 6;
            edited = true;
        }
        if !draft.children.is_empty() {
            let mut drop_row = None;
            egui::ScrollArea::vertical().id_salt("queued-native-fitted").max_height(180.0).show(ui, |ui| {
                for (i, &(ordinal, offset)) in draft.children.iter().enumerate() {
                    let (item, mount) = &backing.child_mounts[ordinal as usize];
                    if queue_row(ui, format!("{offset} · {}", fitted_choice_label(*item, mount))) {
                        drop_row = Some(QueuedEdit::Fitted(i));
                    }
                }
            });
            if let Some(edit) = drop_row {
                unqueue(draft, edit);
                edited = true;
            }
            if ui.button("Clear fitted item choices").clicked() {
                draft.children.clear(); draft.review_children.clear(); self.offset = 1; edited = true;
            }
        }
        if edited { self.invalidate_preview(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_lists_late_choices_and_keeps_model_scope() {
        let ids = (0..182).step_by(2).collect();
        let label = |id| format!("Part {id} · slot {id:08X}");
        assert_eq!(matching_options(182, &ids, false, "", &label).len(), 91);
        assert_eq!(matching_options(182, &ids, true, "", &label).len(), 182);
        assert_eq!(matching_options(182, &ids, true, "slot 000000b5", &label), [181]);
        assert!(matching_options(182, &ids, false, "slot 000000b5", &label).is_empty());
        assert_eq!(matching_options(182, &ids, false, "part 180", &label), [180]);
    }

    #[test]
    fn typed_named_search_exposes_exact_choices_without_widening_model_scope() {
        let (menu, _) = draft_bridge::backing().unwrap();
        let labels: HashMap<u32, String> = serde_json::from_str(include_str!(
            "../assets/garage-component-labels.json"
        )).unwrap();
        let (index, word, label) = menu.typed_parts.iter().enumerate().find_map(|(index, &(word, _))| {
            let name = labels.get(&word)?;
            (mounts::record_word_name(word).is_none() && equipment::record_word_name(word) == name)
                .then_some((index as u32, word, name))
        }).expect("a typed component with a searchable native technical name");
        let rendered = |ordinal: u32| part_label(menu.typed_parts[ordinal as usize].0);
        let query = label.to_lowercase().replace('_', " ");
        assert!(rendered(index).contains(&format!("{word:08X}")));
        assert_eq!(matching_options(menu.typed_parts.len(), &BTreeSet::from([index]), false, &query, &rendered), [index]);
        assert!(matching_options(menu.typed_parts.len(), &BTreeSet::new(), false, &query, &rendered).is_empty());
        assert!(matching_options(menu.typed_parts.len(), &BTreeSet::new(), true, &query, &rendered).contains(&index));
    }

    #[test]
    fn single_choice_removal_keeps_other_positions_and_reviews() {
        let (menu, backing) = draft_bridge::backing().unwrap();
        let mut picker = Picker::default();
        picker.set_configuration(game_hash("coquette4"), 0, menu, backing);
        let draft = picker.draft.as_mut().unwrap();
        draft.remove = vec![2, 7];
        draft.moves = vec![(3, 1), (9, 4)];
        draft.insert = vec![(2, PartChoice::Typed(10)), (6, PartChoice::Typed(20))];
        draft.review_parts = vec![20, 10];
        draft.children = vec![(1, 2), (2, 6)];
        draft.review_children = vec![1, 2];
        unqueue(draft, QueuedEdit::Omit(1));
        unqueue(draft, QueuedEdit::Move(0));
        unqueue(draft, QueuedEdit::Insert(0));
        unqueue(draft, QueuedEdit::Fitted(1));
        assert_eq!(draft.remove, [2]);
        assert_eq!(draft.moves, [(9, 4)]);
        assert!(matches!(draft.insert.as_slice(), [(6, PartChoice::Typed(20))]));
        assert_eq!(draft.review_parts, [20]);
        assert_eq!(draft.children, [(1, 2)]);
        assert_eq!(draft.review_children, [1]);
        unqueue(draft, QueuedEdit::Insert(0));
        unqueue(draft, QueuedEdit::Fitted(0));
        assert!(draft.review_parts.is_empty() && draft.review_children.is_empty());
    }

    #[test]
    fn selected_configuration_preview_cannot_cross_destinations_or_documents() {
        let save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let inventory = Inventory::parse(&save).unwrap();
        let spaces = choices(&save, &inventory).unwrap().spaces;
        let location = Destination::Add(spaces[0]);
        let binding = Binding { document: 5, revision: save.revision(), location };
        let (menu, backing) = draft_bridge::backing().unwrap();
        let model = game_hash("coquette4");
        let row = menu.models.iter().find(|row| row.model == model).unwrap();
        let configuration = row.configurations.iter().position(|&(_, key)| key == 0xa5088879).unwrap() as u32;
        let mut picker = Picker::default();
        picker.bind(binding);
        picker.model = Some(model);
        picker.configuration = Some(configuration);
        picker.set_configuration(model, configuration, menu, backing);
        picker.prepared = Some(draft_bridge::PreparedDraft::from_document_choice(&save, 5, picker.draft.as_ref().unwrap()).unwrap());
        let context = egui::Context::default();
        let _ = context.run(egui::RawInput::default(), |context| {
            egui::CentralPanel::default().show(context, |ui| picker.show(ui, &save, 5, location));
        });
        assert!(picker.prepared(&save, 5, location).is_some());
        assert!(picker.prepared(&save, 6, location).is_none());
        let mut query = "ambulance2".to_owned();
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| picker.show_filtered(ui, &save, 5, location, &mut query));
        });
        assert!(picker.prepared(&save, 5, location).is_none());
        assert_eq!(picker.configuration, Some(configuration));
        assert_eq!(picker.draft.as_ref().unwrap().model, model);
        let other = Destination::Replace { space: spaces[0], guid: 17, key: 32 };
        assert!(picker.prepared(&save, 5, other).is_none());
        picker.bind(Binding { location: other, ..binding });
        assert!(picker.configuration.is_none() && picker.prepared.is_none());
    }
}

pub(super) fn packed_source(path: &std::path::Path, model: u32) -> Result<Vec<u32>, String> {
    let (menu, backing) = draft_bridge::backing()?;
    let mut picker = Picker::default();
    picker.import_packed(menu, backing, path)?;
    let draft = picker.resolved_draft(menu, backing)?;
    if draft.model != model {
        return Err("Choose a configuration for this model.".into());
    }
    let recipe = crate::draft_composer::compose(menu, backing, &draft)
        .map_err(|_| "Invalid configuration.".to_string())?;
    Ok(recipe.parts)
}

pub(super) fn model_matches(title: &str, engine_name: &str, query: &str) -> bool {
    let title = normalize_search(title);
    query.split_whitespace().all(|term| title.contains(term) || engine_name.contains(term))
}

#[test]
fn native_model_search_preserves_dorado_years_and_distinguishes_both_ambulances() {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let find = |query: &str| {
        let query = normalize_search(query);
        menu.models.iter().filter_map(|choice| {
            let model = &backing.models[&choice.model];
            let title = model.title.as_deref().unwrap_or(&model.name);
            model_matches(title, &model.name, &query).then_some((title, model.name.as_str()))
        }).collect::<Vec<_>>()
    };
    let vans = find("Ambulance").into_iter().filter(|(title, _)| *title == "Ambulance").collect::<Vec<_>>();
    assert_eq!(vans.len(), 2);
    assert!(vans.iter().any(|(_, name)| *name == "ambulance"));
    assert!(vans.iter().any(|(_, name)| *name == "ambulance2"));
    assert_eq!(find("ambulance2"), [("Ambulance", "ambulance2")]);
    assert_eq!(find("DORADO ’00"), [("Dorado '00", "dorado")]);
    assert_eq!(find("Dorado '00"), [("Dorado '00", "dorado")]);
}

pub(super) fn model_label(model: &crate::draft_composer::NativeModel) -> String {
    match &model.title {
        Some(name) => format!("{name} · {}", model.name),
        _ => model.title.clone().unwrap_or_else(|| model.name.clone()),
    }
}

pub(super) fn matching_models(query: &str, menu: &crate::draft_composer::menu::SourceMenus,
                   backing: &crate::draft_composer::NativeBacking) -> Vec<u32> {
    let query = normalize_search(query);
    menu.models.iter().filter_map(|row| {
        let model = &backing.models[&row.model];
        model_matches(model.title.as_deref().unwrap_or(&model.name), &model.name, &query).then_some(row.model)
    }).collect()
}

pub(super) fn has_match(query: &str) -> bool {
    draft_bridge::backing().is_ok_and(|(menu, backing)| !matching_models(query, menu, backing).is_empty())
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum BuildTab {
    #[default]
    Ready,
    Configuration,
    Emergency,
    Local,
}

pub(super) fn search_bar(
    ui: &mut egui::Ui, query: &mut String, tab: &mut BuildTab, can_compose: bool,
) {
    ui.horizontal_wrapped(|ui| {
        crate::studio_ui::search_field(ui, query, "Find a vehicle…", 290.);
        ui.selectable_value(tab, BuildTab::Ready, "Ready builds");
        let label = if query.trim().is_empty() {
            "Configurations".to_owned()
        } else if let Ok((menu, backing)) = draft_bridge::backing() {
            match matching_models(query, menu, backing).len() {
                1 => "Configurations · 1 model".to_owned(),
                n => format!("Configurations · {n} models"),
            }
        } else {
            "Configurations".to_owned()
        };
        if can_compose {
            ui.selectable_value(tab, BuildTab::Configuration, label);
        } else if *tab == BuildTab::Configuration {
            *tab = BuildTab::Ready;
        }
        ui.selectable_value(tab, BuildTab::Emergency, "Native emergency");
        ui.selectable_value(tab, BuildTab::Local, "Local builds");
    });
}


#[cfg(test)]
pub(super) fn write_oracle_pane_config(model: u32, words: &[u32], path: &std::path::Path) -> Result<(), String> {
    let (menu, backing) = draft_bridge::backing()?;
    let mut picker = Picker::default();
    picker.set_configuration(model,0,menu,backing);
    let mut selection = picker.ranges.selection.clone().ok_or("Missing typed pane source")?;
    let model_menu = menu.models.iter().find(|row| row.model == model).ok_or("Missing model")?;
    let native_scope = &backing.models[&model].installed_words;
    let extra: std::collections::BTreeSet<_> = model_menu.additions.iter().chain(model_menu.pools.iter()
        .flat_map(|&pool| menu.pools[pool as usize].1.iter())).map(|&ord| menu.typed_parts[ord as usize].0).collect();
    selection.pieces.clear();
    for &word in words {
        let mut typed = menu.typed_parts.iter().enumerate().filter(|(_,row)| row.0 == word);
        let Some((at,_)) = typed.next() else { return Err(format!("Pane {word:08X} has no native type.")) };
        if typed.next().is_some() || !(native_scope.contains(&word) || extra.contains(&word)) {
            selection.reviews.push(at as u32);
        }
        selection.pieces.push(range_choice::Piece::Part(range_choice::TypedChoice { part: at as u32 }));
    }
    range_choice::Stored::new("Test pane profile".into(),selection).write(path)
}

