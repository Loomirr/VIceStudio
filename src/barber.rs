//! Purchased scalp styles, dyes, and Jason's beard, using attributed item/kit mappings.
use super::{
    APPEARANCE, BASE, Body, KIT, KITS, OUTFIT_SLOTS, PLAYERS, RECORDS, STATE, Save, face_kits, hash,
};
use crate::{armory, save::game_hash};
use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};

const INVENTORY: u32 = 0xd3f59a5e;
const OWNERS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const MAIN: &str = "$0xfc8f2620";
const BEARD_SLOT: u32 = 0x1eeeb258;
const COLOUR_SLOT: u32 = 0x104ddb0a;
const SCALP_STYLE: u32 = 0x68146fbf;
const SCALP_COLOUR: u32 = 0xc428c925;

struct ScalpChoice {
    body: Body,
    style: bool,
    item: u32,
    name: &'static str,
    evidence: &'static str,
}

pub(super) fn offers_dye(body: Body, id: u32) -> bool {
    scalp_catalogue()
        .iter()
        .any(|item| !item.style && item.evidence == "menu" && item.body == body && item.item == id)
}

fn scalp_catalogue() -> &'static [ScalpChoice] {
    static DATA: OnceLock<Vec<ScalpChoice>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("../assets/scalp-salon.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let parts: Vec<_> = line.split('\t').collect();
                let [body, kind, id, name, evidence] = parts.as_slice() else {
                    panic!("salon catalogue columns");
                };
                ScalpChoice {
                    body: match *body {
                        "L" => Body::Lucia,
                        "J" => Body::Jason,
                        _ => unreachable!("salon character"),
                    },
                    style: match *kind {
                        "style" => true,
                        "colour" => false,
                        _ => unreachable!("salon category"),
                    },
                    item: u32::from_str_radix(id, 16).expect("salon item ID"),
                    name: if *evidence == "fit" {
                        super::kits().get(&u32::from_str_radix(id, 16).unwrap())
                            .map_or(*name, |kit| kit.name)
                    } else { *name },
                    evidence,
                }
            })
            .collect()
    })
    .as_slice()
}
const BEARDS: &[(&str, u32, u32)] = &[
    ("Heavy Stubble", 0x43987b75, 0x6ce0ddaa),
    ("Light Growth", 0xd1259691, 0xbd527351),
    ("Medium Growth", 0xdf1c327e, 0x7b5b5658),
    ("Patchy Chevron & Goatee", 0xb5a160bd, 0xa2793f3a),
    ("Smart Stubble", 0x96d6a1f0, 0x6527af78),
    ("Wispy Horseshoe & Growth", 0x8b570c29, 0xd4d4a60c),
];
struct Colour {
    name: &'static str,
    item: u32,
    shades: [u32; 4],
}
const COLOURS: &[Colour] = &[
    Colour {
        name: "Blonde Ash",
        item: 0x60f85e8e,
        shades: [0x55df024b, 0x10a378ae, 0x17ac4f72, 0x11ab0a19],
    },
    Colour {
        name: "Dark Chestnut Brown",
        item: 0x83aa2aea,
        shades: [0x1ca0b427, 0x95d358b0, 0xd78b3d56, 0xaa2d3930],
    },
    Colour {
        name: "Intense Jet Black",
        item: 0x922b201d,
        shades: [0x4f935c6b, 0xef637836, 0x515bc092, 0x3821c17d],
    },
    Colour {
        name: "Intense Light Blonde",
        item: 0x458f434e,
        shades: [0x7f232e65, 0x5c4b22e5, 0x89976e69, 0x8d129233],
    },
    Colour {
        name: "Light Brown",
        item: 0x7e926c2d,
        shades: [0x30979494, 0xfe27ba29, 0x5ac72b90, 0xcc90b7fd],
    },
];
const COLOUR_CATALOGUE: &[u32] = &[
    0x0a583c2e, 0x0dd7d3d0, 0x0f893530, 0x14cea566, 0x2b7910ff, 0x30808f68, 0x3233c81b, 0x34e9bb0d,
    0x37c7ec24, 0x3a7a2f01, 0x3c481c27, 0x458f434e, 0x45d17a9b, 0x4c110104, 0x57a81e4c, 0x5b204000,
    0x5dc7f8d4, 0x60f85e8e, 0x637514cf, 0x646dac8e, 0x6d0dc655, 0x70c5acd5, 0x76a70332, 0x7e926c2d,
    0x7f2549e1, 0x83aa2aea, 0x84947373, 0x88b22352, 0x922b201d, 0x95eef727, 0xa1a05ca2, 0xa20bacf8,
    0xa4a8f773, 0xa7316c3c, 0xb5617cb0, 0xbd83d07c, 0xc45d63f4, 0xc498014d, 0xc68cbd2b, 0xcea0725e,
    0xe1a4dcb9, 0xe40e9604, 0xe9320a85, 0xfe4c15fc, 0xff32a24a,
];

