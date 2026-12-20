use super::spare_menu::{Menu, PAGE_SIZE, PaletteAccess, SectionKey, StockScope};
use super::{Action, WeaponInstance, egui};
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub(super) fn readable(label: &str) -> String {
    let clean = label.to_lowercase();
    if let Some(tail) = clean.strip_prefix("slotid_weaponmod_") {
        tail.replace('_', " ")
    } else {
        label.to_owned()
    }
}

pub(super) fn menu() -> Result<&'static Menu, &'static str> {
    static DB: OnceLock<Result<Menu, String>> = OnceLock::new();
    DB.get_or_init(|| {
        Menu::load(
            include_bytes!("../assets/native-spare-menu.json"),
            include_bytes!("../assets/palette-channels.json"),
            include_bytes!("../assets/palette-groups.json"),
            include_bytes!("../assets/palette-titles.json"),
            include_bytes!("../assets/palette-rgb.json"),
        )
    })
    .as_ref()
    .map_err(|e| e.as_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Stock,
    Palette,
    Mount,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Request {
    pub owner: usize,
    pub instance: u64,
    pub gun: u32,
    pub root: u64,
    pub item: u32,
    pub slot: u32,
    pub route: Route,
}
fn context(w: &WeaponInstance) -> Result<(StockScope, u64, BTreeSet<u32>), &'static str> {
    let scope = menu()?
        .stock_scope(w.id)
        .ok_or("No spare catalogue for this model.")?;
    let root = w
        .spare_base(scope.kit)
        .ok_or("This weapon needs one matching stock kit.")?
        .guid;
    let owned = w
        .components
        .iter()
        .filter(|c| c.parent == root)
        .map(|c| c.id)
        .collect();
    Ok((scope, root, owned))
}
impl Request {
    pub(super) fn validate(self, owner: usize, w: &WeaponInstance) -> Result<(), &'static str> {
        if self.owner != owner || self.gun != w.id || self.instance != w.guid {
            return Err("Reselect the weapon.");
        }
        let (scope, root, owned) = context(w)?;
        if self.root != root {
            return Err("The selected kit changed.");
        }
        let db = menu()?;
        match self.route {
            Route::Stock => {
                db.exact_selection(scope, self.item, self.slot, &owned)?;
            }
            Route::Palette => {
                db.confirm_palette(scope, self.item, self.slot, &owned)?;
            }
            Route::Mount => {
                db.confirm_experimental(scope, self.item, self.slot, &owned)?;
            }
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Browser {
    target: Option<(usize, u64, u32, u64)>,
    lane: usize,
    section: Option<SectionKey>,
    query: String,
    page: usize,
    choice: Option<Request>,
}
impl Browser {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        owner: usize,
        w: &WeaponInstance,
        pending: bool,
    ) -> Option<Action> {
        ui.separator();
        ui.strong("Spare parts");
        let (scope, root, owned) = match context(w) {
            Ok(c) => c,
            Err(e) => {
                ui.weak(e);
                return None;
            }
        };
        let target = (owner, w.guid, w.id, root);
        if self.target != Some(target) {
            *self = Self {
                target: Some(target),
                ..Default::default()
            };
        }
        let db = menu().ok()?;
        ui.weak("Adds one spare to this weapon. Equipped parts stay in place.");
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Parts", "Special", "Palette · experimental", "Mount tests"]
                .iter()
                .enumerate()
            {
                if ui.selectable_label(self.lane == i, *label).clicked() && self.lane != i {
                    self.lane = i;
                    self.section = None;
                    self.choice = None;
                    self.page = 0;
                    self.query.clear();
                }
            }
        });
        let request = |item, slot, route| Request {
            owner,
            instance: w.guid,
            gun: w.id,
            root,
            item,
            slot,
            route,
        };
        if self.lane == 3 {
            ui.weak("These positions are unconfirmed. A part may disappear in game.");
            for (id, row) in db.mounts_for(scope, &owned) {
                ui.label(format!(
                    "{} · {} · {:08X}",
                    row.title,
                    readable(&row.role),
                    id
                ));
                ui.horizontal_wrapped(|ui| {
                    for m in &row.mounts {
                        let r = request(id, m.slot, Route::Mount);
                        if ui
                            .selectable_label(self.choice == Some(r), readable(&m.title))
                            .clicked()
                        {
                            self.choice = Some(r);
                        }
                    }
                });
            }
            if db.mounts_for(scope, &owned).next().is_none() {
                ui.weak("No unowned mount tests for this kit.");
            }
        } else {
            let palette = if self.lane == 2 {
                ui.weak("Experimental inventory items. To change a fitted finish, use Materials.");
                PaletteAccess::Experimental
            } else {
                PaletteAccess::Hidden
            };
            let sections = db.sections(scope, &owned, palette).ok()?;
            let visible: Vec<_> = sections
                .iter()
                .filter(|s| {
                    matches!(
                        (self.lane, s.key),
                        (0, SectionKey::Direct(_))
                            | (1, SectionKey::Special(_))
                            | (2, SectionKey::Palette(_))
                    )
                })
                .collect();
            if visible.is_empty() {
                ui.weak("No unowned items in this category.");
                return None;
            }
            if !visible.iter().any(|s| Some(s.key) == self.section) {
                self.section = Some(visible[0].key);
                self.query.clear();
                self.page = 0;
                self.choice = None;
            }
            ui.horizontal_wrapped(|ui| {
                for section in visible {
                    if ui
                        .selectable_label(
                            self.section == Some(section.key),
                            format!("{} · {}", section.title, section.available),
                        )
                        .clicked()
                    {
                        self.section = Some(section.key);
                        self.choice = None;
                        self.query.clear();
                        self.page = 0;
                    }
                }
            });
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search this group by name or ID"),
                )
                .changed()
            {
                self.page = 0;
                self.choice = None;
            }
            let mut page = db
                .page(
                    scope,
                    self.section?,
                    &owned,
                    palette,
                    &self.query,
                    self.page,
                )
                .ok()?;
            if page.choices.is_empty() && self.page > 0 {
                self.page = 0;
                self.choice = None;
                page = db
                    .page(scope, self.section?, &owned, palette, &self.query, 0)
                    .ok()?;
            }
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} · {}", page.title, page.total));
                if page.total > PAGE_SIZE {
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("Previous"))
                        .clicked()
                    {
                        self.page -= 1;
                        self.choice = None;
                    }
                    ui.label(format!(
                        "{} / {}",
                        self.page + 1,
                        page.total.div_ceil(PAGE_SIZE)
                    ));
                    if ui
                        .add_enabled(page.more, egui::Button::new("Next"))
                        .clicked()
                    {
                        self.page += 1;
                        self.choice = None;
                    }
                }
            });
            let mut current = false;
            ui.horizontal_wrapped(|ui| {
                for c in page.choices {
                    let r = request(
                        c.item,
                        c.slot,
                        if self.lane == 2 {
                            Route::Palette
                        } else {
                            Route::Stock
                        },
                    );
                    if ui
                        .selectable_label(self.choice == Some(r), &c.title)
                        .on_hover_text(format!("{:08X}", c.item))
                        .clicked()
                    {
                        self.choice = Some(r);
                    }
                    current |= self.choice == Some(r);
                }
            });
            if !current {
                self.choice = None;
            }
        }
        let r = self.choice?;
        if r.validate(owner, w).is_err() {
            self.choice = None;
            return None;
        }
        let description = if r.route == Route::Mount {
            let test = db.experimental_options(scope, r.item, &owned).ok()??;
            let position = db
                .confirm_experimental(scope, r.item, r.slot, &owned)
                .ok()?;
            format!("{} · {}", test.title, readable(&position.title))
        } else {
            db.lookup_exact(scope, r.item, &owned, PaletteAccess::Experimental)
                .ok()??
                .choice
                .title
                .clone()
        };
        ui.label(format!(
            "{} · Stock kit · {}",
            db.model_title(scope).ok()?,
            description
        ))
        .on_hover_text(format!("Item {:08X} · Position {:08X}", r.item, r.slot));
        let caption = if r.route == Route::Stock {
            "Add spare to draft"
        } else {
            "Confirm experimental spare"
        };
        if ui
            .add_enabled(!pending, egui::Button::new(caption))
            .clicked()
        {
            self.choice = None;
            return Some(Action::Spare(r));
        }
        None
    }
}
