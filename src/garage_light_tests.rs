use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn lighting_ambiguity_and_removal() {
    let (model, save, guid) = stock::light_examples()
        .find(|(model, _, _)| *model == game_hash("italirsx"))
        .unwrap();
    let defs = definitions(model);
    let slot = defs.iter().position(|d| d.suffix() == BULB).unwrap();
    let (inv, cars) = garage(&save).unwrap();
    let car = cars.iter().find(|c| c.guid == guid).unwrap();
    let d = &defs[slot];
    let old = car.body[slot].word.unwrap();
    let foreign = game_hash("light_tint_rear_cyan_01");
    let mut trial = save.clone();
    assert!(apply(&mut trial, car, Change::Body(slot, Some(foreign))).is_err());
    assert!(!apply(&mut trial, car, Change::Body(slot, Some(old))).unwrap());
    assert!(trial.bytes() == save.bytes());
    let mut rec = car.record.clone();
    let mut words = rec.words();
    words.push(old);
    rec.set_words(&words).unwrap();
    let state = inventory(&inv, guid, model, car.name, &rec);
    assert!(state[slot].locked);
    assert!(
        edit(
            &mut trial,
            &inv,
            guid,
            &mut rec,
            d,
            &state[slot],
            Some(d.options[0])
        )
        .is_err()
    );
    assert!(trial.bytes() == save.bytes());
    assert!(apply(&mut trial, car, Change::Body(slot, None)).unwrap());
    let after = garage(&trial).unwrap().1;
    let updated = after.iter().find(|c| c.guid == guid).unwrap();
    assert!(!updated.body[slot].is_recorded());
    assert!(apply(&mut trial, updated, Change::Body(slot, Some(old))).unwrap());
    let restored = garage(&trial).unwrap().1;
    let restored = restored.iter().find(|c| c.guid == guid).unwrap();
    assert_eq!(restored.body[slot], car.body[slot]);
    assert_eq!(restored.record.plate(), car.record.plate());
    assert_eq!(save.section_bytes(INV), trial.section_bytes(INV));
    assert!(
        stock::glass_sources()
            .any(|(_, title, words)| title == "Yago's Elegy" && words.contains(&0x1082b7df))
    );
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn lighting_catalogue() {
    let mut count = [0usize; 5];
    let mut exact = [
        HashSet::new(),
        HashSet::new(),
        HashSet::new(),
        HashSet::new(),
        HashSet::new(),
    ];
    for (&model, defs) in &catalogue().models {
        for (k, (suffix, _)) in TYPES.iter().enumerate() {
            let Some(def) = defs.iter().find(|d| d.suffix() == *suffix) else {
                continue;
            };
            assert!(models().values().any(|(m, _)| *m == model));
            assert_eq!(defs.iter().filter(|d| d.kind == def.kind).count(), 1);
            assert_eq!(def.options.len(), if k == 0 { 76 } else { 14 });
            for &w in &def.options {
                assert!(!is_fixed_plate_id(w) && tracker::word_label(w).is_none());
                assert!(
                    defs.iter()
                        .all(|d| d.kind == def.kind || !d.accepts_saved(w))
                );
                assert!(!def.option_label(Some(w)).contains("Existing shop part"));
                assert_eq!(shop_item(w).is_some(), k < 2);
                if OBSERVED.contains(&w) {
                    exact[k].insert(w);
                }
            }
            count[k] += 1;
        }
    }
    println!(
        "Lighting models {count:?} factory IDs {:?}",
        exact.map(|x| x.len())
    );
    assert_eq!(count, [200, 207, 186, 228, 222]);
    assert_eq!(BULBS.values().filter(|b| b.direct).count(), 32);
    assert_eq!(BULBS.values().filter(|b| b.family.is_some()).count(), 73);
    assert_eq!(
        BULBS.values().map(|b| b.item).collect::<HashSet<_>>().len(),
        76
    );
    let rsx = definitions(game_hash("italirsx"));
    let bulbs = rsx.iter().find(|d| d.suffix() == BULB).unwrap();
    let bulb = 0x330f127e;
    let has_reference = |model, words: &[u32]| model == game_hash("italirsx") && words.contains(&bulb);
    assert!(bulbs.options.contains(&bulb));
    assert!(stock::legacy_appearance_sources().any(|(model, _, words)| has_reference(model, words)));
    assert_eq!(
        bulbs.is_factory(bulb),
        stock::glass_sources().any(|(model, _, words)| has_reference(model, words))
    );
    assert_eq!(BULBS[&0x330f127e].family, Some(2));
    assert_eq!(shop_item(0x330f127e), Some(0x4ecf6bbb));
    assert!(!bulbs.accepts_saved(0x701cdf46));
    assert_eq!(game_hash("light_tint_rear_purple_01"), 0x50bee929);
}

fn verify_words(before: &Record, after: &Record, part: &Installed, w: u32) {
    let mut expected = before.clone();
    let mut words = before.words();
    if let Some(old) = part.word {
        let pos = words.iter().position(|&x| x == old).unwrap();
        words[pos] = w;
    } else if !part.linked() {
        words.push(w);
    }
    expected.set_words(&words).unwrap();
    assert!(after.raw == expected.raw);
    assert_eq!(before.plate(), after.plate());
    assert_eq!(
        before.raw[42 + 4 * before.word_count..],
        after.raw[42 + 4 * after.word_count..]
    );
}
