use super::*;
#[cfg(test)]
pub(super) fn fixture_proposal(
    save: &Save,
    car: &Car,
    index: usize,
    word: u32,
) -> Option<Proposal> {
    let product = catalog().products.get(&word)?;
    Proposal::new(
        save.revision(),
        car.guid,
        car.model,
        index,
        word,
        product.models.first().map(|source| source.model),
    )
}

#[test]
fn draft_confirmation_inventory_replacement_and_exact_undo() {
    const SAMPLE: &[u8] = include_bytes!("../fixtures/garage-story.jsav");
    let source = crate::session::Source::sample("Livery practice", SAMPLE).unwrap();
    let mut draft = crate::session::Draft::load(&source, 0).unwrap();
    let original = draft.save.bytes();
    let (_, cars) = garage(&draft.save).unwrap();
    let car = &cars[0];
    let (index, def) = body::definitions(car.model)
        .iter()
        .enumerate()
        .find(|(_, def)| def.wraps())
        .unwrap();
    let available: Vec<_> = catalog()
        .products
        .iter()
        .filter(|(word, product)| {
            !def.options.contains(word) && product.models.iter().all(|edge| edge.model != car.model)
        })
        .take(2)
        .collect();
    let (&first, first_product) = available[0];
    let (&second, second_product) = available[1];
    let proposal = fixture_proposal(&draft.save, car, index, first).unwrap();
    assert!(proposal.confirm(false).is_none());
    assert!(apply(&mut draft.save, car, Change::Body(index, Some(first))).is_err());
    assert_eq!(draft.save.bytes(), original);
    let mut wrong = proposal;
    wrong.donor = Some(0);
    assert!(
        apply(
            &mut draft.save,
            car,
            Change::SharedLivery(wrong.confirm(true).unwrap())
        )
        .is_err()
    );
    wrong = proposal;
    wrong.target.1 ^= 1;
    assert!(
        apply(
            &mut draft.save,
            car,
            Change::SharedLivery(wrong.confirm(true).unwrap())
        )
        .is_err()
    );
    wrong = proposal;
    wrong.item ^= 1;
    assert!(
        apply(
            &mut draft.save,
            car,
            Change::SharedLivery(wrong.confirm(true).unwrap())
        )
        .is_err()
    );
    wrong = proposal;
    wrong.slot = usize::MAX;
    assert!(
        apply(
            &mut draft.save,
            car,
            Change::SharedLivery(wrong.confirm(true).unwrap())
        )
        .is_err()
    );
    assert_eq!(draft.save.bytes(), original);

    assert!(
        apply(
            &mut draft.save,
            car,
            Change::SharedLivery(proposal.confirm(true).unwrap())
        )
        .unwrap()
    );
    draft.changed();
    let one_edit = draft.save.bytes();
    let (inventory, now) = garage(&draft.save).unwrap();
    let now = now.iter().find(|row| row.guid == car.guid).unwrap();
    assert_eq!(now.body[index].word, Some(first));
    let leaf = now.body[index].link_guid().unwrap();
    assert_eq!(inventory.rows[&leaf].item, first_product.item);
    assert!(
        apply(
            &mut draft.save,
            now,
            Change::SharedLivery(proposal.confirm(true).unwrap())
        )
        .is_err()
    );
    assert_eq!(draft.save.bytes(), one_edit);

    let second_proposal = fixture_proposal(&draft.save, now, index, second).unwrap();
    assert!(
        apply(
            &mut draft.save,
            now,
            Change::SharedLivery(second_proposal.confirm(true).unwrap())
        )
        .unwrap()
    );
    draft.changed();
    let (inventory, latest) = garage(&draft.save).unwrap();
    let latest = latest.iter().find(|row| row.guid == car.guid).unwrap();
    assert_eq!(latest.body[index].word, Some(second));
    assert_eq!(latest.body[index].link_guid(), Some(leaf));
    assert_eq!(inventory.rows[&leaf].item, second_product.item);

    draft.undo().unwrap();
    assert_eq!(draft.save.bytes(), one_edit);
    draft.undo().unwrap();
    assert_eq!(draft.save.bytes(), original);
    assert!(!draft.needs_export);
}

