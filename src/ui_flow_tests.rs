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
    let exposed = |s: &Screen| s.labels.iter().any(|(text, _)| text.contains("ExamplePrivateFolder") || text.contains("PersonalFileName"));
    for _ in 0..3 { screen.paint(vec![]); }
    assert!(!exposed(&screen));
    screen.click(|text| text == "Privacy mode");
    assert!(exposed(&screen));
    screen.click(|text| text == "Privacy mode");
    assert!(!exposed(&screen));
    screen.app.page = Page::Transfer;
    for _ in 0..3 { screen.paint(vec![]); }
    assert!(!exposed(&screen));
    assert_eq!(screen.app.transfer.home_archives(), &[zip]);
}

#[test]
fn task_search_routes_to_editor() {
    for (query, page) in [("window tint", Page::Garage), ("npc swap", Page::Appearance),
        ("kodak", Page::Appearance), ("1010 grotti", Page::Completion),
        ("relationship", Page::Character), ("xbox restore", Page::XboxBackups)] {
        let terms: Vec<_> = query.split_whitespace().map(str::to_owned).collect();
        assert!(page.matches(&terms), "{query}");
    }
    assert!(Page::ALL.iter().all(|page| !page.guide().0.is_empty()));
}

#[test]
fn focus_mode_switches_without_changing_the_draft() {
    let mut s=Screen::new();
    s.app.run_action(Action::Sample(Example::Garage));
    let before=s.app.draft.as_ref().unwrap().save.bytes();
    s.click(|t|t=="View");
    s.click(|t|t=="Focus mode");
    s.paint(vec![]);
    assert!(studio_ui::focus_mode(&s.ctx));
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==before);
}

#[test]
fn quick_search_opens_a_completion_tab_without_editing() {
    let mut s = Screen::new();
    s.app.run_action(Action::Sample(Example::Completion));
    let initial = s.app.draft.as_ref().unwrap().save.bytes();
    for (query, expected) in [("radio", "Unlock music"), ("1010", "Missed events · 1010 × Grotti"),
        ("robbery", "Robbery progress"), ("cards","Collectible cards"), ("phone","Phone customization")] {
        s.app.command_query = query.into();
        s.app.open_search_result(Page::Completion);
        s.paint(vec![]);
        assert!(s.labels.iter().any(|(s,_)|s == expected), "{query}");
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
    check_wardrobe_preview("86881a9b", "Vice City Narcos Jersey");
}

#[test]
fn mixed_file_drop_requires_one_slot_choice_and_preserves_draft_on_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("story-without-extension");
    let bytes = include_bytes!("../fixtures/wallet-story.jsav");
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
    catalogue.click(|label| label == "View details  ›");
    assert!(
        catalogue
            .labels
            .iter()
            .any(|(label, _)| label == "Image source")
    );

    let mut wardrobe = Screen::new();
    wardrobe.size = vec2(970., 850.);
    wardrobe.app.run_action(Action::Sample(Example::Wardrobe));
    let before = wardrobe.app.draft.as_ref().unwrap().save.bytes();
    assert!(wardrobe.app.page == Page::Wardrobe);
    wardrobe.click(|label| label == "Lucia");
    wardrobe.click(|label| label == "Clothing inventory");
    wardrobe.click(|label| label == "Add clothing");
    wardrobe.click(|label| label == "Search garments or item IDs");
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
    armory.click(|label| label == "Armory");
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
    screen.click(|text| text == "Xbox backups");
    assert_eq!(screen.app.page.name(), "Xbox backups");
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

#[test]
fn layer_studio_ui() {
    let mut s=Screen::new();
    s.size=vec2(1390.,2650.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("garage.jsav");
    let original=crate::garage::layer_studio_sample();
    std::fs::write(&path,&original).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t|t=="Garage");
    if !s.labels.iter().any(|(t,_)|t.starts_with("Complete body layers")) {
        s.click(|t|t=="Dubsta");
    }
    s.click(|t|t.starts_with("Complete body layers"));
    let pick=|s:&mut Screen| {
        for _ in 0..3 {s.paint(vec![]);}
        let pos=s.labels.iter().find(|(t,_)|t=="Customize layers").unwrap().1;
        s.press_at(pos);
    };
    pick(&mut s);
    assert!(s.app.pending().is_some());
    s.click(|t|t=="Discard layer preview");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==original);
    pick(&mut s);
    s.click(|t|t=="Show derived colors and finishes · experimental");
    s.click(|t|t=="Name, code or item ID");
    s.paint(vec![Event::Text("sea_green".into())]);
    s.click(|t|t=="Jade **");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==original);
    s.click(|t|t=="Add layers and apply paint");
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=original);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==original);
}

