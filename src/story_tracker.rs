//! Read-only story checklist. Titles come from the game's menus and scripts; the
//! states from its completion log, map flags and objective list.
use crate::{
    save::{Save, game_hash},
    studio_ui::{self as skin, ICE, MUTED, PINK, WHITE},
};
use eframe::egui::{self, RichText};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::LazyLock,
};

const LOG: (u32, &str) = (0x5299e475, "/$0x24d043f2/$0x5299e475/$0x45a134ec/$0x7ed0c5af");
const MAP: (u32, &str) = (0x940e954d, "/$0x7a47cb05/$0x940e954d/$0xe7c7e525");
const GOALS: (u32, &str) = (0x86572177, "/$0x24d043f2/$0x86572177/$0x45a134ec/$0xaf556d70");
const GANGS: (u32, &str) = (0xdee848ca, "/$0x7a47cb05/$0xdee848ca/$0xb411fa7e");
const DONE_FLAG: i64 = 0x80;
const REGROUPING: i64 = 0x400;

struct Entry {
    id: u32,
    category: &'static str,
    label: &'static str,
    note: &'static str,
    /// Other endings or variants of the same entry.
    also: Vec<u32>,
}

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut list: Vec<Entry> = Vec::new();
    let mut also: HashMap<u32, Vec<u32>> = HashMap::new();
    let hex = |s: &str| u32::from_str_radix(s, 16).expect("tracker ID");
    for line in include_str!("../assets/story-tracker.tsv").lines().filter(|l| !l.starts_with('#')) {
        let [id, category, label, note] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("tracker columns") };
        if category == "alt" {
            also.entry(hex(note)).or_default().push(hex(id));
        } else {
            list.push(Entry { id: hex(id), category, label, note, also: vec![] });
        }
    }
    for entry in &mut list {
        entry.also = also.remove(&entry.id).unwrap_or_default();
    }
    assert!(also.is_empty(), "a variant without its entry");
    list
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Done,
    Active,
    Open,
    /// The save says nothing. That is not proof of a missed mission.
    NoRecord,
}

/// The chapter number of a story entry.
fn chapter(e: &Entry) -> Option<u32> {
    (e.category == "Story").then(|| e.note.strip_prefix("Chapter ")?.parse().ok())?
}

struct Tracker {
    /// The furthest chapter with anything done or open.
    reached: u32,
    states: Vec<Option<State>>,
    notes: HashMap<u32, &'static str>,
    story: f32,
    optional: f32,
}

fn rows(save: &Save, (section, path): (u32, &str)) -> Option<Vec<Value>> {
    save.section_json(section).ok()?.pointer(path)?.as_array().cloned()
}
fn key(v: &Value) -> Option<u32> {
    match v.get("$data").unwrap_or(v) {
        Value::String(s) => u32::from_str_radix(s.strip_prefix("0x")?, 16).ok(),
        n => n.as_i64().map(|n| n as u32),
    }
}
/// ID to number. A duplicate or unreadable row makes the whole list unusable.
fn table(rows: Option<Vec<Value>>, id: &str, value: &str) -> Option<HashMap<u32, i64>> {
    let mut map = HashMap::new();
    for row in rows? {
        let k = key(&row[id])?;
        if k != 0 && map.insert(k, row[value].as_i64()?).is_some() {
            return None;
        }
    }
    Some(map)
}

impl Tracker {
    fn read(save: &Save) -> Self {
        let log = table(rows(save, LOG), "$0xea0ddfb4", "$0x56a4ee91").filter(|l| l.values().all(|t| (1..=3).contains(t)));
        let map = table(rows(save, MAP), "$0xacec22be", "$0x56df0684");
        let goals = table(rows(save, GOALS), "$0xe30a73b2", "$0x53261866");
        let gangs = table(rows(save, GANGS), "$0xe30a73b2", "$0x943db143");
        let mut notes = HashMap::new();
        let states = ENTRIES
            .iter()
            .map(|e| {
                if e.category == "Gang places" {
                    return gangs.as_ref().map(|g| match g.get(&e.id) {
                        Some(s) => {
                            if s & REGROUPING != 0 {
                                notes.insert(e.id, "Regrouping after a robbery");
                            }
                            State::Done
                        }
                        None => State::NoRecord,
                    });
                }
                if e.note == "objective" {
                    return goals.as_ref().map(|g| match g.get(&e.id) {
                        Some(3) => State::Done,
                        Some(2) => State::Active,
                        Some(1) => State::Open,
                        _ => State::NoRecord,
                    });
                }
                let (log, map) = (log.as_ref()?, map.as_ref()?);
                let mut ids = std::iter::once(&e.id).chain(&e.also);
                Some(if ids.clone().any(|id| log.contains_key(id) || map.get(id).is_some_and(|f| f & DONE_FLAG != 0)) {
                    State::Done
                } else if ids.any(|id| map.contains_key(id)) {
                    State::Open
                } else {
                    State::NoRecord
                })
            })
            .collect();
        let states: Vec<Option<State>> = states;
        let reached = ENTRIES.iter().zip(&states)
            .filter(|(_, s)| matches!(s, Some(State::Done | State::Active | State::Open)))
            .filter_map(|(e, _)| chapter(e)).max().unwrap_or(1);
        let count = |f: &dyn Fn(i64) -> bool| log.as_ref().map_or(0, |l| l.values().filter(|t| f(**t)).count()) as f32;
        Self {
            states,
            reached,
            notes,
            story: (0.99 * count(&|t| t != 2)).min(100.),
            optional: (0.99 * count(&|t| t == 2)).min(100.),
        }
    }
}

