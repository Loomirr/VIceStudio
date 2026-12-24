//! Story inventory recipes and base-kit parts, from weapon specs in game data and
//! the kit trees of game-written saves.
use super::*;
use serde::Deserialize;
use std::sync::OnceLock;
#[path = "armory_loadout.rs"]
mod loadout;
#[path="armory_spare_menu.rs"]
mod spare_menu;
#[path="armory_spares.rs"]
mod spares;
#[path = "armory_throwables.rs"]
pub(super) mod throwables;
pub(super) use loadout::{LockerState, WeaponInstance, instances, locker_states};

const WEATHERING: &str = "$0x73d707b5";
#[cfg(test)]
#[test]
#[ignore = "local story archive"]
fn story269_roundtrip() {
    let path = std::env::var_os("VICE_STORY_TRIAL").unwrap();
    let package = crate::package::Package::open(std::path::Path::new(&path)).unwrap();
    let mut checked = 0;
    for i in 0..package.slots.len() {
        let save = Save::load(&package.read_slot(i).unwrap()).unwrap();
        let doc = save.section_json(INV).unwrap();
        for owner in 0..2 {
            let view = Armory::read(&doc,owner).unwrap();
            let instances = view.instances.unwrap();
            if let Some(gun) = instances.iter().find(|g| g.weathering.is_some()) {
                let mut draft = save.clone();
                let from = gun.weathering.unwrap();
                apply_weathering(&mut draft,owner,gun.guid,gun.id,from,from.wrapping_add(1)).unwrap();
                let reopened = Save::load(&draft.bytes()).unwrap();
                assert!(save.section_bodies().filter(|(k,_)| *k!=INV).eq(reopened.section_bodies().filter(|(k,_)| *k!=INV)));
                checked += 1;
            }
        }
    }
    println!("verified {checked} cases in {} slots", package.slots.len());
    assert!(checked > 0);
}
const HISTORY: &str = "$0x62edb0ef";
const DISCOVERY: u32 = 0xdbf71c51;
const CREATE_OWNERS: [usize; 2] = [0, 1];

#[path = "armory_recipe_policy.rs"]
mod recipe_policy;
#[path="armory_assembly.rs"]
mod assembly;
#[path = "armory_native_builds.rs"]
mod native_builds;
#[path="armory_mount_options.rs"]
mod mounts;

struct Recipe {
    id: u32,
    name: String,
    tree: Vec<(i32, u32, u32, u32, bool)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &[u8] = include_bytes!("../fixtures/armory-story.jsav");

