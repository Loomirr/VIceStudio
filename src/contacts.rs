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
struct Contact(u32, String, String, bool);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PriorRules {
    assignments: BTreeMap<u32, (String, bool)>,
}

static NAMES: LazyLock<BTreeMap<u32, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/phone-names.json")).expect("native phone names")
});

// Search terms come from game text and cast metadata with a matching contact identifier.
// A name never creates a handset association or grants an action.
static SEARCH: LazyLock<BTreeMap<u32, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/phone-search.json")).expect("phone search names")
});

// A role can be more specific than the displayed name. Never use it for eligibility.
static ROLES: LazyLock<BTreeMap<u32, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/phone-roles.json")).expect("phone role terms")
});

static BOOK: LazyLock<Vec<Contact>> = LazyLock::new(|| {
    let rules: PriorRules = serde_json::from_str(include_str!("../assets/story-contacts.json"))
        .expect("compatible phone rules");
    let verified: BTreeMap<u32, (String, bool)> =
        serde_json::from_str(include_str!("../assets/phone-assignments.json"))
            .expect("observed phone assignments");
    let mut book = Vec::new();
    for (id, (sims, register)) in verified.into_iter().chain(rules.assignments) {
        let label = ROLES
            .get(&id)
            .cloned()
            .or_else(|| SEARCH.get(&id).cloned())
            .unwrap_or_else(|| NAMES[&id].clone());
        book.push(Contact(id, label, sims, register));
    }
    book.sort_by(|a, b| a.1.cmp(&b.1));
    book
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
    search: String,
    saved: bool,
    handset: Option<u32>,
}

fn handset_name(id: u32) -> String {
    match id {
        JASON_SIM => "Jason".into(),
        LUCIA_SIM => "Lucia".into(),
        0x26a2b782 => "Nate".into(),
        _ => format!("{id:08X}"),
    }
}

struct PhoneRow {
    id: u32,
    label: String,
    alias: Option<String>,
    targets: Vec<u32>,
    action: Option<&'static str>,
}

impl PhoneRow {
    fn matches(&self, query: &str, handset: Option<u32>) -> bool {
        handset.is_none_or(|id| self.targets.contains(&id))
            && (query.is_empty()
                || self.label.to_lowercase().contains(query)
                || ROLES.get(&self.id).is_some_and(|s| s.to_lowercase().contains(query))
                || SEARCH.get(&self.id).is_some_and(|s| s.to_lowercase().contains(query))
                || self
                    .alias
                    .as_ref()
                    .is_some_and(|s| s.to_lowercase().contains(query))
                || format!("0x{:08x}", self.id).contains(query))
    }
}

fn rows(dir: &Directory, saved: bool) -> Vec<PhoneRow> {
    if saved {
        let mut result: Vec<_> = dir
            .contacts
            .iter()
            .filter(|(_, (_, ids))| !ids.is_empty())
            .map(|(&id, (_, ids))| PhoneRow {
                id,
                label: NAMES
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("Contact {id:08X}")),
                alias: BOOK
                    .iter()
                    .find(|c| c.0 == id && NAMES.get(&id) != Some(&c.1))
                    .map(|c| c.1.clone()),
                targets: ids.clone(),
                action: None,
            })
            .collect();
        result.sort_by(|a, b| a.label.cmp(&b.label));
        result
    } else {
        BOOK.iter()
            .filter_map(|c| {
                let action = dir.offer(c)?;
                Some(PhoneRow {
                    id: c.0,
                    label: c.1.clone(),
                    alias: NAMES.get(&c.0).filter(|s| **s != c.1).cloned(),
                    targets: phones(&c.2).map(|(id, _)| id).collect(),
                    action: Some(action),
                })
            })
            .collect()
    }
}

