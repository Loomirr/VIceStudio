//! Test-only acceptance for native standard appearance selectors and writer inputs.
use super::*;
use crate::draft_composer::{Draft, Group};

const DOCUMENT: u64 = 255;
const PLATE: &str = "REF 255";

fn without_fixed_plates(parts: &[u32]) -> Vec<u32> {
    parts
        .iter()
        .copied()
        .filter(|&part| !is_fixed_plate_id(part))
        .collect()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn four_stock_references_have_the_same_native_appearance_after_plate_normalization() {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let mut equivalent = Vec::new();
    for (&model, historical) in &expanded().models {
        let Some(stock) = stock_appearance_recipe(model) else {
            continue;
        };
        let Some(standard) = native_appearance::standard(model) else {
            continue;
        };
        if stock.parts == standard
            || without_fixed_plates(&stock.parts) != standard
            || historical.parts != standard
        {
            continue;
        }
        let alternative_labels =
            native_appearance::configurations().any(|(owner, title, words)| {
                owner == model && words == standard && title != stock.title
            });
        if alternative_labels {
            continue;
        }
        let base = game_hash(&format!("{}_base_spec", stock.name));
        let key = assembly::draft_base_configuration(model, base).unwrap();
        assert_eq!(
            backing.configurations[&(model, base, key)].ordered_words,
            historical.parts
        );
        assert!(
            menu.models
                .iter()
                .find(|row| row.model == model)
                .unwrap()
                .configurations
                .contains(&(base, key))
        );
        assert!(
            model_appearance(model).iter().any(|&(_, label, parts)| {
                label == stock.title && without_fixed_plates(parts) == standard
            }),
            "{} fixed-plate equivalence",
            stock.title
        );

        let plate = plate_code(PLATE).unwrap();
        let packed = vehicle_record(model, stock, 101, plate, 2);
        let reopened = Record::parse(0, &packed, model, &stock.name).unwrap();
        assert_eq!(reopened.words(), historical.parts);
        assert_eq!(
            &reopened.raw[reopened.plate_at..reopened.plate_at + 8],
            &plate
        );
        equivalent.push((stock.name.as_str(), key));
    }
    equivalent.sort_unstable();
    assert_eq!(
        equivalent,
        [
            ("gauntlet5", 0xe68d_d8a1),
            ("landstalker2", 0x0e74_4229),
            ("outlaw", 0x0059_7d9e),
            ("wastelander", 0x1d29_7375),
        ]
    );
}

fn assert_parked(
    save: &Save,
    guid: u64,
    model: u32,
    space: Space,
    recipe: &Recipe,
    siblings: &[Car],
    replaced: Option<u64>,
) {
    let read = Save::load(&save.bytes()).unwrap();
    let (inventory, parked) = garage(&read).unwrap();
    let now = parked.iter().find(|car| car.guid == guid).unwrap();
    assert_eq!((now.model, now.spot), (model, space.index));
    assert_eq!(now.record.words(), recipe.parts);
    assert_eq!(
        &now.record.raw[now.record.plate_at..now.record.plate_at + 8],
        &plate_code(PLATE).unwrap()
    );
    let row = &inventory.rows[&guid];
    assert_eq!((row.parent, row.item), (space.bay, recipe.item));
    let doc = read.section_json(INV).unwrap();
    let cars = &doc.pointer(INVENTORIES).unwrap()[0][LISTS[1]];
    assert_eq!(
        array(cars, CAR_COLS[16]).unwrap().get(row.pos).and_then(id),
        Some(recipe.preset)
    );
    assert_eq!(
        parked.len(),
        siblings.len() + if replaced.is_none() { 1 } else { 0 }
    );
    for old in siblings.iter().filter(|car| Some(car.guid) != replaced) {
        let unchanged = parked.iter().find(|car| car.guid == old.guid).unwrap();
        assert_eq!(unchanged.key, old.key);
        assert_eq!(unchanged.record.raw, old.record.raw);
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn twenty_exact_native_alternates_park_through_the_bound_composer_writers() {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let open = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let full = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
    let (open_inventory, open_cars) = garage(&open).unwrap();
    let (_, full_cars) = garage(&full).unwrap();
    let add_space = choices(&open, &open_inventory).unwrap().spaces[0];
    let recipient = &full_cars[0];
    let replace_space = replacement::bridge_test_space(&full, recipient);
    let mut selected = 0;
    let mut inventory_alternates = Vec::new();
    for (&model, historical) in &expanded().models {
        let standard = standard_parts(model);
        if standard.is_some_and(|parts| parts == historical.parts) {
            continue;
        }
        let source = menu.models.iter().find(|row| row.model == model).unwrap();
        let matching: Vec<_> = source
            .configurations
            .iter()
            .enumerate()
            .filter_map(|(ordinal, &(spec, config))| {
                let row = &backing.configurations[&(model, spec, config)];
                (row.ordered_words == historical.parts).then_some((ordinal, row))
            })
            .collect();
        if matching.is_empty() {
            continue;
        }
        assert_eq!(
            matching.len(),
            1,
            "{} exact configuration",
            historical.title
        );
        let (ordinal, source_row) = matching[0];
        let named = &backing.models[&model];
        assert!(draft_picker::matching_models(&named.name, menu, backing).contains(&model));
        assert!(
            model_appearance(model)
                .iter()
                .any(|&(_, _, parts)| parts == source_row.ordered_words)
        );

        // The parked record resolves by the typed base inventory item. This exercises
        // the same explicit Vehicle identity choice exposed in the native picker.
        let parked_item = game_hash(&format!("vehiclespec_{}_base_spec_item", named.name));
        assert_eq!(
            models().get(&parked_item).map(|(owner, _)| *owner),
            Some(model)
        );
        let item = (source_row.item != parked_item).then_some(parked_item);
        if item.is_some() {
            inventory_alternates.push(named.name.as_str());
            assert!(named.item_choices.contains(&parked_item));
        }
        let choice = Draft {
            menu_revision: backing.menu_revision,
            model,
            configuration: ordinal as u32,
            source_fingerprint: source_row.fingerprint,
            remove: vec![],
            moves: vec![],
            insert: vec![],
            review_parts: vec![],
            children: vec![],
            review_children: vec![],
            title: None,
            item,
            preset: None,
            group: Group::Unassigned,
        };

        let mut added = open.clone();
        let prepared =
            draft_bridge::PreparedDraft::from_document_choice(&added, DOCUMENT, &choice).unwrap();
        assert_eq!(prepared.recipe_view().parts, historical.parts);
        let original = added.bytes();
        assert!(
            create_bound_draft(&mut added, add_space, DOCUMENT + 1, &prepared, PLATE)
                .unwrap_err()
                .contains("different open document")
        );
        assert_eq!(added.bytes(), original);
        let guid = create_bound_draft(&mut added, add_space, DOCUMENT, &prepared, PLATE)
            .unwrap_or_else(|error| panic!("add {}: {error}", named.name));
        assert_parked(
            &added,
            guid,
            model,
            add_space,
            prepared.recipe_view(),
            &open_cars,
            None,
        );

        let mut replaced = full.clone();
        let prepared =
            draft_bridge::PreparedDraft::from_document_choice(&replaced, DOCUMENT, &choice)
                .unwrap();
        let revision = replaced.revision();
        let guid = replacement::replace_bound_draft(
            &mut replaced,
            Some(replace_space),
            revision,
            recipient,
            DOCUMENT,
            &prepared,
            PLATE,
            false,
        )
        .unwrap_or_else(|error| panic!("replace {}: {error}", named.name));
        assert_parked(
            &replaced,
            guid,
            model,
            replace_space,
            prepared.recipe_view(),
            &full_cars,
            Some(recipient.guid),
        );
        assert_eq!(standard_parts(model), standard);
        selected += 1;
    }
    assert_eq!(selected, 20);
    assert_eq!(inventory_alternates, ["ridgway"]);
}
