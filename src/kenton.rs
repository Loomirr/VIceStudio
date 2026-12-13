//! Kenton relic sets and individually mapped underwater discoveries.
use crate::{
    collectibles::{Entry, SECTION, Unique, saved_pickup_time},
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
    studio_ui,
};
use eframe::egui;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

const FOUND: u8 = 5;
const RETURNED: u8 = 7;
const TARGET_SETS: usize = 5;
const SET_COUNTER: &str = "collectiblesetscompleted";
const SET_LINE: &str = "soldkentontreasures";
const DIVE_LINE: u32 = 0x3c1ff692;
const PROGRESS: &str = "totalprogressmade";
const NUMCOLLECTED: &str = "numcollected";

#[derive(Deserialize)]
struct Record(u32, String);

#[derive(Deserialize)]
struct DiveSet(String, Vec<Record>);

#[derive(Deserialize)]
struct Catalogue {
    sets: Vec<DiveSet>,
    discoveries: Vec<Record>,
}

static DATA: LazyLock<Catalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/kenton.json")).expect("bundled Kenton dive data")
});

pub(crate) fn is_linked_stat(base: u32, qual: u32) -> bool {
    (base == game_hash(NUMCOLLECTED) && qual == game_hash(SET_COUNTER))
        || (base == game_hash(PROGRESS) && [game_hash(SET_LINE), DIVE_LINE].contains(&qual))
}

fn entry(table: &Unique, id: u32) -> Result<Entry, String> {
    table
        .get(id)?
        .ok_or_else(|| format!("Missing dive record {id:08X}."))
}

fn percent(count: usize, target: usize) -> f32 {
    count.min(target) as f32 / target as f32 * 100.
}

fn percentage(stats: &Table, qual: u32) -> Result<f64, String> {
    match stats.story_value(PROGRESS, qual)? {
        Some(Scalar::Float(value)) if (0.0..=100.001).contains(&value) => Ok(value),
        _ => Err("Missing or invalid dive checklist progress.".into()),
    }
}

fn verify_percentage(stats: &Table, qual: u32, expected: f32) -> Result<(), String> {
    if (percentage(stats, qual)? - f64::from(expected)).abs() > 0.00001 {
        return Err("The dive checklist disagrees with the saved records.".into());
    }
    Ok(())
}

fn set_counter(stats: &Table) -> Result<usize, String> {
    match stats.story_value(NUMCOLLECTED, game_hash(SET_COUNTER))? {
        Some(Scalar::Int(value)) => {
            usize::try_from(value).map_err(|_| "Invalid Kenton set counter.".into())
        }
        _ => Err("The Kenton set counter is missing.".into()),
    }
}

struct SetProgress {
    records: Vec<Vec<Entry>>,
    returned: usize,
    stored_count: usize,
    checklist: f64,
}

impl SetProgress {
    fn read(table: &Unique, stats: &Table) -> Result<Self, String> {
        let records: Vec<Vec<_>> = DATA
            .sets
            .iter()
            .map(|set| {
                set.1
                    .iter()
                    .map(|record| entry(table, record.0))
                    .collect::<Result<_, _>>()
            })
            .collect::<Result<_, _>>()?;
        let returned = records
            .iter()
            .filter(|set| set.iter().all(|entry| entry.flags == RETURNED))
            .count();
        Ok(Self {
            records,
            returned,
            stored_count: set_counter(stats)?,
            checklist: percentage(stats, game_hash(SET_LINE))?,
        })
    }
}

fn can_return(records: &[Entry]) -> bool {
    records.iter().any(|entry| entry.empty())
        && records
            .iter()
            .all(|entry| entry.empty() || entry.flags == RETURNED)
}

