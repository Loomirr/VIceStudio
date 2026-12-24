//! Capacity attributes 0..3 are copied at 30..33 (health, stamina, melee stamina, special
//! ability), matched against each save's own stat table.
use crate::save::{Save, game_hash};
use eframe::egui;
use serde_json::Value;
use std::collections::HashMap;

#[path = "character_physique.rs"]
mod physique;
#[path = "character_profile.rs"]
mod profile;

const CHARACTER: u32 = 0x22a87829;
const STATS: u32 = 0x0635cbd9;
const CHARACTERS: [&str; 2] = ["Lucia", "Jason"];
const CAPACITIES: [(&str, &str); 4] = [
    ("Health", "healthmax"),
    ("Stamina", "staminamax"),
    ("Melee stamina", "meleestaminamax"),
    ("Focus", "specialabilitymax"),
];
const RECORDS: &str = "/$0x7a47cb05/$0x22a87829/$0xdad204f6";
const STAT_ROOT: &str = "/$0x7a47cb05/$0x0635cbd9";
const STAT_TABLE: &str = "$0x085ee24c";
const STAT_VALUES: &str = "$0x450ce2f0";
const ATTRIBUTES: &str = "$0x749dbb9e";

#[derive(Clone, Debug)]
struct Capacity {
    paths: [String; 4],
    values: [u8; 4],
}

/// Two in-character attributes and the two linked integer statistics for each bar.
type Capacities = [[Option<Capacity>; 4]; 2];

fn array(value: &Value) -> Option<(&[Value], &'static str)> {
    if let Some(items) = value.as_array() {
        return Some((items, ""));
    }
    Some((value.get("$data")?.as_array()?, "/$data"))
}

fn hash_word(value: &Value) -> Option<u32> {
    let word = value.as_i64()?;
    (i32::MIN as i64..=u32::MAX as i64)
        .contains(&word)
        .then_some(word as u32)
}

/// Story slots keep trained points and rank at 100 or less, but the game can raise
/// the character's own attribute above that (105 seen in a story slot).
fn capacity_value(value: &Value) -> Option<u8> {
    u8::try_from(value.as_u64()?).ok()
}

impl Capacity {
    /// Values above 100 are shown but not edited until their meaning is known.
    fn editable(&self) -> bool {
        self.values.iter().all(|v| *v <= 100)
    }
}

struct IntegerStats<'a> {
    values: &'a [Value],
    root: String,
    locations: HashMap<[u32; 3], Option<usize>>,
}

impl<'a> IntegerStats<'a> {
    fn row(&self, name: &str, qualifier: &str, owner: u32) -> Option<usize> {
        self.locations
            .get(&[game_hash(name), game_hash(qualifier), owner])
            .copied()
            .flatten()
    }

    fn path(&self, row: usize) -> String {
        format!("{}/{row}", self.root)
    }
}

fn integer_stats(document: &Value) -> Result<IntegerStats<'_>, String> {
    let stats = document
        .pointer(STAT_ROOT)
        .ok_or("Character statistics are unavailable.")?;
    let table = stats
        .get(STAT_TABLE)
        .ok_or("The integer statistics table is missing.")?;
    let column = |v: &Value, key: &str| -> Result<(), String> {
        if v.get(key).and_then(array).is_some() {
            Ok(())
        } else {
            Err(format!("Missing statistics column {key}."))
        }
    };
    let name_keys = ["$0x50983a95", "$0x592f1d24", "$0xe93457ea"];
    let index_keys = ["$0x92f37a48", "$0x4d20ff5b", "$0x46be9d78"];
    for key in name_keys {
        column(stats, key)?;
    }
    for key in index_keys {
        column(table, key)?;
    }
    let names = name_keys.map(|key| array(&stats[key]).unwrap().0);
    let indices = index_keys.map(|key| array(&table[key]).unwrap().0);
    let (stat_values, stat_suffix) = array(&table[STAT_VALUES]).ok_or("Missing stat values.")?;
    if indices.iter().any(|c| c.len() != stat_values.len()) {
        return Err("Misaligned statistics rows.".into());
    }
    let mut locations: HashMap<[u32; 3], Option<usize>> = HashMap::new();
    for row in 0..stat_values.len() {
        let mut triple = [0; 3];
        for axis in 0..3 {
            let index = indices[axis][row]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok());
            triple[axis] = index
                .and_then(|i| names[axis].get(i))
                .and_then(hash_word)
                .ok_or("Unrecognized stat name, qualifier or owner index.")?;
        }
        locations
            .entry(triple)
            .and_modify(|found| *found = None)
            .or_insert(Some(row));
    }
    Ok(IntegerStats {
        values: stat_values,
        root: format!("{STAT_ROOT}/{STAT_TABLE}/{STAT_VALUES}{stat_suffix}"),
        locations,
    })
}

