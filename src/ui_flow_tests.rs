use super::*;
use crate::{package::Package, save::Save};
use eframe::App;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Shape};

const TARGET: i64 = 1_796_609_160; // Earlier of the two synthetic slots.

#[test]
fn privacy_toggle_hides_the_same_library_again_without_reloading() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ExamplePrivateFolder");
    let folder = root.join("decryptedPS5saves");
    std::fs::create_dir_all(&folder).unwrap();
    let zip = folder.join("PersonalFileName.zip");
    std::fs::write(&zip, include_bytes!("../fixtures/two-slot-outfits.zip")).unwrap();
    let mut screen = Screen::new();
    screen.app.transfer.use_test_archive(&zip);
    screen.app.page = Page::Settings;
    let exposed = |s: &Screen| {
        s.labels.iter().any(|(text, _)| {
            text.contains("ExamplePrivateFolder") || text.contains("PersonalFileName")
        })
    };
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(!exposed(&screen));
    screen.click(|text| text == "Privacy mode");
    assert!(exposed(&screen));
    screen.click(|text| text == "Privacy mode");
    assert!(!exposed(&screen));
    screen.app.page = Page::Transfer;
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(!exposed(&screen));
    assert_eq!(screen.app.transfer.home_archives(), &[zip]);
}

#[test]
fn ocean_inventory_selects_favorites_and_protects_pending_paint() {
    let mut s = Screen::new();
    s.size = vec2(1280., 800.);
    s.app.run_action(Action::Sample(Example::Garage));
    let original = s.app.draft.as_ref().unwrap().save.bytes();
    for _ in 0..3 {
        s.paint(vec![]);
    }
    let star = s
        .labels
        .iter()
        .filter(|(t, _)| t == "☆")
        .map(|(_, p)| *p)
        .last()
        .unwrap();
    s.press_at(star);
    assert!(s.labels.iter().any(|(t, _)| t == "Editing Chavos XS"));
    s.click(|t| t == "★  Favorites");
    assert!(!s.labels.iter().any(|(t, _)| t == "Chavos XS"));
    // Expand the grid at the right of the inventory toolbar, then pick a different car.
    let y = s
        .labels
        .iter()
        .find(|(label, _)| label == "Inventory")
        .unwrap()
        .1
        .y;
    s.press_at(pos2(s.size.x * 0.971 - 14., y));
    assert!(!s.labels.iter().any(|(t, _)| t == "Editing Chavos XS"));
    s.click(|t| t.ends_with("Tulip") && !t.starts_with("Editing"));
    assert!(s.app.pending().is_none());
    assert!(
        s.labels
            .iter()
            .any(|(t, _)| t.ends_with("Tulip") && t.starts_with("Editing"))
    );
    s.click(|t| t == "★  Favorites");
    s.click(|t| t == "Chavos XS");
    s.click(|t| t == "Blue Hour");
    assert_eq!(s.app.pending(), Some("Garage"));
    s.click(|t| t.ends_with("Tulip"));
    assert!(s.labels.iter().any(|(t, _)| t == "Editing Chavos XS"));
    s.click(|t| t == "Discard look");
    assert!(s.app.pending().is_none());
    assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), original);
}

#[test]
fn ocean_catalogue_reaches_second_page_and_stages_only_in_outfit() {
    let mut s = Screen::new();
    s.size = vec2(1280., 840.);
    s.app.run_action(Action::Sample(Example::Wardrobe));
    let original = s.app.draft.as_ref().unwrap().save.bytes();
    s.click_page("Catalogue");
    s.click(|t| t == "Tops");
    let titles = |s: &Screen| {
        s.labels
            .iter()
            .map(|(t, _)| t.clone())
            // Garment tiles name their colour or style in brackets.
            .filter(|t| t.contains('(') && !t.contains(" · "))
            .collect::<Vec<_>>()
    };
    let first = titles(&s);
    assert!(!first.is_empty());
    s.click(|t| t == "›");
    assert_ne!(first, titles(&s));
    let item = titles(&s)[0].clone();
    s.click(|t| t == item);
    assert_eq!(s.app.pending(), Some("Wardrobe"));
    assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), original);
    let added = s.labels.iter().find_map(|(label, _)| {
        let (name, id) = label.strip_prefix("Add ")?.rsplit_once(" · ")?;
        (name.starts_with(&item) && id.len() == 8 && u32::from_str_radix(id,16).is_ok()).then(|| label.clone())
    }).expect("Review must show the selected garment and its ID");
    s.click(|t| t == added);
    assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), original);
    s.paint(vec![
        Event::PointerMoved(pos2(180., 330.)),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -380.),
            modifiers: Modifiers::NONE,
        },
    ]);
    for _ in 0..8 { s.paint(vec![]); }
    s.click(|t| t == "Apply outfit to draft");
    assert_ne!(s.app.draft.as_ref().unwrap().save.bytes(), original);
    s.click(|t| t == "Undo");
    assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), original);
}

#[test]
fn task_search_routes_to_editor() {
    for (query, page) in [
        ("window tint", Page::Garage),
        ("npc swap", Page::Appearance),
        ("kodak", Page::Appearance),
        ("1010 grotti", Page::Completion),
        ("relationship", Page::Character),
        ("xbox restore", Page::XboxBackups),
    ] {
        let terms: Vec<_> = query.split_whitespace().map(str::to_owned).collect();
        assert!(page.matches(&terms), "{query}");
    }
    assert!(Page::ALL.iter().all(|page| !page.guide().0.is_empty()));
}

#[test]
fn focus_mode_switches_without_changing_the_draft() {
    let mut s = Screen::new();
    s.app.run_action(Action::Sample(Example::Garage));
    let before = s.app.draft.as_ref().unwrap().save.bytes();
    s.click(|t| t == "View" || t == "Tools");
    s.click(|t| t == "Focus mode");
    s.paint(vec![]);
    assert!(studio_ui::focus_mode(&s.ctx));
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == before);
}

#[test]
fn quick_search_opens_a_completion_tab_without_editing() {
    let mut s = Screen::new();
    s.app.run_action(Action::Sample(Example::Completion));
    let initial = s.app.draft.as_ref().unwrap().save.bytes();
    for (query, expected) in [
        ("radio", "Unlock music"),
        ("1010", "1010 × Grotti"),
        ("robbery", "Robberies"),
        ("cards", "Collectible cards"),
        ("phone", "Phone look"),
        ("contacts", "Contacts"),
    ] {
        s.app.command_query = query.into();
        s.app.open_search_result(Page::Completion);
        s.paint(vec![]);
        // Once in the side list, once as the open page's title.
        let shown = s.labels.iter().filter(|(s, _)| s == expected).count();
        assert_eq!(shown, if query == "radio" { 1 } else { 2 }, "{query}");
        assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    }
}

/// Drive the production app with pointer events at the text it actually paints.
/// Positions are rediscovered after every layout, including the modal slot picker.
struct Screen {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: Studio,
    labels: Vec<(String, Pos2)>,
    size: egui::Vec2,
    time: f64,
}

fn preview_loaded(screen: &Screen, ident: &str) -> bool {
    let local = crate::catalog::stills::cached_label(ident);
    let ident = local.as_deref().unwrap_or(ident);
    screen.ctx.data(|data| {
        data.get_temp::<egui::TextureHandle>(egui::Id::new(("vice-art", ident)))
            .is_some()
    })
}

#[test]
fn trickster_screenshot_loads_in_catalogue_and_wardrobe() {
    check_wardrobe_preview("54db90a5", "Trickster Sweatshirt (Sun Bleached Yellow)");
    check_wardrobe_preview("916e7de6", "Satin Slip Dress (Green Tartan Plaid)");
}