#[test]
fn stored_route_and_quantity_guard() {
    use super::equipment::Overview;
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inventory, cars) = garage(&save).unwrap();
    let car = &cars[0];
    let (index, def) = body::definitions(car.model)
        .iter()
        .enumerate()
        .find(|(_, def)| def.wraps())
        .unwrap();
    let available: Vec<_> = catalog()
        .products
        .iter()
        .filter(|(word, _)| !def.options.contains(word))
        .take(2)
        .collect();
    let (&word, product) = available[0];
    let (&next, _) = available[1];
    let bay = &inventory.rows[&inventory.rows[&car.guid].parent];
    let root = &inventory.rows[&bay.parent];
    let path = |column: &str, pos| format!("{INVENTORIES}/0/{}/{column}/$data/{pos}", LISTS[0]);
    save.patch_section(
        INV,
        &[
            (
                &path(ITEM, root.pos),
                json!(game_hash("vehicle_storage") as i32),
            ),
            (
                &path(SLOT, root.pos),
                json!(game_hash("slotid_vehicle_storage") as i32),
            ),
            (&path(ITEM, bay.pos), json!(0x9d966c16_u32 as i32)),
            (&path(SLOT, bay.pos), json!(0x55a21112_u32 as i32)),
        ],
    )
    .unwrap();
    let (inventory, parked) = garage(&save).unwrap();
    assert!(!parked.iter().any(|parked| parked.guid == car.guid));
    let view = Overview::read(&save, &inventory, &parked).unwrap();
    let stored = view.stored_car(car.guid).unwrap();
    let proposal = fixture_proposal(&save, car, index, word).unwrap();
    assert!(stored.apply_part(&mut save, index, Some(word)).is_err());
    assert!(
        stored
            .apply_part_with_shared(&mut save, index, Some(word), proposal.confirm(true))
            .unwrap()
    );
    let (inventory, parked) = garage(&save).unwrap();
    let row = inventory
        .rows
        .values()
        .find(|row| row.parent == car.guid && row.item == product.item)
        .unwrap();
    assert_eq!(row.list, 0);
    assert!(!parked.iter().any(|other| other.guid == car.guid));
    save.patch_section(INV, &[(&path(QTY, row.pos), json!(2))])
        .unwrap();
    let (inventory, parked) = garage(&save).unwrap();
    let view = Overview::read(&save, &inventory, &parked).unwrap();
    let stored = view.stored_car(car.guid).unwrap();
    let proposal = fixture_proposal(&save, car, index, next).unwrap();
    let stacked = save.bytes();
    assert!(
        stored
            .apply_part_with_shared(&mut save, index, Some(next), proposal.confirm(true))
            .is_err()
    );
    assert_eq!(save.bytes(), stacked);
}

#[test]
fn refuses_ambiguous_sibling_target_before_inventory_insertion() {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (_, cars) = garage(&save).unwrap();
    let car = &cars[0];
    let (index, def) = body::definitions(car.model)
        .iter()
        .enumerate()
        .find(|(_, def)| def.wraps())
        .unwrap();
    let (&word, _) = catalog()
        .products
        .iter()
        .find(|(word, _)| !def.options.contains(word))
        .unwrap();
    let inventory = save.section_json(INV).unwrap();
    let mut owners = inventory
        .pointer(INVENTORIES)
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    owners.push(owners[0].clone());
    save.patch_section(INV, &[(INVENTORIES, json!(owners))])
        .unwrap();
    let before = save.bytes();
    let proposal = fixture_proposal(&save, car, index, word).unwrap();
    assert!(
        apply(
            &mut save,
            car,
            Change::SharedLivery(proposal.confirm(true).unwrap())
        )
        .is_err()
    );
    assert_eq!(save.bytes(), before);
}

#[test]
fn catalog_round_trips_on_a_foreign_vehicle() {
    const PRACTICE: &[u8] = include_bytes!("../fixtures/garage-story.jsav");
    let before = Save::load(PRACTICE).unwrap();
    let (_, cars) = garage(&before).unwrap();
    let targets: Vec<_> = cars
        .iter()
        .filter_map(|car| {
            body::definitions(car.model)
                .iter()
                .position(|def| def.wraps())
                .map(|index| (car, index))
        })
        .collect();
    assert!(!targets.is_empty());

    for (&word, product) in &catalog().products {
        let &(car, index) = targets
            .iter()
            .find(|(car, i)| !body::definitions(car.model)[*i].options.contains(&word))
            .unwrap();
        let mut trial = before.clone();
        let proposal = fixture_proposal(&trial, car, index, word).unwrap();
        assert!(proposal.confirm(false).is_none());
        assert!(
            apply(
                &mut trial,
                car,
                Change::SharedLivery(proposal.confirm(true).unwrap())
            )
            .unwrap()
        );
        assert_eq!(body::shop_item(word), Some(product.item));
        let bytes = trial.bytes();
        let (after_inventory, after_cars) = garage(&Save::load(&bytes).unwrap()).unwrap();
        let touched = after_cars.iter().find(|row| row.guid == car.guid).unwrap();
        assert_eq!(touched.body[index].word, Some(word));
        let item = body::shop_item(word).unwrap();
        let leaf = after_inventory
            .rows
            .values()
            .find(|row| row.parent == car.guid && row.item == item);
        assert!(leaf.is_some());
        for sibling in cars.iter().filter(|sibling| sibling.guid != car.guid) {
            assert_eq!(
                after_cars
                    .iter()
                    .find(|row| row.guid == sibling.guid)
                    .unwrap()
                    .record
                    .raw,
                sibling.record.raw
            );
        }
    }
}

#[test]
fn bison900_reaches_bison4_designs_only_through_the_confirmed_shared_route() {
    // A native specification shows bison900 with parent bison4, but these designs are bound to
    // bison4 alone and no bison900 record or configuration uses them, so fit is unproven.
    let (bison4, bison900) = (game_hash("bison4"), game_hash("bison900"));
    let local = |model| body::definitions(model).iter().find(|d| d.wraps()).unwrap();
    for word in [0x36c2_da0d, 0x492f_7ee6, 0xdfdf_db58] {
        assert!(local(bison4).accepts_saved(word));
        assert!(!local(bison900).options.contains(&word));
        let slot = body::definitions(bison900).iter().position(|d| d.wraps()).unwrap();
        let route = Proposal::new(1, 2, bison900, slot, word, Some(bison4)).unwrap();
        assert!(Proposal::new(1, 2, bison900, slot, word, Some(bison900)).is_none());
        assert!(Proposal::new(1, 2, bison900, slot, word, None).is_none());
        assert!(route.confirm(false).is_none());
        assert!(route.confirm(true).is_some());
    }
}
