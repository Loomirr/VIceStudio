use crate::{
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

const DISCOVERY: u32 = 0x940e954d;
const FLAGS_PATH: &str = "/$0x7a47cb05/$0x940e954d/$0xe7c7e525";
const NAME: &str = "$0xacec22be";
const FLAGS: &str = "$0x56df0684";
const FULLY_HIT: u32 = 0x85209c63;
const DUTCH_COURAGE: u32 = 0xcbcf59dd;
const HIT: u32 = 0x80000;
const FULL: u32 = 0x80;
const TILLS: u32 = 0x200;
const SAFE: u32 = 0x400;
const VAULT: u32 = 0x800;

const UNIQUE_VAULTS: &str = "robbedvaultsunique";
const LOOT: [(u32, &str, &str); 3] = [
    (VAULT, UNIQUE_VAULTS, "robbedvaults"),
    (TILLS, "robbedtillsunique", "robbedtills"),
    (SAFE, "robbedsafesunique", "robbedsafes"),
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Fleeca,
    Lombank,
    Shorefront,
    OtherBank,
    Payday,
    Jewelry,
    Pawn,
    Convenience,
    Liquor,
    FastFood,
    Ammunation,
    Deli,
    Kiosk,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Group {
    #[default]
    Banks,
    Payday,
    Smash,
    Stickups,
    Vaults,
    Other,
}

impl Group {
    const ALL: [Self; 6] = [
        Self::Banks,
        Self::Payday,
        Self::Smash,
        Self::Stickups,
        Self::Vaults,
        Self::Other,
    ];

    fn display(self) -> &'static str {
        match self {
            Self::Banks => "Bank jobs",
            Self::Payday => "Payday loans",
            Self::Smash => "Smash & grabs",
            Self::Stickups => "Stickups",
            Self::Vaults => "Vaults",
            Self::Other => "Other locations",
        }
    }

    fn checklist(self) -> Option<(&'static str, i64)> {
        match self {
            Self::Banks => Some(("bankrobbery", 22)),
            Self::Payday => Some(("paydayloanrobbery", 7)),
            Self::Smash => Some(("smashngrabsrobbery", 34)),
            Self::Stickups => Some(("holdupsrobbery", 50)),
            Self::Vaults => Some(("bankvaultrobbed", 8)),
            Self::Other => None,
        }
    }

    fn counter(self) -> Option<(u32, u32)> {
        if self == Self::Vaults {
            Some((game_hash(UNIQUE_VAULTS), 0))
        } else {
            self.checklist()
                .map(|(name, _)| (FULLY_HIT, game_hash(name)))
        }
    }
}

impl Kind {
    fn group(self) -> Group {
        match self {
            Self::Fleeca | Self::Lombank | Self::Shorefront | Self::OtherBank => Group::Banks,
            Self::Payday => Group::Payday,
            Self::Jewelry | Self::Pawn => Group::Smash,
            Self::Convenience | Self::Liquor => Group::Stickups,
            Self::FastFood | Self::Ammunation | Self::Deli | Self::Kiosk => Group::Other,
        }
    }

    fn qualifier(self) -> u32 {
        game_hash(match self {
            Self::Fleeca => "fleecabanklocations",
            Self::Lombank => "lombankbankrobberylocations",
            Self::Shorefront => "shorefrontbankrobberylocations",
            Self::OtherBank => "otherbankrobberylocations",
            Self::Payday => "paydayloanrobberylocations",
            Self::Jewelry => "jewelrystorerobberylocations",
            Self::Pawn => "pawnstorerobberylocations",
            Self::Convenience | Self::Kiosk => "conveniencestorerobberylocations",
            Self::Liquor => "liquorstorerobberylocations",
            Self::FastFood => "fastfoodjointrobberylocations",
            Self::Ammunation => "ammunationrobberylocations",
            Self::Deli => "delistorerobberylocations",
        })
    }

    fn complete_mask(self) -> u32 {
        match self.group() {
            Group::Banks | Group::Payday => HIT | FULL | TILLS | SAFE,
            _ => HIT | FULL,
        }
    }
}

#[derive(Deserialize)]
struct Location {
    id: u32,
    kind: Kind,
    name: String,
    #[serde(default)]
    vault: bool,
}

fn locations() -> &'static [Location] {
    static ROWS: OnceLock<Vec<Location>> = OnceLock::new();
    ROWS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/robberies.json"))
            .expect("bundled robbery locations")
    })
}

