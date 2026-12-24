use super::*;
#[cfg(feature = "private-comparison-tests")]
#[test]
fn roof_catalogue() {
    let data = catalogue();
    assert_eq!(data.roofs.len(), 318);
    assert_eq!(
        data.roofs
            .keys()
            .map(|w| data.items[w])
            .collect::<HashSet<_>>()
            .len(),
        318
    );
    assert_eq!(
        data.roofs
            .keys()
            .filter(|w| data.technical_names.contains_key(w))
            .count(),
        317
    );
    assert_eq!(name(0x6db0225b), Some("Hot Pink"));
    assert_eq!(item_name(paint::ROOF_BLACK_ITEM), Some("Black 1"));
    let mut factory = HashSet::new();
    let mut recipes = 0;
    let mut models = HashSet::new();
    for (model, _, words) in stock::legacy_appearance_sources() {
        for &w in words.iter().filter(|w| data.roofs.contains_key(w)) {
            models.insert(model);
            factory.insert(w);
            recipes += 1;
            assert!(
                definitions(model)
                    .iter()
                    .any(|d| d.roof_color() && d.accepts_saved(w))
            );
        }
    }
    for (model, _, words) in stock::glass_sources() {
        if let Some(roof) = definitions(model).iter().find(|d| d.roof_color()) {
            for &word in words.iter().filter(|w| data.roofs.contains_key(w)) {
                assert!(roof.is_factory(word));
            }
        }
    }
    let defs: Vec<_> = data
        .models
        .values()
        .flatten()
        .filter(|d| d.roof_color())
        .collect();
    assert_eq!(defs.len(), 31);
    assert!(
        defs.iter()
            .all(|d| d.options.len() == 318 && !d.material() && !d.nullable)
    );
    assert_eq!((recipes, models.len(), factory.len()), (21, 14, 8));
    assert!(
        !definitions(game_hash("italirsx"))
            .iter()
            .any(Definition::roof_color)
    );
}
