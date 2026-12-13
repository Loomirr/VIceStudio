//! Cached story checklist percentages.
use crate::{
    save::game_hash,
    stats::{Scalar, Table},
};
use std::collections::BTreeMap;

const PROGRESS: &str = "totalprogressmade";

// Cached checklist lines and weights in game order. Order matters for float32 summation.
const CHECKLIST: [(&str, u32, u8); 35] = [
    ("story", 0, 50),
    ("optionaltasks", 0, 6),
    ("allgangs", 0, 3),
    ("bankrobbery", 0, 2),
    ("paydayloanrobbery", 0, 2),
    ("smashngrabsrobbery", 0, 2),
    ("holdupsrobbery", 0, 2),
    ("solddrugs", 0, 2),
    ("soldjewelry", 0, 2),
    ("soldcash", 0, 2),
    ("bankvaultrobbed", 0, 2),
    ("soldvehicles", 0, 2),
    ("soldkentontreasures", 0, 1),
    ("soldsportscards", 0, 1),
    ("wainklocations", 0, 1),
    ("", 0x3c1ff692, 1),
    ("booksandmagazines", 0, 1),
    ("uniquemeditations", 0, 1),
    ("", 0x66d7b9dd, 1),
    ("", 0x69ed6abb, 1),
    ("styles", 0, 1),
    ("uniqueraceswon", 0, 1),
    ("racechallenges", 0, 1),
    ("shootingrangegoldmedals", 0, 1),
    ("arcadegameany", 0, 1),
    ("pool", 0, 1),
    ("golfcoursescompleted", 0, 1),
    ("basketballhoopalllocations", 0, 1),
    ("droneracesroutescompleted", 0, 1),
    ("totalstunts", 0, 1),
    ("challengescompleted", 0, 1),
    ("", 0xa49f352b, 1),
    ("vehiclesdiscovered", 0, 1),
    ("weaponsdiscovered", 0, 1),
    ("animalsdiscovered", 0, 1),
];

pub(crate) fn queue_checklist_changes(
    stats: &Table,
    changes: &mut BTreeMap<usize, Scalar>,
    updated: &[(u32, f32)],
) -> Result<(), String> {
    for &(qual, percent) in updated {
        stats.queue_story(changes, PROGRESS, qual, Scalar::Float(percent.into()))?;
    }
    if stats.story_value(PROGRESS, 0)?.is_none() {
        return Ok(());
    }
    let mut overall = 0.0_f32;
    for (name, raw, weight) in CHECKLIST {
        let qual = if name.is_empty() {
            raw
        } else {
            game_hash(name)
        };
        let percent = if let Some(&(_, percent)) = updated.iter().find(|(key, _)| *key == qual) {
            percent
        } else {
            match stats.story_value(PROGRESS, qual)? {
                Some(Scalar::Float(value)) if (0.0..=100.001).contains(&value) => value as f32,
                None => 0.0,
                _ => return Err("Unrecognized completion percentage.".into()),
            }
        };
        overall += (f32::from(weight) / 100.0) * percent;
    }
    stats.queue_story(changes, PROGRESS, 0, Scalar::Float(overall.into()))
}

#[cfg(test)]
#[test]
fn checklist_weights_total_one_hundred() {
    assert_eq!(
        CHECKLIST
            .iter()
            .map(|&(_, _, weight)| u32::from(weight))
            .sum::<u32>(),
        100
    );
}
