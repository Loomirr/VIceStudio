//! Story inventory recipes and base-kit parts from Save Garage 1.52.0's
//! gundata, gunvariants and guns modules.
use super::*;
use serde::Deserialize;
use std::sync::OnceLock;
#[path = "armory_loadout.rs"]
mod loadout;
#[path = "armory_throwables.rs"]
pub(super) mod throwables;
pub(super) use loadout::{LockerState, WeaponInstance, instances, locker_states};

const HISTORY: &str = "$0x62edb0ef";
const DISCOVERY: u32 = 0xdbf71c51;

struct Recipe {
    id: u32,
    name: String,
    owners: Vec<usize>,
    tree: Vec<(i32, u32, u32, u32, bool)>,
    rare: bool,
}

impl<'de> Deserialize<'de> for Recipe {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Row {
            id: u32,
            name: Option<String>,
            owners: Vec<usize>,
            tree: Vec<(i32, u32, u32, u32, bool)>,
            #[serde(default)]
            rare: bool,
        }
        let row = Row::deserialize(deserializer)?;
        let name = match row.name {
            Some(name) => name,
            None if !row.tree.is_empty() => weapon_catalogue()
                .get(&row.id)
                .map(|item| item.title.clone())
                .ok_or_else(|| {
                    <D::Error as serde::de::Error>::custom("missing recipe catalogue caption")
                })?,
            None => return Err(<D::Error as serde::de::Error>::custom("missing explicit recipe caption")),
        };
        Ok(Self {
            id: row.id,
            name,
            owners: row.owners,
            tree: row.tree,
            rare: row.rare,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_recipe_caption_uses_catalogue_without_moving_recipe_data() {
        let raw: Value = serde_json::from_str(include_str!("../assets/armory-models.json")).unwrap();
        let rows = raw["recipes"].as_array().unwrap();
        assert_eq!(rows.len(), 16);
        for (row, recipe) in rows.iter().zip(&models().recipes) {
            assert!(row.get("name").is_none());
            assert_eq!(row["id"], json!(recipe.id));
            assert_eq!(row["owners"], json!(recipe.owners));
            assert_eq!(row["tree"], json!(recipe.tree));
            assert!(!recipe.rare);
            assert_eq!(weapon_catalogue()[&recipe.id].title, recipe.name);
        }
        let missing = r#"{"id":0,"owners":[0],"tree":[[-1,1,2,1,true]]}"#;
        assert!(serde_json::from_str::<Recipe>(missing).is_err());
        let empty_tree =
            r#"{"id":1668290678,"owners":[0],"tree":[],"rare":true}"#;
        assert!(serde_json::from_str::<Recipe>(empty_tree).is_err());
    }

    #[test]
    fn verified_rare_captions_do_not_change_owners_tree_or_rarity() {
        let data: Value =
            serde_json::from_str(include_str!("../assets/armory-extra-recipes.json")).unwrap();
        let mut derived = 0;
        let mut empty_trees = 0;
        let rows = data.as_array().unwrap();
        assert_eq!(rows.len(), 51);
        for row in rows {
            let recipe: Recipe = serde_json::from_value(row.clone()).unwrap();
            assert!(recipe.rare);
            assert_eq!(row["id"], json!(recipe.id));
            assert_eq!(row["owners"], json!(recipe.owners));
            assert_eq!(row["tree"], json!(recipe.tree));
            if recipe.tree.is_empty() {
                empty_trees += 1;
                assert!(row["name"].is_string());
            }
            if let Some(explicit) = row["name"].as_str() {
                assert_eq!(explicit, recipe.name);
            } else {
                derived += 1;
                assert_eq!(weapon_catalogue()[&recipe.id].title, recipe.name);
            }
        }
        assert_eq!(derived, 38);
        assert_eq!(empty_trees, 8);
    }

    #[test]
    fn independent_picker_captions_preserve_ordered_choices() {
        let raw: Value =
            serde_json::from_str(include_str!("../assets/armory-models.json")).unwrap();
        let groups = raw["mods"].as_array().unwrap();
        let models = models();
        let mut derived = 0;
        let mut id_captions = 0;
        let mut slot_id_captions = 0;
        for (raw_group, group) in groups.iter().zip(&models.mods) {
            assert_eq!(raw_group["gun"], json!(group.gun));
            assert_eq!(raw_group["kit"], json!(group.kit));
            let raw_items = raw_group["items"].as_array().unwrap();
            assert_eq!(raw_items.len(), group.items.len());
            for (row, part) in raw_items.iter().zip(&group.items) {
                assert_eq!(row["id"], json!(part.id));
                assert_eq!(row["slot"], json!(part.slot));
                if row["id_caption"] == true {
                    id_captions += 1;
                    assert_eq!(part.name, format!("Part {:08X}", part.id));
                } else if row["slot_id_caption"] == true {
                    slot_id_captions += 1;
                    assert_eq!(
                        part.name,
                        format!("{} · {:08X}", loadout::independent_slot_captions()[&part.slot], part.id)
                    );
                } else if let Some(name) = row["name"].as_str() {
                    assert_eq!(name, part.name.as_str());
                } else {
                    derived += 1;
                    assert_eq!(independent_picker_caption(part.id), Some(part.name.as_str()));
                }
            }
        }
        assert_eq!(groups.len(), 26);
        assert_eq!(models.mods.len(), groups.len());
        assert_eq!(derived, 40);
        assert_eq!(id_captions, 141);
        assert_eq!(slot_id_captions, 47);
        assert!(serde_json::from_str::<Part>(r#"{"id":0,"slot":1,"name":null}"#).is_err());
        assert!(serde_json::from_str::<Part>(
            r#"{"id":7,"slot":1,"name":"Override","id_caption":true}"#
        ).is_err());
        let generated: Part = serde_json::from_str(r#"{"id":10,"slot":1,"id_caption":true}"#).unwrap();
        assert_eq!(generated.name, "Part 0000000A");
        assert!(serde_json::from_str::<Part>(
            r#"{"id":7,"slot":0,"slot_id_caption":true}"#
        ).is_err());
        assert!(serde_json::from_str::<Part>(
            r#"{"id":7,"slot":1,"id_caption":true,"slot_id_caption":true}"#
        ).is_err());
    }

    #[test]
    fn add_part_requires_a_unique_model_local_part_id() {
        let row = |id, slot| Part { id, slot, name: "fixture".into() };
        let ordinary = Mods {
            gun: 5, kit: 7, items: vec![row(11, 13), row(17, 13)],
        };
        assert_eq!(ordinary.unique_part(11).unwrap().slot, 13);
        assert!(ordinary.unique_part(19).is_err());
        for second_slot in [13, 17] {
            let ambiguous = Mods {
                gun: 5, kit: 7, items: vec![row(11, 13), row(11, second_slot)],
            };
            assert_eq!(ambiguous.unique_part(11).err(),
                       Some("This part has more than one catalogue row for this weapon."));
        }
        let mut keys = BTreeSet::new();
        for pool in &models().mods {
            for part in &pool.items {
                assert!(keys.insert((pool.gun, part.id)));
                assert_eq!(pool.unique_part(part.id).unwrap().slot, part.slot);
            }
        }
        assert_eq!(keys.len(), 308);
    }

    #[test]
    fn collectible_menu_retains_all_supported_story_effects() {
        use sha2::{Digest, Sha256};

        let rows = legendary();
        assert_eq!(rows.len(), 29);
        assert!(rows.iter().all(|row| row.award.is_some()));
        assert_eq!(rows.iter().filter(|row| row.ps5).count(), 1);
        // Compare semantic fields and display order, independent of asset formatting.
        let digest = Sha256::digest(serde_json::to_vec(rows).unwrap());
        assert_eq!(
            format!("{digest:x}"),
            "2dd9b85ea5c1f4e6421caad38d36d24303639bdef89b6cfa04ca7a538c1cc6d8"
        );
    }

    const SAMPLE: &[u8] = include_bytes!("../fixtures/armory-story.jsav");
    // The Python fixture generator independently assembles the expected inventory.
    const GOLD: &str = include_str!("../fixtures/armory-jason-civilian.json");


    #[test]
    fn civilian_recipe_matches_expected_inventory_then_individual_part_is_scoped() {
        let mut save = Save::load(SAMPLE).unwrap();
        let data = save.section_json(INV).unwrap();
        let gun = game_hash("weaponspec_pistol_civilian_default");
        let old_discovery = save.section_bytes(DISCOVERY).unwrap().to_vec();
        assert!(apply(&mut save, 0, Action::Create(gun)).is_err());
        apply(&mut save, 1, Action::Create(gun)).unwrap();
        let mut restored = Save::load(&save.bytes()).unwrap();
        let with_gun = restored.section_json(INV).unwrap();
        let pos = format!("{PLAYERS}/1");
        let old_other = &data.pointer(PLAYERS).unwrap()[0];
        assert_eq!(&with_gun.pointer(PLAYERS).unwrap()[0], old_other);
        assert_eq!(
            *with_gun.pointer(&pos).unwrap(),
            serde_json::from_str::<Value>(GOLD).unwrap()
        );
        assert_eq!(restored.section_bytes(DISCOVERY).unwrap(), old_discovery);
        assert!(apply(&mut restored, 1, Action::Create(gun)).is_err());
        let first = &models().mods.iter().find(|m| m.gun == gun).unwrap().items[0];
        let instance = Armory::read(&with_gun, 1).unwrap().instances.unwrap()[0].guid;
        let part = Action::AddPart {
            instance,
            gun,
            part: first.id,
        };
        assert!(apply(&mut restored, 0, part).is_err());
        assert!(
            apply(
                &mut restored,
                1,
                Action::AddPart {
                    instance,
                    gun,
                    part: 0xdeadbeef
                }
            )
            .is_err()
        );
        let before = restored.bytes();
        assert_eq!(before, save.bytes());
        apply(&mut restored, 1, part).unwrap();
        let mut persisted = Save::load(&restored.bytes()).unwrap();
        let edited = persisted.section_json(INV).unwrap();
        let before_inv = with_gun.pointer(&pos).unwrap();
        let after_inv = edited.pointer(&pos).unwrap();
        for key in before_inv.as_object().unwrap().keys() {
            if ![LISTS[0], ITEMS, PARENTS].contains(&key.as_str()) {
                assert_eq!(before_inv[key], after_inv[key]);
            }
        }
        let rows_before = rows(before_inv, 0).unwrap();
        let r = rows(after_inv, 0).unwrap();
        assert_eq!(r.len(), rows_before.len() + 1);
        for key in [GUID, PARENT, ITEM, SLOT, QTY, FLAG] {
            let a = column(&before_inv[LISTS[0]], key).unwrap();
            let b = column(&after_inv[LISTS[0]], key).unwrap();
            assert_eq!(a, &b[..a.len()]);
        }
        assert_eq!(r.last().unwrap().slot, first.slot);
        assert_eq!(r.last().unwrap().item, first.id);
        assert_eq!(
            column(&after_inv[LISTS[0]], FLAG).unwrap().last(),
            Some(&json!(false))
        );
        let view = Armory::read(&edited, 1).unwrap();
        let inst = &view.instances.as_ref().unwrap()[0];
        assert!(
            inst.owns_part(
                inst.base(models().mods.iter().find(|m| m.gun == gun).unwrap().kit)
                    .unwrap()
                    .guid,
                first.id
            )
        );
        assert_eq!(&edited.pointer(PLAYERS).unwrap()[0], old_other);
        let bytes = persisted.bytes();
        assert!(apply(&mut persisted, 1, part).is_err());
        assert_eq!(bytes, persisted.bytes());
    }

    #[test]
    fn every_packaged_loadout_adds_distinct_rows_for_its_character() {
        let mut save = Save::load(SAMPLE).unwrap();
        for owner in 0..OWNER.len() {
            let start = save.section_json(INV).unwrap();
            let other = format!("{PLAYERS}/{}", 1 - owner);
            let mut count = 0;
            for r in &models().recipes {
                if r.owners.contains(&owner) {
                    apply(&mut save, owner, Action::Create(r.id))
                        .unwrap_or_else(|e| panic!("{}: {e}", r.name));
                    count += 1;
                }
            }
            let data = Save::load(&save.bytes())
                .unwrap()
                .section_json(INV)
                .unwrap();
            let inventory = Armory::read(&data, owner).unwrap();
            assert_eq!(count, inventory.instances.as_ref().unwrap().len());
            assert_eq!(start.pointer(&other), data.pointer(&other));
            assert!(inventory.next_guid(&data).is_ok());
        }
    }

    #[test]
    fn each_packaged_add_part_choice_reopens_under_the_exact_kit_or_rejects_atomically() {
        let clean = Save::load(SAMPLE).unwrap();
        let mut tested = 0;
        for recipe in &models().mods {
            let model = recipe.gun;
            let mut baseline = clean.clone();
            apply(&mut baseline, 1, Action::Create(model)).unwrap();
            let original = baseline.section_json(INV).unwrap();
            let view = Armory::read(&original, 1).unwrap();
            let weapon = view.instances.as_ref().unwrap().iter()
                .find(|w| w.id == model).unwrap();
            let expected_kit = weapon.base(recipe.kit).unwrap().guid;
            let owner = format!("{PLAYERS}/{}", view.player);
            let before_rows = rows(original.pointer(&owner).unwrap(), 0).unwrap();
            for part in &recipe.items {
                let mut edited = baseline.clone();
                let action = Action::AddPart { instance: weapon.guid, gun: model, part: part.id };
                tested += 1;
                if weapon.owns_part(expected_kit, part.id) {
                    assert!(apply(&mut edited, 1, action).is_err(), "{}", part.name);
                    assert_eq!(edited.bytes(), baseline.bytes(), "{}", part.name);
                    continue;
                }
                apply(&mut edited, 1, action).unwrap_or_else(|e| panic!("{}: {e}", part.name));
                let reopened = Save::load(&edited.bytes()).unwrap();
                let data = reopened.section_json(INV).unwrap();
                let after_rows = rows(data.pointer(&owner).unwrap(), 0).unwrap();
                assert_eq!(after_rows.len(), before_rows.len() + 1, "{}", part.name);
                for (a, b) in before_rows.iter().zip(&after_rows) {
                    assert_eq!(
                        (a.guid, a.parent, a.item, a.slot, a.quantity, a.equipped),
                        (b.guid, b.parent, b.item, b.slot, b.quantity, b.equipped),
                        "{} altered an existing row", part.name,
                    );
                }
                let tail = after_rows.last().unwrap();
                assert_eq!(
                    (tail.parent, tail.item, tail.slot, tail.quantity, tail.equipped),
                    (expected_kit, part.id, part.slot, 1, false),
                    "{}", part.name,
                );
                assert_eq!(original.pointer(&format!("{PLAYERS}/0")), data.pointer(&format!("{PLAYERS}/0")));
            }
        }
        assert_eq!(tested, 308);
    }

    #[test]
    fn normalized_recipe_rules_and_trees_match_public_contract() {
        use sha2::{Digest, Sha256};
        let frozen: Value =
            serde_json::from_str(include_str!("../tools/armory_audit/armory-recipe-contract.json")).unwrap();
        let recipes = &models().recipes;
        let first_rare = recipes.iter().position(|r| r.rare).unwrap();
        for (key, cohort) in [("standard", &recipes[..first_rare]), ("rare", &recipes[first_rare..])] {
            let grants: Vec<_> = cohort.iter().map(|r| (r.id, &r.owners, r.rare)).collect();
            let trees: Vec<_> = cohort.iter().map(|r| (r.id, &r.tree)).collect();
            let g = Sha256::digest(serde_json::to_vec(&grants).unwrap());
            let t = Sha256::digest(serde_json::to_vec(&trees).unwrap());
            let actual = json!({
                "recipes": cohort.len(),
                "owner_cases": cohort.iter().map(|r| r.owners.len()).sum::<usize>(),
                "ordered_rows": cohort.iter().map(|r| r.tree.len()).sum::<usize>(),
                "no_child_recipes": cohort.iter().filter(|r| r.tree.is_empty()).count(),
                "grants_sha256": format!("{g:x}"),
                "trees_sha256": format!("{t:x}"),
            });
            assert_eq!(actual, frozen[key], "{key} recipe contract");
        }
    }

    #[test]
    fn packaged_recipe_tree_survives_reopen_without_changing_other_sections() {
        let original = Save::load(SAMPLE).unwrap();
        for recipe in &models().recipes {
            for &owner in &recipe.owners {
                let mut edited = original.clone();
                apply(&mut edited, owner, Action::Create(recipe.id)).unwrap();
                let reopened = Save::load(&edited.bytes()).unwrap();
                let data = reopened.section_json(INV).unwrap();
                let view = Armory::read(&data, owner).unwrap();
                let weapon = view.instances.as_ref().unwrap().iter()
                    .find(|w| w.id == recipe.id).unwrap();
                let player = data.pointer(&format!("{PLAYERS}/{}", view.player)).unwrap();
                let mut children = rows(player, 0).unwrap();
                children.retain(|r| weapon.components.iter().any(|c| c.guid == r.guid));
                assert_eq!(children.len(), recipe.tree.len(), "{}", recipe.name);
                for (at, &(parent, item, slot, quantity, equipped)) in recipe.tree.iter().enumerate() {
                    let row = &children[at];
                    let expected_parent = if parent == -1 {
                        weapon.guid
                    } else {
                        assert!((0..at).contains(&(parent as usize)), "{}", recipe.name);
                        children[parent as usize].guid
                    };
                    assert_eq!(
                        (row.parent, row.item, row.slot, row.quantity, row.equipped),
                        (expected_parent, item, slot, u64::from(quantity), equipped),
                        "{} row {at}", recipe.name,
                    );
                }
                for (id, body) in original.section_bodies().filter(|(id, _)| *id != INV) {
                    assert_eq!(reopened.section_bytes(id).unwrap(), body, "{}", recipe.name);
                }
            }
        }
    }

    #[test]
    fn unknown_inventory_fields_and_undiscovered_recipes_are_rejected_atomically() {
        let mut s = Save::load(SAMPLE).unwrap();
        let gun = game_hash("weaponspec_pistol_service_default");
        let path = format!("{PLAYERS}/0/{}", LISTS[2]);
        let mut w = s.section_json(INV).unwrap().pointer(&path).unwrap().clone();
        w["$0x11223344"] = json!([]);
        s.patch_section(INV, &[(&path, w)]).unwrap();
        let before = s.bytes();
        assert!(apply(&mut s, 0, Action::Create(gun)).is_err());
        assert_eq!(s.bytes(), before);
        let mut s = Save::load(SAMPLE).unwrap();
        let section = s.section_json(DISCOVERY).unwrap();
        let path = "/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4";
        let mut groups = section.pointer(path).unwrap().clone();
        let e = groups
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|e| e["$0x53786a88"] == 5)
            .unwrap();
        let i = column(e, "$0x872289a1")
            .unwrap()
            .iter()
            .position(|v| word(v) == Ok(gun))
            .unwrap();
        array_mut(e, "$0x4b621302").unwrap()[i] = 0.into();
        s.patch_section(DISCOVERY, &[(path, groups)]).unwrap();
        let before = s.bytes();
        assert!(apply(&mut s, 0, Action::Create(gun)).is_err());
        assert_eq!(s.bytes(), before);
    }

    #[test]
    fn fifty_weapon_inventory_stays_inside_each_viewport_and_every_weapon_is_reachable() {
        let options: Vec<_> = (0..50)
            .map(|i| {
                (
                    i,
                    format!("A weapon with a much longer display name than a cell allows {i}"),
                )
            })
            .collect();
        for width in [260., 360., 740., 1150.] {
            let ctx = egui::Context::default();
            let mut picker = WeaponPicker::default();
            let mut seen = BTreeSet::new();
            for p in 0..50 {
                picker.page = p;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 660.),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let area = ui.available_rect_before_wrap();
                        for (id, rect) in picker.page_grid(ui, &options) {
                            assert!(
                                rect.left() >= area.left() - 0.5
                                    && rect.right() <= area.right() + 0.5,
                                "{width} px: {rect:?} vs {area:?}"
                            );
                            assert!(rect.bottom() <= area.top() + 170.);
                            seen.insert(id);
                        }
                        assert!(ui.min_rect().right() <= area.right() + 0.5);
                    });
                });
                if seen.len() == 50 {
                    break;
                }
            }
            assert_eq!(seen.len(), 50);
        }
    }
}
#[derive(Deserialize)]
#[serde(try_from = "PickerPart")]
struct Part {
    id: u32,
    slot: u32,
    name: String,
}

