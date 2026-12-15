//! Vehicle model discoveries, page counters and the 200-model checklist line.
use crate::{
    catalog,
    compendium::Memory,
    completion,
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
    studio_ui,
};
use eframe::egui;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

const MODEL_GROUP: u32 = 3;
const BASE_TOTAL: u32 = 0x2b12592f;
const TARGET: u32 = 200;
const STAT: &str = "studied";

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Evidence {
    Recorded,
    Game,
    Reference,
    Likely,
    Edition,
    Inferred,
    Readback,
    Uncounted,
}

impl Evidence {
    fn editable(&self, extended: bool) -> bool {
        match self {
            Self::Readback => false,
            Self::Edition | Self::Inferred => extended,
            _ => true,
        }
    }

    fn note(&self) -> &'static str {
        match self {
            Self::Recorded => "Seen in a game-written save",
            Self::Game => "Game model data",
            Self::Reference => "Compendium reference save",
            Self::Likely => "Key inferred from game text",
            Self::Edition => "Edition entry",
            Self::Inferred => "Optional discovery",
            Self::Readback => "Unidentified vehicle · view only",
            Self::Uncounted => "Listed without a category counter",
        }
    }
}

#[derive(Deserialize)]
struct Model(String, u32, u32, String, usize, Evidence);

#[derive(Deserialize)]
struct Page(String, u32, u32);

#[derive(Deserialize)]
struct Catalogue {
    pages: Vec<Page>,
    models: Vec<Model>,
    #[serde(default)]
    legacy_aliases: BTreeMap<u32, Vec<u32>>,
}

pub(crate) fn vehicle_class(model:u32)->Option<&'static str>{
    let entry=DATA.models.iter().find(|row|row.1==model)?;
    DATA.pages.get(entry.4).map(|page|page.0.as_str())
}

static DATA: LazyLock<Catalogue> = LazyLock::new(|| {
    let mut catalogue: Catalogue = serde_json::from_str(include_str!("../assets/vehicle-compendium.json"))
        .expect("bundled vehicle compendium");
    // Preserve VIce's existing opt-in policy even for now-resolved native keys.
    for model in &mut catalogue.models {
        if matches!(model.5, Evidence::Readback) { continue; }
        match model.0.as_str() {
            "riataclassic" | "wymankitcar" | "deviant" | "stanier55" | "transgressor" => model.5 = Evidence::Edition,
            "calder" | "216cstreamer" | "swift" => model.5 = Evidence::Inferred,
            _ => {}
        }
    }
    catalogue
});

fn count(stats: &Table, qualifier: u32) -> Result<u32, String> {
    let Some(Scalar::Int(value)) = stats.story_value(STAT, qualifier)? else {
        return Err("A vehicle compendium counter is missing.".into());
    };
    u32::try_from(value).map_err(|_| "A vehicle compendium counter is invalid.".into())
}

struct Snapshot {
    memory: Memory,
    entries: BTreeMap<u32, u32>,
    base: u32,
    pages: Vec<Option<u32>>,
}

impl Snapshot {
    fn read(save: &Save, stats: &Table) -> Result<Self, String> {
        let memory = Memory::read(save, MODEL_GROUP)?;
        let entries = memory.by_id();
        let base = count(stats, BASE_TOTAL)?;
        let pages = DATA
            .pages
            .iter()
            .map(|page| match stats.story_value(STAT, page.1) {
                Ok(Some(Scalar::Int(value))) if page.1 != 0 => u32::try_from(value).ok(),
                _ => None,
            })
            .collect();
        Ok(Self {
            memory,
            entries,
            base,
            pages,
        })
    }

    fn recorded_flag(&self, key: u32) -> Option<u32> {
        self.entries.get(&key).copied().or_else(|| {
            DATA.legacy_aliases
                .get(&key)?
                .iter()
                .filter_map(|alias| self.entries.get(alias).copied())
                .max()
        })
    }