#[test]
fn compact_trial_saved_purchase_ui(){
    let mut s=Screen::new();
    s.size=vec2(1380.,2690.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("paid.jsav");
    let initial=crate::garage::paid_glass_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t|t=="Garage");
    s.click(|t|t=="Penumbra");
    s.click(|t|t.starts_with("Window tint")&&t.contains("Fit saved purchase"));
    s.click(|t|t=="Review saved Cyan");
    s.paint(vec![]);
    assert!(s.labels.iter().any(|(t,_)|t.starts_with("Keeps your original tint purchase")));
    s.click(|t|t=="Apply film to draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=initial);
    assert!(s.app.pending().is_none());
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn painted_film_ui(){
    let mut s=Screen::new();
    s.size=vec2(1380.,2690.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("painted.jsav");
    let initial=crate::garage::compact_trial_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator","Paint & glass studio","Blue Hour","Skip glass","Review look",
        "Edit look","Blue Hour","Review film and look","Test this film on a spare copy",
        "Edit look","Review film and look","Apply film and look"]{s.click(|t|t==label);}
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    s.click(|t|t=="Test this film on a spare copy");
    s.click(|t|t=="Apply film and look");
    assert!(s.app.pending().is_none());
    let edited=s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited!=initial);
    s.click(|t|t.starts_with("Window tint")&&t.contains("Pink"));
    s.click(|t|t=="Remove test film");
    s.click(|t|t=="Remove film from draft");
    let paint=s.app.draft.as_ref().unwrap().save.bytes();
    assert!(paint!=edited && paint!=initial);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==edited);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn compact_trial_tuned_ui(){
    let mut s=Screen::new();
    s.size=vec2(1380.,2690.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("tuned.jsav");
    let initial=crate::garage::tuned_film_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator"] {s.click(|t|t==label);}
    s.click(|t|t.starts_with("Window tint"));
    s.click(|t|t=="Remove test film");
    s.click(|t|t=="Remove film from draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=initial);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn sampler_ui_swaps_base_and_highlights() {
    let mut s = Screen::new();
    s.size = vec2(1320., 2510.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("palette.jsav");
    let initial = crate::garage::restore_sample();
    std::fs::write(&path, &initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator","Body shop","Save history","Sampler",
        "   Flamingo","All highlights","   Sky","All bases","Review sampled paint","Discard review"] {
        // Sample buttons have a swatch prefix. The fitted tiles repeat each name.
        s.click(|t|t==label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    for label in ["Review sampled paint","Apply paint to draft"] {
        s.click(|t|t==label);
    }
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=initial);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn paint_history_ui(){
    let mut s=Screen::new();
    s.size=vec2(1320.,2510.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("history.jsav");
    let initial=crate::garage::restore_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator","Body shop","Restore layers","Highlights only","Apply paint to draft","Save history","Color only","Discard review"]{
        s.click(|t|t==label);
    }
    let changed=s.app.draft.as_ref().unwrap().save.bytes();
    assert!(initial!=changed);
    for label in ["Color only","Apply paint to draft"]{s.click(|t|t==label);}
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==changed);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn restore_layers_ui(){
    let mut s=Screen::new();
    s.size=vec2(1320.,2510.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("restore.jsav");
    let initial=crate::garage::restore_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator","Body shop","Restore layers","Base only","Discard review"]{
        s.click(|t|t==label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    for label in ["Highlights only","Apply paint to draft"]{s.click(|t|t==label);}
    assert!(s.app.pending().is_none());
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=initial);
    let painted=s.app.draft.as_ref().unwrap().save.bytes();
    for label in ["Choose a replacement finish","Glitter","Medium glitter · IOR 05","Apply paint to draft"]{s.click(|t|t==label);}
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=painted);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==painted);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn glass_trial_ui(){
    let mut s=Screen::new();
    s.size=vec2(1380.,2690.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("panes.jsav");
    let initial=crate::garage::compact_trial_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    for label in ["Garage","Dominator"]{s.click(|t|t==label);}
    s.click(|t|t.starts_with("Window tint"));
    for label in ["Try editable panes","Test on a spare copy","Hauler","Apply panes to draft","Cancel pane review"]{s.click(|t|t==label);}
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    for label in ["Try editable panes","Hauler","Test on a spare copy","Apply panes to draft"]{s.click(|t|t==label);}
    assert!(s.app.pending().is_none());
    let edited=s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited!=initial);
    for label in ["Remove test panes","Remove from draft","Undo"]{s.click(|t|t==label);}
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==edited);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn compact_trial_ui(){
    let mut s=Screen::new();
    s.size=vec2(1380.,2690.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("compact.jsav");
    let initial=crate::garage::compact_trial_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t|t=="Garage");
    s.click(|t|t=="Dominator");
    s.click(|t|t.starts_with("Window tint"));
    for label in ["Dark Smoke","Test a compact film on a spare copy","Back to films","Dark Smoke","Apply film to draft"]{
        s.click(|t|t==label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    s.click(|t|t=="Test a compact film on a spare copy");
    s.click(|t|t=="Apply film to draft");
    let edited=s.app.draft.as_ref().unwrap().save.bytes();
    assert!(edited!=initial);
    assert!(s.app.pending().is_none());
    s.click(|t|t=="Remove test film");
    s.click(|t|t=="Remove film from draft");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()!=edited);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==edited);
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

#[test]
fn glass_completion_confirm_new_fields() {
    let mut s=Screen::new();
    s.size=vec2(1380.,2770.);
    let tmp=tempfile::tempdir().unwrap();
    let path=tmp.path().join("profile.jsav");
    let initial=crate::garage::profile_sample();
    std::fs::write(&path,&initial).unwrap();
    s.app.run_action(Action::Open(path));
    s.click(|t|t=="Garage");
    s.click(|t|t=="Penumbra");
    s.paint(vec![]);
    assert!(s.labels.iter().any(|(t,_)|t.starts_with("Editing Penumbra")));
    s.click(|t|t.starts_with("Window tint"));
    for label in ["Color pair","Panes only","Start from shop shades","Film · Cyan","Color pair",
        "Add matching purchase · Cyan","Add missing panes on a spare copy","Add panes and apply mix"]{
        s.click(|t|t==label);
    }
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
    s.click(|t|t=="Add two experimental profile fields");
    s.click(|t|t=="Add panes and apply mix");
    s.paint(vec![]);
    assert!(s.labels.iter().any(|(t,_)|t.starts_with("Window tint")&&t.contains("Front Cyan 50%")&&t.contains("Rear Cyan 50%")));
    assert!(s.app.pending().is_none());
    s.click(|t|t=="Undo");
    assert!(s.app.draft.as_ref().unwrap().save.bytes()==initial);
}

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
    if !s.labels.iter().any(|(t,_)| t.starts_with("Complete body layers")) {
        s.click(|t| t == "Dubsta");
    }
    for label in ["Paint & glass studio", "Blue Hour", "Skip color", "Review look", "Apply look to draft"] {
        s.click(|t| t == label);
    }
    let first = s.app.draft.as_ref().unwrap().save.bytes();
    assert!(first != original);
    s.paint(vec![]);
    if !s.labels.iter().any(|(t,_)| t == "Pink Slip") {
        s.click(|t| t == "Paint & glass studio");
    }
    for label in ["Pink Slip", "Keep my Flip", "Review repair", "Apply repair and look"] {
        s.click(|t| t == label);
    }
    assert!(s.labels.iter().any(|(t,_)| t == "Finish and shop entry match"));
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
    if !s.labels.iter().any(|(t,_)| t.starts_with("Complete body layers")) {
        s.click(|t| t == "Dubsta");
    }
    for label in ["Paint & glass studio", "Blue Hour", "Skip color", "Review look",
        "Edit look", "Blue Hour", "Review repair", "Apply repair and look"] {
        s.click(|t| t == label);
    }
    for label in ["P1 color", "P1 highlight", "P2 color", "P2 highlight"] {
        assert!(s.labels.iter().any(|(t,_)| t == label), "{label}");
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
    fn press_at(&mut self, pos:Pos2) {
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
            .any(|(name, pos)| name == text && pos.x > 200.)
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
    screen.click(|text| text == "Overview");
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
fn home_art_dialog_changes_only_artwork(){
    let mut screen=Screen::new();
    screen.size=vec2(1200.,850.);
    screen.click(|s|s=="Customize");
    screen.click(|s|s=="Save cards");
    screen.click(|s|s=="Use Timeline photos on Latest");
    assert!(screen.app.home.prefer_slot_photo);
    assert!(screen.labels.iter().any(|(s,_)| s=="Choose manual photo…"));
    screen.click(|s|s=="Reset autosave");
    screen.click(|s|s=="Shot guide");
    for (name,detail) in [("Twin fins","trunk badge"),("Collect call","phone cord"),("Icebox","ice cube"),
        ("Six knots","wake lines"),("Split fare","cab receipt"),("Strike six","matchsticks")] {
        screen.click(|s|s==name);
        screen.paint(vec![]);
        assert!(screen.labels.iter().any(|(s,_)| s.contains(detail)));
        assert!(screen.labels.iter().any(|(s,_)| s=="Sketch idea"));
    }
    screen.click(|s|s=="More art ideas");
    for name in ["Take six", "Lucky six", "Side B", "Deep end", "Last lap", "Flyover"] {
        screen.click(|s|s==name);
        screen.click(|s|s==format!("Try {name}"));
        screen.paint(vec![]);
        assert!(screen.labels.iter().any(|(s,_)|s==&format!("Using {name}")));
    }
    screen.click(|s|s=="Ocean Drive");
    screen.click(|s|s=="Try Ocean Drive");
    screen.paint(vec![]);
    assert!(screen.labels.iter().any(|(s,_)|s=="Using Ocean Drive"));
    screen.click(|s|s=="Sundown");
    screen.click(|s|s=="Try Sundown");
    screen.paint(vec![]);
    assert!(screen.labels.iter().any(|(s,_)|s=="Using Sundown"));
    screen.click(|s|s=="Photo finish");
    assert!(screen.labels.iter().any(|(s,_)|s.contains("race ticket")));
    screen.click(|s|s=="Night receipt");
    assert!(screen.labels.iter().any(|(s,_)|s.contains("thermal paper")));
    screen.click(|s|s=="Last wash");
    assert!(screen.labels.iter().any(|(s,_)|s.contains("foam streaks")));
    screen.click(|s|s=="Channel 06");
    screen.click(|s|s=="Try Channel 06");
    screen.paint(vec![]);
    assert!(screen.labels.iter().any(|(s,_)|s=="Using Channel 06"));
    screen.click(|s|s=="Soundcheck");
    assert!(screen.labels.iter().any(|(s,_)|s.contains("needle")));
    screen.click(|s|s=="Last check-in");
    assert!(screen.labels.iter().any(|(s,_)|s.contains("motel key")));
    assert!(screen.labels.iter().any(|(s,_)|s.contains("3200 × 1200")));
    screen.paint(vec![]);
    screen.click(|s|s=="Try Vacancy");
    screen.paint(vec![]);
    assert!(screen.labels.iter().any(|(s,_)|s=="Using Vacancy"));
    screen.click(|s|s=="Style");
    screen.click(|s|s=="Vacancy");
    screen.click(|s|s=="Marina");
    screen.click(|s|s=="Hide first edit guide");
    screen.click(|s|s=="Done");
    screen.paint(vec![]);
    assert!(!screen.labels.iter().any(|(s,_)|s=="Your first edit"));
    assert!(screen.labels.iter().any(|(s,_)|s=="VICE STUDIO"));
    screen.click(|s|s=="Customize");
    screen.click(|s|s=="Night shift");
    screen.click(|s|s=="Motor club");
    screen.click(|s|s=="Done");
    for _ in 0..3{screen.paint(vec![]);}
    assert!(screen.labels.iter().any(|(s,_)|s=="Motor club"));
    assert!(screen.labels.iter().any(|(s,_)|s=="S T U D I O"));
    screen.click(|s|s=="Customize");
    screen.click(|s|s=="Waterline");
    screen.click(|s|s=="Done");
    for _ in 0..3{screen.paint(vec![]);}
    assert!(screen.labels.iter().any(|(s,_)|s=="VICE STUDIO"));
    screen.click(|s|s=="Customize");
    screen.click(|s|s=="Reload artwork");
    for _ in 0..3{screen.paint(vec![]);}
    assert!(screen.labels.iter().any(|(s,_)|s=="After hours"||s=="Cover"));
    assert!(screen.app.draft.is_none() && screen.app.imports.is_none() && !screen.app.picking);
}

#[test]
fn home_backdrops_cycle_without_opening_a_save() {
    let mut screen = Screen::new();
    screen.size = vec2(1100., 740.);
    for _ in 0..4 { screen.paint(vec![]); }
    let has = |s: &Screen, name: &str| s.labels.iter().any(|(label,_)| label == name);
    let from_cover = has(&screen,"Cover");
    assert!(from_cover || has(&screen, "After hours"));
    if from_cover {screen.click(|s| s == "›");}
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
            for _ in 0..4 { screen.paint(vec![]); }
            for caption in ["Credits", BUILD_LABEL, "Your first edit", "Try a practice save"] {
                assert!(screen.labels.iter().any(|(s, p)| s == caption && p.y < size.y - 3.),
                    "Missing {caption} at {size:?} compact {compact}: {:?}",screen.labels);
            }
            assert!(!screen.labels.iter().any(|(s, p)| p.x < 180. && (s == "Wardrobe" || s == "Completion")));
        }
        screen.click(|s| s == "Try a practice save");
        assert!(screen.app.picking && screen.app.pending_source.as_ref().unwrap().sample, "size {size:?}, error {:?}, pointer {:?}",screen.app.error,screen.ctx.interaction_snapshot(|s| s.contains_pointer.clone()));
    }
}

#[test]
fn sidebar_folds_and_guide_leave_the_active_draft_alone() {
    let mut screen = Screen::new();
    screen.size = vec2(1100., 740.);
    screen.app.run_action(Action::Sample(Example::Wallet));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|s| s == "More editors");
    screen.click(|s| s == "Stats");
    assert!(screen.app.page == Page::Stats);
    screen.click(|s| s == "Save tools");
    assert!(!screen.labels.iter().any(|(s,p)| s=="Completion" && p.x<180.));
    screen.click(|s| s == "Item catalogue");
    assert!(screen.app.page == Page::Catalogue);
    screen.click(|s| s == "View");
    screen.click(|s| s == "Quick guide");
    screen.click(|s| s == "Got it");
    assert!(!screen.app.guide_open && screen.app.page == Page::Catalogue);
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
    let mut pages = Page::PINNED.to_vec();
    pages.push(Page::Settings);
    for (_, _, group) in Page::GROUPS { pages.extend_from_slice(group); }
    assert_eq!(pages.len(), Page::ALL.len());
    assert!(Page::ALL.iter().all(|page| pages.contains(page)));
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
                .find(|(text, _)| text == name)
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
        assert!(view.x < slots.x && slots.x < open.x && open.x < width - 15.);
        let identity = screen
            .labels
            .iter()
            .find(|(text, _)| text.starts_with("/   "));
        assert!(identity.is_none_or(|(_, pos)| pos.x < view.x));
    }
}

#[test]
fn transmission_upgrade_can_be_reviewed_before_applying_to_the_draft() {
    let mut screen = Screen::new();
    screen.app.run_action(Action::Sample(Example::Garage));
    let original = screen.app.draft.as_ref().unwrap().save.bytes();
    screen.click(|text| text == "Plate & upgrades");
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
fn npc_trousers_picker_stages_one_item_and_undoes() {
    for (query, id, individual) in [("duke", "4928BA55", false), ("boobie", "ADDC063D", false),
        ("duke pants", "4928BA55", true), ("boobie 0xaddc063d", "ADDC063D", true)] {
        let mut screen = Screen::new();
        screen.size = vec2(1190., 2090.);
        screen.app.run_action(Action::Sample(Example::Wardrobe));
        let original = screen.app.draft.as_ref().unwrap().save.bytes();
        assert!(screen.app.page == Page::Wardrobe);
        screen.click(|s| s == "Jason");
        screen.click(|s| s == "Build outfit");
        screen.click(|s| s == "NPC clothing");
        if individual { screen.click(|s| s == "Individual pieces"); }
        screen.click(|s| s == "Search NPC, garment name, or ID");
        screen.paint(vec![Event::Text(query.into())]);
        for _ in 0..4 { screen.paint(Vec::new()); }
        let name = if id == "4928BA55" { "Dook’s dark-blue loose-fit jeans" } else { "Boobie’s black loose-fit jeans" };
        let y = screen.labels.iter().find(|(s,_)| s == name).expect("pants name visible").1.y;
        let pos = screen.labels.iter().find(|(s,pos)| s == "Stage piece" && (pos.y-y).abs()<7.).unwrap().1;
        screen.paint(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            screen.paint(vec![Event::PointerButton { pos, button: PointerButton::Primary,
                pressed, modifiers: Modifiers::NONE }]);
        }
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
    screen.click(|s| s == "More sample saves");
    screen.click(|s| s == "Two-slot outfit set");
    assert!(screen.app.picking);
    let time = Local
        .timestamp_opt(TARGET, 0)
        .unwrap()
        .format("%Y-%m-%d  %H:%M:%S %Z")
        .to_string();
    screen.click(|s| s.contains("Caught Slipping") && s.contains(&time));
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

    screen.click(|s| s == "Wardrobe");
    screen.click(|s| s == "Jason");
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
    screen.click(|s| s == "Save tools");
    screen.click(|s| s == "Save data");
    screen.click(|s| s == "Edited sections only");
    screen.paint(Vec::new());
    assert!(screen.labels.iter().any(|(s, _)| s.contains("1ed95b5e")));
    screen.click(|s| s == "Undo");
    assert_eq!(screen.app.draft.as_ref().unwrap().save.bytes(), original);
}