fn column_number(value: &Value) -> Option<u64> {
    value.as_i64().map(|n| n as u64).or_else(|| value.as_u64())
}

struct ShopSlot<'a> {
    index: usize,
    owner: &'a Value,
    wardrobe: u64,
    row: Option<armory::InventoryRow>,
}

fn shop_slot(data: &Value, body: Body, slot: u32) -> Result<ShopSlot<'_>, String> {
    let owners = data
        .pointer(OWNERS)
        .and_then(Value::as_array)
        .ok_or("Missing character inventories.")?;
    let owner_index = usize::from(body == Body::Jason);
    let mut matching = owners.iter().enumerate().filter(|(_, node)| {
        column_number(&node["$0x3e226822"])
            .is_some_and(|id| id as u32 == 0xc0000002 + owner_index as u32)
    });
    let (index, owner) = matching.next().ok_or("Missing character inventory.")?;
    if matching.next().is_some() {
        return Err("Ambiguous character inventory.".into());
    }
    let mut rows = (0..5)
        .map(|list| armory::inventory_rows(owner, list))
        .collect::<Result<Vec<_>, _>>()?;
    let main = std::mem::take(&mut rows[0]);
    let containers = &rows[4];
    let mut roots = containers.iter().filter(|row| {
        row.item == game_hash("character")
            && row.slot == game_hash(["slotid_character_0", "slotid_character_1"][owner_index])
    });
    let root = roots.next().ok_or("Missing character container.")?.guid;
    let mut wardrobes = main.iter().filter(|row| {
        row.parent == root
            && row.item == game_hash("wardrobe")
            && row.slot == game_hash("slotid_wardrobe")
    });
    let wardrobe = wardrobes.next().ok_or("Missing character wardrobe.")?.guid;
    if roots.next().is_some() || wardrobes.next().is_some() {
        return Err("Ambiguous character wardrobe.".into());
    }
    let mut existing = main
        .into_iter()
        .filter(|row| row.parent == wardrobe && row.slot == slot);
    let row = existing.next();
    if existing.next().is_some() || row.as_ref().is_some_and(|row| row.quantity != 1) {
        return Err("This salon slot has an unsupported inventory layout.".into());
    }
    Ok(ShopSlot {
        index,
        owner,
        wardrobe,
        row,
    })
}

pub(super) fn current_item(save: &Save, body: Body, slot: u32) -> Result<Option<u32>, String> {
    let data = save.section_json(INVENTORY)?;
    Ok(shop_slot(&data, body, slot)?.row.map(|row| row.item))
}

pub(super) fn scalp_name(body: Body, id: u32) -> Option<&'static str> {
    scalp_catalogue().iter().find(|s|s.body==body && s.style && s.item==id).map(|s|s.name)
}

// A story hair kit conflicts with the purchased scalp row. Only touch the
// single verified salon item, leaving dyes, beard and other equipment alone.
pub(super) fn clear_scalp_for_look(save: &mut Save, body: Body) -> Result<(), String> {
    clear_verified_scalp(save, body, false)
}

pub(super) fn clear_verified_scalp(save: &mut Save, body: Body, kodak: bool) -> Result<(), String> {
    let data = save.section_json(INVENTORY)?;
    let slot = shop_slot(&data, body, SCALP_STYLE)?;
    let Some(row) = slot.row else { return Ok(()) };
    if !scalp_catalogue()
        .iter()
        .any(|s| s.style && s.body == body && s.item == row.item)
        && !face_kits::is_scalp_style(row.item)
        && !(kodak && body == Body::Jason && row.item == 0xc19cac13)
    {
        return Err(format!(
            "Unknown {} hairstyle item {:08X}. No edits applied.",
            body.name(), row.item
        ));
    }
    let edits = armory::remove_inventory_leaves(
        slot.owner,
        &format!("{OWNERS}/{}", slot.index),
        &[(0, row.index)],
        &[],
    )?;
    save.patch_sections(BTreeMap::from([(INVENTORY, edits)]))?;
    if current_item(save, body, SCALP_STYLE)?.is_some() {
        return Err("Could not verify the hairstyle change.".into());
    }
    Ok(())
}

