//! Follow the selected weapon's GUID subtree. A part flagged on an inactive kit remains selected on
//! that kit. Weapon holster state is independent of its configured loadout.
//! Unresolved labels, item kinds and slot captions retain their existing provenance.
//! Verified English item captions are packaged separately from those rules.
use super::*;
use std::collections::HashMap;
#[path = "armory_materials.rs"]
mod materials;
#[path = "armory_switch.rs"]
mod switch;
#[path = "armory_copy_build.rs"]
mod copy_build;
pub(super) use copy_build::{CopyParts, apply_copy};
pub(super) use materials::{Fitted, MaterialChange, Materials, Opens, apply_material, swatch};
pub(super) use switch::{Switch, apply_switch};

#[derive(Deserialize)]
struct Labels {
    items: HashMap<u32, (String, Option<String>)>,
    slots: HashMap<u32, Option<String>>,
}
fn with_captions(mut catalog: Labels, captions: HashMap<u32, String>) -> Labels {
    for (id, caption) in captions {
        let (_, legacy) = catalog
            .items
            .get_mut(&id)
            .expect("caption must refer to an existing component");
        assert!(legacy.is_none(), "caption must not override a legacy value");
        assert!(!caption.is_empty(), "caption must not be empty");
        *legacy = Some(caption);
    }
    catalog
}

fn with_stock_captions(mut catalog: Labels, ids: &[u32]) -> Labels {
    for id in ids {
        let (kind, prior) = catalog.items.get_mut(id).expect("existing stock caption ID");
        assert_eq!(kind.as_str(), "base", "stock caption must not classify an item");
        assert!(prior.is_none(), "stock caption cannot override an existing label");
        *prior = Some("Stock kit".to_owned());
    }
    catalog
}

fn with_slot_captions(mut catalog: Labels, captions: HashMap<u32, String>) -> Labels {
    for (id, caption) in captions {
        let old = catalog.slots.get_mut(&id).expect("existing slot for verified caption");
        assert!(old.is_none(), "slot caption cannot override a retained label");
        assert!(!caption.is_empty(), "slot caption must not be empty");
        *old = Some(caption);
    }
    assert!(catalog.slots.values().all(Option::is_some), "missing verified slot caption");
    catalog
}

pub(super) fn independent_slot_captions() -> &'static HashMap<u32, String> {
    static CAPTIONS: OnceLock<HashMap<u32, String>> = OnceLock::new();
    CAPTIONS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-slot-names.json"))
            .expect("packaged independent slot captions")
    })
}

