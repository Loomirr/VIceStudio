// Progress fields and the menu catalog use native progress text and flags.
use crate::save::Save;
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Cheat(String, u32, u32, Vec<String>);
static CATALOGUE: LazyLock<Vec<Cheat>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/story-cheats.json"))
        .expect("bundled cheat catalogue")
});
const SECTION: u32 = 0x3000010d;
const MARKER: u32 = 0xca39875f;
const ROOT: &str = "/$0x7a47cb05/$0x3000010d/$0x0d01aa6b";
const SET: &str = "$0xe3232852";
const ROWS: &str = "$0x272d68ad";
const ID: &str = "$0xb96168ee";
const DONE: &str = "$0x5b6d61b8";
const PARAM: &str = "$0xb7440b46";
const IDS: &str = "$0xc17a88eb";
const STATES: &str = "$0xd681b464";
const LAYOUT: &str = "This slot has an unrecognized cheat table.";
const RADIO: u32 = 0x1ed95b5e;
const TRACKS: &str = "/$0x24d043f2/$0x1ed95b5e/$0x45a134ec/$0xbc15b440";
const ON: &str = "$0xfc48fc80";
const VCRR: u32 = 0xa7e557a1;
const SOCIAL: u32 = 0x557e6aef;
const POSTS: &str = "/$0x24d043f2/$0x557e6aef/$0x45a134ec/$0x480afae2";
const POST_ID: &str = "$0x08a36043";
const POST_FLAGS: &str = "$0x56350faf";
const GROTTI_ANNOUNCEMENT: u32 = 0x5f5eeb7e;
// Not yet seen in a game-written save. It only blocks the action, never enables it.
const GROTTI_CLOSING_POST: u32 = 0x7ee3eb93;
const LUCIA_OPENED: u32 = 1;
const EITHER_OPENED: u32 = LUCIA_OPENED | (1 << 16);

fn hash(value: &Value) -> Option<u32> {
    let text = value.get("$data")?.as_str()?.strip_prefix("0x")?;
    if text.len() != 8 {
        return None;
    }
    u32::from_str_radix(text, 16).ok()
}

pub(crate) type IntegerChanges = BTreeMap<(u32, u32, u32), (i64, i64)>;

