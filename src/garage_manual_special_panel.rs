use super::*;

#[derive(Default)]
pub(in crate::garage) struct Panel {
    model: u32,
    draft: Option<BuildDraft>,
    review: Option<(BuildDraft, Result<ReviewedBuild, String>)>,
    approved: bool,
    drafts: Option<Result<DraftLibrary, String>>,
    donor_selection: Option<(u64, u64)>,
    message: String,
    find: String,
    filter_slot: String,
    experimental_parts: bool,
    first: usize,
    last: usize,
    before: usize,
    bulk_parts: String,
    fitted: FittedEditor,
    copy_source: Option<(u32, u32)>,
    copy_first: usize,
    copy_last: usize,
    destination: Option<Space>,
    destination_revision: Option<u64>,
    replace_target: Option<(u64, u64)>,
    replace_confirmed: bool,
}

fn hex(text: &str) -> Option<u32> {
    let number = text
        .trim()
        .strip_prefix("0x")
        .or_else(|| text.trim().strip_prefix("0X"))
        .unwrap_or(text.trim());
    (number.len() <= 8)
        .then(|| u32::from_str_radix(number, 16).ok())
        .flatten()
        .filter(|&word| word != 0)
}

fn parts_input(text: &str) -> Result<Vec<u32>, String> {
    text.split(|char: char| char.is_ascii_whitespace() || char == ',')
        .filter(|value| !value.is_empty())
        .map(|value| hex(value).ok_or_else(|| format!("Invalid component ID {value}.")))
        .collect()
}

fn equipment_input(text: &str) -> Result<Vec<Attachment>, String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let offset = fields
                .next()
                .and_then(|value| value.parse::<usize>().ok())
                .ok_or("Enter an attachment offset.")?;
            let item = fields
                .next()
                .and_then(hex)
                .ok_or("Enter a native equipment ID.")?;
            let equipped = fields
                .next()
                .unwrap_or("false")
                .parse::<bool>()
                .map_err(|_| "Use true or false for equipped.")?;
            if fields.next().is_some() {
                return Err("Use one attachment per line.".into());
            }
            Ok(Attachment {
                offset,
                item,
                equipped,
            })
        })
        .collect()
}

#[derive(Default)]
struct FittedEditor {
    query: String,
    experimental: bool,
    buffer: String,
    offset: usize,
}

impl FittedEditor {
    fn free_after(equipment: &[Attachment], after: usize) -> Option<usize> {
        (1..=31)
            .filter(|offset| !equipment.iter().any(|row| row.offset == *offset))
            .min_by_key(|offset| (*offset <= after, *offset))
    }

    fn sync_offset(&mut self, equipment: &[Attachment]) {
        let last = equipment.iter().map(|row| row.offset).max().unwrap_or(0);
        self.offset = Self::free_after(equipment, last).unwrap_or(31);
    }

