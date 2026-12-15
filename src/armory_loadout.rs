//! Follow the selected weapon's GUID subtree, as in Save Garage 1.52.0's
//! guns.held_weapons. A part flagged on an inactive kit remains selected on
//! that kit. Weapon holster state is independent of its configured loadout.
//! Item and slot labels come from that release's itemcatalog and itemnames.
use super::*;
use std::collections::HashMap;
#[path = "armory_materials.rs"]
mod materials;
#[path = "armory_switch.rs"]
mod switch;
pub(super) use materials::{MaterialChange, Materials, apply_material};
pub(super) use switch::{Switch, apply_switch};

#[derive(Deserialize)]
struct Labels {
    items: HashMap<u32, (String, Option<String>)>,
    slots: HashMap<u32, String>,
}
fn labels() -> &'static Labels {
    static LABELS: OnceLock<Labels> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/armory-components.json"))
            .expect("packaged component catalogue")
    })
}
#[derive(Debug)]
pub(crate) struct Component {
    pub(super) id: u32,
    pub(super) guid: u64,
    pub(super) parent: u64,
    slot: u32,
    depth: usize,
    quantity: u64,
    pub(super) equipped: bool,
    inherited: bool,
    index: usize,
}
impl Component {
    fn installed(&self) -> bool {
        self.equipped && self.inherited
    }
    fn state(&self) -> &'static str {
        if !self.equipped {
            "Owned"
        } else if !self.inherited {
            "Selected on inactive kit"
        } else if self.depth == 1 {
            "Active"
        } else {
            "Installed"
        }
    }
    fn slot_name(&self) -> &str {
        match labels().slots.get(&self.slot).map(String::as_str) {
            Some("Rcvr") => "Receiver",
            Some("Hshield") => "Heat shield",
            Some("Dcover") => "Dust cover",
            Some("Magassist") => "Magazine assist",
            Some(name) => name,
            None => "Component",
        }
    }
    fn label(&self) -> String {
        if let Some((_, Some(label))) = labels().items.get(&self.id) {
            return label.clone();
        }
        format!("{} · {:08X}", self.slot_name(), self.id)
    }
    fn is_variant(&self) -> bool {
        self.depth == 1
            && labels()
                .items
                .get(&self.id)
                .is_some_and(|(kind, _)| kind == "variant")
    }
}
#[derive(Debug)]
pub(crate) struct WeaponInstance {
    pub(in crate::armory) id: u32,
    pub(super) guid: u64,
    pub(super) equipped: bool,
    pub(super) components: Vec<Component>,
}
impl WeaponInstance {
    pub(super) fn base(&self, id: u32) -> Option<&Component> {
        let mut kits = self
            .components
            .iter()
            .filter(|r| r.parent == self.guid && r.id == id);
        let result = kits.next()?;
        if kits.next().is_some() {
            return None;
        }
        Some(result)
    }
    pub(super) fn owns_part(&self, kit: u64, part: u32) -> bool {
        self.components
            .iter()
            .any(|c| c.parent == kit && c.id == part)
    }
}
pub(crate) fn instances(inv: &Value, root: u64) -> Result<Vec<WeaponInstance>, String> {
    let main = rows(inv, 0)?;
    let guns = rows(inv, 2)?;
    let container = container(&main, root)?;
    let registered: Vec<_> = column(inv, ITEMS)?
        .iter()
        .map(|v| v.as_u64().ok_or(LAYOUT))
        .collect::<Result<_, _>>()?;
    let listed: BTreeSet<_> = registered.iter().copied().collect();
    if listed.len() != registered.len() {
        return Err(LAYOUT.into());
    }
    let mut guids = BTreeSet::new();
    let mut children: HashMap<u64, Vec<&Row>> = HashMap::new();
    for (kind, list) in [(1, &main), (3, &guns)] {
        for (i, row) in list.iter().enumerate() {
            if !guids.insert(row.guid) || !listed.contains(&(((i as u64) << 4) | kind)) {
                return Err(LAYOUT.into());
            }
            if kind == 1 {
                children.entry(row.parent).or_default().push(row);
            }
        }
    }
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for g in guns.iter().filter(|g| {
        g.parent == container
            && g.slot == game_hash("slotid_owned_weapons_0")
            && g.item != game_hash("weaponspec_unarmed_default")
    }) {
        let mut components = Vec::new();
        let mut stack = Vec::new();
        if let Some(c) = children.get(&g.guid) {
            stack.extend(c.iter().rev().map(|r| (*r, 1, true)));
        }
        while let Some((r, depth, ancestors_equipped)) = stack.pop() {
            if !seen.insert(r.guid) {
                return Err(LAYOUT.into());
            }
            components.push(Component {
                index: r.index,
                id: r.item,
                guid: r.guid,
                parent: r.parent,
                slot: r.slot,
                depth,
                quantity: r.quantity,
                equipped: r.equipped,
                inherited: ancestors_equipped,
            });
            if let Some(c) = children.get(&r.guid) {
                stack.extend(
                    c.iter()
                        .rev()
                        .map(|child| (*child, depth + 1, ancestors_equipped && r.equipped)),
                );
            }
        }
        result.push(WeaponInstance {
            id: g.item,
            guid: g.guid,
            equipped: g.equipped,
            components,
        });
    }
    Ok(result)
}

