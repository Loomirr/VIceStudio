use super::*;
use crate::draft_composer::{Draft, Group, PartChoice};

#[derive(Deserialize)]
struct Case {
    key: String,
    explicit_selection: Choice,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Insertion {
    Typed(u32),
    Donor((u32, u32)),
}

#[derive(Deserialize)]
struct Choice {
    model: u32,
    configuration: u32,
    source_sha256: String,
    remove: Vec<u32>,
    moves: Vec<(u32, u32)>,
    insert: Vec<(u32, Insertion)>,
    review_parts: Vec<u32>,
    children: Vec<(u32, u32)>,
    review_children: Vec<u32>,
    title: String,
    item: u32,
    preset: u32,
    group: String,
}

impl Choice {
    fn request(self) -> Draft {
        let mut digest = [0; 32];
        for (index, dest) in digest.iter_mut().enumerate() {
            *dest = u8::from_str_radix(&self.source_sha256[index * 2..index * 2 + 2], 16).unwrap();
        }
        Draft { menu_revision: draft_bridge::revision(), model: self.model, configuration: self.configuration,
                source_fingerprint: digest, remove: self.remove, moves: self.moves,
                insert: self.insert.into_iter().map(|(at, part)| (at, match part {
                    Insertion::Typed(ordinal) => PartChoice::Typed(ordinal),
                    Insertion::Donor((configuration, position)) => PartChoice::SameModelConfig { configuration, position },
                })).collect(), review_parts: self.review_parts, children: self.children,
                review_children: self.review_children,
                title: Some(self.title), item: Some(self.item), preset: Some(self.preset), group: match self.group.as_str() {
                    "Stock models" => Group::Stock,
                    "Special vehicles" => Group::Special,
                    "Police and emergency" => Group::PoliceAndEmergency,
                    "Mission and standout builds" => Group::MissionAndStandout,
                    "" => Group::Unassigned,
                    group => panic!("Invalid comparison group {group}"),
                } }
    }
}

fn cases() -> Vec<(Build, Draft)> {
    let raw = std::fs::read(std::env::var_os("BRIDGE_WRITER_CASES").unwrap()).unwrap();
    serde_json::from_slice::<Vec<Case>>(&raw).unwrap().into_iter().map(|case| {
        let (family, index) = case.key.split_once('/').unwrap();
        let before = match family {
            "models" => Build::ExpandedStock(index.parse().unwrap()),
            "specials" => Build::ExpandedSpecial(index.parse().unwrap()),
            _ => panic!("unknown fixture family"),
        };
        (before, case.explicit_selection.request())
    }).collect()
}

fn add_fixture() -> Save {
    Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap()
}

fn replace_fixture() -> Save {
    Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap()
}

fn attached(save: &Save, new_guid: u64, model: u32, recipe: &Recipe) -> usize {
    let (inventory, cars) = garage(save).unwrap();
    let car = cars.iter().find(|car| car.guid == new_guid).unwrap();
    assert_eq!(car.model, model);
    assert_eq!(car.record.words(), recipe.parts);
    let doc = save.section_json(INV).unwrap();
    let top = &doc.pointer(INVENTORIES).unwrap()[0];
    let main = &top[LISTS[0]];
    let files = &top[LISTS[1]];
    let parent = &inventory.rows[&new_guid];
    assert_eq!(array(files, CAR_COLS[16]).unwrap().get(parent.pos).and_then(id), Some(recipe.preset));
    for (index, &(item, mount)) in recipe.children.iter().enumerate() {
        let row = &inventory.rows[&(new_guid + recipe.child_offset(index))];
        assert_eq!((row.parent, row.item, row.slot), (new_guid, item, mount));
        assert_eq!(array(main, QTY).unwrap()[row.pos].as_u64(), Some(1));
        assert_eq!(array(main, FLAG).unwrap()[row.pos].as_bool(), Some(recipe.equipped.contains(&index)));
    }
    assert_eq!(inventory.rows.values().filter(|row| row.parent == new_guid).count(), recipe.children.len());
    recipe.equipped.len()
}

fn compare_cases(cases: &[(Build, Draft)]) -> (usize, usize) {
    let mut tested = 0;
    let mut equipped = 0;
    for (build, request) in cases {
        let build = *build;
        let label = build.label();
        let mut before = add_fixture();
        let mut after = before.clone();
        let (inventory, _) = garage(&before).unwrap();
        let space = choices(&before, &inventory).unwrap().spaces[0];
        let draft = draft_bridge::PreparedDraft::from_choice(&after, request).unwrap_or_else(|e| panic!("{label}: {e}"));
        let previous_guid = legacy_source_add(&mut before, space, build, "BRG 223", None)
            .unwrap_or_else(|e| panic!("add {label}: {e}"));
        let created = create_with_draft(&mut after, space, &draft, "BRG 223")
            .unwrap_or_else(|e| panic!("draft add {label}: {e}"));
        assert_eq!(previous_guid, created, "add GUID {label}");
        assert!(before.bytes() == after.bytes(), "add bytes {label}");
        equipped += attached(&Save::load(&after.bytes()).unwrap(), created, build.model(), build.recipe());

        let mut before = replace_fixture();
        let mut after = before.clone();
        let (_, cars) = garage(&after).unwrap();
        let car = &cars[0];
        let space = replacement::bridge_test_space(&after, car);
        let draft = draft_bridge::PreparedDraft::from_choice(&after, request).unwrap();
        let revision = after.revision();
        let old_guid = replacement::bridge_test_before(&mut before, car, build, "BRG 223")
            .unwrap_or_else(|e| panic!("replace {label}: {e}"));
        let created = replacement::replace_with_draft(&mut after, Some(space), revision, car, &draft, "BRG 223", false)
            .unwrap_or_else(|e| panic!("draft replace {label}: {e}"));
        assert_eq!(old_guid, created, "replace GUID {label}");
        assert!(before.bytes() == after.bytes(), "replace bytes {label}");
        equipped += attached(&Save::load(&after.bytes()).unwrap(), created, build.model(), build.recipe());
        tested += 1;
    }
    (tested, equipped)
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn add_and_replace_match_preview219_before_and_after_for_every_expanded_build() {
    let candidates = cases();
    let workers = std::thread::available_parallelism().map_or(2, usize::from).min(12);
    let (tested, equipped) = std::thread::scope(|scope| {
        let tasks: Vec<_> = candidates.chunks(candidates.len().div_ceil(workers))
            .map(|chunk| scope.spawn(move || compare_cases(chunk))).collect();
        tasks.into_iter().map(|task| task.join().unwrap())
            .fold((0, 0), |(a, b), (c, d)| (a + c, b + d))
    });
    assert_eq!((tested, equipped), (444, 106));
    println!("444 builds, 888 byte-identical writer results, 106 equipped registration readbacks");
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn stale_add_and_unconfirmed_replacement_leave_original_untouched() {
    let (build, request) = cases().remove(0);
    let mut save = add_fixture();
    let draft = draft_bridge::PreparedDraft::from_choice(&save, &request).unwrap();
    let (inventory, _) = garage(&save).unwrap();
    let space = choices(&save, &inventory).unwrap().spaces[0];
    create_build_with_cargo(&mut save, space, build, "BRG 223", None).unwrap();
    let original = save.bytes();
    assert!(create_with_draft(&mut save, space, &draft, "BRG 224").unwrap_err().contains("older draft"));
    assert!(save.bytes() == original);

    let mut save = replace_fixture();
    let (_, cars) = garage(&save).unwrap();
    let car = &cars[0];
    let draft = draft_bridge::PreparedDraft::from_choice(&save, &request).unwrap();
    let revision = save.revision();
    let original = save.bytes();
    assert!(replacement::replace_with_draft(&mut save, None, revision, car, &draft, "BRG 223", false)
            .unwrap_err().contains("Confirm the current garage"));
    assert!(save.bytes() == original);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn composed_replacement_keeps_nested_cargo_and_refuses_an_incompatible_trunk() {
    let trunk_mount = game_hash("slotid_trunk");
    let pairs = cases();
    let (matching_build, matching_request) = pairs.iter().find(|(build, _)| {
        build.recipe().children.iter().any(|&(item, mount)| mount == trunk_mount
            && mounts::trunk(item, mount).is_some())
    }).unwrap();
    let (item, _) = matching_build.recipe().children.iter().copied()
        .find(|&(item, mount)| mount == trunk_mount && mounts::trunk(item, mount).is_some()).unwrap();
    let (_, wrong_request) = pairs.iter().find(|(build, _)| {
        !build.recipe().children.contains(&(item, trunk_mount))
    }).unwrap();
    let mut fixture = replace_fixture();
    let (inventory, cars) = garage(&fixture).unwrap();
    let old_guid = cars.iter().find(|car| !inventory.rows.values().any(|row| row.parent == car.guid && row.slot == trunk_mount))
        .unwrap().guid;
    let trunk = fixture_attachment(&mut fixture, old_guid, trunk_mount, item);
    let root = fixture_attachment(&mut fixture, trunk, game_hash("slotid_trunk_slot_1"), game_hash("bridge_fixture_crate"));
    let descendant = fixture_attachment(&mut fixture, root, game_hash("bridge_fixture_inside"), game_hash("bridge_fixture_cargo"));
    let (_, cars) = garage(&fixture).unwrap();
    let car = cars.iter().find(|car| car.guid == old_guid).unwrap();
    let destination = replacement::bridge_test_space(&fixture, car);
    let revision = fixture.revision();
    let mut before = fixture.clone();
    let mut after = fixture.clone();
    let acceptable = draft_bridge::PreparedDraft::from_choice(&after, matching_request).unwrap();
    let incompatible = draft_bridge::PreparedDraft::from_choice(&after, wrong_request).unwrap();
    assert!(replacement::replace_with_draft(&mut after, Some(destination), revision, car, &incompatible, "BRG 223", false)
            .unwrap_err().contains("matching trunk"));
    assert!(after.bytes() == fixture.bytes());
    let legacy_guid = replacement::bridge_test_before(&mut before, car, *matching_build, "BRG 223").unwrap();
    let draft_guid = replacement::replace_with_draft(&mut after, Some(destination), revision, car, &acceptable, "BRG 223", false).unwrap();
    assert_eq!(legacy_guid, draft_guid);
    assert!(before.bytes() == after.bytes());
    let reopened = Save::load(&after.bytes()).unwrap();
    let after = Inventory::parse(&reopened).unwrap();
    let trunk = after.rows.values().find(|row| row.parent == draft_guid && row.slot == trunk_mount).unwrap();
    assert_eq!((trunk.item, after.rows[&root].parent, after.rows[&descendant].parent), (item, trunk.guid, root));
}

fn fixture_attachment(save: &mut Save, parent: u64, mount: u32, item: u32) -> u64 {
    let inventory = Inventory::parse(save).unwrap();
    let guid = inventory.free_guid().unwrap();
    inventory.add_part(save, parent, mount, item).unwrap();
    guid
}
