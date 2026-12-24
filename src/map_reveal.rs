//! Add map exploration entries to one story slot. Region IDs, cells and masks come
//! from native level data. Entries already in the slot are never removed.
use crate::save::Save;
use eframe::egui;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{collections::HashSet, sync::OnceLock};

const FOG: u32 = 0x6ac5_93ca; // FogOfWar
const VERSION: u32 = 9;
const CELL: u32 = 1;
const REGION: u32 = 2;
const UNSUPPORTED: &str = "This slot has an unsupported exploration map.";

/// `entries` pairs each ID with the regions it does not touch, one bit per region.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Atlas {
    names: Vec<(u32, String)>,
    entries: Vec<(u32, u64)>,
    extra: u32,
}

impl Atlas {
    fn kind(&self, id: u32) -> Option<u32> {
        if self.names.iter().any(|(region, _)| *region == id) {
            Some(REGION)
        } else {
            self.entries.iter().any(|(cell, _)| *cell == id).then_some(CELL)
        }
    }
}

fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/map-regions.json")).expect("map regions")
    })
}

#[derive(Deserialize)]
struct Root<'a> {
    #[serde(borrow, rename = "$0x7a47cb05")]
    block: Block<'a>,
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
#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(rename = "$0xbf2c8a79")]
    id: u32,
    #[serde(rename = "$0x9e96c714")]
    kind: u32,
}

struct Explored {
    entries: Vec<Entry>,
    ids: HashSet<u32>,
    /// Where new entries go in the section: just after the last one.
    insert_at: usize,
}

impl Explored {
    fn parse(body: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(body).map_err(|_| UNSUPPORTED)?;
        let root: Root = serde_json::from_str(text).map_err(|_| UNSUPPORTED)?;
        let fog = root.block.fog;
        if fog.version != VERSION {
            return Err(UNSUPPORTED.into());
        }
        let list = fog.list.get();
        let entries: Vec<Entry> = serde_json::from_str(list).map_err(|_| UNSUPPORTED)?;
        let mut ids = HashSet::new();
        for entry in &entries {
            let known = atlas().kind(entry.id).unwrap_or(entry.kind);
            if ![CELL, REGION].contains(&entry.kind) || known != entry.kind || !ids.insert(entry.id) {
                return Err(UNSUPPORTED.into());
            }
        }
        let start = list.as_ptr() as usize - text.as_ptr() as usize;
        let filled = list.strip_suffix(']').ok_or(UNSUPPORTED)?.trim_end().len();
        Ok(Self { entries, ids, insert_at: start + filled })
    }

    fn read(save: &Save) -> Option<Result<Self, String>> {
        save.section_bytes(FOG).map(Self::parse)
    }

    /// Known entries revealed so far, and how many there are. The extra cell is not counted.
    fn progress(&self) -> (usize, usize) {
        let mut standard = atlas().entries.iter().filter(|(id, _)| *id != atlas().extra);
        let total = standard.clone().count();
        (standard.by_ref().filter(|(id, _)| self.ids.contains(id)).count(), total)
    }

