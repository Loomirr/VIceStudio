use super::*;

#[test]
fn glass_gap_catalog() {
    let mut layouts = 0;
    let mut planned = 0;
    for (model, name, words) in stock::glass_sources() {
        if !can_start(model, words) {
            continue;
        }
        layouts += 1;
        for id in (0..3).flat_map(film::films) {
            let fitted =
                film::preview_setup(words, model, &[], film::Choice::StartFilm(id)).unwrap();
            let saved = SavedGlass::parse(model, &fitted, &[id])
                .unwrap_or_else(|| panic!("Read {name} {id:08X}"));
            let planned_words = saved
                .replace(words, &[])
                .unwrap_or_else(|e| panic!("Plan {name} {id:08X} {e}"));
            assert_eq!(planned_words, fitted, "{name}");
            assert_eq!(before_addition(words, &fitted).as_deref(), Some(words));
            assert!(saved.replace(words, &[id]).is_err());
            if !has_singleton(words) && !words.iter().any(|w| RELATED.contains(w)) {
                let mut bad = words.to_vec();
                bad.push(0x2b1c3691);
                assert!(saved.replace(&bad, &[]).is_err());
            }
            planned += 1;
        }
    }
    assert_eq!(layouts, 253);
    assert_eq!(planned, 5060);
    eprintln!("Gap catalog {layouts} layouts {planned} film plans");
}
