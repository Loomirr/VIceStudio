//! Story pocket quantities and item bounds from Save Garage 1.52.0, consumables.py.
use super::{Armory, INV, ITEMS, LISTS, OWNER, PLAYERS, QTY, column, weapons};
use crate::save::{Save, game_hash};
use eframe::egui;
use serde_json::{Value, json};

struct Supply {
    key: &'static str,
    name: &'static str,
    max: u32,
}
const SUPPLIES: [Supply; 8] = [
    Supply {
        key: "consumable_pocket_bullshark_001",
        name: "Adrenaline",
        max: 3,
    },
    Supply {
        key: "consumable_pocket_pills_001",
        name: "Zombix",
        max: 5,
    },
    Supply {
        key: "consumable_pocket_cigarettes_001",
        name: "Cigarettes",
        max: 40,
    },
    Supply {
        key: "consumable_pocket_cigars_001",
        name: "Macizo Cigar",
        max: 3,
    },
    Supply {
        key: "consumable_pocket_vape_001",
        name: "Driip Vape",
        max: 2,
    },
    Supply {
        key: "consumable_pocket_weed_420",
        name: "Joint",
        max: 1,
    },
    Supply {
        key: "consumable_pocket_manifestick_001",
        name: "Manifestick",
        max: 5,
    },
    Supply {
        key: "consumable_pocket_manifestick_002",
        name: "Manifestick Pure",
        max: 5,
    },
];
#[derive(Default, Clone, Copy)]
struct Carried {
    index: Option<usize>,
    count: u32,
}
type Pocket = [Carried; 8];

fn read(data: &Value, view: &Armory) -> Result<Pocket, String> {
    let inv = &data
        .pointer(PLAYERS)
        .ok_or("Missing character inventories.")?[view.player];
    let mut pocket = Pocket::default();
    let registered = column(inv, ITEMS)?;
    let ids = SUPPLIES.each_ref().map(|s| game_hash(s.key));
    for row in weapons::rows(inv, 0)? {
        if row.slot != game_hash("slotid_pocket") {
            continue;
        }
        let Some(i) = ids.iter().position(|id| *id == row.item) else {
            continue;
        };
        let registered_key = ((row.index as u64) << 4) | 1;
        if row.parent != view.character_guid
            || row.equipped
            || row.quantity == 0
            || pocket[i].index.is_some()
            || registered
                .iter()
                .filter(|e| e.as_u64() == Some(registered_key))
                .count()
                != 1
        {
            return Err(format!(
                "The saved {} pocket row is ambiguous.",
                SUPPLIES[i].name
            ));
        }
        pocket[i] = Carried {
            index: Some(row.index),
            count: row
                .quantity
                .try_into()
                .map_err(|_| "Unsupported quantity.")?,
        };
    }
    Ok(pocket)
}
fn inspect(save: &Save, owner: usize) -> Result<Pocket, String> {
    let data = save.section_json(INV)?;
    read(&data, &Armory::read(&data, owner)?)
}
fn apply(
    save: &mut Save,
    owner: usize,
    original: [u32; 8],
    wanted: [u32; 8],
) -> Result<bool, String> {
    let before = inspect(save, owner)?.map(|r| r.count);
    if before != original {
        return Err("The selected character’s pockets changed. Reopen this page.".into());
    }
    if original == wanted {
        return Ok(false);
    }
    let mut draft = save.clone();
    for (i, supply) in SUPPLIES.iter().enumerate() {
        let quantity = wanted[i];
        if original[i] == quantity {
            continue;
        }
        if !(1..=supply.max).contains(&quantity) || original[i] > supply.max {
            return Err(format!(
                "Choose a {} quantity from 1 to {}.",
                supply.name, supply.max
            ));
        }
        let data = draft.section_json(INV)?;
        let view = Armory::read(&data, owner)?;
        let carried = read(&data, &view)?[i];
        if let Some(index) = carried.index {
            let path = format!(
                "{PLAYERS}/{}/{}/{QTY}{}/{index}",
                view.player, LISTS[0], view.quantity_suffix
            );
            draft.patch_section(INV, &[(&path, json!(quantity))])?;
        } else {
            let columns = view.add_columns(
                &data,
                game_hash(supply.key),
                game_hash("slotid_pocket"),
                quantity,
            )?;
            draft.append_columns(INV, &columns)?;
        }
    }
    if inspect(&draft, owner)?.map(|r| r.count) != wanted {
        return Err("Pocket quantities failed read-back.".into());
    }
    *save = draft;
    Ok(true)
}

