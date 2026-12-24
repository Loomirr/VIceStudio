//! Private acceptance tests for the stock and configuration garage panels.
use super::*;

const STORY: &[u8] = include_bytes!("../fixtures/garage-story.jsav");
const FULL: &[u8] = include_bytes!("../fixtures/garage-full.jsav");
const DOCUMENT: u64 = 252;

struct Ui {
    context: egui::Context,
    time: std::cell::Cell<f64>,
}

impl Ui {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::studio_ui::configure(&ctx);
        Self {
            context: ctx,
            time: std::cell::Cell::new(0.0),
        }
    }

    fn frame<S>(
        &self,
        state: &mut S,
        draw: &mut impl FnMut(&mut egui::Ui, &mut S) -> Option<u64>,
        events: Vec<egui::Event>,
    ) -> (Option<u64>, Vec<(String, egui::Pos2)>) {
        let mut result = None;
        let time = self.time.get() + 0.2;
        self.time.set(time);
        let output = self.context.run(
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
                    result = draw(ui, state).or(result);
                });
            },
        );
        let mut labels = Vec::new();
        fn visit(shape: egui::Shape, clip: egui::Rect, labels: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(text) => {
                    let pos = text.visual_bounding_rect().center();
                    if clip.contains(pos) {
                        labels.push((text.galley.text().to_owned(), pos));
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
        for clipped in output.shapes {
            visit(clipped.shape, clipped.clip_rect, &mut labels);
        }
        (result, labels)
    }

    fn click<S>(
        &self,
        state: &mut S,
        draw: &mut impl FnMut(&mut egui::Ui, &mut S) -> Option<u64>,
        label: &str,
    ) -> Option<u64> {
        let (_, labels) = self.frame(state, draw, vec![]);
        let hits: Vec<_> = labels.iter().filter(|(text, _)| text == label).collect();
        assert_eq!(
            hits.len(),
            1,
            "{label:?} should be visible once in {labels:?}"
        );
        let pos = hits[0].1;
        self.frame(state, draw, vec![egui::Event::PointerMoved(pos)]);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(self.frame(state, draw, vec![button(true)]).0.is_none());
        self.frame(state, draw, vec![button(false)]).0
    }

    fn visible<S>(
        &self,
        state: &mut S,
        draw: &mut impl FnMut(&mut egui::Ui, &mut S) -> Option<u64>,
        label: &str,
    ) -> bool {
        self.frame(state, draw, vec![])
            .1
            .iter()
            .any(|(text, _)| text == label)
    }
}

fn session(name: &str, fixture: &[u8]) -> crate::session::Draft {
    let source = crate::session::Source::sample(name, fixture).unwrap();
    crate::session::Draft::load(&source, 0).unwrap()
}

fn attachment(save: &mut Save, parent: u64, slot: u32, item: u32) -> u64 {
    let inventory = Inventory::parse(save).unwrap();
    let guid = inventory.free_guid().unwrap();
    inventory.add_part(save, parent, slot, item).unwrap();
    guid
}

fn cargo_rows(save: &Save, ids: &[u64]) -> Vec<(u32, u32, u64, bool)> {
    let inv = Inventory::parse(save).unwrap();
    let root = save.section_json(INV).unwrap();
    let owner = &root.pointer(INVENTORIES).unwrap()[0];
    let rows = &owner[LISTS[0]];
    let registry = array(owner, ITEMS).unwrap();
    ids.iter()
        .map(|id| {
            let row = &inv.rows[id];
            assert_eq!(row.list, 0);
            assert_eq!(
                registry
                    .iter()
                    .filter(|v| v.as_u64() == Some(((row.pos as u64) << 4) | 1))
                    .count(),
                1
            );
            let qty = array(rows, QTY).unwrap()[row.pos].as_u64().unwrap();
            let flag = array(rows, FLAG).unwrap()[row.pos].as_bool().unwrap();
            (row.item, row.slot, qty, flag)
        })
        .collect()
}

fn siblings(after: &Save, before: &[Car], replaced: Option<u64>) {
    let (_, cars) = garage(after).unwrap();
    assert_eq!(cars.len(), before.len() + usize::from(replaced.is_none()));
    for expected in before.iter().filter(|car| Some(car.guid) != replaced) {
        let actual = cars.iter().find(|car| car.guid == expected.guid).unwrap();
        assert_eq!(actual.key, expected.key);
        assert_eq!(actual.record.raw, expected.record.raw);
    }
}

#[test]
fn add_cargo_buttons_require_a_choice_and_round_trip_each_offered_capacity() {
    let build = Build::Stock(game_hash("elegy"));
    let trunk = game_hash("slotid_trunk");
    assert!(
        build
            .recipe()
            .children
            .iter()
            .all(|&(_, slot)| slot != trunk)
    );
    let templates = &stock_choices().cargo_templates;
    assert!(templates.len() >= 2);
    let variants = std::iter::once(("None".to_owned(), None)).chain(templates.iter().map(
        |(&slots, &(item, mount))| {
            assert_eq!(mount, trunk);
            (format!("{slots} slots"), Some(item))
        },
    ));
    for (label, expected) in variants {
        let draft = session("cargo-add", STORY);
        let before = draft.save.bytes();
        let (inventory, cars) = garage(&draft.save).unwrap();
        let ui = Ui::new();
        let mut state = (draft, Panel::default(), cars);
        let mut draw =
            |ui: &mut egui::Ui,
             (draft, panel, cars): &mut (crate::session::Draft, Panel, Vec<Car>)| {
                let result = panel.show(ui, &mut draft.save, cars, Some(DOCUMENT));
                if result.is_some() {
                    draft.changed();
                }
                result
            };
        assert!(ui.click(&mut state, &mut draw, "Add a vehicle").is_none());
        ui.frame(&mut state, &mut draw, vec![]);
        state.1.space = Some(choices(&state.0.save, &inventory).unwrap().spaces[0]);
        state.1.build = Some(build);
        assert!(ui.visible(
            &mut state,
            &mut draw,
            "Choose trunk space to continue. In-game capacity is unverified."
        ));
        assert!(
            ui.click(&mut state, &mut draw, "Add to parking space")
                .is_none()
        );
        assert_eq!(state.0.save.bytes(), before);
        assert!(!state.0.can_undo());
        assert!(ui.click(&mut state, &mut draw, &label).is_none());
        let guid = ui
            .click(&mut state, &mut draw, "Add to parking space")
            .unwrap();
        let reopened = Save::load(&state.0.save.bytes()).unwrap();
        let (inv, after) = garage(&reopened).unwrap();
        let added = after.iter().find(|car| car.guid == guid).unwrap();
        assert_eq!(added.model, build.model());
        let mounted: Vec<_> = inv
            .rows
            .values()
            .filter(|row| row.parent == guid && row.slot == trunk)
            .map(|row| row.item)
            .collect();
        assert_eq!(mounted, expected.into_iter().collect::<Vec<_>>());
        siblings(&reopened, &state.2, None);
        state.0.undo().unwrap();
        assert_eq!(state.0.save.bytes(), before);
    }
}

#[test]
fn loaded_replace_panel_locks_trunk_and_preserves_nested_stacks_and_undo() {
    let mut fixture = Save::load(FULL).unwrap();
    let (_, cars) = garage(&fixture).unwrap();
    let original = cars[0].clone();
    let trunk_slot = game_hash("slotid_trunk");
    let trunk_item = game_hash("vehicle_trunk_storage_2");
    let trunk = attachment(&mut fixture, original.guid, trunk_slot, trunk_item);
    let crate_id = attachment(
        &mut fixture,
        trunk,
        game_hash("slotid_trunk_slot_1"),
        game_hash("test_loaded_crate"),
    );
    let loose = attachment(
        &mut fixture,
        trunk,
        game_hash("slotid_trunk_slot_2"),
        game_hash("test_loaded_loose"),
    );
    let nested = attachment(
        &mut fixture,
        crate_id,
        game_hash("test_inside_crate"),
        game_hash("test_nested_stack"),
    );
    let inv = Inventory::parse(&fixture).unwrap();
    let root = format!("{INVENTORIES}/0/{}", LISTS[0]);
    let quantity = format!("{root}/{QTY}/$data/{}", inv.rows[&nested].pos);
    let flag = format!("{root}/{FLAG}/{}", inv.rows[&loose].pos);
    fixture
        .patch_section(INV, &[(&quantity, json!(5)), (&flag, json!(true))])
        .unwrap();
    let before = fixture.bytes();
    let cargo = cargo_rows(&fixture, &[crate_id, loose, nested]);
    assert_eq!(cargo[2].2, 5);
    assert!(cargo[1].3);
    let space = replacement::bridge_test_space(&fixture, &original);
    let confirmation = format!(
        "Replace {} in {} · spot {}",
        original.title,
        shop().properties[&space.property].title,
        space.index + 1
    );
    let build = Build::Stock(game_hash("elegy"));
    let ui = Ui::new();
    let mut state = (session("cargo-replace", &before), ReplacePanel::default());
    let mut draw = |ui: &mut egui::Ui,
                    (draft, panel): &mut (crate::session::Draft, ReplacePanel)| {
        let result = panel.show_bound(ui, &mut draft.save, &original, Some(DOCUMENT));
        if result.is_some() {
            draft.changed();
        }
        result
    };
    assert!(ui.visible(
        &mut state,
        &mut draw,
        "2 direct cargo entries and their contents will move to a matching trunk."
    ));
    assert!(ui.click(&mut state, &mut draw, "Find a vehicle…").is_none());
    ui.frame(
        &mut state,
        &mut draw,
        vec![egui::Event::Text("elegy".into())],
    );
    assert!(ui.click(&mut state, &mut draw, "All build types").is_none());
    assert!(ui.click(&mut state, &mut draw, "Stock models").is_none());
    assert!(
        ui.click(&mut state, &mut draw, build.picker_label())
            .is_none()
    );
    assert!(ui.visible(&mut state, &mut draw, "Keep loaded trunk  ·  2 cargo slots"));
    assert!(!ui.visible(&mut state, &mut draw, "None"));
    assert!(
        ui.click(&mut state, &mut draw, "Replace in draft")
            .is_none()
    );
    assert_eq!(state.0.save.bytes(), before);
    assert!(!state.0.can_undo());
    assert!(ui.click(&mut state, &mut draw, &confirmation).is_none());
    let created = ui.click(&mut state, &mut draw, "Replace in draft").unwrap();
    let reopened = Save::load(&state.0.save.bytes()).unwrap();
    let (after, parked) = garage(&reopened).unwrap();
    assert_eq!(
        parked.iter().find(|car| car.guid == created).unwrap().model,
        build.model()
    );
    let trunks: Vec<_> = after
        .rows
        .values()
        .filter(|r| r.parent == created && r.slot == trunk_slot)
        .collect();
    assert_eq!(trunks.len(), 1);
    assert_eq!(trunks[0].item, trunk_item);
    assert_eq!(after.rows[&crate_id].parent, trunks[0].guid);
    assert_eq!(after.rows[&loose].parent, trunks[0].guid);
    assert_eq!(after.rows[&nested].parent, crate_id);
    assert_eq!(cargo_rows(&reopened, &[crate_id, loose, nested]), cargo);
    siblings(&reopened, &cars, Some(original.guid));
    state.0.undo().unwrap();
    assert_eq!(state.0.save.bytes(), before);
}

fn choose_composition<S>(
    ui: &Ui,
    state: &mut S,
    draw: &mut impl FnMut(&mut egui::Ui, &mut S) -> Option<u64>,
) -> u32 {
    let (menu, backing) = draft_bridge::backing().unwrap();
    let model = game_hash("coquette4");
    let configuration = 0xa508_8879;
    let options = menu.models.iter().find(|row| row.model == model).unwrap();
    let &(spec, _) = options
        .configurations
        .iter()
        .find(|row| row.1 == configuration)
        .unwrap();
    let label = draft_picker::configuration_label(model, (spec, configuration), backing);
    assert!(ui.click(state, draw, "Find a vehicle…").is_none());
    ui.frame(state, draw, vec![egui::Event::Text("coquette4".into())]);
    assert!(ui.click(state, draw, "Configurations · 1 model").is_none());
    assert!(ui.click(state, draw, "Choose a vehicle").is_none());
    assert!(
        ui.click(
            state,
            draw,
            &draft_picker::model_label(&backing.models[&model])
        )
        .is_none()
    );
    assert!(ui.click(state, draw, "Choose a configuration").is_none());
    assert!(ui.click(state, draw, &label).is_none());
    model
}

#[test]
fn composed_add_commit_disappears_after_destination_or_document_changes() {
    // The existing ambient-twin fixture adds a second eligible ordinary bay.
    let fixture = replacement::bridge_donor_fixture();
    let draft = session("cargo-draft-binding", &fixture.bytes());
    let before = draft.save.bytes();
    let (inv, cars) = garage(&draft.save).unwrap();
    let spaces = choices(&draft.save, &inv).unwrap().spaces;
    assert!(spaces.len() >= 2);
    let space_label = |space: Space| {
        format!(
            "{} · spot {}",
            shop().properties[&space.property].title,
            space.index + 1
        )
    };
    let ui = Ui::new();
    let mut state = (draft, Panel::default(), cars, DOCUMENT);
    let mut draw = |ui: &mut egui::Ui,
                    (draft, panel, cars, document): &mut (
        crate::session::Draft,
        Panel,
        Vec<Car>,
        u64,
    )| {
        let result = panel.show(ui, &mut draft.save, cars, Some(*document));
        if result.is_some() {
            draft.changed();
        }
        result
    };
    assert!(ui.click(&mut state, &mut draw, "Add a vehicle").is_none());
    assert!(
        ui.click(&mut state, &mut draw, "Choose a parking space")
            .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, &space_label(spaces[0]))
            .is_none()
    );
    choose_composition(&ui, &mut state, &mut draw);
    assert!(
        ui.click(&mut state, &mut draw, "Review composed vehicle")
            .is_none()
    );
    assert!(ui.visible(&mut state, &mut draw, "Add composed vehicle"));

    assert!(
        ui.click(&mut state, &mut draw, &space_label(spaces[0]))
            .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, &space_label(spaces[1]))
            .is_none()
    );
    assert!(!ui.visible(&mut state, &mut draw, "Add composed vehicle"));
    assert!(ui.visible(&mut state, &mut draw, "Choose a vehicle"));
    assert!(
        ui.click(&mut state, &mut draw, &space_label(spaces[1]))
            .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, &space_label(spaces[0]))
            .is_none()
    );
    assert!(!ui.visible(&mut state, &mut draw, "Add composed vehicle"));

    state.1.tab = draft_picker::BuildTab::Ready;
    state.1.search.clear();
    let model = choose_composition(&ui, &mut state, &mut draw);
    assert!(
        ui.click(&mut state, &mut draw, "Review composed vehicle")
            .is_none()
    );
    assert!(ui.visible(&mut state, &mut draw, "Add composed vehicle"));
    state.3 += 1;
    assert!(!ui.visible(&mut state, &mut draw, "Add composed vehicle"));
    assert_eq!(state.0.save.bytes(), before);
    assert!(!state.0.can_undo());

    state.1.tab = draft_picker::BuildTab::Ready;
    state.1.search.clear();
    choose_composition(&ui, &mut state, &mut draw);
    assert!(
        ui.click(&mut state, &mut draw, "Review composed vehicle")
            .is_none()
    );
    let guid = ui
        .click(&mut state, &mut draw, "Add composed vehicle")
        .unwrap();
    assert!(state.1.added_composed());
    let reopened = Save::load(&state.0.save.bytes()).unwrap();
    let (_, after) = garage(&reopened).unwrap();
    assert_eq!(
        after.iter().find(|car| car.guid == guid).unwrap().model,
        model
    );
    siblings(&reopened, &state.2, None);
    state.0.undo().unwrap();
    assert_eq!(state.0.save.bytes(), before);
}

