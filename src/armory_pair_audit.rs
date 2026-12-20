use super::*;

// Recognize a narrow evidence shape, never infer compatibility or claim the
// rest of the save was untouched.
fn attachment_swap(changes: &[Value]) -> Option<Value> {
    let [one, two] = changes else { return None };
    fn crossing(row: &Value, from: bool) -> Option<&Value> {
        let before = row.get("before")?.as_object()?;
        let after = row.get("after")?.as_object()?;
        let parent = before.get("parent")?;
        if parent.get("kind")?.as_str()? != "component"
            || before.get("quantity")?.as_u64()? != 1
            || before.get("active_on_weapon")?.as_bool()? != from
            || before.get("equipped_flag")?.as_bool()? != from
            || after.get("active_on_weapon")?.as_bool()? == from
            || after.get("equipped_flag")?.as_bool()? == from
            || before.iter().any(|(key, value)| {
                key != "active_on_weapon" && key != "equipped_flag"
                    && after.get(key) != Some(value)
            })
            || before.len() != after.len()
        {
            return None;
        }
        row.get("before")
    }
    let (old, new) = crossing(one, true)
        .zip(crossing(two, false))
        .or_else(|| crossing(two, true).zip(crossing(one, false)))?;
    if old["slot"] != new["slot"] || old["parent"] != new["parent"] || old["item"] == new["item"] {
        return None;
    }
    Some(json!({"old_item": old["item"], "new_item": new["item"],
        "parent_kit": old["parent"]["item"], "saved_slot": old["slot"]}))
}

fn target(save: &Save, owner: usize, model: u32) -> Result<Option<WeaponInstance>, String> {
    if owner >= OWNER.len() {
        return Err("Invalid story character.".into());
    }
    let data = save.section_json(INV)?;
    let mut matches = Armory::read(&data, owner)?
        .instances?
        .into_iter()
        .filter(|w| w.id == model);
    let instance = matches.next();
    if matches.next().is_some() {
        return Err("This model has multiple owned copies; no match inferred.".into());
    }
    Ok(instance)
}

/// Record the selected acquired model only; actual GUIDs stay in this function.
fn acquired_recipe(
    before: &Save,
    after: &Save,
    owner: usize,
    model: u32,
) -> Result<Value, String> {
    if target(before, owner, model)?.is_some() {
        return Err("The selected model was already owned before acquisition.".into());
    }
    let instance = target(after, owner, model)?.ok_or("The acquired model is missing.")?;
    let mut parts: Vec<_> = instance.components.iter().collect();
    parts.sort_by_key(|row| row.index);
    let local_index: BTreeMap<_, _> = parts
        .iter()
        .enumerate()
        .map(|(index, row)| (row.guid, index))
        .collect();
    if local_index.len() != parts.len() || local_index.contains_key(&instance.guid) {
        return Err("Ambiguous repeated component identity.".into());
    }
    let mut recipe = Vec::with_capacity(parts.len());
    for part in parts {
        let parent_row = if part.parent == instance.guid {
            None
        } else {
            Some(*local_index.get(&part.parent).ok_or("A component parent row is missing.")?)
        };
        recipe.push(json!({
            "parent_row": parent_row,
            "item": format!("{:08X}", part.id),
            "saved_slot": format!("{:08X}", part.slot),
            "quantity": part.quantity,
            "equipped_flag": part.equipped,
        }));
    }
    Ok(json!({
        "model": format!("{model:08X}"),
        "character": OWNER[owner],
        "newly_owned_recipe": recipe,
        "scope": "Selected model only; acquisition history, sibling inventory and slot identity are not asserted.",
    }))
}

fn after_only_flips_two_inventory_flags(
    mut before: Value,
    after: &Value,
    player: usize,
    indices: [usize; 2],
) -> Option<bool> {
    let [first, second] = indices;
    if first == second {
        return None;
    }
    let path = format!("{PLAYERS}/{player}/{}/{FLAG}", LISTS[0]);
    let raw_flags = before.pointer_mut(&path)?;
    let flags = if raw_flags.is_array() {
        raw_flags.as_array_mut()?
    } else {
        raw_flags.get_mut("$data")?.as_array_mut()?
    };
    for index in indices {
        let entry = flags.get_mut(index)?;
        *entry = json!(!entry.as_bool()?);
    }
    Some(before == *after)
}