    #[test]
    fn owned_finish_panel_exposes_weathering() {
        let mut save = Save::load(SAMPLE).unwrap();
        let model = game_hash("weaponspec_pistol_service_default");
        apply(&mut save, 0, stock_assembly(model).unwrap().confirmed(0)).unwrap();
        let doc = save.section_json(INV).unwrap();
        let view = Armory::read(&doc, 0).unwrap();
        let gun = view.instances.as_ref().unwrap().iter().find(|w| w.id==model).unwrap();
        for width in [480., 1100.] {
            let ctx = egui::Context::default();
            crate::studio_ui::configure(&ctx);
            let mut picker = WeaponPicker::default();
            picker.smith_tab = smith::Tab::Finish;
            picker.selected = Some(gun.guid);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 820.))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(picker.show(ui, &view, false).is_none());
                });
            });
            let from = gun.weathering.unwrap();
            assert_eq!(picker.weathering_draft, Some(((0, gun.guid, from), from)));
        }
    }

    #[test]
    #[ignore = "writes the synthetic practice loadout"]
    fn write_armory_sample() {
        let mut save = Save::load(SAMPLE).unwrap();
        let mut added = [0, 0];
        for (owner, names) in [
            (0, ["pistol_service_default", "smg_micro_default", "shotgun_double_default", "autorifle_assault_default", "sniper_hunter_default"]),
            (1, ["pistol_civilian_default", "revolver_heavy_default", "smg_compact_default", "shotgun_combat_default", "tacrifle_hunting_default"]),
        ] {
            for name in names {
                let id = game_hash(&format!("weaponspec_{name}"));
                match stock_assembly(id).map_err(str::to_owned).and_then(|kit| apply(&mut save, owner, kit.confirmed(owner))) {
                    Ok(()) => added[owner] += 1,
                    Err(e) => println!("{name}: {e}"),
                }
            }
        }
        println!("verified {added:?} weapons");
        std::fs::write(std::env::var("VICE_SAMPLE_OUT").unwrap(), save.bytes()).unwrap();
    }

    #[test]
    fn weathering_updates_only_the_selected_owned_row() {
        let mut save = Save::load(SAMPLE).unwrap();
        let models = [
            game_hash("weaponspec_pistol_service_default"),
            game_hash("weaponspec_pistol_civilian_default"),
        ];
        for model in models {
            apply(&mut save, 0, stock_assembly(model).unwrap().confirmed(0)).unwrap();
        }

        let mut expected = save.section_json(INV).unwrap();
        let view = Armory::read(&expected, 0).unwrap();
        let weapon = view.instances.unwrap().into_iter().find(|row| row.id == models[1]).unwrap();
        let from = weapon.weathering.unwrap();
        let to = from.wrapping_add(1);
        let base = format!("{PLAYERS}/{}", view.player);
        let inventory = expected.pointer(&base).unwrap();
        let guns = rows(inventory, 2).unwrap();
        let index = guns.iter().find(|row| row.guid == weapon.guid).unwrap().index;
        let (_, suffix) = weathering_column(&inventory[LISTS[2]], guns.len()).unwrap();
        let path = format!("{base}/{}/{WEATHERING}{suffix}/{index}", LISTS[2]);
        *expected.pointer_mut(&path).unwrap() = json!(to);
        apply_weathering(&mut save, 0, weapon.guid, weapon.id, from, to).unwrap();
        assert_eq!(save.section_json(INV).unwrap(), expected);
        let before = save.bytes();
        assert!(apply_weathering(&mut save, 0, weapon.guid, weapon.id, from, to).is_err());
        assert_eq!(save.bytes(), before);

        let list = format!("{base}/{}", LISTS[2]);
        let ids = expected.pointer(&list).unwrap().get(ITEM).unwrap();
        let ids_suffix = if ids.is_array() { "" } else { "/$data" };
        let throwable = game_hash("weaponspec_thrown_grenade_default");
        save.patch_section(INV, &[
            (&format!("{list}/{ITEM}{ids_suffix}/{index}"), json!(throwable)),
        ]).unwrap();
        let before = save.bytes();
        assert!(apply_weathering(&mut save, 0, weapon.guid, throwable, to, from).is_err());
        assert_eq!(save.bytes(), before);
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


    const NEW_KNIVES: [u32; 3] = [1039114035, 1231642908, 2709222696];

    // Test fixture only. Active saves must already have a discovery record.
    pub(super) fn discovered_sample() -> Save {
        let mut save = Save::load(SAMPLE).unwrap();
        let path = "/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4";
        let mut groups = save.section_json(DISCOVERY).unwrap().pointer(path).unwrap().clone();
        let group = groups.as_array_mut().unwrap().iter_mut()
            .find(|g| g["$0x53786a88"] == 5).unwrap();
        let mut expected = discoveries(&save).unwrap();
        for id in NEW_KNIVES {
            if let Some(i) = column(group, "$0x872289a1").unwrap().iter().position(|v| word(v) == Ok(id)) {
                array_mut(group, "$0x4b621302").unwrap()[i] = json!(1);
            } else {
                array_mut(group, "$0x872289a1").unwrap().push(json!(id as i32));
                array_mut(group, "$0x4b621302").unwrap().push(json!(1));
            }
            expected.insert(id);
        }
        save.patch_section(DISCOVERY, &[(path, groups)]).unwrap();
        assert_eq!(discoveries(&save).unwrap(), expected);
        save
    }

    #[test]
    fn new_knives_require_discovery_and_reject_duplicate_grants() {
        let original = Save::load(SAMPLE).unwrap();
        let known = discoveries(&original).unwrap();
        let unlocked = discovered_sample();
        for owner in CREATE_OWNERS {
            for id in NEW_KNIVES {
                if !known.contains(&id) {
                    let mut locked = original.clone();
                    assert!(apply(&mut locked, owner, stock_assembly(id).unwrap()).is_err());
                    assert_eq!(locked.bytes(), original.bytes());
                }
                let mut copy = unlocked.clone();
                apply(&mut copy, owner, stock_assembly(id).unwrap()).unwrap();
                let before = copy.bytes();
                assert!(apply(&mut copy, owner, stock_assembly(id).unwrap()).is_err());
                assert_eq!(copy.bytes(), before);
            }
        }
    }


    #[test]
    fn create_refuses_unknown_owner_without_writing() {
        let mut save = Save::load(SAMPLE).unwrap();
        let original = save.bytes();
        for owner in [2, usize::MAX] {
            assert_eq!(apply(&mut save, owner, stock_assembly(0xA0F6D6A7).unwrap()).unwrap_err(), LAYOUT);
            assert_eq!(save.bytes(), original);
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
        assert!(apply(&mut s, 0, stock_assembly(gun).unwrap()).is_err());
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
        assert!(apply(&mut s, 0, stock_assembly(gun).unwrap()).is_err());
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
    #[test]
    fn native_assembly_routes_reopen_with_exact_tree_and_discovery_bytes() {
        let original = discovered_sample();
        let mut covered = 0;
        for &model in native_create_models() {
            assert!(recipe_policy::title(model).is_some());
            let kinds = assembly::kinds(model);
            assert!(!kinds.is_empty());
            for (kind, &label) in kinds.iter().enumerate() {
                let kind = u8::try_from(kind).unwrap();
                let positions = assembly::positions(model, label).unwrap();
                let mut picks = [0; 16];
                let mut mask = 0;
                let mut mounts = BTreeSet::new();
                let mut expected = Vec::new();
                if let Some((root, children)) = positions.split_first() {
                    let assembly::Position::Root(item, slot) = *root else { panic!("No root") };
                    expected.push((-1i32, item, slot));
                    for (index, child) in children.iter().enumerate() {
                        let assembly::Position::Child(item, slots) = child else { panic!("No child") };
                        if let Some((choice, &slot)) = slots.iter().enumerate()
                            .find(|(_, slot)| !mounts.contains(*slot))
                        {
                            mounts.insert(slot);
                            expected.push((0, *item, slot));
                            if slots.len() > 1 {
                                picks[index] = u8::try_from(choice + 1).unwrap();
                            }
                        } else {
                            mask |= 1 << index;
                        }
                    }
                }
                let raw = Action::Assemble(model, kind, mask, picks);
                for owner in CREATE_OWNERS {
                    let mut draft = original.clone();
                    let action = raw.confirmed(owner);
                    apply(&mut draft, owner, action)
                        .unwrap_or_else(|e| panic!("{model:08X}/{label}/{owner}: {e}"));
                    let bytes = draft.bytes();
                    let mut reopened = Save::load(&bytes).unwrap();
                    let inv = reopened.section_json(INV).unwrap();
                    let view = Armory::read(&inv, owner).unwrap();
                    let weapon = view.instances.as_ref().unwrap().iter().find(|w| w.id == model).unwrap();
                    let player = inv.pointer(&format!("{PLAYERS}/{}", view.player)).unwrap();
                    let components = rows(player, 0).unwrap().into_iter()
                        .filter(|r| weapon.components.iter().any(|part| part.guid == r.guid))
                        .collect::<Vec<_>>();
                    assert_eq!(components.len(), expected.len(), "{model:08X}/{label}");
                    for (part, &(parent, item, slot)) in components.iter().zip(&expected) {
                        let link = if parent < 0 { weapon.guid } else { components[parent as usize].guid };
                        assert_eq!((part.parent, part.item, part.slot, part.quantity, part.equipped),
                                   (link, item, slot, 1, true));
                    }
                    let sibling = format!("{PLAYERS}/{}", 1 - owner);
                    assert_eq!(inv.pointer(&sibling), original.section_json(INV).unwrap().pointer(&sibling));
                    for (section, body) in original.section_bodies().filter(|(id, _)| *id != INV) {
                        assert_eq!(reopened.section_bytes(section).unwrap(), body);
                    }
                    assert!(apply(&mut reopened, owner, action).is_err());
                    assert_eq!(reopened.bytes(), bytes);
                    covered += 1;
                }
            }
        }
        assert_eq!(covered, 246);
    }

    #[test]
    fn tested_native_spares_are_exact_unique_and_scoped() {
        let native: std::collections::HashMap<u32, (u32, std::collections::HashMap<u32, u32>, u32)> =
            serde_json::from_str(include_str!("../assets/native-spare-slots.json")).unwrap();
        let catalogue = spares::menu().unwrap();
        let owned = BTreeSet::new();
        let mut checked = 0;
        for (model, (kit, parts, root_slot)) in native {
            let scope = catalogue.stock_scope(model).unwrap();
            assert_eq!((scope.kit, scope.root_slot), (kit, root_slot));
            for (item, slot) in parts {
                let selection = catalogue.exact_selection(scope, item, slot, &owned).unwrap();
                assert_eq!((selection.choice.item, selection.choice.slot), (item, slot));
                assert!(!selection.choice.title.is_empty());
                assert!(catalogue.exact_selection(scope, item, 0, &owned).is_err());
                assert!(catalogue.exact_selection(scope, item, slot, &BTreeSet::from([item])).is_err());
                let wrong_kit = spare_menu::StockScope { kit: 0, ..scope };
                assert!(catalogue.exact_selection(wrong_kit, item, slot, &owned).is_err());
                checked += 1;
            }
        }
        assert_eq!(checked, 1666);
    }
}

fn generated_caption(item: u32, slot: u32, choice: usize) -> Option<&'static str> {
    static LABELS: OnceLock<std::collections::HashMap<String, Vec<String>>> = OnceLock::new();
    let labels = LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-picker-names.json"))
            .expect("native picker titles")
    });
    labels.get(&format!("{item:08X}/{slot:08X}"))
        .or_else(|| labels.get(&format!("{item:08X}")))?
        .get(choice)
        .map(String::as_str)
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
    // The weathering byte column is a char_array in title-written saves.
    let value = node.get(key).ok_or(LAYOUT)?;
    if key == WEATHERING && value["$content"] == "char_array" {
        if value.get("$data").is_some_and(|data| {
            !data
                .as_array()
                .is_some_and(|rows| rows.iter().all(|v| v.as_u64().is_some_and(|n| n <= 255)))
        }) {
            return Err("Unrecognized weapon weathering byte column.".into());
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

fn weathering_byte(value: &Value) -> Option<u8> {
    u8::try_from(value.as_u64()?).ok()
}

fn weathering_column(list: &Value, rows: usize) -> Option<(&[Value], &'static str)> {
    let column = list.get(WEATHERING)?;
    let (values, suffix) = if let Some(values) = column.as_array() {
        (values, "")
    } else if column["$content"] == "char_array" {
        (column["$data"].as_array()?, "/$data")
    } else {
        return None;
    };
    (values.len() == rows).then_some((values.as_slice(), suffix))
}

fn apply_weathering(
    save: &mut Save,
    owner: usize,
    weapon: u64,
    model: u32,
    from: u8,
    to: u8,
) -> Result<(), String> {
    let mut expected = save.section_json(INV)?;
    let view = Armory::read(&expected, owner)?;
    let selected = view.instances?.into_iter()
        .find(|row| row.guid == weapon && row.id == model && row.weathering == Some(from))
        .ok_or("The selected weapon or weathering byte changed.")?;
    let base = format!("{PLAYERS}/{}", view.player);
    let inventory = expected.pointer(&base).ok_or(LAYOUT)?;
    let guns = rows(inventory, 2)?;
    let row = unique(guns.iter().filter(|row| row.guid == selected.guid))?;
    let (_, suffix) = weathering_column(&inventory[LISTS[2]], guns.len()).ok_or(LAYOUT)?;
    let path = format!("{base}/{}/{WEATHERING}{suffix}/{}", LISTS[2], row.index);
    if from == to {
        return Ok(());
    }
    *expected.pointer_mut(&path).ok_or(LAYOUT)? = json!(to);
    let mut next = save.clone();
    next.patch_section(INV, &[(&path, json!(to))])?;
    if Save::load(&next.bytes())?.section_json(INV)? != expected {
        return Err("The weathering byte update could not be verified.".into());
    }
    *save = next;
    Ok(())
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
    Confirmed(usize, Creation),
    Spare(spares::Request),
    Assemble(u32,u8,u64,[u8;16]),
    CreatePreset(u32, u32),
    Legendary { instance: u64, kit: u32 },
    EnableFinish { instance: u64, kit: u64 },
    Switch(loadout::Switch),
    Material(loadout::MaterialChange),
    CopyParts(loadout::CopyParts),
    Weathering { weapon: u64, model: u32, from: u8, to: u8 },
}
#[derive(Clone, Copy)]
pub(super) enum Creation {
    Assemble(u32,u8,u64,[u8;16]),
    Preset(u32, u32),
}
impl Creation {
    fn action(self)->Action {
        match self {
            Self::Assemble(id,k,m,c)=>Action::Assemble(id,k,m,c),
            Self::Preset(id,p)=>Action::CreatePreset(id,p),
        }
    }
    fn model(self)->u32 {
        match self { Self::Assemble(id, ..) | Self::Preset(id, _)=>id }
    }
}
impl Action {
    fn creation(self)->Option<Creation>{
        Some(match self {
            Self::Assemble(id,k,m,c)=>Creation::Assemble(id,k,m,c),
            Self::CreatePreset(id,p)=>Creation::Preset(id,p),
            _=>return None,
        })
    }
    pub(super) fn confirmed(self, owner:usize)->Self {
        self.creation().map_or(self,|build|Self::Confirmed(owner,build))
    }
}
fn creation_visible(owner:usize, owned:bool, discovered:bool, show_undiscovered:bool)->bool {
    CREATE_OWNERS.contains(&owner) && !owned && (discovered || show_undiscovered)
}
pub(super) fn apply(save: &mut Save, owner: usize, action: Action) -> Result<(), String> {
    let (action, confirmed) = match action {
        Action::Confirmed(who, build) if who == owner => (build.action(),true),
        Action::Confirmed(..) => return Err("The character changed. Review this weapon again.".into()),
        _ => (action,false),
    };
    if matches!(action, Action::Assemble(..) | Action::CreatePreset(..)) && !CREATE_OWNERS.contains(&owner) {
        return Err(LAYOUT.into());
    }
    if let Action::Weathering { weapon, model, from, to } = action {
        return apply_weathering(save, owner, weapon, model, from, to);
    }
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
    let mut expected_children = Vec::new();
    match action {
        Action::Assemble(id, ..) | Action::CreatePreset(id, _) => {
            if native_create_models().binary_search(&id).is_err() {return Err("Unknown weapon.".into());}
            if !discoveries(save)?.contains(&id) && !confirmed {
                return Err("Discover this weapon in the story before adding it.".into());
            }
            if guns.iter().any(|r| r.item == id) {
                return Err("This character already has a record for that weapon.".into());
            }
            let assembled;
            let recipe = match action {
                Action::Assemble(_, kind, mask, choices) => {
                    assembled = assembly::chosen(id, kind, mask, choices)?;
                    &assembled
                }
                Action::CreatePreset(_, preset) => native_builds::resolve(id, preset)?,
                _ => unreachable!(),
            };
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
                expected_children.push((next,parent,item,slot,u64::from(quantity),equipped));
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
        Action::Confirmed(..) | Action::EnableFinish { .. } | Action::Switch(_) | Action::Material(_) | Action::CopyParts(_) | Action::Weathering { .. } => unreachable!(),
        Action::Spare(request) => {
            let w = view.instances.as_ref().map_err(Clone::clone)?.iter()
                .find(|w|w.guid == request.instance).ok_or("Reselect the weapon.")?;
            request.validate(owner,w)?;
            add_child(&mut inv, first, request.root, request.item, request.slot, 1, false)?;
            expected_children.push((first,request.root,request.item,request.slot,1,false));
        }
    }
    let (next, readback) = patch_weapon_inventory(save, &path, old, &inv)?;
    // Check serialized inventory links, including the exact selected slot, before
    // committing the staged save. A matching weapon or item ID is insufficient.
    if !expected_children.is_empty() {
        let persisted = rows(readback.pointer(&path).ok_or(LAYOUT)?, 0)?;
        if persisted.len() != main.len() + expected_children.len()
            || !persisted.iter().skip(main.len())
                .map(|r| (r.guid,r.parent,r.item,r.slot,r.quantity,r.equipped))
                .eq(expected_children)
        {
            return Err("The saved part positions did not match the selected build.".into());
        }
    }
    let after = Armory::read(&readback, owner)?;
    if match action {
        Action::Spare(q) => !after.instances.as_ref().map_err(Clone::clone)?.iter()
            .any(|w| w.guid == q.instance && w.id == q.gun && w.has_spare_row(
                first, q.root, q.item, q.slot,
            )),
        Action::Assemble(id, ..) | Action::CreatePreset(id, _) => !after
            .instances
            .as_ref()
            .map_err(Clone::clone)?
            .iter()
            .any(|r| r.id == id && r.guid == first),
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
        Action::Confirmed(..) | Action::EnableFinish { .. } | Action::Switch(_) | Action::Material(_) | Action::CopyParts(_) | Action::Weathering { .. } => unreachable!(),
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
        .or_else(|| recipe_policy::title(id))
        .unwrap_or_else(|| format!("Weapon {id:08X}"))
}

#[derive(Default)]
struct NativeAssemblyPicker {
    target: Option<(usize, u32)>,
    kind: u8,
    omit: u64,
    mounts: [u8; 16],
}

#[cfg(any(test, feature = "ui-capture"))]
pub(super) fn stock_assembly(id: u32) -> Result<Action, &'static str> {
    let kind = assembly::kinds(id).iter().position(|&name| name == "stock")
        .ok_or("No native stock assembly.")?;
    Ok(Action::Assemble(id, u8::try_from(kind).map_err(|_| "Invalid stock assembly.")?, 0, [0; 16]))
}

fn native_create_models() -> &'static [u32] {
    static MODELS: OnceLock<Vec<u32>> = OnceLock::new();
    MODELS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-create-models.json"))
            .expect("native Create models")
    })
}

