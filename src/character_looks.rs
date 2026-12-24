//! Native same-player transfer and locally assembled presets.
//! Head identifiers come from game assets, scripts and game-written saves.
use super::{APPEARANCE, BASE_LOOK, Body, KIT, KITS, PLAYERS, RECORDS, STATE, Save, hash};
use crate::{
    save::raw_at,
    session::{Draft, Source},
    studio_ui::{self, ICE, PINK},
};
use eframe::egui;
use serde_json::Value;
use std::collections::BTreeMap;
#[path = "lucia_presets.rs"]
mod presets;
#[path = "look_reload.rs"]
mod reload;
#[path = "look_trial.rs"]
mod trial;
#[path = "look_import.rs"]
mod transfer;
pub(super) fn compare_reload(before: &Save, after: &Save) -> String {
    [Body::Lucia, Body::Jason]
        .into_iter()
        .filter_map(|b| reload::compare(before, after, b).ok())
        .collect::<Vec<_>>()
        .join("\n")
}
pub(super) const WORN: u32 = 0x9d26590d;
pub(super) const CACHE: &str = "$0xcabbe057";
pub(super) use presets::npc::is_hair;
const LINKS: [&str; 2] = ["$0x6a7e136d", "$0x8272bc03"];
fn face(id: u32) -> Option<(Body, &'static str)> {
    use Body::*;
    Some(match id {
        0x144e6ee3 => (Lucia, "Lucia"),
        0x1ffa54dc => (Jason, "Jason"),
        presets::KB => (Jason, "Kodak Black"),
        0xda41b1ae => (Lucia, "Mandy"),
        0xe76ee9cc => (Lucia, "Vicki"),
        0xf65486ab => (Lucia, "Sexyy Red"),
        0xcc0ba891 => (Lucia, "Valentina"),
        0x9ab7ebb0 => (Lucia, "Andrea"),
        0x66e4bb62 => (Lucia, "Andy"),
        0x8ad32a86 => (Lucia, "Annabelle"),
        0xdbe215df => (Lucia, "Bailey"),
        0x711ce662 => (Lucia, "Briana"),
        0x20142892 => (Lucia, "Celine"),
        0x372943f0 => (Lucia, "Jaylah"),
        0xabc637da => (Lucia, "Story look 36"),
        0xab8c5674 => (Jason, "Story look 35"),
        0x88989292 => (Jason, "Andrés"),
        0xe8f3995d => (Jason, "Billy"),
        0x73ddd848 => (Jason, "Bledar"),
        0xd23f954d => (Jason, "Bush"),
        0x83bcfe34 => (Jason, "Cal"),
        0x24e85ddc => (Jason, "Castro"),
        0xaffe2bd3 => (Jason, "Chester"),
        0x51afebc3 => (Jason, "César"),
        0x6ee26d93 => (Jason, "Danny"),
        0xb427eaad => (Jason, "DJ TipDollaz"),
        0xd6567005 => (Jason, "Donnie"),
        0x97ef7dc3 => (Jason, "Doug"),
        0xf4181c4f => (Jason, "Dre’Quan"),
        0x5a35aa86 => (Jason, "DWNPLY"),
        0xedfbd8fa => (Jason, "Elonzo"),
        0x6113cbf7 => (Jason, "Erjon"),
        0x7d5f3924 => (Jason, "Gustavo"),
        0xc54d178f => (Jason, "Halifax"),
        _ => return presets::npc::identify(id),
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Look {
    owner: Body,
    head: u32,
    name: &'static str,
    fields: BTreeMap<u32, (String, String)>,
    pieces: usize,
    cache: usize,
}
fn inspect(save: &Save, owner: Body) -> Result<Look, String> {
    let doc = save.section_json(APPEARANCE)?;
    let raw = save
        .section_bytes(APPEARANCE)
        .ok_or("Missing appearance section.")?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing character records.")?;
    let mut matches = players
        .iter()
        .enumerate()
        .filter(|(_, p)| hash(&p["$key"]) == Some(owner.player()));
    let (n, p) = matches.next().ok_or("No matching character.")?;
    if matches.next().is_some() {
        return Err("Ambiguous character records.".into());
    }
    if LINKS.iter().any(|&k| hash(&p[k]["$data"]) != Some(WORN)) {
        return Err("Switch to a regular unsaved outfit in-game before transferring this look. Named outfit slots are protected.".into());
    }
    let cache = p[CACHE].as_array().ok_or("Missing appearance cache.")?;
    if !(23..=128).contains(&cache.len())
        || cache
            .iter()
            .any(|v| hash(&v[KIT]["$data"]).is_none() || !v["$0xebacf18c"].is_array())
    {
        return Err("Unsupported appearance cache.".into());
    }
    let mut fields = BTreeMap::new();
    let path = format!("{PLAYERS}/{n}/{CACHE}");
    fields.insert(0, (path.clone(), raw_at(raw, &path)?.to_owned()));
    let mut head = None;
    let mut pieces = 0;
    for (i, row) in p[RECORDS]
        .as_array()
        .ok_or("No appearance records.")?
        .iter()
        .enumerate()
    {
        let Some(key) = hash(&row["$key"]) else {
            continue;
        };
        if !matches!(key, BASE_LOOK | 0x2750d0b2 | WORN)
            && key
                != match owner {
                    Body::Lucia => 0x13cbed55,
                    Body::Jason => 0xa714bf1a,
                }
        {
            continue;
        }
        let list = row[KITS].as_array().ok_or("Missing kit list.")?;
        if key != BASE_LOOK && key != WORN && list.is_empty() {
            continue;
        }
        if list.is_empty() || list.len() > 256 {
            return Err("Invalid appearance kit count.".into());
        }
        let mut heads = vec![];
        for entry in list {
            let kit = hash(&entry[KIT]["$data"]).ok_or("Unrecognized kit ID.")?;
            if entry.as_object().map(|v| v.len()) != Some(2)
                || hash(&entry[STATE]["$data"]).is_none()
            {
                return Err("Unrecognized kit state.".into());
            }
            if let Some((kind, label)) = face(kit) {
                if kind != owner && !presets::npc::has_rendered_head(cache, kit) {
                    return Err("Face and character type disagree.".into());
                }
                heads.push((kit, label));
            }
        }
        if key == WORN {
            pieces = list.len();
        } else {
            let [one] = heads.as_slice() else {
                return Err("A look has no unique recognized face. No changes made.".into());
            };
            if head.replace(*one).is_some_and(|old| old != *one) {
                return Err("Story variants have different faces.".into());
            }
        }
        let path = format!("{PLAYERS}/{n}/{RECORDS}/{i}/{KITS}");
        if fields
            .insert(key, (path.clone(), raw_at(raw, &path)?.to_owned()))
            .is_some()
        {
            return Err("Duplicate look record.".into());
        }
    }
    if ![BASE_LOOK, WORN].iter().all(|k| fields.contains_key(k)) {
        return Err("Incomplete look records.".into());
    }
    let (head, mut name) = head.ok_or("No recognized face.")?;
    if head == presets::KB {
        if presets::npc::hitman(cache) {
            name = "Niko (cache variant)";
        } else {
            // A chosen hairstyle replaces the dreads in every record, by design.
            let own_hair = fields[&BASE_LOOK].1.contains(&format!("0x{:08x}", presets::DREADS));
            presets::check_kodak_look(cache, &fields[&WORN].1, own_hair)?;
        }
    }
    if name != owner.name()
        && (!cache.iter().any(|r| hash(&r[KIT]["$data"]) == Some(head))
            || !fields[&WORN].1.contains(&format!("0x{head:08x}")))
    {
        return Err(format!(
            "{name} has no matching worn face and render-cache entry. This look is incomplete."
        ));
    }
    Ok(Look {
        owner,
        head,
        name,
        fields,
        pieces,
        cache: cache.len(),
    })
}
#[cfg(test)]
fn apply(save: &mut Save, donor: &Look) -> Result<(), String> {
    apply_with_size(save, donor, save.byte_len())
}
fn apply_with_size(save: &mut Save, donor: &Look, original_size: usize) -> Result<(), String> {
    let target = inspect(save, donor.owner)?;
    if !target.fields.keys().eq(donor.fields.keys()) {
        return Err("Different story look layouts. Choose a compatible donor.".into());
    }
    let raw = save
        .section_bytes(APPEARANCE)
        .ok_or("Missing appearance section.")?;
    let mut changes = Vec::new();
    for (key, (path, old)) in &target.fields {
        let value = &donor.fields[key].1;
        if value == old {
            continue;
        }
        let original = raw_at(raw, path)?;
        let at = original.as_ptr() as usize - raw.as_ptr() as usize;
        changes.push((at..at + original.len(), value.as_bytes()));
    }
    if changes.is_empty() {
        return Err("These appearances are already identical.".into());
    }
    changes.sort_by_key(|(range, _)| range.start);
    let mut patched = raw.to_vec();
    for (range, bytes) in changes.into_iter().rev() {
        patched.splice(range, bytes.iter().copied());
    }
    let next = save.with_section_from_draft(APPEARANCE, patched, original_size)?;
    let result = inspect(&next, donor.owner)?;
    if donor
        .fields
        .iter()
        .any(|(key, (_, wanted))| result.fields.get(key).is_none_or(|(_, got)| got != wanted))
    {
        return Err("The copied look failed read-back.".into());
    }
    *save = next;
    Ok(())
}
// Prepare a private staging copy. A slot pointer can refer to a named outfit
// even when the game has a distinct, fully populated worn record.
fn prepare(save: &Save, body: Body) -> Result<Option<Save>, String> {
    let doc = save.section_json(APPEARANCE)?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing players.")?;
    let (at, p) = players
        .iter()
        .enumerate()
        .find(|(_, p)| hash(&p["$key"]) == Some(body.player()))
        .ok_or("Missing appearance.")?;
    let mut patches = Vec::new();
    for id in LINKS {
        let k = hash(&p[id]["$data"]).ok_or("Missing active outfit link.")?;
        if k != WORN {
            patches.push((
                format!("{PLAYERS}/{at}/{id}/$data"),
                serde_json::json!(format!("0x{WORN:08x}")),
            ));
        }
    }
    if patches.is_empty() {
        return Ok(None);
    }
    let mut draft = save.clone();
    draft.patch_sections(BTreeMap::from([(APPEARANCE, patches)]))?;
    inspect(&draft, body)?;
    Ok(Some(draft))
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Library,
    Presets,
    Compare,
}
#[derive(Default)]
pub(super) struct Panel {
    trial: Option<trial::Trial>,
    mode: Mode,
    salon: Option<(u64, Body, Result<Option<u32>, String>)>,
    npc: presets::npc::Browser,
    detached: Option<Save>,
    presets: presets::Studio,
    source: Option<Source>,
    donor: Option<(Option<usize>, transfer::Import)>,
    comparison: Option<String>,
    current: Option<(u64, Body, Result<Look, String>)>,
    message: String,
}
impl Panel {
    pub(super) fn open_preset(&mut self, jason: bool) {
        self.mode = Mode::Presets;
        if !jason { self.presets.select_mandy(); }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, body: Body, original:&[u8]) -> bool {
        if self
            .current
            .as_ref()
            .is_none_or(|(rev, b, _)| *rev != save.revision() || *b != body)
        {
            self.detached = None;
            let inspected = prepare(save, body).and_then(|draft| {
                self.detached = draft;
                inspect(self.detached.as_ref().unwrap_or(save), body)
            });
            self.current = Some((save.revision(), body, inspected));
            self.trial = if self.detached.is_none() {
                self.current.as_ref().and_then(|(_, _, r)| r.as_ref().ok())
                    .and_then(|look| trial::Trial::available(save, look))
            } else { None };
            self.comparison = None;
            self.donor = None;
            self.message.clear();
        }
        let staging = self.detached.is_some();
        let destination = save;
        let (save, linked_original) = match self.detached.as_mut() {
            Some(copy) => (copy, Some(&*destination)),
            None => (&mut *destination, None),
        };
        let mut changed = false;
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.mode, Mode::Library, "NPC library");
                ui.selectable_value(&mut self.mode, Mode::Presets, "Presets");
                ui.selectable_value(&mut self.mode, Mode::Compare, "Compare & import");
                if let Ok(current) = &self.current.as_ref().unwrap().2 {
                    ui.colored_label(ICE, format!("Current look · {}", current.name))
                        .on_hover_text(format!("{} worn pieces · {} cache entries\nVoice, story and abilities stay with the original protagonist.",current.pieces,current.cache));
                }
            });
            #[cfg(feature = "ui-capture")]
            if std::env::var_os("VICE_PREVIEW_LOOK_REFERENCE").is_some() { self.mode = Mode::Compare; }
            if staging {
                ui.colored_label(ICE,"Applying a look will switch out of your saved outfit. You keep the outfit.");
            }
            if self.mode != Mode::Library && self.salon.as_ref()
                .is_none_or(|(revision, owner, _)| *revision != save.revision() || *owner != body) {
                self.salon=Some((save.revision(),body,super::barber::current_item(save,body,0x68146fbf)));
            }
            if self.mode == Mode::Compare {
                changed = transfer::show(ui,save,body,linked_original,original,
                    self.current.as_ref().unwrap().2.as_ref(),
                    &self.salon.as_ref().unwrap().2,
                    &mut self.source,&mut self.donor,&mut self.comparison,&mut self.message);
                return;
            }
            let current = match &self.current.as_ref().unwrap().2 {
                Err(msg) => {
                    ui.colored_label(PINK, msg);
                    self.npc.show(ui, body, None, &mut self.message);
                    return;
                }
                Ok(look) => look,
            };
            if self.mode == Mode::Library {
                if !studio_ui::focus_mode(ui.ctx()) && ui.available_width()>=975. && ui.ctx().screen_rect().height()>=715. {
                    let w=(ui.available_width()*0.29).min(356.);
                    let h=if ui.ctx().screen_rect().height()>=790.{413.}else{362.};
                    ui.horizontal_top(|ui|{
                        let (r,_)=ui.allocate_exact_size(egui::vec2(w,h),egui::Sense::hover());
                        studio_ui::portrait(ui,r,body==Body::Jason);
                        ui.painter().text(r.left_bottom()+egui::vec2(17.,-103.),egui::Align2::LEFT_TOP,"EDITING CHARACTER",egui::FontId::monospace(11.5),studio_ui::WHITE);
                        studio_ui::headline(ui,r.left_bottom()+egui::vec2(15.,-74.),body.name(),44.,true);
                        ui.add_space(7.);
                        ui.vertical(|ui|{
                            ui.set_width(ui.available_width());
                            changed=self.npc.show(ui,body,Some((save,current)),&mut self.message);
                        });
                    });
                } else {
                    changed = self.npc.show(ui, body, Some((save, current)), &mut self.message);
                }
                if changed {
                    self.donor = None;
                    ui.colored_label(ICE, &self.message);
                }
                return;
            }
            let salon = &self.salon.as_ref().unwrap().2;
            if self.mode == Mode::Presets {
                if let Some(test) = self.trial
                    && test.show(ui, save, current, &mut self.message)
                {
                    changed = true;
                    return;
                }
                changed = if body == Body::Lucia {
                    presets::repair_salon(ui, save, current, &mut self.message, salon)
                        || self.presets.show(ui, save, current, &mut self.message, linked_original)
                } else {
                    presets::show_jason(ui, save, current, &mut self.message, salon)
                };
                if changed {
                    self.donor = None;
                }
                if !self.message.is_empty() {
                    ui.colored_label(ICE, &self.message);
                }
                return;
            }
        });
        if changed && let Some(draft) = self.detached.take() {
            *destination = draft;
        }
        changed
    }
}
#[cfg(test)]
mod tests {


}

