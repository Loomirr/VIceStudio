use super::*;
use crate::session::{Draft, Source};

#[derive(Deserialize)]
struct Control {
    model: u32,
    configuration: u32,
    spec: u32,
    title: String,
    parts: Vec<u32>,
    children: Vec<(u32, u32)>,
    offsets: Vec<usize>,
    equipped: Vec<usize>,
    review_count: usize,
}

#[test]
fn manual_authoring_range_operations_and_local_settings() {
    let model = &natives().models[0];
    let mut draft = BuildDraft::from_native(model, &model.configurations[0]);
    let original = draft.parts.clone();
    assert!(draft.replace_range(0..1, &[original[1]]).is_err());
    assert_eq!(draft.parts, original);
    assert!(draft.move_range(0..2, 1).is_err());
    draft.move_range(0..2, original.len()).unwrap();
    assert_eq!(&draft.parts[draft.parts.len() - 2..], &original[..2]);
    draft.replace_range(0..2, &[]).unwrap();
    draft.replace_range(0..0, &original[2..4]).unwrap();
    assert_eq!(&draft.parts[..2], &original[2..4]);
    assert!(draft.inspect().is_ok());

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("vice-manual-specials.json");
    assert!(DraftLibrary::read(&file).unwrap().drafts.is_empty());
    DraftLibrary::store_new(&file, &draft).unwrap();
    assert_eq!(
        DraftLibrary::read(&file).unwrap().drafts[&draft.title],
        draft
    );
    assert!(DraftLibrary::store_new(&file, &draft).is_err());
    let mut stale = draft;
    stale.source_digest.push('0');
    assert!(stale.inspect().is_err());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn actual_rust_manual_drafts_match_every_special_writer_effect() {
    let rows: Vec<Control> =
        serde_json::from_str(&super::super::private_comparison_fixture("special237-rust-controls.json")).unwrap();
    let practice = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let occupied = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
    let space = choices(&practice, &Inventory::parse(&practice).unwrap())
        .unwrap()
        .spaces[0];
    let mut results = Vec::new();

    for evidence in rows {
        let model = model(evidence.model).unwrap();
        let configuration = model
            .configurations
            .iter()
            .find(|row| (row.spec, row.config) == (evidence.spec, evidence.configuration))
            .unwrap();
        let mut draft = BuildDraft::from_native(model, configuration);
        draft.title = evidence.title;
        draft
            .replace_range(0..draft.parts.len(), &evidence.parts)
            .unwrap();
        draft.equipment = evidence
            .children
            .into_iter()
            .enumerate()
            .map(|(index, (item, _))| Attachment {
                offset: evidence.offsets[index],
                item,
                equipped: evidence.equipped.contains(&index),
            })
            .collect();
        let verified = draft.inspect().unwrap();
        assert_eq!(verified.review.len(), evidence.review_count);
        let selected = legacy_specials()
            .iter()
            .position(|row| row.title == draft.title)
            .unwrap();
        let legacy = Build::LegacySpecial(selected);
        let mut expected_add = practice.clone();
        let expected_id = create_build(&mut expected_add, space, legacy, "MAN 001").unwrap();
        let mut added = practice.clone();
        let resulting_id =
            create_with_recipe(&mut added, space, verified.model, "MAN 001", || {
                Ok(Cow::Borrowed(&verified.recipe))
            })
            .unwrap();
        assert_eq!(expected_id, resulting_id);
        assert!(expected_add.bytes() == added.bytes());
        assert!(
            garage(&Save::load(&added.bytes()).unwrap())
                .unwrap()
                .1
                .iter()
                .any(|car| car.guid == resulting_id)
        );

        let mut expected_replacement = occupied.clone();
        let expected_id = reference_replace(&mut expected_replacement, legacy);
        let fixture = Source::sample("Manual Special practice", &occupied.bytes()).unwrap();
        let mut session = Draft::load(&fixture, 0).unwrap();
        let before = session.save.bytes();
        let (inventory, parked) = garage(&session.save).unwrap();
        let (destination, target) = parked
            .iter()
            .find_map(|car| {
                replacement::target(&session.save, &inventory, car)
                    .ok()
                    .filter(|target| target.cargo.is_none())
                    .map(|target| (car, target))
            })
            .unwrap();
        let revision = session.save.revision();
        let replacement = replacement::replace_with_manual(
            &mut session.save,
            Some(target.space),
            revision,
            destination,
            &verified,
            "VIC 610",
            true,
        )
        .unwrap();
        assert_eq!(expected_id, replacement);
        assert!(expected_replacement.bytes() == session.save.bytes());
        garage(&Save::load(&session.save.bytes()).unwrap()).unwrap();
        session.changed();
        session.undo().unwrap();
        assert_eq!(session.save.bytes(), before);
        results.push(json!({"title": draft.title, "add": true, "replace": true, "reopened": true, "undo": true}));
    }
    assert_eq!(results.len(), 4);
    if let Ok(path) = std::env::var("SPECIAL237_RUST_OUTPUT") {
        std::fs::write(path, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
    }
}

fn reference_replace(save: &mut Save, legacy: Build) -> u64 {
    let (inventory, parked) = garage(save).unwrap();
    let (destination, slot) = parked.iter().find_map(|car| {
        replacement::target(save, &inventory, car).ok()
            .filter(|target| target.cargo.is_none())
            .map(|target| (car, target))
    }).unwrap();
    let recipe = ReviewedBuild { model: legacy.model(), recipe: legacy.recipe().clone(), review: Vec::new() };
    replacement::replace_with_manual(save, Some(slot.space), save.revision(), destination, &recipe, "VIC 610", true).unwrap()
}