/// Build a private identity map, then serialize only game catalogue fields.
fn armory_evidence(
    before: &Save,
    after: &Save,
    owner: usize,
    model: u32,
) -> Result<Value, String> {
    fn rows(instance: &WeaponInstance) -> Result<BTreeMap<u64, (u64, Value)>, String> {
        let parents: BTreeMap<_, _> = instance
            .components
            .iter()
            .map(|part| (part.guid, part.id))
            .collect();
        instance
            .components
            .iter()
            .map(|part| {
                let parent = if part.parent == instance.guid {
                    json!({"kind": "weapon", "item": format!("{:08X}", instance.id)})
                } else {
                    let id = parents.get(&part.parent).ok_or("Incomplete component tree.")?;
                    json!({"kind": "component", "item": format!("{id:08X}")})
                };
                Ok((part.guid, (part.parent, json!({
                    "active_on_weapon": part.installed(),
                    "equipped_flag": part.equipped,
                    "item": format!("{:08X}", part.id),
                    "parent": parent,
                    "quantity": part.quantity,
                    "slot": format!("{:08X}", part.slot),
                }))))
            })
            .collect()
    }

    let a = target(before, owner, model)?.ok_or("The selected model is not owned before.")?;
    let b = target(after, owner, model)?.ok_or("The selected model is not owned after.")?;
    if a.guid != b.guid {
        return Err("Weapon instance identity differs; no pair inferred.".into());
    }
    let left = rows(&a)?;
    let right = rows(&b)?;
    let keys: BTreeSet<_> = left.keys().chain(right.keys()).copied().collect();
    let changed: Vec<_> = keys
        .iter()
        .filter_map(|key| {
            let first = left.get(key);
            let second = right.get(key);
            (first != second).then_some((*key, first, second))
        })
        .collect();
    let differences: Vec<_> = changed.iter().map(|(_, first, second)| {
        json!({
            "before": first.map(|(_, fact)| fact),
            "after": second.map(|(_, fact)| fact),
        })
    }).collect();
    let same_private_parent = match changed.as_slice() {
        [(_, Some((a, _)), Some((b, _))), (_, Some((c, _)), Some((d, _)))] => {
            a == b && b == c && c == d
        }
        _ => false,
    };
    let swap = same_private_parent.then(|| attachment_swap(&differences)).flatten();
    let strict_inventory_match = if swap.is_some() {
        let before_inventory = before.section_json(INV)?;
        let after_inventory = after.section_json(INV)?;
        let player = Armory::read(&before_inventory, owner)?.player;
        let indices: Vec<_> = changed.iter().filter_map(|(guid, _, _)| {
            a.components.iter().find(|part| part.guid == *guid).map(|part| part.index)
        }).collect();
        match indices.as_slice() {
            [old_index, new_index] => after_only_flips_two_inventory_flags(
                before_inventory, &after_inventory, player, [*old_index, *new_index],
            ),
            _ => None,
        }
    } else {
        None
    };
    Ok(json!({
        "model": format!("{model:08X}"),
        "character": OWNER[owner],
        "candidate_attachment_swap": swap,
        "swap_only_inventory_change": strict_inventory_match,
        "row_changes": differences,
        "other_section_payloads_identical": before.section_bodies()
            .filter(|(id, _)| *id != INV)
            .map(|(id, payload)| (id, payload)).collect::<BTreeMap<_, _>>()
            == after.section_bodies().filter(|(id, _)| *id != INV)
                .map(|(id, payload)| (id, payload)).collect::<BTreeMap<_, _>>(),
        "scope": "Candidate swap compares the entire decoded inventory for any difference other than two flags. A matching inventory is not proof of same slot identity or unchanged non-inventory sections.",
    }))
}

// Compare one selected weapon after a real game reload; tree row order is
// measured relative to that weapon, not to unrelated rows in inventory.
fn selected_weapon_survived(after: &Save, reload: &Save, owner: usize, model: u32)
    -> Result<bool, String>
{
    let a = target(after, owner, model)?.ok_or("The selected model is missing after the action.")?;
    let Some(b) = target(reload, owner, model)? else { return Ok(false) };
    if a.guid != b.guid || a.equipped != b.equipped {
        return Ok(false);
    }
    fn ordered(weapon: &WeaponInstance) -> impl Iterator<Item = (u64, u64, u32, u32, u64, bool)> + '_ {
        let mut parts: Vec<_> = weapon.components.iter().collect();
        parts.sort_by_key(|part| part.index);
        parts.into_iter().map(|p| (p.guid, p.parent, p.id, p.slot, p.quantity, p.equipped))
    }
    Ok(ordered(&a).eq(ordered(&b)))
}

#[test]
fn local_pair_probe_requires_same_ordered_weapon_for_reload() {
    let before = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
    let model = game_hash("weaponspec_pistol_civilian_default");
    let mut after = before.clone();
    super::tests::create_stock(&mut after, model);
    let reopened = Save::load(&after.bytes()).unwrap();
    assert!(selected_weapon_survived(&after, &reopened, 1, model).unwrap());
    assert!(!selected_weapon_survived(&after, &before, 1, model).unwrap());
    let view = target(&after, 1, model).unwrap().unwrap();
    let mut changed = after.clone();
    let part = super::tests::stock_choices(&view)[0];
    apply(&mut changed, 1, Action::Spare(super::tests::stock_request(&view, part))).unwrap();
    assert!(!selected_weapon_survived(&after, &changed, 1, model).unwrap());
    let (ambiguous, _, _, _, _) = super::tests::two_copies();
    assert!(selected_weapon_survived(&after, &ambiguous, 1, model).is_err());
}

