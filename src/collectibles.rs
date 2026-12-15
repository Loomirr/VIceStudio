//! Named story collectibles. Source mappings and known inventory links are in CREDITS.md.
use crate::{
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(crate) const SECTION: u32 = 0xe4fcc5fa;
const UNIQUE: &str = "/$0x7a47cb05/$0xe4fcc5fa/$0xbc515b02";
const KEYS: &str = "$0x2c99b768";
const TIME: &str = "$0xa7cc5745";
const FLAGS: &str = "$0xcab27d5f";
const SPAWN: u32 = 0xec2a7ce9;
const TIMESTAMP: &str = "/$0x24d043f2/$0xec2a7ce9/$0x45a134ec/$0xdee94c27/$0xebeb1c7f";

pub(crate) fn saved_pickup_time(save: &Save) -> Option<u64> {
    save.section_json(SPAWN)
        .ok()?
        .pointer(TIMESTAMP)?
        .as_u64()
        .filter(|&time| time > 1)
}

#[derive(Clone, Copy)]
pub(crate) struct Entry {
    pub(crate) index: usize,
    pub(crate) time: u64,
    pub(crate) flags: u8,
}

impl Entry {
    fn found(self) -> bool {
        matches!(self.flags, 5 | 7)
    }
    pub(crate) fn empty(self) -> bool {
        self.time == 0 && self.flags == 0
    }

    pub(crate) fn queue_found(self, ops: &mut Vec<(String, Value)>, timestamp: u64) {
        self.queue_status(ops, timestamp, 5);
    }

    pub(crate) fn queue_returned(self, ops: &mut Vec<(String, Value)>, timestamp: u64) {
        self.queue_status(ops, timestamp, 7);
    }

    fn queue_status(self, ops: &mut Vec<(String, Value)>, timestamp: u64, flag: u8) {
        ops.push((
            format!("{UNIQUE}/{TIME}/$data/{}", self.index),
            json!(timestamp),
        ));
        ops.push((
            format!("{UNIQUE}/{FLAGS}/$data/{}", self.index),
            json!(flag),
        ));
    }
}

pub(crate) struct Unique(BTreeMap<u32, Option<Entry>>);

impl Unique {
    pub(crate) fn read(save: &Save) -> Result<Self, String> {
        let doc = save.section_json(SECTION)?;
        let root = doc
            .pointer(UNIQUE)
            .ok_or("The unique-collectible table is missing.")?;
        let array = |key, kind| {
            root.get(key)
                .filter(|value| value["$content"] == kind)
                .and_then(|value| value["$data"].as_array())
                .ok_or("Unrecognized collectible columns.")
        };
        let keys = array(KEYS, "int_array")?;
        let times = array(TIME, "int64_array")?;
        let flags = array(FLAGS, "char_array")?;
        if keys.len() != times.len() || keys.len() != flags.len() {
            return Err("The collectible columns have different lengths.".into());
        }
        let mut entries = BTreeMap::new();
        for (index, key) in keys.iter().enumerate() {
            let id = key
                .as_i64()
                .filter(|v| (i32::MIN as i64..=u32::MAX as i64).contains(v))
                .ok_or("Invalid collectible ID.")? as u32;
            let time = times[index]
                .as_u64()
                .ok_or("Invalid collectible timestamp.")?;
            let flags = flags[index]
                .as_u64()
                .and_then(|v| u8::try_from(v).ok())
                .ok_or("Invalid collectible state.")?;
            entries
                .entry(id)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(Entry { index, time, flags }));
        }
        Ok(Self(entries))
    }

    pub(crate) fn get(&self, id: u32) -> Result<Option<Entry>, String> {
        match self.0.get(&id) {
            Some(None) => Err(format!("Collectible {id:08X} has multiple entries.")),
            Some(&Some(entry)) => Ok(Some(entry)),
            None => Ok(None),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Magazines,
    BookSwaps,
    Watches,
    MagazineStyles,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::Magazines, "Magazines & reading"),
    (Kind::BookSwaps, "Book swaps"),
    (Kind::Watches, "Luxury watches"),
    (Kind::MagazineStyles, "Magazine styles"),
];

#[derive(Clone, Copy)]
struct Hideout {
    owner: &'static str,
    name: &'static str,
}

const HIDEOUTS: [(&str, Hideout); 8] = [
    (
        "crowex013",
        Hideout {
            owner: "compoundkoltbowlingalley",
            name: "Kingpin Bowling",
        },
    ),
    (
        "crowex009",
        Hideout {
            owner: "compoundlapolillanegrafishwarehouse",
            name: "Palmer Fishing Warehouse",
        },
    ),
    (
        "crowex011",
        Hideout {
            owner: "compoundcriminalweaponsexport",
            name: "Leonida Carrier Warehouse",
        },
    ),
    (
        "blancgiroux011",
        Hideout {
            owner: "compoundguardiabrothersdistributioncenter",
            name: "Saber Shipping Facility",
        },
    ),
    (
        "crowex005",
        Hideout {
            owner: "compoundguardiabrothersstagingpoint",
            name: "Casa Guardia",
        },
    ),
    (
        "novak006",
        Hideout {
            owner: "compoundpttyabandonedcommunitycenter",
            name: "Kamar Devon Community Center",
        },
    ),
    (
        "blancgiroux010",
        Hideout {
            owner: "compoundpttyhouselockup",
            name: "Southside Trap House",
        },
    ),
    (
        "blancgiroux012",
        Hideout {
            owner: "compoundlapolillanegrasafehouse",
            name: "Watson Bay Safehouse",
        },
    ),
];

const LOOT_SLOTS: [u32; 4] = [0x1a4b1e08, 0x28c1baf5, 0x76fb5767, 0x8544f3fa];
const WATCH_LABELS: [u32; 10] = [
    0x6a3946ae, 0x0368ccbe, 0xb0f0574a, 0x9654ebf3, 0xcf04c5b9, 0xb92fdddb, 0x415c4713, 0xee789964,
    0xf68c21a0, 0x7966aa6a,
];

impl Hideout {
    fn taken(self, stats: &Table) -> Result<bool, String> {
        let owner = game_hash(self.owner);
        for slot in LOOT_SLOTS {
            if let Some(Scalar::Int(label)) = stats.owned_value(0x6112a557, slot, owner)?
                && WATCH_LABELS.contains(&(label as u32))
                && stats.owned_value(0x0e3a164e, slot, owner)? == Some(Scalar::Flag(true))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

struct Item {
    id: u32,
    name: String,
    kind: Kind,
    hideout: Option<Hideout>,
    garment: Option<(u32, &'static str)>,
}

static ITEMS: LazyLock<Vec<Item>> = LazyLock::new(|| {
    let mut items = Vec::new();
    for (key, label) in [
        ("cars", "Cars"),
        ("conspiracy", "Conspiracy"),
        ("fishing", "Fishing"),
        ("fitness", "Fitness"),
        ("guns", "Guns"),
        ("prepper", "Prepper"),
        ("superrich", "Super-rich"),
        ("wealth", "Wealth"),
        ("maleporno", "Manly Gaze"),
        ("femaleporno", "Pêche"),
        ("spanishgossip", "¡BOMBAZO!"),
    ] {
        items.push(Item {
            id: game_hash(&format!("collectiblemagazine{key}")),
            name: label.into(),
            kind: Kind::Magazines,
            hideout: None,
            garment: None,
        });
    }
    items.push(Item {
        id: 0xbddb04f2,
        name: "Unidentified book or comic".into(),
        kind: Kind::Magazines,
        hideout: None,
        garment: None,
    });
    for index in 1..=7 {
        items.push(Item {
            id: game_hash(&format!("collectiblelibrarybook{index:03}")),
            name: format!("Book swap {index:02}"),
            kind: Kind::BookSwaps,
            hideout: None,
            garment: None,
        });
    }
    for (brand, label, total) in [
        ("blancgiroux", "Blanc & Giroux", 12),
        ("crowex", "Crowex", 13),
        ("novak", "Novak", 9),
    ] {
        for index in 1..=total {
            let key = format!("{brand}{index:03}");
            let hideout = HIDEOUTS
                .iter()
                .find(|(name, _)| key == *name)
                .map(|(_, place)| *place);
            let (name, garment) = match key.as_str() {
                "blancgiroux005" => (
                    "B&G Ark Royal Ashore · Rose Gold & Black".into(),
                    Some((0x4a5c93b6, "Lucia")),
                ),
                "blancgiroux003" => (
                    "B&G Ark Royal Ashore · Black Ceramic".into(),
                    Some((0xddaa75d6, "Jason")),
                ),
                _ => (format!("{label} {index:02}"), None),
            };
            items.push(Item {
                id: game_hash(&format!("watch{key}")),
                name,
                kind: Kind::Watches,
                hideout,
                garment,
            });
        }
    }
    for (family, label, total) in [
        ("tattoo", "Tattoo", 17),
        ("makeup", "Lucia makeup", 8),
        ("hairstylefemale", "Lucia hairstyle", 7),
        ("hairstylemale", "Jason hairstyle", 7),
    ] {
        for index in 1..=total {
            items.push(Item {
                id: game_hash(&format!("uniquelook{family}{index:03}")),
                name: format!("{label} {index:02}"),
                kind: Kind::MagazineStyles,
                hideout: None,
                garment: None,
            });
        }
    }
    items
});

#[derive(Clone, Copy)]
struct State {
    entry: Option<Entry>,
    taken: bool,
}

impl State {
    fn can_mark(self) -> bool {
        self.taken && self.entry.is_some_and(Entry::empty)
    }
}

pub(crate) fn checklist(save: &Save, stats: &Table) -> Result<Vec<crate::checklist::Row>, String> {
    ITEMS
        .iter()
        .zip(inspect(save, stats)?)
        .map(|(item, state)| {
            let category = KINDS
                .iter()
                .find(|k| k.0 == item.kind)
                .ok_or("Unknown category.")?
                .1;
            let (status, done) = match state.entry {
                None => ("Absent from save", None),
                Some(entry) if entry.found() => ("Found", Some(true)),
                Some(entry) if !entry.empty() => ("Unrecognized state", None),
                Some(_) if !state.taken => ("Hideout loot not taken", Some(false)),
                Some(_) => ("Undiscovered", Some(false)),
            };
            Ok(crate::checklist::Row::new(
                category, item.id, &item.name, status, done,
            ))
        })
        .collect()
}

fn inspect(save: &Save, stats: &Table) -> Result<Vec<State>, String> {
    let table = Unique::read(save)?;
    ITEMS
        .iter()
        .map(|item| {
            Ok(State {
                entry: table.get(item.id)?,
                taken: item
                    .hideout
                    .map(|place| place.taken(stats))
                    .transpose()?
                    .unwrap_or(true),
            })
        })
        .collect()
}

#[derive(Default)]
struct Outcome {
    tracked: usize,
    wardrobe: usize,
}

fn apply(
    save: &mut Save,
    selection: &BTreeSet<usize>,
    give_watches: bool,
) -> Result<Outcome, String> {
    let stats = Table::read(save)?;
    let before = inspect(save, &stats)?;
    let mut outcome = Outcome::default();
    let mut edits = Vec::new();
    let mut garments = Vec::new();
    let mut counts = [0_u32; 2];
    let style_timestamp = saved_pickup_time(save);
    for &i in selection {
        let item = ITEMS.get(i).ok_or("Choose a known collectible.")?;
        let state = before[i];
        let entry = state
            .entry
            .ok_or("This collectible is absent from the save.")?;
        if !state.taken {
            return Err("The hideout’s watch is still available to pick up in-game.".into());
        }
        if !entry.empty() && !entry.found() {
            return Err("This collectible has an unrecognized saved state.".into());
        }
        if give_watches && let Some((id, _)) = item.garment {
            garments.push(id);
        }
        if entry.found() {
            continue;
        }
        let style = matches!(item.kind, Kind::Watches | Kind::MagazineStyles);
        let timestamp = if style {
            style_timestamp.ok_or("This save has no usable pickup timestamp.")?
        } else {
            1
        };
        counts[usize::from(style)] += 1;
        entry.queue_found(&mut edits, timestamp);
        outcome.tracked += 1;
    }

    let mut edited = save.clone();
    if !edits.is_empty() {
        let mut changes = BTreeMap::new();
        let mut checklist = Vec::new();
        for ((qual, total), added) in [("booksandmagazines", 30), ("styles", 70)]
            .into_iter()
            .zip(counts)
        {
            if added == 0 {
                continue;
            }
            let id = game_hash(qual);
            let Some(Scalar::Float(pct)) = stats.story_value("totalprogressmade", id)? else {
                return Err("A collectible checklist row is missing.".into());
            };
            if !(0.0..=100.001).contains(&pct) {
                return Err("The collectible checklist percentage is invalid.".into());
            }
            let current = (pct * f64::from(total) / 100.0).round() as u32;
            checklist.push((
                id,
                (current + added).min(total) as f32 / total as f32 * 100.0,
            ));
        }
        if counts[1] > 0 {
            let id = game_hash("collectibles");
            let Some(Scalar::Int(total)) = stats.story_value("numcollected", id)? else {
                return Err("The collected-items counter is missing.".into());
            };
            let adjusted = total
                .checked_add(i64::from(counts[1]))
                .ok_or("The collected-items counter is full.")?;
            stats.queue_story(&mut changes, "numcollected", id, Scalar::Int(adjusted))?;
        }
        queue_checklist_changes(&stats, &mut changes, &checklist)?;
        stats.write_changes(&mut edited, &changes)?;
        edited.patch_sections(BTreeMap::from([(SECTION, edits)]))?;
    }
    for item in garments {
        let revision = edited.revision();
        crate::wardrobe::grant_collectible_watch(&mut edited, item)?;
        outcome.wardrobe += usize::from(revision != edited.revision());
    }
    if edited.revision() != save.revision() {
        let after = Unique::read(&edited)?;
        for &i in selection {
            if !after.get(ITEMS[i].id)?.is_some_and(Entry::found) {
                return Err("A collectible edit failed read-back.".into());
            }
        }
        *save = edited;
    }
    Ok(outcome)
}

#[derive(Default)]
pub(crate) struct Panel {
    kind: Kind,
    search: String,
    selection: BTreeSet<usize>,
    give_watches: bool,
    cache: Option<(u64, Result<Vec<State>, String>)>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.cache = Some((
                save.revision(),
                Table::read(save).and_then(|stats| inspect(save, &stats)),
            ));
            self.selection.clear();
        }
        let states = match &self.cache.as_ref().unwrap().1 {
            Ok(states) => states,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        let previous = self.kind;
        crate::studio_ui::tabs(ui, &mut self.kind, KINDS);
        if previous != self.kind {
            self.selection.clear();
            self.search.clear();
        }
        ui.weak(match self.kind {
            Kind::Magazines => "Records the selection in Magazines, Books & Comics. Some readings still lack an identified save ID.",
            Kind::BookSwaps => "Uses the recorded reading format. The seven swap entries still need a console test.",
            Kind::Watches => "Untaken hideout watches are left for the in-game pickup.",
            Kind::MagazineStyles => "Records the style discovery. Clothing and shop unlocks for these entries still need verification.",
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Find a collectible by name or ID…"),
        );
        let needle = self.search.trim().to_lowercase();
        let visible: Vec<_> = ITEMS
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.kind == self.kind
                    && (needle.is_empty()
                        || item.name.to_lowercase().contains(&needle)
                        || format!("{:08x}", item.id).contains(&needle)
                        || item
                            .hideout
                            .is_some_and(|place| place.name.to_lowercase().contains(&needle)))
            })
            .collect();
        let available = |index: usize| {
            states[index].can_mark()
                || (self.kind == Kind::Watches
                    && self.give_watches
                    && ITEMS[index].garment.is_some()
                    && states[index].entry.is_some_and(Entry::found))
        };
        let available_ids: BTreeSet<_> = visible
            .iter()
            .map(|(index, _)| *index)
            .filter(|&index| available(index))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select shown collectibles").clicked() {
                self.selection.extend(available_ids.iter().copied());
            }
            if ui.button("Clear collectible selection").clicked() {
                self.selection.clear();
            }
            ui.label(format!("{} selected", self.selection.len()));
        });
        let list = egui::ScrollArea::vertical()
            .id_salt("collectible-list")
            .max_height(235.);
        crate::studio_ui::vice_scroll(ui, list, |ui| {
            for (i, item) in visible {
                let state = states[i];
                let mut selected = self.selection.contains(&i);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            available_ids.contains(&i),
                            egui::Checkbox::new(&mut selected, &item.name),
                        )
                        .changed()
                    {
                        if selected {
                            self.selection.insert(i);
                        } else {
                            self.selection.remove(&i);
                        }
                    }
                    let status = match state.entry {
                        None => "Absent from save",
                        Some(entry) if entry.found() => "Found",
                        Some(entry) if !entry.empty() => "Unrecognized state",
                        Some(_) if !state.taken => "Hideout loot not taken",
                        Some(_) => "Undiscovered",
                    };
                    ui.weak(status);
                    if let Some(place) = item.hideout {
                        ui.weak(place.name);
                    }
                    if let Some((_, owner)) = item.garment {
                        ui.weak(format!("Wardrobe · {owner}"));
                    }
                    ui.weak(format!("{:08X}", item.id));
                });
            }
        });
        if self.kind == Kind::Watches
            && ui
                .checkbox(&mut self.give_watches, "Add mapped watches to the wardrobe")
                .changed()
        {
            self.selection.clear();
        }
        if ui
            .add_enabled(
                !self.selection.is_empty(),
                crate::studio_ui::primary("Apply collectible selection"),
            )
            .clicked()
        {
            match apply(
                save,
                &self.selection,
                self.kind == Kind::Watches && self.give_watches,
            ) {
                Ok(outcome) if outcome.tracked + outcome.wardrobe != 0 => {
                    self.status = format!(
                        "{} discoveries recorded · {} watches added",
                        outcome.tracked, outcome.wardrobe
                    );
                    return true;
                }
                Ok(_) => {
                    self.status =
                        "The selected discoveries and mapped watches are already present.".into()
                }
                Err(error) => self.status = error,
            }
        }
        ui.weak(&self.status);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str) -> usize {
        ITEMS
            .iter()
            .position(|item| item.id == game_hash(key))
            .unwrap()
    }

    #[test]
    fn collectible_catalogue_has_unique_keys_and_only_two_mapped_wardrobe_grants() {
        assert_eq!(
            ITEMS
                .iter()
                .map(|item| item.id)
                .collect::<BTreeSet<_>>()
                .len(),
            92
        );
        assert_eq!(
            ITEMS.iter().filter(|item| item.hideout.is_some()).count(),
            8
        );
        assert_eq!(
            ITEMS.iter().filter(|item| item.garment.is_some()).count(),
            2
        );
        assert!(
            ITEMS
                .iter()
                .all(|item| item.hideout.is_none() || item.garment.is_none())
        );
    }

    fn assert_reference(actual: &Save, expected: &Save) {
        for (id, raw) in expected.section_bodies() {
            if [0x0635cbd9, SECTION].contains(&id) {
                assert!(
                    actual.section_json(id).unwrap() == expected.section_json(id).unwrap(),
                    "Section 0x{id:08x} mismatched."
                );
            } else {
                assert!(
                    actual.section_bytes(id) == Some(raw),
                    "Section 0x{id:08x} changed."
                );
            }
        }
    }
}