type Attributes<'a> = [Option<(&'a [Value], String)>; 2];
type Records<'a> = [Option<(usize, &'a Value)>; 2];

fn named_records(characters: &Value) -> Result<Records<'_>, String> {
    let records = characters
        .pointer(RECORDS)
        .and_then(Value::as_array)
        .ok_or("Character records are unavailable.")?;
    let mut result: Records<'_> = [None, None];
    for (index, record) in records.iter().enumerate() {
        let raw = &record["$0xacec22be"];
        let Some(name) = raw
            .get("$data")
            .unwrap_or(raw)
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
        else {
            continue;
        };
        let Some(person) = CHARACTERS
            .iter()
            .position(|c| game_hash(&c.to_lowercase()) == name)
        else {
            continue;
        };
        if result[person].is_some() {
            return Err("Duplicate character record.".into());
        }
        result[person] = Some((index, record));
    }
    Ok(result)
}

fn attributes(characters: &Value) -> Result<Attributes<'_>, String> {
    let mut result: Attributes<'_> = Default::default();
    for (person, record) in named_records(characters)?.into_iter().enumerate() {
        if let Some((index, record)) = record {
            let (attrs, attr_suffix) =
                array(&record[ATTRIBUTES]).ok_or("Missing character attributes.")?;
            result[person] = Some((
                attrs,
                format!("{RECORDS}/{index}/{ATTRIBUTES}{attr_suffix}"),
            ));
        }
    }
    Ok(result)
}

/// Character section and the in-character attribute slots that mirror dirt
/// (RPG dirtiness and skin dirtiness, each stored / 100 in every story slot).
pub(crate) const CHARACTER_SECTION: u32 = CHARACTER;
pub(crate) const DIRT_ATTRIBUTES: [usize; 2] = [17, 23];

