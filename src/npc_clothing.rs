//! Character variations and matching component states from the local wardrobe index.
use super::{BTreeMap, BTreeSet, OnceLock, Owner, Piece};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Cast,
    People,
}

#[derive(Deserialize)]
pub(super) struct NpcOutfit {
    pub id: String,
    pub name: String,
    pub body: Owner,
    pub kind: Kind,
    pub outfit: usize,
    pub label: Option<String>,
    #[serde(default)]
    pub pick_only: bool,
    pieces: Vec<(u32, u32)>,
}

impl NpcOutfit {
    pub(super) fn pieces(&self) -> impl ExactSizeIterator<Item = Piece> + '_ {
        self.pieces
            .iter()
            .map(|&(garment, state)| Piece { garment, state })
    }

    // Rank the browser only. Staging a whole outfit must preserve its recorded order.
    pub(super) fn display_pieces(&self, query: &str) -> Vec<Piece> {
        let mut pieces: Vec<_> = self.pieces().collect();
        if !query.is_empty() {
            pieces.sort_by_cached_key(|p| {
                let mut text = format!("{:08x} {:08x}", p.garment, p.state);
                if p.garment == 0xc3eec7e4 { text.push_str(" black cross patches"); }
                if let Some(g) = details(self.body, p.garment) {
                    text.push_str(
                        &format!(" {} {}", g.name, g.category.as_deref().unwrap_or_default())
                            .to_lowercase(),
                    );
                }
                std::cmp::Reverse(
                    query
                        .split_whitespace()
                        .filter(|term| text.contains(term.strip_prefix("0x").unwrap_or(term)))
                        .count(),
                )
            });
        }
        pieces
    }

    pub(super) fn matches(&self, query: &str) -> bool {
        let name = self.name.to_lowercase();
        let terms = query.split_whitespace().filter(|&term| {
            !(name.contains(term)
                || self.id.contains(term)
                || self.id == "dook" && "duke".contains(term))
        });
        // A white sneaker next to a navy bomber does not make a white bomber.
        if terms.clone().next().is_none() {
            return true;
        }
        if let Some(label) = &self.label {
            let label = label.to_lowercase();
            if terms.clone().all(|term| label.contains(term)) {
                return true;
            }
        }
        self.pieces.iter().any(|(garment, state)| {
            let mut ids = format!("{garment:08x} {state:08x}");
            if *garment == 0xc3eec7e4 { ids.push_str(" black cross patches"); }
            let item = details(self.body, *garment).map(|g| {
                let category = g.category.as_deref().unwrap_or_default();
                let alias = if g.slot == Some(0x7b3af719) {
                    "pants bottoms"
                } else {
                    ""
                };
                format!("{} {category} {alias}", g.name).to_lowercase()
            });
            terms.clone().all(|term| {
                let term = term.strip_prefix("0x").unwrap_or(term);
                ids.contains(term) || item.as_ref().is_some_and(|text| text.contains(term))
            })
        })
    }
}

#[derive(Deserialize)]
struct Source {
    outfits: Vec<NpcOutfit>,
    garments: Vec<Garment>,
}

#[derive(Deserialize)]
pub(super) struct Garment {
    id: u32,
    body: Owner,
    pub name: String,
    pub slot: Option<u32>,
    pub category: Option<String>,
    #[serde(default)]
    pub swatches: Vec<[u8; 3]>,
}

struct Catalogue {
    outfits: Vec<NpcOutfit>,
    pieces: BTreeMap<(Owner, u32), BTreeSet<u32>>,
    kits: BTreeMap<Owner, BTreeSet<Vec<Piece>>>,
    appearances: BTreeSet<(Owner, Piece)>,
    garments: BTreeMap<(Owner, u32), Garment>,
}

pub(super) const KODAK_PENDANT: u32 = 0x958612ae;

pub(super) struct ArchiveItem {
    pub slot: Option<u32>,
    pub category: &'static str,
    pub name: &'static str,
    pub model: &'static str,
    pub states: BTreeSet<u32>,
    pub prints: &'static str,
    pub record: &'static str,
}

