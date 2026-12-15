use super::{KitInfo, Save, kits};
use crate::{armory, save::game_hash};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Body {
    #[default]
    Lucia,
    Jason,
}

impl Body {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lucia => "Lucia",
            Self::Jason => "Jason",
        }
    }
    pub fn player(self) -> u32 {
        match self {
            Self::Lucia => 0xd058819f,
            Self::Jason => 0x072b3ff4,
        }
    }
    fn inventory(self) -> u32 {
        match self {
            Self::Lucia => 0xc0000002,
            Self::Jason => 0xc0000003,
        }
    }
}

#[derive(Clone)]
pub(super) struct Choice {
    pub style: bool,
    pub name: String,
    pub source: &'static str,
    pub owned: bool,
}

pub(super) type Choices = BTreeMap<u32, Choice>;
pub(super) const EXTRA_DYE: &str = "Scalp dye family · character fit unverified";

// All nine independently identified salon/story colours resolve to this same
// Jenkins intermediate state immediately before the shade suffix. The game's
// beard and brow kits reuse shade names under other states.
fn scalp_dye(suffix: &str) -> u32 {
    let mut h = 0xd1906234u32;
    for b in suffix.bytes() {
        h = h.wrapping_add(b as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

pub(super) fn scalp_dyes() -> impl Iterator<Item = (u32, &'static str, &'static str)> {
    include_str!("../assets/hair-dyes.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(4, '\t');
            let id = u32::from_str_radix(parts.next().unwrap(), 16).unwrap();
            assert_eq!(scalp_dye(parts.next().unwrap()), id);
            (id, parts.next().unwrap(), parts.next().unwrap())
        })
}

fn catalogue() -> &'static BTreeMap<Body, Choices> {
    static DATA: OnceLock<BTreeMap<Body, Choices>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data = BTreeMap::<Body, Choices>::new();
        for line in include_str!("../assets/hair-options.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
        {
            let fields: Vec<_> = line.split('\t').collect();
            let [owner, id, kind, source, name] = fields.as_slice() else {
                panic!("bundled hair options");
            };
            let body = match *owner {
                "L" => Body::Lucia,
                "J" => Body::Jason,
                _ => unreachable!(),
            };
            let id = u32::from_str_radix(id, 16).unwrap();
            assert!(
                data.entry(body)
                    .or_default()
                    .insert(
                        id,
                        Choice {
                            style: match *kind {
                                "style" => true,
                                "colour" => false,
                                _ => unreachable!(),
                            },
                            name: (*name).to_owned(),
                            source,
                            owned: false,
                        }
                    )
                    .is_none()
            );
        }
        for (id, customers, name) in scalp_dyes() {
            for (body, code) in [(Body::Lucia, 'L'), (Body::Jason, 'J')] {
                data.entry(body)
                    .or_default()
                    .entry(id)
                    .or_insert_with(|| Choice {
                        style: false,
                        name: kits().get(&id).map_or(name, |kit| kit.name).to_owned(),
                        owned: false,
                        source: if customers.contains(code) || super::barber::offers_dye(body, id) {
                            "Character’s salon menu"
                        } else {
                            EXTRA_DYE
                        },
                    });
            }
        }
        data
    })
}

fn unique<T>(mut rows: impl Iterator<Item = T>) -> Option<T> {
    let row = rows.next()?;
    rows.next().is_none().then_some(row)
}

// Provide additional choices only for a recognised kit that the selected character
// actually has in the scalp slot under their own wardrobe. Facial hair and chest
// hair can share dye names with scalp hair.
fn inventory(save: &Save, body: Body) -> Option<BTreeMap<u32, bool>> {
    let data = save.section_json(0xd3f59a5e).ok()?;
    let players = data
        .pointer("/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41")?
        .as_array()?;
    let inv = unique(players.iter().filter(|row| {
        row["$0x3e226822"].as_i64().is_some_and(|v| {
            (i32::MIN as i64..=u32::MAX as i64).contains(&v) && v as u32 == body.inventory()
        })
    }))?;
    let roots = armory::inventory_rows(inv, 4).ok()?;
    let character_slot = game_hash(match body {
        Body::Lucia => "slotid_character_0",
        Body::Jason => "slotid_character_1",
    });
    let root = unique(
        roots
            .iter()
            .filter(|r| r.item == game_hash("character") && r.slot == character_slot),
    )?;
    let rows = armory::inventory_rows(inv, 0).ok()?;
    let wardrobe = unique(rows.iter().filter(|r| {
        r.parent == root.guid
            && r.item == game_hash("wardrobe")
            && r.slot == game_hash("slotid_wardrobe")
    }))?;
    let mut result = BTreeMap::new();
    for r in rows
        .iter()
        .filter(|r| r.parent == wardrobe.guid && r.quantity == 1)
    {
        let style = match r.slot {
            0x68146fbf => true,
            0xc428c925 => false,
            _ => continue,
        };
        if kits().get(&r.item).is_some_and(|k| k.is_style == style) {
            if result
                .insert(r.item, style)
                .is_some_and(|previous| previous != style)
            {
                return None;
            }
        }
    }
    Some(result)
}