fn return_sets(save: &mut Save, selected: &BTreeSet<usize>) -> Result<usize, String> {
    let stats = Table::read(save)?;
    let prior = SetProgress::read(&Unique::read(save)?, &stats)?;
    let qual = game_hash(SET_LINE);
    // Game-written examples count the introductory Ocio in the story statistic and exclude it from this checklist line.
    if !(prior.returned..=prior.returned + 1).contains(&prior.stored_count) {
        return Err("The Kenton set counter disagrees with the returned relics.".into());
    }
    verify_percentage(&stats, qual, percent(prior.returned, TARGET_SETS))?;
    let mut ops = Vec::new();
    let mut added = 0;
    for &index in selected {
        let set = prior.records.get(index).ok_or("Unknown Kenton set.")?;
        if set.iter().all(|row| row.flags == RETURNED) {
            continue;
        }
        if !can_return(set) {
            return Err(format!(
                "{} has relics awaiting an in-game hand-in.",
                DATA.sets[index].0
            ));
        }
        let timestamp =
            saved_pickup_time(save).ok_or("The save has no usable pickup timestamp.")?;
        for &row in set.iter().filter(|row| row.empty()) {
            row.queue_returned(&mut ops, timestamp);
        }
        added += 1;
    }
    if added == 0 {
        return Ok(0);
    }
    let returned = prior.returned + added;
    let stored_count = prior.stored_count + added;
    let progress = percent(returned, TARGET_SETS);
    let mut changes = BTreeMap::new();
    stats.queue_story(
        &mut changes,
        NUMCOLLECTED,
        game_hash(SET_COUNTER),
        Scalar::Int(stored_count as i64),
    )?;
    queue_checklist_changes(&stats, &mut changes, &[(qual, progress)])?;
    let mut edited = save.clone();
    stats.write_changes(&mut edited, &changes)?;
    edited.patch_sections(BTreeMap::from([(SECTION, ops)]))?;
    let verification = Table::read(&edited)?;
    let got = SetProgress::read(&Unique::read(&edited)?, &verification)?;
    if got.returned != returned || got.stored_count != stored_count {
        return Err("The returned Kenton sets failed read-back.".into());
    }
    verify_percentage(&verification, qual, progress)?;
    *save = edited;
    Ok(added)
}

fn dive_records(table: &Unique) -> Result<Vec<Entry>, String> {
    DATA.discoveries
        .iter()
        .map(|record| entry(table, record.0))
        .collect()
}

fn discover(save: &mut Save, selected: &BTreeSet<usize>) -> Result<usize, String> {
    let stats = Table::read(save)?;
    let dives = dive_records(&Unique::read(save)?)?;
    let initial = dives.iter().filter(|entry| entry.flags == FOUND).count();
    if dives
        .iter()
        .any(|entry| entry.flags != FOUND && !entry.empty())
    {
        return Err("An underwater discovery has an unfamiliar saved state.".into());
    }
    verify_percentage(&stats, DIVE_LINE, percent(initial, dives.len()))?;
    let mut ops = Vec::new();
    let mut added = 0;
    for &index in selected {
        let row = *dives.get(index).ok_or("Unknown underwater discovery.")?;
        if row.flags != FOUND {
            let timestamp =
                saved_pickup_time(save).ok_or("The save has no usable pickup timestamp.")?;
            row.queue_found(&mut ops, timestamp);
            added += 1;
        }
    }
    if added == 0 {
        return Ok(0);
    }
    let progress = percent(initial + added, dives.len());
    let mut changes = BTreeMap::new();
    queue_checklist_changes(&stats, &mut changes, &[(DIVE_LINE, progress)])?;
    let mut edited = save.clone();
    stats.write_changes(&mut edited, &changes)?;
    edited.patch_sections(BTreeMap::from([(SECTION, ops)]))?;
    let count = dive_records(&Unique::read(&edited)?)?
        .iter()
        .filter(|entry| entry.flags == FOUND)
        .count();
    if count != initial + added {
        return Err("The underwater discoveries failed read-back.".into());
    }
    verify_percentage(&Table::read(&edited)?, DIVE_LINE, progress)?;
    *save = edited;
    Ok(added)
}

struct Snapshot {
    sets: Result<SetProgress, String>,
    dives: Result<Vec<Entry>, String>,
}

