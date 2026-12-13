// Save Garage 1.55.0 phonecontacts.py, with contact mappings credited in CREDITS.md.
use crate::save::{Save, raw_at};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(crate) const SECTION: u32 = 0x96f1a1c3;
const INDEX: u32 = 0xe576e2f2;
const LIST: &str = "/$0x24d043f2/$0x96f1a1c3/$0x45a134ec/$0x3c6eac0e";
pub(crate) const PHONES: &str = "/$0x24d043f2/$0x96f1a1c3/$0x45a134ec/$0x30aa3b16";
pub(crate) const LUCIA_SIM: u32 = 0x1786051b;
pub(crate) const JASON_SIM: u32 = 0x87435872;
const REG: &str = "/$0x7a47cb05/$0xe576e2f2/$0xb75e2e50";
const CID: &str = "$0xd9cd190c";
const TARGET: &str = "$0x6c35465f";
const SUG: &str = "$0x26ca8c5c";
const FLAGS: &str = "$0x67d26872";
const OWNER: &str = "$0x8c060170";
const ERR: &str = "Unrecognized phone contact layout.";
#[derive(Deserialize)]
struct Contact(u32, String, String, bool);
static BOOK: LazyLock<Vec<Contact>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/story-contacts.json"))
        .expect("bundled contact catalogue")
});
fn phones(code: &str) -> impl Iterator<Item = (u32, &'static str)> + '_ {
    code.chars().map(|c| match c {
        'j' => (JASON_SIM, "Jason"),
        'l' => (LUCIA_SIM, "Lucia"),
        'n' => (0x26a2b782, "Nate"),
        _ => unreachable!("bundled phone code"),
    })
}
fn number(v: &Value) -> Option<u32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    if s.len() != 8 {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

pub(crate) fn sim_id(row: &Value) -> Option<u32> {
    number(&row["$0xdba48883"]["$data"])
}
struct Directory {
    contacts: BTreeMap<u32, (usize, Vec<u32>)>,
    sims: BTreeSet<u32>,
    keys: Vec<String>,
    index: Vec<u32>,
    index_keys: Vec<String>,
}
fn keys(row: &Value, required: &[&str]) -> Result<Vec<String>, String> {
    let obj = row.as_object().ok_or(ERR)?;
    if obj.len() != required.len() || required.iter().any(|k| !obj.contains_key(*k)) {
        return Err(ERR.into());
    }
    Ok(obj.keys().cloned().collect())
}
impl Directory {
    fn read(save: &Save) -> Result<Self, String> {
        let doc = save.section_json(SECTION)?;
        let idx = save.section_json(INDEX)?;
        let sims = doc
            .pointer(PHONES)
            .and_then(Value::as_array)
            .ok_or(ERR)?
            .iter()
            .map(|r| sim_id(r).ok_or(ERR))
            .collect::<Result<_, _>>()?;
        let rows = doc.pointer(LIST).and_then(Value::as_array).ok_or(ERR)?;
        let order = keys(rows.first().ok_or(ERR)?, &[CID, TARGET, SUG])?;
        let mut contacts = BTreeMap::new();
        for (i, r) in rows.iter().enumerate() {
            if keys(r, &[CID, TARGET, SUG])? != order || !r[SUG].is_boolean() {
                return Err(ERR.into());
            }
            let id = i32::try_from(r[CID].as_i64().ok_or(ERR)?).map_err(|_| ERR)? as u32;
            let targets = r[TARGET]
                .as_array()
                .ok_or(ERR)?
                .iter()
                .map(|v| number(&v["$data"]).ok_or(ERR))
                .collect::<Result<_, _>>()?;
            if contacts.insert(id, (i, targets)).is_some() {
                return Err(ERR.into());
            }
        }
        let entries = idx.pointer(REG).and_then(Value::as_array).ok_or(ERR)?;
        let index_keys = entries
            .first()
            .map(|r| keys(r, &["$key", FLAGS, OWNER]))
            .transpose()?
            .unwrap_or_else(|| ["$key", FLAGS, OWNER].map(String::from).into());
        let mut index = Vec::new();
        for row in entries {
            let k = number(&row["$key"]).ok_or(ERR)?;
            if keys(row, &["$key", FLAGS, OWNER])? != index_keys
                || !row[FLAGS].is_i64()
                || !row[OWNER].is_i64()
                || index.last().is_some_and(|prev| *prev >= k)
            {
                return Err(ERR.into());
            }
            index.push(k);
        }
        Ok(Self {
            contacts,
            sims,
            keys: order,
            index,
            index_keys,
        })
    }
    fn offer(&self, c: &Contact) -> Option<&'static str> {
        if !phones(&c.2).all(|(id, _)| self.sims.contains(&id)) {
            return None;
        }
        match self.contacts.get(&c.0) {
            Some((_, p)) if p.is_empty() => Some("Restore"),
            None => Some("Add"),
            _ => None,
        }
    }
    fn apply(&self, save: &mut Save, ids: &[u32]) -> Result<bool, String> {
        if ids.is_empty() {
            return Ok(false);
        }
        let mut seen = BTreeSet::new();
        let mut restores = Vec::new();
        let mut adds = Vec::new();
        let mut registrations = BTreeMap::new();
        for &id in ids {
            let c = BOOK.iter().find(|c| c.0 == id).ok_or(ERR)?;
            let action = self
                .offer(c)
                .ok_or("This contact already has a phone or is unavailable.")?;
            if !seen.insert(id) {
                return Err("Duplicate contact choice.".into());
            }
            let targets = phones(&c.2)
                .map(|(p, _)| json!({"$data":format!("0x{p:08x}")}))
                .collect::<Vec<_>>();
            if action == "Restore" {
                restores.push((
                    format!("{LIST}/{}/{TARGET}", self.contacts[&id].0),
                    json!(targets),
                ));
            } else {
                let row = json!({(CID):id as i32,(TARGET):targets,(SUG):false});
                adds.push(ordered(&row, &self.keys));
                if c.3 && self.index.binary_search(&id).is_err() {
                    registrations.insert(
                        id,
                        ordered(
                            &json!({"$key":format!("0x{id:08x}"),(FLAGS):1,(OWNER):2}),
                            &self.index_keys,
                        ),
                    );
                }
            }
        }
        let mut next = save.clone();
        if !restores.is_empty() {
            next.patch_sections(BTreeMap::from([(SECTION, restores)]))?
        }
        if !adds.is_empty() {
            let raw = next.section_bytes(SECTION).ok_or(ERR)?;
            let end = raw_at(raw, &format!("{LIST}/{}", self.contacts.len() - 1))?;
            let pos = end.as_ptr() as usize - raw.as_ptr() as usize + end.len();
            next.replace_preserving_size(
                SECTION,
                insert(raw, &[(pos, format!(",{}", adds.join(",")))]),
            )?;
        }
        if !registrations.is_empty() {
            let raw = next.section_bytes(INDEX).ok_or(ERR)?;
            let mut inserts: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for (id, rec) in registrations {
                inserts
                    .entry(self.index.partition_point(|&k| k < id))
                    .or_default()
                    .push(rec);
            }
            let mut edits = Vec::new();
            for (i, records) in inserts {
                let joined = records.join(",");
                let (s, offset, text) = if self.index.is_empty() {
                    (raw_at(raw, REG)?, 1, joined)
                } else if i == self.index.len() {
                    let last = raw_at(raw, &format!("{REG}/{}", i - 1))?;
                    (last, last.len(), format!(",{joined}"))
                } else {
                    (raw_at(raw, &format!("{REG}/{i}"))?, 0, format!("{joined},"))
                };
                edits.push((s.as_ptr() as usize - raw.as_ptr() as usize + offset, text));
            }
            next.replace_preserving_size(INDEX, insert(raw, &edits))?;
        }
        let after = Self::read(&next)?;
        for c in BOOK.iter().filter(|c| seen.contains(&c.0)) {
            if after.contacts.get(&c.0).map(|(_, p)| p)
                != Some(&phones(&c.2).map(|(id, _)| id).collect())
            {
                return Err("Phone assignment failed verification.".into());
            }
            if !self.contacts.contains_key(&c.0) && c.3 && after.index.binary_search(&c.0).is_err()
            {
                return Err("Phone registration failed verification.".into());
            }
        }
        *save = next;
        Ok(true)
    }
}
fn ordered(row: &Value, order: &[String]) -> String {
    let obj: serde_json::Map<_, _> = order.iter().map(|k| (k.clone(), row[k].clone())).collect();
    Value::Object(obj).to_string()
}
fn insert(raw: &[u8], edits: &[(usize, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + edits.iter().map(|(_, s)| s.len()).sum::<usize>());
    let mut cursor = 0;
    for (pos, s) in edits {
        out.extend_from_slice(&raw[cursor..*pos]);
        out.extend_from_slice(s.as_bytes());
        cursor = *pos
    }
    out.extend_from_slice(&raw[cursor..]);
    out
}
#[derive(Default)]
pub struct ContactsPanel {
    cache: Option<(u64, Result<Directory, String>)>,
    feedback: String,
}
impl ContactsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|c| c.0) != Some(save.revision()) {
            self.cache = Some((save.revision(), Directory::read(save)))
        }
        let mut changed = false;
        ui.collapsing("Phone contacts",|ui|{
            match &self.cache.as_ref().unwrap().1{
                Err(e)=>{ui.label(e);}
                Ok(dir)=>{
                    ui.label("Contacts go to the phones recorded for them in story saves. The story can remove them again.");
                    let mut count=0;
                    for c in BOOK.iter(){
                        if let Some(action)=dir.offer(c){
                            count+=1;
                            ui.horizontal_wrapped(|ui|{
                                if ui.button(action).clicked(){
                                    match dir.apply(save,&[c.0]){Ok(did)=>{changed=did;self.feedback.clear()},Err(e)=>self.feedback=e}
                                }
                                ui.label(&c.1);
                                ui.weak(phones(&c.2).map(|(_,name)|name).collect::<Vec<_>>().join(" · "));
                            });
                        }
                    }
                    if count==0{ui.label("All supported contacts are already assigned.");}
                }
            }
            if !self.feedback.is_empty(){ui.label(&self.feedback);}
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_and_register_with_empty_index_preserve_existing_assignments() {
        let mut save = Save::load(include_bytes!("../fixtures/completion-story.jsav")).unwrap();
        let dir = Directory::read(&save).unwrap();
        dir.apply(&mut save, &[0x6f1bac7b, 0x86199a43]).unwrap();
        let after = Directory::read(&save).unwrap();
        assert_eq!(after.contacts[&0x6f1bac7b].1, vec![0x1786051b]);
        assert_eq!(after.contacts[&0x86199a43].1, vec![0x87435872, 0x1786051b]);
        assert_eq!(after.index, vec![0x86199a43]);
        let original = save.bytes();
        assert!(after.apply(&mut save, &[0x6f1bac7b]).is_err());
        assert_eq!(save.bytes(), original);
    }
}