impl Tracker {
    /// A mission still ahead: nothing saved for it, and not in a chapter already behind.
    fn ahead(&self, e: &Entry, s: State) -> bool {
        s == State::NoRecord && chapter(e).is_some_and(|c| c >= self.reached)
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    cache: Option<(u64, Tracker)>,
    category: Option<&'static str>,
    left: bool,
    query: String,
    list: bool,
    /// Bring this card of the path into view.
    aim: Option<usize>,
    placed: Option<u64>,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &Save) {
        if self.cache.as_ref().is_none_or(|c| c.0 != save.revision()) {
            self.cache = Some((save.revision(), Tracker::read(save)));
        }
        let t = &self.cache.as_ref().unwrap().1;
        if t.states.iter().all(Option::is_none) {
            skin::empty(ui, skin::Icon::Checks, "No story records here", "Open a story save to see what's done and what's left.");
            return;
        }
        let mut totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        let mut order = Vec::new();
        for (e, s) in ENTRIES.iter().zip(&t.states) {
            let Some(s) = s else { continue };
            let slot = totals.entry(e.category).or_insert_with(|| {
                order.push(e.category);
                (0, 0)
            });
            slot.1 += 1;
            slot.0 += usize::from(*s == State::Done);
        }
        let category = self.category.filter(|c| totals.contains_key(c)).unwrap_or("Story");
        if let Some(name) = overview(ui, t, &order, &totals, category) {
            self.category = Some(name);
        }
        ui.add_space(10.);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(220.).hint_text("Find a mission or place"));
            ui.checkbox(&mut self.left, "Only what's left");
            skin::spoiler_switch(ui);
            if category == "Story" && self.query.trim().is_empty() {
                ui.add_space(8.);
                skin::segmented(ui, "story-view", &mut self.list, &[(false, "Path"), (true, "List")]);
            }
        });
        ui.add_space(6.);
        let query = self.query.trim().to_lowercase();
        if category == "Story" && query.is_empty() && !self.list {
            if self.placed != Some(save.revision()) {
                self.placed = Some(save.revision());
                self.aim = Some(usize::MAX);
            }
            path(ui, t, self.left, &mut self.aim);
            ui.label(RichText::new("“No record” can also mean the save took another branch of the story.").size(12.5).color(MUTED));
            return;
        }
        let mut heading = "";
        let mut shown = 0;
        let open = skin::spoilers(ui.ctx());
        let mut hidden = 0;
        let mut seen = BTreeSet::new();
        for (e, s) in ENTRIES.iter().zip(&t.states) {
            let Some(s) = s else { continue };
            if (query.is_empty() && e.category != category)
                || (!query.is_empty() && !e.label.to_lowercase().contains(&query))
                || (self.left && *s == State::Done)
            {
                continue;
            }
            if !open && t.ahead(e, *s) {
                hidden += usize::from(category == "Story");
                continue;
            }
            let group = if e.category == "Story" { e.note } else { "" };
            if !group.is_empty() && group != heading {
                heading = group;
                ui.add_space(8.);
                ui.label(RichText::new(group).font(skin::display(16.)).color(WHITE));
            }
            shown += 1;
            let part = if seen.insert(e.label) { String::new() } else { format!("  ·  part {}", ENTRIES.iter().filter(|o| o.label == e.label && o.category == e.category).position(|o| o.id == e.id).unwrap_or(0) + 1) };
            let (mark, color, text) = match (s, e.category) {
                (State::Done, "Gang places") => ("●", ICE, "Found"),
                (State::NoRecord, "Gang places") => ("○", MUTED, "Not found"),
                (State::Done, _) => ("●", ICE, "Done"),
                (State::Active, _) => ("●", PINK, "In progress"),
                (State::Open, _) => ("●", PINK, "Open"),
                (State::NoRecord, _) if e.note == "objective" => ("○", MUTED, "Not started"),
                (State::NoRecord, _) => ("○", MUTED, "No record"),
            };
            skin::status_row(ui, mark == "●", color, &format!("{}{part}", e.label), t.notes.get(&e.id).copied().unwrap_or(text));
        }
        if hidden > 0 && query.is_empty() {
            ui.add_space(8.);
            ui.label(RichText::new(format!("{hidden} missions still ahead. Their names are hidden.")).color(MUTED));
        } else if shown == 0 {
            ui.label(RichText::new(if query.is_empty() { "All done here." } else { "Nothing by that name." }).color(MUTED));
        }
        if category == "Story" && query.is_empty() {
            ui.add_space(6.);
            ui.label(RichText::new("“No record” can also mean the save took another branch of the story.").size(12.5).color(MUTED));
        }
    }
}