pub(crate) fn is_linked_stat(base: u32, qual: u32) -> bool {
    let checklist = Group::ALL.into_iter().filter_map(Group::checklist);
    if base == game_hash("totalprogressmade") {
        return checklist
            .map(|(name, _)| game_hash(name))
            .any(|q| q == qual);
    }
    if base == FULLY_HIT
        && Group::ALL
            .into_iter()
            .filter_map(Group::counter)
            .any(|key| key == (base, qual))
    {
        return true;
    }
    (base == FULLY_HIT
        || LOOT
            .iter()
            .any(|&(_, unique, total)| base == game_hash(unique) || base == game_hash(total)))
        && (qual == 0
            || locations()
                .iter()
                .any(|r| r.kind.group() != Group::Other && r.kind.qualifier() == qual))
}

type SavedFlags = BTreeMap<u32, (usize, u32)>;

fn saved_flags(save: &Save) -> Result<SavedFlags, String> {
    let section = save.section_json(DISCOVERY)?;
    let rows = section
        .pointer(FLAGS_PATH)
        .and_then(Value::as_array)
        .ok_or("Missing robbery location records.")?;
    let mut flags = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let id = row[NAME]["$data"]
            .as_str()
            .and_then(|raw| raw.strip_prefix("0x"))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or("Invalid robbery location identifier.")?;
        let current = row[FLAGS]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("Invalid robbery location flags.")?;
        if flags.insert(id, (index, current)).is_some() {
            return Err("Duplicate location identifier in the save.".into());
        }
    }
    Ok(flags)
}

struct Counters<'a> {
    stats: &'a Table,
    values: BTreeMap<(u32, u32), i64>,
}

impl Counters<'_> {
    fn read(&self, base: u32, qual: u32) -> Result<i64, String> {
        if let Some(&n) = self.values.get(&(base, qual)) {
            return Ok(n);
        }
        match self.stats.owned_value(base, qual, game_hash("story000"))? {
            Some(Scalar::Int(n)) if n >= 0 => Ok(n),
            _ => Err(format!(
                "Missing or invalid robbery counter {base:08X}/{qual:08X}."
            )),
        }
    }

    fn bump(&mut self, base: u32, qual: u32, delta: i64) -> Result<i64, String> {
        let next = self
            .read(base, qual)?
            .checked_add(delta)
            .filter(|&n| n >= 0)
            .ok_or("Robbery counter would be outside its valid range.")?;
        self.values.insert((base, qual), next);
        Ok(next)
    }

    fn queue(&self) -> Result<BTreeMap<usize, Scalar>, String> {
        let mut changes = BTreeMap::new();
        for (&(base, qual), &n) in &self.values {
            self.stats.queue_owned(
                &mut changes,
                base,
                qual,
                game_hash("story000"),
                Scalar::Int(n),
            )?;
        }
        let mut lines = Vec::new();
        for group in Group::ALL {
            if let Some((name, target)) = group.checklist() {
                let (base, qual) = group.counter().unwrap();
                let count = self.read(base, qual)?;
                lines.push((
                    game_hash(name),
                    count.min(target) as f32 / target as f32 * 100.0,
                ));
            }
        }
        queue_checklist_changes(self.stats, &mut changes, &lines)?;
        Ok(changes)
    }
}