#[derive(Default)]
pub struct PocketsPanel {
    owner: usize,
    cache: Option<(u64, Result<Pocket, String>)>,
    wanted: [u32; 8],
    message: String,
}
impl PocketsPanel {
    pub fn has_pending(&self) -> bool {
        self.cache
            .as_ref()
            .and_then(|(_, r)| r.as_ref().ok())
            .is_some_and(|p| p.map(|r| r.count) != self.wanted)
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let prev = self.owner;
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in OWNER.iter().enumerate() {
                    ui.selectable_value(&mut self.owner, i, *name);
                }
            })
        });
        if prev != self.owner {
            self.message.clear();
            self.cache = None;
        }
        if self.cache.as_ref().map(|(v, _)| *v) != Some(save.revision()) {
            let current = inspect(save, self.owner);
            if let Ok(p) = &current {
                self.wanted = p.map(|r| r.count);
            }
            self.cache = Some((save.revision(), current));
        }
        let pocket = match &self.cache.as_ref().unwrap().1 {
            Ok(p) => *p,
            Err(e) => {
                ui.label(e);
                return false;
            }
        };
        let before = pocket.map(|r| r.count);
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(445.));
            ui.heading("Carried supplies");
            egui::Grid::new("pocket-supplies")
                .num_columns(3)
                .spacing([18., 9.])
                .show(ui, |ui| {
                    ui.strong("Item");
                    ui.strong("Current / max");
                    ui.strong("New amount");
                    ui.end_row();
                    for (i, s) in SUPPLIES.iter().enumerate() {
                        ui.label(s.name);
                        ui.label(format!("{} / {}", before[i], s.max));
                        if before[i] > s.max {
                            ui.weak("Above usual capacity");
                        } else if self.wanted[i] == 0 {
                            if ui.small_button("Add").clicked() {
                                self.wanted[i] = 1;
                            }
                        } else {
                            ui.add(egui::DragValue::new(&mut self.wanted[i]).range(1..=s.max));
                        }
                        ui.end_row();
                    }
                });
        });
        ui.add_space(8.);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Fill pockets").clicked() {
                for (i, s) in SUPPLIES.iter().enumerate() {
                    self.wanted[i] = s.max.max(before[i]);
                }
            }
            if ui
                .add_enabled(
                    self.wanted != before,
                    crate::studio_ui::primary("Apply to draft"),
                )
                .clicked()
            {
                match apply(save, self.owner, before, self.wanted) {
                    Ok(v) => {
                        changed = v;
                        self.message = format!("Updated {}’s pocket supplies.", OWNER[self.owner]);
                    }
                    Err(e) => self.message = e,
                }
            }
            if ui
                .add_enabled(self.wanted != before, egui::Button::new("Discard"))
                .clicked()
            {
                self.wanted = before;
                self.message.clear();
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adding_multiple_supplies_and_lowering_one_preserves_other_inventory() {
        let mut s = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        let other = s
            .section_json(INV)
            .unwrap()
            .pointer(&format!("{PLAYERS}/1"))
            .unwrap()
            .clone();
        let mut counts = inspect(&s, 0).unwrap().map(|r| r.count);
        let all = SUPPLIES.each_ref().map(|k| k.max);
        assert!(apply(&mut s, 0, counts, all).unwrap());
        counts = all;
        counts[2] = 7;
        assert!(apply(&mut s, 0, all, counts).unwrap());
        let after = Save::load(&s.bytes()).unwrap();
        assert_eq!(inspect(&after, 0).unwrap().map(|r| r.count), counts);
        assert_eq!(
            after
                .section_json(INV)
                .unwrap()
                .pointer(&format!("{PLAYERS}/1")),
            Some(&other)
        );
        let unchanged = s.bytes();
        let mut bad = counts;
        bad[0] = 1;
        bad[7] = 6;
        assert!(apply(&mut s, 0, counts, bad).is_err());
        assert_eq!(s.bytes(), unchanged);
    }

}