pub(crate) fn mirror_integer_stats(
    save: &mut Save,
    changed: &IntegerChanges,
) -> Result<(), String> {
    if changed.is_empty() || save.section_bytes(SECTION).is_none() {
        return Ok(());
    }
    let doc = save.section_json(SECTION)?;
    let sets = doc
        .pointer(ROOT)
        .and_then(Value::as_array)
        .ok_or("Unsupported challenge tracker sets.")?;
    let score = &format!("$0x{:08x}", crate::save::game_hash("score"));
    let source = &format!("$0x{:08x}", crate::save::game_hash("sourceId"));
    let children = &format!("$0x{:08x}", crate::save::game_hash("saveParams"));
    let ids = ["BaseId", "ItemId", "Scope"]
        .map(|name| format!("$0x{:08x}", crate::save::game_hash(name)));
    let mut pending = Vec::new();
    for (set, info) in sets.iter().enumerate() {
        let rows = info[ROWS]
            .as_array()
            .ok_or("Unsupported challenge tracker rows.")?;
        for (index, row) in rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row[DONE] == false)
        {
            pending.push((format!("{ROOT}/{set}/{ROWS}/{index}/{PARAM}"), &row[PARAM]));
        }
    }
    let mut edits = Vec::new();
    while let Some((path, value)) = pending.pop() {
        if let Some(nested) = value[children].as_array() {
            pending.extend(
                nested
                    .iter()
                    .enumerate()
                    .map(|(i, node)| (format!("{path}/{children}/{i}"), node)),
            );
        }
        let identity = ids.each_ref().map(|id| hash(&value[source][id]));
        if let [Some(base), Some(item), Some(scope)] = identity
            && let Some(&(old, new)) = changed.get(&(base, item, scope))
            && value[score].as_i64() == Some(old)
        {
            edits.push((format!("{path}/{score}"), json!(new)));
        }
    }
    if edits.is_empty() {
        return Ok(());
    }
    save.patch_sections(BTreeMap::from([(SECTION, edits)]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GrottiCollab {
    Absent,
    Closed,
    Opened,
    Unopened { index: usize, flags: u32 },
}

impl GrottiCollab {
    fn read(save: &Save) -> Result<Self, String> {
        let social = save.section_json(SOCIAL)?;
        let posts = social
            .pointer(POSTS)
            .and_then(Value::as_array)
            .ok_or("The Snapmatic post table was not recognized in this save.")?;
        let mut announcement = None;
        let mut closed = false;
        for (index, post) in posts.iter().enumerate() {
            let id = post.get(POST_ID).and_then(hash);
            if id == Some(GROTTI_CLOSING_POST) {
                closed = true;
            }
            if id == Some(GROTTI_ANNOUNCEMENT) {
                let flags = post
                    .get(POST_FLAGS)
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok())
                    .ok_or("The Grotti announcement has unrecognized post flags.")?;
                if announcement.replace((index, flags)).is_some() {
                    return Err("This save contains duplicate Grotti announcements.".into());
                }
            }
        }
        Ok(match announcement {
            _ if closed => Self::Closed,
            None => Self::Absent,
            Some((_, flags)) if flags & EITHER_OPENED != 0 => Self::Opened,
            Some((index, flags)) => Self::Unopened { index, flags },
        })
    }

    fn reoffer(save: &mut Save) -> Result<bool, String> {
        let Self::Unopened { index, flags } = Self::read(save)? else {
            return Ok(false);
        };
        let flag_path = format!("{POSTS}/{index}/{POST_FLAGS}");
        let mut edited = save.clone();
        edited.patch_sections(BTreeMap::from([(
            SOCIAL,
            vec![(flag_path, json!(flags | LUCIA_OPENED))],
        )]))?;
        if Self::read(&edited)? != Self::Opened {
            return Err("VIce could not verify the staged Grotti announcement edit.".into());
        }
        *save = edited;
        Ok(true)
    }
}

fn typed<'a>(value: &'a Value, kind: &str) -> Result<&'a [Value], String> {
    let fields = value.as_object().ok_or(LAYOUT)?;
    if fields.get("$content").and_then(Value::as_str) != Some(kind)
        || fields.keys().any(|k| k != "$data" && k != "$content")
    {
        return Err(LAYOUT.into());
    }
    match fields.get("$data") {
        None => Ok(&[]),
        Some(data) => data
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| LAYOUT.into()),
    }
}

struct Location {
    section: u32,
    index: usize,
    state: u8,
}
struct Table {
    states: BTreeMap<u32, Location>,
    trackers: BTreeMap<u32, (String, bool)>,
}

fn read_states(save: &Save, wanted: &BTreeSet<u32>) -> Result<BTreeMap<u32, Location>, String> {
    let mut states = BTreeMap::new();
    for (section, raw) in save.section_bodies() {
        let counts = [IDS, STATES].map(|key| {
            let token = format!("\"{key}\"");
            raw.windows(token.len())
                .filter(|s| *s == token.as_bytes())
                .count()
        });
        if counts == [0, 0] {
            continue;
        }
        if counts != [1, 1] || section == SECTION {
            return Err(LAYOUT.into());
        }
        let doc = save.section_json(section)?;
        let root = doc
            .pointer(&format!("/$0x7a47cb05/$0x{section:08x}"))
            .ok_or(LAYOUT)?;
        let ids = typed(&root[IDS], "int_array")?;
        let flags = typed(&root[STATES], "char_array")?;
        if ids.len() != flags.len() {
            return Err(LAYOUT.into());
        }
        for (index, (id, state)) in ids.iter().zip(flags).enumerate() {
            let n = id
                .as_i64()
                .filter(|n| (i32::MIN as i64..=u32::MAX as i64).contains(n))
                .ok_or(LAYOUT)? as u32;
            if wanted.contains(&n) {
                let state = state
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or(LAYOUT)?;
                if states
                    .insert(
                        n,
                        Location {
                            section,
                            index,
                            state,
                        },
                    )
                    .is_some()
                {
                    return Err(LAYOUT.into());
                }
            }
        }
    }
    Ok(states)
}

