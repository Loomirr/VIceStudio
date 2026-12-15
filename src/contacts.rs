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

#[derive(Default)]
pub struct ContactsPanel {
    cache: Option<Result<Directory, String>>,
    saved: bool,
    search: String,
    filter: Option<u32>,
    selected: Option<Choice>,
    feedback: String,
}
impl ContactsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self
            .cache
            .as_ref()
            .and_then(|c| c.as_ref().ok())
            .is_none_or(|d| d.revision != save.revision())
        {
            self.cache = Some(Directory::read(save));
            self.selected = None;
            self.feedback.clear();
        }
        let mut changed = false;
        ui.collapsing("Phone contacts",|ui|{
    let dir=match self.cache.as_ref().unwrap(){Ok(d)=>d,Err(e)=>{ui.label(e);return}};
    ui.horizontal_wrapped(|ui|{
      for (flag,text) in [(false,"Add or restore"),(true,"On phone")]{
       if ui.selectable_value(&mut self.saved,flag,text).changed(){ self.selected=None;self.filter=None;self.feedback.clear(); }
      }
      if ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(210.).hint_text("Search name or contact ID")).changed(){self.selected=None;self.feedback.clear();}
      if !self.search.is_empty()&&ui.button("Clear").clicked(){self.search.clear();self.selected=None;}
    });
    if self.saved{
      ui.horizontal_wrapped(|ui|{
       ui.selectable_value(&mut self.filter,None,"All phones");
       for (_,id,name) in SIMS{if dir.sims.contains(&id){ui.selectable_value(&mut self.filter,Some(id),name);}}
      });
    }else{
      ui.weak("Pick a contact, then choose who gets the number. Story events may change contacts later.");
    }
    let query=self.search.trim().to_lowercase();
    let mut list=if self.saved{
       dir.records.iter().filter(|(_,(_,p))|!p.is_empty()&&self.filter.is_none_or(|id|p.contains(&id))).map(|(&id,_)|id).collect::<Vec<_>>()
    }else{
       NAMES.keys().copied().filter(|&id|!dir.occupied(id)).collect()
    };
    list.retain(|&id|matches_name(id,&query));
    let mut entries:Vec<_>=list.into_iter().map(|id|(title(id),id)).collect();
    entries.sort();
    if entries.is_empty(){ui.weak("No matching contacts.");return}
    ui.weak(format!("{} contacts",entries.len()));
    let row_height=ui.spacing().interact_size.y.max(26.);
    egui::ScrollArea::vertical().id_salt(("phone_pick",self.saved,self.filter,&query)).max_height(230.).auto_shrink([false,true]).show_rows(ui,row_height,entries.len(),|ui,range|{
     for i in range {
      let (name,id)=&entries[i];
      let id=*id;
      let duplicate=(i>0 && entries[i-1].0==*name)||entries.get(i+1).is_some_and(|r|r.0==*name);
      let mut label=name.clone();
      if let Some(alias)=NAMES.get(&id).filter(|s|*s!=name){label.push_str(&format!("  ·  {alias}"))}
      if duplicate{label.push_str(&format!("  ·  {id:08X}"))}
      if self.saved{
       let detail=dir.records[&id].1.iter().copied().map(handset).collect::<Vec<_>>().join(" + ");
       label.push_str(&format!("   /   {detail}"));
      }else if dir.records.contains_key(&id){label.push_str("   ·   Restore")}
      ui.push_id(id,|ui|{
       let selected=self.selected.as_ref().is_some_and(|c|c.id==id);
       let row=egui::Button::new(label).selected(selected).truncate().min_size(egui::vec2(ui.available_width(),row_height));
       if ui.add(row).on_hover_text(format!("{name} · {id:08X}")).clicked() && !self.saved{
        self.selected=Some(dir.suggest(id));self.feedback.clear();
       }
      });
     }
    });
    let Some(choice)=self.selected.as_mut() else{return};
    ui.separator();
    let id=choice.id;
    let restore=dir.records.contains_key(&id);
    ui.strong(format!("{}   ·   {id:08X}",title(id)));
    if FACTS.handsets.contains_key(&id) && !choice.code.is_empty(){ui.weak("Suggested from a save. Choose phones in the order you want.");}
    else if ROUTES.contains_key(&id) && !choice.code.is_empty(){ui.weak("Suggested from calls and messages. Check the phone before adding.");}
    else {ui.weak("Experimental contact. The game may ignore this number.");}
    ui.horizontal_wrapped(|ui|{
      for (code,sim,name) in SIMS {
        if !dir.sims.contains(&sim){continue}
        let on=choice.code.contains(code);
        if ui.selectable_label(on,name).clicked(){
          if on{choice.code.retain(|c|c!=code)}else{choice.code.push(code)}
          self.feedback.clear();
        }
      }
      if dir.sims.contains(&JASON_SIM)&&dir.sims.contains(&LUCIA_SIM)&&ui.button("Both").on_hover_text("Jason first, then Lucia").clicked(){choice.code="jl".into();}
      if choice.code.len()>1&&ui.button("Reverse order").clicked(){choice.code=choice.code.chars().rev().collect();}
    });
    if dir.can_register(id){
       ui.checkbox(&mut choice.register,"Also register in the story directory")
         .on_hover_text("Creates the contact's directory entry. This does not guarantee a call or unlock a mission.");
    }
    let targets=choice.targets().unwrap_or_default();
    if !targets.is_empty(){
     let summary=targets.iter().copied().map(handset).collect::<Vec<_>>().join(" → ");
     ui.label(format!("{}  /  {summary}",title(id)));
    }
    ui.horizontal_wrapped(|ui|{
      if ui.add_enabled(!targets.is_empty(),egui::Button::new(if restore{"Restore contact"}else{"Add contact"})).clicked(){
         match dir.apply(save,std::slice::from_ref(choice)){
          Ok(value)=>changed=value,Err(error)=>self.feedback=error
         }
      }
      if !self.feedback.is_empty(){ui.label(&self.feedback);}
    });
   });
        changed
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
