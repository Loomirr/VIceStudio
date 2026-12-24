//! Private sequential paint acceptance after a related layout was used as evidence.
use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn sequential_paint_does_not_trade_an_unrelated_missing_word_for_the_related_extra() {
    let model = game_hash("mobilityscooter");
    let (title, mut clean, guid) = stock::glass_examples(|candidate, _| candidate == model)
        .find(|(name, _, _)| *name == "Speedy Boomazoom (mission version, config 0)")
        .expect("the established partial-body Speedy fixture");
    let before = snapshot(&clean).unwrap();
    let car = before.car(guid).unwrap();
    let finish = Look([0, PRESETS[0].1.0[1], 0]);
    if preview(car, finish).is_ok() {
        commit(&mut clean, car, finish).unwrap();
    } else {
        Reconstruction::propose(car, finish)
            .unwrap()
            .apply(&mut clean, car, finish)
            .unwrap();
    }
    let bought = snapshot(&clean).unwrap();
    let paid = bought.car(guid).unwrap();
    let color = Look([PRESETS[0].1.0[0], 0, 0]);
    let accepted = Reconstruction::propose(paid, color)
        .expect("the independently supported related configuration");
    assert_eq!(accepted.field, 1);
    assert!(!accepted.added.is_empty());

    // This typed receiving-model word is present in all fourteen native rows.
    // The foreign-only word sits after the anchor in the corroborating layout.
    let shared = 0x86e5_805c;
    let anchor = 0x58b5_54bc;
    let extra = 0x771e_6be8;
    assert!(accepted.change.words.contains(&shared));
    assert!(!paid.words.contains(&extra));
    let mut altered = paid.words.clone();
    altered.remove(altered.iter().position(|&word| word == shared).unwrap());
    let after_anchor = altered.iter().position(|&word| word == anchor).unwrap() + 1;
    altered.insert(after_anchor, extra);
    assert_eq!(altered.len(), paid.words.len());

    let mut changed = clean.clone();
    let (_, parked) = garage(&changed).unwrap();
    let mut record = paid.appearance_record(&parked).unwrap().clone();
    record.set_words(&altered).unwrap();
    record.write(&mut changed).unwrap();
    let altered_state = snapshot(&changed).unwrap();
    let altered_car = altered_state.car(guid).unwrap();
    assert_eq!(altered_car.words, altered);
    assert_eq!(altered_car.appearance, paid.appearance);
    assert!(altered_car.items == paid.items);
    assert_eq!(Sample::read(&altered, 2), Sample::read(&paid.words, 2));
    assert!(
        Reconstruction::propose(altered_car, color).is_err(),
        "{title} accepted the wrong omitted body word"
    );
}
