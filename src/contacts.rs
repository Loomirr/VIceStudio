//! Native story directory. Labels come from the game, phone selections from
//! the current save, observations and the user's explicit choices.
use crate::save::{Save, raw_at};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(crate) const SECTION: u32 = 0x96f1a1c3;
pub(crate) const PHONES: &str = "/$0x24d043f2/$0x96f1a1c3/$0x45a134ec/$0x30aa3b16";
pub(crate) const LUCIA_SIM: u32 = 0x1786051b;
pub(crate) const JASON_SIM: u32 = 0x87435872;
const SIMS: [(char, u32, &str); 3] = [
    ('j', JASON_SIM, "Jason"),
    ('l', LUCIA_SIM, "Lucia"),
    ('n', 0x26a2b782, "Nate"),
];
const LIST: &str = "/$0x24d043f2/$0x96f1a1c3/$0x45a134ec/$0x3c6eac0e";
const INDEX: u32 = 0xe576e2f2;
const REG: &str = "/$0x7a47cb05/$0xe576e2f2/$0xb75e2e50";
const CID: &str = "$0xd9cd190c";
const TARGET: &str = "$0x6c35465f";
const SUG: &str = "$0x26ca8c5c";
const FLAGS: &str = "$0x67d26872";
const OWNER: &str = "$0x8c060170";
const LAYOUT: &str = "This save uses a different phone layout.";
type Labels = BTreeMap<u32, String>;
static NAMES: LazyLock<Labels> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/phone-names.json")).unwrap());
static SEARCH: LazyLock<Labels> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/phone-search.json")).unwrap());
static ROLES: LazyLock<Labels> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/phone-roles.json")).unwrap());
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    handsets: Labels,
    registered: BTreeSet<u32>,
}
static FACTS: LazyLock<Evidence> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/phone-assignments.json")).unwrap()
});
static ROUTES: LazyLock<Labels> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/phone-routes.json")).unwrap());