#[derive(Deserialize)]
struct Activity(u32, String, String);
static ACTIVITIES: LazyLock<Vec<Activity>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/activity-menus.json"))
        .expect("bundled activity list")
});
fn activity_states(save: &Save) -> Result<BTreeMap<u32, Location>, String> {
    read_states(save, &ACTIVITIES.iter().map(|a| a.0).collect())
}
fn unlock_activities(save: &mut Save, ids: &[u32]) -> Result<bool, String> {
    let before = activity_states(save)?;
    let selected: BTreeSet<_> = ids.iter().copied().collect();
    let mut ops: BTreeMap<u32, Vec<(String, Value)>> = BTreeMap::new();
    for id in &selected {
        let loc = before
            .get(id)
            .ok_or("This activity is absent from the selected slot.")?;
        if loc.state & 2 == 0 {
            ops.entry(loc.section).or_default().push((
                format!(
                    "/$0x7a47cb05/$0x{:08x}/{STATES}/$data/{}",
                    loc.section, loc.index
                ),
                json!(loc.state | 2),
            ));
        }
    }
    if ops.is_empty() {
        return Ok(false);
    }
    let mut next = save.clone();
    next.patch_sections(ops)?;
    let after = activity_states(&next)?;
    for (id, loc) in before {
        let value = if selected.contains(&id) {
            loc.state | 2
        } else {
            loc.state
        };
        if after.get(&id).map(|s| s.state) != Some(value) {
            return Err("Activity unlock failed read-back.".into());
        }
    }
    *save = next;
    Ok(true)
}

impl Table {
    fn read(save: &Save) -> Result<Self, String> {
        let mut wanted: BTreeSet<_> = CATALOGUE.iter().map(|c| c.1).collect();
        wanted.insert(MARKER);
        let states = read_states(save, &wanted)?;
        if states.keys().copied().collect::<BTreeSet<_>>() != wanted {
            return Err(LAYOUT.into());
        }
        let doc = save.section_json(SECTION)?;
        let sets = doc.pointer(ROOT).and_then(Value::as_array).ok_or(LAYOUT)?;
        let mut sets = sets
            .iter()
            .enumerate()
            .filter(|(_, v)| hash(&v[SET]) == Some(0xd6d53427));
        let (i, set) = sets.next().ok_or(LAYOUT)?;
        if sets.next().is_some() {
            return Err(LAYOUT.into());
        }
        let mut trackers = BTreeMap::new();
        for (j, row) in set[ROWS].as_array().ok_or(LAYOUT)?.iter().enumerate() {
            let obj = row.as_object().ok_or(LAYOUT)?;
            if obj.len() != 4 || !obj.contains_key("$type") || !row[PARAM].is_object() {
                return Err(LAYOUT.into());
            }
            let id = hash(&row[ID]).ok_or(LAYOUT)?;
            let done = row[DONE].as_bool().ok_or(LAYOUT)?;
            if trackers
                .insert(id, (format!("{ROOT}/{i}/{ROWS}/{j}"), done))
                .is_some()
            {
                return Err(LAYOUT.into());
            }
        }
        if trackers.len() != CATALOGUE.len()
            || CATALOGUE.iter().any(|c| !trackers.contains_key(&c.2))
        {
            return Err(LAYOUT.into());
        }
        Ok(Self { states, trackers })
    }

    fn apply(&self, save: &mut Save, chosen: &[u32], story_flag: bool) -> Result<bool, String> {
        let mut ops: BTreeMap<u32, Vec<(String, Value)>> = BTreeMap::new();
        let selected: BTreeSet<_> = chosen.iter().copied().collect();
        if selected.contains(&MARKER) {
            return Err("Story access is a separate setting.".into());
        }
        for id in selected.iter().copied().chain(story_flag.then_some(MARKER)) {
            if id != MARKER {
                let cheat = CATALOGUE
                    .iter()
                    .find(|c| c.1 == id)
                    .ok_or("Unknown cheat.")?;
                let (path, done) = &self.trackers[&cheat.2];
                if !done {
                    let changes = ops.entry(SECTION).or_default();
                    changes.push((format!("{path}/{DONE}"), json!(true)));
                    changes.push((format!("{path}/{PARAM}"), json!({"$type":"0x209f39e2"})));
                }
            }
            let loc = &self.states[&id];
            if loc.state & 2 == 0 {
                ops.entry(loc.section).or_default().push((
                    format!(
                        "/$0x7a47cb05/$0x{:08x}/{STATES}/$data/{}",
                        loc.section, loc.index
                    ),
                    json!(loc.state | 2),
                ));
            }
        }
        if ops.is_empty() {
            return Ok(false);
        }
        let mut next = save.clone();
        next.patch_sections(ops)?;
        let after = Self::read(&next)?;
        for (id, old) in &self.states {
            let expected = if selected.contains(id) || (*id == MARKER && story_flag) {
                old.state | 2
            } else {
                old.state
            };
            if after.states[id].state != expected {
                return Err("Cheat unlock failed read-back.".into());
            }
        }
        for c in CATALOGUE.iter() {
            if after.trackers[&c.2].1 != (self.trackers[&c.2].1 || selected.contains(&c.1)) {
                return Err("Challenge tracker failed read-back.".into());
            }
        }
        *save = next;
        Ok(true)
    }
}