    fn can_add(&self, model: &Model, extended: bool) -> bool {
        model.5.editable(extended)
            && self.recorded_flag(model.2).is_none()
            && (DATA.pages[model.4].1 == 0 || self.pages[model.4].is_some())
    }

    fn towards_target(&self, extended: bool) -> BTreeSet<usize> {
        let mut left = TARGET.saturating_sub(self.base);
        let mut counts = self.pages.clone();
        let mut selected = BTreeSet::new();
        for (i, model) in DATA.models.iter().enumerate() {
            if left == 0 {
                break;
            }
            if self.can_add(model, extended)
                && let Some(count) = counts[model.4].as_mut()
                && *count < DATA.pages[model.4].2
            {
                selected.insert(i);
                *count += 1;
                left -= 1;
            }
        }
        selected
    }
}

#[derive(Default)]
struct Outcome {
    added: usize,
    counted: u32,
}

fn apply(
    save: &mut Save,
    selected: &BTreeSet<usize>,
    extended: bool,
    flag: u32,
) -> Result<Outcome, String> {
    let stats = Table::read(save)?;
    let before = Snapshot::read(save, &stats)?;
    let mut keys = Vec::new();
    let mut increases = vec![0_u32; DATA.pages.len()];
    for &i in selected {
        let model = DATA.models.get(i).ok_or("Choose a supported vehicle.")?;
        if before.recorded_flag(model.2).is_some() {
            continue;
        }
        if !before.can_add(model, extended) {
            return Err(format!(
                "The discovery data is unsupported for {}.",
                model.3
            ));
        }
        keys.push(model.2);
        if DATA.pages[model.4].1 != 0 {
            increases[model.4] += 1;
        }
    }
    if keys.is_empty() {
        return Ok(Outcome::default());
    }
    let mut changes = BTreeMap::new();
    let mut counted = 0;
    for ((i, page), add) in DATA.pages.iter().enumerate().zip(increases) {
        if add == 0 {
            continue;
        }
        let old = before.pages[i].ok_or("A compendium page counter is missing.")?;
        let increment = add.min(page.2.saturating_sub(old));
        counted += increment;
        stats.queue_story(
            &mut changes,
            STAT,
            page.1,
            Scalar::Int(i64::from(old) + i64::from(increment)),
        )?;
    }
    let base = i64::from(before.base) + i64::from(counted);
    let qualifier = game_hash("vehicles");
    let total = i64::from(count(&stats, qualifier)?) + i64::from(counted);
    stats.queue_story(&mut changes, STAT, BASE_TOTAL, Scalar::Int(base))?;
    stats.queue_story(&mut changes, STAT, qualifier, Scalar::Int(total))?;
    let percent = base.min(i64::from(TARGET)) as f32 / TARGET as f32 * 100.0;
    queue_checklist_changes(
        &stats,
        &mut changes,
        &[(game_hash("vehiclesdiscovered"), percent)],
    )?;

    let mut edited = save.clone();
    stats.write_changes(&mut edited, &changes)?;
    completion::mirror_integer_stats(&mut edited, &stats.integer_changes(&changes))?;
    before.memory.append(&mut edited, &keys, flag)?;
    *save = edited;
    Ok(Outcome {
        added: keys.len(),
        counted,
    })
}