// A single opt-in test on a copy. No generic removal of unknown salon items.
pub(super) fn remove_shaped_stubble(save: &mut Save) -> Result<(), String> {
    let data = save.section_json(INVENTORY)?;
    let slot = shop_slot(&data, Body::Jason, BEARD_SLOT)?;
    let row = slot.row.filter(|r| r.item == 0xaa57d686).ok_or("Expected Shaped Stubble.")?;
    let edits = armory::remove_inventory_leaves(
        slot.owner, &format!("{OWNERS}/{}", slot.index), &[(0, row.index)], &[],
    )?;
    save.patch_sections(BTreeMap::from([(INVENTORY, edits)]))
}

pub(super) fn update_item(
    save: &mut Save,
    body: Body,
    slot: u32,
    item: u32,
) -> Result<bool, String> {
    let data = save.section_json(INVENTORY)?;
    let ShopSlot {
        index,
        owner,
        wardrobe,
        row,
    } = shop_slot(&data, body, slot)?;
    let equipped = row.as_ref().is_some_and(|row| row.equipped);
    if row.as_ref().is_some_and(|row| row.item == item) {
        return Ok(false);
    }
    let guid = armory::next_inventory_guid(&data, usize::from(body == Body::Jason))?;
    let path = format!("{OWNERS}/{index}");
    if let Some(row) = row {
        let parents = owner
            .pointer("/$0xd558e4da/$data")
            .and_then(Value::as_array)
            .ok_or("Missing wardrobe parent links.")?;
        if parents
            .iter()
            .any(|value| column_number(value) == Some(row.guid))
        {
            return Err("The current barber item is referenced by another inventory row.".into());
        }
        save.patch_sections(BTreeMap::from([(
            INVENTORY,
            vec![
                (
                    format!("{path}/{MAIN}/$0xb4bfeab1/$data/{}", row.index),
                    json!(guid as i64),
                ),
                (
                    format!("{path}/{MAIN}/$0xbe8e255c/$data/{}", row.index),
                    json!(item),
                ),
            ],
        )]))?;
    } else {
        let mut updated = owner.clone();
        armory::main_inventory_child(&mut updated, guid, wardrobe, item, slot)?;
        save.patch_sections(BTreeMap::from([(INVENTORY, vec![(path.clone(), updated)])]))?;
    }
    let data = save.section_json(INVENTORY)?;
    let rows = armory::inventory_rows(
        data.pointer(&path)
            .ok_or("Missing character inventory after the edit.")?,
        0,
    )?;
    if !rows.iter().any(|row| {
        row.guid == guid
            && row.parent == wardrobe
            && row.slot == slot
            && row.item == item
            && row.quantity == 1
            && row.equipped == equipped
    }) {
        return Err("Barber inventory edit failed read-back.".into());
    }
    Ok(true)
}

fn kit(id: u32) -> Value {
    json!({(KIT): {"$data": format!("0x{id:08x}")}, (STATE): {"$data": format!("0x{BASE:08x}")}})
}

fn colour_look(kits: &[Value], colour: &Colour) -> Option<Vec<Value>> {
    let ids = kits
        .iter()
        .map(|entry| {
            hash(&entry[STATE]["$data"])?;
            hash(&entry[KIT]["$data"])
        })
        .collect::<Option<Vec<_>>>()?;
    if !ids.iter().copied().any(face_kits::is_scalp_style) {
        return None;
    }
    let is_worn = |id| COLOURS.iter().any(|entry| entry.item == id);
    let is_shade = |id| COLOURS.iter().any(|entry| entry.shades.contains(&id));
    if ids
        .iter()
        .copied()
        .any(|id| COLOUR_CATALOGUE.contains(&id) && !is_worn(id))
    {
        return None;
    }
    let mut worn = ids
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| is_worn(id));
    let worn_kit = worn.next();
    if worn.next().is_some() {
        return None;
    }
    let shades: Vec<_> = ids
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| is_shade(id))
        .collect();
    let mut updated = kits.to_vec();
    if worn_kit.is_none() && shades.is_empty() {
        let anchor = ids.iter().copied().rposition(|id| {
            face_kits::is_scalp_style(id)
                || face_kits::is_scalp_colour(id)
                || face_kits::is_beard(id)
        })?;
        updated.splice(
            anchor + 1..anchor + 1,
            std::iter::once(colour.item).chain(colour.shades).map(kit),
        );
    } else if COLOURS.iter().any(|old| {
        worn_kit.is_none_or(|(_, id)| id == old.item)
            && shades.iter().map(|&(_, id)| id).eq(old.shades)
    }) {
        for (index, id) in worn_kit
            .map(|(index, _)| (index, colour.item))
            .into_iter()
            .chain(
                shades
                    .iter()
                    .zip(colour.shades)
                    .map(|(&(index, _), id)| (index, id)),
            )
        {
            updated[index][KIT]["$data"] = json!(format!("0x{id:08x}"));
        }
    } else {
        return None;
    }
    Some(updated)
}

