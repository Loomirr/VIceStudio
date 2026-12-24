//! VIce's Lucia appearance builder. Game identifiers and render data credited in CREDITS.md.
use super::*;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{collections::BTreeSet, sync::LazyLock};

type Part = [u32; 2];

#[derive(Deserialize)]
struct Style {
    head: u32,
    groups: [Vec<Part>; 3],
    worn: Vec<Part>,
    clothing: Vec<u32>,
    lead: usize,
    render: Vec<usize>,
}
#[derive(Deserialize)]
struct Library {
    roles: BTreeMap<u32, usize>,
    choices: [Style; 4],
    render: Vec<Box<RawValue>>,
}
static LIB: LazyLock<Library> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/native-lucia-looks.json")).expect("built-in Lucia data")
});

fn id(raw: &str) -> Result<u32, String> {
    let row: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    hash(&row[KIT]["$data"]).ok_or_else(|| "Missing appearance ID.".into())
}
fn role(k: u32) -> Option<usize> {
    if matches!(k, 0xc4a50ff5 | 0x776b20b8 | 0x72c83830) {
        return None;
    }
    LIB.roles
        .get(&k)
        .copied()
        .or_else(|| super::super::kits().contains_key(&k).then_some(1))
}
fn part([k, s]: Part) -> String {
    serde_json::json!({(KIT):{"$data":format!("0x{k:08x}")},(STATE):{"$data":format!("0x{s:08x}")}})
        .to_string()
}
fn rows(s: &str) -> Result<Vec<&RawValue>, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}
fn replace_groups(old: &str, style: &Style) -> Result<String, String> {
    let mut seen = [false; 3];
    let mut new = Vec::new();
    for row in rows(old)? {
        match role(id(row.get())?) {
            None => new.push(row.get().to_owned()),
            Some(g) if !seen[g] => {
                seen[g] = true;
                new.extend(style.groups[g].iter().copied().map(part));
            }
            Some(_) => {}
        }
    }
    if !seen[0] {
        return Err("Unrecognized face layout. Use a regular Lucia save.".into());
    }
    if !seen[2] {
        new.extend(style.groups[2].iter().copied().map(part))
    }
    if !seen[1] {
        new.extend(style.groups[1].iter().copied().map(part))
    }
    Ok(format!("[{}]", new.join(",")))
}
fn cache(
    old: &str,
    style: &Style,
    keep_clothes: bool,
    render: &[Box<RawValue>],
) -> Result<(String, usize), String> {
    let original = rows(old)?;
    if original.len() != 23 {
        return Err(
            "This cache already contains extra entries. Restore the original look first.".into(),
        );
    }
    let mut ids = BTreeSet::new();
    let mut entries = Vec::new();
    let mut split = 0;
    for (n, &i) in style.render.iter().enumerate() {
        let row = render.get(i).ok_or("Unknown render entry.")?.get();
        let kit = id(row)?;
        if keep_clothes && style.clothing.contains(&kit) {
            continue;
        }
        if !ids.insert(kit) {
            return Err("Conflicting preset entries.".into());
        }
        entries.push(row);
        if n < style.lead {
            split += 1
        }
    }
    if !style
        .worn
        .iter()
        .all(|[k, _]| ids.contains(k) || (keep_clothes && style.clothing.contains(k)))
        || style.lead > 10
    {
        return Err("Incomplete preset data.".into());
    }
    let mut reserved = Vec::new();
    let mut empty = Vec::new();
    for (i, row) in original.iter().enumerate() {
        let k = id(row.get())?;
        if ids.contains(&k) {
            return Err(
                "A preset part is already present in this cache. Use the original save.".into(),
            );
        }
        if (12..22).contains(&i) {
            if k == 0 {
                empty.push(row.get())
            } else {
                reserved.push(row.get())
            }
        }
    }
    entries.splice(split..split, reserved);
    entries.extend(
        empty
            .into_iter()
            .take(10usize.saturating_sub(entries.len())),
    );
    entries.insert(10, original[22].get());
    entries.splice(..0, original[..12].iter().map(|r| r.get()));
    Ok((format!("[{}]", entries.join(",")), entries.len()))
}
fn assemble(base: &Look, style: &Style, keep_clothes: bool) -> Result<Look, String> {
    if base.owner != Body::Lucia || base.head != 0x144e6ee3 {
        return Err("Start with Lucia’s original appearance or import it from your backup.".into());
    }
    let mut next = base.clone();
    next.head = style.head;
    next.name = face(style.head).ok_or("Unknown preset head.")?.1;
    for (&key, (_, raw)) in &mut next.fields {
        match key {
            0 => (*raw, next.cache) = cache(raw, style, keep_clothes, &LIB.render)?,
            WORN => {
                let mut active = Vec::new();
                if keep_clothes {
                    for row in rows(raw)? {
                        let k = id(row.get())?;
                        if role(k).is_none()
                            && !style
                                .worn
                                .iter()
                                .any(|p| p[0] == k && !style.clothing.contains(&k))
                        {
                            active.push(row.get().to_owned());
                        }
                    }
                }
                active.extend(
                    style
                        .worn
                        .iter()
                        .filter(|p| !keep_clothes || !style.clothing.contains(&p[0]))
                        .copied()
                        .map(part),
                );
                next.pieces = active.len();
                *raw = format!("[{}]", active.join(","));
            }
            _ => *raw = replace_groups(raw, style)?,
        }
    }
    Ok(next)
}
#[path = "jason_look.rs"]
mod jason;
#[path = "npc_picker.rs"]
pub(super) mod npc;
pub(super) use jason::{HAIR as DREADS, KB, check_kodak, check_kodak_look, show_jason};