#[test]
fn composed_replace_requires_the_matching_typed_trunk_and_fresh_space_confirmation() {
    let mut fixture = Save::load(FULL).unwrap();
    let (_, cars) = garage(&fixture).unwrap();
    let original = cars[0].clone();
    let trunk_slot = game_hash("slotid_trunk");
    let trunk_item = game_hash("vehicle_trunk_storage_2");
    let trunk = attachment(&mut fixture, original.guid, trunk_slot, trunk_item);
    let loose = attachment(
        &mut fixture,
        trunk,
        game_hash("slotid_trunk_slot_1"),
        game_hash("test_cargo_token"),
    );
    let before = fixture.bytes();
    let location = replacement::bridge_test_space(&fixture, &original);
    let confirmation = format!(
        "Replace {} in {} · spot {}",
        original.title,
        shop().properties[&location.property].title,
        location.index + 1
    );
    let ui = Ui::new();
    let mut state = (session("cargo-compose", &before), ReplacePanel::default());
    let mut draw = |ui: &mut egui::Ui,
                    (draft, panel): &mut (crate::session::Draft, ReplacePanel)| {
        let result = panel.show_bound(ui, &mut draft.save, &original, Some(DOCUMENT));
        if result.is_some() {
            draft.changed();
        }
        result
    };
    let model = choose_composition(&ui, &mut state, &mut draw);
    assert!(
        ui.click(&mut state, &mut draw, "Review composed vehicle")
            .is_none()
    );
    assert!(ui.visible(
        &mut state,
        &mut draw,
        "Choose the matching trunk for the existing cargo."
    ));
    assert!(ui.click(&mut state, &mut draw, &confirmation).is_none());
    assert!(
        ui.click(&mut state, &mut draw, "Replace with composed vehicle")
            .is_none()
    );
    assert_eq!(state.0.save.bytes(), before);
    assert!(!state.0.can_undo());

    assert!(
        ui.click(
            &mut state,
            &mut draw,
            "Show globally typed choices for individual review"
        )
        .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, "Fitted equipment")
            .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, "Filter by mount or item ID")
            .is_none()
    );
    ui.frame(
        &mut state,
        &mut draw,
        vec![egui::Event::Text(format!("{trunk_item:08X}"))],
    );
    assert!(
        ui.click(&mut state, &mut draw, "Choose a fitted item")
            .is_none()
    );
    assert!(
        ui.click(&mut state, &mut draw, &draft_picker::fitted_choice_label(trunk_item, "@trunk"))
            .is_none()
    );
    let review = "Review this item without receiving-model evidence";
    assert!(ui.visible(&mut state, &mut draw, review));
    assert!(
        ui.click(&mut state, &mut draw, "Queue fitted item")
            .is_none()
    );
    assert!(!ui.visible(&mut state, &mut draw, "Clear fitted item choices"));
    assert!(ui.click(&mut state, &mut draw, review).is_none());
    assert!(
        ui.click(&mut state, &mut draw, "Queue fitted item")
            .is_none()
    );
    assert!(!ui.visible(&mut state, &mut draw, "Replace with composed vehicle"));

    assert!(
        ui.click(&mut state, &mut draw, "Review composed vehicle")
            .is_none()
    );
    assert!(!ui.visible(
        &mut state,
        &mut draw,
        "Choose the matching trunk for the existing cargo."
    ));
    assert!(
        ui.click(&mut state, &mut draw, "Replace with composed vehicle")
            .is_none()
    );
    assert_eq!(state.0.save.bytes(), before);
    assert!(!state.0.can_undo());
    assert!(ui.click(&mut state, &mut draw, &confirmation).is_none());
    let guid = ui
        .click(&mut state, &mut draw, "Replace with composed vehicle")
        .unwrap();
    let reopened = Save::load(&state.0.save.bytes()).unwrap();
    let (inventory, cars_after) = garage(&reopened).unwrap();
    assert_eq!(
        cars_after
            .iter()
            .find(|car| car.guid == guid)
            .unwrap()
            .model,
        model
    );
    let fitted = &inventory.rows[&inventory.rows[&loose].parent];
    assert_eq!(
        (fitted.parent, fitted.slot, fitted.item),
        (guid, trunk_slot, trunk_item)
    );
    siblings(&reopened, &cars, Some(original.guid));
    state.0.undo().unwrap();
    assert_eq!(state.0.save.bytes(), before);
}