pub(super) fn archive() -> &'static BTreeMap<u32, ArchiveItem> {
    static INDEX: OnceLock<BTreeMap<u32, ArchiveItem>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut items = BTreeMap::new();
        for line in include_str!(concat!(env!("OUT_DIR"), "/local-wardrobe.tsv")).lines() {
            let fields: Vec<_> = line.splitn(8, '\t').collect();
            let &[id, slot, category, name, model, states, prints, record] = fields.as_slice()
                else { panic!("Invalid local wardrobe columns") };
            let number = |v:&str| u32::from_str_radix(v,16).expect("local wardrobe ID");
            let item = ArchiveItem {
                slot: Some(number(slot)).filter(|s| *s != 0), category, name, model,
                states: states.split(',').map(number).collect(), prints, record,
            };
            assert!(items.insert(number(id), item).is_none());
        }
        items
    })
}

pub(super) fn archived(piece: Piece) -> Option<&'static ArchiveItem> {
    archive().get(&piece.garment).filter(|row| row.states.contains(&piece.state))
}

// Exact overlaps with the game item index. This identifies browser rows for review.
pub(super) fn shared() -> &'static BTreeMap<u32,&'static str> {
    static SHARED: OnceLock<BTreeMap<u32,&'static str>> = OnceLock::new();
    SHARED.get_or_init(||include_str!("../assets/cast-shared.tsv").lines()
        .filter(|s|!s.starts_with('#'))
        .map(|s|{
            let (key,names)=s.split_once('\t').expect("shared item columns");
            (u32::from_str_radix(key,16).expect("shared item ID"),names)
        }).filter(|&(id, _)| super::clothing::catalogue().get(&id).is_some_and(|c| c.ordinary)).collect())
}

pub(super) fn player_item(owner: Owner, id: u32) -> bool {
    super::clothing::catalogue().get(&id).is_some_and(|entry| entry.player_route() && entry.fits(owner))
}

pub(super) fn reviewable_player_item(owner: Owner, id: u32) -> bool {
    super::clothing::catalogue().get(&id).is_some_and(|entry| entry.ordinary && entry.fits(owner))
}

// Different item hashes can share a garment model. Offer each exact fitted ID for review.
pub(super) fn player_versions(owner: Owner, id:u32) -> &'static [u32] {
    type Index = BTreeMap<(Owner,u32),Vec<u32>>;
    static VERSIONS:OnceLock<Index>=OnceLock::new();
    VERSIONS.get_or_init(||{
        let mut map=Index::new();
        for line in include_str!("../assets/cast-matches.tsv").lines().filter(|s| !s.starts_with('#')){
            let mut fields=line.split('\t');
            let parse=|s:&str|u32::from_str_radix(s,16).expect("bundled item ID");
            let source=parse(fields.next().unwrap());
            let model=fields.next().unwrap();
            let who=if model.contains("_mr1_"){Owner::Jason}else if model.contains("_fr1_"){Owner::Lucia}else{continue};
            let Some(slot) = inventory_slot(who, source) else { continue };
            let items=fields.next().unwrap().split(',').map(parse)
                .filter(|&i| i != source && reviewable_player_item(who, i) && super::clothing::catalogue()[&i].slot == slot)
                .collect::<Vec<_>>();
            if !items.is_empty(){map.insert((who,source),items);}
        }
        map
    }).get(&(owner,id)).map(Vec::as_slice).unwrap_or(&[])
}

