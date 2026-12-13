//! NPC clothing IDs from the credited research sources in CREDITS.md.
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
                if let Some(g) = details(self.body, p.garment) {
                    text.push_str(&format!(" {} {}", g.name, g.category.as_deref().unwrap_or_default()).to_lowercase());
                }
                std::cmp::Reverse(query.split_whitespace()
                    .filter(|term| text.contains(term.strip_prefix("0x").unwrap_or(term)))
                    .count())
            });
        }
        pieces
    }

    pub(super) fn matches(&self, query: &str) -> bool {
        let name = self.name.to_lowercase();
        let terms = query.split_whitespace().filter(|&term| {
            !(name.contains(term) || self.id.contains(term)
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
            let ids = format!("{garment:08x} {state:08x}");
            let item = details(self.body, *garment).map(|g| {
                let category = g.category.as_deref().unwrap_or_default();
                let alias = if g.slot == Some(0x7b3af719) { "pants bottoms" } else { "" };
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
    garments: BTreeMap<(Owner, u32), Garment>,
}

fn catalogue() -> &'static Catalogue {
    static DATA: OnceLock<Catalogue> = OnceLock::new();
    DATA.get_or_init(|| {
        let Source { mut outfits, mut garments } =
            serde_json::from_str(include_str!("../assets/npc-garments.json"))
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
        Catalogue {
            outfits,
            pieces,
            kits,
            garments: garments.into_iter().map(|g| ((g.body, g.id), g)).collect(),
        }
    })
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
        assert_eq!(outfits().len(), 1594);
        assert!(outfits().iter().flat_map(NpcOutfit::pieces).all(|piece| {
            !matches!(piece.garment, 0xdc8c5595 | 0x6fc9c623)
        }));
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
        let data: Source = serde_json::from_str(include_str!("../assets/npc-cast-clothing.json")).unwrap();
        assert_eq!(data.outfits.len(), 277);
        assert_eq!(data.garments.len(), 669);
        let mut keys = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        for kit in &data.outfits {
            assert!(keys.insert((&kit.id,kit.outfit)));
            assert!(kit.outfit > 1000 && kit.kind == Kind::Cast);
            let pieces: Vec<_> = kit.pieces().collect();
            assert!(!pieces.is_empty());
            if !kit.pick_only { assert!(is_outfit(kit.body,&pieces)); }
            for piece in pieces {
                assert!(contains(kit.body,piece));
                assert!(details(kit.body,piece.garment).is_some());
                pairs.insert((kit.body,piece));
            }
        }
        let mut ids = BTreeSet::new();
        for garment in data.garments {
            assert!(ids.insert((garment.body, garment.id)));
            assert!(!garment.name.is_empty() && garment.category.is_some());
            assert!(garment_states(garment.body,garment.id).is_some());
            assert_eq!(details(garment.body,garment.id).unwrap().name, garment.name);
        }
        eprintln!("Cast clothing {} item states", pairs.len());
    }

    #[test]
    fn streetwear_references_are_wearable_and_searchable() {
        let street: Source = serde_json::from_str(include_str!("../assets/npc-streetwear.json")).unwrap();
        assert_eq!(street.garments.len(), 60);
        assert_eq!(street.garments.iter().filter(|g| g.slot.is_some()).count(), 54);
        assert_eq!(street.garments.iter().filter(|g| !g.swatches.is_empty()).count(), 40);
        assert_eq!(street.outfits.iter().filter(|o| !o.pick_only).count(), 16);
        for garment in &street.garments {
            assert!(garment_states(Owner::Jason, garment.id).is_some());
            assert!(garment.category.is_some() && !garment.name.is_empty());
            assert_eq!(details(Owner::Jason, garment.id).unwrap().slot, garment.slot);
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
        assert_eq!(outfits().iter().filter(|o| o.matches("boobie white bomber")).count(), 1);
        let bomber = outfits().iter().find(|o| o.matches("boobie white bomber")).unwrap();
        assert_eq!(bomber.display_pieces("boobie white bomber")[0].garment, 0xfe5c0d45);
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