#[derive(Deserialize)]
struct PickerPart {
    id: u32,
    slot: u32,
    name: Option<String>,
    #[serde(default)]
    id_caption: bool,
    #[serde(default)]
    slot_id_caption: bool,
}

fn independent_picker_caption(id: u32) -> Option<&'static str> {
    static LABELS: OnceLock<std::collections::HashMap<u32, String>> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/armory-component-captions.json"))
            .expect("packaged independent component captions")
    })
    .get(&id)
    .map(String::as_str)
}

impl TryFrom<PickerPart> for Part {
    type Error = &'static str;

    fn try_from(row: PickerPart) -> Result<Self, Self::Error> {
        let name = match (row.name, row.id_caption, row.slot_id_caption) {
            (Some(name), false, false) => name,
            (None, true, false) => format!("Part {:08X}", row.id),
            (None, false, true) => {
                let prefix = loadout::independent_slot_captions()
                    .get(&row.slot)
                    .filter(|caption| !caption.is_empty())
                    .ok_or("missing independent picker slot caption")?;
                format!("{prefix} · {:08X}", row.id)
            }
            (None, false, false) => independent_picker_caption(row.id)
                .ok_or("missing independent picker caption")?
                .to_owned(),
            _ => return Err("conflicting picker caption sources"),
        };
        Ok(Self {
            id: row.id,
            slot: row.slot,
            name,
        })
    }
}
#[derive(Deserialize)]
struct Mods {
    gun: u32,
    kit: u32,
    items: Vec<Part>,
}
impl Mods {
    fn unique_part(&self, id: u32) -> Result<&Part, &'static str> {
        let mut matches = self.items.iter().filter(|part| part.id == id);
        let part = matches.next().ok_or("This part is incompatible with the selected weapon.")?;
        if matches.next().is_some() {
            return Err("This part has more than one catalogue row for this weapon.");
        }
        Ok(part)
    }
}
#[derive(Deserialize)]
struct Models {
    recipes: Vec<Recipe>,
    mods: Vec<Mods>,
}
fn models() -> &'static Models {
    static MODELS: OnceLock<Models> = OnceLock::new();
    MODELS.get_or_init(|| {
        let mut models: Models = serde_json::from_str(include_str!("../assets/armory-models.json"))
            .expect("packaged armory recipes");
        let rare: Vec<Recipe> =
            serde_json::from_str(include_str!("../assets/armory-extra-recipes.json"))
                .expect("bundled rare weapon recipes");
        models.recipes.extend(rare);
        models
    })
}