fn assembly_kind_label(kind: &str) -> &str {
    match kind {
        "stock" => "Stock build",
        "regular" => "Regular build",
        "registered named" => "Registered kit",
        "weapon only" => "Weapon only",
        _ => kind,
    }
}

fn assembly_part_label(item: u32, slot: u32) -> String {
    static NAMES: OnceLock<BTreeMap<u32, String>> = OnceLock::new();
    independent_picker_caption(item)
        .or_else(|| {
            NAMES.get_or_init(|| {
                serde_json::from_str(include_str!("../assets/native-part-names.json"))
                    .expect("native weapon part names")
            }).get(&item).map(String::as_str)
        })
        .or_else(|| generated_caption(item, slot, 0))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let prefix = loadout::independent_slot_captions()
                .get(&slot)
                .map(String::as_str)
                .unwrap_or("Part");
            format!("{prefix} {item:08X}")
        })
}

fn assembly_mount_label(model: u32, kit: u32, item: u32, slot: u32) -> String {
    let known = mounts::options(model, kit, item)
        .iter()
        .find_map(|(label, address)| (*address == slot).then_some(label.as_str()));
    let fallback = loadout::independent_slot_captions().get(&slot).map(String::as_str);
    format!("{} · {slot:08X}", known.or(fallback).unwrap_or("Mount"))
}

