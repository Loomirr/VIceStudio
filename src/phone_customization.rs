//! SIM preferences live separately from the character's phone-mod inventory.
use crate::{
    armory,
    contacts::{JASON_SIM, LUCIA_SIM, PHONES, SECTION, sim_id},
    package::Package,
    save::{Save, game_hash},
};
use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

const RINGTONE: &str = "$0xdc742dba";
const THEME: &str = "$0x056fb7e4";
const INV: u32 = 0xd3f59a5e;
const OWNERS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const MAIN: &str = "$0xfc8f2620";
const FLAGS: &str = "$0x63b44f39";
const CASE_MOUNT: u32 = 0x851847c4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Owner {
    #[default]
    Lucia,
    Jason,
}

impl Owner {
    fn name(self) -> &'static str {
        match self {
            Self::Lucia => "Lucia",
            Self::Jason => "Jason",
        }
    }

    fn sim(self) -> u32 {
        match self {
            Self::Lucia => LUCIA_SIM,
            Self::Jason => JASON_SIM,
        }
    }

    fn index(self) -> usize {
        usize::from(self == Self::Jason)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PhoneStyle {
    wallpaper: u32,
    ringtone: u32,
}

fn word(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| {
            value
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .map(|n| n as u32)
        })
}

impl PhoneStyle {
    fn read(doc: &Value, owner: Owner) -> Result<(usize, Self), String> {
        let rows = doc
            .pointer(PHONES)
            .and_then(Value::as_array)
            .ok_or("Missing SIM settings.")?;
        let mut matches = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| sim_id(row) == Some(owner.sim()));
        let (index, row) = matches
            .next()
            .ok_or("This save has no SIM settings for this character.")?;
        if matches.next().is_some() {
            return Err("This save has duplicate SIM settings for this character.".into());
        }
        let style = Self {
            wallpaper: word(&row[THEME])
                .filter(|id| *id <= u8::MAX.into())
                .ok_or("Unrecognized wallpaper field.")?,
            ringtone: word(&row[RINGTONE]).ok_or("Unrecognized ringtone field.")?,
        };
        Ok((index, style))
    }

    fn write(self, save: &mut Save, owner: Owner) -> Result<bool, String> {
        let doc = save.section_json(SECTION)?;
        let (index, before) = Self::read(&doc, owner)?;
        let mut edits = Vec::new();
        if self.wallpaper != before.wallpaper {
            edits.push((format!("{PHONES}/{index}/{THEME}"), json!(self.wallpaper)));
        }
        if self.ringtone != before.ringtone {
            let path = format!("{PHONES}/{index}/{RINGTONE}");
            let value = if doc
                .pointer(&path)
                .and_then(Value::as_i64)
                .is_some_and(|n| n < 0)
            {
                json!(self.ringtone as i32)
            } else {
                json!(self.ringtone)
            };
            edits.push((path, value));
        }
        if edits.is_empty() {
            return Ok(false);
        }
        let mut staged = save.clone();
        staged.patch_section(
            SECTION,
            &edits
                .iter()
                .map(|(path, value)| (path.as_str(), value.clone()))
                .collect::<Vec<_>>(),
        )?;
        if Self::read(&staged.section_json(SECTION)?, owner)? != (index, self) {
            return Err("Phone settings failed read-back.".into());
        }
        *save = staged;
        Ok(true)
    }
}

// Models, owners and labels from the pinned item catalog and game label tables.
const CASES: [(Owner, u32, &str); 3] = [
    (Owner::Lucia, 0x075e9cd4, "Magenta"),
    (Owner::Jason, 0x840502d0, "Dark Olive"),
    (Owner::Jason, 0x6bb8a2bb, "Keep Clear"),
];

struct CaseView {
    owner_index: usize,
    parent: u64,
    cases: Vec<armory::InventoryRow>,
}