#[cfg(test)]
#[test]
fn closet_version_matches_are_distinct_from_exact_items() {
    let mut has_player_versions = false;
    for owner in [Owner::Jason,Owner::Lucia] {
        for (id,_) in inventory_candidates(owner) {
            let choices=player_versions(owner,id);
            has_player_versions |= !choices.is_empty();
            for &v in choices {
                assert_ne!(v, id);
                assert!(reviewable_player_item(owner, v));
                assert_eq!(inventory_slot(owner,id),Some(super::clothing::catalogue()[&v].slot));
            }
        }
    }
    assert!(player_versions(Owner::Jason,KODAK_PENDANT).is_empty());
    assert!(reviewable_player_item(Owner::Jason, 0x7de11499));
    assert!(player_versions(Owner::Jason, 0xf3b237ff).contains(&0x95955ccb));
    assert!(player_versions(Owner::Lucia, 0xf3b237ff).is_empty());
    assert!(has_player_versions);
}

pub(super) struct Jewel {
    pub body: Owner,
    pub category: &'static str,
    pub model: &'static str,
    pub wearers: &'static str,
    pub piece: Piece,
    pub inferred: bool,
    pub terms: String,
    name: &'static str,
}

pub(super) fn jewelry() -> &'static [Jewel] {
    static ROWS: OnceLock<Vec<Jewel>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows = Vec::new();
        for line in include_str!("../assets/cast-accessories.tsv").lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let &[id, fit, category, name, model, states, wearers] = fields.as_slice() else {
                panic!("Bad jewelry row")
            };
            let garment = u32::from_str_radix(id, 16).unwrap();
            let body = match fit {
                "mr1" => Owner::Jason,
                "fr1" => Owner::Lucia,
                _ => panic!("Wrong fit"),
            };
            let inferred = states == "-";
            for token in states.split(',') {
                let state = if inferred {
                    0x44e21c90
                } else {
                    u32::from_str_radix(token, 16).unwrap()
                };
                let alias = if garment == KODAK_PENDANT {
                    "kodak black 1800 chain pendant"
                } else {
                    ""
                };
                let terms = format!("{id} {category} {name} {model} {wearers} {state:08x} {alias}")
                    .to_lowercase();
                rows.push(Jewel {
                    body,
                    category,
                    name,
                    model,
                    wearers,
                    piece: Piece { garment, state },
                    inferred,
                    terms,
                });
            }
        }
        rows.sort_by_key(|r| {
            (
                r.piece.garment != KODAK_PENDANT,
                r.inferred,
                r.category,
                r.name,
            )
        });
        rows
    })
}

fn catalogue() -> &'static Catalogue {
    static DATA: OnceLock<Catalogue> = OnceLock::new();
    DATA.get_or_init(|| {
        let Source {
            mut outfits,
            mut garments,
        } = serde_json::from_str(include_str!("../assets/cast-wardrobe.json"))
            .expect("bundled NPC clothing IDs");
        let street: Source = serde_json::from_str(include_str!("../assets/npc-streetwear.json"))
            .expect("bundled Dook and Boobie garments");
        outfits.extend(street.outfits);
        garments.extend(street.garments);
        let cast: Source = serde_json::from_str(include_str!("../assets/npc-cast-clothing.json"))
            .expect("bundled story cast clothing");
        outfits.extend(cast.outfits);
        garments.extend(cast.garments);
        let mut pieces = BTreeMap::<_, BTreeSet<_>>::new();
        let mut kits = BTreeMap::<_, BTreeSet<_>>::new();
        for outfit in &outfits {
            for piece in outfit.pieces() {
                pieces
                    .entry((outfit.body, piece.garment))
                    .or_default()
                    .insert(piece.state);
            }
            if !outfit.pick_only {
                kits.entry(outfit.body)
                    .or_default()
                    .insert(outfit.pieces().collect());
            }
        }
        let mut garments: BTreeMap<_, _> =
            garments.into_iter().map(|g| ((g.body, g.id), g)).collect();
        for &(body,id) in pieces.keys() {
            if let Some(row) = archive().get(&id) {
                garments.entry((body,id)).or_insert_with(|| Garment {
                    id, body, name: row.name.into(), slot: row.slot,
                    category: Some(row.category.into()), swatches: vec![],
                });
            }
        }
        let appearances = pieces.iter().flat_map(|(&(owner, garment), states)| {
            states.iter().map(move |&state| (owner, Piece { garment, state }))
        }).collect();
        for item in jewelry() {
            // Outfit mappings do not grant ownership. Inventory grants require a separate slot check.
            let id = item.piece.garment;
            let slot = jewelry_slot(item.category);
            for body in [Owner::Jason, Owner::Lucia] {
                pieces
                    .entry((body, id))
                    .or_default()
                    .insert(item.piece.state);
                garments.entry((body, id)).or_insert_with(|| Garment {
                    id,
                    body,
                    slot,
                    name: item.name.into(),
                    category: Some(item.category.into()),
                    swatches: vec![],
                });
            }
        }
        Catalogue {
            outfits,
            pieces,
            kits,
            appearances,
            garments,
        }
    })
}

