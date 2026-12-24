#[cfg(test)]
#[test]
#[ignore = "local story archive"]
fn story269_roundtrip() {
    let path = std::env::var_os("VICE_STORY_TRIAL").unwrap();
    let package = crate::package::Package::open(std::path::Path::new(&path)).unwrap();
    let mut checked = 0;
    for i in 0..package.slots.len() {
        let save = Save::load(&package.read_slot(i).unwrap()).unwrap();
        for owner in [Owner::Jason, Owner::Lucia] {
            let index = Wardrobe::read(&save, owner).unwrap().player_index;
            let mut draft = save.clone();
            clear(&mut draft, owner, index).unwrap();
            let reopened = Save::load(&draft.bytes()).unwrap();
            let data = reopened.section_json(APPEARANCE).unwrap();
            assert!(
                Cleanliness::read(data.pointer(&format!("{PLAYERS}/{index}/{RPG}")).unwrap())
                    .unwrap()
                    .is_clean()
            );
            assert!(
                save.section_bodies()
                    .filter(|(k, _)| *k != APPEARANCE)
                    .eq(reopened.section_bodies().filter(|(k, _)| *k != APPEARANCE))
            );
            checked += 1;
        }
    }
    println!("verified {checked} cases in {} slots", package.slots.len());
    assert!(checked > 0);
}
use crate::{
    character::{CHARACTER_SECTION, DIRT_ATTRIBUTES, attribute_fields},
    save::{Save, raw_at},
    wardrobe::{APPEARANCE, Owner, PLAYERS, Wardrobe, hash},
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const RPG: &str = "$0x86a96822";
const DIRT: &str = "$0x00621e80";
const SKIN: &str = "$0x7f35453e";
const SWEAT: &str = "$0x0a320cad";

#[derive(PartialEq)]
struct Cleanliness {
    dirt: u64,
    skin: u64,
    sweat: f64,
}

impl Cleanliness {
    fn read(data: &Value) -> Option<Self> {
        Some(Self {
            dirt: data.get(DIRT)?.as_u64()?,
            skin: data.get(SKIN)?.as_u64()?,
            sweat: data.get(SWEAT)?.as_f64()?,
        })
    }

    fn is_clean(&self) -> bool {
        self.dirt == 0 && self.skin == 0 && self.sweat == 0.0
    }
}

/// The in-character dirt attributes (17 and 23) for this owner. A slot without
/// a character section has nothing to mirror.
fn dirt_mirrors(save: &Save, owner: Owner) -> Result<Vec<(String, u64)>, String> {
    if save.section_bytes(CHARACTER_SECTION).is_none() {
        return Ok(Vec::new());
    }
    let person = match owner {
        Owner::Lucia => 0,
        Owner::Jason => 1,
    };
    attribute_fields(&save.section_json(CHARACTER_SECTION)?, person, &DIRT_ATTRIBUTES)
}

pub(super) fn panel(
    ui: &mut egui::Ui,
    view: &Wardrobe,
    save: &mut Save,
) -> Option<Result<String, String>> {
    let path = format!("{PLAYERS}/{}/{RPG}", view.player_index);
    let section = save.section_bytes(APPEARANCE)?;
    let data = serde_json::from_str(raw_at(section, &path).ok()?).ok()?;
    let values = Cleanliness::read(&data)?;
    let stale = dirt_mirrors(save, view.owner).is_ok_and(|m| m.iter().any(|(_, v)| *v != 0));
    let clicked = ui
        .horizontal_wrapped(|ui| {
            ui.weak(format!(
                "Dirt {} · Skin dirt {} · Sweat {}",
                values.dirt, values.skin, values.sweat
            ));
            ui.add_enabled(
                !values.is_clean() || stale,
                egui::Button::new("Clear dirt and sweat"),
            )
            .clicked()
        })
        .inner;
    clicked.then(|| {
        clear(save, view.owner, view.player_index)?;
        let name = match view.owner {
            Owner::Jason => "Jason",
            Owner::Lucia => "Lucia",
        };
        Ok(format!("Cleared dirt, skin dirt and sweat for {name}."))
    })
}

fn clear(save: &mut Save, owner: Owner, player_index: usize) -> Result<(), String> {
    let player_path = format!("{PLAYERS}/{player_index}");
    let path = format!("{player_path}/{RPG}");
    let mut expected = save.section_json(APPEARANCE)?;
    if expected.pointer(&format!("{player_path}/$key")).map(hash)
        != Some(Ok(owner.appearance_key()))
    {
        return Err("The character outfit record changed.".into());
    }
    let data = expected
        .pointer_mut(&path)
        .ok_or("This character has no dirt and sweat record.")?;
    let values = Cleanliness::read(data).ok_or("Unsupported dirt and sweat record.")?;
    let mirrors = dirt_mirrors(save, owner)?;
    if values.is_clean() && mirrors.iter().all(|(_, v)| *v == 0) {
        return Ok(());
    }

    let mut edits = Vec::new();
    for (field, changed, zero) in [
        (DIRT, values.dirt != 0, json!(0)),
        (SKIN, values.skin != 0, json!(0)),
        (SWEAT, values.sweat != 0.0, json!(0.0)),
    ] {
        if changed {
            data[field] = zero.clone();
            edits.push((format!("{path}/{field}"), zero));
        }
    }
    let mirror_edits: Vec<_> = mirrors
        .iter()
        .filter(|(_, v)| *v != 0)
        .map(|(path, _)| (path.clone(), json!(0)))
        .collect();
    let mut patches = BTreeMap::from([(APPEARANCE, edits)]);
    if !mirror_edits.is_empty() {
        patches.insert(CHARACTER_SECTION, mirror_edits);
    }
    let mut draft = save.clone();
    draft.patch_sections(patches)?;
    let reopened = Save::load(&draft.bytes())?;
    if reopened.section_json(APPEARANCE)? != expected
        || dirt_mirrors(&reopened, owner)?.iter().any(|(_, v)| *v != 0)
    {
        return Err("Dirt and sweat reset did not round-trip.".into());
    }
    *save = draft;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(jason_sweat: Value) -> (Save, usize, usize) {
        let mut save = Save::load(include_bytes!("../fixtures/wardrobe-story.jsav")).unwrap();
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap().player_index;
        let lucia = Wardrobe::read(&save, Owner::Lucia).unwrap().player_index;
        let mut section = save.section_json(APPEARANCE).unwrap();
        let players = section.pointer_mut(PLAYERS).unwrap();
        players[jason][RPG] =
            json!({(DIRT): 1551, (SKIN): 1866, (SWEAT): jason_sweat, "$0x2fd8f0da": 0.5});
        players[lucia][RPG] = json!({(DIRT): 493, (SKIN): 493, (SWEAT): 0.538186});
        save.replace_section(APPEARANCE, serde_json::to_vec(&section).unwrap())
            .unwrap();
        (save, jason, lucia)
    }

    #[test]
    fn resets_only_selected_character_fields_across_reload() {
        let (mut save, jason, _) = fixture(json!(0.549783));
        let original = save.clone();
        let mut expected = original.section_json(APPEARANCE).unwrap();
        let data = &mut expected.pointer_mut(PLAYERS).unwrap()[jason][RPG];
        data[DIRT] = json!(0);
        data[SKIN] = json!(0);
        data[SWEAT] = json!(0.0);
        clear(&mut save, Owner::Jason, jason).unwrap();
        let mut reopened = Save::load(&save.bytes()).unwrap();
        assert_eq!(reopened.section_json(APPEARANCE).unwrap(), expected);
        for (key, bytes) in original
            .section_bodies()
            .filter(|(key, _)| *key != APPEARANCE)
        {
            assert_eq!(reopened.section_bytes(key), Some(bytes));
        }
        let bytes = reopened.bytes();
        clear(&mut reopened, Owner::Jason, jason).unwrap();
        assert_eq!(reopened.bytes(), bytes);
    }

    /// Wardrobe fixture plus the character section, with dirt mirrored in attributes 17 and 23.
    fn with_character() -> (Save, usize, usize) {
        let (wardrobe, jason, lucia) = fixture(json!(0.549783));
        let character = Save::load(include_bytes!("../fixtures/character-story.jsav")).unwrap();
        let mut save = crate::save::with_extra_sections(
            &wardrobe,
            vec![(
                CHARACTER_SECTION,
                character.section_bytes(CHARACTER_SECTION).unwrap().to_vec(),
            )],
        );
        let doc = save.section_json(CHARACTER_SECTION).unwrap();
        let mut edits = Vec::new();
        for (person, values) in [(1, [15, 18]), (0, [4, 4])] {
            for ((path, _), value) in attribute_fields(&doc, person, &DIRT_ATTRIBUTES)
                .unwrap()
                .into_iter()
                .zip(values)
            {
                edits.push((path, json!(value)));
            }
        }
        save.patch_sections(BTreeMap::from([(CHARACTER_SECTION, edits)]))
            .unwrap();
        (save, jason, lucia)
    }

    #[test]
    fn clears_dirt_attribute_mirrors_for_the_selected_character_only() {
        let (mut save, jason, _) = with_character();
        let before = save.clone();
        clear(&mut save, Owner::Jason, jason).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        assert!(dirt_mirrors(&reopened, Owner::Jason).unwrap().iter().all(|(_, v)| *v == 0));
        assert_eq!(
            dirt_mirrors(&reopened, Owner::Lucia).unwrap(),
            dirt_mirrors(&before, Owner::Lucia).unwrap()
        );
        let doc = |s: &Save| s.section_json(CHARACTER_SECTION).unwrap();
        let (mut expected, actual) = (doc(&before), doc(&reopened));
        for (path, _) in dirt_mirrors(&before, Owner::Jason).unwrap() {
            *expected.pointer_mut(&path).unwrap() = json!(0);
        }
        assert_eq!(actual, expected);
        for (key, bytes) in before
            .section_bodies()
            .filter(|(key, _)| ![APPEARANCE, CHARACTER_SECTION].contains(key))
        {
            assert_eq!(reopened.section_bytes(key), Some(bytes));
        }

        // Stale mirrors alone (dirt already 0) are still repaired; then nothing changes.
        let mut stale = reopened.clone();
        let (path, _) = dirt_mirrors(&stale, Owner::Jason).unwrap().remove(1);
        stale
            .patch_sections(BTreeMap::from([(CHARACTER_SECTION, vec![(path, json!(7))])]))
            .unwrap();
        clear(&mut stale, Owner::Jason, jason).unwrap();
        assert!(dirt_mirrors(&stale, Owner::Jason).unwrap().iter().all(|(_, v)| *v == 0));
        let bytes = stale.bytes();
        clear(&mut stale, Owner::Jason, jason).unwrap();
        assert_eq!(stale.bytes(), bytes);
        // Undo restores the earlier snapshot.
        assert_eq!(dirt_mirrors(&Save::load(&before.bytes()).unwrap(), Owner::Jason).unwrap()[0].1, 15);
    }

    #[test]
    fn malformed_dirt_attribute_refuses_without_edits() {
        let (mut save, jason, _) = with_character();
        let (path, _) = dirt_mirrors(&save, Owner::Jason).unwrap().remove(0);
        save.patch_sections(BTreeMap::from([(CHARACTER_SECTION, vec![(path, json!("x"))])]))
            .unwrap();
        let bytes = save.bytes();
        assert!(clear(&mut save, Owner::Jason, jason).is_err());
        assert_eq!(save.bytes(), bytes);
    }

    #[test]
    #[ignore = "local story slots"]
    fn story_slots_clear_dirt_and_its_attribute_mirrors() {
        let mut checked = 0;
        for (name, save) in crate::character::physique_story_slots() {
            for owner in [Owner::Jason, Owner::Lucia] {
                let index = Wardrobe::read(&save, owner).unwrap().player_index;
                let rpg = format!("{PLAYERS}/{index}/{RPG}");
                let dirt = save.section_json(APPEARANCE).unwrap().pointer(&rpg).and_then(|d| Cleanliness::read(d)).unwrap();
                // Attributes mirror dirt / 100 in game-written slots.
                let mirrors: Vec<u64> = dirt_mirrors(&save, owner).unwrap().into_iter().map(|m| m.1).collect();
                assert_eq!(mirrors, [dirt.dirt / 100, dirt.skin / 100], "{name} {owner:?}");
                let mut draft = save.clone();
                clear(&mut draft, owner, index).unwrap();
                let reopened = Save::load(&draft.bytes()).unwrap();
                assert!(dirt_mirrors(&reopened, owner).unwrap().iter().all(|m| m.1 == 0));
                let other = if owner == Owner::Jason { Owner::Lucia } else { Owner::Jason };
                assert_eq!(dirt_mirrors(&reopened, other).unwrap(), dirt_mirrors(&save, other).unwrap());
                for (id, bytes) in save.section_bodies() {
                    if ![APPEARANCE, CHARACTER_SECTION].contains(&id) {
                        assert_eq!(reopened.section_bytes(id), Some(bytes), "{name} {id:08x}");
                    }
                }
                checked += 1;
            }
        }
        println!("verified {checked} dirt resets");
    }

    #[test]
    fn rejects_malformed_and_wrong_character_records_without_edits() {
        let (mut save, jason, lucia) = fixture(json!("unknown"));
        let bytes = save.bytes();
        assert!(clear(&mut save, Owner::Jason, jason).is_err());
        assert!(clear(&mut save, Owner::Jason, lucia).is_err());
        assert_eq!(save.bytes(), bytes);
    }
}
