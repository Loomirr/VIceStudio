//! Story-mode tracker items and the packed words on parked vehicles.
use super::*;

const ADVANCED: u32 = 0xbcd8a25f;
const INTEGRATED: u32 = 0x3a402c7e;
const AIRCRAFT: u32 = 0x499debec;
const MILITARY: u32 = 0x6cfddd3e;
const ADVANCED_ITEM: u32 = 0x2650b00f;
const INTEGRATED_ITEM: u32 = 0x24532939;

pub(super) fn word_label(word: u32) -> Option<&'static str> {
    match word {
        ADVANCED => Some("Advanced tracker"),
        INTEGRATED => Some("Integrated tracker"),
        AIRCRAFT => Some("Aircraft tracker"),
        MILITARY => Some("Military tracker"),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tracker {
    Absent,
    Removable {
        name: &'static str,
        row: Option<u64>,
    },
    Unsupported,
}

fn mount_name(model: &str) -> u32 {
    game_hash(&format!("slotid_vmod_{model}_base_tracker"))
}

pub(super) fn inspect(inv: &Inventory, model: &str, owner: u64, record: &Record) -> Tracker {
    let mount = mount_name(model);
    let mut rows = inv.rows.values().filter(|row| {
        row.parent == owner
            && (row.slot == mount || matches!(row.item, ADVANCED_ITEM | INTEGRATED_ITEM))
    });
    let first = rows.next();
    if rows.next().is_some()
        || first.is_some_and(|row| {
            row.slot != mount
                || row.list != 0
                || inv.parent_ids.contains(&row.guid)
                || !matches!(row.item, ADVANCED_ITEM | INTEGRATED_ITEM)
        })
    {
        return Tracker::Unsupported;
    }
    let parts = record.words();
    if parts.iter().any(|id| matches!(*id, AIRCRAFT | MILITARY))
        && !matches!(model, "lazer" | "rhino" | "riot" | "buzzard")
    {
        return Tracker::Unsupported;
    }
    let name = first
        .and_then(|row| {
            word_label(match row.item {
                ADVANCED_ITEM => ADVANCED,
                _ => INTEGRATED,
            })
        })
        .or_else(|| parts.into_iter().find_map(word_label));
    name.map_or(Tracker::Absent, |name| Tracker::Removable {
        name,
        row: first.map(|row| row.guid),
    })
}

pub(super) fn remove(staged: &mut Save, inv: &Inventory, car: &mut Car) -> Result<bool, String> {
    let row = match car.tracker {
        Tracker::Absent => return Ok(false),
        Tracker::Unsupported => {
            return Err("This tracker has an unsupported inventory or vehicle layout.".into());
        }
        Tracker::Removable { row, .. } => row,
    };
    if let Some(guid) = row {
        body::remove_part(staged, inv, inv.rows.get(&guid).ok_or(LAYOUT)?)?;
    }
    let mut words = car.record.words();
    words.retain(|&word| word_label(word).is_none());
    car.record.set_words(&words)?;
    Ok(true)
}

pub(super) fn same_inventory(before: &Inventory, after: &Inventory, tracker: Tracker) -> bool {
    let Tracker::Removable { row, .. } = tracker else {
        return false;
    };
    after.rows.len() + usize::from(row.is_some()) == before.rows.len()
        && row.is_none_or(|guid| !after.rows.contains_key(&guid))
        && before
            .rows
            .values()
            .filter(|item| Some(item.guid) != row)
            .all(|item| {
                after.rows.get(&item.guid).is_some_and(|other| {
                    (item.parent, item.item, item.slot, item.list)
                        == (other.parent, other.item, other.slot, other.list)
                })
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        package::Package,
        session::{Draft, Source},
    };

    #[test]
    fn tracker_identifiers_match_the_game_names() {
        for (name, id) in [
            ("advanced_tracker", ADVANCED),
            ("integrated_tracker", INTEGRATED),
            ("aircraft_tracker", AIRCRAFT),
            ("military_tracker", MILITARY),
            ("vehiclemod_advanced_tracker", ADVANCED_ITEM),
            ("vehiclemod_integrated_tracker", INTEGRATED_ITEM),
        ] {
            assert_eq!(game_hash(name), id);
        }
    }

    fn exercise(input: &[u8]) {
        let mut save = Save::load(input).unwrap();
        let original_inventory = save.section_json(INV).unwrap();
        let (inv, baseline) = garage(&save).unwrap();
        let original = baseline
            .iter()
            .find(|car| car.tracker == Tracker::Absent)
            .unwrap();
        let mut record = original.record.clone();
        record.install(ADVANCED).unwrap();
        record.write(&mut save).unwrap();
        inv.add_part(
            &mut save,
            original.guid,
            mount_name(original.name),
            ADVANCED_ITEM,
        )
        .unwrap();

        let (_, cars) = garage(&save).unwrap();
        let car = cars.iter().find(|car| car.guid == original.guid).unwrap();
        let Tracker::Removable {
            row: Some(tracker), ..
        } = car.tracker
        else {
            panic!("expected a tracker with both representations");
        };
        let mut unsupported = save.clone();
        Inventory::parse(&unsupported)
            .unwrap()
            .add_part(&mut unsupported, tracker, 0x42424242, 0x34343434)
            .unwrap();
        let (_, cars) = garage(&unsupported).unwrap();
        let blocked = cars.iter().find(|car| car.guid == original.guid).unwrap();
        let untouched = unsupported.bytes();
        assert_eq!(blocked.tracker, Tracker::Unsupported);
        assert!(apply(&mut unsupported, blocked, Change::RemoveTracker).is_err());
        assert!(unsupported.bytes() == untouched);

        let source = Source::sample("tracker-baseline", &save.bytes()).unwrap();
        let mut draft = Draft::load(&source, 0).unwrap();
        assert!(apply(&mut draft.save, car, Change::RemoveTracker).unwrap());
        draft.changed();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tracker-removed.jsav");
        draft.export(&source, path.clone()).unwrap();
        let payload = Package::open(&path).unwrap().read_slot(0).unwrap();
        let mut reopened = Save::load(&payload).unwrap();
        assert!(reopened.section_json(INV).unwrap() == original_inventory);
        let (_, cars) = garage(&reopened).unwrap();
        let edited = cars.iter().find(|car| car.guid == original.guid).unwrap();
        assert!(baseline.iter().all(|before| {
            cars.iter()
                .any(|after| after.guid == before.guid && after.record.raw == before.record.raw)
        }));
        assert_eq!(edited.tracker, Tracker::Absent);
        assert!(!apply(&mut reopened, edited, Change::RemoveTracker).unwrap());
        draft.undo().unwrap();
        assert!(draft.save.bytes() == save.bytes());
    }

    #[test]
    fn removes_both_tracker_representations_and_preserves_the_garage() {
        exercise(include_bytes!("../fixtures/garage-story.jsav"));
    }

    #[test]
    fn removes_a_tracker_when_only_one_representation_is_saved() {
        let baseline = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let (inventory, cars) = garage(&baseline).unwrap();
        for has_item in [true, false] {
            let original = &cars[0];
            let mut save = baseline.clone();
            if has_item {
                inventory
                    .add_part(
                        &mut save,
                        original.guid,
                        mount_name(original.name),
                        INTEGRATED_ITEM,
                    )
                    .unwrap();
            } else {
                let mut record = original.record.clone();
                record.install(INTEGRATED).unwrap();
                record.write(&mut save).unwrap();
            }
            let selected = garage(&save).unwrap().1.remove(0);
            let untouched = if has_item { VEH } else { INV };
            let unchanged = save.section_bytes(untouched).unwrap().to_vec();
            assert!(apply(&mut save, &selected, Change::RemoveTracker).unwrap());
            assert_eq!(save.section_bytes(untouched).unwrap(), unchanged);
            assert_eq!(garage(&save).unwrap().1[0].tracker, Tracker::Absent);
        }
    }


}