pub(super) fn inventory_candidates(owner: Owner) -> impl Iterator<Item = (u32, &'static Garment)> {
    catalogue()
        .garments
        .iter()
        .filter_map(move |(&(body, id), entry)| {
            (body == owner && inventory_slot(owner, id).is_some()).then_some((id, entry))
        })
}

pub(super) fn inventory_review_candidates(owner: Owner) -> impl Iterator<Item = (u32, &'static Garment)> {
    catalogue().garments.iter().filter_map(move |(&(body, id), entry)| {
        (body == owner && (inventory_slot(owner, id).is_some() || reviewable_player_item(owner, id)))
            .then_some((id, entry))
    })
}

fn jewelry_slot(category: &str) -> Option<u32> {
    match category {
        "Necklaces" => Some(0xa94cdcc3),
        "Rings" => Some(0x259c49af),
        "Watches" => Some(0x01add2ee),
        "Bracelets" => Some(0x0c065c44),
        "Piercings" => Some(0x5f8d7725),
        _ => None,
    }
}

// Backfill missing inventory slot metadata on a machine without the private
// wardrobe index. These pairs cannot supply a wear state or a render record.
fn portable_slots() -> &'static BTreeMap<u32, u32> {
    static SLOTS: OnceLock<BTreeMap<u32, u32>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let mut result = BTreeMap::new();
        for row in include_str!("../assets/cast-slots.tsv").lines() {
            let (item, slot) = row.split_once('\t').expect("cast slot pair");
            let id = u32::from_str_radix(item, 16).expect("cast item");
            let value = u32::from_str_radix(slot, 16).expect("cast slot");
            assert_ne!(value, 0);
            assert!(result.insert(id, value).is_none());
        }
        result
    })
}

#[test]
fn portable_slots_only_fill_missing_cast_metadata() {
    let slots = portable_slots();
    assert_eq!(slots.len(), 50);
    assert!(!slots.contains_key(&0));
    for (&id, &slot) in slots {
        assert!([Owner::Jason, Owner::Lucia].into_iter().any(|owner| {
            details(owner, id).is_some_and(|entry| entry.slot.is_none())
                && garment_states(owner, id).is_some_and(|states| !states.is_empty())
        }));
        if !archive().is_empty() {
            assert_eq!(archive().get(&id).and_then(|row| row.slot), Some(slot));
        }
    }
    assert_eq!(inventory_slot(Owner::Lucia, 0x25e54ed7), Some(0x025dd593));
    assert_eq!(inventory_slot(Owner::Jason, 0x25e54ed7), None);
}