    fn evidence(model: &Model, parts: &[u32], item: u32) -> Option<&'static str> {
        match model.children.iter().find(|child| child.item == item) {
            None => Some("Model fit unverified"),
            Some(child)
                if !child.associated_words.is_empty()
                    && !child
                        .associated_words
                        .iter()
                        .any(|word| parts.contains(word)) =>
            {
                Some("Associated packed part absent")
            }
            Some(_) => None,
        }
    }

    fn mount_free(draft: &BuildDraft, mount: &str) -> bool {
        !draft.equipment.iter().any(|row| {
            natives()
                .equipment
                .get(&row.item)
                .is_some_and(|(_, fitted)| fitted == mount)
        })
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        model: &Model,
        draft: &mut BuildDraft,
        message: &mut String,
    ) {
        egui::CollapsingHeader::new(format!("Fitted equipment · {}", draft.equipment.len()))
            .id_salt("manual-special-fitted-equipment")
            .show(ui, |ui| {
                let before = draft.equipment.clone();
                let mut remove = None;
                egui::ScrollArea::vertical().id_salt("manual-fitted-rows").max_height(165.).show(
                    ui,
                    |ui| {
                        let mut occurrences = HashMap::new();
                        for (index, row) in draft.equipment.iter_mut().enumerate() {
                            let occurrence = occurrences.entry(row.item).or_insert(0);
                            let row_id = (row.item, *occurrence);
                            *occurrence += 1;
                            ui.push_id(row_id, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(&mut row.offset).range(1..=31).prefix("Offset "));
                                    let entry = natives().equipment.get(&row.item);
                                    let (label,mount) = entry
                                        .map_or(("Unknown equipment","Unknown mount"), |(label,mount)| (label.as_str(),mount.as_str()));
                                    ui.label(format!("{label} · {mount} · {:08X}", row.item));
                                    ui.checkbox(&mut row.equipped,"Equipped");
                                    if let Some(status) = Self::evidence(model,&draft.parts,row.item) {
                                        ui.weak(status);
                                    }
                                    if ui.small_button("Remove").clicked() { remove = Some(index); }
                                });
                            });
                        }
                    },
                );
                if let Some(index) = remove { draft.equipment.remove(index); }
                if ui.add_enabled(!draft.equipment.is_empty(),egui::Button::new("Clear fitted equipment")).clicked() {
                    draft.equipment.clear();
                }
                if draft.equipment != before {
                    draft.equipment.sort_by_key(|row| row.offset);
                    self.sync_offset(&draft.equipment);
                    message.clear();
                }

                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::DragValue::new(&mut self.offset).range(1..=31).prefix("Next offset "));
                    if ui.button("Skip offset").clicked()
                        && let Some(offset) = Self::free_after(&draft.equipment,self.offset)
                    {
                        self.offset = offset;
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Find fitted equipment by name, mount, or ID"));
                ui.checkbox(&mut self.experimental,"Show experimental equipment");
                let needle = self.query.trim().to_lowercase();
                let scoped: HashSet<_> = model.children.iter().map(|row| row.item).collect();
                let mut matching: Vec<_> = natives().equipment.iter().filter(|(item,(label,mount))| {
                    mount != "@registration" && (self.experimental || scoped.contains(*item))
                        && (label.to_lowercase().contains(&needle) || mount.to_lowercase().contains(&needle)
                            || format!("{item:08x}").contains(&needle))
                }).collect();
                matching.sort_by(|left, right| {
                    let (left_id, (left_label, left_mount)) = *left;
                    let (right_id, (right_label, right_mount)) = *right;
                    (!scoped.contains(left_id), left_mount, left_label)
                        .cmp(&(!scoped.contains(right_id), right_mount, right_label))
                });
                if matching.is_empty() {
                    ui.weak("No fitted choices match this search.");
                }
                let offset_free = !draft.equipment.iter().any(|row| row.offset == self.offset);
                if !offset_free {
                    ui.weak("Choose an available relative offset.");
                }
                let mut chosen = None;
                let height = ui.text_style_height(&egui::TextStyle::Body);
                egui::ScrollArea::vertical().id_salt("manual-fitted-choices").max_height(135.).show_rows(
                    ui, height, matching.len(), |ui, range| {
                        for index in range {
                            let (&item,(label,mount)) = matching[index];
                            let mut label = format!("Fit {label} · {mount} · {item:08X}");
                            if let Some(evidence) = Self::evidence(model,&draft.parts,item) {
                                label.push_str(" · ");
                                label.push_str(evidence);
                            }
                            if ui.add_enabled(offset_free && Self::mount_free(draft,mount),egui::Button::new(label))
                                .clicked()
                            {
                                chosen = Some(item);
                            }
                        }
                    },
                );
                if let Some(item) = chosen {
                    let offset = self.offset;
                    let index = draft.equipment.partition_point(|row| row.offset < offset);
                    draft.equipment.insert(index,Attachment { offset, item, equipped:false });
                    self.offset = Self::free_after(&draft.equipment,offset).unwrap_or(31);
                    message.clear();
                }

                ui.collapsing("Paste or copy fitted IDs", |ui| {
                    ui.weak("Enter one row as offset, item ID, and true or false for the equipped state.");
                    ui.add(egui::TextEdit::multiline(&mut self.buffer).desired_rows(4).hint_text("1  12345678  false"));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Copy fitted list").clicked() {
                            self.buffer = draft.equipment.iter()
                                .map(|row| format!("{} {:08X} {}",row.offset,row.item,row.equipped))
                                .collect::<Vec<_>>().join("\n");
                        }
                        if ui.button("Use fitted list").clicked() {
                            match equipment_input(&self.buffer) {
                                Ok(rows) => {
                                    draft.equipment = rows;
                                    self.sync_offset(&draft.equipment);
                                    message.clear();
                                }
                                Err(error) => *message = error,
                            }
                        }
                    });
                });
            });
    }
}

