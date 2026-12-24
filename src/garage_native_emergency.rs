use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u32,
    choices: Vec<NativeChoice>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeChoice {
    model: u32,
    spec: u32,
    configuration: u32,
    title: String,
    roofbar: Option<Roofbar>,
    factory_livery: Option<Livery>,
    liveries: Vec<Livery>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Roofbar {
    word: u32,
    slot: u32,
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Livery {
    word: u32,
    label: String,
}

fn catalog() -> &'static [NativeChoice] {
    static NATIVE_EMERGENCY: OnceLock<Catalog> = OnceLock::new();
    let source = NATIVE_EMERGENCY.get_or_init(|| {
        let loaded: Catalog =
            serde_json::from_str(include_str!("../assets/native-emergency-menu.json"))
                .expect("native emergency configuration choices");
        assert_eq!(loaded.version, 1);
        loaded
    });
    &source.choices
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    index: usize,
    livery: Option<u32>,
}

impl Selection {
    fn draft(self) -> Result<BuildDraft, String> {
        let choice = catalog()
            .get(self.index)
            .ok_or("Choose a native emergency configuration.")?;
        let model = model(choice.model).ok_or("Unknown native emergency model.")?;
        if choice.spec != game_hash(&format!("{}_police_spec", model.name)) {
            return Err("This configuration does not use the model's police specification.".into());
        }
        let configuration = model
            .configurations
            .iter()
            .find(|entry| (entry.spec, entry.config) == (choice.spec, choice.configuration))
            .ok_or("The native emergency configuration is unavailable.")?;
        let mut draft = BuildDraft::from_native(model, configuration);
        draft.title.clone_from(&choice.title);
        if let Some(bar) = &choice.roofbar {
            if bar.slot != game_hash("sirens_roofbar1")
                || !draft.parts.contains(&bar.word)
                || !natives()
                    .parts
                    .get(&bar.word)
                    .is_some_and(|part| part.2 == bar.slot)
            {
                return Err("The native emergency roofbar changed.".into());
            }
        }
        if let Some(selected) = self.livery {
            let current = choice
                .factory_livery
                .as_ref()
                .ok_or("Choose a configuration with a native livery.")?;
            let allowed = choice.liveries.iter().any(|option| option.word == selected);
            let is_livery = |word| {
                natives()
                    .parts
                    .get(&word)
                    .is_some_and(|part| part.2 == game_hash("livery"))
            };
            if !allowed
                || !is_livery(current.word)
                || !is_livery(selected)
                || !model
                    .part_groups
                    .iter()
                    .any(|group| group.choices.contains(&selected))
            {
                return Err("Choose a typed livery from this native police configuration.".into());
            }
            let mut matching = draft.parts.iter_mut().filter(|word| **word == current.word);
            let site = matching
                .next()
                .ok_or("The factory livery is missing from this configuration.")?;
            if matching.next().is_some() {
                return Err("The factory livery appears at more than one position.".into());
            }
            *site = selected;
            if selected != current.word {
                draft.title.push_str(&format!(" · livery {selected:08X}"));
            }
        }
        Ok(draft)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Roof {
    #[default]
    Any,
    Fitted,
    Omitted,
}

impl Roof {
    fn label(self) -> &'static str {
        match self {
            Self::Any => "All roof setups",
            Self::Fitted => "With native roofbar",
            Self::Omitted => "Without a typed roofbar",
        }
    }

    fn allows(self, row: &NativeChoice) -> bool {
        match self {
            Self::Any => true,
            Self::Fitted => row.roofbar.is_some(),
            Self::Omitted => row.roofbar.is_none(),
        }
    }
}

fn filtered(search: &str, roof: Roof) -> Vec<usize> {
    let query = normalize_search(search);
    catalog()
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let model = model(row.model)?;
            let title = format!(
                "{} {} police emergency {:08X}",
                row.title, model.label, row.configuration
            );
            (roof.allows(row) && draft_picker::model_matches(&title, &model.name, &query))
                .then_some(index)
        })
        .collect()
}

pub(in crate::garage::stock) enum Outcome {
    Pending,
    Local,
    Staged(u64),
}

#[derive(PartialEq, Eq)]
struct Replacement {
    selection: Selection,
    revision: u64,
    target: u64,
    parking: Space,
    plate: String,
}

#[derive(Default)]
pub(in crate::garage::stock) struct Picker {
    selection: Option<Selection>,
    roof: Roof,
    replacement: Option<Replacement>,
    confirm: bool,
    message: String,
}

impl Picker {
    pub(in crate::garage::stock) fn reset_confirmation(&mut self) {
        self.replacement = None;
        self.confirm = false;
    }