use crate::appearance::barber;
// Keep the wardrobe and salon edits atomic. A purchased style can take precedence
// over the NPC hair on load; not yet confirmed after a reload in game.
fn stage_lucia(save: &mut Save, next: &Look) -> Result<(), String> {
    let mut trial = save.clone();
    barber::clear_scalp_for_look(&mut trial, Body::Lucia)?;
    apply_with_size(&mut trial, next, save.byte_len())?;
    *save = trial;
    Ok(())
}

pub(super) fn validate_import(save: &Save, current: &Look) -> Result<bool, String> {
    if current.owner == Body::Lucia && LIB.choices.iter().any(|s|s.head==current.head) {
        check_preset(save,current)?;
        return Ok(true);
    }
    Ok(false)
}

fn check_preset(save: &Save, current: &Look) -> Result<(), String> {
    let style = LIB
        .choices
        .iter()
        .find(|s| s.head == current.head)
        .ok_or("Unknown preset.")?;
    if current.owner != Body::Lucia || inspect(save, Body::Lucia)? != *current {
        return Err("Reopen the original slot and apply a fresh Lucia preset.".into());
    }
    // A player hairstyle replaces the preset's own hair in every record, by design.
    let base = &current.fields[&BASE_LOOK].1;
    let swapped = |k: u32| npc::is_hair(k) && !base.contains(&format!("0x{k:08x}"));
    let cache: Vec<Value> =
        serde_json::from_str(&current.fields[&0].1).map_err(|e| e.to_string())?;
    let worn: Vec<Value> =
        serde_json::from_str(&current.fields[&WORN].1).map_err(|e| e.to_string())?;
    for &i in &style.render {
        let expected = LIB.render[i].get();
        let k = id(expected)?;
        if style.clothing.contains(&k) || swapped(k) {
            continue;
        }
        let expected: Value = serde_json::from_str(expected).map_err(|e| e.to_string())?;
        if !cache
            .iter()
            .filter(|r| hash(&r[KIT]["$data"]) == Some(k))
            .eq([&expected])
        {
            return Err(
                "Incomplete render data. Apply the preset again on an original copy.".into(),
            );
        }
    }
    for &[k, state] in &style.worn {
        if !style.clothing.contains(&k)
            && !swapped(k)
            && !worn
                .iter()
                .filter(|r| hash(&r[KIT]["$data"]) == Some(k))
                .map(|r| hash(&r[STATE]["$data"]))
                .eq([Some(state)])
        {
            return Err("Incomplete worn look. Apply the preset again on an original copy.".into());
        }
    }
    Ok(())
}

fn repair_old_lucia(save: &mut Save, current: &Look) -> Result<(), String> {
    check_preset(save, current)?;
    let mut draft = save.clone();
    barber::clear_scalp_for_look(&mut draft, Body::Lucia)?;
    if draft.revision() == save.revision() {
        return Err("No salon conflict found.".into());
    }
    check_preset(&draft, current)?;
    *save = draft;
    Ok(())
}

pub(super) fn repair_salon(
    ui: &mut egui::Ui,
    save: &mut Save,
    current: &Look,
    msg: &mut String,
    salon: &Result<Option<u32>, String>,
) -> bool {
    if !LIB.choices.iter().any(|s| s.head == current.head) {
        return false;
    }
    ui.label("Load as Jason, switch to Lucia, then reload the same manual slot if needed.");
    match salon {
        Ok(Some(_)) => {
            ui.colored_label(PINK,"A salon hairstyle is still active. It may override the NPC hair when the game loads.");
            if ui.button("Clear conflicting salon hairstyle").clicked() {
                match repair_old_lucia(save, current) {
                    Ok(()) => {
                        *msg = "Removed only Lucia’s salon hairstyle. Undo restores it.".into();
                        return true;
                    }
                    Err(e) => *msg = e,
                }
            }
        }
        Ok(None) => {
            ui.colored_label(ICE, "No salon hairstyle override");
        }
        Err(e) => {
            ui.colored_label(PINK, e);
        }
    }
    false
}

