//! Read-only. A secondary group can reference an item without granting ownership.
use super::*;

use crate::wardrobe::pools::{GROUPS, SECTION, references};

#[derive(Default)]
struct Counts {
    rows: usize,
    empty: usize,
    inventory: usize,
    named: usize,
    worn: usize,
    cache: usize,
    aliases: usize,
    also_in_group: usize,
    npc: usize,
    focus: usize,
    layers: BTreeSet<u32>,
    mapped: usize,
    model_owned: usize,
    model_rendered: usize,
    model_groups: BTreeMap<u32, usize>,
    hidden: usize,
    other: usize,
    positions: BTreeSet<usize>,
}

#[derive(Default)]
pub(super) struct Survey {
    groups: BTreeMap<u32, Counts>,
    absent: usize,
}

impl Survey {
    pub(super) fn observe(&mut self, save: &Save) -> Result<(), String> {
        if save.section_bytes(SECTION).is_none() {
            self.absent += 1;
            return Ok(());
        }
        let doc = save.section_json(SECTION)?;
        let appearance = save.section_json(APPEARANCE)?;
        for who in [Owner::Jason, Owner::Lucia] {
            let view = Wardrobe::read(save, who)?;
            let cache = appearance
                .pointer(PLAYERS)
                .and_then(|v| v[view.player_index]["$0xcabbe057"].as_array())
                .ok_or("Missing cache")?;
            let rendered = cache
                .iter()
                .map(|r| hash(&r[GARMENT]["$data"]))
                .collect::<Result<BTreeSet<_>, _>>()?;
            // Preserve duplicate keys. Test literal 32-bit values only, excluding
            // property names, the cache item itself and halves of larger IDs.
            let raw = crate::save::raw_at(
                save.section_bytes(APPEARANCE).ok_or("Missing appearance")?,
                &format!("{PLAYERS}/{}/$0xcabbe057", view.player_index),
            )?;
            let tokens: Vec<&serde_json::value::RawValue> =
                serde_json::from_str(raw).map_err(|e| e.to_string())?;
            if tokens.len() != cache.len() {
                return Err("Mismatched cache rows".into());
            }
            let refs = references(&doc, who)?;
            let records = appearance
                .pointer(PLAYERS)
                .and_then(|v| v[view.player_index][RECORDS].as_array())
                .ok_or("Missing look records")?;
            let mut hidden = BTreeSet::new();
            let mut other = BTreeSet::new();
            for record in records {
                let key = hash(&record["$key"])?;
                if key == view.active || view.slots.iter().any(|slot| slot.key == key) {
                    continue;
                }
                let pieces = parse_record(record)?.pieces.into_iter().map(|p| p.garment);
                if key == HIDDEN {
                    hidden.extend(pieces);
                } else {
                    other.extend(pieces);
                }
            }
            for &(group, id) in &refs {
                if id != 0 && !view.owned.contains_key(&id) {
                    let mut aliases = BTreeSet::new();
                    for (render, raw) in cache.iter().zip(&tokens) {
                        if hash(&render[GARMENT]["$data"])? != id {
                            continue;
                        }
                        aliases.extend(
                            literal_ids(raw.get())
                                .filter(|v| *v != id && view.owned.contains_key(v)),
                        );
                    }
                    let c = self.groups.entry(group).or_default();
                    c.aliases += usize::from(!aliases.is_empty());
                    c.also_in_group +=
                        usize::from(refs.iter().any(|(_, item)| aliases.contains(item)));
                }
                let c = self.groups.entry(group).or_default();
                c.rows += 1;
                if id == 0 {
                    c.empty += 1;
                    continue;
                }
                c.hidden += usize::from(hidden.contains(&id));
                c.other += usize::from(other.contains(&id));
                for (index, row) in cache.iter().enumerate() {
                    if hash(&row[GARMENT]["$data"])? == id {
                        c.positions.insert(index);
                    }
                }
                let variants = npc_clothing::player_versions(who, id);
                if !variants.is_empty() {
                    c.mapped += 1;
                    c.model_owned +=
                        usize::from(variants.iter().any(|i| view.owned.contains_key(i)));
                    c.model_rendered += usize::from(variants.iter().any(|i| rendered.contains(i)));
                    for other_group in refs
                        .iter()
                        .filter_map(|&(key, item)| variants.contains(&item).then_some(key))
                        .collect::<BTreeSet<_>>()
                    {
                        *c.model_groups.entry(other_group).or_default() += 1;
                    }
                }
                if let Some(part) = catalogue().get(&id) {
                    c.layers.insert(part.slot);
                }
                if view.owned.contains_key(&id) {
                    c.inventory += 1;
                }
                if view
                    .slots
                    .iter()
                    .any(|slot| slot.record.pieces.iter().any(|p| p.garment == id))
                {
                    c.named += 1;
                }
                if view
                    .active_record
                    .as_ref()
                    .is_some_and(|(_, look)| look.pieces.iter().any(|p| p.garment == id))
                {
                    c.worn += 1;
                }
                if rendered.contains(&id) {
                    c.cache += 1;
                }
                if npc_clothing::details(who, id).is_some() && !npc_clothing::player_item(who, id) {
                    c.npc += 1;
                }
                if matches!(
                    id,
                    npc_clothing::KODAK_PENDANT | 0xc3eec7e4 | 0x4928ba55 | 0x5cab126b
                ) {
                    c.focus += 1;
                }
            }
        }
        Ok(())
    }