#[test]
fn variant_render_in_catalogue_and_inventory() {
    if crate::catalog::has_renders() {
        check_wardrobe_preview("86881a9b", "Vice City Narcos Jersey");
    }
}

#[test]
fn mixed_file_drop_requires_one_slot_choice_and_preserves_draft_on_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("story-without-extension");
    let bytes = include_bytes!("../fixtures/studio-wallet.jsav");
    std::fs::write(&path, bytes).unwrap();
    let mut screen = Screen::new();
    screen.size = vec2(800., 620.);
    for cancel in [true, false] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.size)),
            dropped_files: vec![
                egui::DroppedFile {
                    path: Some(tmp.path().join("noise")),
                    ..Default::default()
                },
                egui::DroppedFile {
                    path: Some(path.clone()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let _ = screen
            .ctx
            .run(input, |ctx| screen.app.update(ctx, &mut screen.frame));
        for _ in 0..100 {
            screen.paint(vec![]);
            if screen.labels.iter().any(|(s, _)| s == "Edit this slot") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(screen.app.draft.is_none());
        screen.click(|s| s == if cancel { "Cancel" } else { "Edit this slot" });
        assert!(screen.app.imports.is_none());
        assert_eq!(screen.app.draft.is_none(), cancel);
    }
    assert_eq!(screen.app.draft.unwrap().original, bytes);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

fn check_wardrobe_preview(garment: &str, label_prefix: &str) {
    let mut catalogue = Screen::new();
    catalogue.size = vec2(970., 850.);
    catalogue.app.page = Page::Catalogue;
    catalogue.app.category = "Clothing".into();
    catalogue.app.query = garment.into();
    catalogue.paint(Vec::new());
    assert!(preview_loaded(&catalogue, garment));
    let title = &crate::catalog::items().iter().find(|i| i.group == "Clothing" && i.id == garment).unwrap().title;
    catalogue.click(|label| label == title);
    // The pop-up settles once its picture is in.
    for _ in 0..3 {
        catalogue.paint(Vec::new());
    }
    // Local renders, bundled or in the previews folder, have no web source to link.
    let local = crate::catalog::stills::available(garment)
        || crate::catalog::items().iter().any(|item| item.group == "Clothing"
            && item.id == garment && crate::catalog::image_reference(item).1.is_empty());
    assert!(
        catalogue
            .labels
            .iter()
            .any(|(label, _)| label == if local {
                "Local render · Rockstar Games"
            } else { "Image source" })
    );

    let mut wardrobe = Screen::new();
    wardrobe.size = vec2(970., 850.);
    wardrobe.app.run_action(Action::Sample(Example::Wardrobe));
    let before = wardrobe.app.draft.as_ref().unwrap().save.bytes();
    assert!(wardrobe.app.page == Page::Wardrobe);
    wardrobe.click(|label| label == "Lucia");
    wardrobe.click(|label| label == "Clothing inventory");
    wardrobe.click(|label| label == "Add clothes");
    wardrobe.click(|label| label == "Search clothes or item ID");
    wardrobe.paint(vec![Event::Text(garment.into())]);
    wardrobe.click(|label| label.starts_with(label_prefix));
    assert!(preview_loaded(&wardrobe, garment));
    assert_eq!(wardrobe.app.draft.as_ref().unwrap().save.bytes(), before);
}

fn check_armory_preview(input: &std::path::Path, weapon: &str, name: &str) {
    let mut catalogue = Screen::new();
    catalogue.app.page = Page::Catalogue;
    catalogue.app.category = "Weapons".into();
    catalogue.app.query = weapon.into();
    catalogue.paint(Vec::new());
    assert!(preview_loaded(&catalogue, weapon));

    let mut armory = Screen::new();
    armory.app.run_action(Action::Open(input.to_path_buf()));
    let before = armory.app.draft.as_ref().unwrap().save.bytes();
    armory.click(|label| label == "Weaponsmith");
    armory.click(|label| label == "Jason");
    armory.click(|label| label == "Find a weapon");
    armory.paint(vec![Event::Text(name.into())]);
    for _ in 0..3 {
        armory.paint(Vec::new());
    }
    assert!(preview_loaded(&armory, weapon));
    assert!(
        armory
            .labels
            .iter()
            .any(|(label, _)| label == "Model reference")
    );
    assert_eq!(armory.app.draft.as_ref().unwrap().save.bytes(), before);
}

#[test]
fn xbox_backups_are_accessible_without_opening_a_story_slot() {
    let mut screen = Screen::new();
    screen.menu("Transfer", "Xbox transfer");
    assert_eq!(screen.app.page.name(), "Xbox transfer");
    assert!(screen.app.draft.is_none());
    for button in [
        "Choose Xbox save folder…",
        "Create backup ZIP…",
        "Open backup ZIP…",
        "Compare with selected folder",
        "Restore to new folder…",
    ] {
        assert!(
            screen.labels.iter().any(|(label, _)| label == button),
            "Missing {button}"
        );
    }
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn layer_studio_ui() {
    let mut s = Screen::new();
    s.size = vec2(1390., 2650.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("garage.jsav");
    let original = crate::garage::layer_studio_sample();
    std::fs::write(&path, &original).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    if !s
        .labels
        .iter()
        .any(|(t, _)| t.starts_with("Complete body layers"))
    {
        s.click(|t| t == "Dubsta");
    }
    s.click(|t| t=="Paint layers");
    s.click(|t| t.starts_with("Complete body layers"));
    let pick = |s: &mut Screen| {
        for _ in 0..3 {
            s.paint(vec![]);
        }
        let pos = s
            .labels
            .iter()
            .find(|(t, _)| t == "Customize layers")
            .unwrap()
            .1;
        s.press_at(pos);
    };
    pick(&mut s);
    assert!(s.app.pending().is_some());
    s.click(|t| t == "Discard layer preview");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
    pick(&mut s);
    s.paint(vec![]);
    s.click(|t| t == "Show derived colors and finishes · experimental");
    s.click(|t| t == "Name, code or item ID");
    s.paint(vec![Event::Text("sea_green".into())]);
    s.click(|t| t == "Jade");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
    s.click(|t| t == "Add layers and apply paint");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != original);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn compact_trial_saved_purchase_ui() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2690.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("paid.jsav");
    let initial = crate::garage::paid_glass_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    s.click(|t| t == "Penumbra");
    s.click(|t| t=="Window tint");
    assert!(s.labels.iter().any(|(t,_)|t.starts_with("Window tint") && t.contains("Fit saved purchase")));
    s.click(|t| t == "Review saved Cyan");
    s.paint(vec![]);
    assert!(
        s.labels
            .iter()
            .any(|(t, _)| t.starts_with("Keeps your original tint purchase"))
    );
    s.click(|t| t == "Apply film to draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != initial);
    assert!(s.app.pending().is_none());
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn painted_film_ui() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2690.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("painted.jsav");
    let initial = crate::garage::compact_trial_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in [
        "Garage",
        "Dominator",
        "Paint & glass studio",
        "Blue Hour",
        "Skip glass",
        "Review look",
        "Edit look",
        "Blue Hour",
        "Review film and look",
        "Test this film on a spare copy",
        "Edit look",
        "Review film and look",
        "Apply film and look",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    s.click(|t| t == "Test this film on a spare copy");
    s.click(|t| t == "Apply film and look");
    assert!(s.app.pending().is_none());
    let edited = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited != initial);
    s.click(|t| t=="Window tint");
    assert!(s.labels.iter().any(|(t,_)|t.starts_with("Window tint") && t.contains("Pink")));
    s.click(|t| t == "Remove test film");
    s.click(|t| t == "Remove film from draft");
    let paint = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(paint != edited && paint != initial);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == edited);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn fitted_look_copy_preview_and_discard_are_non_destructive() {
    let mut s = Screen::new();
    s.size = vec2(1280., 800.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("copied.jsav");
    let initial = crate::garage::tuned_film_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path.clone()));
    for label in ["Garage", "Dominator", "Copy fitted look", "Copy settings", "Chavos XS", "Use copied look"] {
        s.click(|t| t == label);
    }
    assert_eq!(s.app.pending(), Some("Garage"));
    assert!(s.labels.iter().any(|(t,_)| t == "Dark Smoke"));
    s.click(|t| t == "Discard look");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    assert!(std::fs::read(&path).unwrap() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn compact_trial_tuned_ui() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2690.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("tuned.jsav");
    let initial = crate::garage::tuned_film_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage", "Dominator"] {
        s.click(|t| t == label);
    }
    s.click(|t| t=="Window tint");
    s.click(|t| t == "Remove test film");
    s.click(|t| t == "Remove film from draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != initial);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn sampler_ui_swaps_base_and_highlights() {
    let mut s = Screen::new();
    s.size = vec2(1320., 2510.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("palette.jsav");
    let initial = crate::garage::restore_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in [
        "Garage",
        "Dominator",
        "Body shop",
        "Save history",
        "Sampler",
        "   Flamingo",
        "All highlights",
        "   Sky",
        "All bases",
        "Review sampled paint",
        "Discard review",
    ] {
        // Sample buttons have a swatch prefix. The fitted tiles repeat each name.
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    for label in ["Review sampled paint", "Apply paint to draft"] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != initial);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn paint_history_ui() {
    let mut s = Screen::new();
    s.size = vec2(1320., 2510.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("history.jsav");
    let initial = crate::garage::restore_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in [
        "Garage",
        "Dominator",
        "Body shop",
        "Restore layers",
        "Highlights only",
        "Apply paint to draft",
        "Save history",
        "Color only",
        "Discard review",
    ] {
        s.click(|t| t == label);
    }
    let changed = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(initial != changed);
    for label in ["Color only", "Apply paint to draft"] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == changed);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn restore_layers_ui() {
    let mut s = Screen::new();
    s.size = vec2(1320., 2510.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("restore.jsav");
    let initial = crate::garage::restore_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in [
        "Garage",
        "Dominator",
        "Body shop",
        "Restore layers",
        "Base only",
        "Discard review",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    for label in ["Highlights only", "Apply paint to draft"] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != initial);
    let painted = s.app.draft.as_ref().unwrap().save.bytes();
    for label in [
        "Choose a replacement finish",
        "Glitter",
        "Medium glitter · IOR 05",
        "Apply paint to draft",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != painted);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == painted);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn tint_recipe_clickthrough_keeps_source_and_undo() {
    let mut s = Screen::new();
    s.size = vec2(1340., 1960.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("mix.jsav");
    let initial = crate::garage::rsx_mix_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path.clone()));
    for label in ["Garage", "Itali RSX", "Window tint", "Mix panes", "Rear", "Cyan", "All panes", "Copy shades", "Discard mix"] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    for label in ["Use copied shades", "Swap front / rear", "Apply glass mix"] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != initial);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    assert!(std::fs::read(&path).unwrap() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_trial_ui() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2690.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("panes.jsav");
    let initial = crate::garage::compact_trial_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage", "Dominator"] {
        s.click(|t| t == label);
    }
    s.click(|t| t=="Window tint");
    s.click(|t| t=="Film shop");
    for label in [
        "Try editable panes",
        "Test on a spare copy",
        "Hauler",
        "Apply panes to draft",
        "Cancel pane review",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    for label in [
        "Try editable panes",
        "Hauler",
        "Test on a spare copy",
        "Apply panes to draft",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.pending().is_none());
    let edited = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited != initial);
    for label in ["Remove test panes", "Remove from draft", "Undo"] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == edited);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn compact_trial_ui() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2690.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("compact.jsav");
    let initial = crate::garage::compact_trial_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    s.click(|t| t == "Dominator");
    s.click(|t| t=="Window tint");
    s.click(|t| t=="Film shop");
    for label in [
        "Review compact film",
        "Compact · Dark Smoke",
        "Test a compact film on a spare copy",
        "Back to films",
        "Review compact film",
        "Compact · Dark Smoke",
        "Apply film to draft",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    s.click(|t| t == "Test a compact film on a spare copy");
    s.click(|t| t == "Apply film to draft");
    let edited = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited != initial);
    assert!(s.app.pending().is_none());
    s.click(|t| t == "Remove test film");
    s.click(|t| t == "Remove film from draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != edited);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == edited);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn glass_completion_confirm_new_fields() {
    let mut s = Screen::new();
    s.size = vec2(1380., 2770.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("profile.jsav");
    let initial = crate::garage::profile_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    s.click(|t| t == "Penumbra");
    s.paint(vec![]);
    assert!(
        s.labels
            .iter()
            .any(|(t, _)| t.starts_with("Editing Penumbra"))
    );
    s.click(|t| t=="Window tint");
    for label in [
        "Penumbra · Configuration BA9C9613",
        "Color pair",
        "Panes only",
        "Start from shop shades",
        "Film · Cyan",
        "Color pair",
        "Add matching purchase · Cyan",
        "Add missing panes on a spare copy",
        "Add panes and apply mix",
    ] {
        s.click(|t| t == label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
    s.click(|t| t == "Add two experimental profile fields");
    s.click(|t| t == "Add panes and apply mix");
    s.paint(vec![]);
    assert!(s.labels.iter().any(|(t, _)| t.starts_with("Window tint")
        && t.contains("Front Cyan 50%")
        && t.contains("Rear Cyan 50%")));
    assert!(s.app.pending().is_none());
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == initial);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn sequential_paint_ui() {
    let mut s = Screen::new();
    s.size = vec2(1330., 2230.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("garage.jsav");
    let original = crate::garage::layer_studio_sample();
    std::fs::write(&path, &original).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    if !s
        .labels
        .iter()
        .any(|(t, _)| t.starts_with("Complete body layers"))
    {
        s.click(|t| t == "Dubsta");
    }
    for label in [
        "Paint & glass studio",
        "Blue Hour",
        "Skip color",
        "Review look",
        "Apply look to draft",
    ] {
        s.click(|t| t == label);
    }
    let first = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(first != original);
    s.paint(vec![]);
    if !s.labels.iter().any(|(t, _)| t == "Pink Slip") {
        s.click(|t| t == "Paint & glass studio");
    }
    for label in [
        "Pink Slip",
        "Keep my Flip",
        "Review repair",
        "Apply repair and look",
    ] {
        s.click(|t| t == label);
    }
    assert!(
        s.labels
            .iter()
            .any(|(t, _)| t == "Finish and shop entry match")
    );
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == first);
    s.click(|t| t == "Test this repair on a spare copy");
    s.click(|t| t == "Apply repair and look");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != first);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == first);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn layer_look_ui() {
    let mut s = Screen::new();
    s.size = vec2(1330., 2200.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("garage.jsav");
    let original = crate::garage::layer_studio_sample();
    std::fs::write(&path, &original).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t| t == "Garage");
    if !s
        .labels
        .iter()
        .any(|(t, _)| t.starts_with("Complete body layers"))
    {
        s.click(|t| t == "Dubsta");
    }
    for label in [
        "Paint & glass studio",
        "Blue Hour",
        "Skip color",
        "Review look",
        "Edit look",
        "Blue Hour",
        "Review repair",
        "Apply repair and look",
    ] {
        s.click(|t| t == label);
    }
    for label in ["P1 color", "P1 highlight", "P2 color", "P2 highlight"] {
        assert!(s.labels.iter().any(|(t, _)| t == label), "{label}");
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
    s.click(|t| t == "Test this repair on a spare copy");
    s.click(|t| t == "Apply repair and look");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes() != original);
    s.click(|t| t == "Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes() == original);
}

impl Screen {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = Studio::new_with_arg(&cc, None);
        Self {
            app,
            ctx,
            frame: eframe::Frame::_new_kittest(),
            labels: Vec::new(),
            size: vec2(1340., 1450.),
            time: 0.0,
        }
    }

    fn paint(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let output = self
            .ctx
            .run(input, |ctx| self.app.update(ctx, &mut self.frame));
        self.labels.clear();
        for shape in output.shapes {
            if let Shape::Text(text) = shape.shape {
                // Large decorative vehicle and character titles repeat the clickable labels.
                if text.galley.job.sections.iter().any(|section|
                    matches!(&section.format.font_id.family, egui::FontFamily::Name(n) if n.as_ref()=="ocean")
                ) { continue; }
                let pos = text.visual_bounding_rect().center();
                if shape.clip_rect.contains(pos) {
                    self.labels.push((text.galley.text().to_owned(), pos));
                }
            }
        }
    }

    fn click(&mut self, matches: impl Fn(&str) -> bool) {
        // The first pass measures newly opened windows before their final placement.
        for _ in 0..3 {
            self.paint(Vec::new());
        }
        let positions: Vec<_> = self
            .labels
            .iter()
            .filter(|(s, _)| matches(s))
            .map(|(_, p)| *p)
            .collect();
        assert_eq!(
            positions.len(),
            1,
            "Expected a unique visible control, rendered labels: {:?}",
            self.labels
        );
        self.press_at(positions[0]);
    }
    /// Point at a group in the side menu, then pick a page from its panel.
    fn menu(&mut self, group: &str, page: &str) {
        for _ in 0..3 {
            self.paint(Vec::new());
        }
        let at = self.labels.iter().filter(|(s, p)| s == group && p.x < 112.).map(|l| l.1).next().expect("menu group");
        self.paint(vec![Event::PointerMoved(at)]);
        for _ in 0..8 {
            self.paint(Vec::new());
        }
        let at = self.labels.iter().filter(|(s, p)| s == page && p.x > 112. && p.x < 460.).map(|l| l.1).last()
            .unwrap_or_else(|| panic!("{page} is not in {group}: {:?}", self.labels));
        self.press_at(at);
        for _ in 0..4 {
            self.paint(Vec::new());
        }
    }
    /// Click a word on the page itself, not the one in the side menu.
    fn click_page(&mut self, text: &str) {
        for _ in 0..3 {
            self.paint(Vec::new());
        }
        let at = self.labels.iter().find(|(s, p)| s == text && p.x > 112.).unwrap_or_else(|| panic!("{text}: {:?}", self.labels)).1;
        self.press_at(at);
    }
    fn shows(&self, text: &str) -> bool {
        self.labels.iter().any(|(s, _)| s == text)
    }
    fn press_at(&mut self, pos: Pos2) {
        self.paint(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.paint(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.paint(Vec::new());
    }
}

#[test]
fn editor_pages_keep_independent_wheel_positions_and_new_drafts_start_at_top() {
    let mut screen = Screen::new();
    screen.size = vec2(970., 550.);
    screen.app.run_action(Action::Sample(Example::Wallet));
    screen.app.page = Page::Catalogue;
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    let visible = |s: &Screen, text: &str| {
        s.labels
            .iter()
            .any(|(name, pos)| name == text && pos.y > 100.)
    };
    assert!(visible(&screen, "Search name, category or item ID"));
    screen.paint(vec![
        Event::PointerMoved(pos2(640., 330.)),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -540.),
            modifiers: Modifiers::NONE,
        },
    ]);
    for _ in 0..8 {
        screen.paint(vec![]);
    }
    assert!(!visible(&screen, "Search name, category or item ID"));
    screen.menu("Characters", "Overview");
    assert!(visible(&screen, "Wallet sample"));
    screen.app.go_to(Page::Catalogue);
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(!visible(&screen, "Search name, category or item ID"));
    screen.app.run_action(Action::Sample(Example::Wallet));
    screen.app.page = Page::Catalogue;
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(visible(&screen, "Search name, category or item ID"));
}

#[test]
fn home_stage_previews_a_save_before_opening_exactly_that_one() {
    let dir = tempfile::tempdir().unwrap();
    let saves = dir.path().join("decryptedPS5saves");
    std::fs::create_dir(&saves).unwrap();
    let archive = saves.join("practice.zip");
    let bytes = include_bytes!("../fixtures/two-slot-outfits.zip");
    std::fs::write(&archive, bytes).unwrap();
    for (button, page) in [("Open this save", Page::Overview), ("Garage", Page::Garage)] {
        let mut screen = Screen::new();
        screen.size = vec2(1600., 960.);
        screen.app.transfer.use_test_archive(&archive);
        let wait = |screen: &mut Screen, text: &str| {
            for _ in 0..400 {
                screen.paint(vec![]);
                if screen.labels.iter().any(|(s, _)| s == text) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("{text} never appeared: {:?}", screen.labels);
        };
        // The newest manual save is on top. Another one only changes the preview.
        wait(&mut screen, "Latest manual   SARC0001");
        screen.click(|s| s == "00");
        wait(&mut screen, "Manual save   SARC0000");
        assert!(screen.app.draft.is_none());
        wait(&mut screen, button);
        screen.click(|s| s == button);
        let draft = screen.app.draft.as_ref().expect("the previewed save opened");
        assert_eq!(screen.app.source.as_ref().unwrap().package.slots[draft.slot].name, "SARC0000");
        assert!(screen.app.page == page);
    }
    assert_eq!(std::fs::read(&archive).unwrap(), bytes, "Home only reads the archive");
}

#[test]
fn home_art_dialog_changes_only_artwork() {
    let mut screen = Screen::new();
    screen.size = vec2(1200., 850.);
    screen.click(|s| s == "Customize");
    screen.click(|s| s == "Save cards");
    screen.click(|s| s == "Use Timeline photos on Latest");
    assert!(screen.app.home.prefer_slot_photo);
    assert!(
        screen
            .labels
            .iter()
            .any(|(s, _)| s == "Choose manual photo…")
    );
    screen.click(|s| s == "Reset autosave");
    screen.click(|s| s == "Shot guide");
    screen.paint(vec![]);
    let has = |s: &Screen, text: &str| s.labels.iter().any(|(label, _)| label == text);
    for label in ["Causeway at dusk", "Motel after rain", "Marina at sunrise"] {
        assert!(has(&screen, label));
    }
    assert!(!has(&screen, "Sketch idea"));
    screen.click(|s| s == "Style");
    screen.paint(vec![]);
    assert!(has(&screen, "Neon flicker"));
    screen.click(|s| s == "Neon flicker");
    screen.click(|s| s == "Sunset block");
    screen.paint(vec![]);
    assert!(!has(&screen, "Neon flicker"));
    assert!(!has(&screen, "Flyover"));
    screen.click(|s| s == "Hide first edit guide");
    screen.click(|s| s == "Motor club");
    screen.click(|s| s == "Done");
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(!has(&screen, "Your first edit"));
    assert!(has(&screen, "Motor club"));
    let sunset = screen.app.home.mark(&screen.ctx).unwrap().id();
    screen.click(|s| s == "Customize");
    screen.click(|s| s == "Motel neon");
    screen.paint(vec![]);
    assert!(has(&screen, "Neon flicker"));
    assert_ne!(sunset, screen.app.home.mark(&screen.ctx).unwrap().id());
    screen.click(|s| s == "Reload artwork");
    for _ in 0..3 {
        screen.paint(vec![]);
    }
    assert!(
        screen
            .labels
            .iter()
            .any(|(s, _)| s == "Cortez" || s == "Cover")
    );
    assert!(screen.app.draft.is_none() && screen.app.imports.is_none() && !screen.app.picking);
}

#[test]
fn home_backdrops_cycle_without_opening_a_save() {
    let mut screen = Screen::new();
    screen.size = vec2(1100., 740.);
    for _ in 0..4 {
        screen.paint(vec![]);
    }
    let has = |s: &Screen, name: &str| s.labels.iter().any(|(label, _)| label == name);
    let from_cover = has(&screen, "Cover");
    assert!(from_cover || has(&screen, "Cortez"));
    if from_cover {
        screen.click(|s| s == "›");
    }
    screen.click(|s| s == "›");
    screen.click(|s| s == "›");
    screen.paint(vec![]);
    assert!(has(&screen, "Motor club"));
    screen.click(|s| s == "‹");
    screen.paint(vec![]);
    assert!(has(&screen, "After hours"));
    assert!(screen.app.draft.is_none() && !screen.app.picking && screen.app.imports.is_none());
}

#[test]
fn home_guide_and_release_footer_are_visible_on_laptops() {
    for size in [vec2(800., 530.), vec2(1024., 680.), vec2(1280., 800.)] {
        let mut screen = Screen::new();
        screen.size = size;
        for compact in [false, true] {
            screen.app.icons_only = compact;
            for _ in 0..4 {
                screen.paint(vec![]);
            }
            for caption in [
                "Credits",
                BUILD_LABEL,
                "Drop a save or decrypted ZIP anywhere to start.",
                "Try a practice save",
            ] {
                assert!(
                    screen
                        .labels
                        .iter()
                        .any(|(s, p)| s == caption && p.y < size.y - 3.),
                    "Missing {caption} at {size:?} compact {compact}: {:?}",
                    screen.labels
                );
            }
            assert!(
                !screen
                    .labels
                    .iter()
                    .any(|(s, p)| p.x < 180. && (s == "Wardrobe" || s == "Completion"))
            );
        }
        screen.click(|s| s == "Try a practice save");
        assert!(
            screen.app.picking && screen.app.pending_source.as_ref().unwrap().sample,
            "size {size:?}, error {:?}, pointer {:?}",
            screen.app.error,
            screen
                .ctx
                .interaction_snapshot(|s| s.contains_pointer.clone())
        );
    }
}

#[test]
fn more_editors_and_guide_leave_the_active_draft_alone() {
    let mut screen = Screen::new();
    screen.size = vec2(1100., 740.);
    screen.app.run_action(Action::Sample(Example::Wallet));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.menu("World", "Stats");
    assert!(screen.app.page == Page::Stats);
    screen.menu("World", "Story");
    assert!(screen.app.page == Page::Completion);
    screen.click(|s| s == "Catalogue");
    assert!(screen.app.page == Page::Catalogue);
    screen.menu("Settings", "Quick guide");
    screen.click(|s| s == "Got it");
    assert!(!screen.app.guide_open && screen.app.page == Page::Catalogue);
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    let mut pages = Page::PINNED.to_vec();
    pages.push(Page::Settings);
    for (_, _, group) in Page::GROUPS {
        pages.extend_from_slice(group);
    }
    assert_eq!(pages.len(), Page::ALL.len());
    assert!(Page::ALL.iter().all(|page| pages.contains(page)));
}

#[cfg(windows)]
#[test]
fn opening_an_untested_client_asks_in_view_of_the_button() {
    let mut screen = Screen::new();
    screen.size = vec2(1280., 620.);
    screen.app.run_action(Action::Sample(Example::Wallet));
    screen.click(|s| s == "Transfer");
    screen.app.transfer.preview_untested();
    screen.paint(vec![]);
    screen.paint(vec![]);
    let (_, at) = screen.labels.iter().find(|(s, _)| s == "Open GarlicTransfer and remember").expect("prompt");
    assert!(at.y > 100. && at.y < 560., "{at:?}");
    screen.click(|s| s == "Cancel");
    assert!(!screen.app.transfer.asks_to_open());
}

#[cfg(windows)]
#[test]
fn ps5_page_shows_three_plain_steps_without_touching_the_draft() {
    let mut screen = Screen::new();
    screen.size = vec2(1280., 1500.);
    screen.app.run_action(Action::Sample(Example::Wallet));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| s == "Transfer");
    assert!(screen.app.page == Page::Transfer);
    screen.paint(vec![]);
    for title in ["Set up", "Get your saves", "Send back to your PS5"] {
        assert!(screen.labels.iter().any(|(s, _)| s == title), "{title}");
    }
    // A practice save cannot be sent; no send button is offered for it.
    assert!(!screen.labels.iter().any(|(s, _)| s == "Send to PS5"));
    screen.click(|s| s == "Manual tools");
    assert!(screen.labels.iter().any(|(s, _)| s.contains("Back to the PS5 steps")));
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
}

#[test]
fn compact_navigation_and_zoom_are_reachable() {
    let mut screen = Screen::new();
    screen.size = vec2(680., 555.);
    screen.click(|text| text == "Overview");
    screen.click(|text| text == "Garage");
    assert!(screen.app.page == Page::Garage);
    screen.click(|text| text == "View");
    screen.click(|text| text == "Zoom In");
    assert!(screen.ctx.zoom_factor() > 1.);
    assert!(
        screen
            .labels
            .iter()
            .any(|(text, p)| text == "Open save…" && p.y < 80.)
    );
}

#[test]
fn compact_two_slot_toolbar_keeps_actions_clear_of_the_slot_identity() {
    let mut screen = Screen::new();
    screen.app.run_action(Action::Sample(Example::Set));
    let source = screen.app.pending_source.take().unwrap();
    let draft = Draft::load(&source, 0).unwrap();
    screen.app.picking = false;
    screen.app.source = Some(source);
    screen.app.use_draft(draft);
    for width in [490., 640., 790., 1280.] {
        screen.size = vec2(width, 640.);
        for _ in 0..3 {
            screen.paint(vec![]);
        }
        let point = |name: &str| {
            screen
                .labels
                .iter()
                .find(|(text, _)| text == name || (name == "View" && text == "Tools"))
                .unwrap()
                .1
        };
        let open = point("Open save…");
        let slots = point(if width < 600. {
            "Slots…"
        } else {
            "Choose slot…"
        });
        let view = point("View");
        assert!(slots.x < open.x && open.x < width - 15.);
        // The full menu keeps View at the far right, small windows keep it on the left.
        assert!(if width >= 900. { open.x < view.x } else { view.y < slots.y - 20. || view.x < slots.x });
        let identity = screen
            .labels
            .iter()
            .find(|(text, _)| text.starts_with("/   "));
        assert!(identity.is_none_or(|(_, pos)| pos.x < view.x.min(slots.x)));
    }
}

#[test]
fn transmission_upgrade_can_be_reviewed_before_applying_to_the_draft() {
    let mut screen = Screen::new();
    screen.app.run_action(Action::Sample(Example::Garage));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|text| text == "Performance");
    screen.click(|text| text == "Upgrade to Level 3");
    assert_eq!(screen.app.pending(), Some("Garage"));
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    screen.click(|text| text == "Discard upgrade");
    assert!(screen.app.pending().is_none());
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    screen.click(|text| text == "Upgrade to Level 3");
    screen.click(|text| text == "Apply upgrade to draft");
    assert!(screen.app.pending().is_none());
    assert_ne!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    screen.click(|text| text == "Undo");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
}

#[test]
fn kodak_pendant_shortcut_stages_one_item_for_each_fit_and_undoes() {
    for jason in [true, false] {
        let mut screen = Screen::new();
        screen.size = vec2(1190., 2090.);
        screen.app.run_action(Action::Sample(Example::Wardrobe));
        let original = screen.app.draft.as_ref().unwrap().save.bytes();
        if jason {
            screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
        }
        screen.click(|s| s == "Build outfit");
        screen.click(|s| s == "NPC jewelry");
        screen.click(|s| s == "Find Kodak’s chain");
        if !jason {
            assert!(!screen.labels.iter().any(|(s, _)| s == "Add to outfit"));
            screen.click(|s| s == "Other body fit");
        }
        screen.click(|s| s == "Add to outfit");
        assert_eq!(screen.app.pending(), Some("Wardrobe"));
        screen.click(|s| s == "Apply outfit to draft");
        assert!(screen.app.draft.as_ref().unwrap().save.bytes() != original);
        screen.click(|s| s == "Undo");
        assert!(screen.app.draft.as_ref().unwrap().save.bytes() == original);
    }
}

#[test]
fn npc_trousers_picker_stages_one_item_and_undoes() {
    for (query, id, individual) in [
        ("duke", "4928BA55", false),
        ("boobie", "ADDC063D", false),
        ("duke pants", "4928BA55", true),
        ("boobie 0xaddc063d", "ADDC063D", true),
    ] {
        let mut screen = Screen::new();
        screen.size = vec2(1190., 2090.);
        screen.app.run_action(Action::Sample(Example::Wardrobe));
        let original = screen.app.draft.as_ref().unwrap().save.bytes();
        assert!(screen.app.page == Page::Wardrobe);
        screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
        screen.click(|s| s == "Build outfit");
        screen.click(|s| s == "NPC clothing");
        if individual {
            screen.click(|s| s == "Individual pieces");
        }
        screen.click(|s| s == "Search NPC, garment name, or ID");
        screen.paint(vec![Event::Text(query.into())]);
        for _ in 0..4 {
            screen.paint(Vec::new());
        }
        let name = if id == "4928BA55" {
            "Dook’s dark-blue loose-fit jeans"
        } else {
            "Boobie’s black loose-fit jeans"
        };
        if individual {
            let card = screen.labels.iter().find(|(s, _)| s == name).expect("pants card").1;
            screen.press_at(card);
            screen.click(|s| s == "Add to outfit");
        } else {
            let y = screen.labels.iter().find(|(s, _)| s == name).expect("pants name").1.y;
            let pos = screen.labels.iter()
                .filter(|(s, _)| s == "Test piece")
                .min_by(|a,b| (a.1.y - y).abs().total_cmp(&(b.1.y - y).abs()))
                .expect("outfit piece control").1;
            screen.press_at(pos);
        }
        assert!(screen.labels.iter().any(|(s,_)| s.contains(&format!("Staged {name}"))), "wrong piece for {query}");
        assert_eq!(screen.app.pending(), Some("Wardrobe"));
        assert!(screen.app.draft.as_ref().unwrap().save.bytes() == original);
        screen.click(|s| s == "Apply outfit to draft");
        assert!(screen.app.draft.as_ref().unwrap().save.bytes() != original);
        screen.click(|s| s == "Undo");
        assert!(screen.app.draft.as_ref().unwrap().save.bytes() == original);
    }
}

#[test]
fn selected_outfit_controls_stage_apply_export_and_reopen() {
    let mut screen = Screen::new();
    screen.click(|s| s == "Two-slot outfit set");
    assert!(screen.app.picking);
    let time = Local
        .timestamp_opt(TARGET, 0)
        .unwrap()
        .format("%b %-d, %Y · %H:%M")
        .to_string();
    // Both slots are the same mission, one minute apart.
    screen.paint(vec![]);
    assert_eq!(screen.labels.iter().filter(|(s, _)| s == "Caught Slipping").count(), 2);
    screen.click(|s| s.starts_with(&time));
    let draft = screen.app.draft.as_ref().expect("slot chosen in the UI");
    let src = screen.app.source.as_ref().unwrap();
    let target = &src.package.slots[draft.slot];
    assert_eq!(target.timestamp, Some(TARGET));
    let other = src
        .package
        .slots
        .iter()
        .position(|s| s.timestamp == Some(TARGET + 60))
        .unwrap();
    let later_bytes = src.package.read_slot(other).unwrap();
    let before_bytes = draft.save.bytes();

    screen.menu("Characters", "Wardrobe");
    screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
    screen.click(|s| s == "Browse presets");
    screen.click(|s| s.starts_with("Stage Mascot "));
    assert_eq!(screen.app.pending(), Some("Wardrobe"));
    assert_eq!(
        screen.app.draft.as_ref().unwrap().save.bytes(),
        before_bytes,
        "staging wrote to the story draft"
    );
    screen.click(|s| s == "Apply outfit to draft");
    assert!(screen.app.pending().is_none());
    let draft = screen.app.draft.as_ref().unwrap();
    assert!(draft.needs_export && draft.can_undo());
    assert_ne!(draft.save.bytes(), before_bytes);
    let edited = draft.save.bytes();

    // Supply the result of the OS file picker directly so no desktop window is opened.
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("selected-outfit.zip");
    screen.app.export_to(true, output.clone());
    assert!(screen.app.error.is_none(), "{:?}", screen.app.error);
    assert!(!screen.app.draft.as_ref().unwrap().needs_export);
    let exported = Package::open(&output).unwrap();
    assert_eq!(exported.slots.len(), 1);
    assert_eq!(exported.slots[0].timestamp, Some(TARGET));
    assert_eq!(exported.read_slot(0).unwrap(), edited);

    let before = Save::load(&before_bytes)
        .unwrap()
        .section_json(0x9653b39d)
        .unwrap();
    let after = Save::load(&exported.read_slot(0).unwrap())
        .unwrap()
        .section_json(0x9653b39d)
        .unwrap();
    let players = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
    let mut expected = before.clone();
    let jason = expected
        .pointer_mut(players)
        .unwrap()
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["$key"] == "0x072b3ff4")
        .unwrap();
    let after_jason = after
        .pointer(players)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["$key"] == "0x072b3ff4")
        .unwrap();
    let old_outfits = jason["$0x05d6ce7c"].as_array_mut().unwrap();
    let new_outfits = after_jason["$0x05d6ce7c"].as_array().unwrap();
    let changed: Vec<_> = old_outfits
        .iter()
        .zip(new_outfits)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(changed.len(), 1);
    let outfit = &new_outfits[changed[0]];
    assert_eq!(outfit["$0xce95106e"]["$data"], "0x3cb9fd4b");
    let actual: Vec<_> = outfit["$0xfb5bb20d"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["$0x65121749"]["$data"].as_str().unwrap(),
                v["$0x3eaddcd7"]["$data"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        actual,
        [
            ("0xb6f2da7a", "0x44e21c90"),
            ("0xecd49679", "0x44e21c90"),
            ("0x6df7e091", "0x44e21c90"),
            ("0x37d14207", "0x1e2f0834"),
            ("0x918a3c27", "0x44e21c90"),
        ]
    );
    old_outfits[changed[0]] = outfit.clone();
    assert_eq!(
        after, expected,
        "other outfits or character records changed"
    );
    let src = screen.app.source.as_ref().unwrap();
    assert_eq!(src.package.read_slot(other).unwrap(), later_bytes);
    assert_eq!(
        src.package
            .read_slot(screen.app.draft.as_ref().unwrap().slot)
            .unwrap(),
        before_bytes
    );
}

#[test]
fn completion_sample_radio_accessible_through_editor_and_undo() {
    let mut screen = Screen::new();
    screen.app.run_action(Action::Sample(Example::Completion));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| s == "Radio");
    screen.click(|s| s == "Unlock music");
    assert_ne!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    screen.menu("Transfer", "Save data");
    screen.click(|s| s == "Edited sections only");
    screen.paint(Vec::new());
    assert!(screen.labels.iter().any(|(s, _)| s.contains("1ed95b5e")));
    screen.click(|s| s == "Undo");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
}

#[test]
fn closet_matches_filter_and_open_player_versions() {
    let mut screen=Screen::new();
    screen.size=vec2(1190.,1080.);
    screen.app.run_action(Action::Sample(Example::Wardrobe));
    let original=screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
    screen.click(|s|s=="Clothing inventory");
    screen.click(|s|s=="NPC pieces");
    screen.click(|s|s=="Exact matches");
    screen.click(|s|s=="Player styles");
    assert!(screen.app.draft.as_ref().unwrap().save.bytes()==original);
    // The list is sorted by name, so the first piece with player versions can be on a later page.
    for _ in 0..200 {
        for _ in 0..3 { screen.paint(Vec::new()); }
        if screen.labels.iter().any(|(s,_)|s.starts_with("Player versions (")) { break; }
        screen.click(|s|s=="Next");
    }
    for label in ["Player versions (","Review player version","Confirm inventory record"] {
        assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
        for _ in 0..3 { screen.paint(Vec::new()); }
        let pos=screen.labels.iter().find(|(s,_)|s.starts_with(label)).expect(label).1;
        screen.press_at(pos);
    }
    assert_ne!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
    screen.click(|s|s=="Undo");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
}

#[test]
fn npc_inventory_marks_invisible_records_and_requires_explicit_trial(){
    let mut screen = Screen::new();
    screen.size=vec2(1190.,1080.);
    screen.app.run_action(Action::Sample(Example::Wardrobe));
    let original=screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
    screen.click(|s|s=="Clothing inventory");
    screen.click(|s|s=="NPC pieces");
    screen.click(|s|s=="Kodak’s pendant");
    assert!(screen.labels.iter().any(|(s,_)|s=="Test inventory record"));
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
    screen.click(|s|s=="Test inventory record");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
    screen.click(|s|s=="Confirm test record");
    assert_ne!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
    screen.click(|s|s=="Undo");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(),original);
}

#[test]
fn npc_alternatives_stay_in_the_player_catalogue_without_changing_a_save(){
    let mut screen = Screen::new();
    screen.size=vec2(1050.,940.);
    screen.app.run_action(Action::Sample(Example::Wardrobe));
    let original=screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| matches!(s, "Jason" | "Switch to Jason"));
    screen.click(|s|s=="Clothing inventory");
    screen.click(|s|s=="NPC pieces");
    screen.click(|s|s=="Kodak’s pendant");
    screen.click(|s|s=="Find alternatives");
    for _ in 0..3{screen.paint(vec![]);}
    assert!(screen.labels.iter().any(|(s,_)|s.contains("Player alternatives")));
    assert!(!screen.labels.iter().any(|(s,_)|s=="Test inventory record"));
    screen.click(|s|s=="Show all slots");
    assert!(screen.app.draft.as_ref().unwrap().save.bytes()==original);
}

#[test]
fn the_gunsmith_stages_a_part_and_undo_brings_it_back() {
    let mut screen = Screen::new();
    screen.app.run_action(Action::Sample(Example::Armory));
    let bytes = |screen: &Screen| screen.app.draft.as_ref().unwrap().save.bytes();
    let before = bytes(&screen);
    let shows = |screen: &Screen, text: &str| screen.labels.iter().any(|(label, _)| label == text);
    for _ in 0..4 {
        screen.paint(Vec::new());
    }
    for text in ["Lucia", "Jason", "Weapon loadout", "Ammunition", "Throwables", "Ammo", "Add a weapon", "Equipped only", "Find a weapon", "Parts", "Kit finish", "Loadout", "Spares"] {
        assert!(shows(&screen, text), "{text} is missing from the gunsmith");
    }
    screen.click(|text| text == "Modern Wood");
    assert!(shows(&screen, "Review weapon appearance"));
    assert_eq!(bytes(&screen), before, "a staged part must not touch the save");
    screen.click(|text| text == "Discard selection");
    assert_eq!(bytes(&screen), before);
    screen.click(|text| text == "Modern Wood");
    screen.click(|text| text == "Apply part material");
    let edited = bytes(&screen);
    assert_ne!(edited, before);
    screen.click(|text| text == "Undo");
    assert_eq!(bytes(&screen), before);

    // The other pages and the rack only move around.
    for text in ["Kit finish", "Loadout", "Spares", "Kozlov KZ-59", "Ammo", "Throwables", "Weapon loadout", "Add a weapon"] {
        screen.click(|label| label == text);
    }
    assert!(shows(&screen, "Build it"));
    assert_eq!(bytes(&screen), before);
}

/// The way a player gets there: Garage, Elsewhere, the car, the button.
#[test]
#[ignore = "local story slots"]
fn story_slot_damaged_cars_are_repaired_from_the_garage_page() {
    let only = std::env::var("VICE_REHEARSE").unwrap_or_default();
    for (name, save) in crate::character::physique_story_slots().into_iter().filter(|(n, _)| n.contains(&only)) {
        let worn = crate::garage::rehearse_elsewhere(&save);
        println!("{name}: {worn:?}");
        let Some((title, plate, _)) = worn.first() else { continue };
        for size in [vec2(1920., 1080.), vec2(1280., 800.), vec2(1000., 700.)] {
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("slot.jsav");
            std::fs::write(&path, save.bytes()).unwrap();
            let mut s = Screen::new();
            s.size = size;
            s.app.run_action(Action::Open(path));
            s.app.page = Page::Garage;
            s.click(|t| t == "Elsewhere");
            // The name shows twice when the car is already the chosen one.
            let card = s.labels.iter().filter(|(l, _)| l == title).map(|l| l.1).max_by(|a, b| a.y.total_cmp(&b.y));
            s.press_at(card.unwrap_or_else(|| panic!("{name} {size:?}: {title} {plate} is not listed")));
            s.click(|t| t == "Repair and wash");
            let after = &s.app.draft.as_ref().unwrap().save;
            assert_eq!(crate::garage::rehearse_elsewhere(after).len() + 1, worn.len(), "{name} {size:?}");
            s.click(|t| t == "Undo");
            assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), save.bytes(), "{name} {size:?} undo");
        }
    }
}

/// What the Performance and Parts pages offer for the first parked car.
#[test]
#[ignore = "local story slots"]
fn story_slot_engine_choices_on_the_garage_page() {
    let only = std::env::var("VICE_REHEARSE").unwrap_or_default();
    for (name, save) in crate::character::physique_story_slots().into_iter().filter(|(n, _)| n.contains(&only)) {
        println!("engine {name}: {:?}", crate::garage::rehearse_engines(&save));
    }
}

#[test]
fn the_side_menu_opens_under_the_pointer_and_folds_away_again() {
    for size in [vec2(920., 560.), vec2(1280., 800.), vec2(1920., 1080.)] {
        let mut s = Screen::new();
        s.size = size;
        for _ in 0..4 {
            s.paint(vec![]);
        }
        // Without a save there is nothing to edit, so no editors.
        for (group, there) in [("Saves", true), ("Catalogue", true), ("Transfer", true), ("Settings", true), ("Characters", false), ("Garage", false)] {
            assert_eq!(s.shows(group), there, "{group} at {size:?}");
        }
        s.app.run_action(Action::Sample(Example::Garage));
        let before = s.app.draft.as_ref().unwrap().save.bytes();
        for _ in 0..8 {
            s.paint(vec![]);
        }
        let at = s.labels.iter().find(|(t, p)| t == "World" && p.x < 112.).unwrap().1;
        s.paint(vec![Event::PointerMoved(at)]);
        assert!(!s.shows("Time & map"), "a passing pointer opens nothing");
        for _ in 0..8 {
            s.paint(vec![]);
        }
        assert!(s.shows("Time & map") && s.app.page == Page::Garage);
        s.paint(vec![Event::PointerMoved(pos2(size.x - 40., size.y * 0.6))]);
        for _ in 0..10 {
            s.paint(vec![]);
        }
        assert!(!s.shows("Time & map"));
        s.menu("Garage", "Performance");
        assert!(s.app.page == Page::Garage && s.shows("Speed"), "{size:?}");
        s.menu("Characters", "Pockets");
        assert!(s.app.page == Page::Pockets);
        assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), before);
        // Home closes the save. Nothing was edited, so it doesn't ask.
        s.menu("Saves", "Home");
        assert!(s.app.draft.is_none() && s.app.page == Page::Overview);
    }
}

