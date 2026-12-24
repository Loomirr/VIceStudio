//! Story-mode throwables are carried weapon records with separate quantity rows.
use super::*;
use crate::studio_ui;

const DAMAGE: &str = "$0x4b22373a";
const MODE: &str = "$0x73d707b5";
const LOCATION: &str = "$0xce559722";
const SOURCE: &str = "$0x37cd3fc1";
const MAX_COUNT: u32 = 5;

struct Throwable {
    name: &'static str,
    spec: &'static str,
    ammo: &'static str,
    usual: u32,
    damage: u32,
    mode: u8,
}

const OPTIONS: [Throwable; 4] = [
    Throwable {
        name: "Frag Grenade",
        spec: "weaponspec_thrown_grenade_default",
        ammo: "ammo_thrown_grenade",
        usual: 5,
        damage: 0,
        mode: 0,
    },
    Throwable {
        name: "Sticky Bomb",
        spec: "weaponspec_thrown_bomb_default",
        ammo: "ammo_thrown_bomb",
        usual: 4,
        damage: 0,
        mode: 0,
    },
    Throwable {
        name: "Molotov",
        spec: "weaponspec_thrown_molotov_default",
        ammo: "ammo_molotov",
        usual: 5,
        damage: 0x2fee5748,
        mode: 255,
    },
    Throwable {
        name: "Flash Grenade",
        spec: "weaponspec_thrown_flashbang_default",
        ammo: "ammo_thrown_flashbang",
        usual: 3,
        damage: 0xf7841918,
        mode: 0,
    },
];

pub(super) fn contains(item: u32) -> bool {
    OPTIONS.iter().any(|choice| game_hash(choice.spec) == item)
}

struct Inventory<'a> {
    armory: Armory,
    root: String,
    data: &'a Value,
    main: Vec<Row>,
    weapons: Vec<Row>,
    container: u64,
    id: u32,
}

impl<'a> Inventory<'a> {
    fn read(document: &'a Value, owner: usize) -> Result<Self, String> {
        let armory = Armory::read(document, owner)?;
        let root = format!("{PLAYERS}/{}", armory.player);
        let data = document.pointer(&root).ok_or(LAYOUT)?;
        let main = rows(data, 0)?;
        let weapons = rows(data, 2)?;
        let container = container(&main, armory.character_guid)?;
        Ok(Self {
            armory,
            root,
            data,
            main,
            weapons,
            container,
            id: word(&data["$0x3e226822"])?,
        })
    }