impl CaseView {
    fn read(data: &Value, owner: Owner) -> Result<Self, String> {
        let people = data
            .pointer(OWNERS)
            .and_then(Value::as_array)
            .ok_or("Missing character inventory.")?;
        let mut people = people.iter().enumerate().filter(|(_, person)| {
            word(&person["$0x3e226822"]) == Some(0xc0000002 + owner.index() as u32)
        });
        let (owner_index, person) = people.next().ok_or("Missing character inventory.")?;
        if people.next().is_some() {
            return Err("Ambiguous character inventory.".into());
        }
        let containers = armory::inventory_rows(person, 4)?;
        let mut roots = containers.iter().filter(|row| {
            row.item == game_hash("character")
                && row.slot
                    == game_hash(["slotid_character_0", "slotid_character_1"][owner.index()])
        });
        let root = roots.next().ok_or("Missing character container.")?.guid;
        let main = armory::inventory_rows(person, 0)?;
        let mut phones = main.iter().filter(|row| {
            row.parent == root
                && row.item == game_hash("phone_mod_container")
                && row.slot == game_hash("slotid_phone_mods")
        });
        let parent = phones
            .next()
            .ok_or("Missing character phone container.")?
            .guid;
        if roots.next().is_some() || phones.next().is_some() {
            return Err("Ambiguous character phone container.".into());
        }
        let mut seen = BTreeSet::new();
        let cases: Vec<_> = main
            .into_iter()
            .filter(|row| row.parent == parent && row.slot == CASE_MOUNT)
            .collect();
        if cases
            .iter()
            .any(|row| row.quantity != 1 || !seen.insert(row.item))
            || cases.iter().filter(|row| row.equipped).count() > 1
        {
            return Err("This phone has duplicate cases or an unsupported equipment state.".into());
        }
        Ok(Self {
            owner_index,
            parent,
            cases,
        })
    }

    fn equipped(&self) -> Option<u32> {
        self.cases
            .iter()
            .find(|row| row.equipped)
            .map(|row| row.item)
    }
}

fn case_name(id: u32) -> String {
    CASES.iter().find(|(_, item, _)| *item == id).map_or_else(
        || format!("Case {id:08X}"),
        |(_, _, name)| (*name).to_owned(),
    )
}

fn equip_case(save: &mut Save, owner: Owner, id: u32) -> Result<bool, String> {
    if CASES
        .iter()
        .any(|&(who, item, _)| who != owner && item == id)
    {
        return Err("Choose a case documented for this character.".into());
    }
    let inv = save.section_json(INV)?;
    let cases = CaseView::read(&inv, owner)?;
    if cases.equipped() == Some(id) {
        return Ok(false);
    }
    armory::validate_inventory(&inv, owner.index())?;
    let path = format!("{OWNERS}/{}", cases.owner_index);
    let person = inv.pointer(&path).ok_or("Missing character inventory.")?;
    let mut person = person.clone();
    let flags = person[MAIN]
        .get_mut(FLAGS)
        .ok_or("Missing saved equipment flags.")?;
    let flags = if flags.is_array() {
        flags.as_array_mut()
    } else {
        flags["$data"].as_array_mut()
    }
    .ok_or("Unrecognized equipment flags.")?;
    for row in &cases.cases {
        flags[row.index] = json!(row.item == id);
    }
    if !cases.cases.iter().any(|row| row.item == id) {
        if !CASES
            .iter()
            .any(|&(who, item, _)| who == owner && item == id)
        {
            return Err("Choose a case documented for this character.".into());
        }
        let guid = armory::next_inventory_guid(&inv, owner.index())?;
        armory::add_inventory_child(&mut person, guid, cases.parent, id, CASE_MOUNT, 1, true)?;
    }
    let mut staged = save.clone();
    staged.patch_section(INV, &[(&path, person)])?;
    let after = staged.section_json(INV)?;
    armory::validate_inventory(&after, owner.index())?;
    let checked = CaseView::read(&after, owner)?;
    if checked.parent != cases.parent
        || checked.equipped() != Some(id)
        || cases.cases.iter().any(|row| {
            !checked
                .cases
                .iter()
                .any(|after| after.guid == row.guid && after.item == row.item)
        })
    {
        return Err("The equipped phone case failed read-back.".into());
    }
    *save = staged;
    Ok(true)
}

#[derive(Default)]
pub(crate) struct Panel {
    owner: Owner,
    cache: Option<(
        u64,
        Owner,
        Result<PhoneStyle, String>,
        Result<CaseView, String>,
    )>,
    choice: Option<PhoneStyle>,
    wallpapers: [BTreeSet<u32>; 2],
    tones: [BTreeSet<u32>; 2],
    message: String,
}

fn ringtone_name(id: u32) -> String {
    for index in [1, 2] {
        if id == game_hash(&format!("cellphone_ringtone_{index:02}")) {
            return format!("Ringtone {index:02}");
        }
    }
    format!("Ringtone {id:08X}")
}