pub(super) fn discoveries(save: &Save) -> Result<BTreeSet<u32>, String> {
    let data = save.section_json(DISCOVERY)?;
    let groups = data
        .pointer("/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4")
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let mut matching = groups
        .iter()
        .filter(|g| g["$0x53786a88"].as_u64() == Some(5));
    let group = matching.next().ok_or(LAYOUT)?;
    let names = column(group, "$0x872289a1")?;
    let flags = column(group, "$0x4b621302")?;
    if matching.next().is_some() || names.len() != flags.len() {
        return Err(LAYOUT.into());
    }
    names
        .iter()
        .zip(flags)
        .filter(|(_, f)| f.as_u64() == Some(1))
        .map(|(n, _)| word(n))
        .collect()
}

pub(crate) struct Row {
    pub(crate) guid: u64,
    pub(crate) parent: u64,
    pub(crate) item: u32,
    pub(crate) slot: u32,
    pub(crate) equipped: bool,
    pub(crate) quantity: u64,
    pub(crate) index: usize,
}
pub(crate) fn rows(inv: &Value, list: usize) -> Result<Vec<Row>, String> {
    let parents = column(inv, PARENTS)?;
    let list = inv.get(*LISTS.get(list).ok_or(LAYOUT)?).ok_or(LAYOUT)?;
    let gs = column(list, GUID)?;
    let ps = column(list, PARENT)?;
    let ids = column(list, ITEM)?;
    let slots = column(list, SLOT)?;
    let flags = column(list, FLAG)?;
    let quantities = column(list, QTY)?;
    if [
        ps.len(),
        ids.len(),
        slots.len(),
        flags.len(),
        quantities.len(),
    ]
    .iter()
    .any(|&n| n != gs.len())
    {
        return Err(LAYOUT.into());
    }
    gs.iter()
        .enumerate()
        .map(|(i, g)| {
            let p = usize::try_from(ps[i].as_u64().ok_or(LAYOUT)?).map_err(|_| LAYOUT)?;
            Ok(Row {
                index: i,
                guid: guid(g)?,
                parent: guid(parents.get(p).ok_or(LAYOUT)?)?,
                item: word(&ids[i])?,
                slot: word(&slots[i])?,
                equipped: flags[i].as_bool().ok_or(LAYOUT)?,
                quantity: quantities[i].as_u64().ok_or(LAYOUT)?,
            })
        })
        .collect()
}

