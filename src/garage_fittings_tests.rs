use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn rolling_catalogue_and_seat_pairs() {
    let data = catalogue();
    let mut counts = [0; 4];
    let mut families = [0; 4];
    let mut incomplete = 0;
    for (m, _, words) in stock::legacy_appearance_sources() {
        let defs = definitions(m);
        let mut found = 0;
        for (i, d) in defs.iter().filter(|d| d.fitting()).enumerate() {
            found += 1;
            let parts: Vec<_> = words
                .iter()
                .copied()
                .filter(|&w| d.accepts_saved(w))
                .collect();
            assert!(parts.len() <= 1);
            families[i] = d.options.len();
            if let [part] = parts.as_slice() {
                counts[i] += 1;
                assert_eq!(game_hash(word_name(*part).unwrap()), *part);
                assert!(
                    defs.iter()
                        .filter(|other| other.accepts_saved(*part))
                        .count()
                        == 1
                );
                if fittings::conflict(d, Some(*part), words, false) {
                    assert_eq!(word_name(*part), Some("cmn_seat_lf_race_03"));
                    incomplete += 1;
                }
            }
        }
        assert_eq!(found, 4);
    }
    println!("Rolling factory {counts:?}, choices {families:?}, incomplete {incomplete}");
    assert_eq!(counts, [398, 496, 52, 46]);
    assert_eq!(families, [9, 41, 34, 19]);
    assert_eq!(incomplete, 1);
    assert_eq!(data.fitting_labels.len(), 103);
    for (model, _, words) in stock::glass_sources() {
        for def in definitions(model).iter().filter(|d| d.fitting()) {
            for &word in words.iter().filter(|w| def.options.contains(w)) {
                assert!(def.is_factory(word));
            }
        }
    }
    let seats = data
        .models
        .values()
        .next()
        .unwrap()
        .iter()
        .find(|d| d.suffix() == "seats")
        .unwrap();
    let left = game_hash("cmn_seat_lf_retro_02");
    let right = game_hash("cmn_seat_rf_retro_02");
    for words in [
        vec![left],
        vec![left, right, right],
        vec![left, game_hash("cmn_seat_rf_street_03")],
    ] {
        assert!(fittings::conflict(seats, Some(left), &words, true));
    }
    assert_eq!(shop_item(left), Some(0x8ccbed3f));
    assert_eq!(
        shop_item(game_hash("brakedisc_sport_002")),
        Some(0x4b8259f1)
    );
    assert_eq!(
        shop_item(game_hash("cmn_stwheel_street_09")),
        Some(0x9539d898)
    );
}