fn describe_native_assembly(ui: &mut egui::Ui, model: u32, kind: u8, omit: u64, mounts: [u8; 16]) {
    let kinds = assembly::kinds(model);
    let Some(kind) = kinds.get(usize::from(kind)).copied() else { return };
    let Ok(positions) = assembly::positions(model, kind) else { return };
    ui.strong(assembly_kind_label(kind));
    let Some(assembly::Position::Root(kit, _)) = positions.first() else { return };
    for (index, position) in positions.iter().skip(1).take(64).enumerate() {
        let assembly::Position::Child(item, slots) = position else { continue };
        let omitted = omit & (1u64 << index) != 0;
        if omitted {
            ui.label(format!("Omit {}", assembly_part_label(*item, slots.first().copied().unwrap_or(0))));
        } else if slots.len() > 1 {
            let selected = mounts.get(index).copied().and_then(|choice| choice.checked_sub(1));
            if let Some(slot) = selected.and_then(|choice| slots.get(usize::from(choice))).copied() {
                ui.label(format!("{} · {}", assembly_part_label(*item, slot), assembly_mount_label(model, *kit, *item, slot)));
            }
        }
    }
}

impl NativeAssemblyPicker {
    fn set_kind(&mut self, kind: u8) {
        self.kind = kind;
        self.omit = 0;
        self.mounts = [0; 16];
    }

