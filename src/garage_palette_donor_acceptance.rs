//! Private test module for garage_paint_library.rs.
use super::*;

#[path = "garage_palette_acceptance_cases.rs"]
mod cases;

fn read(save: &Save) -> Overview {
    let (inventory, parked) = garage(save).unwrap();
    Overview::read(save, &inventory, &parked).unwrap()
}

fn exact_sample(sample: Option<Sample>, case: &cases::Case, finish: bool) -> bool {
    let Some(sample) = sample else { return false };
    let wanted = if finish {
        case.words.iter().map(|row| row[2]).collect::<Vec<_>>()
    } else {
        case.words.iter().flat_map(|row| [row[0], row[1]]).collect::<Vec<_>>()
    };
    let mut ordered = vec![0; wanted.len()];
    for &word in sample.words() {
        let Some(role) = paint::body_site(word, finish) else { return false };
        if ordered[role] != 0 {
            return false;
        }
        ordered[role] = word;
    }
    ordered == wanted
}

fn eligible_recipient(case: &cases::Case) -> (Save, u64) {
    stock::model_appearance(case.model).iter().find_map(|&(_, _, words)| {
        let [color, finish] = samples(words);
        if !matches!(color, Some(Sample::Body(_))) || !matches!(finish, Some(Sample::Finish(_)))
            || exact_sample(color, case, false) && exact_sample(finish, case, true)
        {
            return None;
        }
        stock::native_appearance_sample(case.model, words)
    }).unwrap_or_else(|| panic!("No layered recipient for {}", case.name))
}

fn wanted(words: &[u32], case: &cases::Case, finish: bool) -> Vec<u32> {
    words.iter().map(|&word| {
        paint::body_site(word, finish).map_or(word, |role| {
            if finish { case.words[role][2] } else { case.words[role / 2][role % 2] }
        })
    }).collect()
}

#[test]
fn exact_factory_donor_compositions_use_existing_colors_and_finish_actions() {
    assert_eq!(cases::CASES.len(), 29);
    let mut pairs = 0;
    let mut palette_only_or_finer = 0;
    for case in cases::CASES {
        let color = FACTORY.iter().find(|row| exact_sample(row.paint[0], case, false));
        let finish = FACTORY.iter().find(|row| exact_sample(row.paint[1], case, true));
        assert_eq!(color.is_some() && finish.is_some(), case.whole_donors, "{}", case.name);
        let (Some(color), Some(finish)) = (color, finish) else {
            palette_only_or_finer += 1;
            continue;
        };
        pairs += 1;
        let (mut save, guid) = eligible_recipient(case);
        let original = save.clone();
        let mut writes = 0;
        for (mode, donor, is_finish) in [(Mode::Colors, color, false), (Mode::Finish, finish, true)] {
            let before = read(&save);
            let car = before.car(guid).unwrap();
            let plan = mode.sample(samples(&car.words), donor.paint).unwrap();
            let expected = wanted(&car.words, case, is_finish);
            if plan == [None; 3] {
                assert_eq!(expected, car.words, "{}", case.name);
                continue;
            }
            let bytes = save.bytes();
            assert!(apply(&mut save, car, plan, false).is_err());
            assert!(save.bytes() == bytes);
            apply(&mut save, car, plan, true)
                .unwrap_or_else(|e| panic!("{} {mode:?}: {e}", case.name));
            writes += 1;
            save = Save::load(&save.bytes()).unwrap();
            let after = read(&save);
            let changed = after.car(guid).unwrap();
            assert_eq!(changed.words, expected, "{} {mode:?}", case.name);
            assert_eq!(changed.model, Some(case.model));
            assert_eq!((changed.key, changed.serial), (car.key, car.serial));
            assert!(changed.items == car.items && changed.appearance == car.appearance);
        }
        assert!(writes > 0);
        let final_state = read(&save);
        let [paint, finish] = samples(&final_state.car(guid).unwrap().words);
        assert!(exact_sample(paint, case, false) && exact_sample(finish, case, true));
        assert_eq!(save.section_bytes(INV), original.section_bytes(INV));
    }
    assert_eq!((pairs, palette_only_or_finer), (24, 5));
}