    fn show(&mut self, ui: &mut egui::Ui, query: &str) -> Option<Selection> {
        egui::ComboBox::from_id_salt("emergency-roof-setup")
            .selected_text(self.roof.label())
            .show_ui(ui, |ui| {
                for roof in [Roof::Any, Roof::Fitted, Roof::Omitted] {
                    ui.selectable_value(&mut self.roof, roof, roof.label());
                }
            });
        let visible = filtered(query, self.roof);
        if self
            .selection
            .is_some_and(|selection| !visible.contains(&selection.index))
        {
            self.selection = None;
            self.reset_confirmation();
            self.message.clear();
        }
        if visible.is_empty() {
            ui.weak("No native emergency configurations match this search.");
            return None;
        }
        let before = self.selection;
        let mut index = before.map(|choice| choice.index);
        egui::ComboBox::from_id_salt("emergency-configuration")
            .selected_text(index.map_or("Choose a native police configuration", |i| {
                catalog()[i].title.as_str()
            }))
            .show_ui(ui, |ui| {
                for i in visible {
                    ui.selectable_value(&mut index, Some(i), &catalog()[i].title);
                }
            });
        let index = index?;
        let row = &catalog()[index];
        let mut livery = before
            .filter(|choice| choice.index == index)
            .and_then(|choice| choice.livery);
        ui.label(
            row.roofbar
                .as_ref()
                .map_or("No typed roofbar in this configuration", |bar| {
                    bar.label.as_str()
                }),
        );
        if let Some(factory) = &row.factory_livery {
            let choices: Vec<_> = row
                .liveries
                .iter()
                .filter(|option| option.word != factory.word)
                .collect();
            if choices.is_empty() {
                ui.weak(&factory.label);
            } else {
                egui::ComboBox::from_id_salt("emergency-livery")
                    .selected_text(
                        livery
                            .and_then(|value| choices.iter().find(|option| option.word == value))
                            .map_or_else(
                                || format!("Factory · {}", factory.label),
                                |option| option.label.clone(),
                            ),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut livery,
                            None,
                            format!("Factory · {}", factory.label),
                        );
                        for option in choices {
                            ui.selectable_value(&mut livery, Some(option.word), &option.label);
                        }
                    });
            }
        }
        let selection = Selection { index, livery };
        if before != Some(selection) {
            self.selection = Some(selection);
            self.reset_confirmation();
            self.message.clear();
        }
        Some(selection)
    }

    fn prepare(
        &mut self,
        ui: &mut egui::Ui,
        search: &str,
    ) -> Option<(Selection, BuildDraft, ReviewedBuild)> {
        let selection = self.show(ui, search)?;
        let result = selection.draft().and_then(|draft| {
            let review = draft.inspect()?;
            if review.review.is_empty() {
                Ok((draft, review))
            } else {
                Err("This configuration has choices that need review in Local builds.".into())
            }
        });
        match result {
            Ok((draft, review)) => Some((selection, draft, review)),
            Err(error) => {
                ui.colored_label(crate::studio_ui::AMBER, error);
                None
            }
        }
    }

    fn outcome(&mut self, ui: &mut egui::Ui, result: Option<Result<u64, String>>) -> Outcome {
        if let Some(result) = result {
            match result {
                Ok(guid) => {
                    self.message.clear();
                    return Outcome::Staged(guid);
                }
                Err(error) => self.message = error,
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        Outcome::Pending
    }

    pub(in crate::garage::stock) fn show_add(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        space: Option<Space>,
        cars: &[Car],
        search: &str,
        manual: &mut Panel,
    ) -> Outcome {
        let Some((_, draft, review)) = self.prepare(ui, search) else {
            return Outcome::Pending;
        };
        if ui.button("Edit as local draft").clicked() {
            manual.select(draft);
            return Outcome::Local;
        }
        let Some(space) = space else {
            ui.weak("Choose an available parking space to add this build.");
            return Outcome::Pending;
        };
        let plates: HashSet<_> = cars.iter().map(|car| car.record.plate()).collect();
        let Some(plate) = (1..1000)
            .map(|number| format!("VC1  {number:03}"))
            .find(|plate| !plates.contains(plate))
        else {
            ui.weak("No free garage plate.");
            return Outcome::Pending;
        };
        ui.weak(format!("Adds this build with plate {plate}."));
        let result = ui.button("Add native emergency build").clicked().then(|| {
            let source = draft_bridge::WriterChoice::Manual(&review);
            source.authorize(save)?;
            create_with_recipe(save, space, source.model(), &plate, || source.materialize())
        });
        self.outcome(ui, result)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::garage::stock) fn show_replace(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        car: &Car,
        parking: Space,
        plate: &mut String,
        attachments_confirmed: bool,
        cargo_item: Option<u32>,
        search: &str,
        manual: &mut Panel,
    ) -> Outcome {
        let Some((selection, draft, review)) = self.prepare(ui, search) else {
            return Outcome::Pending;
        };
        if ui.button("Edit as local draft").clicked() {
            manual.select(draft);
            return Outcome::Local;
        }
        ui.add(
            egui::TextEdit::singleline(plate)
                .hint_text("New plate")
                .char_limit(12),
        );
        let revision = save.revision();
        let key = Replacement {
            selection,
            revision,
            target: car.guid,
            parking,
            plate: plate.clone(),
        };
        if self.replacement.as_ref() != Some(&key) {
            self.replacement = Some(key);
            self.confirm = false;
        }
        let cargo_ready = cargo_item.is_none_or(|item| {
            let mount = (item, game_hash("slotid_trunk"));
            review
                .recipe
                .children
                .iter()
                .filter(|&&entry| entry == mount)
                .count()
                == 1
        });
        if !cargo_ready {
            ui.label("Choose the matching trunk for this cargo in Local builds.");
        }
        ui.checkbox(
            &mut self.confirm,
            format!("Replace {} in its current parking space", car.title),
        );
        let ready =
            self.confirm && attachments_confirmed && cargo_ready && plate_code(plate).is_ok();
        let result = ui
            .add_enabled(
                ready,
                egui::Button::new("Replace with native emergency build"),
            )
            .clicked()
            .then(|| {
                replacement::replace_with_manual(
                    save,
                    Some(parking),
                    revision,
                    car,
                    &review,
                    plate,
                    attachments_confirmed,
                )
            });
        self.outcome(ui, result)
    }
}

#[cfg(test)]
#[path = "garage_native_emergency_tests.rs"]
mod tests;
