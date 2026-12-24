use super::*;
use crate::session::{Draft, Source};

#[test]
fn native_emergency_search_roof_filter_and_draft_controls() {
    assert_eq!(filtered("", Roof::Any).len(), 11);
    assert_eq!(filtered("", Roof::Fitted).len(), 9);
    assert_eq!(filtered("", Roof::Omitted).len(), 2);
    assert_eq!(filtered("Police '19 Buffalo", Roof::Fitted).len(), 2);
    assert_eq!(filtered("LOWLINE", Roof::Any).len(), 6);
    assert_eq!(filtered("police tempesta", Roof::Any).len(), 2);
    assert_eq!(filtered("Valiant Tempesta", Roof::Any).len(), 1);
    assert_eq!(filtered("691E2C3B", Roof::Any).len(), 1);
    let index = filtered("845C4327", Roof::Fitted)[0];
    let invalid = Selection {
        index,
        livery: Some(0x4AE8BDA5),
    };
    assert!(invalid.draft().is_err());
    let mut picker = Picker {
        selection: Some(Selection {
            index,
            livery: Some(0x05945925),
        }),
        confirm: true,
        ..Default::default()
    };
    let mut collected = Vec::new();
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let (_, draft, review) = picker.prepare(ui, "Buffalo").unwrap();
            assert!(review.review.is_empty());
            assert!(draft.parts.contains(&0x05945925));
            assert!(draft.parts.contains(&0xB7EC0DD7));
            let mut local = Panel::default();
            local.select(draft);
            assert!(picker.prepare(ui, "Lowline").is_none());
            collected.push(local);
        });
    });
    assert_eq!(collected.len(), 1);
    assert!(picker.selection.is_none());
    assert!(!picker.confirm);
}

#[test]
fn all_native_emergency_choices_keep_existing_add_replace_guards() {
    let practice = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let occupied = include_bytes!("../fixtures/garage-full.jsav");
    let space = choices(&practice, &Inventory::parse(&practice).unwrap())
        .unwrap()
        .spaces[0];
    let mut explicit = 0;
    for (index, row) in catalog().iter().enumerate() {
        let native = Selection {
            index,
            livery: None,
        }
        .draft()
        .unwrap();
        assert!(native.inspect().unwrap().review.is_empty());
        for option in &row.liveries {
            let selected = Selection {
                index,
                livery: Some(option.word),
            }
            .draft()
            .unwrap();
            let original = row.factory_livery.as_ref().unwrap().word;
            assert!(
                native
                    .parts
                    .iter()
                    .zip(selected.parts.iter())
                    .all(|(&before, &after)| {
                        before == after || (before == original && after == option.word)
                    })
            );
            assert_eq!(native.equipment, selected.equipment);
            assert!(selected.inspect().unwrap().review.is_empty());
            explicit += 1;
        }
        // Exercise real writers for the default and every non-duplicate livery.
        let alternatives = row
            .liveries
            .iter()
            .filter(|option| {
                !row.factory_livery
                    .as_ref()
                    .is_some_and(|factory| factory.word == option.word)
            })
            .map(|option| Some(option.word));
        for livery in std::iter::once(None).chain(alternatives) {
            let reviewed = Selection { index, livery }
                .draft()
                .unwrap()
                .inspect()
                .unwrap();
            let expected = reviewed
                .recipe
                .parts
                .iter()
                .copied()
                .filter(|&part| !is_fixed_plate_id(part))
                .collect::<Vec<_>>();
            let mut save = practice.clone();
            let source = draft_bridge::WriterChoice::Manual(&reviewed);
            source.authorize(&save).unwrap();
            let guid = create_with_recipe(&mut save, space, source.model(), "EMR 052", || {
                source.materialize()
            })
            .unwrap();
            let (_, cars) = garage(&Save::load(&save.bytes()).unwrap()).unwrap();
            assert!(cars.iter().any(|car| car.guid == guid
                && car.model == reviewed.model
                && car.record.words() == expected));

            let fixture = Source::sample("Native emergency replacement", occupied).unwrap();
            let mut session = Draft::load(&fixture, 0).unwrap();
            let before = session.save.bytes();
            let (inventory, parked) = garage(&session.save).unwrap();
            let (car, slot) = parked
                .iter()
                .find_map(|car| {
                    replacement::target(&session.save, &inventory, car)
                        .ok()
                        .filter(|target| target.cargo.is_none())
                        .map(|target| (car, target.space))
                })
                .unwrap();
            let revision = session.save.revision();
            assert!(
                replacement::replace_with_manual(
                    &mut session.save,
                    None,
                    revision,
                    car,
                    &reviewed,
                    "EMR 052",
                    true
                )
                .is_err()
            );
            assert_eq!(before, session.save.bytes());
            let guid = replacement::replace_with_manual(
                &mut session.save,
                Some(slot),
                revision,
                car,
                &reviewed,
                "EMR 052",
                true,
            )
            .unwrap();
            let (_, cars) = garage(&Save::load(&session.save.bytes()).unwrap()).unwrap();
            assert!(cars.iter().any(|car| car.guid == guid
                && car.model == reviewed.model
                && car.record.words() == expected));
            session.changed();
            session.undo().unwrap();
            assert_eq!(before, session.save.bytes());
        }
    }
    assert_eq!(explicit, 63);
}

#[test]
fn native_emergency_add_can_browse_before_selecting_a_parking_space() {
    let mut save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (_, cars) = garage(&save).unwrap();
    let mut panel = super::super::super::Panel::default();
    let ctx = egui::Context::default();
    crate::studio_ui::configure(&ctx);
    let mut time = 0.;
    let mut frame = |events| {
        time += 0.2;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 1600.),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(panel.show(ui, &mut save, &cars, Some(1)).is_none());
                });
            },
        );
        let mut labels = Vec::new();
        fn visit(shape: egui::Shape, clip: egui::Rect, labels: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(text) => {
                    let center = text.visual_bounding_rect().center();
                    if clip.contains(center) {
                        labels.push((text.galley.text().to_owned(), center));
                    }
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        visit(shape, clip, labels);
                    }
                }
                _ => {}
            }
        }
        for shape in output.shapes {
            visit(shape.shape, shape.clip_rect, &mut labels);
        }
        labels
    };
    for button in ["Add a vehicle", "Native emergency"] {
        let labels = frame(vec![]);
        let center = labels
            .iter()
            .find(|(label, _)| label == button)
            .unwrap_or_else(|| panic!("Missing {button:?}: {labels:?}"))
            .1;
        frame(vec![egui::Event::PointerMoved(center)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
    let labels = frame(vec![]);
    assert!(panel.tab == draft_picker::BuildTab::Emergency);
    assert!(panel.space.is_none());
    assert!(
        labels
            .iter()
            .any(|(label, _)| label.contains("Choose a native police configuration")),
        "Native Add selector is absent: {labels:?}"
    );
}