    fn status(&self, choice: &Throwable) -> Result<Status, String> {
        let mut weapons = self
            .weapons
            .iter()
            .filter(|row| row.item == game_hash(choice.spec));
        let weapon = weapons.next();
        if let Some(row) = weapon {
            let locations = column(&self.data[LISTS[2]], LOCATION)?;
            let sources = column(&self.data[LISTS[2]], SOURCE)?;
            if weapons.next().is_some()
                || self.main.iter().any(|child| child.parent == row.guid)
                || row.parent != self.container
                || row.slot != game_hash("slotid_unowned_weapons_0")
                || row.quantity != 1
                || locations.get(row.index).map(word) != Some(Ok(self.id))
                || sources.get(row.index).map(word) != Some(Ok(0))
            {
                return Err("The saved throwable has an unexpected weapon record.".into());
            }
        }
        let mut ammo = self.main.iter().filter(|row| {
            row.item == game_hash(choice.ammo) && row.slot == game_hash("slotid_ammo")
        });
        let ammo_row = ammo.next();
        if let Some(row) = ammo_row {
            if ammo.next().is_some()
                || row.parent != self.armory.character_guid
                || row.equipped
                || row.quantity > u64::from(u32::MAX)
                || self.main.iter().any(|child| child.parent == row.guid)
            {
                return Err("The saved throwable count has an unexpected inventory record.".into());
            }
        }
        Ok(Status {
            weapon: weapon.map(|row| row.index),
            ammo: ammo_row.map(|row| (row.index, row.quantity as u32)),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Status {
    weapon: Option<usize>,
    ammo: Option<(usize, u32)>,
}

fn weapon(
    inv: &mut Value,
    id: u32,
    guid: u64,
    container: u64,
    choice: &Throwable,
) -> Result<(), String> {
    let parent = parent_index(inv, container)?;
    push_row(
        inv,
        2,
        &[
            (GUID, json!(guid as i64)),
            (PARENT, json!(parent)),
            (ITEM, json!(game_hash(choice.spec))),
            (SLOT, json!(game_hash("slotid_unowned_weapons_0"))),
            (QTY, json!(1)),
            (FLAG, json!(false)),
            (DAMAGE, json!(choice.damage)),
            ("$0xc0251e62", json!(u32::MAX)),
            (MODE, json!(choice.mode)),
            (LOCATION, json!(id)),
            (SOURCE, json!(0)),
            ("$0xc84eb3e9", json!(true)),
            ("$0x0882cd47", json!(true)),
            ("$0x590ad213", json!(false)),
        ],
    )
}

#[derive(Clone, Copy)]
enum Action {
    Set(u32),
    Remove,
}

fn apply(save: &mut Save, owner: usize, index: usize, action: Action) -> Result<bool, String> {
    let choice = OPTIONS
        .get(index)
        .ok_or("Choose a supported story throwable.")?;
    let data = save.section_json(INV)?;
    let view = Inventory::read(&data, owner)?;
    let status = view.status(choice)?;
    let (draft, readback) = match action {
        Action::Set(count) => {
            if !(1..=MAX_COUNT).contains(&count) {
                return Err("Choose a count from 1 to 5.".into());
            }
            if status.weapon.is_some() && status.ammo.is_some_and(|(_, saved)| saved == count) {
                return Ok(false);
            }
            let mut inv = view.data.clone();
            if status.weapon.is_none() || status.ammo.is_none() {
                let (first, _) = view.armory.next_guid(&data)?;
                if status.weapon.is_none() {
                    weapon(&mut inv, view.id, first, view.container, choice)?;
                }
                if status.ammo.is_none() {
                    let guid = if status.weapon.is_none() {
                        let next = (first as u32)
                            .checked_add(1)
                            .ok_or("The inventory GUID counter is full.")?;
                        (first & 0xffffffff00000000) | u64::from(next)
                    } else {
                        first
                    };
                    add_child(
                        &mut inv,
                        guid,
                        view.armory.character_guid,
                        game_hash(choice.ammo),
                        game_hash("slotid_ammo"),
                        count,
                        false,
                    )?;
                }
            }
            if let Some((row, _)) = status.ammo {
                array_mut(&mut inv[LISTS[0]], QTY)?[row] = Value::from(count);
            }
            patch_weapon_inventory(save, &view.root, view.data, &inv)?
        }
        Action::Remove => {
            let victims: Vec<_> = [
                status.weapon.map(|row| (2, row)),
                status.ammo.map(|(row, _)| (0, row)),
            ]
            .into_iter()
            .flatten()
            .collect();
            if victims.is_empty() {
                return Ok(false);
            }
            super::super::validate_inventory(&data, owner)?;
            let changes = super::super::remove_inventory_leaves(
                view.data,
                &view.root,
                &victims,
                &[game_hash("weapon_container")],
            )?;
            let mut draft = save.clone();
            draft.patch_section(
                INV,
                &changes
                    .iter()
                    .map(|(path, value)| (path.as_str(), value.clone()))
                    .collect::<Vec<_>>(),
            )?;
            let readback = draft.section_json(INV)?;
            if changes
                .iter()
                .any(|(path, expected)| readback.pointer(path) != Some(expected))
            {
                return Err("The throwable removal failed inventory read-back.".into());
            }
            (draft, readback)
        }
    };
    super::super::validate_inventory(&readback, owner)?;
    let new = Inventory::read(&readback, owner)?;
    if new.data[HISTORY] != view.data[HISTORY] {
        return Err("The throwable edit changed the owned weapon history.".into());
    }
    let found = new.status(choice)?;
    let verified = match action {
        Action::Set(count) => {
            found.weapon.is_some() && found.ammo.is_some_and(|(_, saved)| saved == count)
        }
        Action::Remove => found.weapon.is_none() && found.ammo.is_none(),
    };
    if !verified {
        return Err("The throwable edit could not be verified after writing.".into());
    }
    *save = draft;
    Ok(true)
}

#[derive(Default)]
pub(in crate::armory) struct Panel {
    cached: Option<(u64, usize, [Result<Status, String>; OPTIONS.len()])>,
    selected: usize,
    count: u32,
    remove: bool,
    message: String,
}

fn tile(ui: &mut egui::Ui, width: f32, choice: &Throwable, line: &str, on: bool) -> egui::Response {
    use studio_ui::{self as skin, ICE, MUTED, WHITE};
    let (r, response) = ui.allocate_exact_size(egui::vec2(width, 178.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, choice.name));
    let lit = skin::glow(ui.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
    if on {
        ui.painter().add(skin::gradient_box(r.expand(1.5), 12.5));
    }
    ui.painter().rect_filled(r, 11, egui::Color32::from_rgb(18, 25, 40).lerp_to_gamma(skin::ACTIVE, if on { 0.6 } else { lit }));
    if !on {
        ui.painter().rect_stroke(r, 11, egui::Stroke::new(1., skin::EDGE.lerp_to_gamma(ICE, lit)), egui::StrokeKind::Inside);
    }
    let picture = egui::Rect::from_min_max(r.min + egui::vec2(14., 12.), r.max - egui::vec2(14., 58.));
    let p = ui.painter_at(r.shrink(1.));
    skin::haze(&p, picture.center(), picture.size() * egui::vec2(0.5, 0.8), ICE.gamma_multiply(0.14));
    if super::smith::weapon_art(&p, game_hash(choice.spec), picture.scale_from_center(1. + 0.05 * lit), 1.2).is_none() {
        skin::icon(&p, picture.center(), skin::Icon::Target, ICE);
    }
    p.text(r.left_bottom() + egui::vec2(15., -31.), egui::Align2::LEFT_BOTTOM, choice.name, skin::display(16.), WHITE);
    p.text(r.left_bottom() + egui::vec2(15., -12.), egui::Align2::LEFT_BOTTOM, line, egui::FontId::proportional(12.5), MUTED);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl Panel {
    fn refresh(&mut self, save: &Save, owner: usize) {
        if self
            .cached
            .as_ref()
            .is_some_and(|(rev, who, _)| *rev == save.revision() && *who == owner)
        {
            return;
        }
        let owner_changed = self
            .cached
            .as_ref()
            .is_some_and(|(_, who, _)| *who != owner);
        let document = save.section_json(INV);
        let view = document
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|data| Inventory::read(data, owner));
        let rows = OPTIONS.each_ref().map(|choice| {
            view.as_ref()
                .map_err(Clone::clone)
                .and_then(|view| view.status(choice))
        });
        if owner_changed {
            self.message.clear();
        }
        if owner_changed
            || self
                .cached
                .as_ref()
                .is_none_or(|(_, _, old)| old[self.selected] != rows[self.selected])
        {
            self.choose_count(&rows[self.selected]);
        }
        self.cached = Some((save.revision(), owner, rows));
    }

    fn choose_count(&mut self, row: &Result<Status, String>) {
        self.count = row
            .as_ref()
            .ok()
            .and_then(|s| s.ammo)
            .map_or(OPTIONS[self.selected].usual, |(_, count)| count);
        self.remove = false;
    }

    pub(in crate::armory) fn has_pending(&self) -> bool {
        self.cached.as_ref().is_some_and(|(_, _, rows)| {
            rows[self.selected].as_ref().is_ok_and(|row| {
                row.ammo
                    .map_or(OPTIONS[self.selected].usual, |(_, count)| count)
                    != self.count
            })
        })
    }

    pub(in crate::armory) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        owner: usize,
    ) -> bool {
        self.refresh(save, owner);
        ui.heading("Story throwables");
        let old = self.selected;
        let rows = &self.cached.as_ref().unwrap().2;
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            let columns = if ui.available_width() >= 760. { 4 } else { 2 };
            let gap = 10.;
            let width = (ui.available_width() - 4. - gap * (columns - 1) as f32) / columns as f32;
            egui::Grid::new("throwables").spacing([gap, gap]).show(ui, |ui| {
            for (index, choice) in OPTIONS.iter().enumerate() {
                if index > 0 && index % columns == 0 {
                    ui.end_row();
                }
                let subtitle = match rows[index] {
                    Ok(Status {
                        weapon: Some(_),
                        ammo: Some((_, count)),
                    }) => format!("Carried · {count} in save"),
                    Ok(Status {
                        weapon: Some(_),
                        ammo: None,
                    }) => "Carried · no saved count".into(),
                    Ok(Status {
                        weapon: None,
                        ammo: Some((_, count)),
                    }) => format!("Count only · {count} in save"),
                    Ok(_) => "Not carried".into(),
                    Err(_) => "Save layout unverified".into(),
                };
                if tile(ui, width, choice, &subtitle, self.selected == index).clicked() {
                    self.selected = index;
                }
            }
            });
        });
        if old != self.selected {
            self.choose_count(&rows[self.selected].clone());
            self.message.clear();
        }
        let choice = &OPTIONS[self.selected];
        let status = match &self.cached.as_ref().unwrap().2[self.selected] {
            Ok(status) => *status,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        ui.add_space(10.0);
        let mut action = None;
        studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(choice.name);
            ui.horizontal_wrapped(|ui| {
                ui.label("Count");
                ui.add(
                    egui::DragValue::new(&mut self.count)
                        .range(1..=MAX_COUNT)
                        .clamp_existing_to_range(false),
                );
                if ui.button("Set to 5").clicked() {
                    self.count = MAX_COUNT;
                }
                let can_apply = (1..=MAX_COUNT).contains(&self.count)
                    && (status.weapon.is_none()
                        || status.ammo.is_none_or(|(_, count)| count != self.count));
                let label = if status.weapon.is_some() {
                    "Apply count"
                } else {
                    "Add to weapon wheel"
                };
                if ui
                    .add_enabled(can_apply, studio_ui::primary(label))
                    .clicked()
                {
                    action = Some(Action::Set(self.count));
                }
                if self.has_pending() && ui.small_button("Reset count").clicked() {
                    self.choose_count(&Ok(status));
                }
                if ui
                    .add_enabled(
                        status.weapon.is_some() || status.ammo.is_some(),
                        egui::Button::new("Remove throwable…"),
                    )
                    .clicked()
                {
                    self.remove = true;
                }
            });
            if self.remove {
                ui.weak(
                    "Remove this throwable’s weapon and count from the selected character’s draft.",
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Confirm throwable removal").clicked() {
                        action = Some(Action::Remove);
                    }
                    if ui.button("Cancel removal").clicked() {
                        self.remove = false;
                    }
                });
            }
        });
        if let Some(action) = action {
            self.remove = false;
            match apply(save, owner, self.selected, action) {
                Ok(true) => {
                    self.refresh(save, owner);
                    self.message = format!("{} edit applied to draft.", choice.name);
                    return true;
                }
                Ok(false) => self.message.clear(),
                Err(error) => self.message = error,
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(save: &Save, owner: usize, index: usize) -> Status {
        let document = save.section_json(INV).unwrap();
        Inventory::read(&document, owner)
            .unwrap()
            .status(&OPTIONS[index])
            .unwrap()
    }

    #[test]
    fn every_throwable_adds_a_carried_record_and_a_separate_count() {
        let original = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        let baseline = original.section_json(INV).unwrap();
        for owner in 0..2 {
            let mut save = original.clone();
            for (index, choice) in OPTIONS.iter().enumerate() {
                assert!(apply(&mut save, owner, index, Action::Set(choice.usual)).unwrap());
                let doc = save.section_json(INV).unwrap();
                let view = Inventory::read(&doc, owner).unwrap();
                let records = view.status(choice).unwrap();
                let index = records.weapon.unwrap();
                assert_eq!(
                    word(&column(&view.data[LISTS[2]], DAMAGE).unwrap()[index]),
                    Ok(choice.damage)
                );
                assert_eq!(
                    array_mut(&mut view.data[LISTS[2]].clone(), MODE).unwrap()[index].as_u64(),
                    Some(u64::from(choice.mode))
                );
                assert_eq!(records.ammo.unwrap().1, choice.usual);
                assert_eq!(
                    view.data[HISTORY],
                    baseline.pointer(&view.root).unwrap()[HISTORY]
                );
            }
            let with_items = Save::load(&save.bytes()).unwrap();
            let doc = with_items.section_json(INV).unwrap();
            let view = Inventory::read(&doc, 1 - owner).unwrap();
            assert_eq!(view.data, baseline.pointer(&view.root).unwrap());
            for index in (0..OPTIONS.len()).rev() {
                assert!(apply(&mut save, owner, index, Action::Remove).unwrap());
                assert!(!apply(&mut save, owner, index, Action::Remove).unwrap());
                assert_eq!(
                    status(&save, owner, index),
                    Status {
                        weapon: None,
                        ammo: None
                    }
                );
            }
            super::super::super::validate_inventory(&save.section_json(INV).unwrap(), owner)
                .unwrap();
        }
    }

    #[test]
    fn repairs_a_missing_count_or_weapon_record_without_copying_other_items() {
        let mut save = Save::load(include_bytes!("../fixtures/armory-story.jsav")).unwrap();
        assert!(apply(&mut save, 1, 0, Action::Set(5)).unwrap());
        for missing_ammo in [true, false] {
            let document = save.section_json(INV).unwrap();
            let view = Inventory::read(&document, 1).unwrap();
            let old = view.status(&OPTIONS[0]).unwrap();
            let row = if missing_ammo {
                (0, old.ammo.unwrap().0)
            } else {
                (2, old.weapon.unwrap())
            };
            let edits = super::super::super::remove_inventory_leaves(
                view.data,
                &view.root,
                &[row],
                &[game_hash("weapon_container")],
            )
            .unwrap();
            save.patch_section(
                INV,
                &edits
                    .iter()
                    .map(|(path, value)| (path.as_str(), value.clone()))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            assert!(apply(&mut save, 1, 0, Action::Set(3)).unwrap());
            let new = status(&save, 1, 0);
            assert!(new.weapon.is_some());
            assert_eq!(new.ammo.unwrap().1, 3);
        }
        let bytes = save.bytes();
        assert!(apply(&mut save, 1, 0, Action::Set(0)).is_err());
        assert!(apply(&mut save, 1, 0, Action::Set(6)).is_err());
        assert!(!apply(&mut save, 1, 0, Action::Set(3)).unwrap());
        assert_eq!(save.bytes(), bytes);
    }


}