    pub(super) fn report(&self) {
        println!("Slots without secondary section {}", self.absent);
        for (group, c) in &self.groups {
            println!(
                "Models {group:08x} variants={} held={} render={} linked={:x?} hidden={} other={} positions={:?}",
                c.mapped,
                c.model_owned,
                c.model_rendered,
                c.model_groups,
                c.hidden,
                c.other,
                c.positions
            );
            println!(
                "Group {group:08x} entries={} empty={} owned={} named={} worn={} cache={} npc={} focus={} links={}/{} layers={:x?}",
                c.rows,
                c.empty,
                c.inventory,
                c.named,
                c.worn,
                c.cache,
                c.npc,
                c.focus,
                c.aliases,
                c.also_in_group,
                c.layers
            );
        }
    }
}

fn literal_ids(row: &str) -> impl Iterator<Item = u32> + '_ {
    row.split(|c: char| matches!(c, '{' | '}' | '[' | ']' | ':' | ','))
        .filter_map(|t| {
            let v = t.trim();
            if let Some(hex) = v.strip_prefix("\"0x").and_then(|v| v.strip_suffix('"')) {
                if hex.len() == 8 {
                    return u32::from_str_radix(hex, 16).ok();
                }
                return None;
            }
            v.parse::<u32>()
                .ok()
                .or_else(|| v.parse::<i32>().ok().map(|n| n as u32))
        })
}

#[test]
fn duplicate_keys_are_counted_without_packed_substrings() {
    let text = r#"{"$0xafffffff":-1,"$0xafffffff":4294967294,"data":["0x8d05cdc0","0x000000008d05cdc0",5000000000]}"#;
    assert_eq!(
        literal_ids(text).collect::<Vec<_>>(),
        vec![u32::MAX, u32::MAX - 1, 0x8d05cdc0]
    );
}

#[test]
fn reference_groups_separate_owners_and_keep_padding_and_order() {
    let row = |owner: Owner, id: i32| json!({"$0x3e226822":owner.inventory_key() as i32,"$0x91e5dfe8":0x8a5f032au32 as i32,"$0x063fa3f2":id});
    let j = Owner::Jason;
    let l = Owner::Lucia;
    let item = 0x8d05cdc0u32;
    let mut doc = json!({"$0x24d043f2":{"$0xe20d2759":{"$0x45a134ec":{"$0x49c1a68a":[row(j,item as i32),row(l,1),row(j,0)]}}}});
    assert_eq!(
        references(&doc, j).unwrap(),
        vec![(0x8a5f032a, item), (0x8a5f032a, 0)]
    );
    assert_eq!(references(&doc, l).unwrap(), vec![(0x8a5f032a, 1)]);
    doc.pointer_mut(GROUPS).unwrap()[0]["$0x063fa3f2"] = json!("invalid");
    assert!(references(&doc, j).is_err());
}
