//! Link missing, directly mapped pieces from a single saved look, without equipping it.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::wardrobe) struct OutfitLinks {
    revision: u64,
    who: Owner,
    key: u32,
    pub(in crate::wardrobe) number: usize,
    pub(in crate::wardrobe) pieces: Vec<Piece>,
}

impl OutfitLinks {
    pub(in crate::wardrobe) fn available(save: &Save, view: &Wardrobe) -> Vec<Self> {
        let mut options = Vec::new();
        for slot in &view.slots {
            if slot.key == view.active || slot.record.empty() || slot.record.flag != 0 {
                continue;
            }
            let mut pieces = Vec::new();
            for &piece in &slot.record.pieces {
                let id = piece.garment;
                if view.rows.iter().any(|row| row.garment == id)
                    || view
                        .active_record
                        .as_ref()
                        .is_some_and(|(_, look)| look.pieces.iter().any(|p| p.garment == id))
                    || slot
                        .record
                        .pieces
                        .iter()
                        .filter(|p| p.garment == id)
                        .count()
                        != 1
                    || !npc_wear::direct_states(view.owner, id)
                        .is_some_and(|states| states.contains(&piece.state))
                {
                    continue;
                }
                pieces.push(piece);
            }
            if !pieces.is_empty() {
                options.push(Self {
                    revision: save.revision(),
                    who: view.owner,
                    key: slot.key,
                    number: slot.number,
                    pieces,
                });
            }
        }
        options
    }

    pub(in crate::wardrobe) fn apply(&self, save: &mut Save) -> Result<String, String> {
        let before = Wardrobe::read(save, self.who)?;
        if !Self::available(save, &before).contains(self) {
            return Err("The outfit or inventory changed. Review this outfit again.".into());
        }
        let mut next = save.clone();
        for piece in &self.pieces {
            let slot = npc_clothing::inventory_slot(self.who, piece.garment).ok_or(LAYOUT)?;
            append_item(&mut next, self.who, piece.garment, slot, Some(piece.state))?;
        }
        let other = match self.who {
            Owner::Lucia => Owner::Jason,
            Owner::Jason => Owner::Lucia,
        };
        let (other_index, _) = inventory_rows(save, other)?;
        let sibling = format!("{INV_PLAYERS}/{other_index}");
        let inv = next.section_json(INVENTORY)?;
        let original = save.section_json(INVENTORY)?;
        if inv.pointer(&sibling).ok_or(LAYOUT)? != original.pointer(&sibling).ok_or(LAYOUT)?
            || save.section_bytes(APPEARANCE) != next.section_bytes(APPEARANCE)
        {
            return Err("Another character or outfit would change. Nothing was applied.".into());
        }
        let checked = Wardrobe::read(&next, self.who)?;
        let path = format!(
            "{INV_PLAYERS}/{}/{WARD}/{WEAR_STATE}/$data",
            checked.inventory_index
        );
        let states = inv.pointer(&path).and_then(Value::as_array).ok_or(LAYOUT)?;
        if !checked.rows.starts_with(&before.rows)
            || checked.rows.len() != before.rows.len() + self.pieces.len()
            || states.len() != checked.rows.len()
        {
            return Err(LAYOUT.into());
        }
        for (offset, piece) in self.pieces.iter().enumerate() {
            let i = before.rows.len() + offset;
            let row = &checked.rows[i];
            if row.garment != piece.garment
                || row.equipped
                || game_word(&states[i]) != Some(piece.state)
                || checked.owned.get(&row.garment) != Some(&row.slot)
            {
                return Err("Could not verify the saved clothing records.".into());
            }
        }
        *save = next;
        Ok(format!(
            "Linked {} to outfit {}. Closet visibility is unverified.",
            if self.pieces.len() == 1 {
                "1 piece".into()
            } else {
                format!("{} pieces", self.pieces.len())
            },
            self.number
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        package::Package,
        session::{Draft, Source},
    };

    #[test]
    fn saved_links_preserve_both_looks_and_sibling_on_export_and_undo() {
        let folder = tempfile::tempdir().unwrap();
        let input = folder.path().join("practice.zip");
        std::fs::write(&input, include_bytes!("../fixtures/two-slot-outfits.zip")).unwrap();
        let original = Package::open(&input).unwrap();
        let n = original
            .slots
            .iter()
            .position(|s| s.timestamp == Some(1_796_609_160))
            .unwrap();
        let source = Source::open(&input).unwrap();
        let mut draft = Draft::load(&source, n).unwrap();
        let who = Owner::Jason;
        let view = Wardrobe::read(&draft.save, who).unwrap();
        let slot = view
            .slots
            .iter()
            .find(|s| s.key != view.active && s.record.empty())
            .unwrap();
        let mut outfit = Outfit::blank();
        for garment in [npc_clothing::KODAK_PENDANT, 0xc3eec7e4] {
            view.stage_npc_piece(
                &mut outfit,
                Piece {
                    garment,
                    state: 0x44e21c90,
                },
                None,
            )
            .unwrap();
        }
        Wardrobe::apply_composition(
            &mut draft.save,
            who,
            slot.key,
            &slot.record,
            &outfit,
            &BTreeSet::new(),
        )
        .unwrap();
        draft.changed();
        let prior = draft.save.bytes();
        let view = Wardrobe::read(&draft.save, who).unwrap();
        let links = OutfitLinks::available(&draft.save, &view)
            .into_iter()
            .find(|l| l.key == slot.key)
            .unwrap();
        assert_eq!(links.pieces.len(), 2);
        let mut tampered = links.clone();
        tampered.pieces[1].state = 0;
        assert!(tampered.apply(&mut draft.save).is_err());
        assert!(draft.save.bytes() == prior);
        links.apply(&mut draft.save).unwrap();
        draft.changed();
        let linked = draft.save.bytes();
        assert!(links.apply(&mut draft.save).is_err());
        assert!(draft.save.bytes() == linked);
        let output = folder.path().join("linked.zip");
        draft.export(&source, output.clone()).unwrap();
        let result = Package::open(&output).unwrap();
        let again = Save::load(&result.read_slot(n).unwrap()).unwrap();
        assert!(again.bytes() == linked);
        assert!(original.read_slot(1 - n).unwrap() == result.read_slot(1 - n).unwrap());
        let verified = Wardrobe::read(&again, who).unwrap();
        assert!(
            OutfitLinks::available(&again, &verified)
                .iter()
                .all(|l| l.key != slot.key)
        );
        for piece in &links.pieces {
            assert!(
                verified
                    .rows
                    .iter()
                    .any(|r| r.garment == piece.garment && !r.equipped)
            );
        }
        assert!(
            again.section_bytes(APPEARANCE)
                == Save::load(&prior).unwrap().section_bytes(APPEARANCE)
        );
        draft.undo().unwrap();
        assert!(draft.save.bytes() == prior);
        assert!(
            std::fs::read(&input).unwrap() == include_bytes!("../fixtures/two-slot-outfits.zip")
        );
    }
}