// ---------------------------------------------------------------- homes

const PLACES: (u32, &str) = (0xe576e2f2, "/$0x7a47cb05/$0xe576e2f2/$0xb75e2e50");
const HOMES: [(&str, u32); 5] = [
    ("Jason's Keys house", 0x4fdf20e8),
    ("Port Gellhorn motel", 0x25dab739),
    ("Bayside apartment", 0x33d5374f),
    ("Y Hotel", 0x23901020),
    ("Pegassi Residences", 0xe8e19f36),
];
/// Prices in the game's property catalogue.
const PRICES: [(u32, u32); 13] = [
    (0x1d285cdb, 30000), (0x1d2920c4, 42500), (0x25797657, 50000), (0x3a65e599, 5300), (0x3ce76600, 5000),
    (0x4035403b, 30000), (0x4b6dc92f, 21000), (0x54b80379, 4400), (0x6b73f22b, 5000), (0x7223969a, 27000),
    (0x846ae545, 9500), (0xba1ca319, 5700), (0xd11302f8, 15000),
];
static GARAGES: LazyLock<BTreeMap<u32, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/garage-property-titles.json")).expect("garage titles"));

struct Places {
    homes: Option<HashMap<u32, i64>>,
    owned: Option<BTreeSet<u32>>,
}

impl Places {
    fn read(save: &Save) -> Self {
        let homes = rows(save, PLACES).and_then(|rows| {
            rows.iter().map(|r| Some((key(&r["$key"])?, r["$0x67d26872"].as_i64()?))).collect()
        });
        let owned = save.section_json(0xd3f59a5e).ok().and_then(|doc| {
            let mut owned = BTreeSet::new();
            let slot = game_hash("slotid_property");
            for inventory in doc.pointer("/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41")?.as_array()? {
                let main = &inventory["$0xfc8f2620"];
                let column = |k: &str| main[k].as_array().or_else(|| main[k]["$data"].as_array());
                let (Some(items), Some(slots)) = (column("$0xbe8e255c"), column("$0x12ae4287")) else { continue };
                owned.extend(items.iter().zip(slots).filter(|(_, s)| key(s) == Some(slot)).filter_map(|(i, _)| key(i)));
            }
            Some(owned)
        });
        Self { homes, owned }
    }
}

#[derive(Default)]
pub(crate) struct HomesPanel {
    cache: Option<(u64, Places)>,
}