#[test]
fn the_menu_waits_for_a_pending_edit_and_home_asks_about_unsaved_work() {
    let mut s = Screen::new();
    s.size = vec2(1280., 800.);
    s.app.run_action(Action::Sample(Example::Garage));
    s.click(|t| t == "Blue Hour");
    assert_eq!(s.app.pending(), Some("Garage"));
    s.menu("World", "Stats");
    assert!(s.app.page == Page::Garage && s.app.error.is_some());
    s.app.error = None;
    s.click(|t| t == "Discard look");
    s.app.draft.as_mut().unwrap().save.set_cash("Lucia", 77).or_else(|_| s.app.draft.as_mut().unwrap().restore_original()).ok();
    s.app.draft.as_mut().unwrap().needs_export = true;
    s.menu("Saves", "Home");
    assert!(s.app.draft.is_some() && matches!(s.app.confirm, Some(Action::Home)));
}

#[test]
fn the_list_of_changes_steps_back_and_restores_the_original() {
    let mut s = Screen::new();
    s.size = vec2(1280., 800.);
    s.app.run_action(Action::Sample(Example::Wallet));
    let bytes = |s: &Screen| s.app.draft.as_ref().unwrap().save.bytes();
    let original = bytes(&s);
    let who = s.app.who.clone();
    let mut states = vec![];
    for (n, cash) in [11, 22, 33].into_iter().enumerate() {
        let d = s.app.draft.as_mut().unwrap();
        d.save.set_cash(&who, cash).unwrap();
        d.changed_as("Overview", format!("Cash {n}"));
        states.push(bytes(&s));
    }
    s.click(|t| t == "3 changes");
    for text in ["Your changes", "Cash 0", "Cash 1", "Cash 2", "Latest"] {
        assert!(s.shows(text), "{text}");
    }
    let first = s.labels.iter().filter(|(t, _)| t == "Go back here").map(|l| l.1).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    s.press_at(first);
    assert_eq!(bytes(&s), states[0]);
    assert!(s.app.draft.as_ref().unwrap().count() == 1);
    s.click(|t| t == "1 change");
    s.click(|t| t == "Back to the original");
    assert_eq!(bytes(&s), original);
    assert!(!s.app.draft.as_ref().unwrap().needs_export);
    s.click(|t| t == "Undo");
    assert_eq!(bytes(&s), states[0]);
    s.click(|t| t == "Undo");
    assert_eq!(bytes(&s), original);
    assert!(!s.shows("1 change"));
}