impl Panel {
    fn read_choices(&mut self, path: &Path) -> Result<(), String> {
        let package = Package::open(path)?;
        if package.slots.len() != 1 {
            return Err("Choose an export containing a single readable story slot.".into());
        }
        let save = Save::load(&package.read_slot(0)?)?;
        let (_, style) = PhoneStyle::read(&save.section_json(SECTION)?, self.owner)?;
        self.wallpapers[self.owner.index()].insert(style.wallpaper);
        self.tones[self.owner.index()].insert(style.ringtone);
        self.choice = Some(style);
        self.message =
            "Read this character’s wallpaper and ringtone from the selected save.".into();
        Ok(())
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let previous = self.owner;
        ui.horizontal_wrapped(|ui| {
            for owner in [Owner::Lucia, Owner::Jason] {
                ui.selectable_value(&mut self.owner, owner, owner.name());
            }
        });
        if previous != self.owner {
            self.message.clear();
        }
        let owner = self.owner;
        if self.cache.as_ref().map(|(r, o, ..)| (*r, *o)) != Some((save.revision(), owner)) {
            let style = save
                .section_json(SECTION)
                .and_then(|doc| PhoneStyle::read(&doc, owner).map(|(_, style)| style));
            let cases = save
                .section_json(INV)
                .and_then(|doc| CaseView::read(&doc, owner));
            self.choice = style.as_ref().ok().copied();
            self.cache = Some((save.revision(), owner, style, cases));
            self.wallpapers[owner.index()].extend([1, 11]);
            self.tones[owner.index()].extend([
                game_hash("cellphone_ringtone_01"),
                game_hash("cellphone_ringtone_02"),
            ]);
        }
        if ui.button("Read phone choices from a save…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Choose a readable story slot")
                .pick_file()
            && let Err(problem) = self.read_choices(&path)
        {
            self.message = problem;
        }
        let (_, _, style, cases) = self.cache.as_ref().unwrap();
        let wallpapers = &self.wallpapers[owner.index()];
        let tones = &self.tones[owner.index()];
        let mut style_edit = None;
        let mut case_edit = None;
        match (style, &mut self.choice) {
            (Ok(current), Some(choice)) => {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("phone-wallpaper")
                        .selected_text(format!("Wallpaper {}", choice.wallpaper))
                        .show_ui(ui, |ui| {
                            for theme in wallpapers.iter().copied().chain(
                                [current.wallpaper]
                                    .into_iter()
                                    .filter(|n| !wallpapers.contains(n)),
                            ) {
                                ui.selectable_value(
                                    &mut choice.wallpaper,
                                    theme,
                                    format!("Wallpaper {theme}"),
                                );
                            }
                        });
                    egui::ComboBox::from_id_salt("phone-ringtone")
                        .selected_text(ringtone_name(choice.ringtone))
                        .show_ui(ui, |ui| {
                            for tone in tones.iter().copied().chain(
                                [current.ringtone]
                                    .into_iter()
                                    .filter(|n| !tones.contains(n)),
                            ) {
                                ui.selectable_value(
                                    &mut choice.ringtone,
                                    tone,
                                    ringtone_name(tone),
                                );
                            }
                        });
                    if ui
                        .add_enabled(
                            choice != current,
                            crate::studio_ui::primary("Apply phone settings"),
                        )
                        .clicked()
                    {
                        style_edit = Some(*choice);
                    }
                });
                ui.weak("Choices use recorded save IDs. In-game names and appearance still need verification.");
            }
            (Err(problem), _) => {
                ui.weak(problem);
            }
            _ => {}
        }
        match cases {
            Ok(cases) => {
                ui.heading("Phone case");
                let current = cases.equipped();
                if let Some(id) = current {
                    ui.label(format!("Equipped · {}", case_name(id)));
                }
                ui.horizontal_wrapped(|ui| {
                    for row in cases.cases.iter().filter(|row| !row.equipped) {
                        if ui
                            .button(format!("Equip {}", case_name(row.item)))
                            .clicked()
                        {
                            case_edit = Some(row.item);
                        }
                    }
                    for &(_, id, label) in CASES.iter().filter(|(who, id, _)| {
                        *who == owner && !cases.cases.iter().any(|row| row.item == *id)
                    }) {
                        if ui.button(format!("Add and equip {label}")).clicked() {
                            case_edit = Some(id);
                        }
                    }
                });
            }
            Err(problem) => {
                ui.weak(problem);
            }
        }
        let edited = style_edit
            .map(|style| (style.write(save, owner), "Phone settings updated."))
            .or_else(|| case_edit.map(|id| (equip_case(save, owner, id), "Phone case updated.")));
        let changed = match edited {
            Some((Ok(true), message)) => {
                self.message = message.into();
                true
            }
            Some((Err(problem), _)) => {
                self.message = problem;
                false
            }
            _ => false,
        };
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        changed
    }
}

#[cfg(test)]
mod tests {

}