#[test]
fn blank_configuration_can_find_registration_by_name_and_review_the_order() {
    let save = Save::load(STORY).unwrap();
    let parking = choices(&save, &Inventory::parse(&save).unwrap()).unwrap().spaces[0];
    let location = draft_picker::Destination::Add(parking);
    let mut state = (draft_picker::Picker::default(), String::new(), draft_picker::BuildTab::default());
    let ui = Ui::new();
    let mut draw = |ui: &mut egui::Ui, (picker, search, tab): &mut (draft_picker::Picker, String, draft_picker::BuildTab)| {
        draft_picker::search_bar(ui, search, tab, true);
        if *tab == draft_picker::BuildTab::Configuration {
            picker.show_filtered(ui, &save, DOCUMENT, location, search);
        }
        None
    };
    ui.click(&mut state, &mut draw, "Find a vehicle…");
    ui.frame(&mut state, &mut draw, vec![egui::Event::Text("Coquette D10".into())]);
    ui.click(&mut state, &mut draw, "Configurations · 1 model");
    ui.click(&mut state, &mut draw, "Choose a vehicle");
    let (_, labels) = ui.frame(&mut state, &mut draw, vec![]);
    let model = labels.iter().find(|(label, _)| label.starts_with("Coquette D10 · ")).unwrap().0.clone();
    ui.click(&mut state, &mut draw, &model);
    ui.click(&mut state, &mut draw, "Choose a configuration");
    let (_, labels) = ui.frame(&mut state, &mut draw, vec![]);
    let factory = labels.iter().find(|(label, _)| label.starts_with("Factory default · ")).unwrap().0.clone();
    ui.click(&mut state, &mut draw, &factory);
    ui.click(&mut state, &mut draw, "Fitted equipment");
    ui.click(&mut state, &mut draw, "Filter by mount or item ID");
    ui.frame(&mut state, &mut draw, vec![egui::Event::Text("registration".into())]);
    ui.click(&mut state, &mut draw, "Choose a fitted item");
    let (_, labels) = ui.frame(&mut state, &mut draw, vec![]);
    let choices = labels.iter().filter(|(label, _)| label.contains("@registration")).collect::<Vec<_>>();
    assert_eq!(choices.len(), 1, "{labels:?}");
    ui.click(&mut state, &mut draw, &choices[0].0);
    ui.click(&mut state, &mut draw, "Queue fitted item");
    ui.click(&mut state, &mut draw, "Review composed vehicle");
    ui.click(&mut state, &mut draw, "Review component order");
    let (_, labels) = ui.frame(&mut state, &mut draw, vec![]);
    assert!(labels.iter().any(|(label, _)| label.starts_with("0 · ")));
    let recipe = state.0.prepared(&save, DOCUMENT, location).unwrap().recipe_view();
    assert_eq!(recipe.name, "coquette4");
    assert_eq!(recipe.children.len(), 1);
    assert_eq!(recipe.children[0].1, game_hash("slotid_registration"));
    assert_eq!(recipe.child_offset(0), 1);
    assert_eq!(recipe.equipped, [0]);
}
