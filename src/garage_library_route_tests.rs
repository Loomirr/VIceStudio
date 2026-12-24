//! Private live writer coverage for the same donor on both RSX sources.
use super::*;

const MODES: [Mode; 5] = [Mode::Complete, Mode::Colors, Mode::Base, Mode::Highlights, Mode::Finish];

fn roles(words: &[u32], field: usize) -> Vec<u32> {
    let mut indexed: Vec<_> = words.iter().filter_map(|&word| {
        paint::body_site(word, field == 2).map(|role| (role, word))
    }).collect();
    indexed.sort_unstable();
    assert_eq!(indexed.len(), if field == 1 { 6 } else { 3 });
    assert!(indexed.iter().map(|&(role, _)| role).eq(0..indexed.len()));
    indexed.into_iter().map(|(_, word)| word).collect()
}

fn read(save: &Save) -> Overview {
    let (inventory, parked) = garage(save).unwrap();
    Overview::read(save, &inventory, &parked).unwrap()
}

fn expected(words: &[u32], donor: &[u32], mode: Mode) -> Vec<u32> {
    let color = roles(donor, 1);
    let finish = roles(donor, 2);
    words.iter().copied().map(|word| {
        if let Some(role) = paint::body_site(word, false) {
            let use_color = match mode {
                Mode::Complete | Mode::Colors => true,
                Mode::Base => role % 2 == 0,
                Mode::Highlights => role % 2 == 1,
                Mode::Finish => false,
            };
            if use_color { return color[role]; }
        }
        if matches!(mode, Mode::Complete | Mode::Finish)
            && let Some(role) = paint::body_site(word, true)
        {
            return finish[role];
        }
        word
    }).collect()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn same_old_paint_donor_writes_exact_roles_on_old_and_independent_rsx() {
    let model = game_hash("italirsx");
    let (_, legacy_save, legacy_guid) = stock::glass_examples(|m, words| m == model && words.len() == 181)
        .next().unwrap();
    let native = stock::standard_parts(model).unwrap();
    let (native_save, native_guid) = stock::native_appearance_sample(model, native).unwrap();
    let legacy = read(&legacy_save);
    let independent = read(&native_save);
    let previous = legacy.car(legacy_guid).unwrap();
    let current = independent.car(native_guid).unwrap();
    assert_ne!(previous.words, current.words);
    for field in [1, 2] {
        assert_eq!(roles(&previous.words, field), roles(&current.words, field));
    }

    let (_, _, donor) = stock::legacy_appearance_sources().find(|&(m, _, donor)| {
        if m == model || !samples(donor).into_iter().all(|part| {
            matches!(part, Some(Sample::Body(_) | Sample::Finish(_)))
        }) { return false; }
        MODES.into_iter().all(|mode| mode.sample(samples(&previous.words), samples(donor))
            .is_some_and(|plan| plan != [None; 3]))
    }).unwrap();
    let donor_paint = samples(donor);
    for mode in MODES {
        let mut results = Vec::new();
        for (save, car) in [(&legacy_save, previous), (&native_save, current)] {
            let plan = mode.sample(samples(&car.words), donor_paint).unwrap();
            let wanted = expected(&car.words, donor, mode);
            assert_ne!(wanted, car.words);
            let mut staged = save.clone();
            let bytes = staged.bytes();
            assert!(apply(&mut staged, car, plan, false).is_err());
            assert!(staged.bytes() == bytes);
            apply(&mut staged, car, plan, true).unwrap();
            let reopened = Save::load(&staged.bytes()).unwrap();
            let result = read(&reopened);
            let updated = result.car(car.guid).unwrap();
            assert_eq!(updated.words, wanted);
            assert_eq!(updated.model, Some(model));
            assert_eq!(updated.key, car.key);
            assert_eq!(updated.serial, car.serial);
            assert!(updated.items == car.items);
            assert!(updated.appearance == car.appearance);
            assert!(reopened.section_bytes(INV) == save.section_bytes(INV));
            results.push([roles(&updated.words, 1), roles(&updated.words, 2)]);
        }
        assert_eq!(results[0], results[1]);
    }
}

#[test]
fn native_factory_entries_match_their_real_sources_without_truncation() {
    let sources: Vec<_> = stock::glass_sources().collect();
    assert_eq!(FACTORY.len(), sources.len());
    let mut coverage = [0; 5];
    let model = game_hash("italirsx");
    let mut receiver = stock::standard_parts(model).unwrap().to_vec();
    receiver.reverse();
    for (entry, &(source_model, title, words)) in FACTORY.iter().zip(&sources) {
        assert_eq!((entry.model, entry.title.as_str(), entry.paint), (source_model, title, samples(words)));
        for (index, mode) in MODES.into_iter().enumerate() {
            coverage[index] += usize::from(mode.sample(samples(&receiver), entry.paint).is_some());
        }
    }
    assert!(coverage.into_iter().all(|count| count != 0));
    assert!(FACTORY.iter().any(|entry| entry.model == model && entry.standard));
    println!("Native source rows {}, paint mode coverage {coverage:?}", sources.len());
}