#[test]
fn an_empty_outfit_slot_filters_the_closet() {
    let mut s = Screen::new();
    s.size = vec2(1536., 864.);
    s.app.run_action(Action::Sample(Example::Wardrobe));
    let before = s.app.draft.as_ref().unwrap().save.bytes();
    s.click_page("Catalogue");
    s.click(|t| t == "Hats");
    s.paint(vec![]);
    assert!(s.labels.iter().filter(|(t, p)| p.x > 900. && (t.contains("Hat") || t.contains("Cap") || t.contains("Mask") || t.contains("Beanie") || t.contains("Bandana"))).count() > 2, "{:?}", s.labels);
    assert_eq!(s.app.draft.as_ref().unwrap().save.bytes(), before);
}

#[test]
fn an_edit_is_listed_by_what_it_changed() {
    let mut s = Screen::new();
    s.app.run_action(Action::Sample(Example::Garage));
    s.menu("Garage", "Performance");
    s.click(|t| t == "Fit turbo kit");
    s.click(|t| t == "Apply upgrade to draft");
    let last = |s: &Screen| s.app.draft.as_ref().unwrap().steps().last().map(|(p, w)| (p, w.to_owned()));
    assert_eq!(last(&s), Some(("Garage", "Chavos XS · Performance".to_owned())));
    s.app.run_action(Action::Sample(Example::Completion));
    s.click(|t| t == "Radio");
    s.click(|t| t == "Unlock music");
    assert_eq!(last(&s), Some(("Completion", "Radio".to_owned())));
}

