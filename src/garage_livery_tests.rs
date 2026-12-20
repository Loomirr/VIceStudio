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

#[test]
fn livery_restriction_effects_match_review_projection() {
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;

    #[derive(serde::Deserialize)]
    struct NativeRow {
        options: Vec<u32>,
        stock: Vec<u32>,
        nullable: bool,
    }
    #[derive(serde::Deserialize)]
    struct Sources {
        livery: HashMap<u32, NativeRow>,
    }
    let sources: Sources = serde_json::from_str(include_str!(
        "../assets/garage-fitment-sources.json"
    ))
    .unwrap();
    let data = catalogue();

    // Freeze the entire shared list, including order, using the independently
    // projected loose-slot membership. This detects changes outside this set.
    assert_eq!(data.shared_wraps.len(), 723);
    assert!(data.shared_wraps.windows(2).all(|w| w[0] < w[1]));
    let mut hash = Sha256::new();
    for &word in &data.shared_wraps {
        hash.update(word.to_le_bytes());
    }
    assert_eq!(
        format!("{:x}", hash.finalize()),
        "26e791ef2f5026ddc183c36e53eb7965abe15e29345f742c2af79d01a9a39fb9"
    );

    #[derive(serde::Deserialize)]
    struct BaseMenus {
        slots: Vec<(String, String)>,
        models: HashMap<u32, Vec<Channel>>,
    }
    #[derive(serde::Deserialize)]
    struct Channel { kind: usize }
    let base: BaseMenus = serde_json::from_str(include_str!("../assets/garage-factory-menus.json")).unwrap();
    let kind = base.slots.iter().position(|row| row.0 == "livery").unwrap();
    let mut targets = Vec::new();
    for (&owner, row) in &sources.livery {
        if base.models.get(&owner).is_some_and(|defs| defs.iter().any(|d| d.kind == kind)) {
            continue;
        }
        let def = definitions(owner).iter().find(|d| d.wraps()).unwrap();
        // Some vehicles have only overlay entries and no native picker prefix.
        if !row.options.iter().any(|&word| def.info(word).is_some_and(|i| !i.added)) {
            continue;
        }
        for &word in &row.options {
            if def.info(word).is_some_and(|info| info.added) {
                targets.push((owner, word, row.stock.contains(&word)));
            }
        }
    }
    targets.sort_unstable();
    let mut shape = Sha256::new();
    for &(owner, word, _) in &targets {
        shape.update(owner.to_le_bytes());
        shape.update(word.to_le_bytes());
    }
    assert_eq!(targets.len(), 27);
    assert_eq!(format!("{:x}", shape.finalize()), "4609fb1fd0ea27401f4a9ac68e83a544e0ecc147bb9d98f1f644d11a64d4b84f");
    let mut stock_changes = 0;
    let mut foreign_choices = 0;
    let mut foreign_model_choices = 0;
    for &(owner, word, native_stock) in &targets {
        let def = definitions(owner).iter().find(|d| d.wraps()).unwrap();
        let source = &sources.livery[&owner];
        assert!(source.options.contains(&word));
        assert_eq!(source.stock.contains(&word), native_stock);
        assert_eq!(def.nullable, source.nullable);
        assert!(def.options.contains(&word) && def.accepts_saved(word));
        // Three options are restored by a unique fitted component on a factory
        // build. Check that separate path before counting a changed stock flag.
        let factory = matches!((owner, word),
            (11251904, 1616339256) | (1141395928, 3427961674) | (4087738880, 2503989294));
        assert_eq!(def.is_factory(word), factory);
        stock_changes += usize::from(native_stock && !factory);
        let info = def.info(word).unwrap();
        assert!(info.added);
        assert_eq!(info.factory, factory);
        assert!(data.shared_wraps.binary_search(&word).is_ok());
        assert!(shop_item(word).is_some());
        if factory {
            assert!(def.note(word).starts_with("Factory record"));
            let mount = stock::livery_sources()
                .filter(|(model, _, parts, _)| *model == owner && parts.contains(&word))
                .map(|(_, _, _, item)| item)
                .collect::<Vec<_>>();
            assert!(!mount.is_empty());
            assert_eq!(info.record_only, mount.contains(&None));
        } else {
            assert!(!info.record_only);
            assert!(def.note(word).starts_with("Model data"));
        }
        assert_eq!(def.edit_item(word), if info.record_only { None } else { shop_item(word) });

        // The resolved per-model menu preserves the surviving native prefix.
        let retained: Vec<_> = source.options.iter().copied().filter(|w| {
            !targets.iter().any(|&(m, id, _)| m == owner && id == *w)
        }).collect();
        assert!(def.options.starts_with(&retained));

        // These are the foreign choices that would disappear if the owner
        // gained the native option before the retail-to-loose pass.
        for (&other, defs) in &data.models {
            for foreign in defs.iter().filter(|d| d.wraps()) {
                if other == owner {
                    continue;
                }
                if foreign.info(word).is_some() {
                    assert_eq!((owner, word, other), (2780720188, 1227849446, 2869505028));
                    assert!(foreign.options.contains(&word));
                    assert!(foreign.accepts_saved(word));
                    assert_eq!(foreign.edit_item(word), shop_item(word));
                    foreign_model_choices += 1;
                    continue;
                }
                assert!(foreign.info(word).is_none());
                assert!(!foreign.options.contains(&word));
                assert!(foreign.accepts_saved(word));
                assert!(data.shared_wraps.binary_search(&word).is_ok());
                assert_eq!(foreign.edit_item(word), shop_item(word));
                foreign_choices += 1;
            }
        }
    }
    assert_eq!(stock_changes, 19);
    assert_eq!(foreign_model_choices, 1);
    assert_eq!(foreign_choices, 7_478);
}

#[test]
fn model_overlay_keeps_excluded_liveries_out_of_the_initial_factory_picker() {
    let vetoes: serde_json::Value =
        serde_json::from_str(include_str!("../assets/garage-fitments.json")).unwrap();
    let base = base_catalogue();
    let kind = base.slots.iter().position(|(key, _)| key == "livery").unwrap();
    let mut checked = 0;
    for (model, parts) in vetoes["exclusions"].as_object().unwrap() {
        let model: u32 = model.parse().unwrap();
        let initial = base.models[&model].iter().find(|d| d.kind == kind).unwrap();
        let final_model = definitions(model).iter().find(|d| d.wraps()).unwrap();
        let mut browser = Browser::default();
        let local = browser.choices(final_model, None);
        browser.group = 3;
        let shared = browser.choices(final_model, None);
        for word in parts.as_array().unwrap() {
            let word = u32::try_from(word.as_u64().unwrap()).unwrap();
            assert!(!initial.options.contains(&word) && !initial.stock.contains(&word));
            assert_eq!(final_model.options.iter().filter(|&&v| v == word).count(), 1);
            assert!(final_model.info(word).expect("exact-model design overlay").added);
            assert!(local.contains(&word) && !shared.contains(&word));
            checked += 1;
        }
    }
    assert_eq!(checked, 27);
}
