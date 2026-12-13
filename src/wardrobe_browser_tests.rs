use super::super::{WardrobePanel, garment_name};
use crate::{
    save::Save,
    wardrobe::{Owner, clothing},
};
use eframe::egui::{self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2};

const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-equipped-story.jsav");

struct Screen {
    ctx: egui::Context,
    size: Vec2,
    time: f64,
    panel: WardrobePanel,
    save: Save,
    labels: Vec<(String, Rect)>,
    offset: f32,
    overflow: f32,
}

impl Screen {
    fn new(width: f32, height: f32) -> Self {
        Self {
            ctx: egui::Context::default(),
            size: egui::vec2(width, height),
            time: 0.,
            panel: WardrobePanel::default(),
            save: Save::load(STORY).unwrap(),
            labels: Vec::new(),
            offset: 0.,
            overflow: 0.,
        }
    }
    fn draw(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let input = egui::RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            ..Default::default()
        };
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let out = egui::ScrollArea::vertical()
                    .id_salt("shell-page")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.panel.show(ui, &mut self.save));
                self.offset = out.state.offset.y;
                self.overflow = (out.content_size.x - out.inner_rect.width()).max(0.);
            });
        });
        self.labels = output
            .shapes
            .into_iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = shape.shape else {
                    return None;
                };
                let rect = text.visual_bounding_rect();
                shape
                    .clip_rect
                    .contains(rect.center())
                    .then(|| (text.galley.text().to_owned(), rect))
            })
            .collect();
    }
    fn rect(&self, label: &str) -> Rect {
        self.labels
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| {
                panic!(
                    "unpainted {label}: {:?}",
                    self.labels.iter().map(|r| &r.0).collect::<Vec<_>>()
                )
            })
            .1
    }
    fn click(&mut self, label: &str) {
        let pos = self.rect(label).center();
        self.draw(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.draw(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.draw(vec![]);
    }
    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.draw(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    fn page(&self) -> (usize, usize) {
        self.labels
            .iter()
            .find_map(|(s, _)| {
                let (a, b) = s.split_once(" / ")?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .unwrap()
    }
}

#[test]
fn saved_outfit_editor_stacks_at_phone_width_and_shares_row_on_desktop() {
    let mut sc = Screen::new(350., 1100.);
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    let a = sc.rect("Draft outfit · 0 pieces");
    let b = sc.rect("Owned garments");
    assert!(
        b.top() > a.bottom(),
        "the garment browser must move below the draft on a narrow screen"
    );
    assert!(
        sc.overflow < 2.0,
        "{} points exceeded the narrow viewport",
        sc.overflow
    );
    let target = sc.panel.draft.as_ref().unwrap().key;
    sc.size = egui::vec2(1030., 1000.);
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    let a = sc.rect("Draft outfit · 0 pieces");
    let b = sc.rect("Owned garments");
    assert!(b.left() > a.right() && (b.center().y - a.center().y).abs() < 12.);
    assert!(sc.overflow < 2.0);
    assert_eq!(sc.panel.draft.as_ref().unwrap().key, target);
    let view = crate::wardrobe::Wardrobe::read(&sc.save, Owner::Lucia).unwrap();
    let old = super::super::display_slot(view.slots.iter().find(|s| s.key == target).unwrap());
    let alternate = view
        .slots
        .iter()
        .find(|s| s.key != target && s.key != view.active && s.record.empty())
        .unwrap();
    sc.click(&old);
    sc.click(&super::super::display_slot(alternate));
    assert_eq!(sc.panel.draft.as_ref().unwrap().key, alternate.key);
    sc.click("Current look");
    sc.click("Saved outfits");
    // Simulate an external draft revision invalidating the panel's data cache.
    sc.panel.cached = None;
    sc.panel.draft = None;
    sc.draw(vec![]);
    assert_eq!(sc.panel.draft.as_ref().unwrap().key, alternate.key);
    let occupied = view
        .slots
        .iter()
        .find(|s| !s.record.pieces.is_empty() && s.key != view.active)
        .unwrap();
    sc.click(&super::super::display_slot(alternate));
    sc.click(&super::super::display_slot(occupied));
    sc.size = egui::vec2(350., 1100.);
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    assert!(
        sc.overflow < 2.0,
        "A populated draft overran its viewport by {} points",
        sc.overflow
    );
    sc.rect("Remove");
    assert_eq!(sc.save.bytes(), STORY);
}

#[test]
fn inventory_pager_keyboard_search_and_wheel_use_only_the_intended_region() {
    let mut sc = Screen::new(420., 285.);
    sc.panel.view = 2;
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    sc.click("Add clothing");
    assert_eq!(sc.page().0, 1);
    sc.click("Next");
    assert_eq!(sc.page().0, 2);
    sc.key(Key::PageDown);
    assert_eq!(sc.page().0, 3);
    sc.key(Key::End);
    assert_eq!(sc.page().0, sc.page().1);
    sc.key(Key::Home);
    assert_eq!(sc.page().0, 1);
    sc.click("Search garments or item IDs");
    sc.key(Key::End);
    assert_eq!(sc.page().0, 1, "typing focus owns End");
    sc.draw(vec![Event::Text("jeans".into())]);
    sc.draw(vec![]);
    let (page, pages) = sc.page();
    assert_eq!(page, 1);
    assert!(pages > 1);
    let row = sc
        .labels
        .iter()
        .find(|(s, _)| s.to_lowercase().contains("jeans") && s != "jeans")
        .expect("visible filtered garment")
        .clone();
    sc.click(&row.0);
    assert!(
        sc.overflow < 2.0,
        "{} points exceeded the narrow clothing viewport",
        sc.overflow
    );
    let row_center = sc.rect(&row.0).center();
    let old_offset = sc.offset;
    sc.draw(vec![
        Event::PointerMoved(row_center),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: egui::vec2(0., -88.),
            modifiers: Modifiers::NONE,
        },
    ]);
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    assert!(
        sc.offset > old_offset + 5.,
        "wheel over a garment should move the page"
    );
    assert!(
        clothing::catalogue()
            .keys()
            .any(|&g| garment_name(g, Owner::Lucia) == row.0)
    );
    assert_eq!(
        sc.save.bytes(),
        STORY,
        "paging, selection and scrolling must not edit the story"
    );
}

#[test]
fn category_popup_scrolls_inside_its_visible_height_and_keeps_filter_after_close() {
    let mut sc = Screen::new(400., 310.);
    sc.panel.view = 2;
    for _ in 0..3 {
        sc.draw(vec![]);
    }
    sc.click("Add clothing");
    sc.click("All categories");
    assert!(sc.ctx.memory(|m| m.any_popup_open()));
    assert!(sc.labels.iter().any(|(s, _)| s == "Bottoms"));
    assert!(
        !sc.labels.iter().any(|(s, _)| s == "Unidentified"),
        "all categories should not spill past the popup"
    );
    let pos = sc.rect("Bottoms").center();
    let old = sc.offset;
    sc.draw(vec![
        Event::PointerMoved(pos),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: egui::vec2(0., -350.),
            modifiers: Modifiers::NONE,
        },
    ]);
    for _ in 0..8 {
        sc.draw(vec![]);
    }
    let last = sc.rect("Unidentified");
    assert!(last.center().y >= 0. && last.center().y < sc.size.y);
    assert!((sc.offset - old).abs() < 1.0);
    sc.click("Unidentified");
    assert!(!sc.ctx.memory(|m| m.any_popup_open()));
    sc.rect("Unidentified");
    assert_eq!(sc.save.bytes(), STORY);
}