const IDS: &str = "$0xc17a88eb";
const STATES: &str = "$0xd681b464";
#[derive(Debug, Clone, Copy)]
pub(crate) struct LockerState {
    pub(super) section: u32,
    pub(super) index: usize,
    pub(super) value: u8,
}
pub(crate) fn locker_states(save: &Save) -> Result<BTreeMap<u32, LockerState>, String> {
    // Save Garage 1.52.0 weaponunlocks._lists: each item has exactly one shared unlock state.
    let mut found = BTreeMap::new();
    let ids_key = format!("\"{IDS}\"");
    let states_key = format!("\"{STATES}\"");
    for (section, bytes) in save.section_bodies() {
        let text = std::str::from_utf8(bytes).map_err(|_| LAYOUT)?;
        if !text.contains(&ids_key) && !text.contains(&states_key) {
            continue;
        }
        if text.matches(&ids_key).count() != 1 || text.matches(&states_key).count() != 1 {
            return Err(LAYOUT.into());
        }
        let json = save.section_json(section)?;
        let list = json
            .pointer(&format!("/$0x7a47cb05/$0x{section:08x}"))
            .ok_or(LAYOUT)?;
        let read = |key: &str, ty: &str| -> Result<&[Value], String> {
            let v = list.get(key).ok_or(LAYOUT)?;
            if v.get("$content").and_then(Value::as_str) != Some(ty) {
                return Err(LAYOUT.into());
            }
            match v.get("$data") {
                Some(a) => a.as_array().map(Vec::as_slice).ok_or_else(|| LAYOUT.into()),
                None => Ok(&[]),
            }
        };
        let ids = read(IDS, "int_array")?;
        let states = read(STATES, "char_array")?;
        if ids.len() != states.len() {
            return Err(LAYOUT.into());
        }
        for (index, (id, state)) in ids.iter().zip(states).enumerate() {
            let value = state
                .as_u64()
                .and_then(|i| u8::try_from(i).ok())
                .ok_or(LAYOUT)?;
            if found
                .insert(
                    word(id)?,
                    LockerState {
                        section,
                        index,
                        value,
                    },
                )
                .is_some()
            {
                return Err(LAYOUT.into());
            }
        }
    }
    Ok(found)
}
pub(super) fn enable_finish(
    save: &mut Save,
    owner: usize,
    weapon: u64,
    component: u64,
) -> Result<(), String> {
    let data = save.section_json(INV)?;
    let view = Armory::read(&data, owner)?;
    let owned = view
        .instances
        .as_ref()
        .map_err(Clone::clone)?
        .iter()
        .find(|r| r.guid == weapon)
        .ok_or("Choose an owned weapon instance.")?;
    let target = owned
        .components
        .iter()
        .find(|r| r.guid == component && r.is_variant())
        .ok_or("Select an owned variant kit for this weapon.")?;
    let state = locker_states(save)?
        .get(&target.id)
        .copied()
        .ok_or("No locker state exists for this finish.")?;
    let next = state.value | 15;
    if state.value == next {
        return Err("This finish is already available in the locker.".into());
    }
    let path = format!(
        "/$0x7a47cb05/$0x{:08x}/{STATES}/$data/{}",
        state.section, state.index
    );
    let mut edited = save.clone();
    edited.patch_section(state.section, &[(&path, json!(next))])?;
    if locker_states(&edited)?.get(&target.id).map(|s| s.value) != Some(next) {
        return Err("Locker state failed read-back.".into());
    }
    *save = edited;
    Ok(())
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Filter {
    #[default]
    Installed,
    Stored,
    All,
    Customize,
    Appearance,
}
#[derive(Default)]
pub(super) struct Browser {
    filter: Filter,
    query: String,
    show_ids: bool,
    staged_switch: Option<switch::Preview>,
}

impl Browser {
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview_finishes(&mut self) { self.filter = Filter::Appearance; }
    pub(super) fn has_pending(&self) -> bool {
        self.staged_switch.is_some()
    }

    pub(super) fn clear_staging(&mut self) {
        self.staged_switch = None;
    }

    pub(super) fn confirm(&mut self, ui: &mut egui::Ui, blocked: bool) -> Option<Action> {
        let choice = self.staged_switch.as_ref()?;
        let (apply, discard) = crate::studio_ui::accent_card(ui, crate::studio_ui::PINK, |ui| {
            ui.heading("Review loadout change");
            ui.label(format!("Current · {}", choice.current));
            ui.label(format!("Replacement · {}", choice.replacement));
            ui.horizontal_wrapped(|ui| {
                let apply = ui
                    .add_enabled(!blocked, crate::studio_ui::primary("Apply loadout change"))
                    .clicked();
                (apply, ui.button("Discard loadout change").clicked())
            })
            .inner
        });
        let action = apply.then_some(Action::Switch(choice.change));
        if discard {
            self.clear_staging();
        }
        action
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    weapon: &WeaponInstance,
    browser: &mut Browser,
    view: &Armory,
    pending: bool,
    appearance: &mut Materials,
) -> Option<Action> {
    let installed = weapon.components.iter().filter(|r| r.installed()).count();
    let mut action = None;
    let filter = &mut browser.filter;
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            filter,
            Filter::Installed,
            format!("Active loadout · {installed}"),
        );
        ui.selectable_value(
            filter,
            Filter::Stored,
            format!("Other owned · {}", weapon.components.len() - installed),
        );
        ui.selectable_value(filter, Filter::All, "All components");
        ui.selectable_value(filter, Filter::Customize, "Attachments");
        ui.selectable_value(filter, Filter::Appearance, "Finishes");
    });
    if *filter == Filter::Appearance {
        return appearance.show(ui, weapon, view, pending);
    }
    if weapon.components.is_empty() {
        ui.weak("This weapon has no saved component rows.");
        return None;
    }
    if *filter == Filter::Customize {
        browser.staged_switch = switch::show(ui, weapon, &view.locker, pending);
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut browser.query)
                .desired_width(ui.available_width().min(260.))
                .hint_text("Find a component or item ID…"),
        );
        ui.checkbox(&mut browser.show_ids, "Show saved IDs");
    });
    let query = browser.query.trim().to_lowercase();
    let matches = |part: &Component| {
        if (*filter == Filter::Installed && !part.installed())
            || (*filter == Filter::Stored && part.installed())
        {
            return false;
        }
        query.is_empty()
            || part.label().to_lowercase().contains(&query)
            || part.slot_name().to_lowercase().contains(&query)
            || format!("{:08x}", part.id).contains(&query)
    };
    let mut found = false;
    for group in weapon.components.chunk_by(|_, next| next.depth > 1) {
        let kit = &group[0];
        let parts: Vec<_> = group[1..].iter().filter(|part| matches(part)).collect();
        if !matches(kit) && parts.is_empty() {
            continue;
        }
        found = true;
        let accent = if kit.installed() {
            crate::studio_ui::ICE
        } else {
            crate::studio_ui::PINK
        };
        crate::studio_ui::accent_card(ui, accent, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(kit.label());
                ui.colored_label(
                    accent,
                    if kit.installed() {
                        "Active kit"
                    } else {
                        "Stored kit"
                    },
                );
            });
            if browser.show_ids {
                ui.monospace(format!("Item {:08X} · slot {:08X}", kit.id, kit.slot));
            }
            if kit.is_variant()
                && let Some(state) = view.locker.get(&kit.id)
            {
                if state.value & 15 == 15 {
                    ui.weak("Selectable in shared locker");
                } else if ui
                    .add_enabled(!pending, egui::Button::new("Enable in shared locker"))
                    .on_hover_text(
                        "Makes this owned finish available to both characters in the story locker.",
                    )
                    .clicked()
                {
                    action = Some(Action::EnableFinish {
                        instance: weapon.guid,
                        kit: kit.guid,
                    });
                }
            }
            let columns = if ui.available_width() >= 470. { 2 } else { 1 };
            for row in parts.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (ui, part) in cols.iter_mut().zip(row) {
                        let tone = if part.installed() {
                            crate::studio_ui::ICE
                        } else {
                            crate::studio_ui::MUTED
                        };
                        egui::Frame::new()
                            .fill(crate::studio_ui::BG)
                            .corner_radius(7)
                            .inner_margin(egui::Margin::same(9))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.colored_label(tone, part.slot_name());
                                ui.strong(part.label()).on_hover_text(format!(
                                    "Item {:08X} · slot {:08X}",
                                    part.id, part.slot
                                ));
                                let detail = if part.quantity > 1 {
                                    format!("{} · quantity {}", part.state(), part.quantity)
                                } else {
                                    part.state().into()
                                };
                                if *filter != Filter::Installed || part.quantity > 1 || browser.show_ids {
                                    ui.colored_label(crate::studio_ui::MUTED, detail);
                                }
                                if part.parent != kit.guid
                                    && let Some(parent) =
                                        group.iter().find(|parent| parent.guid == part.parent)
                                {
                                    ui.weak(format!("Attached to {}", parent.label()));
                                }
                                if browser.show_ids {
                                    ui.monospace(format!("{:08X} · {:08X}", part.id, part.slot));
                                }
                            });
                    }
                });
            }
        });
    }
    if !found {
        ui.weak("No components match this view.");
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &[u8] = include_bytes!("../fixtures/armory-story.jsav");
    const FINISH: u32 = 980139260; // Recorded alternate civilian pistol kit in gunvariants.VARIANTS.
    pub(super) fn two_copies() -> (Save, u64, u64, u64, u32) {
        let mut save = Save::load(SAMPLE).unwrap();
        let pistol = game_hash("weaponspec_pistol_civilian_default");
        let donor = game_hash("weaponspec_pistol_service_default");
        apply(&mut save, 1, Action::Create(pistol)).unwrap();
        apply(&mut save, 1, Action::Create(donor)).unwrap();
        let parsed = save.section_json(INV).unwrap();
        let mut inv = parsed.pointer(&format!("{PLAYERS}/1")).unwrap().clone();
        let view = Armory::read(&parsed, 1).unwrap();
        let first = view.instances.as_ref().unwrap()[0].guid;
        let second = view.instances.as_ref().unwrap()[1].guid;
        let lookup = models().mods.iter().find(|m| m.gun == pistol).unwrap();
        let roots = rows(&inv, 0).unwrap();
        let base_row = roots.iter().position(|r| r.parent == second).unwrap();
        let kit_slot = roots.iter().find(|r| r.parent == first).unwrap().slot;
        array_mut(&mut inv[LISTS[2]], ITEM).unwrap()[1] = json!(pistol);
        array_mut(&mut inv[LISTS[0]], ITEM).unwrap()[base_row] = json!(lookup.kit);
        array_mut(&mut inv[LISTS[0]], SLOT).unwrap()[base_row] = json!(kit_slot);
        array_mut(&mut inv[LISTS[0]], FLAG).unwrap()[base_row] = json!(false);
        let (finish_guid, _) = view.next_guid(&parsed).unwrap();
        add_child(&mut inv, finish_guid, second, FINISH, kit_slot, 1, true).unwrap();
        save.patch_section(INV, &[(&format!("{PLAYERS}/1"), inv)])
            .unwrap();
        (save, first, second, finish_guid, pistol)
    }
    #[test]
    fn duplicate_copies_keep_separate_active_kits_spares_and_new_parts() {
        let (mut s, first, second, finish, gun) = two_copies();
        let m = models().mods.iter().find(|m| m.gun == gun).unwrap();
        let part = &m.items[0];
        let view = Armory::read(&s.section_json(INV).unwrap(), 1).unwrap();
        let copies = view.instances.unwrap();
        assert_eq!(copies.iter().filter(|r| r.id == gun).count(), 2);
        assert!(copies[0].base(m.kit).unwrap().installed());
        assert!(copies[0].components.iter().all(Component::installed));
        assert!(!copies[1].base(m.kit).unwrap().installed());
        assert_eq!(
            copies[1]
                .components
                .iter()
                .filter(|c| c.installed())
                .map(|c| c.guid)
                .collect::<Vec<_>>(),
            [finish]
        );
        assert!(
            copies[1]
                .components
                .iter()
                .any(|c| c.depth == 2 && c.equipped && !c.installed())
        );
        let wrong = Action::AddPart {
            instance: second,
            gun: game_hash("weaponspec_pistol_service_default"),
            part: part.id,
        };
        let initial = s.bytes();
        assert!(apply(&mut s, 1, wrong).is_err());
        assert_eq!(initial, s.bytes());
        apply(
            &mut s,
            1,
            Action::AddPart {
                instance: second,
                gun,
                part: part.id,
            },
        )
        .unwrap();
        let reloaded = Save::load(&s.bytes()).unwrap();
        let after = Armory::read(&reloaded.section_json(INV).unwrap(), 1)
            .unwrap()
            .instances
            .unwrap();
        assert_eq!((after[0].guid, after[1].guid), (first, second));
        assert!(!after[0].owns_part(after[0].base(m.kit).unwrap().guid, part.id));
        let child = after[1]
            .components
            .iter()
            .find(|p| p.id == part.id)
            .unwrap();
        assert_eq!(child.parent, after[1].base(m.kit).unwrap().guid);
        assert!(!child.installed());
        assert_eq!(child.state(), "Owned");
    }

    #[test]
    fn enabling_an_owned_variant_changes_only_its_shared_locker_state() {
        let (mut s, first, second, finish, _) = two_copies();
        let sec = 0x6296c122;
        let new = json!({"$0x7a47cb05":{"$0x6296c122":{IDS:{"$content":"int_array","$data":[42,FINISH,99]},STATES:{"$content":"char_array","$data":[4,16,213]}}}});
        s.replace_section(sec, serde_json::to_vec(&new).unwrap())
            .unwrap();
        let before = s.bytes();
        for (owner, instance) in [(0, second), (1, first)] {
            assert!(
                apply(
                    &mut s,
                    owner,
                    Action::EnableFinish {
                        instance,
                        kit: finish
                    }
                )
                .is_err()
            );
            assert_eq!(before, s.bytes());
        }
        let original = Save::load(&before).unwrap();
        let action = Action::EnableFinish {
            instance: second,
            kit: finish,
        };
        apply(&mut s, 1, action).unwrap();
        for (entity, contents) in original.section_bodies().filter(|(id, _)| *id != sec) {
            assert_eq!(s.section_bytes(entity).unwrap(), contents);
        }
        let expected = String::from_utf8(original.section_bytes(sec).unwrap().to_owned())
            .unwrap()
            .replace("[4,16,213]", "[4,31,213]");
        assert_eq!(s.section_bytes(sec).unwrap(), expected.as_bytes());
        let mut reloaded = Save::load(&s.bytes()).unwrap();
        assert_eq!(locker_states(&reloaded).unwrap()[&FINISH].value, 31);
        let bytes = reloaded.bytes();
        assert!(apply(&mut reloaded, 1, action).is_err());
        assert_eq!(reloaded.bytes(), bytes);
    }


}
