//! Story compendium editing for animals and weapons. See CREDITS.md for field provenance.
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

const STUDIED: &str = "studied";
const ANIMAL_PAGES: u32 = 0x4fa68fa3;
const STANDARD_ISSUE: u32 = 0x8dc8c123;
const ANIMAL_DISPLAY_CAP: u32 = 232;
const STANDARD_ISSUE_COUNT: u32 = 66;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Animals,
    Weapons,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Role {
    Animal,
    Standard,
    Variant,
    Other,
}

impl Role {
    fn label(self) -> &'static str {
        match self {
            Self::Animal => "Animal",
            Self::Standard => "Standard issue",
            Self::Variant => "Variant",
            Self::Other => "No checklist credit",
        }
    }
}

#[derive(Deserialize)]
struct Entry(u32, String, String, Role, bool);

#[derive(Deserialize)]
struct Catalogue {
    animals: Vec<Entry>,
    weapons: Vec<Entry>,
    other_animals: Vec<(u32, String)>,
}

static DATA: LazyLock<Catalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/discovery-compendium.json"))
        .expect("bundled discovery compendium labels")
});

impl Mode {
    fn group(self) -> u32 {
        match self {
            Self::Animals => 1,
            Self::Weapons => 5,
        }
    }

    fn entries(self) -> &'static [Entry] {
        match self {
            Self::Animals => &DATA.animals,
            Self::Weapons => &DATA.weapons,
        }
    }

    fn stat(self) -> u32 {
        match self {
            Self::Animals => game_hash("animals"),
            Self::Weapons => STANDARD_ISSUE,
        }
    }

    fn target(self) -> u32 {
        match self {
            Self::Animals => 100,
            Self::Weapons => 50,
        }
    }

    fn counts(self, entry: &Entry) -> bool {
        match self {
            Self::Animals => entry.3 == Role::Animal,
            Self::Weapons => entry.3 == Role::Standard,
        }
    }

    fn can_add(self, entry: &Entry, experimental: bool) -> bool {
        entry.4 || experimental
    }
}

fn counter(stats: &Table, qual: u32) -> Result<u32, String> {
    let Some(Scalar::Int(value)) = stats.story_value(STUDIED, qual)? else {
        return Err("A discovery counter is missing.".into());
    };
    u32::try_from(value).map_err(|_| "A discovery counter is invalid.".into())
}

struct Snapshot {
    memory: Memory,
    recorded: BTreeMap<u32, u32>,
    progress: u32,
}

impl Snapshot {
    fn read(save: &Save, stats: &Table, mode: Mode) -> Result<Self, String> {
        let memory = Memory::read(save, mode.group())?;
        let recorded = memory.by_id();
        Ok(Self {
            memory,
            recorded,
            progress: counter(stats, mode.stat())?,
        })
    }

    fn available(&self, mode: Mode, entry: &Entry, experimental: bool) -> bool {
        !self.recorded.contains_key(&entry.0) && mode.can_add(entry, experimental)
    }

    fn towards_target(&self, mode: Mode, experimental: bool) -> BTreeSet<usize> {
        let mut candidates: Vec<_> = mode
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| mode.counts(entry) && self.available(mode, entry, experimental))
            .collect();
        candidates.sort_by_key(|(i, entry)| (!entry.4, *i));
        candidates
            .into_iter()
            .take(mode.target().saturating_sub(self.progress) as usize)
            .map(|(i, _)| i)
            .collect()
    }
}

#[derive(Default)]
struct Outcome {
    added: usize,
    checklist: u32,
}

fn apply(
    save: &mut Save,
    mode: Mode,
    selected: &BTreeSet<usize>,
    experimental: bool,
    examined: bool,
) -> Result<Outcome, String> {
    let stats = Table::read(save)?;
    let view = Snapshot::read(save, &stats, mode)?;
    let mut keys = Vec::new();
    let mut counted = 0;
    let mut variants = 0;
    for &index in selected {
        let entry = mode
            .entries()
            .get(index)
            .ok_or("Choose a known compendium record.")?;
        if view.recorded.contains_key(&entry.0) {
            continue;
        }
        if !view.available(mode, entry, experimental) {
            return Err(format!(
                "{} needs the lower-confidence key option.",
                entry.2
            ));
        }
        keys.push(entry.0);
        counted += u32::from(mode.counts(entry));
        variants += u32::from(entry.3 == Role::Variant);
    }
    if keys.is_empty() {
        return Ok(Outcome::default());
    }

    let mut changes = BTreeMap::new();
    let mut add =
        |qual, value| stats.queue_story(&mut changes, STUDIED, qual, Scalar::Int(i64::from(value)));
    let (progress, qualifier) = match mode {
        Mode::Animals => {
            let old = counter(&stats, ANIMAL_PAGES)?;
            add(
                ANIMAL_PAGES,
                old + counted.min(ANIMAL_DISPLAY_CAP.saturating_sub(old)),
            )?;
            (
                view.progress
                    .checked_add(counted)
                    .ok_or("The animal discovery counter is full.")?,
                "animalsdiscovered",
            )
        }
        Mode::Weapons => {
            let qual = game_hash("weapons");
            let old = counter(&stats, qual)?;
            let total = old
                .checked_add(counted + variants)
                .ok_or("The weapon discovery counter is full.")?;
            add(qual, total)?;
            (
                view.progress + counted.min(STANDARD_ISSUE_COUNT.saturating_sub(view.progress)),
                "weaponsdiscovered",
            )
        }
    };
    add(mode.stat(), progress)?;
    let target = mode.target();
    let percent = progress.min(target) as f32 / target as f32 * 100.0;
    queue_checklist_changes(&stats, &mut changes, &[(game_hash(qualifier), percent)])?;

    let mut staged = save.clone();
    stats.write_changes(&mut staged, &changes)?;
    completion::mirror_integer_stats(&mut staged, &stats.integer_changes(&changes))?;
    view.memory.append(
        &mut staged,
        &keys,
        if mode == Mode::Animals && examined {
            3
        } else {
            1
        },
    )?;
    *save = staged;
    Ok(Outcome {
        added: keys.len(),
        checklist: progress - view.progress,
    })
}

