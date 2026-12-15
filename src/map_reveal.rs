//! Append-only visibility from native region polygons. Earlier save handling
//! references Save Garage 1.52.0, engine/fog.py, fogdata.py and fogleave.py.
//! Story visit flags stay in Stats.
use crate::save::Save;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeSet;
use std::sync::OnceLock;

const FOG: u32 = 0x6ac593ca;

#[derive(Deserialize)]
struct MapData {
    // Names are in the game's discovery roster order.
    names: Vec<(u32, String)>,
    // Bit i is set only if the cell polygon is disjoint from named region i.
    extra: u32,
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
    fn additions(&self, leave: Option<usize>, extra: bool) -> Result<Vec<Region>, String> {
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
                if self.present.contains(&id) || (id == data.extra && (!extra || leave.is_some())) {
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
fn apply(save: &mut Save, leave: Option<usize>, extra: bool) -> Result<bool, String> {
    let bytes = save
        .section_bytes(FOG)
        .ok_or("No exploration map in this slot.")?;
    let old = Map::read(bytes)?;
    let additions = old.additions(leave, extra)?;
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
        || !checked.additions(leave, extra)?.is_empty()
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
    extra: bool,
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
            self.extra = false;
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
            map.known - usize::from(map.present.contains(&data.extra)),
            data.entries.len() - 1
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
                let mut options: Vec<_> = data.names.iter().enumerate().collect();
                options.sort_unstable_by_key(|(_, (_, name))| name);
                for (i, (id, name)) in options {
                    if !map.present.contains(id) {
                        ui.selectable_value(
                            &mut self.leave,
                            Some(i),
                            format!("Leave {name} covered"),
                        );
                    }
                }
            });
        if self.leave.is_some() {
            self.extra = false;
            ui.weak("Keeps the selected region and any touching or overlapping cells covered. Previously discovered areas stay visible.");
        } else if !map.present.contains(&data.extra) {
            ui.checkbox(&mut self.extra, "Include extra Vice City cell")
                .on_hover_text("This map shape occurs in older edited saves. Its discovery type is unconfirmed. Leave it unchecked for the standard map.");
        }
        let added = map.additions(self.leave, self.extra)?.len();
        if ui
            .add_enabled(
                added > 0,
                egui::Button::new(format!("Reveal {added} map entries in draft")),
            )
            .clicked()
        {
            return apply(save, self.leave, self.extra);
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
        assert!(apply(&mut save, None, true).unwrap());
        let mut reopened = Save::load(&save.bytes()).unwrap();
        let map = Map::read(reopened.section_bytes(FOG).unwrap()).unwrap();
        assert_eq!((map.order.len(), map.known), (890, 889));
        assert_eq!(map.order[0], Region { id: 42, kind: 1 });
        let original = original.section_bodies().filter(|(id, _)| *id != FOG);
        for (id, data) in original {
            assert_eq!(reopened.section_bytes(id), Some(data));
        }
        let result = reopened.bytes();
        assert!(!apply(&mut reopened, None, true).unwrap());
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
        assert!(apply(&mut save, Some(key), false).unwrap());
        let map = Map::read(save.section_bytes(FOG).unwrap()).unwrap();
        assert!(!map.present.contains(&data.names[key].0));
        assert!(map.known < 888 && map.known >= 51);
        for &(id, mask) in &data.entries {
            if data.name_index(id).is_none() {
                assert_eq!(map.present.contains(&id), mask & (1u64 << key) != 0);
            }
        }
        assert!(!apply(&mut save, Some(key), false).unwrap());
        assert!(apply(&mut save, None, true).unwrap());
        let old = save.bytes();
        assert!(apply(&mut save, Some(key), false).is_err());
        assert_eq!(old, save.bytes());
    }
    #[test]
    fn standard_map_preserves_optional_cell_and_reopens() {
        let mut save = sample();
        let data = catalogue();
        assert_eq!((data.names.len(), data.entries.len()), (52, 889));
        assert!(apply(&mut save, None, false).unwrap());
        let mut reopened = Save::load(&save.bytes()).unwrap();
        let map = Map::read(reopened.section_bytes(FOG).unwrap()).unwrap();
        assert_eq!(map.known, 888);
        assert!(!map.present.contains(&data.extra));
        assert!(!apply(&mut reopened, None, false).unwrap());
        assert!(apply(&mut reopened, None, true).unwrap());
        let after = Map::read(reopened.section_bytes(FOG).unwrap()).unwrap();
        assert_eq!(after.order.strip_prefix(map.order.as_slice()), Some([Region { id: data.extra, kind: 1 }].as_slice()));
    }
    #[test]
    fn all_boundaries_exclude_their_own_region_and_keep_existing_entries() {
        let data = catalogue();
        for (index, (region, _)) in data.names.iter().enumerate() {
            let mut draft = sample();
            assert!(apply(&mut draft, Some(index), true).unwrap());
            let reopened = Save::load(&draft.bytes()).unwrap();
            let map = Map::read(reopened.section_bytes(FOG).unwrap()).unwrap();
            assert_eq!(map.order[0], Region { id: 42, kind: 1 });
            assert!(!map.present.contains(region));
            assert!(!map.present.contains(&data.extra));
            assert_eq!(map.order.iter().filter(|r| r.kind == 2).count(), 51);
            assert!(map.additions(Some(index), false).unwrap().is_empty());
            assert!(map.known < 887 && map.known > 51);
        }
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
            assert!(apply(&mut save, None, true).is_err());
            assert_eq!(before, save.bytes());
        }
    }

}
