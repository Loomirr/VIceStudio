//! Stunt progress editing. See CREDITS.md for the source of the IDs and field mapping.
use crate::{
    completion::mirror_integer_stats,
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table, qualifier_name},
    studio_ui,
};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::LazyLock};

const MAP_SECTION: u32 = 0x940e954d;
const MAP_ROOT: &str = "/$0x7a47cb05/$0x940e954d";
const MAP_DONE: &str = "$0x78807d00";
const MAP_PARTIAL: &str = "$0x713b0597";
const TOTAL: &str = "totalstunts";
const UNIQUE: &str = "uniquestuntscompleted";
const FOUND: &str = "numfound";
const REPEATS: &str = "stuntscompleted";
const JUMP_CHALLENGES: &str = "stuntjumpchallengescompleted";
const BASE_PAR: &str = "partimescompleted";
const TARGET: i64 = 300;
const COUNTIES: [&str; 5] = ["vicedale", "mariana", "leonard", "lummox", "kelly"];

#[derive(Deserialize)]
struct Catalogue {
    jumps: Vec<u32>,
    base: Vec<u32>,
    bridges: Vec<u32>,
    knife: Vec<u32>,
    names: BTreeMap<u32, String>,
    counties: BTreeMap<u32, usize>,
}

static IDS: LazyLock<Catalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/stunts.json")).expect("bundled stunt IDs")
});

struct Bucket {
    key: &'static str,
    count: i64,
    map: u32,
}

const JUMPS: Bucket = Bucket {
    key: "stuntjumps",
    count: 130,
    map: 0x07b59c95,
};
const BASE: Bucket = Bucket {
    key: "basejumps",
    count: 25,
    map: 0xec841e35,
};
const BRIDGES: Bucket = Bucket {
    key: "underthebridge",
    count: 202,
    map: 0x0f25b442,
};
const KNIFE: Bucket = Bucket {
    key: "knifeflights",
    count: 40,
    map: 0xc8c1866f,
};
const BUCKETS: [&Bucket; 4] = [&JUMPS, &BASE, &BRIDGES, &KNIFE];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Family {
    #[default]
    Jumps,
    Base,
    Bridges,
    Knife,
}

impl Family {
    const ALL: [Self; 4] = [Self::Jumps, Self::Base, Self::Bridges, Self::Knife];

    fn label(self) -> &'static str {
        match self {
            Self::Jumps => "Stunt jumps",
            Self::Base => "BASE jumps",
            Self::Bridges => "Under the bridge",
            Self::Knife => "Knife flights",
        }
    }

    fn ids(self) -> &'static [u32] {
        match self {
            Self::Jumps => &IDS.jumps,
            Self::Base => &IDS.base,
            Self::Bridges => &IDS.bridges,
            Self::Knife => &IDS.knife,
        }
    }

    fn bucket(self) -> &'static Bucket {
        match self {
            Self::Jumps => &JUMPS,
            Self::Base => &BASE,
            Self::Bridges => &BRIDGES,
            Self::Knife => &KNIFE,
        }
    }
}