    fn plan(&self, choice: Choice) -> Result<Vec<Entry>, String> {
        let covered = match choice.leave {
            Some(index) => {
                let (id, _) = atlas().names.get(index).ok_or("Choose a map region.")?;
                if self.ids.contains(id) {
                    return Err("That region is already revealed.".into());
                }
                Some((*id, 1u64 << index))
            }
            None => None,
        };
        Ok(atlas()
            .entries
            .iter()
            .filter(|(id, _)| !self.ids.contains(id) && (choice.extra || *id != atlas().extra))
            .filter_map(|&(id, clear_of)| {
                let kind = atlas().kind(id)?;
                let wanted = covered.is_none_or(|(region, bit)| match kind {
                    REGION => id != region,
                    _ => clear_of & bit != 0,
                });
                wanted.then_some(Entry { id, kind })
            })
            .collect())
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Choice {
    leave: Option<usize>,
    extra: bool,
}

/// Returns how many entries were added. Any failure leaves the draft untouched.
fn reveal(save: &mut Save, choice: Choice) -> Result<usize, String> {
    let body = save.section_bytes(FOG).ok_or("No exploration map in this slot.")?;
    let before = Explored::parse(body)?;
    let added = before.plan(choice)?;
    if added.is_empty() {
        return Ok(0);
    }
    let mut text = String::new();
    for (index, entry) in added.iter().enumerate() {
        if index > 0 || !before.entries.is_empty() {
            text.push(',');
        }
        text += &format!(r#"{{"$0xbf2c8a79":{},"$0x9e96c714":{}}}"#, entry.id, entry.kind);
    }
    let mut next = body.to_vec();
    next.splice(before.insert_at..before.insert_at, text.bytes());

    let mut staged = save.clone();
    staged.replace_section(FOG, next)?;
    let staged = Save::load(&staged.bytes())?;
    let after = Explored::parse(staged.section_bytes(FOG).ok_or(UNSUPPORTED)?)?;
    let expected = before.entries.iter().chain(&added);
    if !after.entries.iter().eq(expected) || !after.plan(choice)?.is_empty() {
        return Err("The map changed unexpectedly. Nothing was applied.".into());
    }
    save.replace_section(FOG, staged.section_bytes(FOG).ok_or(UNSUPPORTED)?.to_vec())?;
    Ok(added.len())
}

#[derive(Default)]
pub(crate) struct Panel {
    revision: Option<u64>,
    explored: Option<Result<Explored, String>>,
    choice: Choice,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> Result<bool, String> {
        if self.revision != Some(save.revision()) {
            self.revision = Some(save.revision());
            self.explored = Explored::read(save);
            self.choice = Choice::default();
        }
        let explored = match &self.explored {
            None => {
                ui.label("No exploration map in this slot.");
                return Ok(false);
            }
            Some(Err(message)) => return Err(message.clone()),
            Some(Ok(explored)) => explored,
        };
        let atlas = atlas();
        let mut confirmed = false;
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(430.));
            ui.heading("Map exploration");
            let (seen, total) = explored.progress();
            ui.label(format!("{seen} of {total} map regions and cells revealed"));
            ui.weak("This changes map visibility. You can still visit locations and progress the story yourself.");
            let title = |leave: Option<usize>| match leave {
                Some(index) => format!("Leave {} covered", atlas.names[index].1),
                None => "Reveal all known regions".to_owned(),
            };
            egui::ComboBox::from_label("Map coverage")
                .selected_text(title(self.choice.leave))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.choice.leave, None, title(None));
                    for (index, (id, _)) in atlas.names.iter().enumerate() {
                        if !explored.ids.contains(id) {
                            let leave = Some(index);
                            ui.selectable_value(&mut self.choice.leave, leave, title(leave));
                        }
                    }
                });
            if self.choice.leave.is_some() {
                ui.weak("Keeps the selected region and any touching or overlapping cells covered. Previously discovered areas stay visible.");
            }
            if !explored.ids.contains(&atlas.extra) {
                ui.checkbox(&mut self.choice.extra, "Include extra Vice City cell");
                ui.weak("This map shape occurs in older edited saves. Its discovery type is unconfirmed. Leave it unchecked for the standard map.");
            }
            let count = explored.plan(self.choice).map_or(0, |added| added.len());
            confirmed = ui
                .add_enabled(
                    count > 0,
                    crate::studio_ui::primary(&format!("Reveal {count} map entries in draft")),
                )
                .clicked();
        });
        if !confirmed {
            return Ok(false);
        }
        reveal(save, self.choice).map(|added| added > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &str = "[ ]";
    const MIXED: &str = r#"[ {"$0xbf2c8a79":42, "$0x9e96c714":1} ]"#;

    fn section(version: u32, list: &str) -> Vec<u8> {
        format!(r#"{{"$0x7a47cb05":{{"$0x6ac593ca":{{"$0x3521b964":{version},"$0x31bfd061":{list}}}}}}}"#)
            .into_bytes()
    }

    /// The synthetic world slot with one of its sections renamed to hold a map.
    fn slot(body: Vec<u8>) -> Save {
        let mut bytes = include_bytes!("../fixtures/world-story.jsav").to_vec();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let at = (0..(word(8) + word(12)) as usize)
            .map(|row| 16 + row * 20)
            .find(|&at| word(at) == 0x765f_b4e3)
            .unwrap();
        bytes[at..at + 4].copy_from_slice(&FOG.to_le_bytes());
        let mut save = Save::load(&bytes).unwrap();
        save.replace_section(FOG, body).unwrap();
        save
    }

    fn entries(save: &Save) -> Vec<Entry> {
        Explored::read(save).unwrap().unwrap().entries
    }

    fn leave(index: usize) -> Choice {
        Choice { leave: Some(index), extra: false }
    }

    #[test]
    fn catalogue_has_one_kind_per_id_and_masks_only_for_cells() {
        let ids: HashSet<_> = atlas().entries.iter().map(|(id, _)| *id).collect();
        assert_eq!((ids.len(), atlas().entries.len(), atlas().names.len()), (889, 889, 52));
        assert!(atlas().names.iter().all(|(id, _)| ids.contains(id)));
        assert_eq!(atlas().kind(atlas().extra), Some(CELL));
        assert!(atlas().entries.iter().all(|&(id, mask)| mask >> 52 == 0
            && (atlas().kind(id) == Some(CELL) || mask == 0)));
    }

    #[test]
    fn full_reveal_keeps_old_text_and_other_sections_and_repeats_cleanly() {
        let original = slot(section(9, MIXED));
        let mut save = original.clone();
        assert_eq!(reveal(&mut save, Choice::default()), Ok(888));
        let reopened = Save::load(&save.bytes()).unwrap();
        let list = entries(&reopened);
        assert_eq!((list.len(), list[0]), (889, Entry { id: 42, kind: CELL }));
        assert!(!list.iter().any(|entry| entry.id == atlas().extra));
        let old = original.section_bytes(FOG).unwrap();
        let at = Explored::parse(old).unwrap().insert_at;
        let new = reopened.section_bytes(FOG).unwrap();
        assert!(new.starts_with(&old[..at]) && new.ends_with(&old[at..]));
        for (id, body) in original.section_bodies().filter(|(id, _)| *id != FOG) {
            assert_eq!(reopened.section_bytes(id), Some(body));
        }
        let bytes = save.bytes();
        assert_eq!(reveal(&mut save, Choice::default()), Ok(0));
        assert_eq!(save.bytes(), bytes);
    }

    #[test]
    fn every_leave_choice_covers_its_region_and_only_grows_afterwards() {
        for (index, (region, name)) in atlas().names.iter().enumerate() {
            let mut save = slot(section(9, EMPTY));
            let added = reveal(&mut save, leave(index)).unwrap();
            let list = entries(&save);
            assert_eq!(added, list.len(), "{name}");
            assert!(!list.iter().any(|entry| entry.id == *region), "{name}");
            assert_eq!(list.iter().filter(|entry| entry.kind == REGION).count(), 51);
            for &(id, mask) in &atlas().entries {
                if atlas().kind(id) == Some(CELL) && id != atlas().extra {
                    let shown = list.iter().any(|entry| entry.id == id);
                    assert_eq!(shown, mask >> index & 1 == 1, "{name} {id:08x}");
                }
            }
            reveal(&mut save, Choice::default()).unwrap();
            let full = entries(&save);
            assert!(full.starts_with(&list));
            assert_eq!(full.len(), 888);
        }
    }

    #[test]
    fn revealed_or_unknown_regions_are_refused_without_changes() {
        let (region, _) = atlas().names[3];
        let list = format!(r#"[{{"$0xbf2c8a79":{region},"$0x9e96c714":2}}]"#);
        let mut save = slot(section(9, &list));
        let bytes = save.bytes();
        for index in [3, 52, usize::MAX] {
            assert!(reveal(&mut save, leave(index)).is_err());
            assert_eq!(save.bytes(), bytes);
        }
    }

    #[test]
    fn extra_cell_is_opt_in_kept_and_never_counted() {
        let extra = atlas().extra;
        let mut save = slot(section(9, EMPTY));
        assert_eq!(reveal(&mut save, Choice { leave: None, extra: true }), Ok(889));
        assert!(entries(&save).contains(&Entry { id: extra, kind: CELL }));
        let list = format!(r#"[{{"$0xbf2c8a79":{extra},"$0x9e96c714":1}}]"#);
        let mut save = slot(section(9, &list));
        assert_eq!(Explored::read(&save).unwrap().unwrap().progress(), (0, 888));
        assert_eq!(reveal(&mut save, Choice::default()), Ok(888));
        assert_eq!(entries(&save)[0].id, extra);
    }

    #[test]
    fn malformed_maps_are_refused_without_changes() {
        let region = atlas().names[0].0;
        let entry = |id: u32, kind: u32| format!(r#"{{"$0xbf2c8a79":{id},"$0x9e96c714":{kind}}}"#);
        let mut cases = vec![section(8, EMPTY), b"{}".to_vec(), br#"{"$0x7a47cb05":{}}"#.to_vec()];
        for list in [
            format!("[{},{}]", entry(42, 1), entry(42, 1)),
            format!("[{}]", entry(42, 3)),
            format!("[{}]", entry(region, 1)),
            r#"[{"$0xbf2c8a79":42}]"#.into(),
            r#"[{"$0xbf2c8a79":42,"$0x9e96c714":1,"x":0}]"#.into(),
            r#"[{"$0xbf2c8a79":-1,"$0x9e96c714":1}]"#.into(),
            r#"{}"#.into(),
            r#"[],"x":0"#.into(),
            r#"[],"$0x31bfd061":[]"#.into(),
        ] {
            cases.push(section(9, &list));
        }
        for body in cases {
            let shown = String::from_utf8_lossy(&body).into_owned();
            let mut save = slot(body);
            let bytes = save.bytes();
            assert!(reveal(&mut save, Choice::default()).is_err(), "{shown}");
            assert_eq!(save.bytes(), bytes, "{shown}");
        }
        let mut none = Save::load(include_bytes!("../fixtures/world-story.jsav")).unwrap();
        let bytes = none.bytes();
        assert!(reveal(&mut none, Choice::default()).is_err());
        assert_eq!(none.bytes(), bytes);
    }

    #[test]
    fn draft_undo_restores_the_exact_slot() {
        use crate::session::{Draft, Source};
        let bytes: &'static [u8] = Box::leak(slot(section(9, MIXED)).bytes().into_boxed_slice());
        let source = Source::sample("Map exploration", bytes).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let before = draft.save.bytes();
        reveal(&mut draft.save, leave(0)).unwrap();
        draft.changed();
        assert_ne!(draft.save.bytes(), before);
        draft.undo().unwrap();
        assert_eq!(draft.save.bytes(), before);
    }
}
