use super::*;

const MANUAL: [u32; 4] = [0x012870EF, 0xBA436326, 0x11FD2047, 0xE871CD31];
const NATIVE: [u32; 7] = [
    749947226, 1997047319, 2099254466, 2280685527, 2301733481, 3532045586, 4019911094,
];

fn roof_index(model: u32) -> usize {
    let mut roof = body::definitions(model).iter().enumerate()
        .filter(|(_, def)| def.suffix() == "lights_roof");
    let index = roof.next().unwrap().0;
    assert!(roof.next().is_none());
    index
}

#[test]
fn fit235_catalogue_preserves_exact_roof_membership_and_stock() {
    let model = game_hash("caracara4x4");
    let def = &body::definitions(model)[roof_index(model)];
    let mut expected = NATIVE.into_iter().chain(MANUAL).collect::<Vec<_>>();
    expected.sort_unstable();
    assert_eq!(def.options, expected);
    assert!(def.nullable);
    assert_eq!(def.options.iter().copied().filter(|&word| def.is_factory(word)).collect::<Vec<_>>(),
               [749947226, 1997047319, 2099254466, 2301733481, 3532045586, 4019911094]);
    for &(other, _) in models().values().filter(|(id, _)| *id != model) {
        assert!(body::definitions(other).iter().all(|def| MANUAL.iter().all(|word| !def.options.contains(word))));
    }
    let sets = body::manual_roof_groups(model).unwrap();
    assert_eq!(sets, &[[MANUAL[0], MANUAL[1]], [MANUAL[2], MANUAL[3]]]);
    for (selector, expected) in [(0, 7), (1, 2), (2, 2)] {
        assert_eq!(def.options.iter().filter(|&&word| body::roof_group_for_word(sets, word) == selector).count(),
                   expected);
    }
    assert!(body::manual_roof_groups(game_hash("bison900")).is_none());
}

fn inspect(save: &Save, guid: u64) -> Car {
    garage(save).unwrap().1.into_iter().find(|c| c.guid == guid).unwrap()
}

fn check_installed(save: &Save, guid: u64, edit: Option<u32>, index: usize) {
    let (inv, cars) = garage(&Save::load(&save.bytes()).unwrap()).unwrap();
    let car = cars.iter().find(|c| c.guid == guid).unwrap();
    let definitions = body::definitions(car.model);
    let slot = game_hash("slotid_vmod_caracara4x4_base_lights_roof");
    assert!(!car.body[index].locked);
    assert_eq!(car.body[index].word, edit);
    assert_eq!(car.body[index].linked(), edit.is_some());
    let words = car.record.words();
    let active = words.into_iter().filter(|w| definitions[index].options.contains(w)).collect::<Vec<_>>();
    assert_eq!(active, edit.into_iter().collect::<Vec<_>>());
    let children = inv.rows.values().filter(|row| row.parent == guid && row.slot == slot)
        .map(|row| row.item).collect::<Vec<_>>();
    match edit {
        Some(word) => assert_eq!(children, [body::shop_item(word).unwrap()]),
        None => assert!(children.is_empty()),
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn fit235_groups_share_one_writer_slot_and_refuse_conflicts() {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inv, siblings) = garage(&save).unwrap();
    let space = choices(&save, &inv).unwrap().spaces[0];
    let model = game_hash("caracara4x4");
    let guid = create_build(&mut save, space, Build::ExpandedStock(model), "VC1 001").unwrap();
    let index = roof_index(model);
    let car = inspect(&save, guid);
    assert!(!car.body[index].locked);
    if car.body[index].is_recorded() {
        assert!(apply(&mut save, &car, Change::Body(index, None)).unwrap());
    }
    check_installed(&save, guid, None, index);
    let mut evidence = Vec::new();
    for initial in MANUAL {
        let mut initial_save = save.clone();
        let car = inspect(&initial_save, guid);
        assert!(apply(&mut initial_save, &car, Change::Body(index, Some(initial))).unwrap());
        check_installed(&initial_save, guid, Some(initial), index);
        evidence.push(initial_save.bytes());
        for replacement in MANUAL.into_iter().filter(|&word| word != initial) {
            let mut selected = initial_save.clone();
            let before = inspect(&selected, guid);
            assert!(apply(&mut selected, &before, Change::Body(index, Some(replacement))).unwrap());
            check_installed(&selected, guid, Some(replacement), index);
            evidence.push(selected.bytes());
            let before = inspect(&selected, guid);
            for sibling in &siblings {
                assert_eq!(inspect(&selected, sibling.guid).record.raw, sibling.record.raw);
            }
            assert!(apply(&mut selected, &before, Change::Body(index, None)).unwrap());
            check_installed(&selected, guid, None, index);
            evidence.push(selected.bytes());
        }
    }

    let car = inspect(&save, guid);
    assert!(apply(&mut save, &car, Change::Body(index, Some(MANUAL[0]))).unwrap());
    let mut dual = inspect(&save, guid).record;
    dual.install(MANUAL[2]).unwrap();
    dual.write(&mut save).unwrap();
    let car = inspect(&save, guid);
    assert!(car.body[index].locked);
    let bytes = save.bytes();
    assert!(apply(&mut save, &car, Change::Body(index, Some(MANUAL[1]))).is_err());
    assert!(apply(&mut save, &car, Change::Body(index, None)).is_err());
    assert_eq!(save.bytes(), bytes);
    evidence.push(bytes);

    use sha2::{Digest, Sha256};
    let effects = evidence.iter().map(|bytes| format!("{:x}", Sha256::digest(bytes))).collect::<Vec<_>>();
    assert_eq!(effects.len(), 29);
    assert_eq!(format!("{:x}", Sha256::digest(effects.concat().as_bytes())), "0de2392bf279032258d3c1e87382d9de53ab9f9577eae65a3b7836fff40c3eda");
}