fn apply(save: &mut Save, full: &BTreeSet<u32>, vaults: &BTreeSet<u32>) -> Result<bool, String> {
    if !full.iter().all(|id| {
        locations()
            .iter()
            .any(|r| r.id == *id && r.kind.group() != Group::Other)
    }) || !vaults
        .iter()
        .all(|id| locations().iter().any(|r| r.id == *id && r.vault))
    {
        return Err("Selection includes an unsupported location.".into());
    }
    let old_flags = saved_flags(save)?;
    let stats = Table::read(save)?;
    let mut counters = Counters {
        stats: &stats,
        values: BTreeMap::new(),
    };
    if full.contains(&DUTCH_COURAGE)
        && old_flags
            .get(&DUTCH_COURAGE)
            .is_some_and(|&(_, flags)| flags & FULL != 0)
    {
        let liquor = Kind::Liquor.qualifier();
        let convenience = Kind::Convenience.qualifier();
        let marked = locations()
            .iter()
            .filter(|r| r.kind == Kind::Liquor)
            .filter(|r| {
                old_flags
                    .get(&r.id)
                    .is_some_and(|&(_, flags)| flags & FULL != 0)
            })
            .count() as i64;
        if counters.read(FULLY_HIT, liquor)? == marked - 1
            && counters.read(FULLY_HIT, convenience)? > 0
        {
            counters.bump(FULLY_HIT, liquor, 1)?;
            counters.bump(FULLY_HIT, convenience, -1)?;
        }
    }
    let mut changed_flags = Vec::new();
    let mut inserted_flags = Vec::new();
    for row in locations() {
        let mut want = 0;
        if full.contains(&row.id) {
            want |= row.kind.complete_mask();
        }
        if vaults.contains(&row.id) {
            want |= HIT | VAULT;
        }
        let old = old_flags.get(&row.id).map_or(0, |&(_, flags)| flags);
        let added = want & !old;
        if added == 0 {
            continue;
        }
        let new = old | added;
        if let Some(&(i, _)) = old_flags.get(&row.id) {
            changed_flags.push((format!("{FLAGS_PATH}/{i}/{FLAGS}"), json!(new)));
        } else {
            inserted_flags.push(json!({NAME: {"$data": format!("0x{:08x}", row.id)}, FLAGS: new}));
        }
        let qual = row.kind.qualifier();
        if added & HIT != 0 {
            counters.bump(FULLY_HIT, 0, 1)?;
        }
        if added & FULL != 0 {
            let (_, group_qual) = row.kind.group().counter().unwrap();
            counters.bump(FULLY_HIT, qual, 1)?;
            counters.bump(FULLY_HIT, group_qual, 1)?;
        }
        for (flag, unique_name, total_name) in LOOT {
            if added & flag == 0 {
                continue;
            }
            let unique = game_hash(unique_name);
            let total = game_hash(total_name);
            let n = counters.bump(unique, qual, 1)?;
            counters.bump(unique, 0, 1)?;
            let delta = if flag == VAULT {
                1
            } else {
                (n - counters.read(total, qual)?).max(0)
            };
            if delta > 0 {
                counters.bump(total, qual, delta)?;
                counters.bump(total, 0, delta)?;
            }
        }
    }
    if counters.values.is_empty() && changed_flags.is_empty() && inserted_flags.is_empty() {
        return Ok(false);
    }
    let changes = counters.queue()?;
    let mut edited = save.clone();
    if !changed_flags.is_empty() {
        edited.patch_sections(BTreeMap::from([(DISCOVERY, changed_flags)]))?;
    }
    if !inserted_flags.is_empty() {
        edited.append_array_entries(DISCOVERY, [(FLAGS_PATH, inserted_flags.as_slice())])?;
    }
    stats.write_changes(&mut edited, &changes)?;
    *save = edited;
    Ok(true)
}

