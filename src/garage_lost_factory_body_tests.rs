//! Private coverage of the existing typed draft and owned body writers.
use super::*;
use crate::draft_composer::{Draft, DraftError, Group, PartChoice, compose};

struct Case {
    model: u32,
    word: u32,
    slot: u32,
    draft_item: Option<u32>,
    scoped: bool,
    linked_tire_available: Option<bool>,
}

// The comparator supplies model/word cases. Every test input is checked against
// the live typed menu, native backing and owned part definition before use.
const CASES: &[Case] = &[
    Case { model: 0x04CE68AC, word: 0x56DA48E9, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x1004EDA4, word: 0x83B13570, slot: 0x74D5E091, draft_item: Some(0x2387A82A), scoped: false, linked_tire_available: None },
    Case { model: 0x11CBC051, word: 0x14D06071, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x11CBC051, word: 0x615DD057, slot: 0x814A6407, draft_item: Some(0x83DC4AA8), scoped: false, linked_tire_available: None },
    Case { model: 0x196F9418, word: 0x02DD392F, slot: 0x74D5E091, draft_item: Some(0xD9956152), scoped: false, linked_tire_available: None },
    Case { model: 0x196F9418, word: 0xE03CD06B, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x20FE4623, word: 0x65A05D9F, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x20FE4623, word: 0xA240EA58, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x2EF89E46, word: 0xA70104D4, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x3944D5A0, word: 0x93184C07, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x3E3D1F59, word: 0x65A05D9F, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x4DC079D7, word: 0x2983CB05, slot: 0x74D5E091, draft_item: Some(0xBCBDCE9F), scoped: false, linked_tire_available: None },
    Case { model: 0x4E4EFE36, word: 0xD2D6D515, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x4EE74355, word: 0x93184C07, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x62D848C4, word: 0xB2144570, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(true) },
    Case { model: 0x63171D46, word: 0x93184C07, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x65BCA221, word: 0xE00AA295, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(true) },
    Case { model: 0x6827CF72, word: 0x16D23A84, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x6827CF72, word: 0x752077DC, slot: 0x814A6407, draft_item: Some(0x4B8259F1), scoped: false, linked_tire_available: None },
    Case { model: 0x7EAAC5F4, word: 0xAD43CD58, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0x8CF5CAE1, word: 0x65A05D9F, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x8EF5E388, word: 0x615DD057, slot: 0x814A6407, draft_item: Some(0x83DC4AA8), scoped: false, linked_tire_available: None },
    Case { model: 0xAB092C04, word: 0x16D23A84, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0xAB092C04, word: 0x752077DC, slot: 0x814A6407, draft_item: Some(0x4B8259F1), scoped: false, linked_tire_available: None },
    Case { model: 0xB98738F8, word: 0x615DD057, slot: 0x814A6407, draft_item: Some(0x83DC4AA8), scoped: false, linked_tire_available: None },
    Case { model: 0xBA5334AC, word: 0x16D23A84, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0xBA5334AC, word: 0xF08C5913, slot: 0x74D5E091, draft_item: Some(0x83D45CC9), scoped: false, linked_tire_available: None },
    Case { model: 0xBB78956A, word: 0x65A05D9F, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0xCB84DF29, word: 0x689B348B, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0xCB84DF29, word: 0x69048356, slot: 0x74D5E091, draft_item: Some(0x53C52828), scoped: false, linked_tire_available: None },
    Case { model: 0xCB84DF29, word: 0xE03B3294, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0xCC891FEB, word: 0x83B13570, slot: 0x74D5E091, draft_item: Some(0x2387A82A), scoped: false, linked_tire_available: None },
    Case { model: 0xD3BE5F0C, word: 0x10D01F46, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0xD3BE5F0C, word: 0x7EDD9473, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(true) },
    Case { model: 0xE9805550, word: 0x615DD057, slot: 0x814A6407, draft_item: Some(0x83DC4AA8), scoped: false, linked_tire_available: None },
    Case { model: 0xFA9D4065, word: 0x7F41AC85, slot: 0x74D5E091, draft_item: Some(0x0014E145), scoped: false, linked_tire_available: None },
    Case { model: 0xFA9D4065, word: 0x99EFA6CC, slot: 0x85BE39BE, draft_item: None, scoped: false, linked_tire_available: Some(false) },
    Case { model: 0xFA9D4065, word: 0xC2FA4C4A, slot: 0x5BF3AA11, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x04CE68AC, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0x04CE68AC, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x196F9418, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x196F9418, word: 0x5E35A255, slot: 0xDBA01671, draft_item: Some(0xC1EFF259), scoped: false, linked_tire_available: None },
    Case { model: 0x20FE4623, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x20FE4623, word: 0x3762CB7C, slot: 0xDBA01671, draft_item: Some(0x76E176C0), scoped: false, linked_tire_available: None },
    Case { model: 0x3944D5A0, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0x3944D5A0, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x3E3D1F59, word: 0x094B7189, slot: 0x1EAD7C99, draft_item: Some(0xE87FA55F), scoped: true, linked_tire_available: None },
    Case { model: 0x3E3D1F59, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0x3E3D1F59, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x4DC079D7, word: 0x056465F6, slot: 0xDBA01671, draft_item: Some(0x245AD1B5), scoped: false, linked_tire_available: None },
    Case { model: 0x4DC079D7, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x4E4EFE36, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x4E4EFE36, word: 0xC5DCA8A3, slot: 0xDBA01671, draft_item: Some(0xEEA9C577), scoped: false, linked_tire_available: None },
    Case { model: 0x4EE74355, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0x4EE74355, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x63171D46, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x63171D46, word: 0x54132D00, slot: 0xDBA01671, draft_item: Some(0xF4D54A0C), scoped: false, linked_tire_available: None },
    Case { model: 0x831A21D5, word: 0x60C13F50, slot: 0x1EAD7C99, draft_item: Some(0xBA8D538B), scoped: true, linked_tire_available: None },
    Case { model: 0x831A21D5, word: 0xF07367D0, slot: 0xDBA01671, draft_item: Some(0x87B71BF8), scoped: false, linked_tire_available: None },
    Case { model: 0x8CF5CAE1, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0xB5D306A4, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0xB5D306A4, word: 0x4D158A02, slot: 0xDBA01671, draft_item: Some(0xE5312B69), scoped: false, linked_tire_available: None },
    Case { model: 0xBA5334AC, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0xBA5334AC, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0xBB78956A, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0xBB78956A, word: 0x330F127E, slot: 0xDBA01671, draft_item: Some(0x4ECF6BBB), scoped: false, linked_tire_available: None },
    Case { model: 0xCFF986EB, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0xD3BE5F0C, word: 0x094B7189, slot: 0x1EAD7C99, draft_item: Some(0xE87FA55F), scoped: true, linked_tire_available: None },
    Case { model: 0xD3BE5F0C, word: 0x5E35A255, slot: 0xDBA01671, draft_item: Some(0xC1EFF259), scoped: false, linked_tire_available: None },
    Case { model: 0xF3A5F200, word: 0x1492985C, slot: 0xDBA01671, draft_item: Some(0xB1D286B2), scoped: false, linked_tire_available: None },
    Case { model: 0xF3A5F200, word: 0x23EC9125, slot: 0x1EAD7C99, draft_item: Some(0x39F706B8), scoped: true, linked_tire_available: None },
    Case { model: 0x440851D8, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x56D42971, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x81634188, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0x8CF5CAE1, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0xF8C2E0E7, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
    Case { model: 0xFC878C91, word: 0x7EBFAE98, slot: 0x1966440B, draft_item: None, scoped: false, linked_tire_available: None },
];

fn fixture() -> Save {
    Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap()
}

fn position(case: &Case) -> (usize, &'static body::Definition) {
    let mut options = body::definitions(case.model).iter().enumerate()
        .filter(|(_, definition)| definition.options.contains(&case.word));
    let result = options.next().unwrap_or_else(|| panic!(
        "No owned editor option {:08X}/{:08X}", case.model, case.word
    ));
    assert!(options.next().is_none(), "Ambiguous owned editor slot");
    let def = result.1;
    let expected = match def.suffix() {
        "tyre_presets" => 0x85BE39BE,
        "seats" => 0x5BF3AA11,
        suffix => game_hash(suffix),
    };
    assert_eq!(expected, case.slot, "{:08X}/{:08X}", case.model, case.word);
    assert!(!def.is_factory(case.word), "A retired factory label was restored without evidence");
    result
}

fn seed_draft(model: u32) -> Draft {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let row = menu.models.iter().find(|entry| entry.model == model).unwrap();
    let (configuration, source, item) = row.configurations.iter().enumerate()
        .filter_map(|(index, &(spec, key))| {
            let source = &backing.configurations[&(model, spec, key)];
            let distinct = source.ordered_words.iter().copied().collect::<HashSet<_>>();
            if distinct.is_empty() || distinct.len() != source.ordered_words.len() || distinct.contains(&0) {
                return None;
            }
            let item = std::iter::once(source.item)
                .chain(backing.models[&model].item_choices.iter().copied())
                .find(|id| models().get(id).is_some_and(|row| row.0 == model))?;
            Some((index, source, item))
        }).next().unwrap_or_else(|| panic!("No parkable native seed for {model:08X}"));
    Draft {
        menu_revision: backing.menu_revision, model, configuration: configuration as u32,
        source_fingerprint: source.fingerprint, remove: vec![], moves: vec![], insert: vec![],
        review_parts: vec![], children: vec![], review_children: vec![],
        title: Some("Body control".into()), item: Some(item), preset: Some(0),
        group: Group::Unassigned,
    }
}

fn park(save: &mut Save, request: &Draft) -> u64 {
    let draft = draft_bridge::PreparedDraft::from_choice(save, request)
        .unwrap_or_else(|error| panic!("prepare {:08X}: {error}", request.model));
    let inv = Inventory::parse(save).unwrap();
    let space = choices(save, &inv).unwrap().spaces[0];
    create_with_draft(save, space, &draft, "BDY 243")
        .unwrap_or_else(|error| panic!("park {:08X}: {error}", request.model))
}

fn status(save: &Save, guid: u64) -> (Inventory, Car) {
    let (inv, cars) = garage(save).unwrap();
    (inv, cars.into_iter().find(|car| car.guid == guid).unwrap())
}

fn draft_scope(menu: &crate::draft_composer::menu::SourceMenus, model: u32, ordinal: u32) -> bool {
    let (_, backing) = draft_bridge::backing().unwrap();
    let row = menu.models.iter().find(|entry| entry.model == model).unwrap();
    backing.models[&model].installed_words.contains(&menu.typed_parts[ordinal as usize].0)
        || row.additions.contains(&ordinal)
        || row.pools.iter().any(|&pool| menu.pools[pool as usize].1.contains(&ordinal))
}

fn compose_case(case: &Case) -> bool {
    let (_, def) = position(case);
    let (menu, backing) = draft_bridge::backing().unwrap();
    let mut matches = menu.typed_parts.iter().enumerate()
        .filter(|(_, (word, _))| *word == case.word);
    let (ordinal, &(_, slot_index)) = matches.next().unwrap();
    assert!(matches.next().is_none());
    assert_eq!(menu.slots[slot_index as usize], case.slot);
    let ordinal = ordinal as u32;
    assert_eq!(draft_scope(menu, case.model, ordinal), case.scoped);

    let mut request = seed_draft(case.model);
    let stock = compose(menu, backing, &request).unwrap();
    request.remove = stock.parts.iter().enumerate()
        .filter(|(_, word)| def.accepts_saved(**word))
        .map(|(index, _)| index as u32).collect();
    let mut expected: Vec<_> = stock.parts.iter().copied()
        .filter(|&word| !def.accepts_saved(word)).collect();
    request.insert.push((expected.len() as u32, PartChoice::Typed(ordinal)));
    expected.push(case.word);
    if !case.scoped {
        assert_eq!(compose(menu, backing, &request).unwrap_err(), DraftError::PartReview);
        request.review_parts.push(ordinal);
    }
    let direct = compose(menu, backing, &request).unwrap();
    assert_eq!(direct.parts, expected);

    let linked = if let Some(item) = case.draft_item {
        let (_, parts) = menu.item_bindings.iter().find(|(id, _)| *id == item).unwrap();
        assert!(parts.contains(&ordinal));
        let (index, (_, suffix)) = backing.child_mounts.iter().enumerate()
            .find(|(_, (id, _))| *id == item).unwrap();
        assert_eq!(game_hash(suffix), case.slot);
        assert!(!suffix.starts_with('@'));
        request.children.push((index as u32, 1));
        if !parts.iter().any(|&part| draft_scope(menu, case.model, part)) {
            assert_eq!(compose(menu, backing, &request).unwrap_err(), DraftError::ChildReview);
            request.review_children.push(index as u32);
        }
        let mount = game_hash(&format!("slotid_vmod_{}_base_{suffix}", backing.models[&case.model].name));
        Some((item, mount))
    } else {
        assert!(menu.item_bindings.iter().all(|(_, parts)| !parts.contains(&ordinal)));
        None
    };
    let made = compose(menu, backing, &request).unwrap();
    assert_eq!(made.parts, expected);
    assert_eq!(made.children.iter().map(|child| (child.item, child.mount))
        .collect::<Vec<_>>(), linked.into_iter().collect::<Vec<_>>());
    let mut save = fixture();
    let guid = park(&mut save, &request);
    let opened = Save::load(&save.bytes()).unwrap();
    let (inv, parked) = status(&opened, guid);
    assert_eq!((parked.model, parked.record.words()), (case.model, expected));
    let children: Vec<_> = inv.rows.values().filter(|row| row.parent == guid)
        .map(|row| (row.item, row.slot, row.list)).collect();
    assert_eq!(children, linked.map(|(item, slot)| (item, slot, 0)).into_iter().collect::<Vec<_>>());
    linked.is_some()
}

fn right_seat(left: u32) -> u32 {
    let name = body::word_name(left).unwrap().strip_prefix("cmn_seat_lf_").unwrap();
    game_hash(&format!("cmn_seat_rf_{name}"))
}

fn owned_seed(case: &Case, link: bool) -> (Save, u64, u32) {
    let (_, def) = position(case);
    let mut save = fixture();
    let guid = park(&mut save, &seed_draft(case.model));
    let (inv, mut car) = status(&save, guid);
    let source = car.record.words();
    let seats = def.suffix() == "seats";
    let seed = def.options.iter().copied()
        .find(|&word| word != case.word && (!link || body::shop_item(word).is_some()))
        .unwrap();
    let mut words: Vec<_> = source.iter().copied().filter(|&word| {
        !(def.accepts_saved(word) || seats && body::word_name(word)
            .is_some_and(|name| name.starts_with("cmn_seat_rf_")))
    }).collect();
    words.push(seed);
    if seats {
        words.push(right_seat(seed));
    }
    car.record.set_words(&words).unwrap();
    car.record.write(&mut save).unwrap();
    if link {
        let mount = game_hash(&format!("slotid_vmod_{}_base_{}", car.name, def.suffix()));
        inv.add_part(&mut save, guid, mount, body::shop_item(seed).unwrap()).unwrap();
    }
    (save, guid, seed)
}

fn owned_case(case: &Case) {
    let (index, def) = position(case);
    let (mut save, guid, seed) = owned_seed(case, false);
    let (_, car) = status(&save, guid);
    assert_eq!(car.body[index].word, Some(seed));
    assert!(!car.body[index].locked && !car.body[index].linked());
    let inventory = save.section_bytes(INV).unwrap().to_vec();
    let seats = def.suffix() == "seats";
    let expected: Vec<_> = car.record.words().into_iter().map(|word| {
        if word == seed { case.word }
        else if seats && word == right_seat(seed) { right_seat(case.word) }
        else { word }
    }).collect();
    assert!(apply(&mut save, &car, Change::Body(index, Some(case.word)))
        .unwrap_or_else(|error| panic!("owned {:08X}/{:08X}: {error}", case.model, case.word)));
    let reopened = Save::load(&save.bytes()).unwrap();
    let (_, after) = status(&reopened, guid);
    assert_eq!(after.record.words(), expected);
    assert_eq!(after.body[index].word, Some(case.word));
    assert!(!after.body[index].locked && !after.body[index].linked());
    assert_eq!(reopened.section_bytes(INV).unwrap(), inventory.as_slice());
    assert_eq!(after.record.plate(), car.record.plate());
}

fn linked_case(case: &Case, wanted_item: Option<u32>) {
    let (index, def) = position(case);
    let (mut save, guid, seed) = owned_seed(case, true);
    let (_, car) = status(&save, guid);
    let link = car.body[index].link_guid().unwrap();
    assert_eq!(car.body[index].word, Some(seed));
    assert!(!car.body[index].locked);
    assert_eq!(def.available(&car.body[index], case.word), wanted_item.is_some());
    let before = save.bytes();
    let result = apply(&mut save, &car, Change::Body(index, Some(case.word)));
    let Some(wanted_item) = wanted_item else {
        assert!(result.unwrap_err().contains("No matching tire preset"));
        assert!(save.bytes() == before);
        return;
    };
    assert!(result.unwrap());
    let reopened = Save::load(&save.bytes()).unwrap();
    let (inventory, after) = status(&reopened, guid);
    let row = &inventory.rows[&link];
    assert_eq!((row.parent, row.item), (guid, wanted_item));
    assert_eq!(after.body[index].link_guid(), Some(link));
    assert_eq!(after.body[index].word, Some(case.word));
    assert!(!after.body[index].locked);
    assert_eq!(after.record.words(), car.record.words().into_iter()
        .map(|word| if word == seed { case.word } else { word }).collect::<Vec<_>>());
    assert_eq!(after.record.plate(), car.record.plate());
}

#[test]
fn all_displaced_factory_choices_compose_and_park_with_exact_typed_bindings() {
    assert_eq!(CASES.len(), 77);
    assert_eq!(CASES.iter().map(|case| (case.model, case.word)).collect::<HashSet<_>>().len(), 77);
    let linked = CASES.iter().filter(|case| compose_case(case)).count();
    assert_eq!(linked, 46);
    assert_eq!(CASES.iter().filter(|case| case.scoped).count(), 18);
}

#[test]
fn all_displaced_factory_choices_apply_to_existing_unlinked_parts() {
    assert_eq!(CASES.len(), 77);
    for case in CASES {
        owned_case(case);
    }
}

#[test]
fn all_independently_bound_items_apply_with_exact_linked_readback() {
    let mut linked = 0;
    for case in CASES {
        if let Some(item) = case.draft_item {
            assert_eq!(body::shop_item(case.word), Some(item));
            linked_case(case, Some(item));
            linked += 1;
        }
    }
    assert_eq!(linked, 46);
}

#[test]
fn displaced_linked_tires_preserve_existing_mapping_restrictions() {
    let (mut accepted, mut refused) = (0, 0);
    for case in CASES {
        if let Some(allowed) = case.linked_tire_available {
            assert_eq!(position(case).1.suffix(), "tyre_presets");
            assert_eq!(body::shop_item(case.word).is_some(), allowed);
            linked_case(case, body::shop_item(case.word));
            accepted += usize::from(allowed);
            refused += usize::from(!allowed);
        }
    }
    assert_eq!((accepted, refused), (3, 15));
}