impl HomesPanel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &Save) {
        if self.cache.as_ref().is_none_or(|c| c.0 != save.revision()) {
            self.cache = Some((save.revision(), Places::read(save)));
        }
        let places = &self.cache.as_ref().unwrap().1;
        let line = |ui: &mut egui::Ui, on: bool, name: &str, text: &str| {
            skin::status_row(ui, on, if on { ICE } else { MUTED }, name, text);
        };
        if let Some(homes) = &places.homes {
            skin::group(ui, "Homes", |ui| {
                for (name, id) in HOMES {
                    let (on, text) = match homes.get(&id) {
                        Some(1) => (true, "Current home"),
                        Some(_) => (false, "Former home"),
                        None => (false, "Not reached yet"),
                    };
                    line(ui, on, name, text);
                }
                ui.label(RichText::new("The story moves Jason and Lucia from home to home. It decides which door opens, so there's nothing to unlock here.").size(12.5).color(MUTED));
            });
        }
        if let Some(owned) = &places.owned {
            let mut garages: Vec<_> = GARAGES.iter().collect();
            garages.sort_by_key(|(id, name)| (!owned.contains(id), name.as_str()));
            let mine = garages.iter().filter(|(id, _)| owned.contains(id)).count();
            skin::group(ui, &format!("Garages  ·  {mine} of {}", garages.len()), |ui| {
                for (id, name) in garages {
                    let price = PRICES.iter().find(|p| p.0 == *id).map(|p| p.1);
                    let text = match (owned.contains(id), price) {
                        (true, _) => "Owned".to_owned(),
                        (_, Some(p)) => format!("Not owned  ·  ${},{:03}", p / 1000, p % 1000),
                        _ => "Not owned".to_owned(),
                    };
                    line(ui, owned.contains(id), name, &text);
                }
            });
        }
        if places.homes.is_none() && places.owned.is_none() {
            skin::empty(ui, skin::Icon::Globe, "No property records here", "Open a story save to see homes and garages.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_story_path_never_paints_a_mission_that_is_still_ahead() {
        let save = Save::load(include_bytes!("../fixtures/story-sample.jsav")).unwrap();
        let t = Tracker::read(&save);
        let ahead: BTreeSet<_> = ENTRIES.iter().zip(&t.states).filter(|(e, s)| s.is_some_and(|s| t.ahead(e, s))).map(|(e, _)| e.label).collect();
        let known: BTreeSet<_> = ENTRIES.iter().zip(&t.states).filter(|(e, s)| s.is_some_and(|s| !t.ahead(e, s))).map(|(e, _)| e.label).collect();
        let secret: Vec<_> = ahead.difference(&known).collect();
        assert!(secret.len() > 5);
        let ctx = egui::Context::default();
        skin::configure(&ctx);
        let mut words = String::new();
        // Walk the whole row, a screen at a time.
        for n in 0..ENTRIES.iter().filter(|e| e.category == "Story").count() {
            let mut aim = Some(n);
            for pass in 0..2 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 500.))), time: Some(n as f64 * 4. + pass as f64 * 2.), ..Default::default() };
                let out = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| path(ui, &t, false, &mut aim)); });
                for shape in out.shapes {
                    if let egui::Shape::Text(text) = shape.shape { words.push_str(text.galley.text()); words.push('\n'); }
                }
            }
        }
        assert!(words.contains("Prologue") && words.contains("still ahead"));
        for name in secret {
            assert!(!words.lines().any(|line| line == *name), "{name} was shown");
        }
    }

    use serde_json::json;

    fn story(log: Value, map: Value, goals: Value, gangs: Value, places: Value) -> Save {
        let nest = |path: &str, rows: Value| {
            let mut doc = rows;
            for k in path.split('/').skip(1).collect::<Vec<_>>().into_iter().rev() {
                doc = json!({ k: doc });
            }
            serde_json::to_vec(&doc).unwrap()
        };
        let base = Save::load(include_bytes!("../fixtures/character-story.jsav")).unwrap();
        let taken: BTreeSet<_> = base.section_bodies().map(|s| s.0).collect();
        let extra = [(LOG, log), (MAP, map), (GOALS, goals), (GANGS, gangs), (PLACES, places)];
        assert!(extra.iter().all(|((id, _), _)| !taken.contains(id)));
        crate::save::with_extra_sections(&base, extra.into_iter().map(|((id, path), v)| (id, nest(path, v))).collect())
    }
    fn data(id: u32) -> Value {
        json!({"$data": format!("0x{id:08x}")})
    }
    fn state(t: &Tracker, label: &str) -> State {
        t.states[ENTRIES.iter().position(|e| e.label == label).unwrap()].unwrap()
    }

    #[test]
    fn the_table_is_complete_and_unambiguous() {
        let mut ids = BTreeSet::new();
        for e in ENTRIES.iter() {
            assert!(!e.label.is_empty());
            for id in std::iter::once(&e.id).chain(&e.also) {
                assert!(ids.insert(*id), "{id:08x}");
            }
        }
        assert_eq!(ENTRIES.iter().filter(|e| e.category == "Story").count(), 97);
        assert!(PRICES.iter().all(|(id, _)| GARAGES.contains_key(id)));
    }

    #[test]
    fn states_follow_the_log_first_then_the_map() {
        let chase = 0x03da4607u32;
        let log = |id: u32, kind: i64| json!({"$0xea0ddfb4": data(id), "$0x56a4ee91": kind});
        let flag = |id: u32, f: i64| json!({"$0xacec22be": data(id), "$0x56df0684": f});
        let read = |l: Value, m: Value| Tracker::read(&story(l, m, json!([]), json!([]), json!([])));
        assert_eq!(state(&read(json!([log(chase, 1)]), json!([])), "Gone Fishing"), State::Done);
        assert_eq!(state(&read(json!([]), json!([flag(chase, 320)])), "Gone Fishing"), State::Open);
        assert_eq!(state(&read(json!([]), json!([flag(chase, 384)])), "Gone Fishing"), State::Done);
        assert_eq!(state(&read(json!([]), json!([])), "Gone Fishing"), State::NoRecord);
        let home = ENTRIES.iter().find(|e| e.label == "Coming Home").unwrap();
        let t = read(json!([log(*home.also.first().unwrap(), 1)]), json!([]));
        assert_eq!(state(&t, "Coming Home"), State::Done, "a branch counts for its mission");
        let many: Vec<_> = (0..17u32).map(|i| log(i + 1, if i < 10 { 1 } else if i < 12 { 3 } else { 2 })).collect();
        let t = read(json!(many), json!([]));
        assert!((t.story - 11.88).abs() < 0.001 && (t.optional - 4.95).abs() < 0.001);
        // An unknown type or a duplicate hides the group instead of guessing.
        for bad in [json!([log(chase, 9)]), json!([log(chase, 1), log(chase, 1)])] {
            let t = read(bad, json!([]));
            assert_eq!(t.states[ENTRIES.iter().position(|e| e.label == "Gone Fishing").unwrap()], None);
        }
    }

    #[test]
    fn names_ahead_of_the_save_stay_hidden() {
        let entry = |c: &str, n: usize| ENTRIES.iter().filter(|e| e.note == c).nth(n).unwrap();
        let done = |e: &Entry| json!({"$0xea0ddfb4": data(e.id), "$0x56a4ee91": 1});
        let t = Tracker::read(&story(json!([done(entry("Chapter 3", 0))]), json!([]), json!([]), json!([]), json!([])));
        assert_eq!(t.reached, 3);
        // A gap in an earlier chapter is shown; the rest of this one and later ones aren't.
        assert!(!t.ahead(entry("Chapter 2", 1), State::NoRecord));
        assert!(t.ahead(entry("Chapter 3", 1), State::NoRecord) && t.ahead(entry("Chapter 4", 0), State::NoRecord));
        assert!(!t.ahead(entry("Chapter 3", 0), State::Done) && !t.ahead(entry("Chapter 3", 1), State::Open));
        let side = ENTRIES.iter().find(|e| e.category != "Story").unwrap();
        assert!(!t.ahead(side, State::NoRecord));
    }

    #[test]
    fn objectives_gangs_and_homes_read_their_own_lists() {
        let goal = ENTRIES.iter().find(|e| e.note == "objective").unwrap();
        let gang = ENTRIES.iter().find(|e| e.category == "Gang places").unwrap();
        let save = story(
            json!([]), json!([]),
            json!([{"$0xe30a73b2": data(goal.id), "$0x53261866": 2}]),
            json!([{"$0xe30a73b2": gang.id as i32, "$0x943db143": 3262}]),
            json!([{"$key": "0x33d5374f", "$0x67d26872": 1, "$0x8c060170": 1}, {"$key": "0x4fdf20e8", "$0x67d26872": 0, "$0x8c060170": 1}]),
        );
        let t = Tracker::read(&save);
        let at = |id| ENTRIES.iter().position(|e| e.id == id).unwrap();
        assert_eq!(t.states[at(goal.id)], Some(State::Active));
        assert_eq!((t.states[at(gang.id)], t.notes.get(&gang.id)), (Some(State::Done), Some(&"Regrouping after a robbery")));
        let homes = Places::read(&save).homes.unwrap();
        assert_eq!((homes.get(&0x33d5374f), homes.get(&0x4fdf20e8), homes.get(&0x23901020)), (Some(&1), Some(&0), None));
    }

    #[test]
    #[ignore = "local story slots"]
    fn story_slots_have_sensible_progress() {
        let mut story = Vec::new();
        for (name, save) in crate::character::physique_story_slots() {
            let t = Tracker::read(&save);
            assert!(t.states.iter().all(Option::is_some), "{name}");
            let places = Places::read(&save);
            assert_eq!(places.homes.unwrap().iter().filter(|(id, f)| HOMES.iter().any(|h| h.1 == **id) && **f == 1).count(), 1, "{name}: one current home");
            let done = t.states.iter().filter(|s| **s == Some(State::Done)).count();
            println!("{name}: story {:.0}% optional {:.0}% done {done} garages {}", t.story, t.optional, places.owned.unwrap().iter().filter(|i| GARAGES.contains_key(i)).count());
            story.push(t.story);
        }
        println!("verified {} slots", story.len());
    }
}