fn hex(v: &Value) -> Option<u32> {
    let key = v.as_str()?.strip_prefix("0x")?;
    (key.len() == 8 && key.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(key, 16).ok())
        .flatten()
}
pub(crate) fn sim_id(row: &Value) -> Option<u32> {
    hex(&row["$0xdba48883"]["$data"])
}
fn handset(id: u32) -> String {
    SIMS.iter()
        .find(|s| s.1 == id)
        .map(|s| s.2.to_owned())
        .unwrap_or_else(|| format!("{id:08X}"))
}
fn title(id: u32) -> String {
    ROLES
        .get(&id)
        .or_else(|| SEARCH.get(&id))
        .or_else(|| NAMES.get(&id))
        .cloned()
        .unwrap_or_else(|| format!("Unknown · {id:08X}"))
}
fn matches_name(id: u32, q: &str) -> bool {
    q.is_empty()
        || format!("0x{id:08x}").contains(q)
        || [&*NAMES, &*SEARCH, &*ROLES]
            .iter()
            .any(|m| m.get(&id).is_some_and(|s| s.to_lowercase().contains(q)))
}
#[derive(Clone, Debug, Default)]
struct Choice {
    id: u32,
    code: String,
    register: bool,
}
impl Choice {
    fn targets(&self) -> Result<Vec<u32>, String> {
        let mut ids = vec![];
        for c in self.code.chars() {
            let id = SIMS.iter().find(|s| s.0 == c).ok_or("Unknown phone.")?.1;
            if ids.contains(&id) {
                return Err("Choose each phone only once.".into());
            }
            ids.push(id);
        }
        if ids.is_empty() {
            return Err("Choose a phone first.".into());
        }
        Ok(ids)
    }
}
struct Directory {
    revision: u64,
    sims: BTreeSet<u32>,
    records: BTreeMap<u32, (usize, Vec<u32>)>,
    registry: Vec<u32>,
    fields: Vec<String>,
    reg_fields: Vec<String>,
}
fn shape(rows: &[Value], schema: [&str; 3]) -> Result<Vec<String>, String> {
    let Some(first) = rows.first() else {
        return Ok(schema.map(str::to_owned).into());
    };
    let order: Vec<_> = first.as_object().ok_or(LAYOUT)?.keys().cloned().collect();
    if order.len() != 3 || schema.iter().any(|&key| first.get(key).is_none()) {
        return Err(LAYOUT.into());
    }
    for record in &rows[1..] {
        if record.as_object().ok_or(LAYOUT)?.keys().ne(order.iter()) {
            return Err(LAYOUT.into());
        }
    }
    Ok(order)
}
fn array<'a>(root: &'a Value, path: &str) -> Result<&'a [Value], String> {
    root.pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| LAYOUT.to_owned())
}
fn row_text(keys: &[String], row: Value) -> String {
    let fields: serde_json::Map<_, _> = keys
        .iter()
        .map(|key| (key.clone(), row[key].clone()))
        .collect();
    Value::Object(fields).to_string()
}
// Insert into the original byte stream. Untouched numbers, object keys and
// whitespace must survive, including when several rows share an insertion point.
fn insert_rows(
    save: &mut Save,
    section: u32,
    path: &str,
    count: usize,
    groups: BTreeMap<usize, Vec<String>>,
) -> Result<(), String> {
    if groups.is_empty() {
        return Ok(());
    }
    let raw = save.section_bytes(section).ok_or(LAYOUT)?;
    let mut copy = raw.to_vec();
    for (pos, chunk) in groups.into_iter().rev() {
        let tail = pos == count;
        let (anchor, delta) = if count == 0 {
            (raw_at(raw, path)?, 1)
        } else {
            let token = raw_at(raw, &format!("{path}/{}", pos.min(count - 1)))?;
            (token, if tail { token.len() } else { 0 })
        };
        let offset = (anchor.as_ptr() as usize)
            .checked_sub(raw.as_ptr() as usize)
            .and_then(|x| x.checked_add(delta))
            .filter(|&x| x <= raw.len())
            .ok_or(LAYOUT)?;
        let mut text = chunk.join(",");
        if count != 0 {
            if tail {
                text.insert(0, ',')
            } else {
                text.push(',')
            }
        }
        copy.splice(offset..offset, text.bytes());
    }
    save.replace_preserving_size(section, copy)
}
impl Directory {
    fn read(save: &Save) -> Result<Self, String> {
        let phone = save.section_json(SECTION)?;
        let index = save.section_json(INDEX)?;
        let mut sims = BTreeSet::new();
        for row in array(&phone, PHONES)? {
            sims.insert(sim_id(row).ok_or(LAYOUT)?);
        }
        let list = array(&phone, LIST)?;
        if list.is_empty() {
            return Err(LAYOUT.into());
        }
        let fields = shape(list, [CID, TARGET, SUG])?;
        let mut records = BTreeMap::new();
        for (pos, row) in list.iter().enumerate() {
            let id = i32::try_from(row[CID].as_i64().ok_or(LAYOUT)?).map_err(|_| LAYOUT)? as u32;
            let mut ids = vec![];
            for v in row[TARGET].as_array().ok_or(LAYOUT)? {
                ids.push(hex(&v["$data"]).ok_or(LAYOUT)?)
            }
            if !row[SUG].is_boolean() || records.insert(id, (pos, ids)).is_some() {
                return Err(LAYOUT.into());
            }
        }
        let rows = array(&index, REG)?;
        let reg_fields = shape(rows, ["$key", FLAGS, OWNER])?;
        let mut registry = vec![];
        for row in rows {
            let key = hex(&row["$key"]).ok_or(LAYOUT)?;
            if !row[FLAGS].is_i64()
                || !row[OWNER].is_i64()
                || registry.last().is_some_and(|&v| v >= key)
            {
                return Err(LAYOUT.into());
            }
            registry.push(key)
        }
        Ok(Self {
            revision: save.revision(),
            sims,
            records,
            registry,
            fields,
            reg_fields,
        })
    }
    fn occupied(&self, id: u32) -> bool {
        self.records.get(&id).is_some_and(|(_, p)| !p.is_empty())
    }
    fn can_register(&self, id: u32) -> bool {
        !self.records.contains_key(&id) && self.registry.binary_search(&id).is_err()
    }
    fn suggest(&self, id: u32) -> Choice {
        let mut choice = Choice {
            id,
            register: self.can_register(id) && FACTS.registered.contains(&id),
            ..Default::default()
        };
        if let Some(s) = FACTS.handsets.get(&id).or_else(|| ROUTES.get(&id)) {
            choice.code = s.clone()
        }
        if !choice
            .targets()
            .is_ok_and(|p| p.iter().all(|sim| self.sims.contains(sim)))
        {
            choice.code.clear()
        }
        choice
    }
    fn apply(&self, save: &mut Save, choices: &[Choice]) -> Result<bool, String> {
        if choices.is_empty() {
            return Ok(false);
        }
        if save.revision() != self.revision {
            return Err("The save changed. Choose the contact again.".into());
        }
        let mut updates = vec![];
        let mut append = vec![];
        let mut registrations = BTreeSet::new();
        let mut planned = BTreeMap::new();
        for c in choices {
            let id = c.id;
            if !NAMES.contains_key(&id) || self.occupied(id) || planned.contains_key(&id) {
                return Err("Choose an unassigned game contact only once.".into());
            }
            let ids = c.targets()?;
            if !ids.iter().all(|p| self.sims.contains(p)) {
                return Err("That phone is unavailable in this save.".into());
            }
            let phones = Value::Array(
                ids.iter()
                    .map(|n| json!({"$data":format!("0x{n:08x}")}))
                    .collect(),
            );
            planned.insert(id, ids);
            if let Some((pos, _)) = self.records.get(&id) {
                updates.push((format!("{LIST}/{pos}/{TARGET}"), phones));
            } else {
                append.push(row_text(
                    &self.fields,
                    json!({(CID):id as i32,(SUG):false,(TARGET):phones}),
                ));
                if c.register && self.can_register(id) {
                    registrations.insert(id);
                }
            }
        }
        let mut next = save.clone();
        if !updates.is_empty() {
            next.patch_sections(BTreeMap::from([(SECTION, updates)]))?
        }
        let len = self.records.len();
        if !append.is_empty() {
            insert_rows(
                &mut next,
                SECTION,
                LIST,
                len,
                BTreeMap::from([(len, append)]),
            )?
        }
        let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for &id in &registrations {
            let pos = self.registry.binary_search(&id).unwrap_err();
            groups.entry(pos).or_default().push(row_text(
                &self.reg_fields,
                json!({"$key":format!("0x{id:08x}"),(OWNER):2,(FLAGS):1}),
            ));
        }
        insert_rows(&mut next, INDEX, REG, self.registry.len(), groups)?;
        let check = Self::read(&next)?;
        for (id, (_, ids)) in &self.records {
            planned.entry(*id).or_insert_with(|| ids.clone());
        }
        if check.records.len() != planned.len()
            || planned
                .iter()
                .any(|(id, ids)| check.records.get(id).map(|r| &r.1) != Some(ids))
            || check.registry.len() != self.registry.len() + registrations.len()
            || self
                .registry
                .iter()
                .chain(&registrations)
                .any(|id| check.registry.binary_search(id).is_err())
            || self.sims != check.sims
        {
            return Err("Phone verification failed. No changes applied.".into());
        }
        *save = next;
        Ok(true)
    }
}

