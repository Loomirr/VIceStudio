const MATRIX_OWNER: usize = 1;
const MATRIX_LOCKER: u32 = 0x6296c122;

struct SwitchFixture {
    save: Save,
    inventory: Value,
    inventory_path: String,
    weapon_template: Vec<(String, Value)>,
    first_guid: u64,
    locker: BTreeMap<u32, LockerState>,
}

impl SwitchFixture {
    fn new() -> Self {
        let (mut save, template_guid, _, _, _) = super::super::tests::two_copies();
        let variants: BTreeSet<_> = slots()
            .values()
            .flat_map(|rule| rule.kits.iter().copied())
            .filter(|id| labels().items.get(id).is_some_and(|(kind, _)| kind == "variant"))
            .collect();
        let states = vec![15; variants.len()];
        let locker_section = json!({
            "$0x7a47cb05": {
                "$0x6296c122": {
                    IDS: {"$content": "int_array", "$data": variants},
                    STATES: {"$content": "char_array", "$data": states}
                }
            }
        });
        save.replace_section(MATRIX_LOCKER, serde_json::to_vec(&locker_section).unwrap())
            .unwrap();
        let locker = locker_states(&save).unwrap();

        let data = save.section_json(INV).unwrap();
        let armory = Armory::read(&data, MATRIX_OWNER).unwrap();
        let inventory_path = format!("{PLAYERS}/{}", armory.player);
        let inventory = data.pointer(&inventory_path).unwrap().clone();
        let template_index = rows(&inventory, 2)
            .unwrap()
            .iter()
            .find(|row| row.guid == template_guid)
            .unwrap()
            .index;
        let columns = &inventory[LISTS[2]];
        let mut column_values = columns.clone();
        let weapon_template = columns
            .as_object()
            .unwrap()
            .keys()
            .map(|field| {
                (field.clone(), array_mut(&mut column_values, field).unwrap()[template_index].clone())
            })
            .collect();
        let (first_guid, _) = armory.next_guid(&data).unwrap();
        Self { save, inventory, inventory_path, weapon_template, first_guid, locker }
    }

    fn context(
        &self,
        model: u32,
        root_slot: u32,
        child_kit: Option<u32>,
        slot: u32,
        choices: &[u32],
    ) -> (Save, Vec<(u64, String)>) {
        let mut inventory = self.inventory.clone();
        let block = u64::try_from(choices.len()).unwrap() + 2;
        let second_guid = self.first_guid.checked_add(block).unwrap();
        let last_guid = second_guid.checked_add(block - 1).unwrap();
        assert_eq!(self.first_guid >> 32, last_guid >> 32);
        let mut targets = Vec::with_capacity(choices.len());
        let flag_path = format!("{}/{}/{FLAG}", self.inventory_path, LISTS[0]);
        // The fixture uses a plain equipped column, as expected by check_switch.
        assert!(inventory[LISTS[0]][FLAG].is_array());
        for weapon in [self.first_guid, second_guid] {
            let fields: Vec<_> = self.weapon_template.iter().map(|(field, original)| {
                let value = match field.as_str() {
                    GUID => json!(weapon as i64),
                    ITEM => json!(model),
                    _ => original.clone(),
                };
                (field.as_str(), value)
            }).collect();
            push_row(&mut inventory, 2, &fields).unwrap();
            let parent = if let Some(kit) = child_kit {
                let root = weapon + 1;
                add_child(&mut inventory, root, weapon, kit, root_slot, 1, true).unwrap();
                root
            } else {
                weapon
            };
            for (index, &item) in choices.iter().enumerate() {
                let position = column(&inventory[LISTS[0]], FLAG).unwrap().len();
                let guid = parent + 1 + u64::try_from(index).unwrap();
                let fitted = weapon == second_guid && index == 0;
                add_child(&mut inventory, guid, parent, item, slot, 1, fitted).unwrap();
                if weapon == self.first_guid {
                    targets.push((guid, format!("{flag_path}/{position}")));
                }
            }
        }
        let mut save = self.save.clone();
        save.patch_section(INV, &[(&self.inventory_path, inventory)]).unwrap();
        (save, targets)
    }

    fn check_context(
        &self,
        model: u32,
        root_slot: u32,
        child_kit: Option<u32>,
        slot: u32,
        choices: &[u32],
    ) -> (usize, usize) {
        let (fixture, targets) = self.context(model, root_slot, child_kit, slot, choices);
        let mut planned = 0;
        let mut roundtrips = 0;
        for (old_index, (old_guid, old_path)) in targets.iter().enumerate() {
            let mut selected = fixture.clone();
            selected.patch_section(INV, &[(old_path.as_str(), json!(true))]).unwrap();
            let weapons = loadouts(&selected, MATRIX_OWNER);
            let weapon = weapons.iter().find(|weapon| weapon.guid == self.first_guid).unwrap();
            for (new_index, (new_guid, _)) in targets.iter().enumerate() {
                let target = weapon.components.iter().find(|row| row.guid == *new_guid).unwrap();
                let transition = candidate(weapon, target, &self.locker);
                if old_index == new_index {
                    assert!(transition.is_none(), "Already-selected item must not plan a switch");
                    continue;
                }
                let (old, change) = transition.unwrap_or_else(|| panic!(
                    "Switch rejected: model {model:08X}, kit {child_kit:?}, slot {slot:08X}, +                     {:08X} to {:08X}", choices[old_index], choices[new_index]
                ));
                assert_eq!(old.guid, *old_guid);
                assert_eq!(change.new_guid, *new_guid);
                assert_eq!(change.model, model);
                assert_eq!(change.slot, slot);
                planned += 1;
                if old_index < new_index {
                    // check_switch applies, reloads, checks all non-target data,
                    // rejects the stale request, then reverses byte for byte.
                    check_switch(&selected, MATRIX_OWNER, change);
                    roundtrips += 1;
                }
            }
        }
        (planned, roundtrips)
    }
}

#[test]
fn all_eligible_child_switches_plan_and_roundtrip() {
    let fixture = SwitchFixture::new();
    let mut totals = (0, 0);
    for (&model, rule) in slots() {
        for (&kit, pairs) in &rule.base {
            let mut by_slot = BTreeMap::<u32, Vec<u32>>::new();
            for &(item, slot) in pairs {
                if !materials::is_surface_slot(slot) {
                    by_slot.entry(slot).or_default().push(item);
                }
            }
            for (slot, choices) in by_slot.into_iter().filter(|(_, choices)| choices.len() > 1) {
                let (planned, roundtrips) = fixture.check_context(model, rule.slot, Some(kit), slot, &choices);
                totals.0 += planned;
                totals.1 += roundtrips;
            }
        }
    }
    assert_eq!(totals, (7902, 3951));
}

#[test]
fn all_eligible_root_switches_plan_and_roundtrip_with_locker_eligibility() {
    let fixture = SwitchFixture::new();
    let mut totals = (0, 0);
    for (&model, rule) in slots() {
        if materials::is_surface_slot(rule.slot) {
            continue;
        }
        let choices: Vec<_> = rule.kits.iter().copied().filter(|item| {
            labels().items.get(item).is_some_and(|(kind, _)| {
                kind == "base" || (kind == "variant" && fixture.locker[item].value & 15 == 15)
            })
        }).collect();
        if choices.len() > 1 {
            let (planned, roundtrips) = fixture.check_context(model, rule.slot, None, rule.slot, &choices);
            totals.0 += planned;
            totals.1 += roundtrips;
        }
    }
    assert_eq!(totals, (604, 302));
}
