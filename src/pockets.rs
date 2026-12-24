//! Story supplies by roster ID, with English names from LeonidaPedia shops-b8ec78b6ce.
use super::{Armory, INV, ITEMS, LISTS, OWNER, PLAYERS, QTY, column, weapons};
use crate::save::{Save, game_hash};
use eframe::egui;
use serde_json::{Value, json};

struct Supply {
    key: &'static str,
    name: &'static str,
}
// This editor bound also permits an existing larger amount to be lowered.
const CUSTOM_QUANTITY_LIMIT: u32 = 9_999;
const SUPPLIES: [Supply; 8] = [
    Supply {
        key: "consumable_pocket_bullshark_001",
        name: "Adrenaline",
    },
    Supply {
        key: "consumable_pocket_cigarettes_001",
        name: "Cigarettes",
    },
    Supply {
        key: "consumable_pocket_vape_001",
        name: "Driip Vape",
    },
    Supply {
        key: "consumable_pocket_weed_420",
        name: "Joint",
    },
    Supply {
        key: "consumable_pocket_cigars_001",
        name: "Macizo Cigar",
    },
    Supply {
        key: "consumable_pocket_manifestick_002",
        name: "Pure Manifestick",
    },
    Supply {
        key: "consumable_pocket_manifestick_001",
        name: "Vitality Manifestick",
    },
    Supply {
        key: "consumable_pocket_pills_001",
        name: "Zombix",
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
fn needs_review(original: [u32; 8], wanted: [u32; 8]) -> bool {
    original
        .iter()
        .zip(wanted)
        .any(|(&saved, quantity)| quantity > saved)
}

fn topped_up(original: [u32; 8], wanted: [u32; 8], target: u32) -> [u32; 8] {
    std::array::from_fn(|i| {
        if original[i] > 0 && original[i] < target {
            wanted[i].max(target)
        } else {
            wanted[i]
        }
    })
}

fn apply(
    save: &mut Save,
    owner: usize,
    original: [u32; 8],
    wanted: [u32; 8],
    reviewed: bool,
) -> Result<bool, String> {
    let before = inspect(save, owner)?.map(|r| r.count);
    if before != original {
        return Err("The selected character’s pockets changed. Reopen this page.".into());
    }
    if original == wanted {
        return Ok(false);
    }
    if needs_review(original, wanted) && !reviewed {
        return Err("Review custom pocket quantities before applying them.".into());
    }
    let mut draft = save.clone();
    for (i, supply) in SUPPLIES.iter().enumerate() {
        let quantity = wanted[i];
        if original[i] == quantity {
            continue;
        }
        let limit = CUSTOM_QUANTITY_LIMIT.max(original[i]);
        if !(1..=limit).contains(&quantity) {
            return Err(format!(
                "Choose a {} quantity from 1 to {limit}.",
                supply.name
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
    reviewing: bool,
    top_up_target: u32,
}
impl PocketsPanel {
    pub fn has_pending(&self) -> bool {
        self.cache
            .as_ref()
            .and_then(|(_, r)| r.as_ref().ok())
            .is_some_and(|p| p.map(|r| r.count) != self.wanted)
    }
    pub(crate) fn is_jason(&self) -> bool {
        OWNER[self.owner] == "Jason"
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        let prev = self.owner;
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in OWNER.iter().enumerate() {
                    if crate::studio_ui::pill(ui, self.owner == i, name, "").clicked() {
                        self.owner = i;
                    }
                }
            })
        });
        if prev != self.owner {
            self.message.clear();
            self.cache = None;
        }
        if self.cache.as_ref().map(|(v, _)| *v) != Some(save.revision()) {
            self.reviewing = false;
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
        crate::studio_ui::group(ui, "Carried supplies", |ui| {
            if self.reviewing {
                for (i, s) in SUPPLIES.iter().enumerate().filter(|(i, _)| before[*i] != self.wanted[*i]) {
                    ui.horizontal(|ui| {
                        ui.label(s.name);
                        ui.strong(format!("{}  →  {}", before[i], self.wanted[i]));
                    });
                }
                return;
            }
            let gap = 10.;
            let cols = ((ui.available_width() + gap) / 170.).floor().clamp(2., 4.) as usize;
            let size = egui::vec2((ui.available_width() + gap) / cols as f32 - gap, 176.);
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for row in 0..SUPPLIES.len().div_ceil(cols) {
                ui.horizontal(|ui| {
                    for i in (row * cols..SUPPLIES.len()).take(cols) {
                        let limit = CUSTOM_QUANTITY_LIMIT.max(before[i]);
                        supply_tile(ui, size, &SUPPLIES[i], before[i], &mut self.wanted[i], limit);
                    }
                });
            }
        });
        ui.add_space(8.);
        if !self.reviewing {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Top up carried items to");
                ui.add(
                    egui::DragValue::new(&mut self.top_up_target).range(1..=CUSTOM_QUANTITY_LIMIT),
                )
                .labelled_by(label.id);
                let quantities = topped_up(before, self.wanted, self.top_up_target);
                if ui
                    .add_enabled(quantities != self.wanted, egui::Button::new("Top up"))
                    .clicked()
                {
                    self.wanted = quantities;
                    self.message.clear();
                }
            });
        }
        let custom = needs_review(before, self.wanted);
        if self.reviewing {
            ui.label("Review the saved and new amounts before applying these changes.");
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let action = match (custom, self.reviewing) {
                (_, true) => "Confirm and apply to draft",
                (true, false) => "Review custom quantities",
                (false, false) => "Apply to draft",
            };
            if ui
                .add_enabled(self.wanted != before, crate::studio_ui::primary(action))
                .clicked()
            {
                if custom && !self.reviewing {
                    self.reviewing = true;
                    self.message.clear();
                } else {
                    match apply(save, self.owner, before, self.wanted, self.reviewing) {
                        Ok(v) => {
                            changed = v;
                            self.reviewing = false;
                            self.message =
                                format!("Updated {}’s pocket supplies.", OWNER[self.owner]);
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            if self.reviewing && ui.button("Back to editing").clicked() {
                self.reviewing = false;
            }
            if ui
                .add_enabled(self.wanted != before, egui::Button::new("Discard"))
                .clicked()
            {
                self.wanted = before;
                self.reviewing = false;
                self.message.clear();
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        changed
    }
}

/// One supply: its picture (vice-previews/items, when there is one), name, and a
/// counter you can step or type into.
fn supply_tile(ui: &mut egui::Ui, size: egui::Vec2, item: &Supply, saved: u32, wanted: &mut u32, limit: u32) {
    use crate::studio_ui::{self as skin, ICE, MUTED, WHITE};
    use egui::{Align2, Rect, Sense, vec2};
    let (r, tile) = ui.allocate_exact_size(size, Sense::hover());
    let lit = skin::glow(ui.ctx(), tile.id.with("lit"), ui.rect_contains_pointer(r));
    let changed = *wanted != saved;
    let p = ui.painter();
    p.rect_filled(r, 12, egui::Color32::from_rgb(24, 33, 50).lerp_to_gamma(skin::ACTIVE, lit));
    p.rect_stroke(r, 12, egui::Stroke::new(1., if changed { ICE } else { skin::EDGE }), egui::StrokeKind::Inside);
    let picture = Rect::from_min_max(r.min + vec2(12., 12.), egui::pos2(r.right() - 12., r.top() + 78.));
    match skin::item_art(ui.ctx(), item.key) {
        Some(tex) => {
            let scale = (picture.width() / tex.size_vec2().x).min(picture.height() / tex.size_vec2().y);
            p.image(tex.id(), Rect::from_center_size(picture.center(), tex.size_vec2() * scale * (1. + 0.05 * lit)), Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)), egui::Color32::WHITE);
        }
        None => {
            p.circle_filled(picture.center(), 27., egui::Color32::from_rgb(35, 48, 71));
            p.text(picture.center(), Align2::CENTER_CENTER, &item.name[..1], skin::display(26.), ICE);
        }
    }
    p.text(egui::pos2(r.left() + 14., r.top() + 88.), Align2::LEFT_TOP, item.name, egui::FontId::proportional(14.5), WHITE);
    p.text(egui::pos2(r.left() + 14., r.top() + 107.), Align2::LEFT_TOP, if changed { format!("was {saved}") } else { "in this save".into() }, egui::FontId::proportional(12.), MUTED);
    let row = Rect::from_min_max(egui::pos2(r.left() + 12., r.bottom() - 46.), r.max - vec2(12., 10.));
    // A free child: the row must not move the cursor for the next tile.
    let ui = &mut ui.new_child(egui::UiBuilder::new().id_salt(item.key).max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
    ui.spacing_mut().item_spacing.x = 6.;
    if ui.add_enabled(*wanted > 0, egui::Button::new("−").min_size(vec2(34., 34.))).on_hover_text(format!("One less {}", item.name)).clicked() {
        *wanted -= 1;
    }
    ui.add_sized([(row.width() - 80.).max(30.), 34.], egui::DragValue::new(wanted).range(0..=limit));
    if ui.add_enabled(*wanted < limit, egui::Button::new("+").min_size(vec2(34., 34.))).on_hover_text(format!("One more {}", item.name)).clicked() {
        *wanted += 1;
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
        let all = [10; 8];
        assert!(apply(&mut s, 0, counts, all, true).unwrap());
        counts = all;
        counts[2] = 7;
        assert!(apply(&mut s, 0, all, counts, false).unwrap());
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
        bad[7] = CUSTOM_QUANTITY_LIMIT + 1;
        assert!(apply(&mut s, 0, counts, bad, true).is_err());
        assert_eq!(s.bytes(), unchanged);
    }

    #[test]
    fn custom_increase_requires_review_and_respects_the_editor_bound() {
        let mut save = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        let original = inspect(&save, 0).unwrap().map(|row| row.count);
        let unchanged = save.bytes();
        let mut wanted = original;
        wanted[0] = CUSTOM_QUANTITY_LIMIT;
        assert!(apply(&mut save, 0, original, wanted, false).is_err());
        assert_eq!(save.bytes(), unchanged);
        assert!(apply(&mut save, 0, original, wanted, true).unwrap());
        assert_eq!(inspect(&save, 0).unwrap().map(|row| row.count), wanted);
    }

    #[test]
    fn high_saved_quantities_can_be_kept_or_lowered_without_review() {
        let mut save = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        let original = inspect(&save, 0).unwrap().map(|row| row.count);
        let mut wanted = original;
        wanted[0] = CUSTOM_QUANTITY_LIMIT;
        assert!(apply(&mut save, 0, original, wanted, true).unwrap());

        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 0).unwrap();
        let index = read(&data, &view).unwrap()[0].index.unwrap();
        let path = format!(
            "{PLAYERS}/{}/{}/{QTY}{}/{index}",
            view.player, LISTS[0], view.quantity_suffix
        );
        wanted[0] = CUSTOM_QUANTITY_LIMIT + 2;
        save.patch_section(INV, &[(&path, json!(wanted[0]))])
            .unwrap();
        let mut lowered = wanted;
        lowered[0] -= 1;
        assert!(apply(&mut save, 0, wanted, lowered, false).unwrap());
        assert_eq!(inspect(&save, 0).unwrap().map(|row| row.count), lowered);
    }

    #[test]
    fn top_up_only_increases_carried_items_and_preserves_other_staged_edits() {
        let original = [2, 7, 0, 1, 3, 10, 0, 2];
        let wanted = [2, 6, 1, 9, 3, 8, 0, 1];
        let quantities = topped_up(original, wanted, 5);
        assert_eq!(quantities, [5, 6, 1, 9, 5, 8, 0, 5]);
        assert!(needs_review(original, quantities));
    }
}