/// When the story hands out a number: any of these tags, from the game's phone script.
#[derive(Deserialize)]
struct StoryPoint {
    after: String,
    /// Side stories have none.
    chapter: Option<u32>,
    flags: Vec<String>,
}
impl StoryPoint {
    /// The same without naming a mission this save hasn't reached.
    fn hint(&self, open: bool) -> String {
        match self.chapter {
            _ if open => self.when(),
            Some(n) => format!("later in chapter {n}"),
            None => "after a side story".into(),
        }
    }
    fn when(&self) -> String {
        let chapter = self.chapter.map_or_else(String::new, |n| format!(" in chapter {n}"));
        format!("after “{}”{chapter}", self.after)
    }
}
static STORY: LazyLock<BTreeMap<u32, StoryPoint>> = LazyLock::new(|| {
    let raw: BTreeMap<String, StoryPoint> =
        serde_json::from_str(include_str!("../assets/phone-story.json")).unwrap();
    raw.into_iter().map(|(k, v)| (u32::from_str_radix(&k, 16).unwrap(), v)).collect()
});
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach {
    Reached,
    Later,
    /// The game data names no story point, or the save has no story tags.
    Unknown,
}
fn story_tags(save: &Save) -> Option<BTreeSet<u32>> {
    let doc = save.section_json(0x8496351d).ok()?;
    doc.pointer("/$0x7a47cb05/$0x8496351d/$0x87fcfc4b")?
        .as_array()?
        .iter()
        .map(|row| hex(&row["$0x964561c1"]["$data"]))
        .collect()
}
fn reach(id: u32, tags: Option<&BTreeSet<u32>>) -> Reach {
    let (Some(point), Some(tags)) = (STORY.get(&id), tags) else {
        return Reach::Unknown;
    };
    let on = point.flags.iter().any(|f| u32::from_str_radix(f, 16).is_ok_and(|f| tags.contains(&f)));
    if on { Reach::Reached } else { Reach::Later }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum View {
    #[default]
    Phone,
    Ready,
    Later,
    Other,
}
#[derive(Default)]
pub struct ContactsPanel {
    cache: Option<Result<Directory, String>>,
    tags: Option<BTreeSet<u32>>,
    view: View,
    search: String,
    filter: Option<u32>,
    selected: Option<Choice>,
    feedback: String,
}
impl ContactsPanel {
    fn view_of(&self, dir: &Directory, id: u32) -> View {
        match (dir.occupied(id), reach(id, self.tags.as_ref())) {
            (true, _) => View::Phone,
            (_, Reach::Reached) => View::Ready,
            (_, Reach::Later) => View::Later,
            _ => View::Other,
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        use crate::studio_ui::{self as skin, ICE, MUTED, PINK, WHITE};
        use egui::RichText;
        if self
            .cache
            .as_ref()
            .and_then(|c| c.as_ref().ok())
            .is_none_or(|d| d.revision != save.revision())
        {
            self.cache = Some(Directory::read(save));
            self.tags = story_tags(save);
            self.selected = None;
            self.feedback.clear();
        }
        let dir = match self.cache.as_ref().unwrap() {
            Ok(d) => d,
            Err(e) => {
                skin::empty(ui, skin::Icon::Person, "No phone in this save", e);
                return false;
            }
        };
        let ids: BTreeSet<u32> = NAMES.keys().chain(dir.records.keys()).copied().collect();
        let mut counts = [0; 4];
        for &id in &ids {
            counts[self.view_of(dir, id) as usize] += 1;
        }
        ui.horizontal_wrapped(|ui| {
            for (view, label) in [
                (View::Phone, "On phone"),
                (View::Ready, "Can add now"),
                (View::Later, "Later in the story"),
                (View::Other, "No story point known"),
            ] {
                if skin::pill(ui, self.view == view, label, &counts[view as usize].to_string()).clicked() && self.view != view {
                    self.view = view;
                    self.selected = None;
                    self.feedback.clear();
                }
            }
        });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            let search = egui::TextEdit::singleline(&mut self.search).desired_width(230.).hint_text("Find a contact");
            if ui.add(search).changed() {
                self.selected = None;
                self.feedback.clear();
            }
            if self.view == View::Later {
                skin::spoiler_switch(ui);
            }
            if self.view == View::Phone {
                for (sim, name) in std::iter::once((None, "Everyone")).chain(SIMS.iter().filter(|s| dir.sims.contains(&s.1)).map(|s| (Some(s.1), s.2))) {
                    if skin::pill(ui, self.filter == sim, name, "").clicked() {
                        self.filter = sim;
                    }
                }
            }
        });
        ui.add_space(6.);
        let query = self.search.trim().to_lowercase();
        let mut entries: Vec<_> = ids
            .into_iter()
            .filter(|&id| self.view_of(dir, id) == self.view && matches_name(id, &query))
            .filter(|id| self.view != View::Phone || self.filter.is_none_or(|sim| dir.records[id].1.contains(&sim)))
            .map(|id| (title(id), id))
            .collect();
        entries.sort();
        let wide = ui.available_width() > 640.;
        let list_width = if wide { ui.available_width() * 0.5 } else { ui.available_width() };
        let mut pick = None;
        let open = skin::spoilers(ui.ctx());
        let chosen = self.selected.as_ref().map(|c| c.id);
        let mut list = |ui: &mut egui::Ui| {
            ui.set_width(list_width);
            if entries.is_empty() {
                ui.label(RichText::new(if query.is_empty() { "Nobody here." } else { "Nobody by that name here." }).color(MUTED));
                return;
            }
            let height = 40.;
            egui::ScrollArea::vertical()
                .id_salt(("phone_pick", self.view as u8, self.filter, &query))
                .max_height(430.)
                .auto_shrink([false, true])
                .show_rows(ui, height, entries.len(), |ui, range| {
                    for i in range {
                        let (name, id) = &entries[i];
                        let twin = (i > 0 && entries[i - 1].0 == *name) || entries.get(i + 1).is_some_and(|r| r.0 == *name);
                        let detail = match self.view {
                            View::Phone => {
                                let who = dir.records[id].1.iter().copied().map(handset).collect::<Vec<_>>().join(" and ");
                                match reach(*id, self.tags.as_ref()) {
                                    Reach::Later => format!("{who}  ·  hidden until {}", if open { STORY[id].after.clone() } else { STORY[id].hint(false) }),
                                    _ => who,
                                }
                            }
                            View::Later if !open => STORY[id].hint(false),
                            _ => STORY.get(id).map_or_else(String::new, |p| match p.chapter {
                                Some(n) => format!("Chapter {n}  ·  after {}", p.after),
                                None => format!("After {}", p.after),
                            }),
                        };
                        let on = chosen == Some(*id);
                        let (r, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 8., height), egui::Sense::click());
                        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name.as_str()));
                        if on || response.hovered() || response.has_focus() {
                            ui.painter().rect_filled(r, 8, if on { skin::ACTIVE } else { skin::HOVER });
                        }
                        let p = ui.painter_at(r);
                        let initial: String = name.chars().find(|c| c.is_alphanumeric()).into_iter().collect();
                        let dot = r.left_center() + egui::vec2(20., 0.);
                        p.circle_filled(dot, 14., skin::EDGE);
                        p.text(dot, egui::Align2::CENTER_CENTER, initial.to_uppercase(), skin::display(14.), if on { ICE } else { WHITE });
                        let label = if twin { format!("{name}  ·  {id:08X}") } else { name.clone() };
                        let y = if detail.is_empty() { r.center().y } else { r.top() + 13. };
                        p.text(egui::pos2(r.left() + 44., y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.5), WHITE);
                        p.text(egui::pos2(r.left() + 44., r.bottom() - 11.), egui::Align2::LEFT_CENTER, detail, egui::FontId::proportional(12.), MUTED);
                        if response.clicked() {
                            pick = Some(*id);
                        }
                    }
                });
        };
        let mut changed = false;
        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(&mut list);
                ui.add_space(16.);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    changed = Self::detail(ui, dir, self.tags.as_ref(), &mut self.selected, &mut self.feedback, save);
                });
            });
        } else {
            list(ui);
            ui.add_space(8.);
            changed = Self::detail(ui, dir, self.tags.as_ref(), &mut self.selected, &mut self.feedback, save);
        }
        if !self.feedback.is_empty() {
            ui.colored_label(PINK, &self.feedback);
        }
        if let Some(id) = pick {
            let mut choice = dir.suggest(id);
            // Many visible contacts have no directory row, so only suggest one at its story point.
            choice.register &= reach(id, self.tags.as_ref()) == Reach::Reached;
            self.selected = Some(choice);
            self.feedback.clear();
        }
        changed
    }

    fn detail(ui: &mut egui::Ui, dir: &Directory, tags: Option<&BTreeSet<u32>>, selected: &mut Option<Choice>, feedback: &mut String, save: &mut Save) -> bool {
        use crate::studio_ui::{self as skin, MUTED, PINK, WHITE};
        use egui::RichText;
        let Some(choice) = selected.as_mut() else {
            ui.label(RichText::new("Pick a contact to see who has the number.").color(MUTED));
            return false;
        };
        let id = choice.id;
        let small = |text: String| egui::Label::new(RichText::new(text).size(13.).color(MUTED)).wrap();
        ui.label(RichText::new(title(id)).font(skin::display(22.)).color(WHITE));
        if let Some(alias) = NAMES.get(&id).filter(|n| **n != title(id)) {
            ui.add(small(alias.clone()));
        }
        ui.add_space(4.);
        let point = STORY.get(&id);
        match (reach(id, tags), point) {
            (Reach::Reached, Some(p)) => {
                ui.add(small(format!("The game adds this number after “{}”. This save is past that point.", p.after)));
            }
            (Reach::Later, Some(p)) => {
                ui.colored_label(PINK, "Too early for this save");
                ui.add(small(format!("The game adds this number {}. Added sooner, it stays hidden until then.", p.hint(skin::spoilers(ui.ctx())))));
            }
            (_, Some(p)) => {
                ui.add(small(format!("The game adds this number {}.", p.hint(skin::spoilers(ui.ctx())))));
            }
            _ => {
                ui.add(small("The game data doesn't say when this number appears, so it may stay hidden.".into()));
            }
        }
        ui.add_space(8.);
        if dir.occupied(id) {
            let who = dir.records[&id].1.iter().copied().map(handset).collect::<Vec<_>>().join(" and ");
            ui.label(format!("Already on {who}'s phone."));
            return false;
        }
        ui.label("Whose phone?");
        ui.horizontal_wrapped(|ui| {
            for (code, sim, name) in SIMS {
                if !dir.sims.contains(&sim) {
                    continue;
                }
                let on = choice.code.contains(code);
                if skin::pill(ui, on, name, "").clicked() {
                    if on {
                        choice.code.retain(|c| c != code)
                    } else {
                        choice.code.push(code)
                    }
                    feedback.clear();
                }
            }
        });
        if FACTS.handsets.contains_key(&id) && !choice.code.is_empty() {
            ui.add(small("Suggested from who has it in a normal story save.".into()));
        } else if ROUTES.contains_key(&id) && !choice.code.is_empty() {
            ui.add(small("Suggested from who calls and texts this contact.".into()));
        }
        if dir.can_register(id) {
            ui.add_space(4.);
            ui.checkbox(&mut choice.register, "Add to the story directory too")
                .on_hover_text("Only some contacts have this entry. It doesn't start a call or a mission.");
        }
        ui.add_space(8.);
        let ready = choice.targets().is_ok();
        let label = if dir.records.contains_key(&id) { "Restore contact" } else { "Add contact" };
        if ui.add_enabled(ready, skin::primary(label)).clicked() {
            match dir.apply(save, std::slice::from_ref(choice)) {
                Ok(done) => return done,
                Err(error) => *feedback = error,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Save {
        Save::load(include_bytes!("../fixtures/completion-story.jsav")).unwrap()
    }
    fn choose(id: u32, code: &str, register: bool) -> Choice {
        Choice {
            id,
            code: code.to_owned(),
            register,
        }
    }
    #[test]
    fn game_names_roles_and_search_terms_are_addressable() {
        assert_eq!(NAMES.len(), 368);
        for (&id, name) in NAMES.iter() {
            assert!(!title(id).is_empty());
            assert!(matches_name(id, &name.to_lowercase()));
            assert!(matches_name(id, &format!("0x{id:08x}")));
        }
        for (&id, value) in ROLES.iter().chain(SEARCH.iter()) {
            assert!(NAMES.contains_key(&id) && matches_name(id, &value.to_lowercase()));
        }
        assert_eq!(ROLES.len(), 7);
        assert_eq!(SEARCH.len(), 36);
        assert!(NAMES.len() > NAMES.values().collect::<BTreeSet<_>>().len());
    }
    #[test]
    fn independent_suggestions_are_ordered_and_checked() {
        assert_eq!(
            (FACTS.handsets.len(), FACTS.registered.len(), ROUTES.len()),
            (81, 33, 6)
        );
        let mut dir = Directory::read(&fixture()).unwrap();
        dir.sims = SIMS.map(|t| t.1).into();
        for (&id, code) in &FACTS.handsets {
            assert!(NAMES.contains_key(&id));
            assert_eq!(dir.suggest(id).code, *code);
        }
        assert_eq!(
            ROUTES
                .keys()
                .filter(|id| !FACTS.handsets.contains_key(id))
                .count(),
            1
        );
        for (&id, route) in ROUTES.iter() {
            assert!(FACTS.registered.contains(&id));
            assert_eq!(dir.suggest(id).code, *route);
        }
        for &id in NAMES.keys() {
            if !FACTS.handsets.contains_key(&id) && !ROUTES.contains_key(&id) {
                assert!(dir.suggest(id).code.is_empty())
            }
        }
    }
    #[test]
    fn picker_round_trip_for_every_game_contact() {
        const OTHER: u32 = 0xffeeddbb;
        for restore in [true, false] {
            let mut save = fixture();
            let mut list =
                vec![json!({(CID):OTHER as i32,(TARGET):[{"$data":"0x87435872"}],(SUG):true})];
            let mut requests = Vec::new();
            let mut index = vec![];
            for (i, &id) in NAMES.keys().enumerate() {
                if restore {
                    list.push(json!({(CID):id as i32,(TARGET):[],(SUG):true}));
                }
                if i % 3 == 0 {
                    index.push(json!({"$key":format!("0x{id:08x}"),(OWNER):2,(FLAGS):0}));
                }
                requests.push(choose(id, ["j", "l", "jl", "lj", "n"][i % 5], i % 2 == 0));
            }
            let devices: Vec<_> = SIMS
                .iter()
                .map(|s| json!({"$0xdba48883":{"$data":format!("0x{:08x}",s.1)}}))
                .collect();
            save.patch_sections(BTreeMap::from([
                (
                    SECTION,
                    vec![(LIST.into(), json!(list)), (PHONES.into(), json!(devices))],
                ),
                (INDEX, vec![(REG.into(), json!(index))]),
            ]))
            .unwrap();
            let before = save.clone();
            let dir = Directory::read(&save).unwrap();
            assert!(dir.apply(&mut save, &requests).unwrap());
            let loaded = Save::load(&save.bytes()).unwrap();
            for (i, c) in requests.iter().enumerate() {
                let targets: Vec<_> = c
                    .targets()
                    .unwrap()
                    .iter()
                    .map(|v| json!({"$data":format!("0x{v:08x}")}))
                    .collect();
                if restore {
                    list[i + 1][TARGET] = json!(targets)
                } else {
                    list.push(json!({(CID):c.id as i32,(TARGET):targets,(SUG):false}));
                    if i % 3 != 0 && c.register {
                        index.push(json!({"$key":format!("0x{:08x}",c.id),(OWNER):2,(FLAGS):1}));
                    }
                }
            }
            index.sort_by_key(|row| hex(&row["$key"]).unwrap());
            let mut phone = before.section_json(SECTION).unwrap();
            *phone.pointer_mut(LIST).unwrap() = json!(list);
            let mut registry = before.section_json(INDEX).unwrap();
            *registry.pointer_mut(REG).unwrap() = json!(index);
            assert_eq!(loaded.section_json(SECTION).unwrap(), phone);
            assert_eq!(loaded.section_json(INDEX).unwrap(), registry);
            for (key, bytes) in before.section_bodies() {
                if ![SECTION, INDEX].contains(&key) {
                    assert_eq!(loaded.section_bytes(key).unwrap(), bytes)
                }
            }
        }
    }
    #[test]
    fn rejection_leaves_the_draft_untouched() {
        let mut save = fixture();
        let dir = Directory::read(&save).unwrap();
        let before = save.bytes();
        let id = *NAMES.keys().find(|&&i| !dir.occupied(i)).unwrap();
        let valid = choose(id, "lj", true);
        for batch in [
            vec![choose(id, "", false)],
            vec![choose(id, "jj", false)],
            vec![choose(id, "x", false)],
            vec![choose(id, "n", false)],
            vec![valid.clone(), valid.clone()],
            vec![valid.clone(), choose(0xffeeddbb, "j", true)],
        ] {
            assert!(dir.apply(&mut save, &batch).is_err());
            assert_eq!(save.bytes(), before);
        }
        assert!(dir.apply(&mut save, std::slice::from_ref(&valid)).unwrap());
        assert!(dir.apply(&mut save, &[valid]).is_err());
        let after = Directory::read(&save).unwrap();
        assert_eq!(after.records[&id].1, [LUCIA_SIM, JASON_SIM]);
        assert!(after.apply(&mut save, &[choose(id, "jl", false)]).is_err());
    }
    #[test]
    fn a_contact_is_reached_only_with_its_story_tag() {
        let nate = 0x0c5b75fb;
        assert_eq!((STORY[&nate].after.as_str(), STORY[&nate].chapter), ("Making Gainz", Some(4)));
        assert_eq!(STORY[&nate].hint(false), "later in chapter 4");
        assert_eq!(reach(nate, Some(&BTreeSet::from([0x92f23978]))), Reach::Reached);
        assert_eq!(reach(nate, Some(&BTreeSet::from([1]))), Reach::Later);
        assert_eq!(reach(nate, None), Reach::Unknown);
        assert_eq!(reach(0xffeeddbb, Some(&BTreeSet::new())), Reach::Unknown);
        for (id, point) in STORY.iter() {
            assert!(NAMES.contains_key(id) && !point.flags.is_empty() && !point.after.is_empty());
            assert!(point.chapter.is_none_or(|n| (1..=9).contains(&n)));
        }
        // No story tags in this save: nothing claims to be ready or too early.
        assert!(story_tags(&fixture()).is_none());
    }
    #[test]
    #[ignore = "local story slots"]
    fn story_slots_never_hold_a_contact_before_its_point() {
        let mut checked = 0;
        for (name, save) in crate::character::physique_story_slots() {
            let (dir, tags) = (Directory::read(&save).unwrap(), story_tags(&save).unwrap());
            for id in STORY.keys().filter(|id| dir.occupied(**id)) {
                assert_ne!(reach(*id, Some(&tags)), Reach::Later, "{name}: {}", title(*id));
                checked += 1;
            }
        }
        println!("verified {checked} contacts");
    }
    #[test]
    fn restore_preserves_registration_and_other_numbers() {
        let mut save = fixture();
        let dir = Directory::read(&save).unwrap();
        dir.apply(
            &mut save,
            &[
                choose(0x6f1bac7b, "l", true),
                choose(0x86199a43, "jl", true),
            ],
        )
        .unwrap();
        let after = Directory::read(&save).unwrap();
        assert_eq!(after.records[&0x6f1bac7b].1, [LUCIA_SIM]);
        assert_eq!(after.records[&0x86199a43].1, [JASON_SIM, LUCIA_SIM]);
        assert_eq!(after.registry, vec![0x86199a43]);
    }
}
#[cfg(test)]
pub(crate) fn rehearse_ready(save: &Save) -> usize {
    let (dir, tags) = (Directory::read(save).unwrap(), story_tags(save));
    NAMES.keys().filter(|id| !dir.occupied(**id) && reach(**id, tags.as_ref()) == Reach::Reached).count()
}
#[cfg(test)]
pub(crate) fn rehearse_contact(save: &mut Save) -> Result<bool, String> {
    let (dir, tags) = (Directory::read(save)?, story_tags(save));
    let ready = NAMES.keys().copied().filter(|id| !dir.occupied(*id) && reach(*id, tags.as_ref()) == Reach::Reached);
    for id in ready {
        let mut choice = dir.suggest(id);
        if choice.targets().is_err() {
            choice.code = "l".into();
        }
        return dir.apply(save, &[choice]);
    }
    Ok(false)
}