fn unique<'a>(mut matches: impl Iterator<Item = &'a Row>) -> Result<&'a Row, String> {
    let row = matches.next().ok_or(LAYOUT)?;
    if matches.next().is_some() {
        return Err(LAYOUT.into());
    }
    Ok(row)
}
fn container(main: &[Row], root: u64) -> Result<u64, String> {
    let c = unique(main.iter().filter(|r| {
        r.item == game_hash("weapon_container") && r.slot == game_hash("slotid_weapon_container")
    }))?;
    if c.parent != root {
        return Err(LAYOUT.into());
    }
    Ok(c.guid)
}
fn array_mut<'a>(node: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>, String> {
    // Damage mode state is a char_array in title-written saves.
    let value = node.get(key).ok_or(LAYOUT)?;
    if key == "$0x73d707b5" && value["$content"] == "char_array" {
        if value.get("$data").is_some_and(|data| {
            !data
                .as_array()
                .is_some_and(|rows| rows.iter().all(|v| v.as_u64().is_some_and(|n| n <= 255)))
        }) {
            return Err("Unrecognized weapon damage-mode column.".into());
        }
    } else {
        column(node, key)?;
    }
    let value = node.get_mut(key).ok_or(LAYOUT)?;
    if value.is_array() {
        return value.as_array_mut().ok_or_else(|| LAYOUT.into());
    }
    value
        .as_object_mut()
        .ok_or(LAYOUT)?
        .entry("$data")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| LAYOUT.into())
}

