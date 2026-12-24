//! Clean-install controls for the rendered Buffalo and Lowline authoring paths.
//! Mount this file as a cfg(test) child of garage_stock.rs after Special254.
//! Archived recipes serve as explicit test input and expected writer output only.
use super::*;
use crate::session::{Draft, Source};

type Draw<'a> = dyn FnMut(&mut egui::Ui, &mut Save) -> Option<u64> + 'a;
type Labels = Vec<(String, egui::Pos2)>;

struct Ui {
    ctx: egui::Context,
    time: f64,
}

impl Ui {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);
        Self { ctx, time: 0. }
    }

    fn frame(
        &mut self,
        save: &mut Save,
        draw: &mut Draw<'_>,
        events: Vec<egui::Event>,
    ) -> (Option<u64>, Labels) {
        self.time += 0.2;
        let mut result = None;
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
                    result = draw(ui, save).or(result);
                });
            },
        );
        let mut labels = Vec::new();
        fn visit(shape: egui::Shape, clip: egui::Rect, labels: &mut Labels) {
            match shape {
                egui::Shape::Text(text) => {
                    let center = text.visual_bounding_rect().center();
                    if clip.contains(center) {
                        labels.push((text.galley.text().to_owned(), center));
                    }
                }
                egui::Shape::Vec(shapes) => {
                    for item in shapes {
                        visit(item, clip, labels);
                    }
                }
                _ => {}
            }
        }
        for shape in output.shapes {
            visit(shape.shape, shape.clip_rect, &mut labels);
        }
        (result, labels)
    }

    fn click(
        &mut self,
        save: &mut Save,
        draw: &mut Draw<'_>,
        filter: impl Fn(&str) -> bool,
    ) -> Option<u64> {
        let (_, labels) = self.frame(save, draw, vec![]);
        let hits: Vec<_> = labels.iter().filter(|(label, _)| filter(label)).collect();
        assert_eq!(hits.len(), 1, "expected one matching widget in {labels:?}");
        self.click_at(save, draw, hits[0].1)
    }

    fn click_at(
        &mut self,
        save: &mut Save,
        draw: &mut Draw<'_>,
        pos: egui::Pos2,
    ) -> Option<u64> {
        self.frame(save, draw, vec![egui::Event::PointerMoved(pos)]);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(self.frame(save, draw, vec![button(true)]).0.is_none());
        self.frame(save, draw, vec![button(false)]).0
    }

    fn button(&mut self, save: &mut Save, draw: &mut Draw<'_>, exact: &str) -> Option<u64> {
        self.click(save, draw, |label| label == exact)
    }

    fn paste(
        &mut self,
        save: &mut Save,
        draw: &mut Draw<'_>,
        field: impl Fn(&str) -> bool,
        text: String,
    ) {
        assert!(self.click(save, draw, field).is_none());
        self.paste_focused(save, draw, text);
    }

    fn paste_last(
        &mut self,
        save: &mut Save,
        draw: &mut Draw<'_>,
        field: impl Fn(&str) -> bool,
        text: String,
    ) {
        let (_, labels) = self.frame(save, draw, vec![]);
        let (_, pos) = labels.iter().filter(|(label, _)| field(label))
            .max_by(|(_, left), (_, right)| left.y.total_cmp(&right.y))
            .unwrap_or_else(|| panic!("expected a matching widget in {labels:?}"));
        assert!(self.click_at(save, draw, *pos).is_none());
        self.paste_focused(save, draw, text);
    }

    fn paste_focused(&mut self, save: &mut Save, draw: &mut Draw<'_>, text: String) {
        let modifiers = egui::Modifiers {
            ctrl: true,
            command: true,
            ..egui::Modifiers::NONE
        };
        let select_all = |pressed| egui::Event::Key {
            key: egui::Key::A,
            physical_key: Some(egui::Key::A),
            pressed,
            repeat: false,
            modifiers,
        };
        assert!(
            self.frame(
                save,
                draw,
                vec![
                    select_all(true),
                    select_all(false),
                    egui::Event::Paste(text)
                ],
            )
            .0
            .is_none()
        );
    }

    fn assert_visible(&mut self, save: &mut Save, draw: &mut Draw<'_>, text: &str) {
        let (_, labels) = self.frame(save, draw, vec![]);
        assert!(
            labels.iter().any(|(label, _)| label == text),
            "{text:?} not in {labels:?}"
        );
    }
}