fn recolour(save: &mut Save, colour: &Colour) -> Result<usize, String> {
    edit_looks(save, Body::Jason, |kits| colour_look(kits, colour))
}

fn scalp_look(kits: &[Value], style: bool, selected: u32) -> Option<Vec<Value>> {
    let ids = kits
        .iter()
        .map(|entry| {
            hash(&entry[STATE]["$data"])?;
            hash(&entry[KIT]["$data"])
        })
        .collect::<Option<Vec<_>>>()?;
    let mut styles = ids
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| face_kits::is_scalp_style(id));
    let (scalp, _) = styles.next()?;
    if styles.next().is_some() {
        return None;
    }
    let position = if style {
        Some(scalp)
    } else {
        let mut colours = ids
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, id)| face_kits::is_scalp_colour(id));
        let colour = colours.next();
        if colours.next().is_some() {
            return None;
        }
        colour.map(|(position, _)| position)
    };
    let mut updated = kits.to_vec();
    if let Some(position) = position {
        updated[position][KIT]["$data"] = json!(format!("0x{selected:08x}"));
    } else {
        updated.insert(scalp + 1, kit(selected));
    }
    Some(updated)
}

fn edit_looks(
    save: &mut Save,
    body: Body,
    edit: impl Fn(&[Value]) -> Option<Vec<Value>>,
) -> Result<usize, String> {
    let doc = save.section_json(APPEARANCE)?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing character appearance.")?;
    let mut matching = players
        .iter()
        .enumerate()
        .filter(|(_, entry)| hash(&entry["$key"]) == Some(body.player()));
    let (index, player) = matching.next().ok_or("Missing character appearance.")?;
    if matching.next().is_some() {
        return Err("Ambiguous character appearance.".into());
    }
    let mut eligible = 0;
    let mut edits = Vec::new();
    for (look, row) in player[RECORDS]
        .as_array()
        .ok_or("Missing character looks.")?
        .iter()
        .enumerate()
    {
        if let Some(key) = hash(&row["$key"])
            && !OUTFIT_SLOTS.contains(&key)
            && let Some(kits) = row[KITS].as_array()
            && let Some(updated) = edit(kits)
        {
            eligible += 1;
            if &updated != kits {
                edits.push((
                    format!("{PLAYERS}/{index}/{RECORDS}/{look}/{KITS}"),
                    Value::Array(updated),
                ));
            }
        }
    }
    if eligible == 0 {
        return Err("No compatible story looks for this salon choice.".into());
    }
    let count = edits.len();
    if count != 0 {
        save.patch_sections(BTreeMap::from([(APPEARANCE, edits)]))?;
    }
    Ok(count)
}

fn stage(
    save: &mut Save,
    body: Body,
    slot: u32,
    item: u32,
    edit: impl FnOnce(&mut Save) -> Result<usize, String>,
) -> Result<(usize, bool), String> {
    let mut staged = save.clone();
    let looks = edit(&mut staged)?;
    let item_changed = update_item(&mut staged, body, slot, item)?;
    if looks != 0 || item_changed {
        *save = staged;
    }
    Ok((looks, item_changed))
}

#[derive(Default)]
pub(super) struct Panel {
    message: String,
    scalp_message: String,
    scalp_filter: String,
    open_salon: bool,
    page: usize,
    last_query: (Body, String),
}
impl Panel {
    pub(super) fn preview(&mut self, body: Body, id: u32) -> bool {
        if !scalp_catalogue()
            .iter()
            .any(|row| row.body == body && row.style && row.item == id)
        {
            return false;
        }
        self.scalp_filter = format!("{id:08x}");
        self.scalp_message.clear();
        self.open_salon = true;
        true
    }