pub(super) fn inventory_slot(owner: Owner, id: u32) -> Option<u32> {
    let states = garment_states(owner, id)?;
    if matches!(id, 0x39fc8baa | 0xe54125f5 | 0xd63d6549) || states.is_empty() {
        return None;
    }
    // Keep the original cast layer for outfits. Only infer a slot for inventory grants.
    let slot = details(owner, id)?.slot.or_else(|| archive().get(&id)?.slot)
        .or_else(|| portable_slots().get(&id).copied()).or_else(|| {
        jewelry()
            .iter()
            .find(|row| row.piece.garment == id)
            .and_then(|item| jewelry_slot(item.category))
    })?;
    if let Some(normal) = super::clothing::catalogue().get(&id) {
        // A catalogue identity supplies the fitted slot, with cast data independently
        // supplying the observed NPC state for an unclassified player entry.
        // Cast fit and player inventory fit are separate. A cast record must
        // have its own state for this body and agree on the fitted slot.
        let cast_fit = normal.unclassified()
            && states.iter().any(|&state| observed_on(owner, Piece { garment: id, state }));
        // The NPC jewelry browser also has an explicit cross-fit option.
        let cross_jewel = normal.unclassified() && !normal.fits(owner)
            && jewelry().iter().any(|j| j.body != owner && j.piece.garment == id
                && states.contains(&j.piece.state) && jewelry_slot(j.category) == Some(slot));
        let player_fit = normal.fits(owner) && !normal.unclassified();
        if !normal.ordinary || normal.source_protected || normal.slot != slot
            || !(player_fit || cast_fit || cross_jewel)
        {
            return None;
        }
    }
    if slot == 0 {
        return None;
    }
    Some(slot)
}

pub(super) fn outfits() -> &'static [NpcOutfit] {
    &catalogue().outfits
}

pub(super) fn details(owner: Owner, garment: u32) -> Option<&'static Garment> {
    catalogue().garments.get(&(owner, garment))
}

pub(super) fn garment_states(owner: Owner, garment: u32) -> Option<&'static BTreeSet<u32>> {
    catalogue().pieces.get(&(owner, garment))
}

pub(super) fn observed_on(owner: Owner, piece: Piece) -> bool {
    catalogue().appearances.contains(&(owner, piece))
}

pub(super) fn contains(owner: Owner, piece: Piece) -> bool {
    garment_states(owner, piece.garment).is_some_and(|states| states.contains(&piece.state))
}