#[derive(Default)]
pub(super) struct Studio {
    pick: usize,
    keep_clothes: bool,
    applied_mode: bool,
    // The entire draft must still be the one produced by this operation.
    restore: Option<(Save, u64)>,
}
impl Studio {
    pub(super) fn select_mandy(&mut self) {
        if let Some(i)=LIB.choices.iter().position(|style|face(style.head).is_some_and(|(_,name)|name=="Mandy")) {
            self.pick=i;
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        current: &Look,
        msg: &mut String,
        linked_original: Option<&Save>,
    ) -> bool {
        ui.separator();
        ui.strong("Lucia presets");
        ui.horizontal_wrapped(|ui| {
            for (n, style) in LIB.choices.iter().enumerate() {
                if ui
                    .selectable_value(&mut self.pick, n, face(style.head).unwrap().1)
                    .changed()
                {
                    msg.clear()
                }
            }
        });
        let style = &LIB.choices[self.pick];
        let label = face(style.head).unwrap().1;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.keep_clothes, false, "Preset outfit");
            ui.selectable_value(&mut self.keep_clothes, true, "Keep Lucia’s outfit");
        });
        let clothes = if self.keep_clothes {
            "Original clothing".to_owned()
        } else {
            format!("{} preset garments", style.clothing.len())
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ICE, format!("{label}  ·  Face, hair and body  ·  {clothes}"));
            if style.head == 0xda41b1ae {
                crate::studio_ui::Console::PlayStation.confirmed(ui, "Mandy’s appearance worked after loading the same manual save twice. Clothing combinations can vary.");
            }
        });
        ui.label("Replaces Lucia’s salon hairstyle. Named outfits stay saved. Test on a spare manual slot.");
        let snapshot = self
            .restore
            .as_ref()
            .filter(|(_, revision)| *revision == save.revision());
        if snapshot.is_none() && current.head != 0x144e6ee3 {
            ui.weak("To switch looks, undo the last appearance edits or import Lucia from your original save.");
            return false;
        }
        let mut restore = false;
        let mut stage = false;
        ui.horizontal_wrapped(|ui| {
            stage = ui
                .add_enabled(
                    current.head != style.head || self.applied_mode != self.keep_clothes,
                    studio_ui::primary(&format!("Apply {label} to draft")),
                )
                .clicked();
            restore = ui
                .add_enabled(
                    snapshot.is_some(),
                    egui::Button::new("Restore original look"),
                )
                .clicked();
        });
        if !restore && !stage {
            return false;
        }
        let original = snapshot
            .map(|(s, _)| s)
            .or(linked_original)
            .unwrap_or(save)
            .clone();
        if restore {
            *save = original;
            self.restore = None;
            *msg = "Lucia’s original look, salon and outfit selection restored.".into();
            return true;
        }
        let result = (|| {
            let mut draft = prepare(&original, Body::Lucia)?.unwrap_or_else(|| original.clone());
            let base = inspect(&draft, Body::Lucia)?;
            let next = assemble(&base, style, self.keep_clothes)?;
            stage_lucia(&mut draft, &next)?;
            *save = draft;
            Ok::<_, String>(next)
        })();
        match result {
            Ok(next) => {
                *msg = format!("{} appearance staged. Export a copy to test it.", next.name);
                self.applied_mode = self.keep_clothes;
                self.restore = Some((original, save.revision()));
                true
            }
            Err(e) => {
                *msg = e;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucia_preset_integrity() {
        assert_eq!(role(0x144e6ee3), Some(0));
        for k in [0xc4a50ff5, 0x776b20b8, 0x72c83830] {
            assert_eq!(role(k), None)
        }
        for style in &LIB.choices {
            assert_eq!(face(style.head).unwrap().0, Body::Lucia);
            let mut found = BTreeSet::new();
            let kits: BTreeSet<_> = style
                .groups
                .iter()
                .flatten()
                .chain(&style.worn)
                .map(|p| p[0])
                .collect();
            for &i in &style.render {
                let entry = LIB.render[i].get();
                let k = id(entry).unwrap();
                assert!(found.insert(k) && kits.contains(&k));
                let row: Value = serde_json::from_str(entry).unwrap();
                for &[_, s] in style.worn.iter().filter(|p| p[0] == k) {
                    assert!(
                        row["$0xebacf18c"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|v| hash(&v[STATE]["$data"]) == Some(s)),
                        "{k:08x} missing {s:08x}"
                    );
                }
            }
            assert!(style.worn.iter().all(|p| found.contains(&p[0])));
        }
    }


}
