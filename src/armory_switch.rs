//! Select between two items already attached to this same weapon.
//! Native profiles, fitted records and registered inventory observations
//! provide the compatibility map. Component classifications still use
//! attributed inventory data. Selection never creates items or locker flags.
use super::*;

#[derive(Deserialize)]
struct ModelSlots {
    slot: u32,
    kits: BTreeSet<u32>,
    base: BTreeMap<u32, BTreeSet<(u32, u32)>>,
}
fn slots() -> &'static BTreeMap<u32, ModelSlots> {
    static TABLE: OnceLock<BTreeMap<u32, ModelSlots>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-switches.json"))
            .expect("packaged weapon compatibility")
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::armory) struct Switch {
    weapon: u64,
    model: u32,
    parent: u64,
    slot: u32,
    old_guid: u64,
    old_id: u32,
    new_guid: u64,
    new_id: u32,
}
pub(super) struct Preview {
    pub(super) change: Switch,
    pub(super) current: String,
    pub(super) replacement: String,
}

// Preserve identity, membership of the current kit, and exactly one choice
// per exclusive slot. Multi-selection and empty slots have different semantics.
fn candidate<'a>(
    w: &'a WeaponInstance,
    new: &'a Component,
    locker: &BTreeMap<u32, LockerState>,
) -> Option<(&'a Component, Switch)> {
    if new.equipped || !new.inherited || new.quantity != 1 || materials::is_surface_slot(new.slot) {
        return None;
    }
    let model = slots().get(&w.id)?;
    let siblings = || {
        w.components
            .iter()
            .filter(|r| r.parent == new.parent && r.slot == new.slot)
    };
    let mut current = siblings().filter(|r| r.equipped);
    let old = current.next()?;
    if current.next().is_some()
        || old.quantity != 1
        || old.id == new.id
        || siblings()
            .filter(|r| r.id == new.id || r.id == old.id)
            .count()
            != 2
    {
        return None;
    }
    match new.depth {
        1 => {
            if new.parent != w.guid
                || new.slot != model.slot
                || !model.kits.contains(&new.id)
                || !model.kits.contains(&old.id)
            {
                return None;
            }
            // Some uncommon kits share model slots but are not confirmed locker choices.
            for kit in [old, new] {
                match labels().items.get(&kit.id).map(|(kind, _)| kind.as_str()) {
                    Some("base") => {}
                    Some("variant") if locker.get(&kit.id).is_some_and(|s| s.value & 15 == 15) => {}
                    _ => return None,
                }
            }
            if w.components
                .iter()
                .filter(|r| r.parent == w.guid && r.equipped)
                .count()
                != 1
            {
                return None;
            }
        }
        2 => {
            let kit = w
                .components
                .iter()
                .find(|r| r.guid == new.parent && r.parent == w.guid && r.installed())?;
            if w.components
                .iter()
                .filter(|r| r.parent == w.guid && r.equipped)
                .count()
                != 1
            {
                return None;
            }
            let compatible = model.base.get(&kit.id)?;
            if !compatible.contains(&(old.id, old.slot))
                || !compatible.contains(&(new.id, new.slot))
            {
                return None;
            }
            if w.components
                .iter()
                .any(|r| r.parent == old.guid || r.parent == new.guid)
            {
                return None;
            }
        }
        _ => return None,
    }
    Some((
        old,
        Switch {
            weapon: w.guid,
            model: w.id,
            parent: new.parent,
            slot: new.slot,
            old_guid: old.guid,
            old_id: old.id,
            new_guid: new.guid,
            new_id: new.id,
        },
    ))
}

pub(in crate::armory) fn apply_switch(
    save: &mut Save,
    owner: usize,
    change: Switch,
) -> Result<(), String> {
    let data = save.section_json(INV)?;
    let view = Armory::read(&data, owner)?;
    let weapons = view.instances.as_ref().map_err(Clone::clone)?;
    let weapon = weapons
        .iter()
        .find(|w| w.guid == change.weapon && w.id == change.model)
        .ok_or("The selected weapon instance has changed.")?;
    let target = weapon
        .components
        .iter()
        .find(|r| r.guid == change.new_guid)
        .ok_or("The selected component has changed.")?;
    // Only finish selection depends on the shared locker state.
    let locker = if target.depth == 1 {
        locker_states(save)?
    } else {
        BTreeMap::new()
    };
    let (previous, expected) = candidate(weapon, target, &locker)
        .ok_or("This saved slot no longer has a compatible replacement.")?;
    if expected != change {
        return Err("The current selection changed. Reopen Customize.".into());
    }
    let flag_path = format!("{PLAYERS}/{}/{}/{FLAG}", view.player, LISTS[0]);
    let path = if data.pointer(&flag_path).is_some_and(Value::is_array) {
        flag_path
    } else {
        format!("{flag_path}/$data")
    };
    let previous_path = format!("{path}/{}", previous.index);
    let new_path = format!("{path}/{}", target.index);
    if data.pointer(&previous_path) != Some(&json!(true))
        || data.pointer(&new_path) != Some(&json!(false))
    {
        return Err("The equipped flags do not match this weapon selection.".into());
    }
    let mut next = save.clone();
    next.patch_section(
        INV,
        &[(&previous_path, json!(false)), (&new_path, json!(true))],
    )?;
    let check = Armory::read(&next.section_json(INV)?, owner)?.instances?;
    let changed = check
        .iter()
        .find(|w| w.guid == change.weapon)
        .ok_or(LAYOUT)?;
    let reverse = changed
        .components
        .iter()
        .find(|c| c.guid == change.old_guid)
        .and_then(|c| candidate(changed, c, &locker));
    if !reverse.is_some_and(|(now, _)| now.guid == change.new_guid) {
        return Err("The selected loadout failed read-back.".into());
    }
    *save = next;
    Ok(())
}

