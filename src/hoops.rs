//! Basketball progress. Field identities and county groups are attributed in CREDITS.md.
use crate::{
    collectibles::{Entry, SECTION as COLLECTIBLES, Unique},
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const DISCOVERY: u32 = 0x940e954d;
const MAP_ROOT: &str = "/$0x7a47cb05/$0x940e954d";
const MAP_COMPLETE: &str = "$0x78807d00";
const MAP_PARTIAL: &str = "$0x713b0597";
const MAP_NAME: &str = "$0xacec22be";
const HOOP_TOTAL: &str = "basketballhoopalllocations";
const TARGET: usize = 90;
const COUNT: usize = 100;

struct County {
    name: &'static str,
    counter: &'static str,
    map: u32,
    known_map: bool,
    hoops: &'static [usize],
}

const COUNTIES: [County; 5] = [
    County {
        name: "Vice-Dale",
        counter: "basketballhoopsvicedalecounty",
        map: 0x7cb6fc16,
        known_map: true,
        hoops: &[
            0, 3, 8, 10, 14, 15, 16, 17, 18, 19, 20, 23, 25, 26, 27, 28, 29, 32, 34, 36, 42, 52,
            54, 55, 57, 58, 59, 62, 63, 64, 67, 69, 71, 72, 73, 74, 79, 80, 81, 82, 83, 84, 85, 86,
            87, 88, 89, 94, 98,
        ],
    },
    County {
        name: "Mariana",
        counter: "basketballhoopsmarianacounty",
        map: 0x3b81b871,
        known_map: true,
        hoops: &[
            1, 5, 6, 9, 11, 13, 33, 35, 37, 40, 41, 43, 44, 47, 48, 60, 95, 96,
        ],
    },
    County {
        name: "Kelly",
        counter: "basketballhoopskellycounty",
        map: 0x007b0d05,
        known_map: false,
        hoops: &[4, 7, 22, 31, 45, 50, 53, 68, 75, 77, 90, 91, 92, 93],
    },
    County {
        name: "Leonard",
        counter: "basketballhoopsleonardcounty",
        map: 0xd6327067,
        known_map: false,
        hoops: &[12, 21, 30, 38, 46, 49, 51, 56, 61, 66, 70, 76, 78, 99],
    },
    County {
        name: "Lummox",
        counter: "basketballhoopslummoxcounty",
        map: 0x08957af2,
        known_map: false,
        hoops: &[2, 24, 39, 65, 97],
    },
];

fn key(number: usize) -> u32 {
    game_hash(&format!("basketballhoop{number}"))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Hoop {
    found: bool,
    scored: bool,
    collectible: usize,
}

fn load(save: &Save, stats: &Table) -> Result<[Hoop; COUNT], String> {
    let table = Unique::read(save)?;
    let mut hoops = [Hoop::default(); COUNT];
    for (n, hoop) in hoops.iter_mut().enumerate() {
        let id = key(n);
        let entry = table
            .get(id)?
            .ok_or("A hoop has no unique-collectible record.")?;
        let Some(Scalar::Flag(found)) = stats.story_value("hoopfound", id)? else {
            return Err("A hoop discovery flag is missing.".into());
        };
        let Some(Scalar::Flag(scored)) = stats.story_value("hoopscored", id)? else {
            return Err("A hoop scoring flag is missing.".into());
        };
        let pair = (entry.time, entry.flags);
        if (scored && (!found || !matches!(pair, (1.., 5)))) || (!scored && pair != (0, 0)) {
            return Err(format!("The saved flags disagree for hoop ID {n}."));
        }
        *hoop = Hoop {
            found,
            scored,
            collectible: entry.index,
        };
    }
    Ok(hoops)
}

pub(crate) fn checklist(save: &Save, stats: &Table) -> Result<Vec<crate::checklist::Row>, String> {
    Ok(load(save, stats)?
        .into_iter()
        .enumerate()
        .map(|(n, h)| {
            let status = if h.scored {
                "Scored"
            } else if h.found {
                "Found"
            } else {
                "Undiscovered"
            };
            crate::checklist::Row::new(
                "Basketball",
                key(n),
                &format!("Hoop ID {n}"),
                status,
                Some(h.scored),
            )
        })
        .collect())
}

fn queue_counters(
    stats: &Table,
    changes: &mut BTreeMap<usize, Scalar>,
    before: &[Hoop; COUNT],
    after: &[Hoop; COUNT],
) -> Result<(), String> {
    for (name, read) in [
        ("hoopfound", (|h: &Hoop| h.found) as fn(&Hoop) -> bool),
        ("hoopscored", |h: &Hoop| h.scored),
    ] {
        let total = |hoops: &[Hoop; COUNT]| hoops.iter().filter(|h| read(h)).count();
        let old = total(before);
        let new = total(after);
        let mut set = |qual, old, new| {
            if stats.story_value(name, qual)? != Some(Scalar::Int(old)) {
                return Err("A hoop counter disagrees with the saved flags.".into());
            }
            stats.queue_story(changes, name, qual, Scalar::Int(new))
        };
        set(game_hash(HOOP_TOTAL), old as i64, new as i64)?;
        for county in &COUNTIES {
            let count = |hoops: &[Hoop; COUNT]| {
                county.hoops.iter().filter(|&&n| read(&hoops[n])).count() as i64
            };
            set(game_hash(county.counter), count(before), count(after))?;
        }
    }
    Ok(())
}

fn queue_shots(
    stats: &Table,
    changes: &mut BTreeMap<usize, Scalar>,
    scored: usize,
    mark_eris: bool,
) -> Result<(), String> {
    let basketball = game_hash("basketball");
    let jump = game_hash("basketballshot");
    let streak = game_hash("basketballscore");
    if let (Some(Scalar::Int(shots)), Some(Scalar::Int(jump_shots))) = (
        stats.story_value("timesscored", basketball)?,
        stats.story_value("timesscored", jump)?,
    ) && (0..scored as i64).contains(&shots)
        && (0..=shots).contains(&jump_shots)
    {
        stats.queue_story(
            changes,
            "timesscored",
            basketball,
            Scalar::Int(scored as i64),
        )?;
        stats.queue_story(
            changes,
            "timesscored",
            jump,
            Scalar::Int(jump_shots + scored as i64 - shots),
        )?;
    }
    if scored > 0 && stats.story_value("streakbest", streak)? == Some(Scalar::Int(0)) {
        stats.queue_story(changes, "streakbest", streak, Scalar::Int(1))?;
    }
    if mark_eris
        && scored == COUNT
        && stats.story_value("challengescompleted", basketball)? == Some(Scalar::Flag(false))
    {
        stats.queue_story(
            changes,
            "challengescompleted",
            basketball,
            Scalar::Flag(true),
        )?;
    }
    Ok(())
}

fn tag(value: &Value) -> Option<u32> {
    u32::from_str_radix(value["$data"].as_str()?.strip_prefix("0x")?, 16).ok()
}

fn complete_map(save: &mut Save, after: &[Hoop; COUNT]) -> Result<(), String> {
    if save.section_bytes(DISCOVERY).is_none() {
        return Ok(());
    }
    let mut doc = save.section_json(DISCOVERY)?;
    let root = doc
        .pointer_mut(MAP_ROOT)
        .ok_or("The discovery table is missing.")?;
    let done = root[MAP_COMPLETE]
        .as_array()
        .ok_or("Unsupported discovery categories.")?;
    let records = root[MAP_PARTIAL]
        .as_array()
        .ok_or("Unsupported partial discovery categories.")?;
    let mut moved = BTreeSet::new();
    let mut append = Vec::new();
    for county in COUNTIES
        .iter()
        .filter(|county| county.hoops.iter().all(|&n| after[n].scored))
    {
        if done.iter().any(|entry| tag(entry) == Some(county.map)) {
            continue;
        }
        let mut matches = records
            .iter()
            .enumerate()
            .filter(|(_, entry)| tag(&entry[MAP_NAME]) == Some(county.map));
        if let Some((index, record)) = matches.next() {
            if matches.next().is_some()
                || record[MAP_COMPLETE]["$bits"].as_u64() != Some(county.hoops.len() as u64)
            {
                return Err(
                    "A county discovery record is ambiguous or has a different size.".into(),
                );
            }
            moved.insert(index);
            append.push(county.map);
        }
    }
    for county in COUNTIES
        .iter()
        .filter(|county| county.known_map && county.hoops.iter().all(|&n| after[n].scored))
    {
        if !append.contains(&county.map) && !done.iter().any(|entry| tag(entry) == Some(county.map))
        {
            append.push(county.map);
        }
    }
    if append.is_empty() {
        return Ok(());
    }
    let records: Vec<_> = records
        .iter()
        .enumerate()
        .filter(|(i, _)| !moved.contains(i))
        .map(|(_, v)| v.clone())
        .collect();
    let mut names = done.clone();
    names.extend(
        append
            .into_iter()
            .map(|id| json!({"$data": format!("0x{id:08x}")})),
    );
    root[MAP_COMPLETE] = json!(names);
    root[MAP_PARTIAL] = json!(records);
    save.patch_section(
        DISCOVERY,
        &[
            (&format!("{MAP_ROOT}/{MAP_COMPLETE}"), json!(names)),
            (&format!("{MAP_ROOT}/{MAP_PARTIAL}"), json!(records)),
        ],
    )?;
    if save.section_json(DISCOVERY)? != doc {
        return Err("County map read-back failed.".into());
    }
    Ok(())
}

fn apply(
    save: &mut Save,
    selected: &BTreeSet<usize>,
    score: bool,
    mark_eris: bool,
) -> Result<bool, String> {
    let stats = Table::read(save)?;
    let before = load(save, &stats)?;
    let mut after = before;
    let mut changes = BTreeMap::new();
    let mut collectibles = Vec::new();
    for &n in selected {
        let hoop = after.get_mut(n).ok_or("Choose a known hoop ID.")?;
        if !hoop.found {
            stats.queue_story(&mut changes, "hoopfound", key(n), Scalar::Flag(true))?;
            hoop.found = true;
        }
        if score && !hoop.scored {
            stats.queue_story(&mut changes, "hoopscored", key(n), Scalar::Flag(true))?;
            Entry {
                index: hoop.collectible,
                time: 0,
                flags: 0,
            }
            .queue_found(&mut collectibles, 1);
            hoop.scored = true;
        }
    }
    queue_counters(&stats, &mut changes, &before, &after)?;
    if !collectibles.is_empty() {
        let count = after.iter().filter(|h| h.scored).count().min(TARGET);
        queue_checklist_changes(
            &stats,
            &mut changes,
            &[(game_hash(HOOP_TOTAL), count as f32 / TARGET as f32 * 100.0)],
        )?;
    }
    if score && !selected.is_empty() {
        queue_shots(
            &stats,
            &mut changes,
            after.iter().filter(|h| h.scored).count(),
            mark_eris,
        )?;
    }
    let mut edited = save.clone();
    stats.write_changes(&mut edited, &changes)?;
    crate::completion::mirror_integer_stats(&mut edited, &stats.integer_changes(&changes))?;
    if !collectibles.is_empty() {
        edited.patch_sections(BTreeMap::from([(COLLECTIBLES, collectibles)]))?;
    }
    if score && !selected.is_empty() {
        complete_map(&mut edited, &after)?;
    }
    if edited.revision() == save.revision() {
        return Ok(false);
    }
    let verify = Table::read(&edited)?;
    if load(&edited, &verify)? != after {
        return Err("Basketball progress failed read-back.".into());
    }
    *save = edited;
    Ok(true)
}

#[derive(Default)]
pub(crate) struct Panel {
    cache: Option<(u64, Result<[Hoop; COUNT], String>)>,
    county: Option<usize>,
    selected: BTreeSet<usize>,
    mark_eris: bool,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.cache = Some((
                save.revision(),
                Table::read(save).and_then(|stats| load(save, &stats)),
            ));
            self.selected.clear();
        }
        let hoops = match &self.cache.as_ref().unwrap().1 {
            Ok(hoops) => hoops,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        let found = hoops.iter().filter(|h| h.found).count();
        let scored = hoops.iter().filter(|h| h.scored).count();
        ui.label(format!(
            "{found} found · {scored} scored · {TARGET} for the story checklist"
        ));
        crate::studio_ui::tabs(
            ui,
            &mut self.county,
            std::array::from_fn::<_, 6, _>(|index| match index.checked_sub(1) {
                Some(county) => (Some(county), COUNTIES[county].name),
                None => (None, "All counties"),
            }),
        );
        let shown: Vec<_> = (0..COUNT)
            .filter(|&n| self.county.is_none_or(|i| COUNTIES[i].hoops.contains(&n)))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select all shown").clicked() {
                self.selected.extend(shown.iter().copied());
            }
            if ui.button("Clear hoop selection").clicked() {
                self.selected.clear();
            }
            ui.label(format!("{} selected", self.selected.len()));
        });
        let list = egui::ScrollArea::vertical()
            .id_salt("hoop-list")
            .max_height(245.);
        crate::studio_ui::vice_scroll(ui, list, |ui| {
            for n in shown {
                let hoop = &hoops[n];
                let state = if hoop.scored {
                    "Scored"
                } else if hoop.found {
                    "Found"
                } else {
                    "Undiscovered"
                };
                ui.horizontal(|ui| {
                    let mut selected = self.selected.contains(&n);
                    if ui.checkbox(&mut selected, format!("Hoop ID {n}")).changed() {
                        if selected {
                            self.selected.insert(n);
                        } else {
                            self.selected.remove(&n);
                        }
                    }
                    ui.weak(state);
                });
            }
        });
        ui.checkbox(
            &mut self.mark_eris,
            "Mark the Eris challenge complete when all 100 are scored",
        );
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            for (label, score) in [
                ("Mark selected found", false),
                ("Score selected hoops", true),
            ] {
                if ui
                    .add_enabled(!self.selected.is_empty(), egui::Button::new(label))
                    .clicked()
                {
                    edit = Some(score);
                }
            }
        });
        if let Some(score) = edit {
            match apply(save, &self.selected, score, self.mark_eris) {
                Ok(true) => {
                    self.status = "Basketball progress staged.".into();
                    return true;
                }
                Ok(false) => self.status = "Those hoops already have the selected state.".into(),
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

    #[test]
    fn hoop_counties_partition_the_game_ids() {
        let mut ids: Vec<_> = COUNTIES
            .iter()
            .flat_map(|c| c.hoops.iter().copied())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..COUNT).collect::<Vec<_>>());
        assert_eq!(COUNTIES.map(|c| c.hoops.len()), [49, 18, 14, 14, 5]);
    }
}