    fn show(&mut self, ui: &mut egui::Ui, view: &Armory, model: u32, pending: bool) -> Option<Action> {
        let kinds = assembly::kinds(model);
        let default_kind = kinds.iter().position(|kind| *kind == "stock").unwrap_or(0);
        if self.target != Some((view.owner, model)) || usize::from(self.kind) >= kinds.len() {
            self.target = Some((view.owner, model));
            self.set_kind(u8::try_from(default_kind).ok()?);
        }
        let Some(current_kind) = kinds.get(usize::from(self.kind)).copied() else {
            ui.weak("No supported assembly for this model.");
            return None;
        };
        if kinds.len() > 1 {
            egui::ComboBox::from_id_salt(("native-create-kind", view.owner, model))
                .selected_text(assembly_kind_label(current_kind))
                .show_ui(ui, |ui| {
                    for (index, kind) in kinds.iter().enumerate() {
                        let Ok(index) = u8::try_from(index) else { break };
                        if ui.add_enabled(!pending, egui::SelectableLabel::new(
                            self.kind == index, assembly_kind_label(kind),
                        )).clicked() && self.kind != index {
                            self.set_kind(index);
                        }
                    }
                });
        } else {
            ui.strong(assembly_kind_label(current_kind));
        }
        let kind = kinds[usize::from(self.kind)];
        let positions = assembly::positions(model, kind).ok()?;
        let parts = positions.get(1..).unwrap_or_default();
        if parts.len() > self.mounts.len() || parts.iter().any(|part| {
            !matches!(part, assembly::Position::Child(_, slots) if !slots.is_empty())
        }) {
            ui.weak("This assembly has unsupported part positions.");
            return None;
        }
        let kit = match positions.first() {
            Some(assembly::Position::Root(kit, _)) => *kit,
            None => 0,
            Some(_) => return None,
        };
        if !parts.is_empty() {
            ui.label("Starting parts");
        }
        for (index, position) in parts.iter().enumerate() {
            let assembly::Position::Child(item, slots) = position else { continue };
            let bit = 1u64 << index;
            let mut included = self.omit & bit == 0;
            let last = included && self.omit.count_ones() as usize + 1 == parts.len();
            let state = self.mounts.get(index).copied().unwrap_or(0);
            let shown_slot = state.checked_sub(1).and_then(|n| slots.get(usize::from(n))).copied().unwrap_or(slots[0]);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!pending && !last, egui::Checkbox::new(
                    &mut included, assembly_part_label(*item, shown_slot),
                )).on_hover_text(format!("Part {item:08X}")).changed() {
                    self.omit ^= bit;
                    if let Some(selected) = self.mounts.get_mut(index) {
                        *selected = 0;
                    }
                }
                if included && slots.len() > 1 {
                    if ui.max_rect().right() - ui.cursor().left() < 215. {
                        ui.end_row();
                    }
                    let state = &mut self.mounts[index];
                    egui::ComboBox::from_id_salt(("native-create-mount", view.owner, model, self.kind, index))
                        .selected_text(state.checked_sub(1).and_then(|n| slots.get(usize::from(n)))
                            .map_or_else(|| "Choose mount · experimental".into(), |slot| assembly_mount_label(model, kit, *item, *slot)))
                        .show_ui(ui, |ui| {
                            for (offset, slot) in slots.iter().enumerate() {
                                let Ok(choice) = u8::try_from(offset + 1) else { break };
                                if ui.add_enabled(!pending, egui::SelectableLabel::new(*state == choice,
                                    assembly_mount_label(model, kit, *item, *slot))).clicked() {
                                    *state = choice;
                                }
                            }
                        });
                }
            });
        }
        if (self.omit != 0 || self.mounts.iter().any(|&choice| choice != 0))
            && ui.add_enabled(!pending, egui::Button::new("Reset parts and mounts")).clicked()
        {
            self.set_kind(self.kind);
        }
        let assembled = assembly::chosen(model, self.kind, self.omit, self.mounts);
        if let Err(reason) = &assembled {
            ui.weak(*reason);
        }
        let discovered = view.discovered.contains(&model);
        let experimental_mounts = self.mounts.iter().any(|&choice| choice != 0);
        if experimental_mounts {
            ui.weak("Experimental mounts may change how the build appears in game.");
        }
        let caption = if !discovered {
            "Review experimental weapon".to_owned()
        } else if experimental_mounts {
            format!("Confirm mounts and add to {}’s draft inventory", OWNER[view.owner])
        } else {
            format!("Add to {}’s draft inventory", OWNER[view.owner])
        };
        ui.add_enabled(!pending && assembled.is_ok(), crate::studio_ui::primary(&caption)).clicked()
            .then_some(Action::Assemble(model, self.kind, self.omit, self.mounts))
    }
}