/// Paths and values of the given attribute slots for Lucia (0) or Jason (1).
pub(crate) fn attribute_fields(
    characters: &Value,
    person: usize,
    slots: &[usize],
) -> Result<Vec<(String, u64)>, String> {
    let all = attributes(characters)?;
    let (values, path) = all
        .get(person)
        .and_then(Option::as_ref)
        .ok_or("This character has no attribute record.")?;
    slots
        .iter()
        .map(|&slot| {
            let value = values
                .get(slot)
                .and_then(Value::as_u64)
                .ok_or("Unsupported character attribute record.")?;
            Ok((format!("{path}/{slot}"), value))
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn physique_story_slots() -> Vec<(String, Save)> {
    physique::tests::story_slots()
}

fn stat_owner(person: usize) -> u32 {
    game_hash(&format!("char{}", CHARACTERS[person].to_lowercase()))
}

fn inspect(save: &Save) -> Result<Capacities, String> {
    let character_doc = save.section_json(CHARACTER)?;
    let stat_doc = save.section_json(STATS)?;
    let stats = integer_stats(&stat_doc)?;
    let mut result: Capacities = Default::default();
    for (person, attributes) in attributes(&character_doc)?.into_iter().enumerate() {
        let (attrs, root) = attributes.ok_or("Could not identify both character records.")?;
        let owner = stat_owner(person);
        for (slot, (_, qualifier)) in CAPACITIES.iter().enumerate() {
            let stat_row = |name| stats.row(name, qualifier, owner);
            let (Some(points), Some(rank)) = (stat_row("points"), stat_row("rank")) else {
                continue;
            };
            let paths = [
                format!("{root}/{slot}"),
                format!("{root}/{}", slot + 30),
                stats.path(points),
                stats.path(rank),
            ];
            let [Some(a), Some(b), Some(c), Some(d)] = [
                attrs.get(slot),
                attrs.get(slot + 30),
                stats.values.get(points),
                stats.values.get(rank),
            ]
            .map(|v| v.and_then(capacity_value)) else {
                continue;
            };
            result[person][slot] = Some(Capacity {
                paths,
                values: [a, b, c, d],
            });
        }
    }
    Ok(result)
}

fn apply(save: &mut Save, person: usize, slot: usize, value: u8) -> Result<bool, String> {
    if value > 100 {
        return Err("Choose a capacity between 0 and 100.".into());
    }
    let records = inspect(save)?;
    let record = records
        .get(person)
        .and_then(|row| row.get(slot))
        .and_then(Option::as_ref)
        .ok_or("Cannot verify all four capacity fields in this save.")?;
    if !record.editable() {
        return Err("This bar is saved above 100, so it can't be edited yet.".into());
    }
    if record.values == [value; 4] {
        return Ok(false);
    }
    let mut draft = save.clone();
    for (section, start) in [(CHARACTER, 0), (STATS, 2)] {
        let changes: Vec<_> = (start..start + 2)
            .filter(|&i| record.values[i] != value)
            .map(|i| (record.paths[i].as_str(), Value::from(value)))
            .collect();
        if !changes.is_empty() {
            draft.patch_section(section, &changes)?;
        }
    }
    if inspect(&draft)?[person][slot].as_ref().map(|c| c.values) != Some([value; 4]) {
        return Err("The capacity edit failed read-back.".into());
    }
    *save = draft;
    Ok(true)
}

#[derive(Default)]
pub struct CharacterPanel {
    person: usize,
    cache: Option<(u64, Result<Capacities, String>)>,
    choices: [[u8; 4]; 2],
    message: String,
    physique: physique::Panel,
    profile: profile::Panel,
    profile_tab: bool,
}

impl CharacterPanel {
    pub fn has_pending(&self) -> bool {
        if self.physique.has_pending() || self.profile.has_pending() {
            return true;
        }
        let Some((_, Ok(rows))) = &self.cache else {
            return false;
        };
        rows.iter().zip(&self.choices).any(|(row, choices)| {
            row.iter()
                .zip(choices)
                .any(|(record, choice)| record.as_ref().is_some_and(|r| r.values[0] != *choice))
        })
    }

    pub(crate) fn is_jason(&self) -> bool {
        CHARACTERS[self.person] == "Jason"
    }
    /// What the last edit here was, for the list of changes.
    pub(crate) fn note(&self) -> String {
        let bar = self.message.trim_end_matches('.').replace(" capacity set to ", " bar at ");
        if !bar.is_empty() {
            return bar;
        }
        let who = CHARACTERS[self.person];
        if self.profile_tab { format!("{who} · Profile") } else { self.physique.note(self.person).unwrap_or(who).to_owned() }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        self.refresh(save);
        ui.horizontal_wrapped(|ui| {
            for (n, name) in CHARACTERS.iter().enumerate() {
                if crate::studio_ui::pill(ui, self.person == n, name, "").clicked() && self.person != n {
                    self.person = n;
                    self.message.clear();
                }
            }
        });
        ui.add_space(6.);
        crate::ocean::tabs(ui, &mut self.profile_tab, [(false, "Training & bars"), (true, "Profile & relationship")]);
        ui.add_space(8.);
        if self.profile_tab {
            return self.profile.show(ui, save, self.person);
        }
        if self.physique.show(ui, save, self.person) {
            self.message.clear();
            return true;
        }
        let values = match &self.cache.as_ref().unwrap().1 {
            Ok(items) => &items[self.person],
            Err(_) => {
                ui.weak("This save has no health, stamina or ability bars to edit.");
                return false;
            }
        };
        let mut change = None;
        let choices = &mut self.choices[self.person];
        crate::studio_ui::group(ui, "Maximum bars", |ui| {
            let across = if ui.available_width() >= 480. { CAPACITIES.len() } else { 2 };
            let mut bar = |ui: &mut egui::Ui, n: usize, name: &str| {
                ui.push_id(n, |ui| {
                    let Some(record) = &values[n] else {
                        ui.weak(format!("{name}: no linked record in this save."));
                        return;
                    };
                    let chosen = &mut choices[n];
                    if !record.editable() {
                        let saved = record.values[0];
                        crate::studio_ui::meter(ui, ("capacity", self.person, n), name, f32::from(saved) / 100., &saved.to_string());
                        ui.weak("The game saved this above 100, so it can't be edited yet.");
                        return;
                    }
                    crate::studio_ui::dial_slider(ui, ("capacity", self.person, n), name, chosen, 100);
                    ui.vertical_centered(|ui| {
                        if record.values != [*chosen; 4] {
                            if ui.add(crate::studio_ui::primary("Apply")).clicked() {
                                change = Some((n, *chosen));
                            }
                            if *chosen != record.values[0] && ui.button("Reset").clicked() {
                                *chosen = record.values[0];
                            }
                        }
                    });
                    if record.values != [record.values[0]; 4] {
                        ui.weak("The saved copies of this bar disagree. Apply sets them all.");
                    }
                });
            };
            for (row, names) in CAPACITIES.chunks(across).enumerate() {
                ui.columns(across, |cols| {
                    for (col, (name, _)) in names.iter().enumerate() {
                        bar(&mut cols[col], row * across + col, name);
                    }
                });
            }
        });
        if let Some((slot, value)) = change {
            match apply(save, self.person, slot, value) {
                Ok(true) => {
                    self.cache = Some((save.revision(), inspect(save)));
                    self.message = format!(
                        "{} · {} capacity set to {value}.",
                        CHARACTERS[self.person], CAPACITIES[slot].0
                    );
                    return true;
                }
                Ok(false) => self.message.clear(),
                Err(reason) => self.message = reason,
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        false
    }

    fn refresh(&mut self, save: &Save) {
        if self.cache.as_ref().map(|c| c.0) == Some(save.revision()) {
            return;
        }
        let parsed = inspect(save);
        if let Ok(rows) = &parsed {
            let previous = self
                .cache
                .as_ref()
                .and_then(|(_, result)| result.as_ref().ok());
            for (person, row) in rows.iter().enumerate() {
                for (i, record) in row.iter().enumerate() {
                    let old = previous.and_then(|rows| rows[person][i].as_ref());
                    let retain_draft = old.zip(record.as_ref()).is_some_and(|(old, new)| {
                        old.values == new.values && self.choices[person][i] != old.values[0]
                    });
                    if !retain_draft {
                        self.choices[person][i] = record.as_ref().map_or(0, |c| c.values[0]);
                    }
                }
            }
        }
        self.cache = Some((save.revision(), parsed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    const SAMPLE: &[u8] = include_bytes!("../fixtures/character-story.jsav");
    #[test]
    fn unapplied_capacity_survives_edits_to_unrelated_fields() {
        let mut save = Save::load(SAMPLE).unwrap();
        let mut panel = CharacterPanel::default();
        panel.refresh(&save);
        assert!(!panel.has_pending());
        panel.choices[1][2] = 81;
        assert!(panel.has_pending());
        apply(&mut save, 0, 0, 77).unwrap();
        panel.refresh(&save);
        assert_eq!(panel.choices[0][0], 77);
        assert_eq!(panel.choices[1][2], 81);
        assert!(panel.has_pending());
        apply(&mut save, 1, 2, 81).unwrap();
        panel.refresh(&save);
        assert!(!panel.has_pending());
    }
    #[test]
    fn capacity_changes_match_independently_generated_golden_file() {
        let mut save = Save::load(SAMPLE).unwrap();
        let before = save.clone();
        assert_eq!(
            inspect(&save).unwrap()[0][0].as_ref().unwrap().values,
            [50; 4]
        );
        assert!(apply(&mut save, 0, 0, 83).unwrap());
        assert!(apply(&mut save, 1, 2, 91).unwrap());
        assert_eq!(
            format!("{:x}", Sha256::digest(save.bytes())),
            "c04266141cff9cf8f81d3db4515701d3156a3e9503cd47840b6f25fbd13ccd62"
        );
        for id in [0xd3f59a5e, 0x6296c122, 0x46f14889] {
            assert_eq!(save.section_bytes(id), before.section_bytes(id));
        }
        let parsed = inspect(&save).unwrap();
        for (person, row) in parsed.iter().enumerate() {
            for (slot, cap) in row.iter().enumerate() {
                let value = match (person, slot) {
                    (0, 0) => 83,
                    (1, 2) => 91,
                    _ => 50,
                };
                assert_eq!(cap.as_ref().unwrap().values, [value; 4]);
            }
        }
        assert!(!apply(&mut save, 0, 0, 83).unwrap());
    }

    #[test]
    fn ambiguous_or_out_of_range_control_cannot_modify_other_values() {
        let mut save = Save::load(SAMPLE).unwrap();
        let path = format!("{STAT_ROOT}/{STAT_TABLE}/$0x92f37a48/1");
        save.patch_section(STATS, &[(&path, Value::from(0))])
            .unwrap();
        let original = save.bytes();
        assert!(apply(&mut save, 0, 0, 79).is_err());
        assert!(apply(&mut save, 1, 0, 101).is_err());
        assert_eq!(save.bytes(), original);
        assert!(apply(&mut save, 1, 0, 79).unwrap());
    }

    #[test]
    fn a_bar_above_100_is_shown_but_never_edited() {
        // Mirrors a story slot: attribute 105, trained points and rank 100.
        let mut save = Save::load(SAMPLE).unwrap();
        let bar = inspect(&save).unwrap()[1][0].clone().unwrap();
        let attributes: Vec<_> = bar.paths[..2].iter().map(|p| (p.as_str(), Value::from(105))).collect();
        save.patch_section(CHARACTER, &attributes).unwrap();
        let stats: Vec<_> = bar.paths[2..].iter().map(|p| (p.as_str(), Value::from(100))).collect();
        save.patch_section(STATS, &stats).unwrap();
        let read = inspect(&save).unwrap()[1][0].clone().unwrap();
        assert_eq!(read.values, [105, 105, 100, 100]);
        assert!(!read.editable());
        let original = save.bytes();
        for value in [0, 90, 100, 105] {
            assert!(apply(&mut save, 1, 0, value).is_err());
            assert_eq!(save.bytes(), original);
        }
        assert!(apply(&mut save, 1, 1, 77).unwrap());
        assert_eq!(inspect(&save).unwrap()[1][0].as_ref().unwrap().values, [105, 105, 100, 100]);
    }
}
#[cfg(test)]
pub(crate) fn rehearse_body(save: &mut Save) -> Result<bool, String> {
    physique::rehearse(save)
}
