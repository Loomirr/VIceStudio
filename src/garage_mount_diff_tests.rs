//! Car parts leave with a replaced car. Anything else still needs confirmation.
use super::*;
use crate::session::{Draft, Source};
use std::collections::BTreeSet;

const FULL: &[u8] = include_bytes!("../fixtures/garage-full.jsav");

fn stray_item() -> u32 {
    game_hash("mount_diff_unlisted_item")
}

fn mount(name: &str, suffix: &str) -> u32 {
    game_hash(&format!("slotid_vmod_{name}_base_{suffix}"))
}

/// Attach one item to a clean, replaceable car in a fresh draft.
fn attach(slot_for: impl Fn(&Car) -> u32, item: u32) -> (Draft, Car, u32) {
    let source = Source::sample("Mount differential", FULL).unwrap();
    let mut draft = Draft::load(&source, 0).unwrap();
    let (inv, cars) = garage(&draft.save).unwrap();
    let car = cars
        .into_iter()
        .find(|car| {
            target(&draft.save, &inv, car)
                .is_ok_and(|t| t.cargo.is_none() && t.unknown.is_empty())
        })
        .unwrap();
    let slot = slot_for(&car);
    inv.add_part(&mut draft.save, car.guid, slot, item).unwrap();
    draft.changed();
    (draft, car, slot)
}

fn swap(draft: &mut Draft, car: &Car, confirmed: bool) -> Result<u64, String> {
    let revision = draft.save.revision();
    replace_with_confirmation(
        &mut draft.save, revision, car, Build::Special(0), "VC1 001", confirmed, None,
    )
}

fn has_row(save: &Save, item: u32, slot: u32) -> bool {
    Inventory::parse(save).unwrap().rows.values().any(|r| (r.item, r.slot) == (item, slot))
}

fn check_replaced_then_undone(mut draft: Draft, item: u32, slot: u32, guid: u64, before: &[u8]) {
    let reopened = Save::load(&draft.save.bytes()).unwrap();
    assert!(garage(&reopened).unwrap().1.iter().any(|car| car.guid == guid));
    assert!(!has_row(&reopened, item, slot));
    draft.changed();
    draft.undo().unwrap();
    assert_eq!(draft.save.bytes(), before);
    assert!(has_row(&draft.save, item, slot));
}

#[test]
fn car_parts_leave_with_the_car_and_undo_exactly() {
    let part = game_hash("vehiclemod_towing_front_histr_02e");
    let unnamed = 0xde7af;
    for (item, suffix) in [
        (stray_item(), "badges"),
        (stray_item(), "aero"),
        (stray_item(), "livery_layer_2"),
        (part, "invented_test_mount"),
        (unnamed, "invented_test_mount"),
    ] {
        let (mut draft, car, slot) = attach(|car| mount(car.name, suffix), item);
        let before = draft.save.bytes().to_vec();
        let inv = Inventory::parse(&draft.save).unwrap();
        assert!(target(&draft.save, &inv, &car).unwrap().unknown.is_empty(), "{suffix}");
        let guid = swap(&mut draft, &car, false).unwrap();
        check_replaced_then_undone(draft, item, slot, guid, &before);
    }
}

#[test]
fn unrecognized_attachments_need_confirmation_and_undo_exactly() {
    let trunk = game_hash("vehicle_trunk_storage_2");
    let other = |car: &Car| if car.name == "elegy" { "manana" } else { "elegy" };
    let cases: [(u32, &dyn Fn(&Car) -> u32); 4] = [
        (stray_item(), &|car| mount(car.name, "invented_test_mount")),
        (stray_item(), &|car| mount(other(car), "aero")),
        (trunk, &|car| mount(car.name, "invented_test_mount")),
        (0x1b0f3a0e, &|car| mount(car.name, "invented_test_mount")),
    ];
    for (item, slot_for) in cases {
        let (mut draft, car, slot) = attach(slot_for, item);
        let before = draft.save.bytes().to_vec();
        let inv = Inventory::parse(&draft.save).unwrap();
        let found = target(&draft.save, &inv, &car).unwrap();
        assert_eq!(found.unknown, [format!("{item:08X} / {slot:08X}")]);
        let refusal = swap(&mut draft, &car, false).unwrap_err();
        assert!(refusal.contains("no verified vehicle mount"), "{refusal}");
        assert_eq!(draft.save.bytes(), before);
        let guid = swap(&mut draft, &car, true).unwrap();
        check_replaced_then_undone(draft, item, slot, guid, &before);
    }
}

#[test]
fn every_indexed_part_and_mount_is_recognized() {
    let index: Value =
        serde_json::from_str(include_str!("../assets/garage-shop-mounts.json")).unwrap();
    let unlisted = game_hash("mount_diff_unlisted_slot");
    let elegy = mounts::Classifier::new("elegy");
    let mut items = BTreeSet::new();
    for item in index["items"].as_array().unwrap() {
        items.insert(id(item).unwrap());
    }
    for name in index["names"].as_array().unwrap() {
        items.insert(game_hash(&format!("vehiclemod_{}", name.as_str().unwrap())));
    }
    for &item in &items {
        assert!(elegy.classify(item, unlisted).is_some(), "{item:08X}");
    }
    let suffixes: Vec<_> = index["mounts"].as_object().unwrap().keys().collect();
    let cars: BTreeSet<_> = models().values().copied().collect();
    for &(_, name) in &cars {
        let classifier = mounts::Classifier::new(name);
        for suffix in &suffixes {
            assert!(classifier.classify(stray_item(), mount(name, suffix)).is_some(), "{name} {suffix}");
        }
    }
    for suffix in &suffixes {
        let (draft, car, _) = attach(|car| mount(car.name, suffix), stray_item());
        let inv = Inventory::parse(&draft.save).unwrap();
        assert!(target(&draft.save, &inv, &car).unwrap().unknown.is_empty(), "{suffix}");
    }
    assert_eq!((items.len(), suffixes.len()), (14_400, 248));
}
