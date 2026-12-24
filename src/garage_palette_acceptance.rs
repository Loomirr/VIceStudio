//! Private test module for garage_paint.rs. The historical list is comparison-only.
use super::*;

#[path = "garage_palette_acceptance_cases.rs"]
mod cases;

fn native_recipient(case: &cases::Case) -> (Save, u64) {
    stock::model_appearance(case.model).iter().find_map(|&(_, _, words)| {
        let coverage = Coverage::read(words, 0, false);
        if coverage.grouped || !coverage.sites.iter().all(|sites| sites.as_slice() == BODY) {
            return None;
        }
        let differs = (1..=3).any(|channel| {
            Field::ALL.into_iter().any(|field| {
                let (position, _) = mounted(words, channel, field).unwrap();
                words[position] != case.words[channel as usize - 1][field as usize]
            })
        });
        if !differs {
            return None;
        }
        stock::native_appearance_sample(case.model, words)
    }).unwrap_or_else(|| panic!("No native recipient for {}", case.name))
}

fn choose(case: &cases::Case, words: &[u32]) -> (Layers, Vec<u32>, usize) {
    let mut panel = Panel {
        derived: case.derived,
        ..Panel::default()
    };
    let mut expected = words.to_vec();
    let mut experimental = 0;
    for channel in 1..=3 {
        panel.target = channel as usize;
        let coverage = panel.coverage(words);
        assert!(!coverage.grouped);
        for field in Field::ALL {
            let i = field as usize;
            let old = mounted(words, channel, field).unwrap();
            let key = case.keys[channel as usize - 1][i];
            let raw = case.words[channel as usize - 1][i];
            assert_eq!(component_id(channel, field, key), Some(raw), "{}", case.name);
            let channels = &coverage.sites[i];
            assert_eq!(channels.as_slice(), &[channel]);
            let current = selected(words, channels, field).unwrap();
            let ordinary = options(&current, channels, field, false);
            let opt_in = options(&current, channels, field, true);
            if old.1.selection == key {
                assert_eq!(words[old.0], raw);
                continue;
            }
            assert!(opt_in.contains(key), "Unreachable {} Paint {channel} {key}", case.name);
            let recorded = evidence(channels, field, key) == Some(Evidence::Recorded);
            assert_eq!(ordinary.contains(key), recorded, "{}", case.name);
            assert!(recorded || panel.derived, "Missing derived opt-in for {}", case.name);
            experimental += usize::from(!recorded);
            panel.layers.0[channel as usize][i] = Some(key);
            expected[old.0] = raw;
        }
    }
    assert!(panel.layers.pending());
    assert!(panel.layers.0[0].iter().all(Option::is_none));
    assert_eq!(panel.layers.derived(), case.derived);
    (panel.layers, expected, experimental)
}

#[test]
fn typed_palettes_stage_in_packed_paint_and_round_trip_exactly() {
    assert_eq!(cases::CASES.len(), 29);
    let mut experimental_cases = 0;
    let mut experimental_sites = 0;
    for case in cases::CASES {
        let (mut save, guid) = native_recipient(case);
        let (_, parked) = garage(&save).unwrap();
        let target = parked.iter().find(|car| car.guid == guid).unwrap();
        assert_eq!(target.model, case.model);
        let original = save.clone();
        let words = target.record.words();
        let (layers, expected, experimental) = choose(case, &words);
        assert_ne!(words, expected);
        experimental_cases += usize::from(experimental != 0);
        experimental_sites += experimental;
        let operation = Operation::Layers(layers);
        assert!(super::super::apply(&mut save, target, Change::PackedPaint(operation))
            .unwrap_or_else(|error| panic!("{}: {error}", case.name)));
        let reopened = Save::load(&save.bytes()).unwrap();
        let (_, after) = garage(&reopened).unwrap();
        let edited = after.iter().find(|car| car.guid == guid).unwrap();
        assert_eq!(edited.record.words(), expected, "{}", case.name);
        for channel in 1..=3 {
            for field in Field::ALL {
                let (position, _) = mounted(&expected, channel, field).unwrap();
                assert_eq!(expected[position], case.words[channel as usize - 1][field as usize]);
            }
        }
        assert_eq!((edited.model, edited.key), (target.model, target.key));
        assert_eq!(edited.record.plate(), target.record.plate());
        assert_eq!(reopened.section_bytes(INV), original.section_bytes(INV));
        for unrelated in parked.iter().filter(|car| car.guid != guid) {
            let unchanged = after.iter().find(|car| car.guid == unrelated.guid).unwrap();
            assert_eq!(unchanged.record.raw, unrelated.record.raw);
        }
        for (id, bytes) in original.section_bodies().filter(|(id, _)| *id != VEH) {
            assert_eq!(reopened.section_bytes(id), Some(bytes));
        }
    }
    assert_eq!((experimental_cases, experimental_sites), (2, 6));
}

#[test]
fn packed_palette_rejects_missing_and_duplicated_destination_roles() {
    let case = cases::CASES.iter().find(|case| case.derived).unwrap();
    let (save, guid) = native_recipient(case);
    let (_, cars) = garage(&save).unwrap();
    let original = &cars.iter().find(|car| car.guid == guid).unwrap().record;
    let words = original.words();
    let (layers, _, _) = choose(case, &words);
    let edit = layers.edits().next().unwrap();
    let site = mounted(&words, edit.channels[0], edit.field).unwrap().0;
    let mut missing = words.clone();
    missing.remove(site);
    let mut duplicated = words.clone();
    duplicated.push(words[site]);
    for invalid in [missing, duplicated] {
        let mut record = original.clone();
        record.set_words(&invalid).unwrap();
        let before = record.raw.clone();
        assert!(Operation::Layers(layers).apply(&mut record).is_err());
        assert_eq!(record.raw, before);
    }
}