struct Progress {
    flags: SavedFlags,
    totals: Vec<(&'static str, i64, i64)>,
}

impl Progress {
    fn read(save: &Save) -> Result<Self, String> {
        let flags = saved_flags(save)?;
        let stats = Table::read(save)?;
        let counters = Counters {
            stats: &stats,
            values: BTreeMap::new(),
        };
        let mut totals = Vec::new();
        for group in Group::ALL {
            if let Some((base, qual)) = group.counter() {
                let target = group.checklist().unwrap().1;
                totals.push((group.display(), counters.read(base, qual)?, target));
            }
        }
        Ok(Self { flags, totals })
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    cache: Option<(u64, Result<Progress, String>)>,
    group: Group,
    search: String,
    checked: BTreeSet<u32>,
    feedback: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|entry| entry.0) != Some(save.revision()) {
            self.cache = Some((save.revision(), Progress::read(save)));
            self.checked.clear();
        }
        let progress = match &self.cache.as_ref().unwrap().1 {
            Ok(progress) => progress,
            Err(error) => {
                ui.label(error);
                return false;
            }
        };
        ui.horizontal_wrapped(|ui| {
            for &(name, done, target) in &progress.totals {
                ui.label(format!("{name}  {done} / {target}"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for group in Group::ALL {
                if ui
                    .selectable_label(group == self.group, group.display())
                    .clicked()
                    && group != self.group
                {
                    self.group = group;
                    self.checked.clear();
                    self.feedback.clear();
                }
            }
        });
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Find a location"));
        let query = self.search.trim().to_lowercase();
        let mode = self.group;
        let matches = locations()
            .iter()
            .filter(|row| {
                (if mode == Group::Vaults {
                    row.vault
                } else {
                    row.kind.group() == mode
                }) && (query.is_empty() || row.name.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        let flags_for = |id| progress.flags.get(&id).map_or(0, |&(_, flags)| flags);
        let missing = |row: &Location| {
            let mask = if mode == Group::Vaults {
                HIT | VAULT
            } else {
                row.kind.complete_mask()
            };
            flags_for(row.id) & mask != mask
        };
        let writable = mode != Group::Other;
        if writable {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Select unfinished matches").clicked() {
                    self.checked
                        .extend(matches.iter().filter(|row| missing(row)).map(|row| row.id));
                }
                if ui
                    .add_enabled(!self.checked.is_empty(), egui::Button::new("Clear"))
                    .clicked()
                {
                    self.checked.clear();
                }
            });
        }
        if matches.is_empty() {
            ui.weak("No matching locations.");
        }
        egui::ScrollArea::vertical()
            .id_salt("robbery-locations")
            .max_height(270.0)
            .show(ui, |ui| {
                for row in matches {
                    if writable && missing(row) {
                        let mut selected = self.checked.contains(&row.id);
                        if ui.checkbox(&mut selected, &row.name).changed() {
                            if selected {
                                self.checked.insert(row.id);
                            } else {
                                self.checked.remove(&row.id);
                            }
                        }
                    } else {
                        let flags = flags_for(row.id);
                        let status = if mode == Group::Vaults || flags & FULL != 0 {
                            "Recorded"
                        } else if flags & HIT != 0 {
                            "Visited"
                        } else {
                            "No completion recorded"
                        };
                        ui.label(format!("{} · {status}", row.name));
                    }
                }
            });
        if !self.feedback.is_empty() {
            ui.label(&self.feedback);
        }
        if writable
            && ui
                .add_enabled(
                    !self.checked.is_empty(),
                    egui::Button::new(format!("Record selected ({})", self.checked.len())),
                )
                .clicked()
        {
            let empty = BTreeSet::new();
            let (full, vaults) = if mode == Group::Vaults {
                (&empty, &self.checked)
            } else {
                (&self.checked, &empty)
            };
            match apply(save, full, vaults) {
                Ok(true) => {
                    self.feedback = format!("Staged {} locations.", self.checked.len());
                    return true;
                }
                Ok(false) => self.feedback = "The selected locations are already recorded.".into(),
                Err(error) => self.feedback = error,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_vault_matches_one_banking_location() {
        let rows = locations();
        assert_eq!(
            rows.iter().map(|row| row.id).collect::<BTreeSet<_>>().len(),
            rows.len()
        );
        let editable = rows
            .iter()
            .filter(|row| row.kind.group() != Group::Other)
            .count();
        assert_eq!(editable, 149);
        let vaults = rows.iter().filter(|row| row.vault).collect::<Vec<_>>();
        assert_eq!(vaults.len(), 8);
        assert!(vaults.iter().all(|row| row.kind.group() == Group::Banks));
        assert_eq!(
            vaults.iter().map(|row| row.id).collect::<BTreeSet<_>>(),
            BTreeSet::from([
                0xf11a988d, 0xc55cca6c, 0x22c7ce5a, 0xe9f95df9, 0x4e0ef11d, 0x6f955edd, 0x03aa7058,
                0xb23735cd
            ])
        );
    }


}