#[test]
fn pop_ups_open_at_their_full_size() {
    for (open, title) in [("Customize", "Customize Home"), ("Credits", "VIce Studio"), ("Search", "Quick actions")] {
        let mut screen = Screen::new();
        screen.size = vec2(1200., 850.);
        screen.click(|s| s == open);
        let mut at = vec![];
        for _ in 0..12 {
            screen.paint(vec![]);
            at.push(screen.labels.iter().find(|(s, _)| s == title).expect("title").1.y);
        }
        // Pictures may settle in the first two frames.
        assert!(at[2..].iter().all(|y| (y - at[11]).abs() < 1.), "{open}: {at:?}");
        assert!((at[0] - at[11]).abs() < 30., "{open}: {at:?}");
    }
}

#[test]
fn slot_picker_takes_the_arrow_keys_and_enter() {
    let mut screen = Screen::new();
    screen.click(|s| s == "Two-slot outfit set");
    assert!(screen.app.picking);
    screen.paint(vec![]);
    for key in [egui::Key::ArrowDown, egui::Key::Enter] {
        screen.paint(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        screen.paint(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
    }
    // The newest save is first, so one step down is the earlier one.
    let slot = screen.app.draft.as_ref().expect("opened").slot;
    assert_eq!(screen.app.source.as_ref().unwrap().package.slots[slot].timestamp, Some(TARGET));
}

#[cfg(windows)]
#[test]
fn settings_offers_updates_and_nothing_starts_by_itself() {
    let mut s = Screen::new();
    s.size = vec2(1280., 1400.);
    s.app.page = Page::Settings;
    for _ in 0..3 {
        s.paint(vec![]);
    }
    assert!(s.labels.iter().any(|(t, _)| t == "Check for update"));
    assert!(!s.labels.iter().any(|(t, _)| t == "Asking GitHub" || t.starts_with("Download ") || t.starts_with("Go back to")));
}