struct Case {
    title: &'static str,
    source_title: &'static str,
    review_count: usize,
    livery_suffix: Option<&'static str>,
}

fn author(ui: &mut Ui, save: &mut Save, draw: &mut Draw<'_>, case: &Case, expected: &Recipe) {
    assert_eq!(expected.children.len(), 5);
    assert_eq!(expected.offsets, [1, 2, 3, 4, 5]);
    assert!(expected.equipped.is_empty());
    assert!(ui.button(save, draw, "Native emergency").is_none());
    if case.source_title.contains("FEB8CA15") {
        ui.paste(save,draw, |s|s.starts_with("Find a vehicle"),"FEB8CA15".to_owned());
    }
    assert!(
        ui.button(save, draw, "Choose a native police configuration")
            .is_none()
    );
    assert!(ui.button(save, draw, case.source_title).is_none());
    if let Some(suffix) = case.livery_suffix {
        assert!(
            ui.click(save, draw, |label| label.starts_with("Factory · "))
                .is_none()
        );
        assert!(
            ui.click(save, draw, |label| label.ends_with(suffix))
                .is_none()
        );
    }
    assert!(ui.button(save, draw, "Edit as local draft").is_none());
    ui.assert_visible(save, draw, "Fitted equipment · 5");

    // The default title identifies the native starting configuration.
    // Rename it through the same visible text field used in a fresh install.
    ui.paste(
        save,
        draw,
        |label| label.starts_with(case.source_title),
        case.title.to_owned(),
    );
    assert!(
        ui.click(save, draw, |label| label.starts_with("Ordered parts · "))
            .is_none()
    );
    assert!(ui.button(save, draw, "Select all").is_none());
    // The fixture acts as the test operator's explicit ordered part choices.
    let words = expected
        .parts
        .iter()
        .map(|word| format!("{word:08X}"))
        .collect::<Vec<_>>()
        .join(" ");
    ui.paste(
        save,
        draw,
        |label| label == "Hexadecimal part IDs in order",
        words,
    );
    assert!(ui.button(save, draw, "Replace range").is_none());
    ui.assert_visible(
        save,
        draw,
        &format!("Ordered parts · {}", expected.parts.len()),
    );
    assert!(ui.button(save, draw, "Review custom build").is_none());
    ui.assert_visible(
        save,
        draw,
        &format!("Review {} experimental choices", case.review_count),
    );
    ui.assert_visible(
        save,
        draw,
        &format!(
            "{} · {} parts · 5 attachments",
            case.title,
            expected.parts.len()
        ),
    );
    assert!(
        ui.button(
            save,
            draw,
            "I confirm the experimental selections in this draft"
        )
        .is_none()
    );
}

fn check(case: Case) {
    check_authored(case, author);
}