impl ContactsPanel {
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|c| c.0) != Some(save.revision()) {
            self.cache = Some((save.revision(), Directory::read(save)));
            self.feedback.clear();
        }
        let mut changed = false;
        ui.collapsing("Phone contacts", |ui| {
            let dir = match &self.cache.as_ref().unwrap().1 {
                Err(e) => { ui.label(e); return; }
                Ok(dir) => dir,
            };
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.saved, false, "Add or restore");
                ui.selectable_value(&mut self.saved, true, "On phone");
                ui.add(egui::TextEdit::singleline(&mut self.search)
                    .desired_width(178.0).hint_text("Find a contact or ID"));
                if !self.search.is_empty() && ui.button("Clear").clicked() { self.search.clear(); }
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.handset, None, "All phones");
                for id in [JASON_SIM, LUCIA_SIM, 0x26a2b782] {
                    ui.selectable_value(&mut self.handset, Some(id), handset_name(id));
                }
            });
            if !self.saved {
                ui.weak("Each change applies to the listed phones. Story events can remove contacts again.");
            }
            let query = self.search.trim().to_lowercase();
            let list = rows(dir, self.saved);
            let visible: Vec<_> = list.iter().filter(|r| r.matches(&query, self.handset)).collect();
            if visible.is_empty() {
                ui.weak(if list.is_empty() && !self.saved {
                    "All available contacts are already assigned."
                } else {
                    "No contacts match this view."
                });
            } else {
                ui.weak(format!("{} of {} contacts", visible.len(), list.len()));
                egui::ScrollArea::vertical()
                    .id_salt(("contact_results", self.saved, self.handset))
                    .max_height(285.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for row in visible {
                            ui.horizontal_wrapped(|ui| {
                                if let Some(action) = row.action
                                    && ui.button(action).clicked() {
                                    match dir.apply(save, &[row.id]) {
                                        Ok(did) => {changed = did; self.feedback.clear();}
                                        Err(e) => self.feedback = e,
                                    }
                                }
                                ui.label(&row.label).on_hover_text(format!("ID {:08X}", row.id));
                                if let Some(other) = &row.alias {
                                    ui.weak(format!("({other})"));
                                }
                                ui.weak(row.targets.iter().copied().map(handset_name).collect::<Vec<_>>().join(" · "));
                            });
                        }
                    });
            }
            if !self.feedback.is_empty() { ui.label(&self.feedback); }
        });
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_book_preserves_order_names_targets_and_registration() {
        use sha2::{Digest, Sha256};
        let menu: Vec<_> = BOOK.iter().map(|c| (c.0, &c.1, &c.2, c.3)).collect();
        assert_eq!(menu.len(), 53);
        assert_eq!(NAMES.len(), 368);
        assert_eq!(BOOK.iter().map(|c| c.0).collect::<BTreeSet<_>>().len(), 53);
        assert_eq!(
            format!("{:x}", Sha256::digest(serde_json::to_vec(&menu).unwrap())),
            "53dce2d7f8a2f001796e86814f8870d1c974ebcf83ab8a00a9874d0a77c904b6"
        );
    }

    #[test]
    fn secondary_phone_roles_preserve_native_search_and_action_scope() {
        assert_eq!(ROLES.len(), 7);
        let mut offered = 0;
        for (&key, term) in ROLES.iter() {
            assert!(!SEARCH.contains_key(&key));
            let row = PhoneRow {
                id: key,
                label: NAMES[&key].clone(),
                alias: None,
                targets: vec![JASON_SIM],
                action: None,
            };
            assert!(row.matches(&term.to_lowercase(), Some(JASON_SIM)));
            assert!(row.matches(&row.label.to_lowercase(), None));
            assert!(!row.matches(&term.to_lowercase(), Some(LUCIA_SIM)));
            if let Some(c) = BOOK.iter().find(|c| c.0 == key) {
                assert_eq!(&c.1, term);
                offered += 1;
            } else {
                assert_eq!(row.label, "Manager");
                assert_eq!(term, "Fleeca bank manager");
            }
        }
        assert_eq!(offered, 5);
        assert_eq!(BOOK.len(), 53);
    }

    #[test]
    fn contact_search_accepts_verified_surnames_without_adding_actions() {
        assert_eq!(SEARCH.len(), 36);
        for name in ["Gustavo Herrera", "Baelux"] {
            let key = crate::save::game_hash(&name.to_lowercase().replace(' ', "_"));
            assert_eq!(SEARCH[&key], name);
            assert!(BOOK.iter().any(|c| c.0 == key && c.1 == name));
        }
        for name in ["Mam Matthews", "Marv Carpenter", "Lori Heder", "Omar Dawoud", "Yago Jimenez"] {
            let key = crate::save::game_hash(&name.to_lowercase().replace(' ', "_"));
            let (first, last) = name.split_once(' ').unwrap();
            assert_eq!(NAMES[&key], first);
            assert!(!BOOK.iter().any(|c| c.0 == key));
            let row = PhoneRow {
                id: key, label: NAMES[&key].clone(), alias: None,
                targets: vec![JASON_SIM], action: None,
            };
            assert!(row.matches(&last.to_lowercase(), Some(JASON_SIM)));
            assert!(!row.matches(&last.to_lowercase(), Some(LUCIA_SIM)));
        }
        for (&key, name) in SEARCH.iter() {
            assert_eq!(crate::save::game_hash(&name.to_lowercase().replace(' ', "_")), key);
            assert!(NAMES.contains_key(&key));
        }
        let key = crate::save::game_hash("nancy_buchanan");
        let contact = PhoneRow {
            id: key, label: NAMES[&key].clone(), alias: None,
            targets: vec![LUCIA_SIM], action: None,
        };
        assert_eq!(contact.label, "Nancy");
        assert!(contact.matches("buchanan", Some(LUCIA_SIM)));
        assert!(!contact.matches("buchanan", Some(JASON_SIM)));
        assert!(contact.action.is_none());
    }

    #[test]
    fn browsing_does_not_add_unmapped_contacts_or_change_the_saved_order() {
        let save = Save::load(include_bytes!("../fixtures/completion-story.jsav")).unwrap();
        let mut dir = Directory::read(&save).unwrap();
        let andres = 0x7deb89e3;
        let unknown = 0xffeeddbb;
        dir.contacts.insert(andres, (0, vec![LUCIA_SIM]));
        dir.contacts
            .insert(unknown, (1, vec![LUCIA_SIM, JASON_SIM]));
        let list = rows(&dir, true);
        assert!(list.iter().all(|r| r.action.is_none()));
        let r = list.iter().find(|r| r.id == andres).unwrap();
        assert!(r.matches("andres", Some(LUCIA_SIM)));
        assert!(r.matches("andrés", None));
        assert!(!r.matches("", Some(JASON_SIM)));
        let extra = list.iter().find(|r| r.id == unknown).unwrap();
        assert!(extra.matches("0xffeedd", None));
        assert_eq!(extra.targets, [LUCIA_SIM, JASON_SIM]);
        assert!(
            rows(&dir, false)
                .iter()
                .all(|r| r.id != unknown && r.id != andres)
        );
    }

    #[test]
    fn late_story_phone_variants_stay_intact_in_a_mixed_request() {
        let mut save = Save::load(include_bytes!("../fixtures/completion-story.jsav")).unwrap();
        let original = save.bytes().to_vec();
        let mut dir = Directory::read(&save).unwrap();
        for (id, handsets) in [
            (0x246b6400, vec![LUCIA_SIM, JASON_SIM]),
            (0x77619651, vec![JASON_SIM, LUCIA_SIM]),
        ] {
            let entry = BOOK.iter().find(|c| c.0 == id).unwrap();
            assert_ne!(phones(&entry.2).map(|p| p.0).collect::<Vec<_>>(), handsets);
            dir.contacts.insert(id, (0, handsets));
            assert!(dir.offer(entry).is_none());
            assert!(dir.apply(&mut save, &[0x6f1bac7b, id]).is_err());
            assert_eq!(save.bytes(), original);
        }
    }

    #[test]
    fn late_story_observations_preserve_registration_and_handset_order() {
        for (id, expected, registered) in [
            (0x58197a18, "lj", true),
            (0x6f1bac7b, "l", false),
            (0xdbb4d5e2, "jl", false),
            (0x24fb352a, "n", true),
        ] {
            let c = BOOK.iter().find(|c| c.0 == id).unwrap();
            assert_eq!((c.2.as_str(), c.3), (expected, registered));
        }
    }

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