fn labels() -> &'static Labels {
    static LABELS: OnceLock<Labels> = OnceLock::new();
    LABELS.get_or_init(|| {
        let mut catalog = Labels { items: HashMap::new(), slots: HashMap::new() };
        let captions: HashMap<u32, String> = serde_json::from_str(include_str!("../assets/armory-component-captions.json"))
            .expect("packaged independent component captions");
        let stock_ids: Vec<u32> = serde_json::from_str(include_str!(
            "../assets/armory-stock-caption-ids.json"
        )).expect("packaged native stock caption IDs");
        let roles: HashMap<u32, String> =
            serde_json::from_str(include_str!("../assets/native-component-roles.json"))
                .expect("typed weapon component roles");
        for (id, kind) in roles {
            assert!(matches!(kind.as_str(), "variant" | "finish" | "camo"));
            assert!(catalog.items.insert(id, (kind, None)).is_none());
        }
        for &id in &stock_ids {
            assert!(catalog.items.insert(id, ("base".into(), None)).is_none());
        }
        for &id in captions.keys() {
            catalog.items.entry(id).or_insert_with(|| ("attachment".into(), None));
        }
        let mut named = with_captions(catalog, captions);
        let part_names: HashMap<u32, String> =
            serde_json::from_str(include_str!("../assets/native-part-names.json"))
                .expect("native weapon part names");
        for (id, name) in part_names {
            let (kind, title) = named.items.entry(id).or_insert_with(|| ("attachment".into(), None));
            assert_eq!(kind, "attachment");
            assert!(!name.is_empty());
            // Shop display text takes precedence over generated component names.
            title.get_or_insert(name);
        }
        let mut stock = with_stock_captions(named, &stock_ids);
        materials::add_fitted_names(&mut stock);
        let slots = independent_slot_captions().clone();
        stock.slots.extend(slots.keys().map(|&id| (id, None)));
        with_slot_captions(stock, slots)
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
        match labels().slots.get(&self.slot).and_then(Option::as_deref) {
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
    pub(super) weathering: Option<u8>,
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
    // A matching ID alone does not establish the stock kit's position.
    pub(super) fn spare_base(&self, kit: u32) -> Option<&Component> {
        let scope = super::spares::menu().ok()?.stock_scope(self.id)?;
        self.base(kit).filter(|c| kit == scope.kit && c.slot == scope.root_slot && c.quantity == 1)
    }
    pub(super) fn has_spare_row(&self, guid: u64, kit: u64, item: u32, slot: u32) -> bool {
        self.components.iter().any(|row| {
            row.guid == guid && row.parent == kit && row.id == item && row.slot == slot
                && row.quantity == 1 && !row.equipped
        })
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
            weathering: weathering_column(&inv[LISTS[2]], guns.len())
                .and_then(|(values, _)| values.get(g.index).and_then(weathering_byte))
                .filter(|_| g.quantity == 1 && !throwables::contains(g.item)),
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
    // Each item has one shared unlock state: 15 when held, 0 when not, in game-written saves.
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

pub(super) fn active_kit_caption(weapon: &WeaponInstance) -> Option<String> {
    let mut active = weapon.components.iter().filter(|part| {
        part.parent == weapon.guid && part.depth == 1 && part.installed()
            && labels().items.get(&part.id).is_some_and(|(kind, _)| matches!(kind.as_str(), "base" | "variant"))
    });
    let kit = active.next()?;
    active.next().is_none().then(|| kit.label())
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
    staged_copy: Option<copy_build::CopyPreview>,
}

impl Browser {
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview_finishes(&mut self) { self.filter = Filter::Appearance; }
    pub(super) fn has_pending(&self) -> bool {
        self.staged_switch.is_some() || self.staged_copy.is_some()
    }

    pub(super) fn clear_staging(&mut self) {
        self.staged_switch = None;
        self.staged_copy = None;
    }

    pub(super) fn confirm(&mut self, ui: &mut egui::Ui, blocked: bool) -> Option<Action> {
        if let Some(preview) = &mut self.staged_copy {
            let (action, discard) = preview.confirm(ui, blocked);
            if discard { self.clear_staging(); }
            return action;
        }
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
        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
        for (value, label, count) in [
            (Filter::Installed, "Active loadout", installed.to_string()),
            (Filter::Stored, "Other owned", (weapon.components.len() - installed).to_string()),
            (Filter::All, "All components", String::new()),
            (Filter::Customize, "Parts & attachments", String::new()),
            (Filter::Appearance, "Finishes", String::new()),
        ] {
            if crate::studio_ui::pill(ui, *filter == value, label, &count).clicked() {
                *filter = value;
            }
        }
    });
    ui.add_space(6.);
    if *filter == Filter::Appearance {
        return appearance.show(ui, weapon, view, pending);
    }
    if weapon.components.is_empty() {
        ui.weak("This weapon has no saved component rows.");
        return None;
    }
    if *filter == Filter::Customize {
        browser.staged_switch = switch::show(ui, weapon, &view.locker, pending);
        if browser.staged_switch.is_none() {
            browser.staged_copy = copy_build::show_donors(ui, view, weapon, pending);
        }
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
            let columns = if ui.available_width() >= 330. { 2 } else { 1 };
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
#[path = "armory_pair_audit.rs"]
mod pair_audit;

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &[u8] = include_bytes!("../fixtures/armory-story.jsav");
    const FINISH: u32 = 980139260; // Recorded alternate civilian pistol kit in gunvariants.VARIANTS.
    pub(super) fn create_stock(save: &mut Save, model: u32) -> Recipe {
        let kinds = assembly::kinds(model);
        let kind = u8::try_from(kinds.iter().position(|&kind| kind == "stock").unwrap()).unwrap();
        let mounts = [0; 16];
        let expected = assembly::chosen(model, kind, 0, mounts).unwrap();
        apply(save, 1, Action::Assemble(model, kind, 0, mounts).confirmed(1)).unwrap();
        expected
    }

    pub(super) fn stock_scope(model: u32) -> spare_menu::StockScope {
        spares::menu().unwrap().stock_scope(model).unwrap()
    }

    pub(super) fn menu_choices(
        scope: spare_menu::StockScope,
        owned: &std::collections::BTreeSet<u32>,
        access: spare_menu::PaletteAccess,
        include: impl Fn(spare_menu::SectionKey) -> bool,
    ) -> Vec<&'static spare_menu::Choice> {
        let menu = spares::menu().unwrap();
        let mut choices = Vec::new();
        for section in menu.sections(scope, owned, access).unwrap() {
            if !include(section.key) {
                continue;
            }
            let mut page = 0;
            loop {
                let entries = menu.page(scope, section.key, owned, access, "", page).unwrap();
                choices.extend(entries.choices);
                if !entries.more {
                    break;
                }
                page += 1;
            }
        }
        choices
    }

    pub(super) fn stock_choices(weapon: &WeaponInstance) -> Vec<&'static spare_menu::Choice> {
        let scope = stock_scope(weapon.id);
        let root = weapon.spare_base(scope.kit).unwrap();
        let owned = weapon.components.iter().filter(|row| row.parent == root.guid)
            .map(|row| row.id).collect();
        menu_choices(scope, &owned, spare_menu::PaletteAccess::Hidden, |_| true)
    }

    pub(super) fn stock_request(weapon: &WeaponInstance, part: &spare_menu::Choice) -> spares::Request {
        let root = weapon.spare_base(stock_scope(weapon.id).kit).unwrap();
        spares::Request {
            owner: 1,
            instance: weapon.guid,
            root: root.guid,
            gun: weapon.id,
            item: part.item,
            slot: part.slot,
            route: spares::Route::Stock,
        }
    }

    pub(super) fn two_copies() -> (Save, u64, u64, u64, u32) {
        let mut save = Save::load(SAMPLE).unwrap();
        let pistol = game_hash("weaponspec_pistol_civilian_default");
        let donor = game_hash("weaponspec_pistol_service_default");
        create_stock(&mut save, pistol);
        create_stock(&mut save, donor);
        let parsed = save.section_json(INV).unwrap();
        let mut inv = parsed.pointer(&format!("{PLAYERS}/1")).unwrap().clone();
        let view = Armory::read(&parsed, 1).unwrap();
        let first = view.instances.as_ref().unwrap()[0].guid;
        let second = view.instances.as_ref().unwrap()[1].guid;
        let scope = stock_scope(pistol);
        let roots = rows(&inv, 0).unwrap();
        let base_row = roots.iter().position(|r| r.parent == second).unwrap();
        let kit_slot = scope.root_slot;
        array_mut(&mut inv[LISTS[2]], ITEM).unwrap()[1] = json!(pistol);
        array_mut(&mut inv[LISTS[0]], ITEM).unwrap()[base_row] = json!(scope.kit);
        array_mut(&mut inv[LISTS[0]], SLOT).unwrap()[base_row] = json!(kit_slot);
        array_mut(&mut inv[LISTS[0]], FLAG).unwrap()[base_row] = json!(false);
        let (finish_guid, _) = view.next_guid(&parsed).unwrap();
        add_child(&mut inv, finish_guid, second, FINISH, kit_slot, 1, true).unwrap();
        save.patch_section(INV, &[(&format!("{PLAYERS}/1"), inv)])
            .unwrap();
        (save, first, second, finish_guid, pistol)
    }
    #[test]
    fn verified_captions_display_without_granting_variant_eligibility() {
        let entries = [
            (0x0094BE96, "The Silver 1922", true),
            (0x08EBCE6B, "Dark", false),
            (0x043DEDD7, "Pink Topo Map", false),
            (0x01CE1635, "Standard", false),
            (0xF1C71005, "Component · F1C71005", false),
        ];
        for (id, label, variant) in entries {
            let mut row = Component {
                id,
                guid: 2,
                parent: 1,
                slot: 0,
                depth: 1,
                quantity: 1,
                equipped: true,
                inherited: true,
                index: 0,
            };
            assert_eq!(row.label(), label, "label at {id:08X}");
            assert_eq!(row.is_variant(), variant, "role at {id:08X}");
            row.depth = 2;
            assert_eq!(row.label(), label);
            assert!(!row.is_variant());
        }
    }

    #[test]
    #[should_panic(expected = "caption must not override a legacy value")]
    fn verified_caption_cannot_override_a_remaining_caption() {
        let catalog = Labels {
            items: HashMap::from([(1, ("base".into(), Some("Stock kit".into())))]),
            slots: HashMap::new(),
        };
        with_captions(catalog, HashMap::from([(1, "Different".into())]));
    }

    #[test]
    fn derived_stock_captions_preserve_stock_and_variant_roles() {
        let catalog = labels();
        let stocks: Vec<_> = catalog.items.values().filter(|(kind, _)| kind == "base").collect();
        assert_eq!(stocks.len(), 66);
        assert!(stocks.iter().all(|(_, text)| text.as_deref() == Some("Stock kit")));
        assert_eq!(catalog.items[&0x847EABEB].1.as_deref(), Some("Standard Polymer"));
        assert_eq!(catalog.items.values().filter(|(kind, _)| kind == "variant").count(), 130);
    }

    #[test]
    #[should_panic(expected = "stock caption must not classify an item")]
    fn derived_stock_caption_never_reclassifies_a_variant() {
        with_stock_captions(Labels {
            items: HashMap::from([(1, ("variant".into(), None))]),
            slots: HashMap::new(),
        }, &[1]);
    }

    #[test]
    fn native_titles_preserve_shop_names_and_picker_scope() {
        let before: HashMap<u32, String> =
            serde_json::from_str(include_str!("../assets/armory-component-captions.json")).unwrap();
        let catalog = labels();
        for (id, name) in before {
            assert_eq!(catalog.items[&id].1.as_ref(), Some(&name));
        }
        assert_eq!(independent_slot_captions().len(), 931);
        for (&slot, name) in independent_slot_captions() {
            assert_eq!(catalog.slots[&slot].as_ref(), Some(name));
        }
        assert_eq!(catalog.slots.len(), 931);
        assert_eq!(catalog.slots[&0x63959F4D].as_deref(), Some("Light"));
        assert_eq!(catalog.slots[&0x6C8CDBA4].as_deref(), Some("Kit"));
        assert_eq!(catalog.items[&494188].1.as_deref(), Some("Sight Dot 03"));
        assert_eq!(catalog.items[&0xFA12E791].0, "variant");
        assert!(!catalog.items.contains_key(&0x9305B597));
    }

    #[test]
    fn verified_slot_names_are_display_only() {
        let actual = labels();
        assert_eq!(actual.slots.len(), 931);
        assert!(actual.slots.values().all(Option::is_some));
        let mut example = Labels {
            items: HashMap::from([(10, ("attachment".into(), None))]),
            slots: HashMap::from([(20, None), (30, Some("Rcvr".into()))]),
        };
        example = with_slot_captions(example, HashMap::from([(20, "Barrel".into())]));
        assert_eq!(example.slots[&20].as_deref(), Some("Barrel"));
        assert_eq!(example.slots[&30].as_deref(), Some("Rcvr"));
        assert_eq!(example.items[&10], ("attachment".to_owned(), None));
    }

    #[test]
    #[should_panic(expected = "missing verified slot caption")]
    fn verified_slot_labels_fail_closed_when_missing() {
        with_slot_captions(Labels {
            items: HashMap::new(), slots: HashMap::from([(1, None)]),
        }, HashMap::new());
    }

    #[test]
    fn independently_named_appearance_parts_do_not_unlock_a_locker() {
        let (mut save, _, weapon, component, _) = two_copies();
        let inv = save.section_json(INV).unwrap();
        let pos = Armory::read(&inv, 1).unwrap().instances.unwrap().iter()
            .find(|w| w.guid == weapon).unwrap().components.iter()
            .find(|r| r.guid == component).unwrap().index;
        let path = format!("{PLAYERS}/1/{}/{ITEM}/$data/{pos}", LISTS[0]);
        let sec = 0x6296c122;
        for id in [0x08EBCE6B_u32, 0x043DEDD7, 0x01CE1635] {
            save.patch_section(INV, &[(&path, json!(id))]).unwrap();
            save.replace_section(sec, serde_json::to_vec(&json!({
                "$0x7a47cb05": {"$0x6296c122": {
                    IDS: {"$content":"int_array", "$data":[id]},
                    STATES: {"$content":"char_array", "$data":[16]},
                }}
            })).unwrap()).unwrap();
            let bytes = save.bytes();
            assert_eq!(apply(&mut save, 1, Action::EnableFinish { instance: weapon, kit: component })
                .unwrap_err(), "Select an owned variant kit for this weapon.");
            assert_eq!(save.bytes(), bytes);
        }
    }

    #[test]
    fn synthetic_experimental_rows_reopen_without_enabling_an_override() {
        let (original, recipient, donor, variant, gun) = two_copies();
        use spare_menu::PaletteAccess;
        let original_data = original.section_json(INV).unwrap();
        let view = Armory::read(&original_data, 1).unwrap();
        let target = view.instances.as_ref().unwrap().iter().find(|w| w.guid == recipient).unwrap();
        let scope = stock_scope(gun);
        let owned = Default::default();
        let foreign_scope = stock_scope(game_hash("weaponspec_pistol_service_default"));
        let catalogue = spares::menu().unwrap();
        let foreign = menu_choices(foreign_scope, &owned, PaletteAccess::Hidden, |_| true)
            .into_iter()
            .find(|part| catalogue.lookup_exact(scope, part.item, &owned, PaletteAccess::Hidden)
                .unwrap().is_none())
            .unwrap();
        let target_part = stock_choices(target)[0];
        let target_kit = target.spare_base(scope.kit).unwrap().guid;
        for (parent, instance, item, slot) in [
            (target_kit, recipient, foreign.item, foreign.slot),
            (target_kit, recipient, 0x043DEDD7, target_part.slot),
            (variant, donor, target_part.item, target_part.slot),
        ] {
            let (row_guid, _) = view.next_guid(&original_data).unwrap();
            let owner_path = format!("{PLAYERS}/1");
            let mut inventory = original_data.pointer(&owner_path).unwrap().clone();
            // Deliberately bypass normal edit rules on an in-memory synthetic fixture.
            add_child(&mut inventory, row_guid, parent, item, slot, 1, true).unwrap();
            let mut sandbox = original.clone();
            sandbox.patch_section(INV, &[(&owner_path, inventory)]).unwrap();
            let bytes = sandbox.bytes();
            let reopened = Save::load(&bytes).unwrap();
            assert_eq!(reopened.bytes(), bytes);
            for (id, body) in original.section_bodies().filter(|(id, _)| *id != INV) {
                assert_eq!(reopened.section_bytes(id).unwrap(), body);
            }
            let data = reopened.section_json(INV).unwrap();
            assert_eq!(data.pointer(&format!("{PLAYERS}/0")), original_data.pointer(&format!("{PLAYERS}/0")));
            let view = Armory::read(&data, 1).unwrap();
            let weapons = view.instances.unwrap();
            let row = weapons.iter().find(|w| w.guid == instance).unwrap().components.iter()
                .find(|row| row.guid == row_guid).unwrap();
            assert_eq!((row.parent, row.id, row.slot, row.equipped), (parent, item, slot, true));
            assert!(!weapons.iter().find(|w| w.guid != instance).unwrap().components.iter()
                .any(|row| row.guid == row_guid));
        }
        let mut safe = original.clone();
        let result = apply(&mut safe, 1, Action::Spare(stock_request(target, foreign)));
        assert_eq!(result.unwrap_err(), "Choose a verified spare mount on this stock kit.");
        assert_eq!(safe.bytes(), original.bytes());
    }

    #[test]
    fn a_compatible_donor_part_can_be_added_to_the_standard_kit_only() {
        let (mut save, recipient, donor, variant, gun) = two_copies();
        let original = save.section_json(INV).unwrap();
        let view = Armory::read(&original, 1).unwrap();
        let target = view.instances.as_ref().unwrap().iter().find(|w| w.guid == recipient).unwrap();
        let part = stock_choices(target)[0];
        let request = stock_request(target, part);
        let (donor_row, _) = view.next_guid(&original).unwrap();
        let path = format!("{PLAYERS}/1");
        let mut inv = original.pointer(&path).unwrap().clone();
        add_child(&mut inv, donor_row, variant, part.item, part.slot, 1, true).unwrap();
        save.patch_section(INV, &[(&path, inv)]).unwrap();
        let before = save.clone();
        apply(&mut save, 1, Action::Spare(request)).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        let data = reopened.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let weapons = view.instances.unwrap();
        let standard = weapons.iter().find(|w| w.guid == recipient).unwrap();
        let child = standard.components.iter().find(|r| r.id == part.item).unwrap();
        assert_eq!(child.parent, request.root);
        assert_ne!(child.guid, donor_row);
        assert!(!child.equipped, "Add Part grants an owned spare, not an automatic fit");
        let named = weapons.iter().find(|w| w.guid == donor).unwrap();
        let original_part = named.components.iter().find(|r| r.guid == donor_row).unwrap();
        assert_eq!((original_part.parent, original_part.slot, original_part.equipped),
                   (variant, part.slot, true));
        for (id, body) in before.section_bodies().filter(|(id, _)| *id != INV) {
            assert_eq!(reopened.section_bytes(id).unwrap(), body);
        }
    }

    #[test]
    fn duplicate_copies_keep_separate_active_kits_spares_and_new_parts() {
        let (mut s, first, second, finish, gun) = two_copies();
        let scope = stock_scope(gun);
        let view = Armory::read(&s.section_json(INV).unwrap(), 1).unwrap();
        let copies = view.instances.unwrap();
        let part = stock_choices(&copies[1])[0];
        let request = stock_request(&copies[1], part);
        assert_eq!(copies.iter().filter(|r| r.id == gun).count(), 2);
        assert!(copies[0].base(scope.kit).unwrap().installed());
        assert!(copies[0].components.iter().all(Component::installed));
        assert!(!copies[1].base(scope.kit).unwrap().installed());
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
        let wrong = Action::Spare(spares::Request {
            gun: game_hash("weaponspec_pistol_service_default"),
            ..request
        });
        let initial = s.bytes();
        assert!(apply(&mut s, 1, wrong).is_err());
        assert_eq!(initial, s.bytes());
        apply(&mut s, 1, Action::Spare(request)).unwrap();
        let reloaded = Save::load(&s.bytes()).unwrap();
        let after = Armory::read(&reloaded.section_json(INV).unwrap(), 1)
            .unwrap()
            .instances
            .unwrap();
        assert_eq!((after[0].guid, after[1].guid), (first, second));
        assert!(!after[0].owns_part(after[0].base(scope.kit).unwrap().guid, part.item));
        let child = after[1]
            .components
            .iter()
            .find(|p| p.id == part.item)
            .unwrap();
        assert_eq!(child.parent, after[1].base(scope.kit).unwrap().guid);
        assert!(!child.installed());
        assert_eq!(child.state(), "Owned");
    }

    #[test]
    fn unknown_kit_caption_is_readable_but_cannot_enable_locker_state() {
        let (mut save, _, weapon, variant, _) = two_copies();
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let kit = view.instances.as_ref().unwrap().iter()
            .find(|w| w.guid == weapon).unwrap().components.iter()
            .find(|c| c.guid == variant).unwrap();
        assert_eq!(kit.label(), "Mahi Nipper .38");
        assert!(kit.is_variant());

        let unknown = 0xF1C71005_u32;
        assert!(!labels().items.contains_key(&unknown));
        let path = format!("{PLAYERS}/{}/{}/{ITEM}/$data/{}", view.player, LISTS[0], kit.index);
        save.patch_section(INV, &[(&path, json!(unknown))]).unwrap();
        let ledger = json!({"$0x7a47cb05": {"$0x6296c122": {
            IDS: {"$content": "int_array", "$data": [unknown]},
            STATES: {"$content": "char_array", "$data": [16]},
        }}});
        save.replace_section(0x6296c122, serde_json::to_vec(&ledger).unwrap()).unwrap();

        let mut reopened = Save::load(&save.bytes()).unwrap();
        let data = reopened.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let kit = view.instances.as_ref().unwrap().iter()
            .find(|w| w.guid == weapon).unwrap().components.iter()
            .find(|c| c.guid == variant).unwrap();
        assert_eq!(kit.id, unknown);
        assert_eq!(kit.depth, 1);
        assert_eq!(kit.label(), "Kit · F1C71005");
        assert!(!kit.is_variant());
        assert_eq!(locker_states(&reopened).unwrap()[&unknown].value, 16);

        let before = reopened.bytes();
        let result = apply(&mut reopened, 1, Action::EnableFinish {
            instance: weapon,
            kit: variant,
        });
        assert_eq!(result.unwrap_err(), "Select an owned variant kit for this weapon.");
        assert_eq!(reopened.bytes(), before);
    }

    // FA12E791 also appears as stock in unrelated public model records.
    // This fixture protects only today's editor behavior, not game ownership.
    #[test]
    fn shared_stock_identity_does_not_silently_reclassify_legacy_locker_role() {
        let (mut save, _, weapon, component, _) = two_copies();
        let item = 0xFA12E791_u32;
        let section = 0x6296c122;
        let data = save.section_json(INV).unwrap();
        let view = Armory::read(&data, 1).unwrap();
        let row = view.instances.as_ref().unwrap().iter()
            .find(|w| w.guid == weapon).unwrap().components.iter()
            .find(|r| r.guid == component).unwrap();
        let path = format!("{PLAYERS}/{}/{}/{ITEM}/$data/{}", view.player, LISTS[0], row.index);
        save.patch_section(INV, &[(&path, json!(item))]).unwrap();
        let action = Action::EnableFinish { instance: weapon, kit: component };
        let unchanged = save.bytes();
        assert!(apply(&mut save, 1, action).is_err());
        assert_eq!(save.bytes(), unchanged);

        let ledger = json!({"$0x7a47cb05": {"$0x6296c122": {
            IDS: {"$content": "int_array", "$data": [11, item, 12]},
            STATES: {"$content": "char_array", "$data": [0, 160, 213]},
        }}});
        save.replace_section(section, serde_json::to_vec(&ledger).unwrap()).unwrap();
        let baseline = save.clone();
        apply(&mut save, 1, action).unwrap();
        let mut reopened = Save::load(&save.bytes()).unwrap();
        let states = locker_states(&reopened).unwrap();
        assert_eq!((states[&11].value, states[&item].value, states[&12].value), (0, 175, 213));
        for (id, body) in baseline.section_bodies().filter(|(id, _)| *id != section) {
            assert_eq!(reopened.section_bytes(id).unwrap(), body);
        }
        let once = reopened.bytes();
        assert!(apply(&mut reopened, 1, action).is_err());
        assert_eq!(reopened.bytes(), once);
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