    fn style_grid(
        &mut self,
        ui: &mut egui::Ui,
        body: Body,
        needle: &str,
    ) -> Option<&'static ScalpChoice> {
        let styles: Vec<_> = scalp_catalogue()
            .iter()
            .filter(|row| {
                row.body == body
                    && row.style
                    && (row.name.to_lowercase().contains(needle)
                        || format!("{:08x}", row.item).contains(needle))
            })
            .collect();
        if styles.is_empty() {
            return None;
        }
        let cols = (ui.available_width() / 128.).floor().clamp(1., 6.) as usize;
        if self.last_query.0 != body || self.last_query.1 != needle {
            self.last_query = (body, needle.to_owned());
            self.page = 0;
        }
        let pages = styles.len().div_ceil(cols);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.page > 0, egui::Button::new("‹"))
                .clicked()
            {
                self.page -= 1;
            }
            ui.label(format!("{} of {pages}", self.page + 1));
            if ui
                .add_enabled(self.page + 1 < pages, egui::Button::new("›"))
                .clicked()
            {
                self.page += 1;
            }
            ui.weak(format!("{} styles", styles.len()));
        });
        let mut chosen = None;
        ui.columns(cols, |columns| {
            for (cell, &row) in columns.iter_mut().zip(styles.iter().skip(self.page * cols)) {
                let id = format!("{:08x}", row.item);
                let size = egui::vec2(cell.available_width(), 110.);
                cell.scope(|ui| {
                    if !crate::catalog::item_art(ui, "Hair", &id, body.name(), size) {
                        crate::catalog::glyph_preview(ui, "Hair", size);
                    }
                })
                .response
                .on_hover_text(format!("{} · {id}", row.name));
                cell.add(egui::Label::new(row.name).truncate())
                    .on_hover_text(row.name);
                if cell.small_button("Stage style").clicked() {
                    chosen = Some(row);
                }
            }
        });
        chosen
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let mut changed = false;
        ui.collapsing("Jason’s barber", |ui| {
            ui.weak(
                "Purchased styles and colours update Jason’s wardrobe and compatible story looks.",
            );
            egui::ComboBox::from_id_salt("barber-beard")
                .selected_text("Beard style")
                .show_ui(ui, |ui| {
                    for &(name, item, worn) in BEARDS {
                        if ui.button(name).clicked() {
                            let result = stage(save, Body::Jason, BEARD_SLOT, item, |save| {
                                face_kits::apply_barber_beard(save, worn)
                            });
                            changed = self.report(name, result);
                            ui.close_menu();
                        }
                    }
                });
            egui::ComboBox::from_id_salt("barber-colour")
                .selected_text("Beard colour")
                .show_ui(ui, |ui| {
                    for colour in COLOURS {
                        if ui.button(colour.name).clicked() {
                            let result =
                                stage(save, Body::Jason, COLOUR_SLOT, colour.item, |save| {
                                    recolour(save, colour)
                                });
                            changed = self.report(colour.name, result);
                            ui.close_menu();
                        }
                    }
                });
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
        });
        changed
    }

    pub(super) fn show_scalp(&mut self, ui: &mut egui::Ui, save: &mut Save, body: Body) -> bool {
        let open = std::mem::take(&mut self.open_salon).then_some(true);
        egui::CollapsingHeader::new("Salon purchases").open(open).show(ui, |ui| {
            ui.weak("Changes the wardrobe and story looks. Model fits and extra dyes have no confirmed shop listing for this character.");
            ui.add(egui::TextEdit::singleline(&mut self.scalp_filter).hint_text("Find a salon style or colour…"));
            let needle = self.scalp_filter.trim().to_lowercase();
            let mut chosen = self.style_grid(ui, body, &needle);
            for (style, label) in [(true, "Purchased hairstyle"), (false, "Purchased hair colour")] {
                egui::ComboBox::from_id_salt(("scalp-salon", style)).height(310.).selected_text(label).show_ui(ui, |ui| {
                    let choices: Vec<_> = scalp_catalogue().iter().filter(|row| row.body == body && row.style == style).collect();
                    for &choice in &choices {
                        let id = format!("{:08x}", choice.item);
                        if !choice.name.to_lowercase().contains(&needle) && !id.contains(&needle) {
                            continue;
                        }
                        let duplicate = choices.iter().filter(|row| row.name == choice.name).take(2).count() > 1;
                        let label = if duplicate { format!("{} · {:08X}", choice.name, choice.item) } else { choice.name.to_owned() };
                        let suffix = match choice.evidence {
                            "palette" => " · Extra dye",
                            "fit" => " · Model fit",
                            _ => "",
                        };
                        if ui.button(format!("{label}{suffix}")).clicked() {
                            chosen = Some(choice);
                            ui.close_menu();
                        }
                    }
                });
            }
            let mut changed = false;
            if let Some(choice) = chosen {
                let result = apply_scalp(save, choice);
                (changed, self.scalp_message) = report_result(choice.name, result);
            }
            if !self.scalp_message.is_empty() {
                ui.label(&self.scalp_message);
            }
            changed
        }).body_returned.unwrap_or(false)
    }

    fn report(&mut self, name: &str, result: Result<(usize, bool), String>) -> bool {
        let (changed, message) = report_result(name, result);
        self.message = message;
        changed
    }
}

