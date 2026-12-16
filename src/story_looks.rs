//! Registered story looks, independent of the optional costume browser.
use super::{Outfit, Owner, Piece, Preset};
use std::collections::BTreeSet;

fn id(field: &str) -> u32 {
    assert_eq!(field.len(), 8, "story wardrobe key");
    u32::from_str_radix(field, 16).expect("story wardrobe key")
}
fn parse(data: &'static str) -> Vec<Preset> {
    let mut keys = BTreeSet::new();
    data.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let [character, key, name, title, index, parts, needs]: [&str; 7] = line
                .split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .expect("story wardrobe columns");
            let owner = match character {
                "jason" if key.starts_with("j-look-") => Owner::Jason,
                "lucia" if key.starts_with("l-look-") => Owner::Lucia,
                _ => panic!("unexpected story wardrobe identity"),
            };
            assert!(
                keys.insert(key) && !name.trim().is_empty(),
                "invalid story identity"
            );
            let mut garments = BTreeSet::new();
            let pieces: Vec<_> = parts
                .split(',')
                .map(|pair| {
                    let (item, state) = pair.split_once(':').expect("story garment and state");
                    let garment = id(item);
                    assert!(
                        garment != 0 && garments.insert(garment),
                        "invalid story garment"
                    );
                    Piece {
                        garment,
                        state: id(state),
                    }
                })
                .collect();
            assert!(
                (1..=60).contains(&pieces.len()),
                "invalid story outfit size"
            );
            let required = if needs.is_empty() {
                Vec::new()
            } else {
                needs.split(',').map(id).collect()
            };
            assert!(
                required.iter().all(|g| garments.contains(g)),
                "required garment missing"
            );
            assert_eq!(index, "0", "unexpected story name index");
            Preset {
                id: key,
                owner,
                name: name.to_owned(),
                outfit: Outfit {
                    label: id(title),
                    flag: 0,
                    pieces,
                },
                required,
            }
        })
        .collect()
}

const STORY: &str = include_str!("../assets/outfit-story.tsv");
pub(super) fn records() -> Vec<Preset> {
    parse(STORY)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn story_records_round_trip_in_source_order() {
        use std::fmt::Write;
        let rows = records();
        assert_eq!(rows.len(), 487);
        let mut text = String::new();
        for row in rows {
            let kits = row
                .outfit
                .pieces
                .iter()
                .map(|p| format!("{:08x}:{:08x}", p.garment, p.state))
                .collect::<Vec<_>>()
                .join(",");
            let required = row
                .required
                .iter()
                .map(|g| format!("{g:08x}"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                text,
                "{}\t{}\t{}\t{:08x}\t{}\t{}\t{}",
                row.owner.name(),
                row.id,
                row.name,
                row.outfit.label,
                row.outfit.flag,
                kits,
                required
            )
            .unwrap();
        }
        assert_eq!(text, STORY);
    }
    #[test]
    fn story_loader_rejects_invalid_records() {
        for text in [
            "lucia\tj-look-a\tDemo\t00000001\t0\t00000002:00000003\t",
            "jason\tj-look-a\tDemo\t00000001\t1\t00000002:00000003\t",
            "jason\tj-look-a\tDemo\t00000001\t0\t00000002:00000003\t00000004",
            "jason\tj-look-a\tDemo\t00000001\t0\t00000002:00000003,00000002:00000003\t",
        ] {
            assert!(std::panic::catch_unwind(|| parse(text)).is_err());
        }
    }
}