fn parent_index(inv: &mut Value, parent: u64) -> Result<usize, String> {
    let entries = array_mut(inv, PARENTS)?;
    for (i, val) in entries.iter().enumerate() {
        if guid(val)? == parent {
            return Ok(i);
        }
    }
    let i = entries.len();
    entries.push(json!(parent as i64));
    Ok(i)
}

fn push_row(inv: &mut Value, list: usize, fields: &[(&str, Value)]) -> Result<(), String> {
    let rows = &mut inv[LISTS[list]];
    let n = column(rows, GUID)?.len();
    if rows.as_object().map(|o| o.len()) != Some(fields.len()) {
        return Err(LAYOUT.into());
    }
    for (key, v) in fields {
        let values = array_mut(rows, key)?;
        if values.len() != n {
            return Err(LAYOUT.into());
        }
        values.push(v.clone());
    }
    let registered = array_mut(inv, ITEMS)?;
    if registered.len() >= 5328 {
        return Err("The inventory is full.".into());
    }
    registered.push(json!((n << 4) | (list + 1)));
    Ok(())
}
pub(crate) fn add_child(
    inv: &mut Value,
    g: u64,
    parent: u64,
    item: u32,
    slot: u32,
    quantity: u32,
    equipped: bool,
) -> Result<(), String> {
    let p = parent_index(inv, parent)?;
    push_row(
        inv,
        0,
        &[
            (GUID, json!(g as i64)),
            (PARENT, json!(p)),
            (ITEM, json!(item)),
            (SLOT, json!(slot)),
            (QTY, json!(quantity)),
            (FLAG, json!(equipped)),
        ],
    )
}
fn add_history(inv: &mut Value, item: u32) -> Result<(), String> {
    let h = inv
        .get_mut(HISTORY)
        .and_then(Value::as_array_mut)
        .ok_or(LAYOUT)?;
    let hashes = h
        .iter()
        .map(|v| {
            if v.as_object().map(|o| o.len()) != Some(1) {
                return Err(LAYOUT);
            }
            let s = v["$data"]
                .as_str()
                .and_then(|s| s.strip_prefix("0x"))
                .ok_or(LAYOUT)?;
            if s.len() != 8 {
                return Err(LAYOUT);
            }
            u32::from_str_radix(s, 16).map_err(|_| LAYOUT)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if hashes.windows(2).any(|w| w[0] >= w[1]) {
        return Err(LAYOUT.into());
    }
    if let Err(pos) = hashes.binary_search(&item) {
        h.insert(pos, json!({"$data":format!("0x{item:08x}")}));
    }
    Ok(())
}
#[derive(Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(deny_unknown_fields)]
struct Legendary {
    kit: u32,
    gun: u32,
    slot: u32,
    name: String,
    award: Option<u32>,
    ps5: bool,
}
fn legendary() -> &'static [Legendary] {
    static KITS: OnceLock<Vec<Legendary>> = OnceLock::new();
    KITS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/story-finish-directory.json"))
            .expect("bundled legendary kits")
    })
}
fn add_legendary(
    inv: &mut Value,
    main: &[Row],
    first: u64,
    weapon: &Row,
    variant: &Legendary,
) -> Result<(), String> {
    let children: Vec<_> = main.iter().filter(|r| r.parent == weapon.guid).collect();
    if children
        .iter()
        .any(|r| r.slot != variant.slot || r.item == variant.kit || r.quantity != 1)
    {
        return Err("This weapon copy already has the kit or its mount is ambiguous.".into());
    }
    let flags = array_mut(&mut inv[LISTS[0]], FLAG)?;
    for row in children {
        *flags.get_mut(row.index).ok_or(LAYOUT)? = json!(false);
    }
    add_child(inv, first, weapon.guid, variant.kit, variant.slot, 1, true)?;
    const AWARDS: &str = "$0x767f4a33";
    const IDS: &str = "$0x1234eb01";
    const COUNT: &str = "$0x1085b437";
    if let Some(award) = variant.award
        && let Some(block) = inv.get_mut(AWARDS)
    {
        let ids = column(block, IDS)?
            .iter()
            .map(word)
            .collect::<Result<Vec<_>, _>>()?;
        let counts = column(block, COUNT)?;
        if ids.len() != counts.len() || counts.iter().any(|v| !v.is_u64()) {
            return Err("Unrecognized weapon award ledger.".into());
        }
        if !ids.contains(&award) {
            array_mut(block, IDS)?.push(json!(award as i32));
            array_mut(block, COUNT)?.push(json!(1));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Create(u32),
    Legendary { instance: u64, kit: u32 },
    AddPart { instance: u64, gun: u32, part: u32 },
    EnableFinish { instance: u64, kit: u64 },
    Switch(loadout::Switch),
    Material(loadout::MaterialChange),
    CopyParts(loadout::CopyParts),
}
pub(super) fn apply(save: &mut Save, owner: usize, action: Action) -> Result<(), String> {
    if let Action::CopyParts(request) = action {
        return loadout::apply_copy(save, owner, request);
    }
    if let Action::Material(change) = action {
        return loadout::apply_material(save, owner, change);
    }
    if let Action::Switch(change) = action {
        return loadout::apply_switch(save, owner, change);
    }
    if let Action::EnableFinish { instance, kit } = action {
        return loadout::enable_finish(save, owner, instance, kit);
    }
    let data = save.section_json(INV)?;
    let view = Armory::read(&data, owner)?;
    let (first, _) = view
        .next_guid(&data)
        .map_err(|e| format!("Weapon identifier allocation: {e}"))?;
    let path = format!("{PLAYERS}/{}", view.player);
    let old = data.pointer(&path).ok_or(LAYOUT)?;
    let mut inv = old.clone();
    let main = rows(old, 0).map_err(|e| format!("Main weapon inventory: {e}"))?;
    let guns = rows(old, 2).map_err(|e| format!("Weapon rows: {e}"))?;
    let container =
        container(&main, view.character_guid).map_err(|e| format!("Weapon container: {e}"))?;
    match action {
        Action::Create(id) => {
            let recipe = models()
                .recipes
                .iter()
                .find(|r| r.id == id && r.owners.contains(&owner))
                .ok_or("No recorded recipe for this character.")?;
            if !recipe.rare && !discoveries(save)?.contains(&id) {
                return Err("Discover this weapon in the story before adding it.".into());
            }
            if guns.iter().any(|r| r.item == id) {
                return Err("This character already has a record for that weapon.".into());
            }
            let parent = parent_index(&mut inv, container)?;
            let source = word(&inv["$0x3e226822"])?;
            push_row(
                &mut inv,
                2,
                &[
                    (GUID, json!(first as i64)),
                    (PARENT, json!(parent)),
                    (ITEM, json!(id)),
                    (SLOT, json!(game_hash("slotid_owned_weapons_0"))),
                    (QTY, json!(1)),
                    (FLAG, json!(false)),
                    ("$0x4b22373a", json!(0)),
                    ("$0xc0251e62", json!(u32::MAX)),
                    ("$0x73d707b5", json!(0)),
                    ("$0xce559722", json!(0)),
                    ("$0x37cd3fc1", json!(source)),
                    ("$0xc84eb3e9", json!(true)),
                    ("$0x0882cd47", json!(true)),
                    ("$0x590ad213", json!(false)),
                ],
            )?;
            let mut children = Vec::new();
            for &(parent_idx, item, slot, quantity, equipped) in &recipe.tree {
                let parent = if parent_idx == -1 {
                    first
                } else {
                    *children
                        .get(usize::try_from(parent_idx).map_err(|_| LAYOUT)?)
                        .ok_or(LAYOUT)?
                };
                let next = (first as u32)
                    .checked_add(children.len() as u32 + 1)
                    .ok_or("The inventory GUID counter is full.")?
                    as u64
                    | (first & 0xffffffff00000000);
                add_child(&mut inv, next, parent, item, slot, quantity, equipped)?;
                children.push(next);
            }
            add_history(&mut inv, id).map_err(|e| format!("Owned weapon history: {e}"))?;
        }
        Action::Legendary { instance, kit } => {
            let weapon = guns
                .iter()
                .find(|r| {
                    r.guid == instance
                        && r.parent == container
                        && r.slot == game_hash("slotid_owned_weapons_0")
                })
                .ok_or("Choose an owned base weapon.")?;
            let variant = legendary()
                .iter()
                .find(|v| v.kit == kit && v.gun == weapon.item)
                .ok_or("This legendary kit fits a different weapon.")?;
            add_legendary(&mut inv, &main, first, weapon, variant)?;
        }
        Action::EnableFinish { .. } | Action::Switch(_) | Action::Material(_) | Action::CopyParts(_) => unreachable!(),
        Action::AddPart {
            instance,
            gun,
            part,
        } => {
            let m = models()
                .mods
                .iter()
                .find(|m| m.gun == gun)
                .ok_or("No base-kit recipe for this weapon.")?;
            // Commands identify parts by item ID, not by choice index or slot.
            // A bad catalogue must not silently pick the first matching row.
            let part = m.unique_part(part)?;
            let weapon = view
                .instances
                .as_ref()
                .map_err(Clone::clone)?
                .iter()
                .find(|r| r.guid == instance && r.id == gun)
                .ok_or("This weapon instance is no longer owned.")?;
            let kit = weapon
                .base(m.kit)
                .ok_or("A unique base kit is required for this weapon instance.")?
                .guid;
            if main.iter().any(|r| r.parent == kit && r.item == part.id) {
                return Err("This character already owns that part for this weapon.".into());
            }
            add_child(&mut inv, first, kit, part.id, part.slot, 1, false)?;
        }
    }
    let (next, readback) = patch_weapon_inventory(save, &path, old, &inv)?;
    let after = Armory::read(&readback, owner)?;
    if match action {
        Action::Create(id) => !after
            .instances
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .any(|r| r.id == id && r.guid == first),
        Action::AddPart {
            instance,
            gun,
            part,
        } => !after
            .instances
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .any(|r| {
                r.id == gun
                    && r.guid == instance
                    && models()
                        .mods
                        .iter()
                        .find(|m| m.gun == gun)
                        .and_then(|m| r.base(m.kit))
                        .is_some_and(|k| r.owns_part(k.guid, part))
            }),
        Action::Legendary { instance, kit } => !after
            .instances
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .find(|w| w.guid == instance)
            .is_some_and(|w| {
                w.components
                    .iter()
                    .any(|k| k.guid == first && k.id == kit && k.parent == instance && k.equipped)
            }),
        Action::EnableFinish { .. } | Action::Switch(_) | Action::Material(_) | Action::CopyParts(_) => unreachable!(),
    } {
        return Err("Weapon failed ownership read-back.".into());
    }
    *save = next;
    Ok(())
}

// Patch changed columns without rebuilding any other inventory object.
fn patch_weapon_inventory(
    save: &Save,
    path: &str,
    old: &Value,
    inv: &Value,
) -> Result<(Save, Value), String> {
    let mut edits: Vec<(String, Value)> = Vec::new();
    for list in [LISTS[0], LISTS[2]] {
        for (key, value) in inv[list].as_object().ok_or(LAYOUT)? {
            if old[list][key] != *value {
                edits.push((format!("{path}/{list}/{key}"), value.clone()));
            }
        }
    }
    for key in [PARENTS, ITEMS, HISTORY, "$0x767f4a33"] {
        if old[key] != inv[key] {
            edits.push((format!("{path}/{key}"), inv[key].clone()));
        }
    }
    let mut next = save.clone();
    next.patch_section(
        INV,
        &edits
            .iter()
            .map(|(p, v)| (p.as_str(), v.clone()))
            .collect::<Vec<_>>(),
    )?;
    let readback = next.section_json(INV)?;
    if readback.pointer(path) != Some(inv) {
        return Err("Weapon failed inventory read-back.".into());
    }
    Ok((next, readback))
}

fn weapon_catalogue() -> &'static BTreeMap<u32, &'static catalog::Item> {
    static ITEMS: OnceLock<BTreeMap<u32, &'static catalog::Item>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        catalog::items()
            .iter()
            .filter(|i| i.group == "Weapons")
            .map(|i| (game_hash(&i.id), i))
            .collect()
    })
}
fn name(id: u32) -> String {
    weapon_catalogue()
        .get(&id)
        .map(|i| i.title.clone())
        .or_else(|| {
            models()
                .recipes
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.name.clone())
        })
        .unwrap_or_else(|| format!("Weapon {id:08X}"))
}

