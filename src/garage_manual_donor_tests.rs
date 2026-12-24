use super::*;
use crate::session::{Draft, Source};

#[cfg(feature = "private-comparison-tests")]
#[test]
fn imports_four_parked_specials_and_replays_exact_writer_effects() {
    let practice = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let occupied = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
    let space = choices(&practice, &Inventory::parse(&practice).unwrap())
        .unwrap()
        .spaces[0];
    let library = tempfile::tempdir().unwrap();
    let path = library.path().join("vice-manual-specials.json");
    let mut results = Vec::new();

    for (title, child_count) in [
        ("Police '19 Buffalo", 5),
        ("Police Lowline", 5),
        ("Police Tempesta", 26),
        ("Valiant Tempesta", 26),
    ] {
        // The old recipe only builds the synthetic donor and the control outputs.
        let index = legacy_specials()
            .iter()
            .position(|row| row.title == title)
            .unwrap();
        let legacy = Build::LegacySpecial(index);
        let mut fixture = practice.clone();
        let guid = create_build(&mut fixture, space, legacy, "DON 001").unwrap();
        let donor_bytes = fixture.bytes();
        let donor_save = Save::load(&donor_bytes).unwrap();
        let (_, parked) = garage(&donor_save).unwrap();
        let car = parked.iter().find(|car| car.guid == guid).unwrap();
        let imported = donor::import(&donor_save, car, title)
            .unwrap_or_else(|error| panic!("{title}: {error}"));
        assert_eq!(donor_bytes, donor_save.bytes());
        assert_eq!(imported.parts, car.record.words());
        assert_eq!(imported.equipment.len(), child_count);
        let offsets: Vec<_> = imported.equipment.iter().map(|item| item.offset).collect();
        if title == "Police Tempesta" {
            assert_eq!(
                offsets,
                (1..=27).filter(|offset| *offset != 16).collect::<Vec<_>>()
            );
        }
        if title == "Valiant Tempesta" {
            assert_eq!(offsets, (1..=26).collect::<Vec<_>>());
            assert_eq!(imported.configuration, 0x1f500350);
            assert!(
                imported
                    .equipment
                    .iter()
                    .any(|item| item.item == 0x36167500)
            );
        }

        let serialized = serde_json::to_value(&imported).unwrap();
        assert_eq!(
            serialized
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            [
                "configuration",
                "equipment",
                "model",
                "parts",
                "source_digest",
                "spec",
                "title"
            ]
            .into_iter()
            .collect()
        );
        let encoded = serialized.to_string();
        assert!(!encoded.contains("DON 001"));
        assert!(!encoded.contains(&guid.to_string()));
        DraftLibrary::store_new(&path, &imported).unwrap();
        let reloaded = &DraftLibrary::read(&path).unwrap().drafts[title];
        assert_eq!(*reloaded, imported);
        let reviewed = reloaded.inspect().unwrap();

        let mut expected_add = practice.clone();
        let expected_guid = create_build(&mut expected_add, space, legacy, "NEW 002").unwrap();
        let mut actual_add = practice.clone();
        let actual_guid =
            create_with_recipe(&mut actual_add, space, reviewed.model, "NEW 002", || {
                Ok(Cow::Borrowed(&reviewed.recipe))
            })
            .unwrap();
        assert_eq!(expected_guid, actual_guid);
        assert_eq!(expected_add.bytes(), actual_add.bytes(), "{title}: Add");
        let (_, reopened) = garage(&Save::load(&actual_add.bytes()).unwrap()).unwrap();
        let added = reopened.iter().find(|car| car.guid == actual_guid).unwrap();
        assert_eq!(added.record.words(), imported.parts);

        let mut expected_replace = occupied.clone();
        let expected_guid = reference_replace(&mut expected_replace, legacy);
        let source = Source::sample("Parked Special practice", &occupied.bytes()).unwrap();
        let mut session = Draft::load(&source, 0).unwrap();
        let before = session.save.bytes();
        let (inventory, parked) = garage(&session.save).unwrap();
        let (destination, target) = parked
            .iter()
            .find_map(|car| {
                replacement::target(&session.save, &inventory, car)
                    .ok()
                    .filter(|target| target.cargo.is_none())
                    .map(|target| (car, target))
            })
            .unwrap();
        let revision = session.save.revision();
        let resulting_guid = replacement::replace_with_manual(
            &mut session.save,
            Some(target.space),
            revision,
            destination,
            &reviewed,
            "VIC 610",
            true,
        )
        .unwrap();
        assert_eq!(expected_guid, resulting_guid);
        assert_eq!(
            expected_replace.bytes(),
            session.save.bytes(),
            "{title}: Replace"
        );
        garage(&Save::load(&session.save.bytes()).unwrap()).unwrap();
        session.changed();
        session.undo().unwrap();
        assert_eq!(session.save.bytes(), before);
        results.push(json!({
            "title": title, "model": imported.model, "native_configuration": format!("{:08X}", imported.configuration),
            "words": imported.parts.len(), "children": child_count, "offsets": offsets,
            "equipped": reviewed.recipe.equipped, "add_exact": true, "replace_exact": true,
            "undo_exact": true, "donor_unchanged": true, "standalone_reload": true
        }));
        println!(
            "{title}: imported {} parts and {child_count} children with exact Add, Replace and Undo",
            imported.parts.len()
        );
    }
    if let Ok(path) = std::env::var("SPECIAL244_OUT") {
        std::fs::write(path, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn import_rejects_related_inventory_ownership_and_nonzero_presets() {
    let mut fixture = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inventory, _) = garage(&fixture).unwrap();
    let space = choices(&fixture, &inventory).unwrap().spaces[0];
    let index = legacy_specials()
        .iter()
        .position(|row| row.title == "Valiant Tempesta")
        .unwrap();
    let donor = create_build(&mut fixture, space, Build::LegacySpecial(index), "DON 001").unwrap();
    let (inventory, cars) = garage(&fixture).unwrap();
    let car = cars.iter().find(|car| car.guid == donor).unwrap();
    assert!(donor::import(&fixture, car, "Valiant capture").is_ok());

    let pos = inventory.rows[&donor].pos;
    let path = format!("{INVENTORIES}/0/{}/{}/$data/{pos}", LISTS[1], CAR_COLS[16]);
    let mut modified = fixture.clone();
    modified.patch_section(INV, &[(&path, json!(1))]).unwrap();
    let error = donor::import(&modified, car, "Valiant capture").unwrap_err();
    assert!(error.contains("nonzero preset"), "{error}");

    let root = fixture.section_json(INV).unwrap();
    let mut owners = root
        .pointer(INVENTORIES)
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    owners.push(owners[0].clone());
    modified = fixture.clone();
    modified
        .patch_section(INV, &[(INVENTORIES, json!(owners))])
        .unwrap();
    assert!(donor::import(&modified, car, "Valiant capture").is_err());
}

fn reference_replace(save: &mut Save, legacy: Build) -> u64 {
    let (inventory, parked) = garage(save).unwrap();
    let (destination, slot) = parked.iter().find_map(|car| {
        replacement::target(save, &inventory, car).ok()
            .filter(|target| target.cargo.is_none())
            .map(|target| (car, target))
    }).unwrap();
    let recipe = ReviewedBuild { model: legacy.model(), recipe: legacy.recipe().clone(), review: Vec::new() };
    replacement::replace_with_manual(save, Some(slot.space), save.revision(), destination, &recipe, "VIC 610", true).unwrap()
}