fn check_authored(
    case: Case,
    author: impl Fn(&mut Ui, &mut Save, &mut Draw<'_>, &Case, &Recipe),
) {
    let archive_index = legacy_specials()
        .iter()
        .position(|row| row.title == case.title)
        .unwrap();
    let archived = Build::LegacySpecial(archive_index);
    let expected = archived.recipe();

    let source = Source::sample(
        "Clean native emergency Add",
        include_bytes!("../fixtures/garage-story.jsav"),
    )
    .unwrap();
    let mut added = Draft::load(&source, 0).unwrap();
    let before_add = added.save.bytes();
    let (inventory, cars) = garage(&added.save).unwrap();
    let spot = choices(&added.save, &inventory).unwrap().spaces[0];
    let space_label = format!(
        "{} · spot {}",
        shop().properties[&spot.property].title,
        spot.index + 1
    );
    let plates: HashSet<_> = cars.iter().map(|car| car.record.plate()).collect();
    let plate = (1..1000)
        .map(|n| format!("VC1  {n:03}"))
        .find(|plate| !plates.contains(plate))
        .unwrap();
    let mut reference = added.save.clone();
    let expected_guid = create_build(&mut reference, spot, archived, &plate).unwrap();
    let mut add_panel = Panel::default();
    let mut add = |ui: &mut egui::Ui, save: &mut Save| add_panel.show(ui, save, &cars, Some(255));
    let mut ui = Ui::new();
    assert!(
        ui.button(&mut added.save, &mut add, "Add a vehicle")
            .is_none()
    );
    author(&mut ui, &mut added.save, &mut add, &case, expected);
    assert!(
        ui.button(&mut added.save, &mut add, "Choose a parking space")
            .is_none()
    );
    assert!(ui.button(&mut added.save, &mut add, &space_label).is_none());
    let guid = ui
        .button(&mut added.save, &mut add, "Add manual build to draft")
        .unwrap();
    assert_eq!(guid, expected_guid);
    assert!(
        added.save.bytes() == reference.bytes(),
        "{} Add bytes differed",
        case.title
    );
    garage(&Save::load(&added.save.bytes()).unwrap()).unwrap();
    added.changed();
    added.undo().unwrap();
    assert!(
        added.save.bytes() == before_add,
        "{} Add Undo differed",
        case.title
    );

    let source = Source::sample(
        "Clean native emergency Replace",
        include_bytes!("../fixtures/garage-full.jsav"),
    )
    .unwrap();
    let mut replaced = Draft::load(&source, 0).unwrap();
    let original = replaced.save.bytes();
    let (inventory, cars) = garage(&replaced.save).unwrap();
    let (destination, target) = cars
        .iter()
        .find_map(|car| {
            replacement::target(&replaced.save, &inventory, car)
                .ok()
                .filter(|target| target.cargo.is_none())
                .map(|target| (car, target))
        })
        .unwrap();
    let stored_plate = destination.record.plate();
    let plate = if plate_code(&stored_plate).is_ok() {
        stored_plate.as_str()
    } else {
        "VC1 001"
    };
    let mut reference = replaced.save.clone();
    let revision = reference.revision();
    let archived_review = manual_special::archived_recipe(archived);
    let expected_guid = replacement::replace_with_manual(
        &mut reference,
        Some(target.space),
        revision,
        destination,
        &archived_review,
        plate,
        true,
    )
    .unwrap();
    let mut replace_panel = ReplacePanel::default();
    let mut replace = |ui: &mut egui::Ui, save: &mut Save| {
        replace_panel.show_bound(ui, save, destination, Some(255))
    };
    let mut ui = Ui::new();
    author(&mut ui, &mut replaced.save, &mut replace, &case, expected);
    let (_, labels) = ui.frame(&mut replaced.save, &mut replace, vec![]);
    if labels
        .iter()
        .any(|(text, _)| text == "Remove these attachments with this vehicle")
    {
        assert!(
            ui.button(
                &mut replaced.save,
                &mut replace,
                "Remove these attachments with this vehicle"
            )
            .is_none()
        );
    }
    assert!(
        ui.button(
            &mut replaced.save,
            &mut replace,
            &format!("Replace {} in its current parking space", destination.title),
        )
        .is_none()
    );
    let guid = ui
        .button(
            &mut replaced.save,
            &mut replace,
            "Replace with manual build",
        )
        .unwrap();
    assert_eq!(guid, expected_guid);
    assert!(
        replaced.save.bytes() == reference.bytes(),
        "{} Replace bytes differed",
        case.title
    );
    garage(&Save::load(&replaced.save.bytes()).unwrap()).unwrap();
    replaced.changed();
    replaced.undo().unwrap();
    assert!(
        replaced.save.bytes() == original,
        "{} Replace Undo differed",
        case.title
    );
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn blank_settings_buffalo_authors_exact_add_and_replace_through_garage() {
    check(Case {
        title: "Police '19 Buffalo",
        source_title: "Police '19 Buffalo · 845C4327",
        review_count: 14,
        livery_suffix: Some("05945925"),
    });
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn blank_settings_lowline_authors_exact_add_and_replace_through_garage() {
    check(Case {
        title: "Police Lowline",
        source_title: "Police Lowline · FEB8CA15",
        review_count: 11,
        livery_suffix: None,
    });
}

#[path = "garage_tempesta_ui_tests.rs"]
mod tempesta_ui_tests;
