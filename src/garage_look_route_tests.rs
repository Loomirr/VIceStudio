//! Private write/reopen controls for the partial paint branch.
use super::*;

fn original_model(model: u32) -> (Save, u64) {
    let (_, save, guid) = stock::glass_examples(|owner, _| owner == model).next().unwrap();
    (save, guid)
}

fn selected_sample(item: u32, field: usize, role: usize) -> u32 {
    shop_sample(item, field).unwrap().0.words().iter().copied()
        .find(|&word| paint::body_site(word, field == 2) == Some(role)).unwrap()
}

fn color_result(words: &[u32], item: u32) -> Vec<u32> {
    let roles: Vec<_> = words.iter().filter_map(|&word| paint::body_site(word, false)).collect();
    assert_eq!(roles.len(), 2);
    assert!(roles.contains(&0) && roles.contains(&1));
    words.iter().map(|&word| paint::body_site(word, false)
        .map_or(word, |role| selected_sample(item, 1, role))).collect()
}

fn different_color(words: &[u32]) -> u32 {
    PRESETS.into_iter().map(|(_, look)| look.0[0])
        .find(|&item| color_result(words, item) != words).unwrap()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn partial_factory_color_changes_only_the_two_recorded_roles() {
    for name in ["transgressor", "apc"] {
        let (mut save, guid) = original_model(game_hash(name));
        let before = snapshot(&save).unwrap();
        let car = before.car(guid).unwrap();
        assert!(group(&car.words, 1).is_err(), "{name}");
        let color = different_color(&car.words);
        let finish = if name == "apc" { PRESETS[0].1.0[1] } else { 0 };
        let look = Look([color, finish, 0]);
        let mut expected = color_result(&car.words, color);
        if finish != 0 {
            let original_finish = car.words.iter().enumerate()
                .filter_map(|(index, &word)| paint::body_site(word, true).map(|role| (index, role)))
                .collect::<Vec<_>>();
            let &[(index, role)] = original_finish.as_slice() else { panic!("APC finish layout") };
            assert_eq!(role, 0);
            expected[index] = selected_sample(finish, 2, role);
        }
        let inventory = save.section_bytes(INV).unwrap().to_vec();
        let plan = Reconstruction::propose(car, look).unwrap();
        assert!(plan.partial());
        assert_eq!(plan.added.len(), 0);
        assert!(plan.linked_paint(car).is_none());
        assert_eq!(plan.change.words, expected);
        assert!(plan.change.items == car.appearance);
        plan.apply(&mut save, car, look).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        let after = snapshot(&reopened).unwrap();
        let updated = after.car(guid).unwrap();
        assert_eq!(updated.words, expected);
        assert!(updated.appearance == car.appearance);
        assert!(updated.items == car.items);
        assert_eq!(reopened.section_bytes(INV).unwrap(), inventory.as_slice());
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn sequential_transgressor_color_retains_the_exact_purchased_finish() {
    let (mut save, guid) = original_model(game_hash("transgressor"));
    let before = snapshot(&save).unwrap();
    let car = before.car(guid).unwrap();
    assert!(group(&car.words, 1).is_err() && group(&car.words, 2).is_ok());
    let finish = PRESETS[0].1.0[1];
    commit(&mut save, car, Look([0, finish, 0])).unwrap();
    let mut mid_save = Save::load(&save.bytes()).unwrap();
    let mid = snapshot(&mid_save).unwrap();
    let prior = mid.car(guid).unwrap();
    let link = prior.items.iter().find(|(_, row)| row.item == finish).unwrap();
    assert_eq!(prior.appearance[shop::FINISH], [finish]);
    let preserved = Sample::read(&prior.words, 2).unwrap();
    let color = different_color(&prior.words);
    let look = Look([color, 0, 0]);
    let expected = color_result(&prior.words, color);
    let proposal = Reconstruction::propose(prior, look).unwrap();
    assert!(proposal.partial());
    assert!(proposal.linked_paint(prior).is_none());
    assert_eq!(proposal.change.words, expected);
    let inventory = mid_save.section_bytes(INV).unwrap().to_vec();
    proposal.apply(&mut mid_save, prior, look).unwrap();
    let reopened = Save::load(&mid_save.bytes()).unwrap();
    let after = snapshot(&reopened).unwrap();
    let updated = after.car(guid).unwrap();
    assert_eq!(updated.words, expected);
    assert_eq!(Sample::read(&updated.words, 2), Some(preserved));
    assert!(updated.appearance == prior.appearance);
    assert!(updated.items.get(link.0) == Some(link.1));
    assert_eq!(reopened.section_bytes(INV).unwrap(), inventory.as_slice());
    let bytes = mid_save.bytes();
    assert!(proposal.apply(&mut mid_save, prior, look).is_err());
    assert!(mid_save.bytes() == bytes);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn classify_the_same_25_historical_look_inputs_against_native_repair() {
    // Exact titles emitted by the original 25-layout writer sweep in fit230.
    // Used to scope the comparison, never as a source of native permission.
    const ORIGINAL: [&str; 25] = [
        "Acid Youga", "Apocalypse Stallion", "Big Cat Furia", "Chrome Street Blazer",
        "Class Act Comet", "Copperheads Gauntlet", "DriveShaft Youga", "Elven Queen Youga",
        "Emerald Zombie Bobber", "Final Chapter Avarus", "Glamor Caddy", "Hellraiser Avarus",
        "Love Fist Youga", "Malibu Zombie Bobber", "Murica Dominator", "Old Glory Caracara",
        "Party Girl Penumbra", "Red Queen Dubsta", "Sandblasted Cliffhanger",
        "Speedy Boomazoom (mission version, config 0)", "Tropic Dawn Youga", "'72 Cliffhanger",
        "'79 Youga XL", "Carbon RS", "Dominator ASP",
    ];
    let old: Vec<_> = stock::legacy_appearance_sources()
        .filter(|(_, title, _)| ORIGINAL.contains(title)).collect();
    assert_eq!(old.len(), ORIGINAL.len());
    let mut complete = Vec::new();
    let mut blocked = Vec::new();
    for (title, mut save, guid) in stock::glass_examples(|model, words| {
        old.iter().any(|&(id, _, packed)| id == model && packed == words)
    }) {
        assert!(ORIGINAL.contains(&title));
        let before = snapshot(&save).unwrap();
        let car = before.car(guid).unwrap();
        assert!(group(&car.words, 1).is_err(), "{title}");
        let look = Look([PRESETS[0].1.0[0], PRESETS[0].1.0[1], 0]);
        assert!(preview(car, look).is_err(), "{title}");
        let native = paint::fill::look_bases(car.model.unwrap(), &car.words, true, true)
            .next().is_some();
        let plan = match Reconstruction::propose(car, look) {
            Ok(plan) => {
                assert!(native && !plan.partial(), "{title}");
                plan
            }
            Err(reason) => {
                let bytes = save.bytes();
                assert!(commit(&mut save, car, look).is_err());
                assert!(save.bytes() == bytes);
                blocked.push((title, native, reason));
                continue;
            }
        };
        use sha2::{Digest, Sha256};
        let layouts = Reconstruction::layouts(car,look).unwrap();
        assert_eq!(layouts[0].1,plan);
        for (label, option) in layouts.iter().skip(1) {
            let mut copy = save.clone();
            option.apply(&mut copy,car,look).unwrap();
            let reopened = Save::load(&copy.bytes()).unwrap();
            assert_eq!(snapshot(&reopened).unwrap().car(guid).unwrap().words, option.change.words);
            println!("ALT {:x} {title}|{label}",Sha256::digest(copy.bytes()));
        }
        let start = Sha256::digest(save.bytes());
        plan.apply(&mut save, car, look).unwrap_or_else(|e| panic!("{title}: {e}"));
        let after = snapshot(&save).unwrap();
        println!("DETAIL {}|{:?}|{:?}",title,plan.added,after.car(guid).unwrap().words);
        let end = Sha256::digest(save.bytes());
        println!("PAINT {start:x} {end:x} {title}");
        let reopened = Save::load(&save.bytes()).unwrap();
        let result = snapshot(&reopened).unwrap();
        let got = result.car(guid).unwrap();
        for (i, id) in look.0.into_iter().enumerate().take(2) {
            assert_eq!(got.appearance[KEYS[i]], [id], "{title}");
            let actual = Sample::read(&got.words, i + 1).unwrap();
            let expected = shop_sample(id, i + 1).unwrap().0;
            assert_eq!(
                actual.words().iter().copied().collect::<BTreeSet<_>>(),
                expected.words().iter().copied().collect::<BTreeSet<_>>(),
                "{title}",
            );
        }
        let untouched = |words: &[u32]| words.iter().copied().filter(|&word| {
            paint::body_site(word, false).is_none() && paint::body_site(word, true).is_none()
                && !shop::mounted_product(word)
                    .is_some_and(|item| item.slot == shop::BODY || item.slot == shop::FINISH)
        }).collect::<Vec<_>>();
        assert_eq!(untouched(&car.words), untouched(&got.words), "{title}");
        complete.push(title);
    }
    assert_eq!(complete.len() + blocked.len(), ORIGINAL.len());
    assert_eq!(complete.len(), 25, "{blocked:?}");
    println!("Historical look inputs, native exact writes {complete:?}, scoped refusals {blocked:?}");
}
