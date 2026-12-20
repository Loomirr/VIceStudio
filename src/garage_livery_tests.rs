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
    assert_eq!(from_index, 2379);
    assert_eq!(meshes, 145);
    assert_eq!(models_seen, 278);
    assert_eq!((options, added), (2563, 695));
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
    assert!(rsx.accepts_saved(0x7516ec78));
    assert!(!rsx.options.contains(&0x7516ec78));
    assert!(!Browser::default().choices(rsx, None).contains(&0x7516ec78));
    assert_eq!(shared_livery::item(0x7c65e924), Some(0x7ebd2257));
    let emerus = definitions(game_hash("emerus"))
        .iter()
        .find(|d| d.wraps())
        .unwrap();
    assert!(emerus.aliases(0x7c65e924).contains(&"Honeycomb Emerus"));
    assert_eq!(emerus.wrap_title(0x7c65e924), "Honey · 7C65E924");
}
#[test]
fn livery_templates_supply_all_missing_initial_model_channels() {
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
    #[derive(serde::Deserialize)]
    struct FactoryMenus {
        slots: Vec<(String, String)>,
        models: HashMap<u32, Vec<Channel>>,
    }
    #[derive(serde::Deserialize)]
    struct Channel {
        kind: usize,
    }

    let native: Sources =
        serde_json::from_str(include_str!("../assets/garage-fitment-sources.json")).unwrap();
    let factory: FactoryMenus =
        serde_json::from_str(include_str!("../assets/garage-factory-menus.json")).unwrap();
    let kind = factory.slots.iter().position(|(key, _)| key == "livery").unwrap();
    let base = base_catalogue();
    let mut imported = 0;
    for (model, template) in native.livery {
        let Some(existing) = factory.models.get(&model) else { continue };
        if existing.iter().any(|row| row.kind == kind) {
            continue;
        }
        let initial = base.models[&model].iter().find(|row| row.kind == kind).unwrap();
        assert_eq!(initial.nullable, template.nullable);
        assert_eq!(initial.options, template.options);
        assert_eq!(initial.stock, template.stock);
        let resolved = definitions(model).iter().find(|row| row.wraps()).unwrap();
        assert_eq!(resolved.nullable, template.nullable);
        assert!(resolved.options.starts_with(&initial.options));
        let visible = Browser::default().choices(resolved, None);
        for word in initial.options.iter().copied() {
            assert!(resolved.accepts_saved(word) && visible.contains(&word));
            assert!(!resolved.info(word).unwrap().added);
            assert_eq!(resolved.options.iter().filter(|&&candidate| candidate == word).count(), 1);
        }
        imported += 1;
    }
    assert_eq!(imported, 24);
}