#[derive(Default)]
pub(super) struct WeaponPicker {
    query: String,
    page: usize,
    selected: Option<u64>,
    components: loadout::Browser,
    appearance: loadout::Materials,
    add_mode: bool,
    rare: bool,
    equipped_only: bool,
    part: Option<u32>,
}
impl WeaponPicker {
    pub(super) fn has_pending(&self) -> bool {
        self.appearance.has_pending() || self.components.has_pending()
    }
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview_finishes(&mut self) {
        self.components.preview_finishes();
    }
    pub(super) fn clear_staging(&mut self) {
        self.appearance.clear_pending();
        self.components.clear_staging();
    }
    // Explicitly size each button; a long name can never widen a column or push another offscreen.
    fn page_grid(
        &mut self,
        ui: &mut egui::Ui,
        options: &[(u64, String)],
    ) -> Vec<(u64, egui::Rect)> {
        let width = ui.available_width().max(1.);
        let gap = ui.spacing().item_spacing.x;
        let cols = (((width + gap) / (158. + gap)).floor() as usize).clamp(1, 5);
        let per_page = cols * 3;
        let pages = options.len().div_ceil(per_page).max(1);
        self.page = self.page.min(pages - 1);
        let previous_page = self.page;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.page -= 1;
            }
            ui.label(format!("{} / {}", self.page + 1, pages));
            if ui
                .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                .clicked()
            {
                self.page += 1;
            }
        });
        let cell_width = ((width - gap * (cols - 1) as f32) / cols as f32).max(1.);
        let page = &options[self.page * per_page..options.len().min((self.page + 1) * per_page)];
        if self.page != previous_page {
            self.selected = page.first().map(|(id, _)| *id);
            self.part = None;
        }
        let mut rects = Vec::with_capacity(page.len());
        for row in page.chunks(cols) {
            ui.horizontal(|ui| {
                for (id, label) in row {
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(cell_width, 29.), egui::Sense::click());
                    let selected = self.selected == Some(*id);
                    let style = ui.style().interact_selectable(&r, selected);
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(
                        rect,
                        4.,
                        if selected {
                            ui.visuals().selection.bg_fill
                        } else {
                            style.weak_bg_fill
                        },
                    );
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        label.clone(),
                        font,
                        style.text_color(),
                    );
                    job.wrap.max_width = (rect.width() - 16.).max(1.);
                    job.wrap.max_rows = 1;
                    job.wrap.overflow_character = Some('…');
                    let galley = ui.fonts(|f| f.layout_job(job));
                    painter.galley(
                        egui::pos2(rect.left() + 8., rect.center().y - galley.size().y / 2.),
                        galley,
                        style.text_color(),
                    );
                    if r.on_hover_text(label).clicked() {
                        self.selected = Some(*id);
                        self.part = None;
                    }
                    rects.push((*id, rect));
                }
            });
        }
        rects
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        pending: bool,
    ) -> Option<Action> {
        let editing = self.has_pending();
        let instances = match &view.instances {
            Ok(v) => v,
            Err(e) => {
                ui.label(format!("Weapon loadout unavailable. {e}"));
                return None;
            }
        };
        let previous_mode = self.add_mode;
        ui.add_enabled_ui(!editing, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.add_mode,
                    false,
                    format!("Owned weapons · {}", instances.len()),
                );
                ui.selectable_value(&mut self.add_mode, true, "Add a weapon");
            })
        });
        if self.add_mode != previous_mode {
            self.query.clear();
            self.page = 0;
            self.selected = None;
            self.part = None;
        }
        let mut options: Vec<(u64, String)> = if self.add_mode {
            ui.add_enabled(
                !editing,
                egui::Checkbox::new(&mut self.rare, "Include rare and mission weapons"),
            );
            models()
                .recipes
                .iter()
                .filter(|r| {
                    r.owners.contains(&view.owner)
                        && !view.recorded.contains(&r.id)
                        && (if r.rare {
                            self.rare
                        } else {
                            view.discovered.contains(&r.id)
                        })
                })
                .map(|r| (u64::from(r.id), name(r.id)))
                .collect()
        } else {
            ui.add_enabled(
                !editing,
                egui::Checkbox::new(&mut self.equipped_only, "Equipped only"),
            );
            let mut totals = BTreeMap::new();
            let mut counts = BTreeMap::new();
            for r in instances {
                *totals.entry(r.id).or_insert(0usize) += 1;
            }
            instances
                .iter()
                .map(|r| {
                    let count = counts.entry(r.id).or_insert(0usize);
                    *count += 1;
                    let label = if totals[&r.id] > 1 {
                        format!("{} · copy {}", name(r.id), count)
                    } else {
                        name(r.id)
                    };
                    (r, label)
                })
                .filter(|(weapon, _)| !self.equipped_only || weapon.equipped)
                .map(|(weapon, label)| (weapon.guid, label))
                .collect()
        };
        let filter = ui.add_enabled(
            !editing,
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Find a weapon")
                .desired_width(ui.available_width().min(260.)),
        );
        if filter.changed() {
            self.page = 0;
        }
        let query = self.query.trim().to_lowercase();
        options.retain(|(_, n)| n.to_lowercase().contains(&query));
        options.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        if options.is_empty() {
            ui.weak(if query.is_empty() {
                "No weapons available here."
            } else {
                "No matching weapons."
            });
            return None;
        }
        if !options.iter().any(|(id, _)| Some(*id) == self.selected) {
            self.selected = Some(options[0].0);
            self.part = None;
        }
        if ui.available_width() >= 730. {
            let left = 268.;
            let gap = 15.;
            let right = ui.available_width() - left - gap;
            return ui
                .horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(left);
                            crate::studio_ui::surface(10).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.strong(format!("{} weapons", options.len()));
                                ui.add_enabled_ui(!editing, |ui| {
                                    crate::studio_ui::vice_scroll(
                                        ui,
                                        egui::ScrollArea::vertical()
                                            .id_salt("armory-weapon-list")
                                            .max_height(388.)
                                            .min_scrolled_height(388.),
                                        |ui| {
                                            for (key, label) in &options {
                                                let detail = if let Some(weapon) = instances
                                                    .iter()
                                                    .find(|weapon| weapon.guid == *key)
                                                    .filter(|_| !self.add_mode)
                                                {
                                                    if weapon.equipped {
                                                        "Equipped".into()
                                                    } else {
                                                        format!(
                                                            "{} components",
                                                            weapon.components.len()
                                                        )
                                                    }
                                                } else {
                                                    "Available to add".into()
                                                };
                                                let item_id = if self.add_mode {
                                                    u32::try_from(*key).ok()
                                                } else {
                                                    instances
                                                        .iter()
                                                        .find(|w| w.guid == *key)
                                                        .map(|w| w.id)
                                                };
                                                let thumb = if ui.is_rect_visible(
                                                    egui::Rect::from_min_size(
                                                        ui.cursor().min,
                                                        egui::vec2(218., 52.),
                                                    ),
                                                ) {
                                                    item_id
                                                        .and_then(|id| weapon_catalogue().get(&id))
                                                        .and_then(|item| {
                                                            catalog::model_texture(
                                                                ui.ctx(),
                                                                &item.id,
                                                            )
                                                        })
                                                } else {
                                                    None
                                                };
                                                if crate::studio_ui::record_row_with_photo(
                                                    ui,
                                                    label,
                                                    &detail,
                                                    crate::studio_ui::Icon::Target,
                                                    self.selected == Some(*key),
                                                    thumb.as_ref(),
                                                )
                                                .clicked()
                                                {
                                                    self.selected = Some(*key);
                                                    self.part = None;
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(right);
                            self.weapon_details(ui, view, instances, &options, pending)
                        },
                    )
                    .inner
                })
                .inner;
        }
        ui.add_enabled_ui(!editing, |ui| self.page_grid(ui, &options));
        self.weapon_details(ui, view, instances, &options, pending)
    }

    fn weapon_details(
        &mut self,
        ui: &mut egui::Ui,
        view: &Armory,
        instances: &[WeaponInstance],
        options: &[(u64, String)],
        pending: bool,
    ) -> Option<Action> {
        let selected = self.selected?;
        let weapon = instances.iter().find(|w| w.guid == selected);
        let id = if self.add_mode {
            u32::try_from(selected).ok()?
        } else {
            weapon?.id
        };
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let size = egui::vec2(146., 84.);
                let has_image = weapon_catalogue()
                    .get(&id)
                    .is_some_and(|item| catalog::paint_item(ui, item, size));
                if !has_image {
                    catalog::glyph_preview(ui, "Weapons", size);
                }
                ui.vertical(|ui| {
                    if let Some((_, label)) = options.iter().find(|(key, _)| *key == selected) {
                        let heading = ui.heading(label);
                        if !self.add_mode {
                            heading.on_hover_text(format!("Inventory instance {selected:016X}"));
                        }
                    }
                    if let Some(weapon) = weapon.filter(|_| !self.add_mode) {
                        ui.weak(format!(
                            "{} · {} saved components",
                            OWNER[view.owner],
                            weapon.components.len()
                        ));
                    }
                    if has_image && !self.add_mode {
                        ui.weak("Model reference");
                    }
                });
            });
        });
        if self.appearance.has_pending() {
            return self.appearance.confirm(ui, pending);
        }
        if self.components.has_pending() {
            return self.components.confirm(ui, pending);
        }
        if self.add_mode {
            if models().recipes.iter().any(|r| r.id == id && r.rare) {
                ui.weak("Experimental story weapon. Check vehicle trunk storage after loading.");
            }
            return ui
                .add_enabled(
                    !pending,
                    egui::Button::new(format!("Add to {}’s draft inventory", OWNER[view.owner])),
                )
                .clicked()
                .then_some(Action::Create(id));
        }
        let weapon = weapon?;
        let mut grant = None;
        let choices: Vec<_> = legendary()
            .iter()
            .filter(|k| {
                k.gun == weapon.id
                    && !weapon
                        .components
                        .iter()
                        .any(|c| c.parent == weapon.guid && c.id == k.kit)
            })
            .collect();
        if !choices.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Legendary story finishes");
                for kit in choices {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!pending, egui::Button::new("Add and equip"))
                            .clicked()
                        {
                            grant = Some(Action::Legendary {
                                instance: weapon.guid,
                                kit: kit.kit,
                            });
                        }
                        ui.label(&kit.name);
                        if kit.ps5 {
                            ui.weak("Community report").on_hover_text(
                                "A PS5 player saw this item without the award entry. This VIce edit still needs a console test.",
                            );
                        } else {
                            ui.weak("Experimental");
                        }
                    });
                }
            });
        }
        if grant.is_some() {
            return grant;
        }

        if weapon.equipped {
            ui.weak("Weapon marked equipped in this save.");
        }
        if let Some(action) = loadout::show(
            ui,
            weapon,
            &mut self.components,
            view,
            pending,
            &mut self.appearance,
        ) {
            return Some(action);
        }
        if let Some((kit, base)) = models()
            .mods
            .iter()
            .find(|m| m.gun == id)
            .and_then(|m| weapon.base(m.kit).map(|base| (m, base)))
        {
            let available: Vec<_> = kit
                .items
                .iter()
                .filter(|p| !weapon.owns_part(base.guid, p.id))
                .collect();
            if available.is_empty() {
                ui.weak("All recorded parts for this base kit are owned.");
                return None;
            }
            if !available.iter().any(|p| Some(p.id) == self.part) {
                self.part = Some(available[0].id);
            }
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("armory-part")
                    .width(ui.available_width().min(230.))
                    .selected_text(
                        available
                            .iter()
                            .find(|p| Some(p.id) == self.part)
                            .map_or("", |p| p.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for p in &available {
                            ui.selectable_value(&mut self.part, Some(p.id), &p.name);
                        }
                    });
            });
            if ui
                .add_enabled(!pending, egui::Button::new("Add part to draft"))
                .clicked()
            {
                return self.part.map(|part| Action::AddPart {
                    instance: weapon.guid,
                    gun: id,
                    part,
                });
            }
        } else {
            ui.weak("No recorded extra parts for this weapon and kit.");
        }
        None
    }
}