pub(super) fn is_outfit(owner: Owner, pieces: &[Piece]) -> bool {
    catalogue()
        .kits
        .get(&owner)
        .is_some_and(|kits| kits.contains(pieces))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_catalogue_preserves_dook_alias_body_and_non_base_state() {
        assert_eq!(outfits().len(), 30518 + 277 + 17);
        assert!(
            outfits()
                .iter()
                .flat_map(NpcOutfit::pieces)
                .all(|piece| { !matches!(piece.garment, 0xdc8c5595 | 0x6fc9c623) })
        );
        let dook = outfits()
            .iter()
            .find(|outfit| outfit.id == "dook" && outfit.outfit == 3)
            .unwrap();
        assert!(dook.matches("duke"));
        assert!(dook.matches("duke pants"));
        assert!(dook.matches("duke 0x2413b688"));
        assert!(!dook.matches("duke nonsense"));
        let pieces: Vec<_> = dook.pieces().collect();
        assert_eq!(pieces.len(), 7);
        assert_eq!(
            pieces[0],
            Piece {
                garment: 0x2413b688,
                state: 0x1e2f0834
            }
        );
        assert!(contains(Owner::Jason, pieces[0]));
        assert!(!contains(Owner::Lucia, pieces[0]));
        assert!(!contains(
            Owner::Jason,
            Piece {
                state: 0,
                ..pieces[0]
            }
        ));
        assert!(is_outfit(Owner::Jason, &pieces));
        assert!(!is_outfit(Owner::Lucia, &pieces));
        assert_eq!(
            outfits()
                .iter()
                .filter(|outfit| outfit.id == "dook" && !outfit.pick_only)
                .count(),
            4
        );
        for garment in [0xc3eec7e4, 0x4928ba55, 0x5cab126b] {
            let jeans = details(Owner::Jason, garment).unwrap();
            assert!(jeans.name.contains("jeans"));
            assert_eq!(jeans.slot, Some(0x7b3af719));
            assert!(contains(
                Owner::Jason,
                Piece {
                    garment,
                    state: 0x44e21c90
                }
            ));
        }
    }

    #[test]
    fn cast_clothing_matches_owner_and_preserves_order() {
        let data: Source =
            serde_json::from_str(include_str!("../assets/npc-cast-clothing.json")).unwrap();
        assert_eq!(data.outfits.len(), 277);
        assert_eq!(data.garments.len(), 669);
        let mut keys = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        for kit in &data.outfits {
            assert!(keys.insert((&kit.id, kit.outfit)));
            assert!(kit.outfit > 1000 && kit.kind == Kind::Cast);
            let pieces: Vec<_> = kit.pieces().collect();
            assert!(!pieces.is_empty());
            if !kit.pick_only {
                assert!(is_outfit(kit.body, &pieces));
            }
            for piece in pieces {
                assert!(contains(kit.body, piece));
                assert!(details(kit.body, piece.garment).is_some());
                pairs.insert((kit.body, piece));
            }
        }
        let mut ids = BTreeSet::new();
        for garment in data.garments {
            assert!(ids.insert((garment.body, garment.id)));
            assert!(!garment.name.is_empty() && garment.category.is_some());
            assert!(garment_states(garment.body, garment.id).is_some());
            assert_eq!(
                details(garment.body, garment.id).unwrap().name,
                garment.name
            );
        }
        eprintln!("Cast clothing {} item states", pairs.len());
    }

    #[test]
    fn streetwear_references_are_wearable_and_searchable() {
        let street: Source =
            serde_json::from_str(include_str!("../assets/npc-streetwear.json")).unwrap();
        assert_eq!(street.garments.len(), 60);
        assert_eq!(
            street.garments.iter().filter(|g| g.slot.is_some()).count(),
            54
        );
        assert_eq!(
            street
                .garments
                .iter()
                .filter(|g| !g.swatches.is_empty())
                .count(),
            40
        );
        assert_eq!(street.outfits.iter().filter(|o| !o.pick_only).count(), 16);
        for garment in &street.garments {
            assert!(garment_states(Owner::Jason, garment.id).is_some());
            assert!(garment.category.is_some() && !garment.name.is_empty());
            assert_eq!(
                details(Owner::Jason, garment.id).unwrap().slot,
                garment.slot
            );
        }
        let mut kits = BTreeSet::new();
        for outfit in &street.outfits {
            let mut slots = BTreeSet::new();
            let pieces: Vec<_> = outfit.pieces().collect();
            assert_eq!(is_outfit(Owner::Jason, &pieces), !outfit.pick_only);
            assert!(kits.insert(pieces));
            for piece in outfit.pieces() {
                if let Some(slot) = details(Owner::Jason, piece.garment).unwrap().slot {
                    assert!(slots.insert(slot));
                }
            }
        }
        assert_eq!(
            outfits()
                .iter()
                .filter(|o| o.matches("boobie white bomber"))
                .count(),
            1
        );
        let bomber = outfits()
            .iter()
            .find(|o| o.matches("boobie white bomber"))
            .unwrap();
        assert_eq!(
            bomber.display_pieces("boobie white bomber")[0].garment,
            0xfe5c0d45
        );
        assert_eq!(bomber.pieces().next().unwrap().garment, 0x9604030d);
        assert!(outfits().iter().any(|o| o.matches("duke shoes")));
    }

    #[test]
    fn npc_bottoms_picker_lists_dook_jeans_and_boobie_pants_with_original_states() {
        for (id, count, state_example) in [("dook", 3, 0x4928ba55), ("boobie_ike", 10, 0xaddc063d)]
        {
            let picker = outfits()
                .iter()
                .find(|outfit| outfit.id == id && outfit.pick_only)
                .unwrap();
            let pieces: Vec<_> = picker.pieces().collect();
            assert_eq!(pieces.len(), count);
            assert!(pieces.contains(&Piece {
                garment: state_example,
                state: 0x44e21c90
            }));
            assert!(pieces.iter().all(|piece| {
                contains(Owner::Jason, *piece)
                    && details(Owner::Jason, piece.garment).unwrap().slot == Some(0x7b3af719)
            }));
            assert!(!is_outfit(Owner::Jason, &pieces));
        }
    }
}
