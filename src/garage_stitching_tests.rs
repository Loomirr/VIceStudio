use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn stitch_catalogue() {
    let data = catalogue();
    let kind = data
        .slots
        .iter()
        .position(|(slot, _)| slot == SLOT)
        .unwrap();
    let mut unresolved = Vec::new();
    let mut items = HashSet::new();
    for (&id, &k) in &data.loose {
        if k != kind {
            continue;
        }
        if let Some(t) = data.threads.get(&id) {
            assert_eq!(
                game_hash(&format!("cmn_respray_int_stitching_colour_{}", t.key)),
                id
            );
            assert_eq!(
                game_hash(&format!(
                    "vehiclemod_cmn_respray_int_stitching_colour_{}",
                    t.key
                )),
                data.items[&id]
            );
            assert!(items.insert(data.items[&id]));
        } else {
            unresolved.push(id);
        }
    }
    let mut defs = 0;
    let mut options = HashSet::new();
    for d in data.models.values().flatten().filter(|d| d.stitching()) {
        defs += 1;
        for &word in &d.options {
            assert!(tone(word).is_some());
            options.insert(word);
        }
    }
    assert!(unresolved.is_empty(), "{unresolved:x?}");
    assert_eq!(data.threads.len(), 319);
    let earthy = &data.threads[&0xff280c11];
    assert_eq!(earthy.key, "tanker_red_oxide");
    assert_eq!(earthy.label, "Earthy");
    assert_eq!(earthy.rgb, Some([0x72, 0x53, 0x3c]));
    assert_eq!(defs, 221);
    assert_eq!(options.len(), 172);
    let mut present = 0;
    let mut conflict = 0;
    for (_, _, words) in stock::legacy_appearance_sources() {
        let n = words
            .iter()
            .filter(|w| data.threads.contains_key(w))
            .count();
        present += usize::from(n != 0);
        conflict += usize::from(n > 1);
    }
    assert_eq!((present, conflict), (431, 1));
    println!(
        "Stitch factory {present} records, {conflict} ambiguous, {defs} model lists and {} colors",
        items.len()
    );
}
