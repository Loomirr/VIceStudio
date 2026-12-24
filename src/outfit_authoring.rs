//! Compose one named outfit from the selected character's story inventory and known wearable states.
use super::*;

impl Wardrobe {
    pub(super) fn garment_slot(&self, garment: u32) -> Option<u32> {
        self.owned
            .get(&garment)
            .copied()
            .or_else(|| self.recovered.get(&garment).map(|e|e.slot))
            .or_else(|| clothing::catalogue().get(&garment).map(|entry| entry.slot))
            .or_else(|| npc_clothing::details(self.owner, garment).and_then(|entry| entry.slot))
            .or_else(|| npc_clothing::inventory_slot(self.owner, garment))
    }

    pub(super) fn current_template(&self, label: u32) -> Result<Outfit, String> {
        let record = &self
            .active_record
            .as_ref()
            .ok_or("This character has no recorded current look.")?
            .1;
        if !self.active_has_plain_kits || record.pieces.is_empty() {
            return Err("This current look has no standalone clothing-piece template.".into());
        }
        Ok(Outfit {
            pieces: record.pieces.clone(),
            label: if self.labels.contains(&label) {
                label
            } else {
                GENERIC
            },
            flag: 0,
        })
    }

    /// Preserve the order of other layers. Replacing an item at the same clothing slot keeps its position.
    pub(super) fn stage_piece(&self, outfit: &mut Outfit, id: u32) -> Result<Option<u32>, String> {
        let entry = clothing::catalogue().get(&id);
        let owned = self.owned.get(&id).copied();
        let slot = owned
            .or_else(|| self.recovered.get(&id).map(|e|e.slot))
            .or_else(|| {
                entry
                    .filter(|e| e.ordinary && e.fits(self.owner))
                    .map(|e| e.slot)
            })
            .ok_or("Choose an owned piece or a supported wardrobe garment.")?;
        if outfit.pieces.iter().any(|p| p.garment == id) {
            return Err("This garment is already in the outfit.".into());
        }
        let states = self
            .states
            .get(&id)
            .ok_or("This garment has no supported wearing state.")?;
        let mut conflicts = outfit
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| self.garment_slot(p.garment) == Some(slot));
        let conflict = conflicts.next();
        if conflicts.next().is_some() {
            return Err(
                "This outfit has multiple pieces on this layer. Choose the piece to remove first."
                    .into(),
            );
        }
        if let Some((index, piece)) = conflict {
            let prior = piece.garment;
            let state = states
                .get(&piece.state)
                .or_else(|| super::preferred_style(states))
                .ok_or("No known wearing state.")?;
            outfit.pieces[index] = Piece {
                garment: id,
                state: *state,
            };
            Ok(Some(prior))
        } else {
            if outfit.pieces.len() >= 60 {
                return Err("This outfit already has 60 pieces.".into());
            }
            outfit.pieces.push(Piece {
                garment: id,
                state: *super::preferred_style(states).ok_or("No known wearing state.")?,
            });
            Ok(None)
        }
    }

    pub(super) fn stage_npc_piece(
        &self,
        outfit: &mut Outfit,
        piece: Piece,
        replace: Option<u32>,
    ) -> Result<Option<u32>, String> {
        if !npc_clothing::contains(self.owner, piece) {
            return Err("This piece and wearing state have no NPC mapping for this body.".into());
        }
        let slot = self.garment_slot(piece.garment);
        let same_item = outfit
            .pieces
            .iter()
            .position(|p| p.garment == piece.garment);
        let replace_at = if let Some(garment) = replace {
            let index = outfit
                .pieces
                .iter()
                .position(|p| p.garment == garment)
                .ok_or("The replacement garment is no longer in this outfit.")?;
            if same_item.is_some_and(|existing| existing != index) {
                return Err("This garment is already in the outfit.".into());
            }
            Some(index)
        } else if same_item.is_some() {
            same_item
        } else if let Some(slot) = slot {
            let mut conflicts = outfit
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| self.garment_slot(p.garment) == Some(slot));
            let index = conflicts.next().map(|(index, _)| index);
            if conflicts.next().is_some() {
                return Err("Multiple pieces share this slot. Choose a garment to replace.".into());
            }
            index
        } else {
            None
        };
        if let Some(slot) = slot
            && outfit.pieces.iter().enumerate().any(|(index, p)| {
                Some(index) != replace_at && self.garment_slot(p.garment) == Some(slot)
            })
        {
            return Err("Choose the garment already using this clothing slot.".into());
        }
        if let Some(index) = replace_at {
            let previous = std::mem::replace(&mut outfit.pieces[index], piece);
            Ok(Some(previous.garment))
        } else {
            if outfit.pieces.len() >= 60 {
                return Err("This outfit already has 60 pieces.".into());
            }
            outfit.pieces.push(piece);
            Ok(None)
        }
    }

    /// Only the garments the user explicitly added from the catalogue can create inventory rows.
    /// Keep those grants and the chosen record together, including on failure after a valid grant.
    pub(super) fn apply_composition(
        save: &mut Save,
        owner: Owner,
        key: u32,
        expected: &Outfit,
        edit: &Outfit,
        grants: &BTreeSet<u32>,
    ) -> Result<(), String> {
        let before = Self::read(save, owner)?;
        if !before
            .slots
            .iter()
            .any(|s| s.key == key && &s.record == expected)
            || key == before.active
        {
            return Err("This outfit slot is worn or has changed. Reopen the slot.".into());
        }
        let required: Vec<_> = edit
            .pieces
            .iter()
            .map(|p| p.garment)
            .filter(|id| grants.contains(id) && !before.owned.contains_key(id))
            .collect();
        let mut next = save.clone();
        for id in &required {
            clothing::grant_reviewed(&mut next, owner, *id)?;
        }
        let working = if required.is_empty() {
            before
        } else {
            Self::read(&next, owner)?
        };
        working.apply(&mut next, key, expected, edit)?;
        let verified = Self::read(&next, owner)?;
        if !verified
            .slots
            .iter()
            .any(|s| s.key == key && &s.record == edit)
            || verified.active_record != working.active_record
            || !required.iter().all(|id| verified.owned.contains_key(id))
        {
            return Err("The wardrobe edit failed its read-back check.".into());
        }
        *save = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn npc_jeans_replace_bottoms_without_reordering_other_layers() {
        let existing_pants = 0x01234567;
        let mut view = Wardrobe {
            recovered: BTreeMap::new(),
            owner: Owner::Jason,
            player_index: 0,
            active: 0,
            active_record: None,
            active_has_plain_kits: true,
            labels: BTreeSet::from([GENERIC]),
            inventory_index: 0,
            rows: Vec::new(),
            slots: Vec::new(),
            hidden_occupied: false,
            owned: BTreeMap::from([(existing_pants, 0x7b3af719), (0x22222222, 0x85fc2386)]),
            states: BTreeMap::new(),
        };
        let shirt = Piece {
            garment: 0x11111111,
            state: 0,
        };
        let pants = Piece {
            garment: existing_pants,
            state: 1,
        };
        let shoes = Piece {
            garment: 0x22222222,
            state: 2,
        };
        let mut edit = Outfit {
            pieces: vec![shirt, pants, shoes],
            label: GENERIC,
            flag: 0,
        };
        let jeans = Piece {
            garment: 0x4928ba55,
            state: 0x44e21c90,
        };
        assert_eq!(
            view.stage_npc_piece(&mut edit, jeans, None),
            Ok(Some(existing_pants))
        );
        assert_eq!(edit.pieces, [shirt, jeans, shoes]);
        let sneakers = Piece {
            garment: 0x2413b688,
            state: 0x1e2f0834,
        };
        assert_eq!(
            view.stage_npc_piece(&mut edit, sneakers, None),
            Ok(Some(shoes.garment))
        );
        assert_eq!(edit.pieces, [shirt, jeans, sneakers]);
        let experimental = Piece {
            garment: 0x58d1428e,
            state: 0x6fa34840,
        };
        // The bundled piercing category resolves the slot even without private render rows.
        assert_eq!(view.garment_slot(experimental.garment), Some(0x5f8d7725));
        if npc_clothing::archive().is_empty() {
            assert!(npc_clothing::archived(experimental).is_none());
        }
        assert_eq!(
            view.stage_npc_piece(&mut edit, experimental, Some(sneakers.garment)),
            Ok(Some(sneakers.garment))
        );
        assert_eq!(edit.pieces, [shirt, jeans, experimental]);
        view.owner = Owner::Lucia;
        assert!(view.stage_npc_piece(&mut edit, jeans, None).is_err());
        assert_eq!(edit.pieces, [shirt, jeans, experimental]);
    }

    const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
    const EQUIPPED: &[u8] = include_bytes!("../fixtures/wardrobe-equipped-story.jsav");
    const ORIGINAL: u32 = 0xe251a9c6;
    const EMPTY: u32 = 0x563e915a;
    const NEW: u32 = 0x03ca8ee1;

    #[test]
    fn jewelry_persists_in_one_named_outfit_only() {
        let save = Save::load(STORY).unwrap();
        let jewels = npc_clothing::jewelry();
        assert_eq!(
            jewels
                .iter()
                .map(|r| r.piece.garment)
                .collect::<BTreeSet<_>>()
                .len(),
            1906
        );
        for owner in [Owner::Lucia, Owner::Jason] {
            let view = Wardrobe::read(&save, owner).unwrap();
            let target = view
                .slots
                .iter()
                .find(|s| s.key != view.active && s.record.empty())
                .unwrap();
            for row in jewels {
                let mut edit = Outfit::blank();
                view.stage_npc_piece(&mut edit, row.piece, None).unwrap();
                let mut copy = save.clone();
                Wardrobe::apply_composition(
                    &mut copy,
                    owner,
                    target.key,
                    &target.record,
                    &edit,
                    &BTreeSet::new(),
                )
                .unwrap();
                let reopened = Wardrobe::read(&Save::load(&copy.bytes()).unwrap(), owner).unwrap();
                assert_eq!(view.owned, reopened.owned);
                assert_eq!(view.active_record, reopened.active_record);
                for (a, b) in view.slots.iter().zip(&reopened.slots) {
                    assert_eq!(a.key, b.key);
                    assert_eq!(
                        &b.record,
                        if a.key == target.key {
                            &edit
                        } else {
                            &a.record
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn streetwear_individual_layers_round_trip() {
        let save = Save::load(STORY).unwrap();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        let target = view
            .slots
            .iter()
            .find(|s| s.key != view.active && s.record.empty())
            .unwrap();
        let mut checked = BTreeSet::new();
        for o in npc_clothing::outfits()
            .iter()
            .filter(|o| o.id == "dook" || o.id == "boobie_ike")
        {
            for piece in o.pieces() {
                if npc_clothing::details(Owner::Jason, piece.garment).is_none()
                    || !checked.insert(piece)
                {
                    continue;
                }
                let mut copy = save.clone();
                let mut edit = Outfit::blank();
                assert_eq!(view.stage_npc_piece(&mut edit, piece, None), Ok(None));
                Wardrobe::apply_composition(
                    &mut copy,
                    Owner::Jason,
                    target.key,
                    &target.record,
                    &edit,
                    &BTreeSet::new(),
                )
                .unwrap();
                let reopened =
                    Wardrobe::read(&Save::load(&copy.bytes()).unwrap(), Owner::Jason).unwrap();
                assert_eq!(
                    reopened
                        .slots
                        .iter()
                        .find(|s| s.key == target.key)
                        .unwrap()
                        .record,
                    edit
                );
                assert_eq!(reopened.owned, view.owned);
                assert_eq!(reopened.active_record, view.active_record);
            }
        }
        assert_eq!(
            checked
                .iter()
                .map(|p| p.garment)
                .collect::<BTreeSet<_>>()
                .len(),
            60 // The remaining archive ID is body hair, not clothing.
        );
        eprintln!("Streetwear individual states {}", checked.len());
    }

    #[test]
    fn cast_clothing_individual_layers_round_trip() {
        let save = Save::load(STORY).unwrap();
        for owner in [Owner::Lucia, Owner::Jason] {
            let view = Wardrobe::read(&save, owner).unwrap();
            let target = view
                .slots
                .iter()
                .filter(|s| s.key != view.active)
                .min_by_key(|s| !s.record.empty())
                .unwrap();
            let pieces: BTreeSet<_> = npc_clothing::outfits()
                .iter()
                .filter(|o| o.body == owner && o.outfit >= 1000)
                .flat_map(|o| o.pieces())
                .collect();
            assert!(!pieces.is_empty());
            for &piece in &pieces {
                let mut edit = Outfit::blank();
                assert_eq!(view.stage_npc_piece(&mut edit, piece, None), Ok(None));
                let mut copy = save.clone();
                Wardrobe::apply_composition(
                    &mut copy,
                    owner,
                    target.key,
                    &target.record,
                    &edit,
                    &BTreeSet::new(),
                )
                .unwrap();
                let reopened = Wardrobe::read(&Save::load(&copy.bytes()).unwrap(), owner).unwrap();
                assert_eq!(
                    reopened
                        .slots
                        .iter()
                        .find(|s| s.key == target.key)
                        .unwrap()
                        .record,
                    edit
                );
                assert_eq!(reopened.owned, view.owned);
                assert_eq!(reopened.active_record, view.active_record);
            }
            eprintln!("Cast clothing {owner:?} {} worn states", pieces.len());
        }
    }

    #[test]
    fn compose_named_outfit_in_empty_and_occupied_slots_matches_expected_bytes() {
        // Expected byte sequences are serialized by the Python fixture oracle.
        for (key, digest) in [
            (
                EMPTY,
                "1c2f9fed19eb3832c173565f89ce0ca48bcb1e4f173a7f37cfcd23a5c103baf6",
            ),
            (
                ORIGINAL,
                "16879ecd295a8878f406f5057537f19ab3a915207cce7d947a8123e43a79f6c6",
            ),
        ] {
            let mut save = Save::load(STORY).unwrap();
            let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
            let mut edit = view
                .slots
                .iter()
                .find(|s| s.key == ORIGINAL)
                .unwrap()
                .record
                .clone();
            assert!(!view.owned.contains_key(&NEW));
            assert_eq!(view.stage_piece(&mut edit, NEW).unwrap(), Some(0x49b92d9f));
            edit.label = 0xc0d82033; // Dirt Bike, a verified in-game label unrelated to this custom combination.
            let expected = &view.slots.iter().find(|s| s.key == key).unwrap().record;
            Wardrobe::apply_composition(
                &mut save,
                Owner::Lucia,
                key,
                expected,
                &edit,
                &BTreeSet::from([NEW]),
            )
            .unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), digest);
            let result = Wardrobe::read(&Save::load(&save.bytes()).unwrap(), Owner::Lucia).unwrap();
            assert!(result.owned.contains_key(&NEW));
            assert_eq!(result.active_record, view.active_record);
            for (a, b) in view.slots.iter().zip(&result.slots) {
                assert_eq!(a.key, b.key);
                assert_eq!(if a.key == key { &edit } else { &a.record }, &b.record);
            }
        }
    }

    #[test]
    fn invalid_composition_after_grant_keeps_inventory_and_all_outfits() {
        let mut save = Save::load(STORY).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let dest = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        let mut new = Outfit::blank();
        view.stage_piece(&mut new, NEW).unwrap();
        assert!(
            Wardrobe::apply_composition(
                &mut save,
                Owner::Lucia,
                EMPTY,
                dest,
                &new,
                &BTreeSet::new()
            )
            .is_err()
        );
        new.pieces[0].state = 0xdeadbeef;
        assert!(
            Wardrobe::apply_composition(
                &mut save,
                Owner::Lucia,
                EMPTY,
                dest,
                &new,
                &BTreeSet::from([NEW])
            )
            .is_err()
        );
        assert_eq!(save.bytes(), STORY);
    }

    #[test]
    fn copy_current_pieces_preserves_flags_and_each_non_target_record() {
        let mut save = Save::load(EQUIPPED).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let mut edit = view.current_template(0xaa618487).unwrap();
        assert_eq!(edit.pieces, view.active_record.as_ref().unwrap().1.pieces);
        assert_eq!(edit.label, 0xaa618487);
        let old = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        Wardrobe::apply_composition(&mut save, Owner::Lucia, EMPTY, old, &edit, &BTreeSet::new())
            .unwrap();
        let result = Wardrobe::read(&save, Owner::Lucia).unwrap();
        assert_eq!(result.active_record, view.active_record);
        assert_eq!(result.rows, view.rows);
        let prior = save.bytes();
        edit.label = GENERIC;
        assert!(
            Wardrobe::apply_composition(
                &mut save,
                Owner::Lucia,
                EMPTY,
                old,
                &edit,
                &BTreeSet::new()
            )
            .is_err()
        );
        assert_eq!(save.bytes(), prior);
    }
}