#[derive(Default)]
pub(crate) struct Panel {
    search: String,
    page: Option<usize>,
    extended: bool,
    only_missing: bool,
    examined: bool,
    selected: BTreeSet<usize>,
    preview: Option<usize>,
    cache: Option<(u64, Result<Snapshot, String>)>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(rev, _)| *rev) != Some(save.revision()) {
            self.cache = Some((
                save.revision(),
                Table::read(save).and_then(|stats| Snapshot::read(save, &stats)),
            ));
            self.selected.clear();
        }
        let snapshot = match &self.cache.as_ref().unwrap().1 {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        ui.label(format!(
            "{} / {TARGET} base models for the story checklist · {} vehicle entries recorded",
            snapshot.base,
            snapshot.entries.len()
        ));
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("vehicle-compendium-category")
                .selected_text(
                    self.page
                        .map_or("All vehicle categories", |i| &DATA.pages[i].0),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.page, None, "All vehicle categories");
                    for (i, (page, value)) in DATA.pages.iter().zip(&snapshot.pages).enumerate() {
                        let title = value.map_or_else(
                            || page.0.clone(),
                            |count| format!("{} · {count} / {}", page.0, page.2),
                        );
                        ui.selectable_value(&mut self.page, Some(i), title);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Find a compendium vehicle…"),
            );
            ui.checkbox(&mut self.only_missing, "Undiscovered only");
        });
        if ui
            .checkbox(
                &mut self.extended,
                "Include edition and optional discoveries",
            )
            .changed()
        {
            self.selected
                .retain(|&i| snapshot.can_add(&DATA.models[i], self.extended));
        }
        let needle = self.search.trim().to_lowercase();
        let visible: Vec<_> = DATA
            .models
            .iter()
            .enumerate()
            .filter(|(_, model)| {
                self.page.is_none_or(|i| i == model.4)
                    && (!self.only_missing || snapshot.recorded_flag(model.2).is_none())
                    && (needle.is_empty()
                        || model.3.to_lowercase().contains(&needle)
                        || model.0.contains(&needle)
                        || format!("{:08x}", model.2).contains(&needle)
                        || DATA.legacy_aliases.get(&model.2).is_some_and(|aliases| {
                            aliases.iter().any(|id| format!("{id:08x}").contains(&needle))
                        }))
            })
            .collect();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select shown vehicles").clicked() {
                self.selected.extend(
                    visible
                        .iter()
                        .filter(|(_, model)| snapshot.can_add(model, self.extended))
                        .map(|(i, _)| *i),
                );
            }
            if ui
                .add_enabled(
                    snapshot.base < TARGET,
                    egui::Button::new("Select enough for 200"),
                )
                .clicked()
            {
                self.selected = snapshot.towards_target(self.extended);
                if self.selected.len() < TARGET.saturating_sub(snapshot.base) as usize {
                    self.status =
                        "There are fewer eligible discoveries than the checklist still needs."
                            .into();
                }
            }
            if ui.button("Clear vehicle selection").clicked() {
                self.selected.clear();
            }
            let hidden = self.selected.len()
                - visible
                    .iter()
                    .filter(|(i, _)| self.selected.contains(i))
                    .count();
            if hidden == 0 {
                ui.label(format!("{} selected", self.selected.len()));
            } else {
                ui.label(format!(
                    "{} selected · {hidden} outside the filter",
                    self.selected.len()
                ));
            }
        });
        let list = egui::ScrollArea::vertical()
            .id_salt("vehicle-compendium-list")
            .max_height(218.);
        studio_ui::vice_scroll(ui, list, |ui| {
            for (i, model) in visible {
                ui.horizontal_wrapped(|ui| {
                    let mut selected = self.selected.contains(&i);
                    if ui
                        .add_enabled(
                            snapshot.can_add(model, self.extended),
                            egui::Checkbox::new(&mut selected, &model.3),
                        )
                        .changed()
                    {
                        if selected {
                            self.selected.insert(i);
                        } else {
                            self.selected.remove(&i);
                        }
                    }
                    if ui.small_button("Preview").clicked() {
                        self.preview = Some(i);
                    }
                    if let Some(flag) = snapshot.recorded_flag(model.2) {
                        ui.weak(format!("Recorded · flag {flag}"));
                    } else {
                        ui.weak(model.5.note());
                    }
                });
            }
        });
        if let Some(i) = self.preview {
            let model = &DATA.models[i];
            ui.horizontal_wrapped(|ui| {
                let size = egui::vec2(ui.available_width().min(156.), 88.);
                if !catalog::item_art(ui, "Vehicles", &format!("{:08x}", model.1), "", size) {
                    catalog::glyph_preview(ui, "Vehicles", size);
                }
                ui.vertical(|ui| {
                    ui.strong(&model.3);
                    ui.weak(format!("{} · {:08X}", DATA.pages[model.4].0, model.2));
                    ui.weak(model.5.note());
                });
            });
        }
        ui.collapsing("Other recorded vehicle IDs", |ui| {
            let known: BTreeSet<_> = DATA
                .models
                .iter()
                .map(|model| model.2)
                .chain(DATA.legacy_aliases.values().flatten().copied())
                .collect();
            let list = egui::ScrollArea::vertical()
                .id_salt("unknown-vehicle-compendium-ids")
                .max_height(115.);
            studio_ui::vice_scroll(ui, list, |ui| {
                for (id, flag) in snapshot
                    .entries
                    .iter()
                    .filter(|(id, _)| !known.contains(id))
                {
                    ui.monospace(format!("{id:08X} · flag {flag}"));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.examined,
                "Set the examined flag on new discoveries",
            );
        });
        if ui
            .add_enabled(
                !self.selected.is_empty(),
                studio_ui::primary("Discover selected vehicles"),
            )
            .clicked()
        {
            let flag = if self.examined { 3 } else { 1 };
            match apply(save, &self.selected, self.extended, flag) {
                Ok(result) if result.added > 0 => {
                    self.status = format!(
                        "{} discoveries added · {} counted toward the base-model total",
                        result.added, result.counted
                    );
                    return true;
                }
                Ok(_) => self.status = "Those vehicles are already recorded.".into(),
                Err(error) => self.status = error,
            }
        }
        ui.weak(&self.status);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compendium::SECTION;


    #[test]
    fn vehicle_compendium_catalogue_preserves_distinct_model_and_text_keys() {
        assert_eq!(
            DATA.models.len(),
            DATA.models
                .iter()
                .map(|model| model.2)
                .collect::<BTreeSet<_>>()
                .len()
        );
        assert_eq!(
            DATA.models
                .iter()
                .filter(|model| model.5.editable(true))
                .count(),
            277
        );
        assert_eq!(DATA.models.iter().filter(|m| m.5.editable(true) && !m.5.editable(false)).count(), 8);
        let canonical: BTreeSet<_> = DATA.models.iter().map(|model| model.2).collect();
        let mut known = canonical.clone();
        for (&key, aliases) in &DATA.legacy_aliases {
            assert!(canonical.contains(&key));
            assert!(aliases.iter().all(|alias| known.insert(*alias)));
        }
        let airboat = DATA
            .models
            .iter()
            .find(|model| model.0 == "airgator")
            .unwrap();
        assert_eq!(airboat.1, game_hash("airgator"));
        assert_eq!(airboat.2, game_hash("airboat"));
        assert_ne!(airboat.1, airboat.2);
    }

    fn empty_vehicle_compendium() -> Save {
        use serde_json::json;

        let mut save = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        let mut qualifiers: Vec<_> = DATA.pages.iter().filter(|p| p.1 != 0).map(|p| p.1).collect();
        qualifiers.extend([BASE_TOTAL, game_hash("vehicles")]);
        let values = qualifiers.len();
        qualifiers.push(game_hash("vehiclesdiscovered"));
        let stats = json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95": [game_hash(STAT), game_hash("totalprogressmade")],
            "$0x592f1d24": qualifiers,
            "$0xe93457ea": [game_hash("story000")],
            "$0x085ee24c": {
                "$0x92f37a48": vec![0; values], "$0x4d20ff5b": (0..values).collect::<Vec<_>>(),
                "$0x46be9d78": vec![0; values], "$0x450ce2f0": vec![0; values],
            },
            "$0x0d49085d": {
                "$0x92f37a48": [1], "$0x4d20ff5b": [values],
                "$0x46be9d78": [0], "$0x450ce2f0": [0.0],
            },
        }}});
        save.replace_section(0x0635cbd9, serde_json::to_vec(&stats).unwrap()).unwrap();
        let memory = json!({"$0x7a47cb05":{"$0xdbf71c51":{"$0x1b02caf4":[{
            "$0x53786a88": MODEL_GROUP,
            "$0x872289a1": {"$content":"int_array","$data":[]},
            "$0x4b621302": {"$content":"int_array","$data":[]},
        }]}}});
        save.replace_section(SECTION, serde_json::to_vec(&memory).unwrap()).unwrap();
        save
    }

    #[test]
    fn model_hash_alias_is_recorded_and_reapply_leaves_all_bytes_untouched() {
        let mut save = empty_vehicle_compendium();
        let swamp = DATA.models.iter().position(|row| row.0 == "swamp").unwrap();
        let canonical = DATA.models[swamp].2;
        let alias = game_hash("swamp");
        assert_eq!(DATA.legacy_aliases[&canonical], [alias]);
        Memory::read(&save, MODEL_GROUP).unwrap().append(&mut save, &[alias], 1).unwrap();
        let prior = save.bytes();
        let view = Snapshot::read(&save, &Table::read(&save).unwrap()).unwrap();
        assert_eq!(view.recorded_flag(canonical), Some(1));
        assert!(!view.can_add(&DATA.models[swamp], true));
        let outcome = apply(&mut save, &BTreeSet::from([swamp]), true, 3).unwrap();
        assert_eq!((outcome.added, outcome.counted), (0, 0));
        assert_eq!(save.bytes(), prior);
    }

    #[test]
    fn readback_transport_member_reserves_one_cap_slot_and_uncounted_model_adds_no_credit() {
        let qualifier = 0x127d7901;
        let unresolved = 0x865b7f60;
        let lowline = 0x7fc98542;
        let transport = DATA.pages.iter().position(|page| page.1 == qualifier).unwrap();
        assert_eq!(DATA.pages[transport].2, 6);
        let unknown = DATA.models.iter().position(|row| row.2 == unresolved).unwrap();
        let applicable: BTreeSet<_> = DATA.models.iter().enumerate()
            .filter(|(_, row)| (row.4 == transport && row.5.editable(false)) || row.2 == lowline)
            .map(|(index, _)| index).collect();
        assert_eq!(applicable.len(), 6);

        for recorded in [false, true] {
            let mut save = empty_vehicle_compendium();
            if recorded {
                Memory::read(&save, MODEL_GROUP).unwrap().append(&mut save, &[unresolved], 1).unwrap();
                let stats = Table::read(&save).unwrap();
                let mut changes = BTreeMap::new();
                for key in [qualifier, BASE_TOTAL, game_hash("vehicles")] {
                    stats.queue_story(&mut changes, STAT, key, Scalar::Int(1)).unwrap();
                }
                stats.write_changes(&mut save, &changes).unwrap();
            } else {
                let initial = save.bytes();
                assert!(apply(&mut save, &BTreeSet::from([unknown]), true, 1).is_err());
                assert_eq!(save.bytes(), initial);
            }
            let outcome = apply(&mut save, &applicable, false, 3).unwrap();
            assert_eq!((outcome.added, outcome.counted), (6, 5));
            let check = Snapshot::read(&save, &Table::read(&save).unwrap()).unwrap();
            assert_eq!(check.base, 5 + u32::from(recorded));
            assert_eq!(check.pages[transport], Some(5 + u32::from(recorded)));
            assert_eq!(check.recorded_flag(lowline), Some(3));
            assert_eq!(check.recorded_flag(unresolved), recorded.then_some(1));
        }
    }

    fn verify_reference(name: &str, actual: &Save, expected: &Save) {
        for (id, raw) in expected.section_bodies() {
            if [0x0635cbd9, SECTION, 0x3000010d].contains(&id) {
                assert!(
                    actual.section_json(id).unwrap() == expected.section_json(id).unwrap(),
                    "{name} mismatched section 0x{id:08x}"
                );
            } else {
                assert!(
                    actual.section_bytes(id) == Some(raw),
                    "{name} changed section 0x{id:08x}"
                );
            }
        }
    }
}