impl Snapshot {
    fn read(save: &Save) -> Result<Self, String> {
        let table = Unique::read(save)?;
        let stats = Table::read(save)?;
        Ok(Self {
            sets: SetProgress::read(&table, &stats),
            dives: dive_records(&table),
        })
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Sets,
    Discoveries,
}

#[derive(Default)]
pub(crate) struct Panel {
    tab: Tab,
    cache: Option<(u64, Result<Snapshot, String>)>,
    selected_sets: BTreeSet<usize>,
    selected_dives: BTreeSet<usize>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.cache = Some((save.revision(), Snapshot::read(save)));
            self.selected_sets.clear();
            self.selected_dives.clear();
        }
        let result = match &self.cache.as_ref().unwrap().1 {
            Ok(view) => view,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        studio_ui::tabs(
            ui,
            &mut self.tab,
            [
                (Tab::Sets, "Treasure sets"),
                (Tab::Discoveries, "Underwater sites"),
            ],
        );
        let applied = match self.tab {
            Tab::Sets => match &result.sets {
                Ok(view) => {
                    ui.label(format!(
                        "{} of {} sets returned · {:.0}% checklist progress",
                        view.returned,
                        DATA.sets.len(),
                        view.checklist
                    ));
                    ui.weak(format!("{TARGET_SETS} sets for the checklist · story counter including introductory dive: {}", view.stored_count));
                    if ui.button("Select eligible sets").clicked() {
                        self.selected_sets.extend(
                            view.records
                                .iter()
                                .enumerate()
                                .filter(|(_, entries)| can_return(entries))
                                .map(|(i, _)| i),
                        );
                    }
                    for (index, (set, records)) in DATA.sets.iter().zip(&view.records).enumerate() {
                        let returned = records
                            .iter()
                            .filter(|entry| entry.flags == RETURNED)
                            .count();
                        ui.horizontal_wrapped(|ui| {
                            toggle(
                                ui,
                                &mut self.selected_sets,
                                index,
                                &set.0,
                                can_return(records),
                            );
                            ui.weak(format!("{returned} / {} returned", records.len()));
                            if records.iter().any(|entry| entry.flags == FOUND) {
                                ui.weak("Hand-in pending in the game");
                            }
                        });
                        ui.push_id(("kenton-set", index), |ui| {
                            ui.collapsing("Relics", |ui| {
                                for (relic, record) in set.1.iter().zip(records) {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(&relic.1);
                                        ui.weak(match record.flags {
                                            RETURNED => "Returned",
                                            FOUND => "Found",
                                            _ if record.empty() => "Unrecorded",
                                            _ => "Unrecognized state",
                                        });
                                    });
                                }
                            });
                        });
                    }
                    ui.weak("Stages the selected set records as returned. In-game quest progression still needs verification.");
                    if ui
                        .add_enabled(
                            !self.selected_sets.is_empty(),
                            egui::Button::new("Record selected sets as returned"),
                        )
                        .clicked()
                    {
                        Some(
                            return_sets(save, &self.selected_sets).map(|count| {
                                format!("Recorded {count} returned sets in the draft.")
                            }),
                        )
                    } else {
                        None
                    }
                }
                Err(error) => {
                    ui.weak(error);
                    None
                }
            },
            Tab::Discoveries => match &result.dives {
                Ok(dives) => {
                    let found = dives.iter().filter(|entry| entry.flags == FOUND).count();
                    ui.label(format!(
                        "{found} of {} underwater sites discovered",
                        DATA.discoveries.len()
                    ));
                    if ui.button("Select undiscovered sites").clicked() {
                        self.selected_dives.extend(
                            dives
                                .iter()
                                .enumerate()
                                .filter(|(_, entry)| entry.empty())
                                .map(|(i, _)| i),
                        );
                    }
                    let list = egui::ScrollArea::vertical()
                        .id_salt("underwater-sites")
                        .max_height(280.);
                    studio_ui::vice_scroll(ui, list, |ui| {
                        for (index, (place, entry)) in
                            DATA.discoveries.iter().zip(dives).enumerate()
                        {
                            ui.horizontal_wrapped(|ui| {
                                toggle(
                                    ui,
                                    &mut self.selected_dives,
                                    index,
                                    &place.1,
                                    entry.empty(),
                                );
                                if entry.flags == FOUND {
                                    ui.weak("Discovered");
                                }
                            });
                        }
                    });
                    if ui
                        .add_enabled(
                            !self.selected_dives.is_empty(),
                            egui::Button::new("Record selected underwater sites"),
                        )
                        .clicked()
                    {
                        Some(discover(save, &self.selected_dives).map(|count| {
                            format!("Recorded {count} underwater discoveries in the draft.")
                        }))
                    } else {
                        None
                    }
                }
                Err(error) => {
                    ui.weak(error);
                    None
                }
            },
        };
        match applied {
            Some(Ok(status)) => {
                self.status = status;
                true
            }
            Some(Err(error)) => {
                self.status = error;
                ui.weak(&self.status);
                false
            }
            None => {
                ui.weak(&self.status);
                false
            }
        }
    }
}

fn toggle(
    ui: &mut egui::Ui,
    selected: &mut BTreeSet<usize>,
    index: usize,
    name: &str,
    available: bool,
) {
    let mut checked = selected.contains(&index);
    if ui
        .add_enabled(available, egui::Checkbox::new(&mut checked, name))
        .changed()
    {
        if checked {
            selected.insert(index);
        } else {
            selected.remove(&index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dive_catalogue_has_distinct_set_and_discovery_keys() {
        assert_eq!(
            DATA.sets.iter().map(|set| set.1.len()).collect::<Vec<_>>(),
            [5, 7, 6, 6, 6, 5, 6]
        );
        let treasure: BTreeSet<_> = DATA
            .sets
            .iter()
            .flat_map(|set| set.1.iter())
            .map(|row| row.0)
            .collect();
        let dives: BTreeSet<_> = DATA.discoveries.iter().map(|row| row.0).collect();
        assert_eq!(treasure.len(), 41);
        assert_eq!(dives.len(), 33);
        assert!(treasure.is_disjoint(&dives));
    }


}
