use super::*;
use crate::draft_composer::{Draft, Group};

fn selection() -> Draft {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let model = game_hash("coquette4");
    let row = menu.models.iter().find(|row| row.model == model).unwrap();
    let configuration = row.configurations.iter().position(|&(_, config)| config == 0xa5088879).unwrap();
    let (spec, config) = row.configurations[configuration];
    let source = &backing.configurations[&(model, spec, config)];
    Draft { menu_revision: backing.menu_revision, model, configuration: configuration as u32,
        source_fingerprint: source.fingerprint, remove: vec![], moves: vec![], insert: vec![],
        review_parts: vec![], children: vec![], review_children: vec![], title: Some("Document test".into()),
        item: None, preset: None, group: Group::PoliceAndEmergency }
}

#[test]
fn document_identity_rejects_a_cross_document_commit_even_at_equal_revision() {
    let original = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let mut other = original.clone();
    assert_eq!(original.revision(), other.revision());
    let draft = draft_bridge::PreparedDraft::from_document_choice(&original, 41, &selection()).unwrap();
    let inventory = Inventory::parse(&other).unwrap();
    let space = choices(&other, &inventory).unwrap().spaces[0];
    let before = other.bytes();
    assert!(create_bound_draft(&mut other, space, 42, &draft, "DOC 225").unwrap_err().contains("different open document"));
    assert!(other.bytes() == before);
    assert!(create_bound_draft(&mut other, space, 41, &draft, "DOC 225").is_ok());

    let original = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
    let mut other = original.clone();
    let (_, cars) = garage(&other).unwrap();
    let car = &cars[0];
    let space = replacement::bridge_test_space(&other, car);
    let revision = other.revision();
    let draft = draft_bridge::PreparedDraft::from_document_choice(&original, 41, &selection()).unwrap();
    let before = other.bytes();
    assert!(replacement::replace_bound_draft(&mut other, Some(space), revision, car, 42, &draft, "DOC 225", false)
        .unwrap_err().contains("different open document"));
    assert!(other.bytes() == before);
    assert!(replacement::replace_bound_draft(&mut other, Some(space), revision, car, 41, &draft, "DOC 225", false).is_ok());
}

#[test]
fn native_menu_and_both_existing_garage_panels_render_headlessly() {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (inventory, cars) = garage(&save).unwrap();
    let open = choices(&save, &inventory).unwrap().spaces[0];
    let original = save.bytes();
    let context = egui::Context::default();
    let _ = context.run(egui::RawInput::default(), |context| {
        egui::CentralPanel::default().show(context, |ui| {
            let mut picker = draft_picker::Picker::default();
            picker.show(ui, &save, 17, draft_picker::Destination::Add(open));
            assert!(Panel::default().show(ui, &mut save, &cars, Some(17)).is_none());
            assert!(replacement::ReplacePanel::default().show_bound(ui, &mut save, &cars[0], Some(17)).is_none());
        });
    });
    assert!(save.bytes() == original);
}

#[test]
fn binding_first_document_keeps_the_chosen_view_and_switching_documents_resets_it() {
    let mut panel = crate::garage::GaragePanel::default();
    panel.mode = crate::garage::Mode::Parts;
    panel.bind_document(17);
    assert!(matches!(panel.mode, crate::garage::Mode::Parts));
    panel.bind_document(18);
    assert!(!matches!(panel.mode, crate::garage::Mode::Parts));
}
