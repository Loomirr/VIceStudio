use super::*;
use crate::session::{Draft, Source};

struct FitUi {
    ctx: egui::Context,
    time: f64,
}

impl FitUi {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);
        Self { ctx, time: 0. }
    }

    fn frame(&mut self, panel: &mut Panel, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        self.time += 0.2;
        let output = self.ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1300., 1800.),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(panel.show_builder(ui, ""));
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
    }

    fn click(&mut self, panel: &mut Panel, wanted: impl Fn(&str) -> bool) {
        let labels = self.frame(panel, vec![]);
        let hits: Vec<_> = labels.iter().filter(|(text, _)| wanted(text)).collect();
        assert_eq!(hits.len(), 1, "expected one matching widget in {labels:?}");
        let pos = hits[0].1;
        self.frame(panel, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(
                panel,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }

    fn button(&mut self, panel: &mut Panel, label: &str) {
        self.click(panel, |text| text == label);
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn blank_settings_ui_fits_both_historical_tempestas_with_explicit_offsets() {
    for title in ["Police Tempesta", "Valiant Tempesta"] {
        let index = legacy_specials()
            .iter()
            .position(|row| row.title == title)
            .unwrap();
        let legacy = Build::LegacySpecial(index);
        let expected = legacy.recipe();
        let model = model(legacy.model()).unwrap();
        let starter = model
            .configurations
            .iter()
            .find(|row| row.config == 0x1F500350)
            .unwrap();

        // This is the native in-memory handoff. No settings or donor is loaded.
        let mut panel = Panel::default();
        panel.select(BuildDraft::from_native(model, starter));
        let mut ui = FitUi::new();
        let initial = panel.draft.as_ref().unwrap();
        assert_eq!(initial.equipment.len(), 5);
        assert!(panel.drafts.is_none());

        if initial.parts != expected.parts {
            ui.click(&mut panel, |label| label.starts_with("Ordered parts ·"));
            ui.button(&mut panel, "Select all");
            // The historical fixture is user input to this control, not a UI default.
            panel.bulk_parts = expected
                .parts
                .iter()
                .map(|part| format!("{part:08X}"))
                .collect::<Vec<_>>()
                .join(" ");
            ui.button(&mut panel, "Replace range");
        }
        ui.click(&mut panel, |label| label.starts_with("Fitted equipment ·"));
        ui.button(&mut panel, "Clear fitted equipment");
        assert!(panel.draft.as_ref().unwrap().equipment.is_empty());
        assert_eq!(panel.fitted.offset, 1);

        panel.fitted.query = "37055C7C".into();
        let scoped = ui.frame(&mut panel, vec![]);
        assert!(
            !scoped
                .iter()
                .any(|(label, _)| label.starts_with("Fit ") && label.contains("37055C7C"))
        );
        ui.button(&mut panel, "Show experimental equipment");

        for (position, &(item, _)) in expected.children.iter().enumerate() {
            let offset = expected.child_offset(position) as usize;
            if panel.fitted.offset != offset {
                assert_eq!(panel.fitted.offset + 1, offset);
                ui.button(&mut panel, "Skip offset");
            }
            assert_eq!(panel.fitted.offset, offset);
            let id = format!("{item:08X}");
            panel.fitted.query.clone_from(&id);
            ui.click(&mut panel, |label| {
                label.starts_with("Fit ") && label.contains(&id)
            });
            let fitted = panel.draft.as_ref().unwrap().equipment.last().unwrap();
            assert_eq!(
                (fitted.offset, fitted.item, fitted.equipped),
                (offset, item, false)
            );
        }
        assert_eq!(panel.draft.as_ref().unwrap().equipment.len(), 26);
        ui.button(&mut panel, "Review custom build");
        assert!(panel.approved().is_none());
        ui.button(
            &mut panel,
            "I confirm the experimental selections in this draft",
        );
        let reviewed = panel.approved().unwrap();
        assert_eq!(
            reviewed.review.len(),
            if title == "Police Tempesta" { 29 } else { 24 }
        );
        assert_eq!(reviewed.recipe.parts, expected.parts);
        assert_eq!(reviewed.recipe.children, expected.children);
        assert_eq!(reviewed.recipe.offsets, expected.offsets);
        assert_eq!(reviewed.recipe.equipped, expected.equipped);
        assert!(panel.drafts.is_none());

        let practice = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        let space = choices(&practice, &Inventory::parse(&practice).unwrap())
            .unwrap()
            .spaces[0];
        let mut original = practice.clone();
        let mut added = practice;
        create_build(&mut original, space, legacy, "FIT 254").unwrap();
        create_with_recipe(&mut added, space, reviewed.model, "FIT 254", || {
            Ok(Cow::Borrowed(&reviewed.recipe))
        })
        .unwrap();
        assert_eq!(added.bytes(), original.bytes());

        let fixture = Source::sample(
            "Fitted practice",
            include_bytes!("../fixtures/garage-full.jsav"),
        )
        .unwrap();
        let mut session = Draft::load(&fixture, 0).unwrap();
        let before = session.save.bytes();
        let (inventory, cars) = garage(&session.save).unwrap();
        let (target_car, target) = cars
            .iter()
            .find_map(|car| {
                replacement::target(&session.save, &inventory, car)
                    .ok()
                    .filter(|target| target.cargo.is_none())
                    .map(|target| (car, target))
            })
            .unwrap();
        let mut original = session.save.clone();
        let original_revision = original.revision();
        let legacy_review = archived_recipe(legacy);
        replacement::replace_with_manual(
            &mut original,
            Some(target.space),
            original_revision,
            target_car,
            &legacy_review,
            "FIT 254",
            true,
        )
        .unwrap();
        let revision = session.save.revision();
        replacement::replace_with_manual(
            &mut session.save,
            Some(target.space),
            revision,
            target_car,
            reviewed,
            "FIT 254",
            true,
        )
        .unwrap();
        assert_eq!(session.save.bytes(), original.bytes());
        garage(&Save::load(&session.save.bytes()).unwrap()).unwrap();
        session.changed();
        session.undo().unwrap();
        assert_eq!(session.save.bytes(), before);
    }
}