#[path = "armory_bench.rs"]
pub(super) mod bench;
#[path = "armory_smith.rs"]
mod smith;

#[derive(Default)]
pub(super) struct WeaponPicker {
    query: String,
    page: usize,
    selected: Option<u64>,
    components: loadout::Browser,
    appearance: loadout::Materials,
    assembly_picker: NativeAssemblyPicker,
    add_mode: bool,
    show_undiscovered: bool,
    confirm_create: Option<(usize,Creation)>,
    equipped_only: bool,
    spares: spares::Browser,
    smith_tab: smith::Tab,
    ammo_requested: bool,
    weathering_draft: Option<((usize, u64, u8), u8)>,
}
impl WeaponPicker {
    pub(super) fn has_pending(&self) -> bool {
        self.confirm_create.is_some() || self.appearance.has_pending() || self.components.has_pending()
    }
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview_finishes(&mut self) {
        self.smith_tab = smith::Tab::Parts;
    }
    pub(super) fn take_ammo_request(&mut self) -> bool {
        std::mem::take(&mut self.ammo_requested)
    }
    pub(super) fn clear_staging(&mut self) {
        self.confirm_create = None;
        self.weathering_draft = None;
        self.assembly_picker = NativeAssemblyPicker::default();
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
            self.spares = Default::default();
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
                        self.spares = Default::default();
                    }
                    rects.push((*id, rect));
                }
            });
        }
        rects
    }

    pub(super) fn show(&mut self, ui:&mut egui::Ui, view:&Armory, pending:bool)->Option<Action> {
        if self.confirm_create.is_some() {
            return self.confirm_new(ui, view, pending);
        }
        let action=self.browse(ui,view,pending)?;
        self.review(view, action)
    }

    /// Ask before adding a weapon the story hasn't shown yet.
    fn review(&mut self, view: &Armory, action: Action) -> Option<Action> {
        if let Some(build)=action.creation() {
            if !view.discovered.contains(&build.model()) {
                self.confirm_create=Some((view.owner,build));
                return None;
            }
        }
        Some(action)
    }

    fn confirm_new(&mut self, ui:&mut egui::Ui, view:&Armory, pending:bool)->Option<Action> {
        let (owner,build)=self.confirm_create?;
            let id=build.model();
            if view.owner!=owner || view.recorded.contains(&id) || view.discovered.contains(&id) {
                self.confirm_create=None;
                return None;
            }
            let label = recipe_policy::title(id).unwrap_or_else(|| format!("Weapon {id:08X}"));
            ui.heading(format!("{} · {}", OWNER[owner], label));
            if let Creation::Assemble(_, kind, omit, mounts) = build {
                describe_native_assembly(ui, id, kind, omit, mounts);
            }
            ui.label("This weapon is undiscovered. Adding it is experimental and leaves story discovery unchanged.");
            ui.weak("Only the selected build will be added to this character’s draft inventory.");
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(!pending,egui::Button::new("Confirm experimental weapon")).clicked(){
                    self.confirm_create=None;
                    return Some(build.action().confirmed(owner));
                }
                if ui.button("Cancel").clicked(){self.confirm_create=None;}
                None
            }).inner
    }
    fn browse(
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
        self.filters(ui, instances.len(), editing, false);
        let options = self.options(view, instances);
        if options.is_empty() {
            ui.weak(if self.query.trim().is_empty() {
                "No weapons available here."
            } else {
                "No matching weapons."
            });
            return None;
        }
        if !options.iter().any(|(id, _)| Some(*id) == self.selected) {
            self.selected = Some(options[0].0);
            self.spares = Default::default();
        }
        if !self.add_mode {
            return self.smith_owned(ui, view, instances, &options, pending);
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
                                                    self.spares = Default::default();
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

    /// Owned or new, the equipped filter and the search.
    fn filters(&mut self, ui: &mut egui::Ui, owned: usize, editing: bool, one_row: bool) {
        let previous_mode = self.add_mode;
        ui.add_enabled_ui(!editing, |ui| {
            ui.horizontal_wrapped(|ui| {
                use crate::studio_ui::pill;
                if pill(ui, !self.add_mode, "Owned", &owned.to_string()).clicked() {
                    self.add_mode = false;
                }
                if pill(ui, self.add_mode, "Add a weapon", "").clicked() {
                    self.add_mode = true;
                }
                if !self.add_mode && pill(ui, self.equipped_only, "Equipped only", "").clicked() {
                    self.equipped_only = !self.equipped_only;
                }
                if ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Find a weapon").desired_width(if one_row { (ui.max_rect().right() - ui.cursor().left() - if self.add_mode { 210. } else { 12. }).clamp(80., 190.) } else { 190. })).changed() {
                    self.page = 0;
                }
                if self.add_mode && one_row {
                    ui.checkbox(&mut self.show_undiscovered, "Undiscovered · experimental");
                }
            })
        });
        if self.add_mode && !one_row {
            ui.add_enabled(
                !editing,
                egui::Checkbox::new(&mut self.show_undiscovered, "Show undiscovered weapons · experimental"),
            );
        }
        if self.add_mode != previous_mode {
            self.query.clear();
            self.page = 0;
            self.selected = None;
            self.spares = Default::default();
            self.assembly_picker = NativeAssemblyPicker::default();
        }
    }

    /// The weapons to list, by name.
    fn options(&self, view: &Armory, instances: &[WeaponInstance]) -> Vec<(u64, String)> {
        let mut options: Vec<(u64, String)> = if self.add_mode {
            native_create_models()
                .iter()
                .copied()
                .filter(|id| {
                    creation_visible(view.owner, view.recorded.contains(id),
                        view.discovered.contains(id), self.show_undiscovered)
                })
                .map(|id| (u64::from(id), recipe_policy::title(id).unwrap_or_else(|| format!("Weapon {id:08X}"))))
                .collect()
        } else {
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
        let query = self.query.trim().to_lowercase();
        options.retain(|(_, n)| n.to_lowercase().contains(&query));
        options.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        options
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
            if !view.discovered.contains(&id) {
                ui.weak("Experimental story weapon. Check vehicle trunk storage after loading.");
            }
            if let Some(action) = self.assembly_picker.show(ui, view, id, pending) {
                return Some(action);
            }
            return native_builds::choose(ui,id,pending);
        }
        None
    }

    fn legendary_options(ui: &mut egui::Ui, weapon: &WeaponInstance, pending: bool) -> Option<Action> {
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
        grant
    }
}
#[cfg(test)]
pub(crate) fn rehearse_worn(save: &Save) -> usize {
    let data = save.section_json(INV).unwrap();
    (0..2).map(|o| Armory::read(&data, o).unwrap().instances.unwrap().iter().filter(|g| g.weathering.is_some_and(|w| w > 0)).count()).sum()
}
#[cfg(test)]
pub(crate) fn rehearse_clean(save: &mut Save) -> Result<bool, String> {
    let data = save.section_json(INV)?;
    for owner in 0..2 {
        for gun in Armory::read(&data, owner)?.instances? {
            if let Some(from) = gun.weathering.filter(|w| *w > 0) {
                apply(save, owner, Action::Weathering { weapon: gun.guid, model: gun.id, from, to: 0 })?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}