pub(super) fn available(save: &Save, body: Body) -> Choices {
    let mut options = catalogue()[&body].clone();
    for (id, style) in inventory(save, body).unwrap_or_default() {
        options
            .entry(id)
            .and_modify(|c| {
                if c.source == EXTRA_DYE {
                    c.source = "Scalp inventory";
                }
                c.owned = true;
            })
            .or_insert_with(|| Choice {
                name: kits()[&id].name.to_owned(),
                style,
                source: "Scalp inventory",
                owned: true,
            });
    }
    options
}

pub(super) fn sample_file(path: &std::path::Path, body: Body) -> Result<Choices, String> {
    let package = crate::package::Package::open(path)?;
    if package.slots.len() != 1 {
        return Err("Choose a single exported story slot as the barber reference.".into());
    }
    let save = Save::load(&package.read_slot(0)?)?;
    sample(&save, body)
}

pub(super) fn sample(save: &Save, body: Body) -> Result<Choices, String> {
    let inventory = inventory(save, body)
        .ok_or("The reference has no readable barber inventory for this character.")?;
    let choices: Choices = inventory
        .into_iter()
        .map(|(id, style)| {
            (
                id,
                Choice {
                    style,
                    name: kits()[&id].name.to_owned(),
                    source: "Same character’s reference save",
                    owned: false,
                },
            )
        })
        .collect();
    if choices.is_empty() {
        return Err("No identified scalp style or colour was found in this character’s reference inventory.".into());
    }
    Ok(choices)
}

pub(super) fn kind(body: Body, id: u32, choices: &Choices) -> Option<bool> {
    if let Some(info) = choices.get(&id) {
        return Some(info.style);
    }
    // The generic fringe and numbered model families are grounded in Lucia's records.
    // Jason carries beard/brow colors with the same labels as scalp colors.
    if body == Body::Lucia && !catalogue()[&Body::Jason].contains_key(&id) {
        return kits().get(&id).map(|k: &KitInfo| k.is_style);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_variants_are_recognized_without_becoming_shop_offers() {
        let choices = catalogue();
        let mut inferred = 0;
        for (&id, kit) in kits() {
            if !kit.inferred { continue; }
            inferred += 1;
            assert!(kit.is_style);
            assert!(!choices.values().any(|offers| offers.contains_key(&id)));
            assert!(!super::super::face_kits::is_beard(id));
            assert!(!super::super::face_kits::is_scalp_colour(id));
            assert_eq!(kind(Body::Lucia, id, &choices[&Body::Lucia]), Some(true));
            assert_eq!(kind(Body::Jason, id, &choices[&Body::Jason]), None);
        }
        assert!(inferred > 0);
    }

    #[test]
    fn scalp_family_reconstructs_independent_save_ids_and_excludes_other_identical_shade_labels() {
        for (suffix, id) in [
            ("brown_dark_000", 0xca00e972),
            ("brown_dark_001", 0xafa8b4c2),
            ("brown_light_000", 0xfc48b3fd),
            ("brown_copper_000", 0x02851771),
            ("lilac_000", 0x0e566bda),
            ("brown_copper_001", 0x1121b4aa),
            ("blonde_light_000", 0x18661102),
            ("blonde_balayage_001", 0x42a9a6b5),
            ("platinum_000", 0x6b5d21de),
        ] {
            assert_eq!(scalp_dye(suffix), id);
            assert!(!catalogue()[&Body::Jason][&id].style);
        }
        // The game assigns these same English/internal shade labels to other
        // kinds of cosmetic. None has this exact scalp suffix's game ID.
        for id in [
            0x12c06287, 0x2eeff794, 0x34bb1681, 0x53b24afb, 0x55fdba35, 0x5cff75e2, 0xa4c84474,
            0xbf0caf79, 0xd54953b2, 0xd6eead55, 0xe26a4393, 0xe36e2bb1,
        ] {
            for who in [Body::Jason, Body::Lucia] {
                assert!(!catalogue()[&who].contains_key(&id));
            }
        }
        let dyes = include_str!("../assets/hair-dyes.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .count();
        assert_eq!(dyes, 110);
        let mut seen = std::collections::BTreeSet::new();
        for (id, _, label) in scalp_dyes() {
            assert!(seen.insert(id));
            assert!(!label.is_empty());
            assert!(!kits()[&id].is_style);
            for who in [Body::Jason, Body::Lucia] {
                assert!(!catalogue()[&who][&id].style);
            }
        }
        let j = &catalogue()[&Body::Jason];
        assert_eq!(j[&0x09002d44].source, "Character’s salon menu");
        assert_eq!(j[&0x0892669c].source, EXTRA_DYE);
    }
}