impl Panel {
    fn clear_review(&mut self) {
        self.review = None;
        self.approved = false;
        self.replace_confirmed = false;
    }

    pub(super) fn select(&mut self, draft: BuildDraft) {
        self.model = draft.model;
        self.first = 1;
        self.last = 0;
        self.before = 1;
        self.fitted = FittedEditor::default();
        self.fitted.sync_offset(&draft.equipment);
        self.copy_source = None;
        self.bulk_parts.clear();
        self.experimental_parts = false;
        self.draft = Some(draft);
        self.clear_review();
    }

    pub(in crate::garage::stock) fn clear_destination_confirmation(&mut self) {
        self.replace_confirmed = false;
    }

    fn matches(row: &Model, query: &str) -> bool {
        draft_picker::model_matches(&row.label, &row.name, query)
    }

    fn drafts(&mut self, ui: &mut egui::Ui, query: &str) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Read local drafts").clicked() {
                self.drafts = Some(settings_path().and_then(|path| DraftLibrary::read(&path)));
            }
            if ui
                .add_enabled(
                    self.draft.is_some(),
                    egui::Button::new("Save as new local draft"),
                )
                .clicked()
                && let Some(draft) = &self.draft
            {
                match settings_path().and_then(|path| DraftLibrary::store_new(&path, draft)) {
                    Ok(()) => {
                        self.message = "Saved local draft.".into();
                        self.drafts =
                            Some(settings_path().and_then(|path| DraftLibrary::read(&path)));
                    }
                    Err(error) => self.message = error,
                }
            }
        });
        if let Some(drafts) = &self.drafts {
            match drafts {
                Err(error) => {
                    ui.label(error);
                }
                Ok(library) => {
                    let mut selected = None;
                    ui.collapsing("Local drafts", |ui| {
                        for (title, draft) in library.drafts.iter().filter(|(title, draft)| {
                            model(draft.model).is_some_and(|row| Self::matches(row, query))
                                || normalize_search(title).contains(query)
                        }) {
                            if ui.button(title).clicked() {
                                selected = Some(draft.clone());
                            }
                        }
                    });
                    if let Some(draft) = selected {
                        self.select(draft);
                        self.message = "Loaded local draft.".into();
                    }
                }
            }
        }
    }

    fn import_donor(&mut self, save: &Save, car: &Car) {
        let Some(model) = model(car.model) else { return };
        let title = format!("{} · local build", model.label);
        match super::donor::import(save, car, &title) {
            Ok(draft) => {
                self.select(draft);
                self.message = "Parked vehicle imported. Review the draft before applying or saving it.".into();
            }
            Err(error) => self.message = error,
        }
    }

    fn donor_picker(&mut self, ui: &mut egui::Ui, save: &Save, cars: &[Car], query: &str) {
        ui.collapsing("Import a parked vehicle", |ui| {
            let revision = save.revision();
            if self.donor_selection.is_some_and(|(old, _)| old != revision) {
                self.donor_selection = None;
            }
            let eligible: Vec<_> = cars.iter().filter(|car| model(car.model).is_some_and(|row| Self::matches(row, query))).collect();
            if eligible.is_empty() {
                ui.weak("No parked vehicle in this draft has the Manual Special catalog.");
                return;
            }
            let selected = self.donor_selection
                .and_then(|(_, guid)| eligible.iter().find(|car| car.guid == guid).copied());
            egui::ComboBox::from_id_salt("manual-special-donor")
                .selected_text(selected.map_or("Choose a parked vehicle", |car| car.title.as_str()))
                .show_ui(ui, |ui| {
                    for car in &eligible {
                        ui.selectable_value(&mut self.donor_selection, Some((revision, car.guid)),
                            format!("{} · {} · spot {}", car.title, car.record.plate(), car.spot + 1));
                    }
                });
            if ui.add_enabled(self.donor_selection.is_some(), egui::Button::new("Import parked build")).clicked()
                && let Some((_, guid)) = self.donor_selection
                && let Some(car) = eligible.into_iter().find(|car| car.guid == guid)
            {
                self.import_donor(save, car);
            }
            ui.weak("Import reads the fitted parts. Saving a named local draft is a separate step.");
        });
    }

    fn show_builder(&mut self, ui: &mut egui::Ui, query: &str) -> bool {
        self.drafts(ui, query);
        let mut selected_model = self.model;
        egui::ComboBox::from_id_salt("manual-special-model")
            .selected_text(model(self.model).map_or("Choose a vehicle", |row| &row.label))
            .show_ui(ui, |ui| {
                for row in natives().models.iter().filter(|row| Self::matches(row, query)) {
                    ui.selectable_value(&mut selected_model, row.model, &row.label);
                }
            });
        if selected_model != self.model {
            self.model = selected_model;
            self.draft = None;
            self.clear_review();
        }
        let Some(model) = model(self.model) else {
            return false;
        };
        if !query.is_empty() && !Self::matches(model, query)
            && !self.draft.as_ref().is_some_and(|draft| normalize_search(&draft.title).contains(query))
        {
            ui.weak("The current draft is outside this search.");
            self.clear_review();
            return false;
        }
        let current = self
            .draft
            .as_ref()
            .map(|draft| (draft.spec, draft.configuration));
        let mut selected = current;
        let caption = model
            .configurations
            .iter()
            .find(|source| Some((source.spec, source.config)) == current)
            .map_or("Choose a native configuration", |source| &source.label);
        egui::ComboBox::from_id_salt("manual-special-base")
            .selected_text(caption)
            .show_ui(ui, |ui| {
                for source in &model.configurations {
                    ui.selectable_value(
                        &mut selected,
                        Some((source.spec, source.config)),
                        &source.label,
                    );
                }
            });
        if selected != current
            && let Some(source) = model
                .configurations
                .iter()
                .find(|source| Some((source.spec, source.config)) == selected)
        {
            self.select(BuildDraft::from_native(model, source));
        }
        let Some(before) = self.draft.clone() else {
            return false;
        };
        let draft = self.draft.as_mut().unwrap();
        ui.add(
            egui::TextEdit::singleline(&mut draft.title)
                .hint_text("Draft name")
                .char_limit(100),
        );
        ui.collapsing(format!("Ordered parts · {}", draft.parts.len()), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("First");
                ui.add(egui::DragValue::new(&mut self.first).range(1..=draft.parts.len() + 1));
                ui.label("Last");
                ui.add(egui::DragValue::new(&mut self.last).range(0..=draft.parts.len()));
                if ui.button("Select all").clicked() {
                    self.first = 1;
                    self.last = draft.parts.len();
                }
            });
            ui.add(
                egui::TextEdit::multiline(&mut self.bulk_parts)
                    .hint_text("Hexadecimal part IDs in order")
                    .desired_rows(3),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Replace range").clicked() {
                    let result = draft.range(self.first, self.last).and_then(|span| {
                        parts_input(&self.bulk_parts)
                            .and_then(|parts| draft.replace_range(span, &parts))
                    });
                    self.message = result.err().unwrap_or_default();
                }
                if ui.button("Remove range").clicked() {
                    let result = draft
                        .range(self.first, self.last)
                        .and_then(|span| draft.replace_range(span, &[]));
                    self.message = result.err().unwrap_or_default();
                }
                ui.label("Move before");
                ui.add(egui::DragValue::new(&mut self.before).range(1..=draft.parts.len() + 1));
                if ui.button("Move range").clicked() {
                    let result = draft
                        .range(self.first, self.last)
                        .and_then(|span| draft.move_range(span, self.before - 1));
                    self.message = result.err().unwrap_or_default();
                }
            });
            egui::ComboBox::from_id_salt("manual-special-copy-source")
                .selected_text(
                    model
                        .configurations
                        .iter()
                        .find(|source| Some((source.spec, source.config)) == self.copy_source)
                        .map_or("Copy from a native configuration", |row| &row.label),
                )
                .show_ui(ui, |ui| {
                    for source in &model.configurations {
                        ui.selectable_value(
                            &mut self.copy_source,
                            Some((source.spec, source.config)),
                            &source.label,
                        );
                    }
                });
            if let Some(source) = model
                .configurations
                .iter()
                .find(|source| Some((source.spec, source.config)) == self.copy_source)
            {
                self.copy_first = self.copy_first.clamp(1, source.words.len());
                self.copy_last = self.copy_last.clamp(self.copy_first, source.words.len());
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.copy_first)
                            .range(1..=source.words.len())
                            .prefix("First "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.copy_last)
                            .range(self.copy_first..=source.words.len())
                            .prefix("Last "),
                    );
                    if ui.button("Use source range").clicked() {
                        self.bulk_parts = source.words[self.copy_first - 1..self.copy_last]
                            .iter()
                            .map(|word| format!("{word:08X}"))
                            .collect::<Vec<_>>()
                            .join(" ");
                    }
                });
            }
            let row_height = ui.text_style_height(&egui::TextStyle::Body);
            egui::ScrollArea::vertical()
                .id_salt("manual-special-ordered-list")
                .max_height(105.0)
                .show_rows(ui, row_height, draft.parts.len(), |ui, range| {
                    for index in range {
                        let word = draft.parts[index];
                        let text = natives()
                            .parts
                            .get(&word)
                            .map_or("Native configuration word", |(label, _, _)| label.as_str());
                        if ui
                            .selectable_label(
                                self.first - 1 == index,
                                format!("{} · {text} · {word:08X}", index + 1),
                            )
                            .clicked()
                        {
                            self.first = index + 1;
                            self.last = index + 1;
                        }
                    }
                });
        });
        self.fitted.show(ui, model, draft, &mut self.message);
        ui.collapsing("Browse native components", |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("Name or hexadecimal ID"));
            ui.add(
                egui::TextEdit::singleline(&mut self.filter_slot)
                    .hint_text("Component slot"),
            );
            ui.checkbox(&mut self.experimental_parts, "Show experimental components");
            let needle = self.find.trim().to_lowercase();
            let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
            let slot = self.filter_slot.trim().to_lowercase();
            let mut scoped: HashSet<_> = model
                .part_groups
                .iter()
                .flat_map(|group| group.choices.iter().copied())
                .collect();
            if let Some(source) = model.configurations.iter().find(|source| {
                (source.spec, source.config) == (draft.spec, draft.configuration)
            }) {
                scoped.extend(source.words.iter().copied());
            }

            let catalog = natives();
            let parts: Vec<_> = catalog.parts.iter().filter(|(word, (name, kind, _))| {
                (scoped.contains(*word) || self.experimental_parts)
                    && kind.to_lowercase().contains(&slot)
                    && (name.to_lowercase().contains(&needle)
                        || format!("{word:08x}").contains(hex_needle))
            }).collect();
            ui.weak(format!("{} matching components", parts.len()));
            let row_height = ui.text_style_height(&egui::TextStyle::Body);
            egui::ScrollArea::vertical()
                .id_salt(("manual-special-selector", &needle, &slot, self.experimental_parts))
                .max_height(135.0)
                .show_rows(ui, row_height, parts.len(), |ui, range| {
                    for index in range {
                        let (&word, (name, kind, _)) = parts[index];
                        let label = format!("{name} · {kind} · {word:08X}");
                        let label = if scoped.contains(&word) {
                            label
                        } else {
                            format!("{label} · Model fit unverified")
                        };
                        if ui.button(label).clicked() {
                            if !self.bulk_parts.is_empty() {
                                self.bulk_parts.push(' ');
                            }
                            self.bulk_parts.push_str(&format!("{word:08X}"));
                        }
                    }
                });
        });
        if *draft != before {
            self.clear_review();
        }
        if self.review.is_none() && ui.button("Review custom build").clicked() {
            let draft = self.draft.as_ref().unwrap();
            self.review = Some((draft.clone(), draft.inspect()));
            self.approved = false;
        }
        if let Some((_, review)) = &self.review {
            match review {
                Ok(review) => {
                    ui.label(format!(
                        "{} · {} parts · {} attachments",
                        review.recipe.title,
                        review.recipe.parts.len(),
                        review.recipe.children.len()
                    ));
                    if !review.review.is_empty() {
                        ui.collapsing(
                            format!("Review {} experimental choices", review.review.len()),
                            |ui| {
                                for row in &review.review {
                                    ui.label(row);
                                }
                            },
                        );
                        ui.checkbox(
                            &mut self.approved,
                            "I confirm the experimental selections in this draft",
                        );
                    }
                }
                Err(error) => {
                    ui.colored_label(crate::studio_ui::AMBER, error);
                }
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        true
    }

    fn approved(&self) -> Option<&ReviewedBuild> {
        let (draft, review) = self.review.as_ref()?;
        let reviewed = review.as_ref().ok()?;
        (self.draft.as_ref() == Some(draft) && (self.approved || reviewed.review.is_empty()))
            .then_some(reviewed)
    }

    pub(in crate::garage::stock) fn show_add(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        cars: &[Car],
        search: &mut String,
    ) -> Option<u64> {
        let query = normalize_search(search);
        self.donor_picker(ui, save, cars, &query);
        if !self.show_builder(ui, &query) {
            if !query.is_empty() && ui.button("Clear search").clicked() { search.clear(); }
            return None;
        }
        let revision = save.revision();
        if self.destination_revision != Some(revision) {
            self.destination_revision = Some(revision);
            self.destination = None;
        }
        let spaces = match Inventory::parse(save).and_then(|inv| choices(save, &inv)) {
            Ok(choices) => choices.spaces,
            Err(error) => {
                ui.label(error);
                return None;
            }
        };
        if spaces.is_empty() {
            ui.weak("No free parking space in a supported owned garage.");
            return None;
        }
        let text = |space: Space| {
            format!(
                "{} · spot {}",
                shop().properties[&space.property].title,
                space.index + 1
            )
        };
        egui::ComboBox::from_id_salt("manual-special-parking")
            .selected_text(
                self.destination
                    .map(text)
                    .unwrap_or_else(|| "Choose a parking space".into()),
            )
            .show_ui(ui, |ui| {
                for space in spaces {
                    ui.selectable_value(&mut self.destination, Some(space), text(space));
                }
            });
        let destination = self.destination?;
        let ready = self.approved().is_some();
        if !ui
            .add_enabled(ready, egui::Button::new("Add manual build to draft"))
            .clicked()
        {
            return None;
        }
        let result = (|| -> Result<u64, String> {
            let review = self.approved().ok_or("Review the manual build again.")?;
            let plates: HashSet<_> = cars.iter().map(|car| car.record.plate()).collect();
            let plate = (1..1000)
                .map(|index| format!("VC1  {index:03}"))
                .find(|plate| !plates.contains(plate))
                .ok_or("No free practice plate.")?;
            let source = draft_bridge::WriterChoice::Manual(review);
            source.authorize(save)?;
            create_with_recipe(save, destination, source.model(), &plate, || source.materialize())
        })();
        match result {
            Ok(guid) => Some(guid),
            Err(error) => {
                self.message = error;
                None
            }
        }
    }

    pub(in crate::garage::stock) fn show_replace(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Car,
        space: Space,
        plate: &mut String,
        attachments_confirmed: bool,
        search: &mut String,
    ) -> Option<u64> {
        if model(car.model).is_some() && ui.button("Import selected parked vehicle").clicked() {
            self.import_donor(save, car);
            search.clear();
        }
        let query = normalize_search(search);
        if !self.show_builder(ui, &query) {
            if !query.is_empty() && ui.button("Clear search").clicked() { search.clear(); }
            return None;
        }
        let revision = save.revision();
        if self.replace_target != Some((revision, car.guid)) {
            self.replace_target = Some((revision, car.guid));
            self.replace_confirmed = false;
        }
        if ui.add(
            egui::TextEdit::singleline(plate)
                .hint_text("New plate")
                .char_limit(12),
        ).changed() {
            self.replace_confirmed = false;
        }
        ui.checkbox(
            &mut self.replace_confirmed,
            format!("Replace {} in its current parking space", car.title),
        );
        let ready = self.approved().is_some()
            && self.replace_confirmed
            && attachments_confirmed
            && plate_code(plate).is_ok();
        if !ui
            .add_enabled(ready, egui::Button::new("Replace with manual build"))
            .clicked()
        {
            return None;
        }
        let reviewed = self.approved()?;
        match replacement::replace_with_manual(
            save,
            Some(space),
            revision,
            car,
            reviewed,
            plate,
            attachments_confirmed,
        ) {
            Ok(guid) => Some(guid),
            Err(error) => {
                self.message = error;
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "garage_manual_fitted_ui_tests.rs"]
mod fitted_ui_tests;