fn report_result(name: &str, result: Result<(usize, bool), String>) -> (bool, String) {
    match result {
        Ok((0, false)) => (false, format!("{name} is already set.")),
        Ok((looks, _)) => (true, format!("{name} staged · {looks} story looks changed")),
        Err(error) => (false, error),
    }
}

fn apply_scalp(save: &mut Save, choice: &ScalpChoice) -> Result<(usize, bool), String> {
    let slot = if choice.style {
        SCALP_STYLE
    } else {
        SCALP_COLOUR
    };
    stage(save, choice.body, slot, choice.item, |save| {
        edit_looks(save, choice.body, |kits| {
            scalp_look(kits, choice.style, choice.item)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn scalp_catalogue_covers_both_characters_with_known_worn_kits() {
        let catalog = scalp_catalogue();
        for (body, style, count) in [
            (Body::Lucia, true, 102),
            (Body::Lucia, false, 79),
            (Body::Jason, true, 130),
            (Body::Jason, false, 79),
        ] {
            let entries: Vec<_> = catalog
                .iter()
                .filter(|entry| entry.body == body && entry.style == style)
                .collect();
            let mut ids = std::collections::BTreeSet::new();
            assert_eq!(entries.len(), count);
            for entry in entries {
                assert!(ids.insert(entry.item));
                assert!(matches!(entry.evidence, "menu" | "fit" | "palette"));
                assert!(entry.evidence == "menu" || (entry.evidence == "fit") == style);
                assert!(if style {
                    face_kits::is_scalp_style(entry.item)
                } else {
                    face_kits::is_scalp_colour(entry.item)
                });
            }
        }
    }

    #[test]
    fn salon_stock_writes_only_the_chosen_inventory_slot_and_reopens() {
        let original = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        for item in scalp_catalogue() {
            let body = item.body;
            let other = if body == Body::Jason { Body::Lucia } else { Body::Jason };
            let (slot, keep) = if item.style { (SCALP_STYLE, SCALP_COLOUR) } else { (SCALP_COLOUR, SCALP_STYLE) };
            let mut staged = original.clone();
            apply_scalp(&mut staged, item).unwrap();
            let reopened = Save::load(&staged.bytes()).unwrap();
            assert_eq!(current_item(&reopened, body, slot).unwrap(), Some(item.item));
            for (who, key) in [(body, keep), (other, slot), (other, keep)] {
                assert_eq!(current_item(&reopened, who, key).unwrap(), current_item(&original, who, key).unwrap());
            }
        }
    }

    #[test]
    fn recolours_all_four_existing_shades_without_adding_a_missing_item_kit() {
        let style = scalp_catalogue().iter().find(|item| item.style && item.body == Body::Lucia).unwrap().item;
        let before = &COLOURS[0];
        let after = &COLOURS[2];
        let mut kits: Vec<_> = std::iter::once(style)
            .chain(before.shades)
            .map(kit)
            .collect();
        kits[1][STATE]["$data"] = json!("0x12345678");
        let updated = colour_look(&kits, after).unwrap();
        assert_eq!(updated.len(), 5);
        assert!(
            updated
                .iter()
                .skip(1)
                .map(|value| hash(&value[KIT]["$data"]).unwrap())
                .eq(after.shades)
        );
        assert_eq!(updated[1][STATE], kits[1][STATE]);
        kits[2] = kit(COLOURS[1].shades[1]);
        assert!(colour_look(&kits, after).is_none());
    }


}
