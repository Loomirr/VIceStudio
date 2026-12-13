use super::*;

#[test]
fn livery_catalogue() {
    let data = catalogue();
    let mut models_seen = 0;
    let mut options = 0;
    let mut added = 0;
    let mut from_index = 0;
    let mut special = 0;
    let mut direct = 0;
    let mut meshes = 0;
    for (&model, defs) in &data.models {
        let Some(d) = defs.iter().find(|d| d.wraps()) else {
            continue;
        };
        assert!(models().values().any(|(m, _)| *m == model));
        assert_eq!(defs.iter().filter(|d| d.wraps()).count(), 1);
        assert_eq!(
            d.options.iter().collect::<HashSet<_>>().len(),
            d.options.len()
        );
        models_seen += 1;
        for &id in &d.options {
            assert_ne!(id, 0);
            assert!(!is_fixed_plate_id(id) && tracker::word_label(id).is_none());
            assert!(
                defs.iter()
                    .filter(|other| !other.wraps())
                    .all(|other| !other.accepts_saved(id))
            );
            let info = d.info(id).unwrap();
            options += 1;
            added += usize::from(info.added);
            from_index += usize::from(info.stickers.is_some());
            special += usize::from(!info.names.is_empty());
            direct += usize::from(info.factory);
            meshes += usize::from(!info.meshes.is_empty());
        }
    }
    println!(
        "Livery {models_seen} models, {options} options, {added} new, {from_index} indexed, {direct} factory, {special} aliases, {meshes} mesh sets"
    );
    assert_eq!(data.shared_wraps.len(), 723);
    assert_eq!(
        data.shared_wraps
            .iter()
            .filter(|w| data.names.contains_key(w))
            .count(),
        349
    );
    assert_eq!(from_index, 2379);
    assert_eq!(meshes, 145);
    assert_eq!(models_seen, 278);
    assert_eq!((options, added), (2563, 728));
    for (model, query, expected) in [
        ("italirsx", "status rsx", 0x92ada883),
        ("youga2", "love fist", 0x437e6e1e),
        ("cheetah2", "1010", 0x7516ec78),
        ("emerus", "purple drank", 0xd79833e4),
        ("golfcarthotrod", "brimstone", 0x22027890),
    ] {
        let d = definitions(game_hash(model))
            .iter()
            .find(|d| d.wraps())
            .unwrap();
        let b = Browser {
            query: query.into(),
            group: 1,
            ..Default::default()
        };
        assert!(b.choices(d, None).contains(&expected), "{model}");
    }
}
#[test]
fn livery_shared_filters_and_foreign_model() {
    let rsx = definitions(game_hash("italirsx"))
        .iter()
        .find(|d| d.wraps())
        .unwrap();
    assert!(!rsx.accepts_saved(0x7516ec78));
    let mut b = Browser {
        group: 3,
        named_only: true,
        ..Default::default()
    };
    let named = b.choices(rsx, None);
    assert!(named.len() >= 348);
    assert!(named.iter().all(|id| rsx.info(*id).is_none()
        && (catalogue().names.contains_key(id) || !rsx.aliases(*id).is_empty())));
    for term in ["honey", "7c65e924", "7ebd2257"] {
        b.query = term.into();
        assert!(b.choices(rsx, None).contains(&0x7c65e924));
    }
    let emerus = definitions(game_hash("emerus"))
        .iter()
        .find(|d| d.wraps())
        .unwrap();
    assert!(emerus.aliases(0x7c65e924).contains(&"Honeycomb Emerus"));
    assert_eq!(emerus.wrap_title(0x7c65e924), "Honey · 7C65E924");
}
fn expected_record(record: &Record, part: &Installed, id: u32) -> Vec<u8> {
    let mut r = record.clone();
    let mut words = r.words();
    if let Some(old) = part.word {
        let pos = words.iter().position(|&k| k == old).unwrap();
        words[pos] = id;
    } else {
        words.push(id);
    }
    r.set_words(&words).unwrap();
    assert_eq!(
        &r.raw[42 + 4 * r.word_count..],
        &record.raw[42 + 4 * record.word_count..]
    );
    assert_eq!(r.plate(), record.plate());
    r.raw
}