pub(crate) fn is_linked_stat(base: u32, qual: u32) -> bool {
    if [UNIQUE, REPEATS, JUMP_CHALLENGES, BASE_PAR]
        .map(game_hash)
        .contains(&base)
    {
        return BUCKETS.iter().any(|bucket| game_hash(bucket.key) == qual)
            || qual == game_hash(TOTAL)
            || [JUMPS.key, BRIDGES.key].into_iter().any(|key| {
                let kind = if key == JUMPS.key { "stuntjump" } else { key };
                COUNTIES
                    .iter()
                    .any(|county| game_hash(&format!("{kind}{county}countylocations")) == qual)
            });
    }
    if base == game_hash(FOUND) || base == game_hash("totalprogressmade") {
        return qual == game_hash(TOTAL)
            || (base == game_hash(FOUND)
                && BUCKETS.iter().any(|bucket| game_hash(bucket.key) == qual));
    }
    [
        "found",
        "completionstate",
        "numtimescompleted",
        "partimecompleted",
    ]
    .map(game_hash)
    .contains(&base)
        && Family::ALL
            .iter()
            .any(|family| family.ids().contains(&qual))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stunt {
    id: u32,
    found: bool,
    state: i64,
    times: i64,
    par: bool,
}

fn number(stats: &Table, base: &str, id: u32) -> Result<i64, String> {
    match stats.story_value(base, id)? {
        Some(Scalar::Int(n)) if n >= 0 => Ok(n),
        _ => Err(format!(
            "Missing or invalid stunt statistic {base} · {id:08X}."
        )),
    }
}

fn flag(stats: &Table, base: &str, id: u32) -> Result<bool, String> {
    match stats.story_value(base, id)? {
        Some(Scalar::Flag(value)) => Ok(value),
        _ => Err(format!("Missing or invalid stunt flag {base} · {id:08X}.")),
    }
}

fn rows(stats: &Table, family: Family) -> Result<Vec<Stunt>, String> {
    family
        .ids()
        .iter()
        .map(|&id| {
            let state = number(stats, "completionstate", id)?;
            let found = flag(stats, "found", id)?;
            let times = number(stats, "numtimescompleted", id)?;
            let par = family == Family::Base && flag(stats, "partimecompleted", id)?;
            if !matches!(state, 0 | 1 | 3)
                || (matches!(family, Family::Bridges | Family::Knife) && state == 3)
                || (state != 0 && !found)
                || ((state != 0) != (times > 0))
                || (family == Family::Base && par != (state == 3))
            {
                return Err(format!(
                    "Stunt {id:08X} has an unfamiliar combination of saved flags."
                ));
            }
            Ok(Stunt {
                id,
                found,
                state,
                times,
                par,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    found: i64,
    unique: i64,
    times: i64,
}

impl Counts {
    fn from_rows(stunts: &[Stunt]) -> Self {
        Self {
            found: stunts.iter().filter(|s| s.found).count() as i64,
            unique: stunts.iter().filter(|s| s.state != 0).count() as i64,
            times: stunts.iter().map(|s| s.times).sum(),
        }
    }

    fn read(stats: &Table, key: &str) -> Result<Self, String> {
        let id = game_hash(key);
        Ok(Self {
            found: number(stats, FOUND, id)?,
            unique: number(stats, UNIQUE, id)?,
            times: number(stats, REPEATS, id)?,
        })
    }

    fn write(
        self,
        stats: &Table,
        changes: &mut BTreeMap<usize, Scalar>,
        key: &str,
    ) -> Result<(), String> {
        let id = game_hash(key);
        for (base, value) in [
            (FOUND, self.found),
            (UNIQUE, self.unique),
            (REPEATS, self.times),
        ] {
            stats.queue_story(changes, base, id, Scalar::Int(value))?;
        }
        Ok(())
    }
}

impl std::iter::Sum for Counts {
    fn sum<I: Iterator<Item = Self>>(counts: I) -> Self {
        counts.fold(
            Self {
                found: 0,
                unique: 0,
                times: 0,
            },
            |a, b| Self {
                found: a.found + b.found,
                unique: a.unique + b.unique,
                times: a.times + b.times,
            },
        )
    }
}

fn county_counts(stunts: &[Stunt], minimum_state: i64) -> [i64; 5] {
    let mut counts = [0; 5];
    for stunt in stunts.iter().filter(|stunt| stunt.state >= minimum_state) {
        counts[IDS.counties[&stunt.id]] += 1;
    }
    counts
}

fn write_counties(
    stats: &Table,
    changes: &mut BTreeMap<usize, Scalar>,
    stat: &str,
    kind: &str,
    original: Option<[i64; 5]>,
    projected: [i64; 5],
) -> Result<(), String> {
    for (i, (county, total)) in COUNTIES.into_iter().zip(projected).enumerate() {
        let id = game_hash(&format!("{kind}{county}countylocations"));
        if let Some(before) = original
            && number(stats, stat, id)? != before[i]
        {
            return Err("A stunt county counter disagrees with the saved records.".into());
        }
        stats.queue_story(changes, stat, id, Scalar::Int(total))?;
    }
    Ok(())
}

fn map_id(value: &Value) -> Option<u32> {
    u32::from_str_radix(value["$data"].as_str()?.strip_prefix("0x")?, 16).ok()
}

fn verify_found_map(save: &Save, bucket: &Bucket, found: i64) -> Result<(), String> {
    let doc = save.section_json(MAP_SECTION)?;
    let root = doc.pointer(MAP_ROOT).ok_or("Missing stunt map table.")?;
    let complete = root[MAP_DONE]
        .as_array()
        .ok_or("Invalid completed map categories.")?;
    let partial = root[MAP_PARTIAL]
        .as_array()
        .ok_or("Invalid partial map categories.")?;
    let done = complete
        .iter()
        .filter(|entry| map_id(entry) == Some(bucket.map))
        .count();
    let mut matches = partial
        .iter()
        .filter(|entry| map_id(&entry["$0xacec22be"]) == Some(bucket.map));
    let record = matches.next();
    if done == 1 && record.is_none() && found == bucket.count {
        return Ok(());
    }
    if done == 0
        && let Some(record) = record
        && matches.next().is_none()
    {
        let bits = &record[MAP_DONE];
        if bits["$bits"].as_i64() == Some(bucket.count)
            && let Some(words) = bits["$data"].as_array()
            && words.len() == (bucket.count as usize).div_ceil(32)
        {
            let mut set = 0_i64;
            for (i, word) in words.iter().enumerate() {
                let word = u32::from_str_radix(
                    word.as_str()
                        .and_then(|s| s.strip_prefix("0x"))
                        .ok_or("Invalid stunt map word.")?,
                    16,
                )
                .map_err(|_| "Invalid stunt map word.")?;
                let width = (bucket.count - 32 * i as i64).min(32);
                if width < 32 && word >> width != 0 {
                    return Err("The stunt map has set bits outside this category.".into());
                }
                set += i64::from(word.count_ones());
            }
            if set == found {
                return Ok(());
            }
        }
    }
    Err("The map discoveries disagree with this category’s saved found flags.".into())
}

fn complete_map(save: &mut Save, family: Family) -> Result<(), String> {
    let doc = save.section_json(MAP_SECTION)?;
    let root = doc.pointer(MAP_ROOT).ok_or("Missing stunt map table.")?;
    let mut complete = root[MAP_DONE]
        .as_array()
        .ok_or("Invalid completed map categories.")?
        .clone();
    let mut partial = root[MAP_PARTIAL]
        .as_array()
        .ok_or("Invalid partial map categories.")?
        .clone();
    let bucket = family.bucket();
    let done_count = complete
        .iter()
        .filter(|entry| map_id(entry) == Some(bucket.map))
        .count();
    let mut records = partial
        .iter()
        .enumerate()
        .filter(|(_, entry)| map_id(&entry["$0xacec22be"]) == Some(bucket.map));
    let first = records.next();
    if done_count > 1 || records.next().is_some() || (done_count == 1 && first.is_some()) {
        return Err("The stunt map has conflicting category records.".into());
    }
    if done_count == 1 {
        return Ok(());
    }
    if let Some((index, record)) = first {
        if record[MAP_DONE]["$bits"].as_i64() != Some(bucket.count) {
            return Err("A stunt map category has an unexpected size.".into());
        }
        partial.remove(index);
    }
    complete.push(json!({"$data": format!("0x{:08x}", bucket.map)}));
    let done_path = format!("{MAP_ROOT}/{MAP_DONE}");
    let partial_path = format!("{MAP_ROOT}/{MAP_PARTIAL}");
    let complete = json!(complete);
    let partial = json!(partial);
    save.patch_section(
        MAP_SECTION,
        &[
            (&done_path, complete.clone()),
            (&partial_path, partial.clone()),
        ],
    )?;
    let check = save.section_json(MAP_SECTION)?;
    if check.pointer(&done_path) != Some(&complete)
        || check.pointer(&partial_path) != Some(&partial)
    {
        return Err("The stunt map failed read-back.".into());
    }
    Ok(())
}

fn apply(
    save: &mut Save,
    family: Family,
    selected: Option<u32>,
    mark_extra: bool,
) -> Result<bool, String> {
    if matches!(family, Family::Bridges | Family::Knife) && mark_extra {
        return Err("Bridge and knife flights have no separate challenge flag.".into());
    }
    let stats = Table::read(save)?;
    let before = rows(&stats, family)?;
    let mut totals = Vec::new();
    for bucket in BUCKETS {
        let counts = Counts::read(&stats, bucket.key)?;
        if !(0..=bucket.count).contains(&counts.found)
            || counts.unique > counts.found
            || counts.times < counts.unique
        {
            return Err(format!("The {} counters disagree.", bucket.key));
        }
        totals.push((bucket, counts));
    }
    let key = family.bucket().key;
    let old_total: Counts = totals.iter().map(|(_, counts)| *counts).sum();
    if old_total != Counts::read(&stats, TOTAL)? {
        return Err("The overall stunt counters disagree with the four category counters.".into());
    }
    let before_counts = Counts::from_rows(&before);
    let Some((bucket, counts)) = totals.iter_mut().find(|(bucket, _)| bucket.key == key) else {
        return Err("The selected stunt category is missing.".into());
    };
    if *counts != before_counts || bucket.count != before.len() as i64 {
        return Err(
            "The selected stunt category counters disagree with the individual records.".into(),
        );
    }
    if let Some(id) = selected {
        let stunt = before
            .iter()
            .find(|stunt| stunt.id == id)
            .ok_or("The selected location belongs to a different stunt category.")?;
        if !stunt.found {
            return Err("Discover this location in-game before editing it individually.".into());
        }
        verify_found_map(save, bucket, before_counts.found)?;
    }

    let mut changes = BTreeMap::new();
    let mut projected = before.clone();
    for stunt in projected
        .iter_mut()
        .filter(|stunt| selected.is_none_or(|id| stunt.id == id))
    {
        let state = if mark_extra { 3 } else { stunt.state.max(1) };
        stats.queue_story(&mut changes, "found", stunt.id, Scalar::Flag(true))?;
        stats.queue_story(
            &mut changes,
            "completionstate",
            stunt.id,
            Scalar::Int(state),
        )?;
        stats.queue_story(
            &mut changes,
            "numtimescompleted",
            stunt.id,
            Scalar::Int(stunt.times.max(1)),
        )?;
        if family == Family::Base && mark_extra && !stunt.par {
            stats.queue_story(
                &mut changes,
                "partimecompleted",
                stunt.id,
                Scalar::Flag(true),
            )?;
            stunt.par = true;
        }
        stunt.found = true;
        stunt.state = state;
        stunt.times = stunt.times.max(1);
    }
    *counts = Counts::from_rows(&projected);
    counts.write(&stats, &mut changes, bucket.key)?;

    let validate_counties = |minimum| selected.map(|_| county_counts(&before, minimum));
    let bonuses = |stunts: &[Stunt]| stunts.iter().filter(|stunt| stunt.state == 3).count() as i64;
    match family {
        Family::Jumps => {
            write_counties(
                &stats,
                &mut changes,
                UNIQUE,
                "stuntjump",
                validate_counties(1),
                county_counts(&projected, 1),
            )?;
            if mark_extra {
                if selected.is_some()
                    && number(&stats, JUMP_CHALLENGES, game_hash(JUMPS.key))? != bonuses(&before)
                {
                    return Err(
                        "The stunt jump challenge total disagrees with the saved records.".into(),
                    );
                }
                stats.queue_story(
                    &mut changes,
                    JUMP_CHALLENGES,
                    game_hash(JUMPS.key),
                    Scalar::Int(bonuses(&projected)),
                )?;
                write_counties(
                    &stats,
                    &mut changes,
                    JUMP_CHALLENGES,
                    "stuntjump",
                    validate_counties(3),
                    county_counts(&projected, 3),
                )?;
            }
        }
        Family::Base if mark_extra => {
            if selected.is_some()
                && number(&stats, BASE_PAR, game_hash(BASE.key))? != bonuses(&before)
            {
                return Err("The BASE jump par total disagrees with the saved records.".into());
            }
            stats.queue_story(
                &mut changes,
                BASE_PAR,
                game_hash(BASE.key),
                Scalar::Int(bonuses(&projected)),
            )?;
        }
        Family::Bridges => write_counties(
            &stats,
            &mut changes,
            UNIQUE,
            BRIDGES.key,
            validate_counties(1),
            county_counts(&projected, 1),
        )?,
        Family::Base | Family::Knife => {}
    }
    let total: Counts = totals.iter().map(|(_, counts)| *counts).sum();
    total.write(&stats, &mut changes, TOTAL)?;
    let percent = (total.unique.min(TARGET) as f64 * 100.0 / TARGET as f64 * 1e6).round() / 1e6;
    queue_checklist_changes(&stats, &mut changes, &[(game_hash(TOTAL), percent as f32)])?;

    let mut edited = save.clone();
    stats.write_changes(&mut edited, &changes)?;
    mirror_integer_stats(&mut edited, &stats.integer_changes(&changes))?;
    if selected.is_none() {
        complete_map(&mut edited, family)?;
    }
    if edited.revision() == save.revision() {
        return Ok(false);
    }
    let verified = Table::read(&edited)?;
    let after = rows(&verified, family)?;
    if Counts::read(&verified, TOTAL)? != total || after != projected {
        return Err("Stunt progress failed read-back.".into());
    }
    *save = edited;
    Ok(true)
}

pub(crate) fn checklist(stats: &Table) -> Result<Vec<crate::checklist::Row>, String> {
    let mut entries = Vec::new();
    for family in Family::ALL {
        for s in rows(stats, family)? {
            let (status, done) = match (s.state, s.found) {
                (3, _) => ("Completed with bonus", true),
                (1, _) => ("Completed", true),
                (0, true) => ("Found", false),
                (0, false) => ("Undiscovered", false),
                _ => return Err("Unknown stunt status.".into()),
            };
            entries.push(crate::checklist::Row::new(
                family.label(),
                s.id,
                &IDS.names[&s.id],
                status,
                Some(done),
            ));
        }
    }
    Ok(entries)
}

struct Snapshot {
    total: Counts,
    rows: [Vec<Stunt>; 4],
}

impl Snapshot {
    fn read(save: &Save) -> Result<Self, String> {
        let stats = Table::read(save)?;
        Ok(Self {
            total: Counts::read(&stats, TOTAL)?,
            rows: [
                rows(&stats, Family::Jumps)?,
                rows(&stats, Family::Base)?,
                rows(&stats, Family::Bridges)?,
                rows(&stats, Family::Knife)?,
            ],
        })
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    cache: Option<(u64, Result<Snapshot, String>)>,
    family: Family,
    search: String,
    selected: Option<u32>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.cache = Some((save.revision(), Snapshot::read(save)));
        }
        let snapshot = match &self.cache.as_ref().unwrap().1 {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        ui.label(format!(
            "{} of {} stunts completed · {TARGET} for the story checklist",
            snapshot.total.unique, 397
        ));
        let previous_family = self.family;
        studio_ui::tabs(
            ui,
            &mut self.family,
            Family::ALL.map(|family| (family, family.label())),
        );
        if previous_family != self.family {
            self.selected = None;
        }
        let shown = &snapshot.rows[self.family as usize];
        let counts = Counts::from_rows(shown);
        ui.label(format!(
            "{} found · {} completed · {} recorded runs",
            counts.found, counts.unique, counts.times
        ));
        if matches!(self.family, Family::Jumps | Family::Base) {
            let extras = shown.iter().filter(|stunt| stunt.state == 3).count();
            let label = if self.family == Family::Jumps {
                "jump challenges completed"
            } else {
                "par-time flags set"
            };
            ui.weak(format!("{extras} {label}"));
        }

        let mut edit = None;
        ui.collapsing("Saved stunt records", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Find a location, challenge or ID"),
            );
            let query = self.search.trim().to_lowercase();
            let list = egui::ScrollArea::vertical()
                .id_salt("stunts")
                .max_height(235.);
            studio_ui::vice_scroll(ui, list, |ui| {
                for stunt in shown {
                    let ident = format!("{:08X}", stunt.id);
                    let name = IDS.names[&stunt.id].as_str();
                    let challenge = qualifier_name(stunt.id);
                    if !query.is_empty()
                        && !name.to_lowercase().contains(&query)
                        && !ident.to_lowercase().contains(&query)
                        && !challenge.is_some_and(|text| text.to_lowercase().contains(&query))
                    {
                        continue;
                    }
                    let state = match (stunt.state, stunt.found) {
                        (3, _) => "Completed with bonus",
                        (1, _) => "Completed",
                        (_, true) => "Found",
                        _ => "Undiscovered",
                    };
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(self.selected == Some(stunt.id), name)
                            .clicked()
                        {
                            self.selected = Some(stunt.id);
                        }
                        ui.monospace(ident);
                        ui.weak(state);
                    });
                }
            });
            if let Some(stunt) = shown.iter().find(|stunt| Some(stunt.id) == self.selected) {
                ui.separator();
                ui.strong(&IDS.names[&stunt.id]);
                if self.family == Family::Jumps
                    && let Some(challenge) = qualifier_name(stunt.id)
                {
                    ui.label(challenge.strip_prefix("Stunt: ").unwrap_or(challenge));
                }
                if !stunt.found {
                    ui.weak("Discover this location in-game to enable individual edits.");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                stunt.state == 0,
                                egui::Button::new("Complete selected stunt"),
                            )
                            .clicked()
                        {
                            edit = Some((Some(stunt.id), false));
                        }
                        let bonus = match self.family {
                            Family::Jumps => Some("Complete selected jump and challenge"),
                            Family::Base => Some("Complete selected BASE jump and mark par time"),
                            Family::Bridges | Family::Knife => None,
                        };
                        if let Some(label) = bonus
                            && ui
                                .add_enabled(stunt.state < 3, egui::Button::new(label))
                                .clicked()
                        {
                            edit = Some((Some(stunt.id), true));
                        }
                    });
                }
            }
        });
        ui.weak("Completing this category updates its map and checklist. Recorded best runs are preserved.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Complete this stunt category").clicked() {
                edit = Some((None, false));
            }
            let extra = match self.family {
                Family::Jumps => Some("Complete jumps and challenges"),
                Family::Base => Some("Complete BASE jumps and mark par time"),
                Family::Bridges | Family::Knife => None,
            };
            if let Some(label) = extra
                && ui
                    .button(label)
                    .on_hover_text(
                        "Stages the recorded bonus flags. Console behavior still needs testing.",
                    )
                    .clicked()
            {
                edit = Some((None, true));
            }
        });
        if let Some((selected, mark_extra)) = edit {
            match apply(save, self.family, selected, mark_extra) {
                Ok(true) => {
                    let label = selected.map_or(self.family.label(), |id| IDS.names[&id].as_str());
                    self.status = format!("{label} progress staged.");
                    return true;
                }
                Ok(false) => self.status = "The selected progress is already recorded.".into(),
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

    use std::collections::BTreeSet;

    #[test]
    fn stunt_rows_cover_all_groups_and_county_totals() {
        let ids: Vec<_> = Family::ALL.iter().flat_map(|family| family.ids()).collect();
        assert_eq!(ids.len(), 397);
        assert_eq!(ids.into_iter().collect::<BTreeSet<_>>().len(), 397);
        for family in Family::ALL {
            assert_eq!(family.ids().len() as i64, family.bucket().count);
        }
        assert_eq!(IDS.names.len(), 397);
        assert_eq!(IDS.counties.len(), 332);
        for (family, expected) in [
            (Family::Jumps, [55, 17, 13, 16, 29]),
            (Family::Bridges, [67, 35, 32, 17, 51]),
        ] {
            let mut counts = [0; 5];
            for id in family.ids() {
                counts[IDS.counties[id]] += 1;
            }
            assert_eq!(counts, expected);
        }
    }
}
