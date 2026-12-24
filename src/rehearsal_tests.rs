//! The in-game checklist, done together on copies of real slots.
use crate::{appearance, armory, character, contacts, garage, save::Save};
use std::collections::{BTreeMap, BTreeSet};

type Step = (&'static str, fn(&mut Save) -> Result<bool, String>);
const STEPS: [Step; 7] = [
    ("hair", |s| Ok(appearance::rehearse_hair(s, None)? && appearance::rehearse_hair(s, Some(0x2e1280d4))?)),
    ("repair", garage::rehearse_repair_elsewhere),
    ("contact", contacts::rehearse_contact),
    ("body", character::rehearse_body),
    ("gun", armory::rehearse_clean),
    ("engine", garage::rehearse_engine),
    ("turbo", garage::rehearse_turbo),
];

fn sections(save: &Save) -> BTreeMap<u32, Vec<u8>> {
    save.section_bodies().map(|(k, b)| (k, b.to_vec())).collect()
}
fn touched(from: &Save, to: &Save) -> BTreeSet<u32> {
    let (a, b) = (sections(from), sections(to));
    assert!(a.keys().eq(b.keys()));
    a.iter().filter(|(k, v)| b[k] != **v).map(|(k, _)| *k).collect()
}

#[test]
#[ignore = "local story slots"]
fn story_slots_take_the_whole_checklist_at_once() {
    let only = std::env::var("VICE_REHEARSE").unwrap_or_default();
    for (name, slot) in character::physique_story_slots().into_iter().filter(|(n, _)| n.contains(&only)) {
        let (cars, turbo) = garage::rehearse_counts(&slot);
        let worn = garage::rehearse_elsewhere(&slot).len();
        let (head, start) = appearance::rehearse_mandy(&slot);
        println!("{name}: lucia head {head:08x}, {cars} cars, {worn} need repair, {turbo} can take a turbo, {} contacts ready, {} worn guns",
            contacts::rehearse_ready(&slot), armory::rehearse_worn(&slot));
        // Each edit alone, to know which sections it owns.
        let mut owners: BTreeMap<u32, Vec<(&str, Vec<u8>)>> = BTreeMap::new();
        let mut done = vec![];
        for (step, edit) in STEPS {
            let mut one = start.clone();
            match edit(&mut one) {
                Ok(true) => {
                    let after = sections(&one);
                    for key in touched(&start, &one) {
                        owners.entry(key).or_default().push((step, after[&key].clone()));
                    }
                    done.push((step, edit));
                }
                Ok(false) => println!("  {step}: nothing to do in this slot"),
                Err(e) => panic!("{name} {step}: {e}"),
            }
        }
        // All of them, in both orders, reopened between edits.
        let run = |order: &[Step]| {
            let mut save = start.clone();
            for (step, edit) in order {
                assert!(edit(&mut save).unwrap_or_else(|e| panic!("{name} {step}: {e}")), "{name} {step}");
                save = Save::load(&save.bytes()).unwrap();
            }
            save
        };
        let all = run(&done);
        let back = run(&done.iter().rev().copied().collect::<Vec<_>>());
        for save in [&all, &back] {
            let now = sections(save);
            assert_eq!(touched(&start, save), owners.keys().copied().collect(), "{name}");
            for (key, by) in &owners {
                if let [(step, alone)] = by.as_slice() {
                    assert!(now[key] == *alone, "{name} {key:08x} differs from {step} alone");
                }
            }
        }
        for (key, a) in sections(&all) {
            let same = serde_json::from_slice::<serde_json::Value>(&a).ok() == serde_json::from_slice(&sections(&back)[&key]).ok();
            if !same {
                println!("  order changes section {key:08x}");
            }
        }
        // Every one-shot edit is finished: repeating it finds nothing left or the next item.
        let mut again = all.clone();
        assert!(!appearance::rehearse_hair(&mut again, Some(0x2e1280d4)).unwrap(), "{name} hair kept");
        assert!(!character::rehearse_body(&mut again).unwrap(), "{name} body kept");
        let ok = |s: &str| usize::from(done.iter().any(|d| d.0 == s));
        let (worn2, turbo2) = (garage::rehearse_elsewhere(&all).len(), garage::rehearse_counts(&all).1);
        assert_eq!((worn2, turbo2), (worn - ok("repair"), turbo - ok("turbo")), "{name}");
        assert_eq!(armory::rehearse_worn(&all), armory::rehearse_worn(&start) - ok("gun"));
        assert_eq!(contacts::rehearse_ready(&all), contacts::rehearse_ready(&start) - ok("contact"));
        println!("  together: {:?}, {} sections, {} -> {} bytes", done.iter().map(|d| d.0).collect::<Vec<_>>(), owners.len(), start.bytes().len(), all.bytes().len());
    }
}