struct Track {
    station: u32,
    track: u32,
    unlocked: bool,
}
fn radio(save: &Save) -> Result<Vec<Track>, String> {
    let message = "This slot has an unrecognized radio list.";
    let doc = save.section_json(RADIO)?;
    doc.pointer(TRACKS)
        .and_then(Value::as_array)
        .ok_or(message)?
        .iter()
        .map(|r| {
            if r.as_object().map(|v| v.len()) != Some(3) {
                return Err(message.into());
            }
            Ok(Track {
                station: hash(&r["$0x3a1b32bb"]).ok_or(message)?,
                track: hash(&r["$0x30712217"]).ok_or(message)?,
                unlocked: r[ON].as_bool().ok_or(message)?,
            })
        })
        .collect()
}

fn unlock_radio(save: &mut Save, rows: &[Track], include_talk: bool) -> Result<bool, String> {
    let indices: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.unlocked && (include_talk || t.station != VCRR))
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() {
        return Ok(false);
    }
    let edits = indices
        .iter()
        .map(|i| (format!("{TRACKS}/{i}/{ON}"), json!(true)))
        .collect();
    let mut next = save.clone();
    next.patch_sections(BTreeMap::from([(RADIO, edits)]))?;
    let after = radio(&next)?;
    if after.len() != rows.len()
        || rows.iter().zip(after).enumerate().any(|(i, (a, b))| {
            (
                a.station,
                a.track,
                a.unlocked || indices.binary_search(&i).is_ok(),
            ) != (b.station, b.track, b.unlocked)
        })
    {
        return Err("Radio unlock failed read-back.".into());
    }
    *save = next;
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Page {
    #[default]
    Story,
    Homes,
    Export,
    Stunts,
    Fitness,
    Hoops,
    Grotti,
    Menus,
    Collectibles,
    Cards,
    Kenton,
    Vehicles,
    Discoveries,
    Robberies,
    Fencing,
    Contacts,
    Phone,
    Radio,
    Cheats,
}
const PAGES: &[(&str, &[(Page, &str)])] = &[
    ("Story", &[(Page::Story, "Progress"), (Page::Homes, "Homes & garages"), (Page::Export, "Export checklist")]),
    (
        "Activities",
        &[
            (Page::Stunts, "Stunts"),
            (Page::Fitness, "Gyms & meditation"),
            (Page::Hoops, "Basketball hoops"),
            (Page::Grotti, "1010 × Grotti"),
            (Page::Menus, "Activity menus"),
        ],
    ),
    (
        "Collections",
        &[
            (Page::Collectibles, "Collectibles & styles"),
            (Page::Cards, "Collectible cards"),
            (Page::Kenton, "Kenton’s treasures"),
            (Page::Vehicles, "Vehicle compendium"),
            (Page::Discoveries, "Animals & weapons"),
        ],
    ),
    ("Crime", &[(Page::Robberies, "Robberies"), (Page::Fencing, "Fencing")]),
    ("Phone", &[(Page::Contacts, "Contacts"), (Page::Phone, "Phone look")]),
    ("Unlocks", &[(Page::Radio, "Radio"), (Page::Cheats, "Cheats")]),
];
impl Page {
    fn title(self) -> &'static str {
        PAGES.iter().flat_map(|g| g.1).find(|p| p.0 == self).map_or("", |p| p.1)
    }
}

