#[test]
fn every_construction_preset_reopens_as_an_equipped_replacement_on_one_copy() {
    const OWNER: usize = 1;
    let (fixture, template_guid, _, _, _) = super::super::tests::two_copies();
    let data = fixture.section_json(INV).unwrap();
    let armory = Armory::read(&data, OWNER).unwrap();
    let path = format!("{PLAYERS}/{}", armory.player);
    let original = data.pointer(&path).unwrap();
    let template_index = rows(original, 2)
        .unwrap()
        .into_iter()
        .find(|row| row.guid == template_guid)
        .unwrap()
        .index;
    let template_kit_slot = {
        let weapons = armory.instances.as_ref().unwrap();
        let template = weapons.iter().find(|row| row.guid == template_guid).unwrap();
        base_kit(template).unwrap().slot
    };
    let mut columns = original[LISTS[2]].clone();
    let template_fields: Vec<_> = original[LISTS[2]]
        .as_object()
        .unwrap()
        .keys()
        .map(|field| {
            let value = array_mut(&mut columns, field).unwrap()[template_index].clone();
            (field.as_str(), value)
        })
        .collect();
    let (first, _) = armory.next_guid(&data).unwrap();
    let second = first.checked_add(3).unwrap();
    assert_eq!(first >> 32, second.checked_add(2).unwrap() >> 32);
    assert!(!surfaces().presets.is_empty());

    for preset in &surfaces().presets {
        let context = format!(
            "{:08X}/{:08X}/{:08X}/{:08X}",
            preset.model, preset.kit, preset.slot, preset.id
        );
        assert!(
            surfaces().slots[&preset.slot].kind == SurfaceKind::Construction,
            "{context}"
        );
        // A saved part need not be a catalogue choice. Use a distinct synthetic
        // item so the test also covers a slot with only one eligible preset.
        let fitted = u32::MAX - u32::from(preset.id == u32::MAX);
        let mut inventory = original.clone();
        for weapon in [first, second] {
            let fields: Vec<_> = template_fields
                .iter()
                .map(|(field, value)| {
                    let value = match *field {
                        GUID => json!(weapon as i64),
                        ITEM => json!(preset.model),
                        _ => value.clone(),
                    };
                    (*field, value)
                })
                .collect();
            push_row(&mut inventory, 2, &fields).unwrap();
            add_child(&mut inventory, weapon + 1, weapon, preset.kit, template_kit_slot, 1, true)
                .unwrap();
            add_child(&mut inventory, weapon + 2, weapon + 1, fitted, preset.slot, 1, true)
                .unwrap();
        }
        let mut save = fixture.clone();
        save.patch_section(INV, &[(&path, inventory.clone())]).unwrap();
        let before = save.clone();
        let change = selection(&save, OWNER, first, preset.slot, Some(preset.id));
        assert_eq!(change.from, Some((first + 2, fitted)), "{context}");
        assert!(change.owned.is_none() && change.donor.is_none(), "{context}");
        apply(&mut save, OWNER, Action::Material(change)).unwrap_or_else(|error| {
            panic!("Construction replacement {context}: {error}");
        });
        let reopened = Save::load(&save.bytes()).unwrap();
        // Compares every inventory column and the bytes of unrelated sections.
        // This includes the identical sibling weapon, kit and fitted part.
        assert_scoped(&before, &reopened, OWNER, change);
        let reopened_weapons = view(&reopened, OWNER);
        let sibling = reopened_weapons.iter().find(|row| row.guid == second).unwrap();
        let sibling_rows = rows_for(sibling, base_kit(sibling).unwrap(), preset.slot).unwrap();
        assert_eq!(sibling_rows.len(), 1, "{context}");
        assert_eq!(sibling_rows[0].guid, second + 2, "{context}");
        assert_eq!(sibling_rows[0].id, fitted, "{context}");
        assert!(sibling_rows[0].installed(), "{context}");

        let fitted_index = rows(&inventory, 0)
            .unwrap()
            .into_iter()
            .find(|row| row.guid == first + 2)
            .unwrap()
            .index;
        array_mut(&mut inventory[LISTS[0]], FLAG).unwrap()[fitted_index] = json!(false);
        let mut unfitted = before;
        unfitted.patch_section(INV, &[(&path, inventory)]).unwrap();
        let weapons = view(&unfitted, OWNER);
        let weapon = weapons.iter().find(|row| row.guid == first).unwrap();
        assert!(plan(weapon, preset.slot, Some(preset.id)).is_err(), "{context}");
        let unfitted_bytes = unfitted.bytes();
        assert!(apply(&mut unfitted, OWNER, Action::Material(change)).is_err(), "{context}");
        assert_eq!(unfitted.bytes(), unfitted_bytes, "{context}");
    }
}