// ---------------------------------------------------------------- the story as a path

/// The story ring with a tile for every kind of activity. Returns the one clicked.
fn overview(ui: &mut egui::Ui, t: &Tracker, order: &[&'static str], totals: &BTreeMap<&str, (usize, usize)>, category: &str) -> Option<&'static str> {
    use egui::{Align2, FontId, Sense, Stroke, StrokeKind, vec2};
    let mut picked = None;
    let ctx = ui.ctx().clone();
    ui.horizontal_top(|ui| {
        let (r, response) = ui.allocate_exact_size(vec2(164., 188.), Sense::hover());
        let c = r.min + vec2(78., 80.);
        let story = skin::counted(&ctx, ui.id().with("story-share"), f64::from(t.story)) as f32;
        skin::dial(ui.painter(), c, 66., 13., story / 100.);
        ui.painter().text(c - vec2(0., 7.), Align2::CENTER_CENTER, format!("{story:.0}%"), skin::display(34.), WHITE);
        ui.painter().text(c + vec2(0., 20.), Align2::CENTER_CENTER, "Story", FontId::proportional(13.5), MUTED);
        ui.painter().text(pos(c, 98.), Align2::CENTER_CENTER, format!("Optional {:.0}%", t.optional), skin::display(14.), ICE);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, true, format!("Story {:.0}%, optional {:.0}%", t.story, t.optional)));
        ui.add_space(14.);
        ui.vertical(|ui| {
            let gap = 8.;
            let across = ((ui.available_width() + gap) / 190.).floor().clamp(1., 6.) as usize;
            let size = vec2((ui.available_width() + gap) / across as f32 - gap, 54.);
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for row in order.chunks(across) {
                ui.horizontal(|ui| {
                    for name in row {
                        let (done, all) = totals[name];
                        let (r, response) = ui.allocate_exact_size(size, Sense::click());
                        let on = category == *name;
                        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *name));
                        let lit = skin::glow(&ctx, response.id, response.hovered() || response.has_focus());
                        let p = ui.painter_at(r);
                        p.rect(r, 12, if on { skin::ACTIVE } else { egui::Color32::from_rgb(17, 25, 41).lerp_to_gamma(skin::HOVER, lit) },
                            Stroke::new(1., if on { ICE } else { skin::EDGE.lerp_to_gamma(ICE, lit) }), StrokeKind::Inside);
                        let share = skin::counted(&ctx, response.id.with("share"), 100. * done as f64 / all.max(1) as f64) as f32 / 100.;
                        skin::dial(&p, r.left_center() + vec2(28., 0.), 16.5, 5., share);
                        let mut job = egui::text::LayoutJob::simple_singleline((*name).into(), skin::display(13.5), WHITE);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 64.);
                        let text = p.layout_job(job);
                        p.galley(r.left_center() + vec2(56., -text.size().y - 0.5), text, WHITE);
                        p.text(r.left_center() + vec2(56., 2.), Align2::LEFT_TOP, format!("{done} of {all}"), FontId::proportional(12.5), MUTED);
                        if response.on_hover_text(*name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            picked = Some(*name);
                        }
                    }
                });
            }
        });
    });
    picked
}

