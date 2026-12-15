// Labels inferred from JSAV keys and recording context are for display only.
// Domain limits still follow the credited savebrowse.py and player.py research.
#[path = "save_field_finder.rs"]
mod finder;
use crate::save::{Save, raw_at};
use eframe::egui;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};
static NAMES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    include_str!("../assets/studio-fields.tsv")
        .lines()
        .filter(|row| !row.starts_with('#'))
        .map(|row| {
            let (hash, name) = row.split_once('\t').expect("field key and name");
            (hash.to_owned(), name.to_owned())
        })
        .collect()
});
fn label(key: &str) -> &str {
    NAMES
        .get(key.strip_prefix("$0x").unwrap_or(key))
        .map(String::as_str)
        .unwrap_or(key)
}
fn child(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}
fn protected(id: u32) -> bool {
    matches!(
        id,
        0x029bbf82
            | 0x7e56d644
            | 0xd9851844
            | 0xc5c89169
            | 0xe9bcf3c7
            | 0xd3f59a5e
            | 0x0635cbd9
            | 0x6296c122
            | 0x46f14889
            | 0x6ac593ca
    )
}
fn bounds(id: u32, doc: &Value, path: &str) -> Result<Option<(f64, f64)>, String> {
    if protected(id) {
        return Err("This section is read-only in Save data.".into());
    }
    let (parent, key) = path.rsplit_once('/').ok_or("Select a field.")?;
    let mut field = key;
    let mut index = None;
    if let Some(array) = parent.strip_suffix("/$data") {
        index = key.parse::<usize>().ok();
        if let Some(k) = array.rsplit('/').next() {
            field = k;
        }
    }
    let guarded = "This field is controlled by the story or shares state with another field.";
    let range = match (id, field) {
        (0xe528fe31, "$0x4802abf7")
        | (
            0x22a87829,
            "$0x5a5b3473" | "$0x41319109" | "$0xe32a3fbf" | "$0x5a51aa09" | "$0xa166f47a",
        ) => return Err(guarded.into()),
        (0xe528fe31, "$0x0834e1d0") => Some((1., 250.)),
        (0x22a87829, "$0x177caa16") => Some((-100., 4.)),
        (0x22a87829, "$0x749dbb9e") => match index {
            Some(0..=3 | 14 | 17 | 23 | 29..=33) => return Err(guarded.into()),
            Some(24) => Some((0., 100.)),
            Some(9 | 10 | 13 | 15 | 19 | 20 | 35) => Some((0., 99.)),
            _ => None,
        },
        (0x22a87829, "$0xab1347a3") => {
            let r = &doc["$0x7a47cb05"]["$0x22a87829"];
            if r["$0x5a51aa09"] != false
                || r["$0xa166f47a"] != false
                || !r["$0x650b110b"].is_i64()
                || !r[field].is_i64()
            {
                return Err(guarded.into());
            }
            Some((
                r["$0xe32a3fbf"].as_i64().ok_or(guarded)? as f64,
                r["$0x41319109"].as_i64().ok_or(guarded)? as f64,
            ))
        }
        (0x9653b39d, "$0x45b925e3") => Some((
            0.,
            doc.pointer(parent)
                .and_then(|v| v.get("$0x9f8e2fa0"))
                .and_then(Value::as_f64)
                .ok_or(guarded)?,
        )),
        (0x9653b39d, "$0x9f8e2fa0") => Some((0., 150.)),
        _ => None,
    };
    Ok(range)
}
fn apply(save: &mut Save, id: u32, path: &str, old: &str, new: &str) -> Result<bool, String> {
    let doc = save.section_json(id)?;
    let range = bounds(id, &doc, path)?;
    let raw = save.section_bytes(id).ok_or("Missing section.")?;
    let token = raw_at(raw, path)?;
    if token != old {
        return Err("This field changed. Select it again.".into());
    }
    let old_kind = doc.pointer(path).ok_or("Missing field.")?;
    let value: Value =
        serde_json::from_str(new.trim()).map_err(|_| "Enter a valid number or true/false.")?;
    if let Some((min, max)) = range {
        if !value.as_f64().is_some_and(|x| x >= min && x <= max) {
            return Err(format!("Allowed range is {min} to {max}."));
        }
    }
    let text = if old_kind.is_boolean() && value.is_boolean() {
        value.to_string()
    } else if old_kind.is_i64() || old_kind.is_u64() {
        if !value.is_i64() && !value.is_u64() {
            return Err("Enter a whole number.".into());
        }
        value.to_string()
    } else if old_kind.is_f64() {
        let n = value
            .as_f64()
            .filter(|n| n.is_finite() && n.abs() <= 1e12)
            .ok_or("Enter a finite number within ±1 trillion.")?;
        format!("{n:.6}")
    } else {
        return Err("Only numeric and boolean fields are editable here.".into());
    };
    if text == token {
        return Ok(false);
    }
    let start = token.as_ptr() as usize - raw.as_ptr() as usize;
    let mut bytes = Vec::with_capacity(raw.len() + text.len());
    bytes.extend_from_slice(&raw[..start]);
    bytes.extend_from_slice(text.as_bytes());
    bytes.extend_from_slice(&raw[start + token.len()..]);
    let mut next = save.clone();
    next.replace_preserving_size(id, bytes)?;
    if raw_at(
        next.section_bytes(id).ok_or("Missing edited section.")?,
        path,
    )? != text
    {
        return Err("Value failed read-back.".into());
    }
    *save = next;
    Ok(true)
}
#[derive(Default)]
pub struct Browser {
    id: Option<u32>,
    path: String,
    offset: usize,
    filter: String,
    finder: finder::Finder,
    original: Option<Save>,
    changed_only: bool,
    cache: Option<(u64, u32, Value)>,
    edit: Option<(String, String, String)>,
    message: String,
}
impl Browser {
    pub fn has_pending(&self) -> bool {
        self.edit.as_ref().is_some_and(|(_, old, new)| old != new)
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, original: &[u8]) -> bool {
        if self.original.is_none() {
            self.original = Save::load(original).ok();
        }
        let baseline = self.original.as_ref();
        let mut selected = self.id;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.edit.is_none(), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Find a section by name or ID"))
                    .on_hover_text("Filter sections by name or hash");
                ui.checkbox(&mut self.changed_only, "Edited sections only");
            });
        });
        let filtered = self.filter.trim().to_lowercase();
        let choices: Vec<_> = save
            .section_bodies()
            .filter_map(|(id, raw)| {
                let hash = format!("{id:08x}");
                let display = match NAMES.get(&hash) {
                    Some(name) => format!("{name} · {hash}"),
                    None => hash,
                };
                if self.changed_only && baseline.and_then(|s| s.section_bytes(id)) == Some(raw)
                    || !display.to_lowercase().contains(&filtered)
                {
                    return None;
                }
                Some((id, display))
            })
            .collect();
        if self.edit.is_none() && !choices.iter().any(|(id, _)| Some(*id) == selected) {
            selected = choices.first().map(|(i, _)| *i);
        }
        ui.add_enabled_ui(self.edit.is_none(), |ui| {
            egui::ComboBox::from_id_salt("save-sections")
                .selected_text(
                    choices
                        .iter()
                        .find(|(i, _)| Some(*i) == selected)
                        .map(|(_, n)| n.as_str())
                        .unwrap_or("Choose section"),
                )
                .show_ui(ui, |ui| {
                    for (id, name) in &choices {
                        ui.selectable_value(&mut selected, Some(*id), name);
                    }
                });
        });
        if selected != self.id {
            self.path.clear();
            self.offset = 0;
            self.id = selected;
            self.message.clear();
        }
        let Some(id) = selected else {
            ui.label("No matching sections.");
            return false;
        };
        if self.cache.as_ref().map(|(r, i, _)| (*r, *i)) != Some((save.revision(), id)) {
            self.finder.reset();
            match save.section_json(id) {
                Ok(doc) => self.cache = Some((save.revision(), id, doc)),
                Err(e) => {
                    ui.label(e);
                    return false;
                }
            }
        }
        let doc = &self.cache.as_ref().unwrap().2;
        let reveal = self.edit.is_none()
            && self.finder.show(ui, doc, &mut self.path, &mut self.offset);
        let mut jump = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.path.is_empty() && self.edit.is_none(),
                    egui::Button::new("Up one level"),
                )
                .clicked()
            {
                jump = Some(
                    self.path
                        .rsplit_once('/')
                        .map_or("", |(p, _)| p)
                        .to_string(),
                );
            }
            if protected(id) {
                ui.weak("Read only");
            }
            ui.monospace(if self.path.is_empty() {
                "/"
            } else {
                &self.path
            });
        });
        if let Some((path, old, input)) = &mut self.edit {
            ui.label(format!(
                "Edit {}",
                label(path.rsplit('/').next().unwrap_or(""))
            ));
            ui.label(format!("Current value   {old}"));
            if let Some(original) = baseline
                .and_then(|s| s.section_bytes(id))
                .and_then(|raw| raw_at(raw, path).ok())
                .filter(|v| v.len() <= 128 && *v != old.as_str())
            {
                ui.label(format!("Original value at this path   {original}"));
            }
            let mut cancel = false;
            let mut committed = false;
            ui.horizontal_wrapped(|ui| {
                ui.text_edit_singleline(input);
                if ui.button("Apply to draft").clicked() {
                    match apply(save, id, path, old, input) {
                        Ok(did) => {
                            committed = did;
                            cancel = true;
                            self.message.clear()
                        }
                        Err(e) => self.message = e,
                    }
                }
                cancel |= ui.button("Cancel").clicked();
            });
            if cancel {
                self.edit = None
            }
            ui.label(&self.message);
            return committed;
        }
        let Some(node) = doc.pointer(&self.path) else {
            self.path.clear();
            return false;
        };
        let total = node
            .as_object()
            .map(|v| v.len())
            .or_else(|| node.as_array().map(|v| v.len()))
            .unwrap_or(0);
        let mut draw = |key: String, v: &Value| {
            let path = child(&self.path, &key);
            ui.horizontal_wrapped(|ui| {
                let active = self.finder.selected(&self.path, &key);
                let caption = |s: String| {
                    let text = egui::RichText::new(s);
                    if active { text.strong().color(crate::studio_ui::ICE) } else { text }
                };
                let annotate = |response: egui::Response| {
                    if active && reveal {
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if key.starts_with("$0x") && label(&key) != key {
                        response.on_hover_text(format!("{key}  ·  Inferred field name"))
                    } else {
                        response
                    }
                };
                if let Some(n) = v
                    .as_object()
                    .map(|o| o.len())
                    .or_else(|| v.as_array().map(|a| a.len()))
                {
                    if annotate(ui.button(caption(format!("{}  ›  {n}", label(&key))))).clicked() {
                        jump = Some(path)
                    }
                } else {
                    annotate(ui.label(caption(label(&key).to_owned())));
                    let text = v.to_string();
                    ui.monospace(text.chars().take(100).collect::<String>());
                    if (v.is_number() || v.is_boolean())
                        && bounds(id, doc, &path).is_ok()
                        && ui.small_button("Edit").clicked()
                    {
                        if let Ok(raw) = raw_at(save.section_bytes(id).unwrap(), &path) {
                            self.edit = Some((path, raw.into(), raw.into()));
                            self.message.clear();
                        }
                    }
                }
            });
        };
        if let Some(obj) = node.as_object() {
            for (k, v) in obj.iter().skip(self.offset).take(40) {
                draw(k.clone(), v)
            }
        } else if let Some(arr) = node.as_array() {
            for (i, v) in arr.iter().enumerate().skip(self.offset).take(40) {
                draw(i.to_string(), v)
            }
        }
        if total > 40 {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.offset > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.offset = self.offset.saturating_sub(40)
                }
                ui.label(format!(
                    "{}–{} of {total}",
                    self.offset + 1,
                    (self.offset + 40).min(total)
                ));
                if ui
                    .add_enabled(self.offset + 40 < total, egui::Button::new("Next"))
                    .clicked()
                {
                    self.offset += 40
                }
            });
        }
        if let Some(next) = jump {
            self.path = next;
            self.offset = 0;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_names_match_the_exact_case_sensitive_save_key() {
        assert_eq!(NAMES.len(), 631);
        assert_eq!(label("$0x49c1a68a"), "OutfitFavouriteItemSaveData");
        assert_eq!(label("$0xdc7073fc"), "VehicleModItemSaveData");
        assert_eq!(label("$0x8272bc03"), "PreferredActiveOutfitSlot");
        for (key, name) in NAMES.iter() {
            assert_eq!(key, &format!("{:08x}", crate::save::game_hash(name)));
            assert_eq!(label(&format!("$0x{key}")), name);
        }
        assert_eq!(label("$0xbf2c8a79"), "gameShapeId");
        assert_eq!(label("$0xbd63ec24"), "$0xbd63ec24");
    }

    #[test]
    fn story_limits_and_paired_fields_are_guarded() {
        let empty = serde_json::json!({});
        assert!(bounds(0x7e56d644, &empty, "/0").is_err());
        assert!(bounds(0x22a87829, &empty, "/x/$0x749dbb9e/$data/30").is_err());
        assert_eq!(
            bounds(0x22a87829, &empty, "/x/$0x749dbb9e/$data/10").unwrap(),
            Some((0., 99.))
        );
        assert!(bounds(0x22a87829, &empty, "/x/$0xab1347a3").is_err());
        assert_eq!(child("/a", "a/b~c"), "/a/a~1b~0c");
    }

}
