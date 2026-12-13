//! Append-only world-map visibility. Reference data: Save Garage 1.52.0,
//! engine/fog.py, fogdata.py and fogleave.py. Story visit flags stay in Stats.
use crate::save::Save;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeSet;
use std::sync::OnceLock;

const FOG: u32 = 0x6ac593ca;

#[derive(Deserialize)]
struct MapData {
    // Bit i in a cell's mask means it was seen in a game-written save before named region i.
    names: Vec<(u32, String)>,
    // Complete region IDs in the reference order, with mask as above.
    entries: Vec<(u32, u64)>,
}
fn catalogue() -> &'static MapData {
    static DATA: OnceLock<MapData> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/map-regions.json"))
            .expect("built-in region catalogue")
    })
}
impl MapData {
    fn name_index(&self, id: u32) -> Option<usize> {
        self.names.iter().position(|(named, _)| *named == id)
    }
}
#[derive(Deserialize)]
struct Document<'a> {
    #[serde(borrow, rename = "$0x7a47cb05")]
    code: Block<'a>,
}
#[derive(Deserialize)]
struct Block<'a> {
    #[serde(borrow, rename = "$0x6ac593ca")]
    fog: Fog<'a>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fog<'a> {
    #[serde(rename = "$0x3521b964")]
    version: u32,
    #[serde(borrow, rename = "$0x31bfd061")]
    list: &'a RawValue,
}
#[derive(Deserialize, Serialize, Clone, Copy, Eq, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Region {
    #[serde(rename = "$0xbf2c8a79")]
    id: u32,
    #[serde(rename = "$0x9e96c714")]
    kind: u8,
}
struct Map {
    order: Vec<Region>,
    present: BTreeSet<u32>,
    known: usize,
    // Byte offset of the list's closing bracket in the original section.
    insert: usize,
}
impl Map {
    fn read(bytes: &[u8]) -> Result<Self, String> {
        let doc: Document =
            serde_json::from_slice(bytes).map_err(|_| "Unsupported world map layout.")?;
        if doc.code.fog.version != 9 {
            return Err("This world map uses an unsupported save version.".into());
        }
        let raw = doc.code.fog.list.get();
        let order: Vec<Region> =
            serde_json::from_str(raw).map_err(|_| "Unrecognized saved map region.")?;
        let data = catalogue();
        let mut present = BTreeSet::new();
        let mut known = 0;
        let types = data
            .entries
            .iter()
            .map(|(id, _)| (*id, if data.name_index(*id).is_some() { 2 } else { 1 }))
            .collect::<std::collections::BTreeMap<_, _>>();
        for entry in &order {
            if !present.insert(entry.id) {
                return Err("A region appears twice in the save.".into());
            }
            if ![1, 2].contains(&entry.kind) {
                return Err("A region has an unknown type.".into());
            }
            if let Some(&kind) = types.get(&entry.id) {
                if kind != entry.kind {
                    return Err("A known region has a different saved type.".into());
                }
                known += 1;
            }
        }
        let insert = raw.as_ptr() as usize - bytes.as_ptr() as usize + raw.len() - 1;
        Ok(Self {
            order,
            present,
            known,
            insert,
        })
    }
    fn additions(&self, leave: Option<usize>) -> Result<Vec<Region>, String> {
        let data = catalogue();
        if let Some(index) = leave {
            let (id, _) = data.names.get(index).ok_or("Unknown region.")?;
            if self.present.contains(id) {
                return Err("This region is already revealed.".into());
            }
        }
        Ok(data
            .entries
            .iter()
            .filter_map(|&(id, mask)| {
                if self.present.contains(&id) {
                    return None;
                }
                let named = data.name_index(id);
                if let Some(index) = leave {
                    if named == Some(index) || (named.is_none() && mask & (1u64 << index) == 0) {
                        return None;
                    }
                }
                Some(Region {
                    id,
                    kind: if named.is_some() { 2 } else { 1 },
                })
            })
            .collect())
    }
}
fn apply(save: &mut Save, leave: Option<usize>) -> Result<bool, String> {
    let bytes = save
        .section_bytes(FOG)
        .ok_or("No exploration map in this slot.")?;
    let old = Map::read(bytes)?;
    let additions = old.additions(leave)?;
    if additions.is_empty() {
        return Ok(false);
    }
    let mut next = Vec::with_capacity(bytes.len() + additions.len() * 50);
    next.extend_from_slice(&bytes[..old.insert]);
    for (i, entry) in additions.iter().enumerate() {
        if !old.order.is_empty() || i > 0 {
            next.push(b',');
        }
        serde_json::to_writer(&mut next, entry).map_err(|e| e.to_string())?;
    }
    next.extend_from_slice(&bytes[old.insert..]);
    let checked = Map::read(&next)?;
    if checked.order.strip_prefix(old.order.as_slice()) != Some(additions.as_slice())
        || !checked.additions(leave)?.is_empty()
    {
        return Err("The revealed map failed verification.".into());
    }
    save.replace_section(FOG, next)?;
    Ok(true)
}
#[derive(Default)]
pub(crate) struct Panel {
    cache: Option<(u64, Result<Map, String>)>,
    leave: Option<usize>,
}
impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> Result<bool, String> {
        let version = save.revision();
        if self.cache.as_ref().map(|v| v.0) != Some(version) {
            self.cache = Some((
                version,
                save.section_bytes(FOG)
                    .ok_or_else(|| "No exploration map in this slot.".to_string())
                    .and_then(Map::read),
            ));
            self.leave = None;
        }
        ui.heading("Map exploration");
        let map = match self.cache.as_ref().unwrap().1.as_ref() {
            Ok(map) => map,
            Err(message) => {
                ui.weak(message);
                return Ok(false);
            }
        };
        let data = catalogue();
        ui.label(format!(
            "{} of {} map regions and cells revealed",
            map.known,
            data.entries.len()
        ));
        ui.weak("This changes map visibility. You can still visit locations and progress the story yourself.");
        if map.known == data.entries.len() {
            return Ok(false);
        }
        egui::ComboBox::from_label("Map coverage")
            .selected_text(self.leave.map_or("Reveal all known regions".into(), |i| {
                format!("Leave {} covered", data.names[i].1)
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.leave, None, "Reveal all known regions");
                for (i, (id, name)) in data.names.iter().enumerate() {
                    if !map.present.contains(id) {
                        ui.selectable_value(
                            &mut self.leave,
                            Some(i),
                            format!("Leave {name} covered"),
                        );
                    }
                }
            });
        let added = map.additions(self.leave)?.len();
        if self.leave.is_some() {
            ui.weak("Only cells known to be outside the selected region are revealed. Some neighboring areas can remain covered.");
        }
        if ui
            .add_enabled(
                added > 0,
                egui::Button::new(format!("Reveal {added} map entries in draft")),
            )
            .clicked()
        {
            return apply(save, self.leave);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Save {
        // Keep all of the synthetic story fixture's other sections as sentinels.
        let mut bytes = include_bytes!("../fixtures/world-story.jsav").to_vec();
        let n = u32::from_le_bytes(bytes[8..12].try_into().unwrap())
            + u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let pos = (0..n as usize)
            .map(|i| 16 + i * 20)
            .find(|&i| bytes[i..i + 4] == 0x765fb4e3u32.to_le_bytes())
            .unwrap();
        bytes[pos..pos + 4].copy_from_slice(&FOG.to_le_bytes());
        let mut s = Save::load(&bytes).unwrap();
        s.replace_section(FOG,br#"{"$0x7a47cb05":{"$0x6ac593ca":{"$0x3521b964":9,"$0x31bfd061":[ {"$0xbf2c8a79":42, "$0x9e96c714":1} ]}}}"#.to_vec()).unwrap();
        s
    }
    #[test]
    fn complete_map_preserves_existing_cells_and_all_other_sections() {
        let mut save = sample();
        let original = save.clone();
        assert!(apply(&mut save, None).unwrap());
        let mut reopened = Save::load(&save.bytes()).unwrap();
        let map = Map::read(reopened.section_bytes(FOG).unwrap()).unwrap();
        assert_eq!((map.order.len(), map.known), (890, 889));
        assert_eq!(map.order[0], Region { id: 42, kind: 1 });
        let original = original.section_bodies().filter(|(id, _)| *id != FOG);
        for (id, data) in original {
            assert_eq!(reopened.section_bytes(id), Some(data));
        }
        let result = reopened.bytes();
        assert!(!apply(&mut reopened, None).unwrap());
        assert_eq!(result, reopened.bytes());
    }
    #[test]
    fn leave_keeps_region_and_uncertain_cells_and_never_rehides() {
        let data = catalogue();
        let key = data
            .names
            .iter()
            .position(|(_, n)| n == "Frampton Islands")
            .unwrap();
        let mut save = sample();
        assert!(apply(&mut save, Some(key)).unwrap());
        let map = Map::read(save.section_bytes(FOG).unwrap()).unwrap();
        assert!(!map.present.contains(&data.names[key].0));
        assert!(map.known < 888 && map.known >= 51);
        for &(id, mask) in &data.entries {
            if data.name_index(id).is_none() {
                assert_eq!(map.present.contains(&id), mask & (1u64 << key) != 0);
            }
        }
        assert!(!apply(&mut save, Some(key)).unwrap());
        assert!(apply(&mut save, None).unwrap());
        let old = save.bytes();
        assert!(apply(&mut save, Some(key)).is_err());
        assert_eq!(old, save.bytes());
    }
    #[test]
    fn malformed_map_rejected_atomically() {
        for list in [
            "[{\"$0xbf2c8a79\":2,\"$0xbf2c8a79\":3,\"$0x9e96c714\":1}]".into(),
            "[{\"$0xbf2c8a79\":2,\"$0x9e96c714\":3}]".into(),
            "[{\"$0xbf2c8a79\":2,\"$0x9e96c714\":1},{\"$0xbf2c8a79\":2,\"$0x9e96c714\":1}]".into(),
            format!(
                "[{{\"$0xbf2c8a79\":{},\"$0x9e96c714\":1}}]",
                catalogue().names[0].0
            ),
        ] {
            let mut save = sample();
            let doc = format!(
                "{{\"$0x7a47cb05\":{{\"$0x6ac593ca\":{{\"$0x3521b964\":9,\"$0x31bfd061\":{list}}}}}}}"
            );
            save.replace_section(FOG, doc.into_bytes()).unwrap();
            let before = save.bytes();
            assert!(apply(&mut save, None).is_err());
            assert_eq!(before, save.bytes());
        }
    }

}