fn pos(c: egui::Pos2, down: f32) -> egui::Pos2 {
    c + egui::vec2(0., down)
}

/// Every mission in order on one line, with the game's picture where this PC has it.
/// Missions the save hasn't reached are only counted.
fn path(ui: &mut egui::Ui, t: &Tracker, left: bool, aim: &mut Option<usize>) {
    use egui::{Align2, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
    const CARD: egui::Vec2 = vec2(226., 142.);
    const STEP: f32 = 242.;
    const LOW: f32 = 46.;
    let spoilers = skin::spoilers(ui.ctx());
    let mut ahead = 0;
    let mut stops: Vec<(&Entry, State)> = Vec::new();
    for (e, s) in ENTRIES.iter().zip(&t.states) {
        let Some(s) = s.filter(|_| e.category == "Story") else { continue };
        if left && s == State::Done {
            continue;
        }
        if !spoilers && t.ahead(e, s) {
            ahead += 1;
        } else {
            stops.push((e, s));
        }
    }
    let ghosts = ahead.min(3);
    let last = stops.iter().rposition(|(_, s)| *s != State::NoRecord);
    let height = 30. + CARD.y + LOW + 44.;
    let width = (stops.len() + ghosts) as f32 * STEP + 8.;
    let view = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id("story-path");
    let far = (width - view.width()).max(0.);
    let offset = |n: usize| (n as f32 * STEP - view.width() * 0.5 + CARD.x * 0.5).clamp(0., far);
    // The page keeps its own offset, so a jump can glide like everything else here.
    let mut target: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(0.);
    if let Some(n) = aim.take() {
        target = offset(if n == usize::MAX { last.unwrap_or(0) } else { n });
    }
    let hit = ui.interact(view, id.with("drag"), Sense::click_and_drag());
    let mut free = hit.dragged();
    if hit.dragged() {
        target -= hit.drag_delta().x;
    }
    if hit.contains_pointer() {
        let wheel = ui.input(|i| i.raw_scroll_delta.x + if i.modifiers.shift { i.raw_scroll_delta.y } else { 0. });
        if wheel != 0. {
            target -= wheel;
            free = true;
        }
    }
    let (_, _) = ui.allocate_exact_size(view.size(), Sense::hover());
    if !ui.is_rect_visible(view) {
        return;
    }
    let page = (view.width() / STEP).floor().max(1.) * STEP;
    for (side, name) in [(-1., "Earlier missions"), (1., "Later missions")] {
        let room = if side < 0. { target > 1. } else { target < far - 1. };
        let c = pos2(if side < 0. { view.left() + 22. } else { view.right() - 22. }, view.top() + 30. + CARD.y * 0.5 + LOW * 0.5);
        let button = ui.interact(Rect::from_center_size(c, vec2(40., 40.)), id.with(name), if room { Sense::click() } else { Sense::hover() });
        button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, room, name));
        if button.clicked() {
            target += side * page;
        }
    }
    target = target.clamp(0., far);
    let slide = id.with("slide");
    let at = if free {
        ctx.data_mut(|d| d.insert_temp(slide, (target, target, f64::MIN)));
        target
    } else {
        skin::glide(&ctx, slide, target, 0.55)
    };
    ctx.data_mut(|d| d.insert_temp(id, target));

    let p = ui.painter_at(view);
    let origin = pos2(view.left() - at + 2., view.top());
    let line = view.top() + 30. + CARD.y + LOW + 22.;
    let grow = skin::entrance(&ctx, id.with("grow"), 1.3);
    let end = origin.x + (stops.len() + ghosts) as f32 * STEP - 16.;
    p.rect_filled(Rect::from_min_max(pos2(origin.x, line - 2.5), pos2(end, line + 2.5)), 2.5, egui::Color32::from_rgb(38, 50, 72));
    if let Some(n) = last.filter(|_| !left) {
        let tip = origin.x + (n as f32 * STEP + CARD.x * 0.5) * grow;
        let from = origin.x.max(view.left() - 40.);
        if tip > from {
            p.add(skin::gradient_box(Rect::from_min_max(pos2(from, line - 2.5), pos2(tip, line + 2.5)), 2.5));
        }
    }
    let now = |n: usize| skin::entrance(&ctx, id.with(("card", n)), 0.5);
    let mut heading = "";
    for (n, (e, s)) in stops.iter().enumerate() {
        let x = origin.x + n as f32 * STEP;
        if e.note != heading {
            heading = e.note;
            p.text(pos2(x, view.top()), Align2::LEFT_TOP, heading, skin::display(17.), WHITE);
        }
        if x + CARD.x < view.left() - 60. || x > view.right() + 60. {
            continue;
        }
        let come = now(n);
        let r = Rect::from_min_size(pos2(x, view.top() + 30. + if n % 2 == 1 { LOW } else { 0. } + 18. * (1. - come)), CARD);
        let part = stops.iter().filter(|(o, _)| o.label == e.label).count() > 1;
        let number = if part { format!("  ·  part {}", stops[..=n].iter().filter(|(o, _)| o.label == e.label).count()) } else { String::new() };
        let (text, color) = match s {
            State::Done => ("Done", ICE),
            State::Active => ("In progress", PINK),
            State::Open => ("Open", PINK),
            State::NoRecord => ("No record", MUTED),
        };
        let card = ui.interact(r.intersect(view), id.with(("stop", n)), Sense::hover());
        card.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{}{number}, {text}", e.label)));
        let lit = skin::glow(&ctx, card.id, card.hovered());
        let r = r.translate(vec2(0., if skin::still(&ctx) { 0. } else { -4. * lit }));
        let mut p = p.clone();
        p.multiply_opacity(come);
        let have = *s != State::NoRecord || spoilers;
        p.rect_filled(r, 12, egui::Color32::from_rgb(24, 34, 53));
        match skin::mission_art(&ctx, e.label).filter(|_| have && !skin::focus_mode(&ctx)) {
            Some(tex) => {
                let light = if *s == State::NoRecord { 0.35 } else { 0.9 + 0.1 * lit };
                skin::tile_photo(&p, r, 12., &tex, skin::cover_uv(r.size(), &tex, pos2(0.5, 0.45), 1. + 0.06 * lit), |_| light);
                skin::shade_card(&p, r.expand(0.4), 12., 0.6, 225);
            }
            None => skin::icon_sized(&p, r.center() - vec2(0., 14.), skin::Icon::Checks, ICE.gamma_multiply(0.45), 1.6),
        }
        p.rect_stroke(r, 12, Stroke::new(1.2, if *s == State::Done { skin::EDGE.lerp_to_gamma(ICE, lit) } else if *s == State::NoRecord { skin::EDGE } else { PINK }), StrokeKind::Inside);
        let mut job = egui::text::LayoutJob::simple_singleline(format!("{}{number}", e.label), skin::display(15.), WHITE);
        job.wrap = egui::text::TextWrapping::truncate_at_width(CARD.x - 28.);
        let title = p.layout_job(job);
        p.text(r.left_bottom() + vec2(14., -10.), Align2::LEFT_BOTTOM, text, FontId::proportional(12.5), color);
        p.galley(r.left_bottom() + vec2(14., -27. - title.size().y), title, WHITE);
        if *s == State::Done {
            let c = r.right_top() + vec2(-20., 20.);
            p.circle_filled(c, 12.5 * come, egui::Color32::from_rgb(125, 240, 178));
            skin::icon_sized(&p, c, skin::Icon::Tick, egui::Color32::from_rgb(8, 28, 18), 0.95);
        }
        let dot = pos2(x + CARD.x * 0.5, line);
        p.circle(dot, 8., crate::ocean::NIGHT, Stroke::new(3.5, if *s == State::Done { skin::SKY } else { color }));
        card.on_hover_text(format!("{}{number} · {text}", e.label));
    }
    for g in 0..ghosts {
        let n = stops.len() + g;
        let r = Rect::from_min_size(pos2(origin.x + n as f32 * STEP, view.top() + 30. + if n % 2 == 1 { LOW } else { 0. }), CARD);
        if r.left() > view.right() {
            break;
        }
        p.rect(r, 12, egui::Color32::from_rgb(16, 23, 37), Stroke::new(1.2, egui::Color32::from_rgb(45, 58, 82)), StrokeKind::Inside);
        skin::icon_sized(&p, r.center() - vec2(0., 8.), skin::Icon::Lock, MUTED.gamma_multiply(0.6), 1.5);
        if g + 1 == ghosts {
            p.text(r.center_bottom() - vec2(0., 16.), Align2::CENTER_BOTTOM, format!("{ahead} still ahead"), FontId::proportional(13.), MUTED);
        }
        p.circle(pos2(r.center().x, line), 7., crate::ocean::NIGHT, Stroke::new(3., egui::Color32::from_rgb(45, 58, 82)));
    }
    if stops.is_empty() && ghosts == 0 {
        p.text(view.center(), Align2::CENTER_CENTER, "All done here.", skin::display(18.), MUTED);
    }
    // Arrows on top, over a soft edge.
    for (side, name) in [(-1., "Earlier missions"), (1., "Later missions")] {
        let room = if side < 0. { target > 1. } else { target < far - 1. };
        if !room {
            continue;
        }
        let edge = if side < 0. { view.left() } else { view.right() };
        let mut mesh = egui::Mesh::default();
        for (x, a) in [(edge, 220), (edge - side * 74., 0)] {
            for y in [view.top() + 26., view.bottom()] {
                mesh.colored_vertex(pos2(x, y), egui::Color32::from_rgba_unmultiplied(11, 14, 24, a));
            }
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(mesh);
        let c = pos2(edge - side * 22., view.top() + 30. + CARD.y * 0.5 + LOW * 0.5);
        let hot = ctx.read_response(id.with(name)).is_some_and(|r| r.hovered() || r.has_focus());
        let lit = skin::glow(&ctx, id.with((name, "lit")), hot);
        p.circle(c, 18., skin::ACTIVE.lerp_to_gamma(ICE, 0.25 * lit), Stroke::new(1.2, ICE.gamma_multiply(0.6 + 0.4 * lit)));
        let k = side * 4.;
        p.add(egui::Shape::line(vec![c + vec2(-k * 0.6, -6.), c + vec2(k * 0.9, 0.), c + vec2(-k * 0.6, 6.)], Stroke::new(2., WHITE)));
    }
}