#[derive(Default)]
pub struct CompletionPanel {
    report: crate::checklist::Panel,
    page: Page,
    tracker: crate::story_tracker::Panel,
    homes: crate::story_tracker::HomesPanel,
    grotti: Option<(u64, Result<GrottiCollab, String>)>,
    activities: Option<(u64, Result<BTreeMap<u32, Location>, String>)>,
    contacts: crate::contacts::ContactsPanel,
    phone: crate::phone_customization::Panel,
    hoops: crate::hoops::Panel,
    collectibles: crate::collectibles::Panel,
    cards: crate::cards::Panel,
    vehicles: crate::vehicle_compendium::Panel,
    discoveries: crate::discovery_compendium::Panel,
    stunts: crate::stunts::Panel,
    fitness: crate::fitness::Panel,
    fencing: crate::fencing::Panel,
    kenton: crate::kenton::Panel,
    robberies: crate::robberies::Panel,
    cache: Option<(u64, Result<Table, String>, Result<Vec<Track>, String>)>,
    search: String,
    feedback: String,
}

impl CompletionPanel {
    pub(crate) fn note(&self) -> String {
        self.page.title().to_owned()
    }
    pub(crate) fn find_category(&mut self, query: &str) {
        let terms: [(&[&str], Page); 17] = [
            (&["1010", "grotti"], Page::Grotti),
            (&["home", "safehouse", "propert"], Page::Homes),
            (&["hoop", "basket"], Page::Hoops),
            (&["gym", "meditation"], Page::Fitness),
            (&["stunt"], Page::Stunts),
            (&["arcade", "activit", "drone"], Page::Menus),
            (&["card"], Page::Cards),
            (&["kenton", "treasure"], Page::Kenton),
            (&["collect"], Page::Collectibles),
            (&["compendium", "animal"], Page::Discoveries),
            (&["robb", "bank", "crime"], Page::Robberies),
            (&["fenc"], Page::Fencing),
            (&["contact"], Page::Contacts),
            (&["phone"], Page::Phone),
            (&["radio", "music"], Page::Radio),
            (&["cheat"], Page::Cheats),
            (&["mission", "story", "progress"], Page::Story),
        ];
        if let Some((_, page)) = terms.iter().find(|(t, _)| t.iter().any(|t| query.contains(t))) {
            self.page = *page;
            self.feedback.clear();
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let mut page = self.page;
        let changed = crate::studio_ui::side_pages(ui, &mut page, PAGES, |ui, page| {
            if self.page != page {
                self.page = page;
                self.feedback.clear();
            }
            ui.label(egui::RichText::new(page.title()).font(crate::studio_ui::display(24.)).color(crate::studio_ui::WHITE));
            ui.add_space(6.);
            self.contents(ui, save)
        });
        if page != self.page {
            self.page = page;
            self.feedback.clear();
        }
        changed
    }
    fn contents(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|c| c.0) != Some(save.revision()) {
            self.cache = Some((save.revision(), Table::read(save), radio(save)));
        }
        let (_, table, tracks) = self.cache.as_ref().unwrap();
        let mut result = Ok(false);
        match self.page {
            Page::Story => self.tracker.show(ui, save),
            Page::Homes => self.homes.show(ui, save),
            Page::Export => self.report.show(ui, save),
            Page::Stunts => return self.stunts.show(ui, save),
            Page::Fitness => return self.fitness.show(ui, save),
            Page::Hoops => return self.hoops.show(ui, save),
            Page::Collectibles => return self.collectibles.show(ui, save),
            Page::Cards => return self.cards.show(ui, save),
            Page::Kenton => return self.kenton.show(ui, save),
            Page::Vehicles => return self.vehicles.show(ui, save),
            Page::Discoveries => return self.discoveries.show(ui, save),
            Page::Robberies => return self.robberies.show(ui, save),
            Page::Fencing => return self.fencing.show(ui, save),
            Page::Contacts => return self.contacts.show(ui, save),
            Page::Phone => return self.phone.show(ui, save),
            Page::Grotti => {
                if self.grotti.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
                    self.grotti = Some((save.revision(), GrottiCollab::read(save)));
                }
                ui.scope(|ui| {
                    ui.weak("Photograph five murals in story mode to earn the ’95 Grotti Cheetah and its garage.");
                    match &self.grotti.as_ref().unwrap().1 {
                        Ok(GrottiCollab::Unopened { .. }) => {
                            ui.label("The contest announcement is present and unopened.");
                            if ui.button("Re-offer 1010 mural hunt").clicked() {
                                result = GrottiCollab::reoffer(save);
                            }
                        }
                        Ok(GrottiCollab::Opened) => {
                            ui.label("The announcement is marked opened. Check the map and Exploration in-game for the mural hunt.");
                        }
                        Ok(GrottiCollab::Closed) => {
                            ui.label("This save contains the contest’s closing announcement.");
                        }
                        Ok(GrottiCollab::Absent) => {
                            ui.label("This save has no 1010 × Grotti announcement to activate.");
                        }
                        Err(error) => { ui.weak(error); }
                    }
                });
            }
            Page::Menus => {
                if self.activities.as_ref().map(|(r, _)| *r) != Some(save.revision()) {
                    self.activities = Some((save.revision(), activity_states(save)))
                }
                ui.scope(|ui|{
                    ui.label("Unlock arcade games, race menus and paid drone venues already listed in this slot.");
                    match &self.activities.as_ref().unwrap().1{
                        Err(e)=>{ui.label(e);}
                        Ok(entries)=>{
                            let locked:Vec<_>=entries.iter().filter(|(_,v)|v.state & 2==0).map(|(id,_)|*id).collect();
                            if ui.add_enabled(!locked.is_empty(),egui::Button::new(format!("Unlock all listed ({})",locked.len()))).clicked(){result=unlock_activities(save,&locked);}
                            for a in ACTIVITIES.iter(){if let Some(loc)=entries.get(&a.0){
                                ui.horizontal_wrapped(|ui|{
                                    let unlocked=loc.state & 2!=0;
                                    if ui.add_enabled(!unlocked,egui::Button::new(if unlocked{"Unlocked"}else{"Unlock"})).clicked(){result=unlock_activities(save,&[a.0]);}
                                    ui.label(&a.2);ui.weak(&a.1);
                                });
                            }}
                        }
                    }
                });
            }
            Page::Radio => {
                if let Ok(rows) = tracks {
                    let music = rows
                        .iter()
                        .filter(|r| r.station != VCRR && !r.unlocked)
                        .count();
                    let talk = rows
                        .iter()
                        .filter(|r| r.station == VCRR && !r.unlocked)
                        .count();
                    ui.label(format!(
                        "{music} locked music entries · {talk} locked talk entries"
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(music > 0, egui::Button::new("Unlock music"))
                            .clicked()
                        {
                            result = unlock_radio(save, rows, false)
                        }
                        if ui
                            .add_enabled(
                                music + talk > 0,
                                egui::Button::new("Unlock music and talk"),
                            )
                            .clicked()
                        {
                            result = unlock_radio(save, rows, true)
                        }
                    });
                } else if let Err(e) = tracks {
                    ui.label(e);
                }
            }
            Page::Cheats => {
                if let Ok(table) = table {
                    let complete =
                        |c: &Cheat| table.states[&c.1].state & 2 != 0 && table.trackers[&c.2].1;
                    let count = CATALOGUE.iter().filter(|c| complete(c)).count();
                    ui.label(format!(
                        "{count} of {} unlocked with a completed tracker",
                        CATALOGUE.len()
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                count < CATALOGUE.len(),
                                egui::Button::new("Unlock all cheats"),
                            )
                            .clicked()
                        {
                            result = table.apply(
                                save,
                                &CATALOGUE.iter().map(|c| c.1).collect::<Vec<_>>(),
                                false,
                            );
                        }
                        if ui
                            .add_enabled(
                                table.states[&MARKER].state & 2 == 0,
                                egui::Button::new("Allow cheats before story completion"),
                            )
                            .clicked()
                        {
                            result = table.apply(save, &[], true);
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Find a cheat"));
                    let query = self.search.trim().to_lowercase();
                    for c in CATALOGUE
                        .iter()
                        .filter(|c| c.0.to_lowercase().contains(&query))
                    {
                        ui.horizontal_wrapped(|ui| {
                            let unlocked = complete(c);
                            if ui
                                .add_enabled(
                                    !unlocked,
                                    egui::Button::new(if unlocked { "Unlocked" } else { "Unlock" }),
                                )
                                .clicked()
                            {
                                result = table.apply(save, &[c.1], false);
                            }
                            ui.label(&c.0).on_hover_text(c.3.join(" · "));
                        });
                    }
                } else if let Err(e) = table {
                    ui.label(e);
                }
            }
        }
        match result {
            Ok(true) => {
                self.feedback.clear();
                true
            }
            Ok(false) => {
                if !self.feedback.is_empty() {
                    ui.label(&self.feedback);
                }
                false
            }
            Err(e) => {
                self.feedback = e;
                ui.label(&self.feedback);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Draft, Source};
    use sha2::Digest;

    fn sample() -> Save {
        Save::load(include_bytes!("../fixtures/completion-story.jsav")).unwrap()
    }

    #[test]
    fn mirror_updates_only_matching_incomplete_integer_trackers() {
        use crate::save::game_hash;
        let key = |name| format!("$0x{:08x}", game_hash(name));
        let tagged = |n: u32| json!({"$data": format!("0x{n:08x}")});
        let (base, item, scope) = (
            game_hash("hoopscored"),
            game_hash("basketballhoopalllocations"),
            game_hash("story000"),
        );
        let condition = |score: Value| {
            json!({
                (key("score")): score,
                (key("sourceId")): {(key("BaseId")): tagged(base), (key("ItemId")): tagged(item), (key("Scope")): tagged(scope)},
            })
        };
        let row = |done, param| json!({(DONE): done, (PARAM): param});
        let fields = key("saveParams");
        let mut save = sample();
        let sets = |n| {
            json!([{(ROWS): [
                row(false, json!({(&fields): [condition(json!(n)), condition(json!(8)), condition(json!(true))]})),
                row(true, condition(json!(2))),
            ]}])
        };
        save.patch_section(SECTION, &[(ROOT, sets(2))]).unwrap();
        let changes = BTreeMap::from([((base, item, scope), (2, 7))]);
        mirror_integer_stats(&mut save, &changes).unwrap();
        assert_eq!(
            save.section_json(SECTION).unwrap().pointer(ROOT),
            Some(&sets(7))
        );
        let previous = save.bytes();
        mirror_integer_stats(&mut save, &changes).unwrap();
        assert_eq!(save.bytes(), previous);
    }

    #[test]
    fn scoped_cheat_edits_preserve_other_bits_and_sibling_sections() {
        let mut save = sample();
        let bytes = save.clone();
        let id = CATALOGUE[1].1;
        assert!(
            Table::read(&save)
                .unwrap()
                .apply(&mut save, &[id], false)
                .unwrap()
        );
        let table = Table::read(&save).unwrap();
        assert_eq!(table.states[&id].state, 6);
        assert_eq!(table.states[&MARKER].state, 4);
        assert_eq!(table.states[&CATALOGUE[0].1].state, 4);
        let revision = save.revision();
        assert!(!table.apply(&mut save, &[id], false).unwrap());
        assert_eq!(save.revision(), revision);
        for (section, raw) in bytes
            .section_bodies()
            .filter(|(id, _)| ![SECTION, 0x6df5d2cf].contains(id))
        {
            assert_eq!(save.section_bytes(section), Some(raw));
        }
        assert!(table.apply(&mut save, &[], true).unwrap());
        assert_eq!(Table::read(&save).unwrap().states[&MARKER].state, 6);
    }

    #[test]
    fn duplicate_unlock_ids_refuse_editing() {
        let mut save = sample();
        save.patch_section(
            0x6df5d2cf,
            &[(
                "/$0x7a47cb05/$0x6df5d2cf/$0xc17a88eb/$data/1",
                json!(CATALOGUE[0].1),
            )],
        )
        .unwrap();
        assert!(Table::read(&save).is_err());
    }

    #[test]
    fn music_only_then_talk_and_undo() {
        let source = Source::sample(
            "Completion sample",
            include_bytes!("../fixtures/completion-story.jsav"),
        )
        .unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        let before = draft.save.bytes();
        let rows = radio(&draft.save).unwrap();
        assert!(unlock_radio(&mut draft.save, &rows, false).unwrap());
        draft.changed();
        let rows = radio(&draft.save).unwrap();
        assert!(rows[0].unlocked && !rows[1].unlocked);
        assert!(unlock_radio(&mut draft.save, &rows, true).unwrap());
        draft.changed();
        draft.undo().unwrap();
        assert!(!radio(&draft.save).unwrap()[1].unlocked);
        draft.undo().unwrap();
        assert_eq!(draft.save.bytes(), before);
    }
}