#[test]
fn local_pair_probe_add_part_reports_catalogue_ids_but_no_saved_identity() {
    let mut a = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
    let gun = game_hash("weaponspec_pistol_civilian_default");
    super::tests::create_stock(&mut a, gun);
    let native = a.section_json(INV).unwrap();
    let view = Armory::read(&native, 1).unwrap();
    let instance = &view.instances.as_ref().unwrap()[0];
    let row = super::tests::stock_choices(instance)[0];
    let mut b = a.clone();
    apply(&mut b, 1, Action::Spare(super::tests::stock_request(instance, row))).unwrap();
    let reopened = Save::load(&b.bytes()).unwrap();
    let report = armory_evidence(&a, &reopened, 1, gun).unwrap();
    let changes = report["row_changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["before"], Value::Null);
    assert_eq!(changes[0]["after"]["item"], format!("{:08X}", row.item));
    assert_eq!(changes[0]["after"]["slot"], format!("{:08X}", row.slot));
    assert_eq!(changes[0]["after"]["equipped_flag"], false);
    assert_eq!(report["other_section_payloads_identical"], true);
    let text = report.to_string();
    assert!(!text.contains(&instance.guid.to_string()));
    assert!(!text.contains(&format!("{:016X}", instance.guid)));
    assert!(armory_evidence(&a, &reopened, 0, gun).is_err());
}

#[test]
fn local_pair_probe_only_classifies_opposite_flags_under_same_parent_and_slot() {
    let make = |item: &str, from: bool| {
        let mut prior = json!({"item": item, "parent": {"kind": "component", "item": "BA5E"},
            "slot": "5107", "quantity": 1, "active_on_weapon": from, "equipped_flag": from});
        let old = prior.clone();
        prior["active_on_weapon"] = json!(!from);
        prior["equipped_flag"] = json!(!from);
        json!({"before": old, "after": prior})
    };
    let add = make("0102", false);
    let remove = make("0101", true);
    assert_eq!(
        attachment_swap(&[add.clone(), remove.clone()]),
        Some(json!({"old_item": "0101", "new_item": "0102", "parent_kit": "BA5E", "saved_slot": "5107"})),
    );
    for (pointer, different) in [
        ("/parent/item", json!("CAFE")),
        ("/slot", json!("5707")),
        ("/item", json!("0101")),
        ("/quantity", json!(2)),
    ] {
        let mut other = add.clone();
        for prefix in ["/before", "/after"] {
            *other.pointer_mut(&format!("{prefix}{pointer}")).unwrap() = different.clone();
        }
        assert!(attachment_swap(&[remove.clone(), other]).is_none());
    }
    let mut not_flag_only = add.clone();
    not_flag_only["after"]["quantity"] = json!(2);
    assert!(attachment_swap(&[remove.clone(), not_flag_only]).is_none());
    assert!(attachment_swap(&[remove.clone(), add.clone(), add.clone()]).is_none());
    assert!(attachment_swap(&[remove, json!({"before": null, "after": add["after"]})]).is_none());
}

#[test]
fn local_pair_probe_refuses_duplicate_owned_copies() {
    let (save, _, _, _, model) = super::tests::two_copies();
    let before = save.bytes();
    assert_eq!(
        armory_evidence(&save, &save, 1, model).unwrap_err(),
        "This model has multiple owned copies; no match inferred.",
    );
    assert_eq!(save.bytes(), before);
}

#[test]
fn local_pair_probe_distinguishes_a_clean_swap_from_an_unrelated_inventory_edit() {
    let mut save = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
    let model = game_hash("weaponspec_pistol_civilian_default");
    super::tests::create_stock(&mut save, model);
    let inv = save.section_json(INV).unwrap();
    let view = Armory::read(&inv, 1).unwrap();
    let weapon = &view.instances.as_ref().unwrap()[0];
    let scope = super::tests::stock_scope(model);
    let root = weapon.spare_base(scope.kit).unwrap();
    let part = super::tests::stock_choices(weapon).into_iter().find(|candidate|
        weapon.components.iter().any(|part|
            part.parent == root.guid && part.equipped && part.slot == candidate.slot)
    ).unwrap();
    let slide = part.item;
    apply(&mut save, 1, Action::Spare(super::tests::stock_request(weapon, part))).unwrap();
    let inv = save.section_json(INV).unwrap();
    let view = Armory::read(&inv, 1).unwrap();
    let player = view.player;
    let weapon = &view.instances.as_ref().unwrap()[0];
    let new = weapon.components.iter().find(|part| part.id == slide).unwrap();
    let old = weapon.components.iter()
        .find(|part| part.equipped && part.slot == new.slot && part.parent == new.parent)
        .unwrap();
    let player_flags = format!("{PLAYERS}/{player}/{}/{FLAG}", LISTS[0]);
    let mut altered = save.clone();
    altered.patch_section(INV, &[
        (&format!("{player_flags}/{}", old.index), json!(false)),
        (&format!("{player_flags}/{}", new.index), json!(true)),
    ]).unwrap();
    let report = armory_evidence(&save, &altered, 1, model).unwrap();
    assert_eq!(report["swap_only_inventory_change"], true);
    assert_eq!(report["candidate_attachment_swap"]["new_item"], format!("{slide:08X}"));
    let mut unrelated = altered.section_json(INV).unwrap();
    unrelated["audit_synthetic_extra_key"] = json!(true);
    altered.replace_section(INV, serde_json::to_vec(&unrelated).unwrap()).unwrap();
    let report = armory_evidence(&save, &altered, 1, model).unwrap();
    assert!(!report["candidate_attachment_swap"].is_null());
    assert_eq!(report["swap_only_inventory_change"], false);
}

#[test]
fn local_pair_probe_acquisition_preserves_recipe_sequence_and_refuses_repeat() {
    let before = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
    let model = game_hash("weaponspec_pistol_civilian_default");
    let mut after = before.clone();
    let expected = super::tests::create_stock(&mut after, model);
    let after = Save::load(&after.bytes()).unwrap();
    let report = acquired_recipe(&before, &after, 1, model).unwrap();
    let rows = report["newly_owned_recipe"].as_array().unwrap();
    let baseline = &expected.tree;
    assert_eq!(rows.len(), baseline.len());
    for (row, &(parent, item, slot, quantity, equipped)) in rows.iter().zip(baseline) {
        assert_eq!(row["parent_row"], if parent < 0 { Value::Null } else { json!(parent) });
        assert_eq!(row["item"], format!("{item:08X}"));
        assert_eq!(row["saved_slot"], format!("{slot:08X}"));
        assert_eq!(row["quantity"], quantity);
        assert_eq!(row["equipped_flag"], equipped);
    }
    assert!(acquired_recipe(&after, &after, 1, model).is_err());
    assert!(acquired_recipe(&before, &before, 1, model).is_err());
}

#[test]
#[ignore = "Read-only local check: needs two explicitly selected decrypted copies."]
fn local_armory_pair_probe() {
    use std::{env, fs, io::Read};
    fn open_read_only(variable: &str) -> Save {
        let path = env::var_os(variable).expect("Set both local JSAV paths.");
        let file = fs::File::open(path).expect("Cannot open the selected slot.");
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .expect("Cannot read the selected slot.");
        assert!(bytes.len() <= 32 * 1024 * 1024, "Selected slot exceeds the 32 MiB audit limit.");
        Save::load(&bytes).expect("The selected file is not a supported JSAV slot.")
    }
    let owner = match env::var("VICE_AUDIT_OWNER").as_deref() {
        Ok("lucia") => 0,
        Ok("jason") => 1,
        _ => panic!("Set VICE_AUDIT_OWNER to lucia or jason."),
    };
    let model = env::var("VICE_AUDIT_MODEL").expect("Set VICE_AUDIT_MODEL to eight hex digits.");
    assert!(
        model.len() == 8 && model.bytes().all(|b| b.is_ascii_hexdigit()),
        "Use the eight-digit hex weapon model ID.",
    );
    let model = u32::from_str_radix(&model, 16).unwrap();
    let before = open_read_only("VICE_AUDIT_BEFORE");
    let after = open_read_only("VICE_AUDIT_AFTER");
    let mut report = match env::var("VICE_AUDIT_MODE").as_deref() {
        Ok("acquire") => acquired_recipe(&before, &after, owner, model),
        Ok("swap") | Err(env::VarError::NotPresent) => armory_evidence(&before, &after, owner, model),
        _ => panic!("Set VICE_AUDIT_MODE to acquire or swap."),
    }
    .expect("The selected records did not form an unambiguous armory pair.");
    if env::var_os("VICE_AUDIT_RELOAD").is_some() {
        let reload = open_read_only("VICE_AUDIT_RELOAD");
        report["selected_weapon_same_after_reload"] =
            json!(selected_weapon_survived(&after, &reload, owner, model)
                .expect("The selected reload did not have an unambiguous weapon record."));
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