pub(super) fn show(
    ui: &mut egui::Ui,
    weapon: &WeaponInstance,
    locker: &BTreeMap<u32, LockerState>,
    pending: bool,
) -> Option<Preview> {
    let mut choices: Vec<_> = weapon
        .components
        .iter()
        .filter_map(|new| candidate(weapon, new, locker).map(|(old, change)| (new, old, change)))
        .collect();
    choices.sort_by_key(|(new, _, _)| (new.depth, new.slot, new.label()));
    if choices.is_empty() {
        ui.weak("No compatible replacement is owned for an active slot on this weapon.");
        return None;
    }
    ui.heading("Compatible owned alternatives");
    let mut action = None;
    ui.scope(|ui| {
        for (new, old, change) in choices {
            ui.push_id(new.guid, |ui| {
                crate::studio_ui::accent_card(ui, crate::studio_ui::PINK, |ui| {
                    ui.colored_label(crate::studio_ui::PINK, new.slot_name());
                    ui.heading(new.label());
                    ui.weak(format!("Currently selected · {}", old.label()));
                    let button = if new.depth == 1 {
                        "Review kit change"
                    } else {
                        "Review attachment change"
                    };
                    if ui
                        .add_enabled(!pending, egui::Button::new(button))
                        .clicked()
                    {
                        action = Some(Preview {
                            change,
                            current: old.label(),
                            replacement: new.label(),
                        });
                    }
                });
            });
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("armory_switch_roundtrip.rs");
    fn loadouts(save: &Save, owner: usize) -> Vec<WeaponInstance> {
        Armory::read(&save.section_json(INV).unwrap(), owner)
            .unwrap()
            .instances
            .unwrap()
    }
    fn check_switch(save: &Save, owner: usize, change: Switch) {
        let bytes = save.bytes();
        let data = save.section_json(INV).unwrap();
        let before = Armory::read(&data, owner).unwrap();
        let initial = before
            .instances
            .as_ref()
            .unwrap()
            .iter()
            .find(|r| r.guid == change.weapon)
            .unwrap();
        let old = initial
            .components
            .iter()
            .find(|c| c.guid == change.old_guid)
            .unwrap();
        let new = initial
            .components
            .iter()
            .find(|c| c.guid == change.new_guid)
            .unwrap();
        let mut expected = data.clone();
        let flags = &mut expected.pointer_mut(PLAYERS).unwrap()[before.player][LISTS[0]][FLAG];
        flags[old.index] = json!(false);
        flags[new.index] = json!(true);
        let mut edited = save.clone();
        apply(&mut edited, owner, Action::Switch(change)).unwrap();
        let mut reloaded = Save::load(&edited.bytes()).unwrap();
        assert_eq!(
            reloaded.section_json(INV).unwrap(),
            expected,
            "Only the two owned-instance flags may change"
        );
        for (section, body) in save.section_bodies().filter(|(section, _)| *section != INV) {
            assert_eq!(reloaded.section_bytes(section).unwrap(), body);
        }
        let first_apply = reloaded.bytes();
        assert!(
            apply(&mut reloaded, owner, Action::Switch(change)).is_err(),
            "A repeated click must reject the stale choice"
        );
        assert_eq!(reloaded.bytes(), first_apply);
        let choices = loadouts(&reloaded, owner);
        let w = choices.iter().find(|r| r.guid == change.weapon).unwrap();
        let original = w
            .components
            .iter()
            .find(|r| r.guid == change.old_guid)
            .unwrap();
        let inverse = candidate(w, original, &locker_states(&reloaded).unwrap())
            .unwrap()
            .1;
        apply(&mut reloaded, owner, Action::Switch(inverse)).unwrap();
        assert_eq!(
            reloaded.bytes(),
            bytes,
            "Selecting the original setup must restore the exact slot"
        );
    }

    #[test]
    fn switching_one_owned_slide_is_reversible_and_preserves_the_second_copy_and_character() {
        let (mut s, first, second, _, _) = super::super::tests::two_copies();
        let slide = 1109760519;
        let initial = loadouts(&s, 1);
        let weapon = initial.iter().find(|w| w.guid == first).unwrap();
        let part = super::super::tests::stock_choices(weapon).into_iter()
            .find(|part| part.item == slide).unwrap();
        apply(&mut s, 1, Action::Spare(super::super::tests::stock_request(weapon, part))).unwrap();
        let all = loadouts(&s, 1);
        let weapon = all.iter().find(|w| w.guid == first).unwrap();
        let dest = weapon.components.iter().find(|c| c.id == slide).unwrap();
        let (_, change) = candidate(weapon, dest, &BTreeMap::new()).unwrap();
        let before = s.bytes();
        for (owner, invalid) in [
            (0, change),
            (
                1,
                Switch {
                    weapon: second,
                    ..change
                },
            ),
            (1, Switch { slot: 0, ..change }),
        ] {
            assert!(apply(&mut s, owner, Action::Switch(invalid)).is_err());
            assert_eq!(s.bytes(), before);
        }
        check_switch(&s, 1, change);
        let mut unsupported = s.clone();
        let path = format!("{PLAYERS}/1/{}/{SLOT}/$data/{}", LISTS[0], dest.index);
        unsupported
            .patch_section(INV, &[(&path, json!(0x12345678))])
            .unwrap();
        let before = unsupported.bytes();
        assert!(apply(&mut unsupported, 1, Action::Switch(change)).is_err());
        assert_eq!(unsupported.bytes(), before);
        let mut ambiguous = s.clone();
        let other_slide = 2648297842;
        let part = super::super::tests::stock_choices(weapon).into_iter()
            .find(|part| part.item == other_slide).unwrap();
        apply(&mut ambiguous, 1, Action::Spare(super::super::tests::stock_request(weapon, part))).unwrap();
        let owned = loadouts(&ambiguous, 1);
        let w = owned.iter().find(|w| w.guid == first).unwrap();
        let idx = w
            .components
            .iter()
            .find(|r| r.id == other_slide)
            .unwrap()
            .index;
        ambiguous
            .patch_section(
                INV,
                &[(
                    &format!("{PLAYERS}/1/{}/{FLAG}/{idx}", LISTS[0]),
                    json!(true),
                )],
            )
            .unwrap();
        let before = ambiguous.bytes();
        assert!(apply(&mut ambiguous, 1, Action::Switch(change)).is_err());
        assert_eq!(ambiguous.bytes(), before);
    }
    #[test]
    fn finish_switch_requires_shared_eligibility_and_leaves_both_kit_trees_intact() {
        let (mut s, _, second, finish, model) = super::super::tests::two_copies();
        let sec = 0x6296c122;
        let all = loadouts(&s, 1);
        let weapon = all
            .iter()
            .find(|w| w.guid == second && w.id == model)
            .unwrap();
        let variant = weapon.components.iter().find(|c| c.guid == finish).unwrap();
        let base = weapon.base(3027404581).unwrap();
        assert!(candidate(weapon, base, &BTreeMap::new()).is_none());
        let state = json!({"$0x7a47cb05":{"$0x6296c122":{IDS:{"$content":"int_array","$data":[variant.id]},STATES:{"$content":"char_array","$data":[15]}}}});
        s.replace_section(sec, serde_json::to_vec(&state).unwrap())
            .unwrap();
        let (_, change) = candidate(weapon, base, &locker_states(&s).unwrap()).unwrap();
        check_switch(&s, 1, change);
    }


}

#[test]
fn packed_switch_contexts_preserve_every_slot_and_kit() {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let mut totals = (0, 0, 0, 0);
    for (&model, rule) in slots() {
        digest.update(model.to_be_bytes());
        digest.update(rule.slot.to_be_bytes());
        digest.update((rule.kits.len() as u32).to_be_bytes());
        totals.0 += rule.kits.len();
        for &kit in &rule.kits {
            digest.update(kit.to_be_bytes());
        }
        digest.update((rule.base.len() as u32).to_be_bytes());
        totals.1 += rule.base.len();
        for (&kit, pairs) in &rule.base {
            assert!(rule.kits.contains(&kit), "switch parts are scoped to a recorded root kit");
            digest.update(kit.to_be_bytes());
            digest.update((pairs.len() as u32).to_be_bytes());
            totals.2 += pairs.len();
            totals.3 += pairs.len() - pairs.iter().map(|entry| entry.0)
                .collect::<BTreeSet<_>>().len();
            for &(item, slot) in pairs {
                digest.update(item.to_be_bytes());
                digest.update(slot.to_be_bytes());
            }
        }
    }
    assert_eq!(slots().len(), 60);
    assert_eq!(totals, (187, 55, 1479, 0));
    assert_eq!(format!("{:x}", digest.finalize()),
        "92c86d9c424fa7260bb13e3ea7bfcced3547067dbdd94a2434e5f0654964a031");
}