/// Apply every built-in NPC look to a fresh copy and hand it to `check`.
#[cfg(test)]
pub(super) fn every_npc_look(base: &Save, mut check: impl FnMut(&Save, Body)) {
    for body in [Body::Lucia, Body::Jason] {
        let mut start = base.clone();
        if let Some(ready) = prepare(&start, body).unwrap() {
            start = ready;
        }
        let look = inspect(&start, body).unwrap();
        presets::npc::each_stage(&start, &look, |save| check(save, body));
    }
}
#[cfg(test)]
pub(super) fn still_valid(save: &Save, body: Body) {
    inspect(save, body).unwrap();
}
/// Lucia's current head, and a slot where she wears `head`. Steps out of a saved
/// outfit first, as the panel does.
#[cfg(test)]
pub(super) fn with_lucia_look(base: &Save, head: u32) -> (u32, Save) {
    let mut save = prepare(base, Body::Lucia).unwrap().unwrap_or_else(|| base.clone());
    let look = inspect(&save, Body::Lucia).unwrap();
    if matches!(look.head, 0x1ffa54dc | 0x144e6ee3) {
        presets::npc::stage_head(&mut save, &look, head);
    }
    assert_eq!(inspect(&save, Body::Lucia).unwrap().head, head);
    (look.head, save)
}
