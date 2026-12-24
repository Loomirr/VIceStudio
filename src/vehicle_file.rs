use super::*;
use crate::draft_composer::{NativeBacking, compose, menu::SourceMenus};
use std::{io::{Read, Write}, path::Path};

const LIMIT: u64 = 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VehicleFile {
    format: String,
    choices: Draft,
    ranges: Option<range_choice::Selection>,
}

impl Picker {
    pub(super) fn save_vehicle(&self, menu: &SourceMenus, backing: &NativeBacking, path: &Path) -> Result<(), String> {
        let selected = self.resolved_draft(menu, backing)?;
        compose(menu, backing, &selected).map_err(|e| format!("Check vehicle choices: {e:?}"))?;
        let mut choices = self.draft.clone().ok_or("Select a configuration first.")?;
        let ranges = if self.use_ranges {
            choices.moves.clear();
            choices.insert.clear();
            choices.remove.clear();
            choices.review_parts.clear();
            Some(self.ranges.selection.clone().ok_or("Choose your parts first.")?)
        } else { None };
        let file = VehicleFile { format: "vice-vehicle-1".into(), choices, ranges };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT { return Err("Vehicle file exceeds 1 MB.".into()); }
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
        temp.write_all(&bytes).and_then(|_| temp.as_file().sync_all()).map_err(|e| e.to_string())?;
        temp.persist_noclobber(path).map_err(|e| e.error.to_string())?;
        Ok(())
    }

    pub(super) fn load_vehicle(&mut self, menu: &SourceMenus, backing: &NativeBacking, path: &Path) -> Result<(), String> {
        self.invalidate_preview();
        let mut bytes = Vec::new();
        std::fs::File::open(path).map_err(|e| e.to_string())?.take(LIMIT + 1)
            .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT { return Err("Vehicle file exceeds 1 MB.".into()); }
        let file: VehicleFile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if file.format != "vice-vehicle-1" { return Err("Choose a VIce vehicle recipe.".into()); }
        let draft = file.choices;
        let (model, index) = (draft.model, draft.configuration);
        range_choice::configuration(menu, backing, model, index)?;
        if file.ranges.is_some() && !(draft.moves.is_empty() && draft.insert.is_empty()
            && draft.remove.is_empty() && draft.review_parts.is_empty()) {
            return Err("Choose one part ordering method.".into());
        }
        if draft.insert.iter().any(|(_, part)| matches!(part, PartChoice::SameModelConfig { .. })) {
            return Err("Save configuration ranges with their source selections.".into());
        }
        let mut next = Self { binding: self.binding, model: Some(model), configuration: Some(index),
            ..Self::default() };
        next.set_configuration(model, index, menu, backing);
        next.title = draft.title.clone().unwrap_or_default();
        next.offset = draft.children.iter().map(|row| row.1).max().unwrap_or_default().saturating_add(1);
        next.draft = Some(draft);
        if let Some(ranges) = file.ranges {
            next.use_ranges = true;
            next.ranges.choose(ranges);
        }
        let resolved = next.resolved_draft(menu, backing)?;
        compose(menu, backing, &resolved).map_err(|e| format!("Vehicle file doesn't match this catalog: {e:?}"))?;
        next.import_review = true;
        *self = next;
        Ok(())
    }

    pub(super) fn open_vehicle_button(&mut self, ui: &mut egui::Ui, menu: &SourceMenus, backing: &NativeBacking, query: &mut String) {
        if ui.button("Open vehicle recipe…").clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("VIce vehicle", &["json"]).pick_file() {
            match self.load_vehicle(menu, backing, &path) {
                Ok(()) => query.clear(),
                Err(error) => self.error = error,
            }
        }
    }

    pub(super) fn review_vehicle(&mut self, ui: &mut egui::Ui, menu: &SourceMenus, backing: &NativeBacking) -> bool {
        if ui.button("Save vehicle recipe…").on_hover_text("Includes model, preset, ordered parts and fitted items. Excludes the plate and parking spot.").clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("VIce vehicle", &["json"]).set_file_name("vehicle.vice.json").save_file() {
            self.error = self.save_vehicle(menu, backing, &path).err().unwrap_or_default();
        }
        if self.import_review {
            if let Ok(d) = self.resolved_draft(menu, backing) {
                let part_reviews = self.ranges.selection.as_ref().filter(|_| self.use_ranges)
                    .map_or(d.review_parts.as_slice(), |selection| selection.reviews.as_slice());
                ui.label(format!("Imported choices · {} fitted items · {} part reviews and {} equipment reviews",
                    d.children.len(), part_reviews.len(), d.review_children.len()));
                if !part_reviews.is_empty() || !d.review_children.is_empty() {
                    ui.collapsing("Inspect imported part and equipment reviews", |ui| {
                        egui::ScrollArea::vertical().id_salt("imported-choice-review").max_height(175.).show(ui, |ui| {
                            for &ordinal in part_reviews {
                                if let Some(&(word, slot)) = menu.typed_parts.get(ordinal as usize) {
                                    ui.label(format!("{} · slot {:08X}", part_label(word), menu.slots[slot as usize]));
                                }
                            }
                            for &ordinal in &d.review_children {
                                if let Some((item, mount)) = backing.child_mounts.get(ordinal as usize) {
                                    ui.label(fitted_choice_label(*item, mount));
                                }
                            }
                        });
                    });
                }
                if ui.button("Accept imported choices").clicked() { self.import_review = false; }
            }
        }
        !self.import_review
    }
}

#[cfg(test)]
mod import_safety_tests {
    use super::*;

    #[test]
    fn rejected_recipe_keeps_choices_but_clears_the_previous_commit() {
        let (menu, backing) = draft_bridge::backing().unwrap();
        let save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let inventory = Inventory::parse(&save).unwrap();
        let location = Destination::Add(choices(&save, &inventory).unwrap().spaces[0]);
        let document = 105;
        let model = game_hash("coquette4");
        let mut picker = Picker::default();
        picker.bind(Binding { document, revision: save.revision(), location });
        picker.model = Some(model);
        picker.configuration = Some(0);
        picker.set_configuration(model, 0, menu, backing);
        let draft = picker.resolved_draft(menu, backing).unwrap();
        let original = compose(menu, backing, &draft).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("broken.vice.json");
        std::fs::write(&path, b"{").unwrap();

        picker.prepared = Some(draft_bridge::PreparedDraft::from_document_choice(&save, document, &draft).unwrap());
        assert!(picker.prepared(&save, document, location).is_some());
        assert!(picker.load_vehicle(menu, backing, &path).is_err());
        assert!(picker.prepared(&save, document, location).is_none());
        let retained = picker.resolved_draft(menu, backing).unwrap();
        assert_eq!(compose(menu, backing, &retained).unwrap(), original);

        let valid = folder.path().join("valid.vice.json");
        picker.save_vehicle(menu, backing, &valid).unwrap();
        picker.load_vehicle(menu, backing, &valid).unwrap();
        picker.prepared = Some(draft_bridge::PreparedDraft::from_document_choice(&save, document, &draft).unwrap());
        assert!(picker.import_review && picker.prepared(&save, document, location).is_none());
    }
}
