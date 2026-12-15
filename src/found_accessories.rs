//! Reuse only accessories already recorded by this save for the same player.
use super::*;

pub(super) struct Accessory {
    pub(super) number: usize,
    pub(super) name: &'static str,
    pub(super) slot: u32,
    pub(super) states: BTreeSet<u32>,
}

pub(super) fn read(save: &Save, owner: Owner, player: &Value) -> BTreeMap<u32, Accessory> {
    let Ok(doc) = save.section_json(pools::SECTION) else {
        return BTreeMap::new();
    };
    let Ok(refs) = pools::references(&doc, owner) else {
        return BTreeMap::new();
    };
    let Some(cache) = player["$0xcabbe057"].as_array() else {
        return BTreeMap::new();
    };
    available(&refs, cache)
}

fn available(refs: &[(u32, u32)], cache: &[Value]) -> BTreeMap<u32, Accessory> {
    let mut out = BTreeMap::new();
    for (group, kind, slot, name) in [
        (0x7f201a24, 0x9925c067, 0xa037e99f, "Hat"),
        (0x8a5f032a, 0xd49a5421, 0x671df70d, "Glasses"),
    ] {
        for (index, &(_, id)) in refs.iter().filter(|(k, _)| *k == group).enumerate() {
            if matches!(id, 0 | u32::MAX)
                || refs.iter().filter(|(_, item)| *item == id).count() != 1
            {
                continue;
            }
            let mut matching = cache
                .iter()
                .filter(|r| hash(&r[GARMENT]["$data"]) == Ok(id));
            let Some(row) = matching.next() else { continue };
            if matching.next().is_some() || hash(&row["$0xb53667be"]["$data"]) != Ok(kind) {
                continue;
            }
            let Some(list) = row["$0xebacf18c"].as_array() else {
                continue;
            };
            let states: BTreeSet<_> = list
                .iter()
                .filter_map(|r| hash(&r[STATE]["$data"]).ok())
                .filter(|s| !matches!(*s, 0 | u32::MAX))
                .collect();
            if states.is_empty() || states.len() != list.len() {
                continue;
            }
            out.insert(
                id,
                Accessory {
                    number: index + 1,
                    name,
                    slot,
                    states,
                },
            );
        }
    }
    out
}

impl Wardrobe {
    pub(super) fn stage_recovered(
        &self,
        outfit: &mut Outfit,
        id: u32,
    ) -> Result<Option<u32>, String> {
        let item = self
            .recovered
            .get(&id)
            .ok_or("This piece isn't in this character’s save.")?;
        if self.garment_slot(id) != Some(item.slot) {
            return Err("This piece has conflicting layers.".into());
        }
        let mut next = outfit.clone();
        let old = self.stage_piece(&mut next, id)?;
        let piece = next
            .pieces
            .iter_mut()
            .find(|p| p.garment == id)
            .ok_or("Missing staged item.")?;
        let recorded = self
            .slots
            .iter()
            .flat_map(|s| s.record.pieces.iter())
            .find(|p| p.garment == id && item.states.contains(&p.state))
            .map(|p| p.state);
        piece.state = recorded
            .or_else(|| item.states.get(&0x44e21c90).copied())
            .or_else(|| item.states.first().copied())
            .ok_or("Missing recorded style.")?;
        *outfit = next;
        Ok(old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_matching_unique_cached_kind_and_state() {
        let row = json!({(GARMENT):{"$data":"0x914a5713"},"$0xb53667be":{"$data":"0x9925c067"},
            "$0xebacf18c":[{(STATE):{"$data":"0x11b9f9ab"}}]});
        let id = 0x914a5713;
        let hat = (0x7f201a24, id);
        let cache = std::slice::from_ref(&row);
        assert_eq!(available(&[hat], cache)[&id].slot, 0xa037e99f);
        assert!(available(&[(0x8a5f032a, id)], cache).is_empty());
        assert!(available(&[hat, hat], cache).is_empty());
        assert!(available(&[hat], &[]).is_empty());
        assert!(available(&[hat], &[row.clone(), row]).is_empty());
    }

    #[test]
    #[ignore = "local story export, in-memory edits only"]
    fn local_recovered_roundtrip() {
        let src = std::path::PathBuf::from(std::env::var_os("VICE_VISIBILITY_ARCHIVE").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.zip");
        std::fs::copy(&src, &path).unwrap();
        let pkg = crate::package::Package::open(&path).unwrap();
        let mut seen = BTreeSet::new();
        let mut styles = BTreeSet::new();
        let mut count = 0;
        for i in 0..pkg.slots.len() {
            let original = Save::load(&pkg.read_slot(i).unwrap()).unwrap();
            for owner in [Owner::Jason, Owner::Lucia] {
                let view = Wardrobe::read(&original, owner).unwrap();
                for &id in view.recovered.keys() {
                    let Some(slot) = view.slots.iter().find(|s| {
                        s.key != view.active
                            && !s.record.empty()
                            && !s.record.pieces.iter().any(|p| p.garment == id)
                    }) else {
                        continue;
                    };
                    let mut outfit = slot.record.clone();
                    view.stage_recovered(&mut outfit, id).unwrap();
                    for &state in &view.recovered[&id].states {
                        outfit
                            .pieces
                            .iter_mut()
                            .find(|p| p.garment == id)
                            .unwrap()
                            .state = state;
                        let mut draft = original.clone();
                        Wardrobe::apply_composition(
                            &mut draft,
                            owner,
                            slot.key,
                            &slot.record,
                            &outfit,
                            &BTreeSet::new(),
                        )
                        .unwrap();
                        let check = Save::load(&draft.bytes()).unwrap();
                        let v = Wardrobe::read(&check, owner).unwrap();
                        for prior in &view.slots {
                            let rec = &v.slots.iter().find(|s| s.key == prior.key).unwrap().record;
                            assert_eq!(
                                rec,
                                if prior.key == slot.key {
                                    &outfit
                                } else {
                                    &prior.record
                                }
                            );
                        }
                        for section in [INVENTORY, pools::SECTION] {
                            assert!(
                                check.section_bytes(section) == original.section_bytes(section)
                            );
                        }
                        seen.insert(id);
                        styles.insert((id, state));
                        count += 1;
                    }
                }
            }
        }
        println!(
            "Reopened {count} single-outfit edits for {} distinct accessories, {} styles",
            seen.len(),
            styles.len()
        );
        assert!(count > 0);
    }
}