#[derive(Default)]
pub(crate) struct Panel {
    mode: Mode,
    kind: Option<Role>,
    search: String,
    only_missing: bool,
    experimental: bool,
    examined: bool,
    selected: BTreeSet<usize>,
    preview: Option<usize>,
    cached: Option<(u64, Mode, Result<Snapshot, String>)>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let prior = self.mode;
        studio_ui::tabs(
            ui,
            &mut self.mode,
            [(Mode::Animals, "Animals"), (Mode::Weapons, "Weapons")],
        );
        if prior != self.mode {
            self.experimental = false;
            self.kind = None;
            self.preview = None;
            self.search.clear();
            self.status.clear();
        }
        let mode = self.mode;
        if self.cached.as_ref().map(|(rev, group, _)| (*rev, *group))
            != Some((save.revision(), mode))
        {
            self.cached = Some((
                save.revision(),
                mode,
                Table::read(save).and_then(|s| Snapshot::read(save, &s, mode)),
            ));
            self.selected.clear();
        }
        let snapshot = match &self.cached.as_ref().unwrap().2 {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        let target = mode.target();
        let limit = match mode {
            Mode::Animals => "animals studied",
            Mode::Weapons => "standard-issue weapons",
        };
        ui.label(format!(
            "{} / {target} {limit} for the checklist · {} discoveries recorded",
            snapshot.progress,
            snapshot.recorded.len()
        ));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search).hint_text(match mode {
                    Mode::Animals => "Find an animal…",
                    Mode::Weapons => "Find a weapon or variant…",
                }),
            );
            ui.checkbox(&mut self.only_missing, "Undiscovered only");
        });
        if mode == Mode::Weapons {
            studio_ui::tabs(
                ui,
                &mut self.kind,
                [
                    (None, "All weapon entries"),
                    (Some(Role::Standard), "Standard issue"),
                    (Some(Role::Variant), "Variants"),
                    (Some(Role::Other), "Other"),
                ],
            );
            if ui
                .checkbox(
                    &mut self.experimental,
                    "Include lower-confidence game keys",
                )
                .changed()
            {
                self.selected
                    .retain(|&i| mode.can_add(&mode.entries()[i], self.experimental));
            }
            ui.weak("Use Armory to change the weapons or variants a character carries.");
        } else {
            if ui.checkbox(&mut self.experimental, "Include additional wildlife without page credit").changed() {
                self.selected.retain(|&i| mode.can_add(&mode.entries()[i], self.experimental));
            }
            ui.checkbox(&mut self.examined, "Set the examined flag on new animals");
        }
        let entries = mode.entries();
        let needle = self.search.trim().to_lowercase();
        let typed_key = game_hash(&needle);
        let mut visible: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                self.kind.is_none_or(|role| entry.3 == role)
                    && (!self.only_missing || !snapshot.recorded.contains_key(&entry.0))
                    && (needle.is_empty()
                        || entry.2.to_lowercase().contains(&needle)
                        || entry.1.contains(&needle)
                        || entry.0 == typed_key
                        || format!("{:08x}", entry.0).contains(needle.trim_start_matches("0x")))
            })
            .collect();
        visible.sort_by(|(_, a), (_, b)| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
        let eligible = |entry: &Entry| snapshot.available(mode, entry, self.experimental);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select shown discoveries").clicked() {
                self.selected
                    .extend(visible.iter().filter(|(_, e)| eligible(e)).map(|(i, _)| *i));
            }
            if ui
                .add_enabled(
                    snapshot.progress < target,
                    egui::Button::new(format!("Select enough for {target}")),
                )
                .clicked()
            {
                self.selected = snapshot.towards_target(mode, self.experimental);
                if self.selected.len() < target.saturating_sub(snapshot.progress) as usize {
                    self.status =
                        "There are fewer eligible entries than the checklist needs.".into();
                }
            }
            if ui.button("Clear discovery selection").clicked() {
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
            .id_salt(("discovery-compendium-list", mode.group()))
            .max_height(218.);
        studio_ui::vice_scroll(ui, list, |ui| {
            for (index, entry) in visible {
                ui.horizontal_wrapped(|ui| {
                    ui.push_id(entry.0, |ui| {
                        let mut selected = self.selected.contains(&index);
                        if ui
                            .add_enabled(
                                eligible(entry),
                                egui::Checkbox::new(&mut selected, &entry.2),
                            )
                            .changed()
                        {
                            if selected {
                                self.selected.insert(index);
                            } else {
                                self.selected.remove(&index);
                            }
                        }
                        if ui.small_button("Preview").clicked() {
                            self.preview = Some(index);
                        }
                    });
                    if mode == Mode::Weapons {
                        ui.weak(entry.3.label());
                    }
                    if let Some(flag) = snapshot.recorded.get(&entry.0) {
                        ui.weak(format!("Recorded · flag {flag}"));
                    } else if entry.4 {
                        ui.weak("Verified game key");
                    } else {
                        ui.weak("Optional · unverified in game");
                    }
                });
            }
        });
        if let Some(index) = self.preview {
            let entry = &entries[index];
            let size = egui::vec2(ui.available_width().min(150.), 76.);
            ui.horizontal_wrapped(|ui| {
                match mode {
                    Mode::Weapons => {
                        let ident = if entry.1.is_empty() {
                            catalog::items().iter()
                                .find(|item| item.group == "Weapons" && game_hash(&item.id) == entry.0)
                                .map_or("", |item| item.id.as_str())
                        } else {
                            &entry.1
                        };
                        if !catalog::item_art(ui, "Weapons", ident, "", size) {
                            catalog::glyph_preview(ui, "Weapons", size);
                        }
                    }
                    Mode::Animals => catalog::glyph_preview(ui, "Animals", size),
                }
                ui.vertical(|ui| {
                    ui.strong(&entry.2);
                    ui.weak(format!("{} · {:08X}", entry.3.label(), entry.0));
                });
            });
        }
        ui.collapsing("Other recorded discoveries", |ui| {
            let known: BTreeSet<_> = entries.iter().map(|entry| entry.0).collect();
            let list = egui::ScrollArea::vertical()
                .id_salt("other-discoveries")
                .max_height(116.);
            studio_ui::vice_scroll(ui, list, |ui| {
                for (id, flag) in snapshot
                    .recorded
                    .iter()
                    .filter(|(id, _)| !known.contains(id))
                {
                    let label = DATA
                        .other_animals
                        .iter()
                        .find(|(key, _)| key == id)
                        .map_or("Unknown name", |(_, label)| label.as_str());
                    ui.label(format!("{label} · {id:08X} · flag {flag}"));
                }
            });
        });
        if ui
            .add_enabled(
                !self.selected.is_empty(),
                studio_ui::primary("Record selected discoveries"),
            )
            .clicked()
        {
            match apply(save, mode, &self.selected, self.experimental, self.examined) {
                Ok(result) if result.added > 0 => {
                    self.status = format!(
                        "{} entries discovered · {} counted toward the checklist counter",
                        result.added, result.checklist
                    );
                    return true;
                }
                Ok(_) => self.status = "Those discoveries are already recorded.".into(),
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
    fn discovery_compendium_has_unique_mapped_ids_and_separate_weapon_roles() {
        assert_eq!(
            DATA.animals
                .iter()
                .map(|entry| entry.0)
                .collect::<BTreeSet<_>>()
                .len(),
            259
        );
        assert_eq!(
            DATA.weapons
                .iter()
                .map(|entry| entry.0)
                .collect::<BTreeSet<_>>()
                .len(),
            235
        );
        assert_eq!(
            DATA.weapons
                .iter()
                .filter(|entry| entry.4 && entry.3 == Role::Standard)
                .count(),
            66
        );
        assert_eq!(
            DATA.weapons
                .iter()
                .filter(|entry| entry.4 && entry.3 == Role::Variant)
                .count(),
            130
        );
    }

    #[test]
    fn study_page_membership_is_separate_from_optional_text_aliases() {
        assert_eq!(DATA.animals.iter().filter(|a| Mode::Animals.counts(a)).count(), 232);
        for (mode, ids) in [
            (Mode::Animals, [0x9d60cdcb, 0xc8b62bda]),
            (Mode::Weapons, [0xf575ff13, 0xb6bbbe49]),
        ] {
            for id in ids {
                let row = mode.entries().iter().find(|x| x.0 == id).unwrap();
                assert!(!mode.counts(row) && row.3 == Role::Other);
                assert!(!mode.can_add(row, false) && mode.can_add(row, true));
            }
        }
    }

    fn assert_reference(name: &str, actual: &Save, expected: &Save) {
        for (id, raw) in expected.section_bodies() {
            if [SECTION, 0x0635cbd9, 0x3000010d].contains(&id) {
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
