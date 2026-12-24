//! Paint and glass transfer between vehicle records. Never copy a donor's
//! opaque words, purchase rows, identity, textures, wheel hardware or auxiliaries.
use super::*;
#[path="garage_trim_library.rs"]
mod trim_library;
pub(in crate::garage) use trim_library::TrimBrowser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sample {
    Direct(u32),
    Panes([u32; 3]), // front, rear, field 1
    Body([u32; 6]),
    Finish([u32; 3]),
}

impl Sample {
    pub(super) fn is_direct(self) -> bool {
        matches!(self, Self::Direct(_))
    }
    pub(super) fn read(words: &[u32], field: usize) -> Option<Self> {
        if field > 2 {
            return None;
        }
        let found = group(words, field).ok()?;
        if let Some(product) = found.direct {
            return Some(Self::Direct(product.model));
        }
        if field == 0 {
            let [front, rear, other] = tint::pane_words(words).ok()?;
            return Some(Self::Panes([front?, rear?, other?]));
        }
        let values = found
            .sites
            .into_iter()
            .map(|at| words[at])
            .collect::<Vec<_>>();
        Some(if field == 1 {
            Self::Body(values.try_into().ok()?)
        } else {
            Self::Finish(values.try_into().ok()?)
        })
    }
    pub(super) fn words(&self) -> &[u32] {
        match self {
            Self::Direct(id) => std::slice::from_ref(id),
            Self::Panes(a) => a,
            Self::Body(a) => a,
            Self::Finish(a) => a,
        }
    }
    // Validate a snapshot at commit as well as at preview. Match by channel and
    // component type. Source and destination can have different packing orders.
    pub(super) fn for_target(
        self,
        words: &[u32],
        target: &Group,
        field: usize,
    ) -> Result<Vec<u32>, String> {
        if Self::read(self.words(), field) != Some(self) {
            return Err("Invalid appearance sample for this channel.".into());
        }
        if let Self::Panes([front, rear, other]) = self {
            if target.direct.is_some() {
                return Ok(vec![other, front, rear]);
            }
            let originals = tint::pane_words(words)?;
            let values = [front, rear, other];
            // Keep every auxiliary in situ, including the police quartet.
            return Ok(target
                .sites
                .iter()
                .map(|&pos| {
                    let old = words[pos];
                    originals
                        .iter()
                        .position(|&v| v == Some(old))
                        .map_or(old, |i| values[i])
                })
                .collect());
        }
        if target.direct.is_some() || matches!(self, Self::Direct(_)) {
            return Ok(self.words().to_vec());
        }
        target
            .sites
            .iter()
            .map(|&at| {
                let role = paint::body_site(words[at], field == 2).ok_or(LAYOUT)?;
                self.words()
                    .iter()
                    .copied()
                    .find(|&w| paint::body_site(w, field == 2) == Some(role))
                    .ok_or_else(|| LAYOUT.into())
            })
            .collect()
    }
    pub(super) fn label(self, field: usize) -> String {
        if let Self::Direct(id) = self {
            return shop::mounted_product(id).unwrap().name.to_string();
        }
        if field == 0 {
            return tint::mounted_summary(self.words()).unwrap_or_default();
        }
        paint::mounted_summary(self.words(), field == 2).unwrap_or_default()
    }
    fn draw_glass(self, ui: &mut egui::Ui) {
        if let Self::Panes(glass) = self {
            let (area, response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.), egui::Sense::hover());
            let w = (area.width() - 6.) / 3.;
            for (i, word) in glass.into_iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    area.min + egui::vec2((w + 3.) * i as f32, 0.),
                    egui::vec2(w, area.height()),
                );
                ui.painter().add(ui_style::gradient_box(rect, 3.));
                let ([r, g, b], a) = tint::tint_preview(word);
                ui.painter().rect_filled(
                    rect,
                    3.,
                    egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                );
            }
            response.on_hover_text(self.label(0));
        } else {
            ui.colored_label(ui_style::AMBER, "Single preset · no separate panes");
        }
    }
    fn shade(self, channel: usize, highlight: bool) -> Option<&'static str> {
        if let Self::Direct(id) = self {
            let p = shop::mounted_product(id)?;
            return Some(p.stem.unwrap_or(p.name));
        }
        self.words()
            .iter()
            .find(|&&w| paint::body_site(w, false) == Some(2 * channel + usize::from(highlight)))
            .and_then(|&w| paint::paint_key(w))
    }
    /// The first body color.
    pub(super) fn rgb(self) -> Option<[u8; 3]> {
        self.shade(0, false).and_then(crate::paint_palette::rgb)
    }
    pub(super) fn colors(self, ui: &mut egui::Ui) {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.), egui::Sense::hover());
        let n = if matches!(self, Self::Direct(_)) {
            1
        } else {
            3
        };
        let mut tips = Vec::new();
        for ch in 0..n {
            let width = (rect.width() - (n - 1) as f32 * 3.) / n as f32;
            let offset = rect.left() + ch as f32 * (width + 3.);
            let mut bar = egui::Rect::from_min_size(
                egui::pos2(offset, rect.top()),
                egui::vec2(width, rect.height()),
            );
            for hl in [false, true] {
                let Some(key) = self.shade(ch, hl) else {
                    continue;
                };
                let Some([r, g, b]) = crate::paint_palette::rgb(key) else {
                    continue;
                };
                if hl {
                    bar.min.y = bar.max.y - 6.;
                }
                ui.painter()
                    .rect_filled(bar, 2, egui::Color32::from_rgb(r, g, b));
                if hl && n == 1 {
                    break;
                }
                tips.push(format!(
                    "{} {} · {}",
                    if hl { "Highlight" } else { "Body" },
                    ch + 1,
                    paint::pretty(key)
                ));
            }
        }
        response.on_hover_text(tips.join("\n"));
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    #[default]
    Complete,
    Colors,
    Base,
    Highlights,
    Finish,
}
impl Mode {
    fn sample(self, current: [Option<Sample>; 2], source: [Option<Sample>; 2]) -> Option<Plan> {
        let mut plan = [None; 3];
        for (ix, (before, after)) in current.into_iter().zip(source).enumerate() {
            if (ix == 0 && self == Self::Finish)
                || (ix == 1 && !matches!(self, Self::Complete | Self::Finish))
            {
                continue;
            }
            let old = before?;
            let mut new = after?;
            if matches!(self, Self::Base | Self::Highlights) {
                let (Sample::Body(mut dst), Sample::Body(src)) = (old, new) else {
                    return None;
                };
                for v in &mut dst {
                    let site = paint::body_site(*v, false)?;
                    if (site % 2 == 1) == (self == Self::Highlights) {
                        *v = *src
                            .iter()
                            .find(|&&s| paint::body_site(s, false) == Some(site))?;
                    }
                }
                new = Sample::Body(dst);
            }
            if !old.words().iter().all(|v| new.words().contains(v)) {
                plan[ix + 1] = Some(Pick::Paint(new));
            }
        }
        Some(plan)
    }
}

type Pair = [Option<Sample>; 2];
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Film {
    #[default]
    All,
    Front,
    Rear,
    Other,
    Sides,
    WithPaint,
}
impl Film {
    fn sample(self, current: Sample, paint: Pair, entry: &Entry) -> Option<Plan> {
        let from = entry.glass?;
        let new = match self {
            Self::All | Self::WithPaint => from,
            _ => {
                let (Sample::Panes(mut dst), Sample::Panes(src)) = (current, from) else {
                    return None;
                };
                match self {
                    Self::Front => dst[0] = src[0],
                    Self::Rear => dst[1] = src[1],
                    Self::Other => dst[2] = src[2],
                    Self::Sides => dst[..2].copy_from_slice(&src[..2]),
                    _ => unreachable!(),
                }
                Sample::Panes(dst)
            }
        };
        let mut plan = if self == Self::WithPaint {
            Mode::Complete.sample(paint, entry.paint)?
        } else {
            [None; 3]
        };
        plan[0] = (new != current).then_some(Pick::Paint(new));
        Some(plan)
    }
}
fn samples(words: &[u32]) -> Pair {
    [Sample::read(words, 1), Sample::read(words, 2)]
}
struct Entry {
    trim: paint::trim::Sample,
    model: u32,
    title: String,
    search: String,
    paint: Pair,
    glass: Option<Sample>,
    linked: Option<u32>,
    glass_search: String,
    labels: [String; 2],
    standard: bool,
}
impl Entry {
    fn new(model: u32, title: String, words: &[u32], standard: bool) -> Self {
        let paint = samples(words);
        let labels = std::array::from_fn(|i| paint[i].map(|s| s.label(i + 1)).unwrap_or_default());
        let search = format!("{} {} {}", title, labels[0], labels[1]).to_lowercase();
        let glass = Sample::read(words, 0);
        let glass_search = format!(
            "{} {}",
            title,
            glass.map(|s| s.label(0)).unwrap_or_default()
        )
        .to_lowercase();
        Self {
            trim: paint::trim::Sample::read(words),
            model,
            title,
            search,
            paint,
            glass,
            linked: None,
            glass_search,
            labels,
            standard,
        }
    }
}
static FACTORY: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    stock::glass_sources()
        .map(|(model, title, words)| {
            Entry::new(
                model,
                title.to_string(),
                words,
                stock::standard_parts(model).is_some_and(|standard| standard == words),
            )
        })
        .collect()
});

fn manual_entries(rows: Vec<stock::LocalAppearance>) -> Vec<Entry> {
    rows.into_iter().map(|row| Entry::new(row.model, row.title, &row.words, false)).collect()
}

#[derive(Default)]
struct ManualDonor {
    rows: Option<Result<Vec<Entry>, String>>,
}

impl ManualDonor {
    fn show(&mut self, ui: &mut egui::Ui, page: &mut usize) -> Option<&[Entry]> {
        if self.rows.is_none() || ui.button("Reload local builds").clicked() {
            self.rows = Some(stock::local_appearance().map(manual_entries));
            *page = 0;
        }
        match self.rows.as_ref()? {
            Ok(rows) if rows.is_empty() => {
                ui.weak("Save a named Manual Special build to use its appearance as a source.");
                None
            }
            Ok(rows) => Some(rows),
            Err(error) => {
                ui.colored_label(ui_style::AMBER, error);
                None
            }
        }
    }
}

fn entries(overview: &Overview, exclude: Option<u64>) -> Vec<Entry> {
    overview
        .vehicles
        .iter()
        .filter(|v| Some(v.guid) != exclude && v.model.is_some())
        .enumerate()
        .map(|(n, v)| {
            let place = v
                .raw
                .as_deref()
                .and_then(packed_blocks)
                .and_then(|blocks| blocks.get(&7).copied())
                .filter(|b| b.flags == 0 && b.payload.len() == 8)
                .map(|b| {
                    String::from_utf8_lossy(b.payload)
                        .trim_matches([' ', '\0'])
                        .to_string()
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Record {}", n + 1));
            let mut entry = Entry::new(
                v.model.unwrap(),
                format!("{}  ·  {place}", v.title),
                &v.words,
                false,
            );
            entry.linked = v
                .appearance
                .get(shop::TINT)
                .and_then(|items| tint::linked_source(&v.words, items));
            if let Some(p) = entry.linked.and_then(|id| shop::find(shop::TINT, id)) {
                entry
                    .glass_search
                    .push_str(&format!(" {}", p.name.to_lowercase()));
            }
            entry
        })
        .collect::<Vec<_>>()
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Origin {
    #[default]
    Factory,
    Current,
    Archive,
    Manual,
}

#[derive(Default)]
struct Donor {
    source: Option<crate::session::Source>,
    selected: Option<(String, Vec<Entry>)>,
    error: String,
}
impl Donor {
    fn open(&mut self, path: &std::path::Path) {
        *self = Self::default();
        match crate::session::Source::open(path) {
            Ok(src) if !src.sample => self.source = Some(src),
            Ok(_) => self.error = "Choose a readable story save.".into(),
            Err(e) => self.error = e,
        }
    }
    fn label(slot: &crate::package::SlotInfo) -> String {
        let t = slot
            .timestamp
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %d, %Y  %H:%M:%S %:z")
                    .to_string()
            })
            .unwrap_or_else(|| "Time unavailable".into());
        format!(
            "{}  ·  {}  ·  {t}",
            crate::privacy::slot(&slot.name),
            slot.mission.as_deref().unwrap_or("Unknown mission")
        )
    }
    fn select(&mut self, index: usize) {
        self.selected = None;
        self.error.clear();
        let Some(src) = &self.source else { return };
        let Some(slot) = src.package.slots.get(index) else {
            self.error = "Choose a listed slot.".into();
            return;
        };
        match src.package.read_slot(index).and_then(|bytes| {
            let save = Save::load(&bytes)?;
            let (inv, cars) = garage(&save)?;
            let overview = Overview::read(&save, &inv, &cars)?;
            Ok(entries(&overview, None))
        }) {
            Ok(rows) => self.selected = Some((Self::label(slot), rows)),
            Err(e) => self.error = e,
        }
    }
    fn show(&mut self, ui: &mut egui::Ui, page: &mut usize) -> Option<&[Entry]> {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Choose a source save…").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                self.open(&path);
                *page = 0;
            }
            if let Some(src) = &self.source {
                ui.label(crate::privacy::label(&src.name, "Source selected"));
                if self.selected.is_some() && ui.small_button("Change slot").clicked() {
                    self.selected = None;
                    *page = 0;
                }
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(ui_style::AMBER, &self.error);
        }
        let source = self.source.as_ref()?;
        if self.selected.is_none() {
            ui.weak("Pick the slot to read. Your open draft remains the destination.");
            let mut requested = None;
            for (i, slot) in source.package.slots.iter().enumerate() {
                if ui
                    .add(egui::Button::new(Self::label(slot)).wrap())
                    .clicked()
                {
                    requested = Some(i);
                }
            }
            if let Some(i) = requested {
                self.select(i);
                *page = 0;
            }
            return None;
        }
        let (title, rows) = self.selected.as_ref()?;
        ui.colored_label(ui_style::ICE, format!("Reading  /  {title}"));
        Some(rows)
    }
}

#[derive(Default)]
pub(super) struct Browser {
    pub(super) origin: Origin,
    donor: Donor,
    manual: ManualDonor,
    staged_from: String,
    same: bool,
    query: String,
    page: usize,
    mode: Mode,
    film: Film,
    link_shop: bool,
    was_glass: bool,
}
impl Browser {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        car: &Vehicle,
        overview: &Overview,
        plan: Plan,
        glass_mode: bool,
    ) -> Option<Plan> {
        let model = car.model?;
        if self.was_glass != glass_mode {
            self.page = 0;
            self.query.clear();
            self.was_glass = glass_mode;
        }
        let current = samples(&car.words);
        let glass = Sample::read(&car.words, 0);
        let mut result = None;
        if matches!(plan[0], Some(Pick::Linked(_))) {
            ui.colored_label(ui_style::PINK, format!("From  /  {}", self.staged_from));
            if self.origin == Origin::Archive
                && let Some((label, _)) = &self.donor.selected
            {
                ui.label(label);
            }
            return None;
        }
        if plan.iter().any(|p| matches!(p, Some(Pick::Paint(_)))) {
            ui.colored_label(ui_style::PINK, format!("From  /  {}", self.staged_from));
            if self.origin == Origin::Archive
                && let Some((label, _)) = &self.donor.selected
            {
                ui.label(label);
            }
            if let Some(Pick::Paint(color)) = plan[1] {
                color.colors(ui);
            }
            if let Some(Pick::Paint(tint)) = plan[0] {
                tint.draw_glass(ui);
            }
            ui.weak(
                "Sampled groups keep their shop entries. Clear the choices below to browse again.",
            );
            return None;
        }
        ui.horizontal_wrapped(|ui| {
            for (origin, title) in [
                (Origin::Factory, "Factory builds"),
                (Origin::Current, "This save"),
                (Origin::Archive, "Another save"),
                (Origin::Manual, "Local builds"),
            ] {
                if ui
                    .selectable_value(&mut self.origin, origin, title)
                    .changed()
                {
                    self.page = 0;
                    self.query.clear();
                    self.link_shop = false;
                }
            }
            if ui.checkbox(&mut self.same, "Same model").changed() {
                self.page = 0;
            }
        });
        if glass_mode {
            ui.horizontal_wrapped(|ui| {
                for (mode, name) in [
                    (Film::All, "Tint only"),
                    (Film::Sides, "Front + rear"),
                    (Film::Front, "Front"),
                    (Film::Rear, "Rear"),
                    (Film::Other, "Extra shade"),
                    (Film::WithPaint, "Tint + paint"),
                ] {
                    if ui.selectable_value(&mut self.film, mode, name).changed() {
                        self.page = 0;
                        self.link_shop = false;
                    }
                }
            });
            let Some(now) = glass else {
                ui.weak("Check Window tint for missing factory channels.");
                return None;
            };
            ui.colored_label(ui_style::ICE, format!("Fitted   /   {}", now.label(0)));
            if matches!(self.origin, Origin::Current | Origin::Archive)
                && self.film == Film::All
                && group(&car.words, 0).is_ok_and(|g| g.sites.len() == 5)
                && match car.appearance.get(shop::TINT).map(Vec::as_slice) {
                    Some([]) => true,
                    Some([id]) => shop::find(shop::TINT, *id).is_some(),
                    _ => false,
                }
            {
                if ui
                    .checkbox(
                        &mut self.link_shop,
                        "Include matching shop purchase and paired settings",
                    )
                    .changed()
                {
                    self.page = 0;
                }
                if self.link_shop {
                    ui.weak("Only shows donors whose three panes and paired settings match their purchase.");
                }
            } else {
                self.link_shop = false;
            }
            if matches!(now, Sample::Direct(_)) && !matches!(self.film, Film::All | Film::WithPaint)
            {
                ui.weak("Use Tint only to replace the preset with separate panes first.");
                return None;
            }
            if self.film == Film::WithPaint && current.contains(&None) {
                ui.weak("Incomplete paint channels. Choose Tint only or repair the missing paint group first.");
                return None;
            }
            if plan.iter().any(Option::is_some) {
                ui.weak("Apply or discard the current presets before sampling glass.");
                return None;
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                for (mode, name) in [
                    (Mode::Complete, "Full paint"),
                    (Mode::Colors, "Color + highlights"),
                    (Mode::Base, "Base only"),
                    (Mode::Highlights, "Highlights only"),
                    (Mode::Finish, "Finish only"),
                ] {
                    if ui.selectable_value(&mut self.mode, mode, name).changed() {
                        self.page = 0;
                    }
                }
            });
            ui.weak("Mounted paint only. Shop entries, liveries and trim stay in place.");
            if current[0].is_none() && self.mode != Mode::Finish
                || current[1].is_none() && matches!(self.mode, Mode::Finish | Mode::Complete)
            {
                ui.colored_label(ui_style::AMBER,"Missing channels on this car. Try a different group or check the Body color and Finish tabs.");
                return None;
            }
            if matches!(self.mode, Mode::Base | Mode::Highlights)
                && matches!(current[0], Some(Sample::Direct(_)))
            {
                ui.weak(
                    "Use standard channels on the Body color tab to separate base and highlights.",
                );
                return None;
            }
            if plan[1..]
                .iter()
                .any(|p| matches!(p, Some(Pick::Standard | Pick::Model(_))))
            {
                ui.weak(
                    "Clear or apply the current body and finish choices before sampling paint.",
                );
                return None;
            }
        }
        let local;
        let rows = match self.origin {
            Origin::Current => {
                local = entries(overview, Some(car.guid));
                local.as_slice()
            }
            Origin::Archive => self.donor.show(ui, &mut self.page)?,
            Origin::Factory => FACTORY.as_slice(),
            Origin::Manual => self.manual.show(ui, &mut self.page)?,
        };
        let per = 4;
        let matches = ui
            .horizontal_wrapped(|ui| {
                let hint = if glass_mode { "Car, plate or tint" } else { "Car, color or finish" };
                if ui_style::search_field(ui, &mut self.query, hint, 250.).changed() {
                    self.page = 0;
                }
                if !self.query.is_empty() && ui.small_button("Clear search").clicked() {
                    self.query.clear();
                    self.page = 0;
                }
                let query = self.query.to_lowercase();
                let mut matches = rows
                    .iter()
                    .filter(|r| {
                        (!self.same || r.model == model)
                            && query.split_whitespace().all(|s| {
                                if glass_mode {
                                    r.glass_search.contains(s)
                                } else {
                                    r.search.contains(s)
                                }
                            })
                    })
                    .filter_map(|r| {
                        Some((
                            r,
                            if glass_mode && self.link_shop {
                                let id = r.linked?;
                                let fitted =
                                    tint::linked_source(&car.words, &car.appearance[shop::TINT])
                                        == Some(id);
                                [(!fitted).then_some(Pick::Linked(id)), None, None]
                            } else if glass_mode {
                                self.film.sample(glass?, current, r)?
                            } else {
                                self.mode.sample(current, r.paint)?
                            },
                        ))
                    })
                    .collect::<Vec<_>>();
                matches.sort_by_key(|(r, _)| (r.model != model, !r.standard, &r.title));
                let pages = matches.len().div_ceil(per).max(1);
                ui.colored_label(ui_style::ICE, format!("{} matches", matches.len()));
                ui_style::pager(ui, &mut self.page, pages);
                matches
            })
            .inner;
        if matches.is_empty() {
            ui.weak("No matching vehicles for this selection.");
            return None;
        }
        let count = if ui.available_width() >= 600. { 2 } else { 1 };
        let page = &matches[per * self.page..matches.len().min(per * (self.page + 1))];
        for row in page.chunks(count) {
            ui.columns(count, |columns| {
                for (ui, &(r, mut pick)) in columns.iter_mut().zip(row) {
                    let own = r.model == model && r.standard;
                    let unchanged = pick.iter().all(Option::is_none);
                    ui_style::item_card(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui_style::car_photo(ui, r.model, egui::vec2(76., 50.));
                                ui.add(egui::Label::new(egui::RichText::new(&r.title).strong()).wrap());
                            });
                            if glass_mode {
                                if self.link_shop {
                                    r.glass.unwrap().draw_glass(ui);
                                } else if let Some(Pick::Paint(s)) = pick[0] {
                                    s.draw_glass(ui)
                                } else {
                                    glass.unwrap().draw_glass(ui)
                                }
                            } else if self.mode != Mode::Finish {
                                let paint = if let Some(Pick::Paint(s)) = pick[1] {
                                    s
                                } else {
                                    current[0].unwrap()
                                };
                                paint.colors(ui);
                            }
                            let action = if unchanged {
                                "Fitted"
                            } else if own {
                                "Restore"
                            } else {
                                "Sample"
                            };
                            if glass_mode {
                                let s = if self.link_shop {
                                    r.glass.unwrap()
                                } else if let Some(Pick::Paint(s)) = pick[0] {
                                    s
                                } else {
                                    glass.unwrap()
                                };
                                ui.label(s.label(0));
                                if self.link_shop
                                    && let Some(p) =
                                        r.linked.and_then(|id| shop::find(shop::TINT, id))
                                {
                                    ui.colored_label(ui_style::ICE, format!("Shop  /  {}", p.name));
                                }
                                if self.film == Film::WithPaint {
                                    ui.colored_label(
                                        ui_style::ICE,
                                        format!("{}  ·  {}", r.labels[0], r.labels[1]),
                                    );
                                }
                            } else if self.mode != Mode::Finish {
                                let actual = if matches!(self.mode, Mode::Base | Mode::Highlights) {
                                    match pick[1] {
                                        Some(Pick::Paint(s)) => s.label(1),
                                        _ => current[0].unwrap().label(1),
                                    }
                                } else {
                                    r.labels[0].clone()
                                };
                                ui.label(actual);
                            }
                            if !glass_mode && matches!(self.mode, Mode::Complete | Mode::Finish) {
                                ui.colored_label(ui_style::ICE, &r.labels[1]);
                            }
                            let button = egui::Button::new(egui::RichText::new(action).strong().color(if own { ui_style::PINK } else { ui_style::ICE }));
                            if ui.add_enabled(!unchanged, button.min_size(egui::vec2(96., 30.))).clicked() {
                                self.staged_from = r.title.clone();
                                if !glass_mode {
                                    pick[0] = plan[0];
                                }
                                result = Some(pick);
                            }
                        });
                }
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: [Mode; 5] = [
        Mode::Complete,
        Mode::Colors,
        Mode::Base,
        Mode::Highlights,
        Mode::Finish,
    ];
    fn others(words: &[u32]) -> Vec<u32> {
        words
            .iter()
            .copied()
            .filter(|&w| {
                paint::body_site(w, false).is_none()
                    && paint::body_site(w, true).is_none()
                    && !shop::mounted_product(w)
                        .is_some_and(|p| matches!(p.slot, shop::BODY | shop::FINISH))
            })
            .collect()
    }
    fn check_sample(before: &[u32], after: &[u32], from: Pair, mode: Mode) {
        assert_eq!(others(before), others(after));
        for ix in 0..2 {
            let previous = samples(before)[ix];
            let got = samples(after)[ix];
            if (ix == 1 && !matches!(mode, Mode::Complete | Mode::Finish))
                || (ix == 0 && mode == Mode::Finish)
            {
                assert_eq!(previous, got);
            } else if ix == 0 && matches!(mode, Mode::Base | Mode::Highlights) {
                assert_eq!(before.len(), after.len());
                for (&a, &b) in before.iter().zip(after) {
                    if paint::body_site(a, false)
                        .is_some_and(|s| s % 2 == usize::from(mode == Mode::Highlights))
                    {
                        assert_eq!(paint::body_site(a, false), paint::body_site(b, false));
                        assert!(from[ix].unwrap().words().contains(&b));
                    } else {
                        assert_eq!(a, b);
                    }
                }
            } else {
                let mut expected = from[ix].unwrap().words().to_vec();
                let mut actual = got.unwrap().words().to_vec();
                expected.sort_unstable();
                actual.sort_unstable();
                assert_eq!(expected, actual);
            }
        }
    }
    #[test]
    fn library_factory_exchange() {
        let model = game_hash("italirsx");
        let mut target = stock::standard_parts(model).unwrap().to_vec();
        target.reverse();
        let rsx = samples(&target);
        let mut coverage = [0; 5];
        let mut edits = [0; 5];
        let mut returns = [0; 5];
        for (row, (m, title, words)) in FACTORY.iter().zip(stock::glass_sources()) {
            assert_eq!(row.title, title);
            assert_eq!(row.model, m);
            for (i, mode) in MODES.into_iter().enumerate() {
                if let Some(p) = mode.sample(rsx, row.paint) {
                    coverage[i] += 1;
                    if p == [None; 3] {
                        continue;
                    }
                    let out = replace(&target, model, p, true).unwrap();
                    check_sample(&target, &out, row.paint, mode);
                    assert!(replace(&target, model, p, false).is_err());
                    edits[i] += 1;
                }
                if let Some(p) = mode.sample(row.paint, rsx)
                    && p != [None; 3]
                {
                    let out = replace(words, m, p, true).unwrap();
                    check_sample(words, &out, rsx, mode);
                    returns[i] += 1;
                }
            }
        }
        println!("Paint library coverage {coverage:?}, to RSX {edits:?}, from RSX {returns:?}");
        assert_eq!(coverage, [3591,3608,3538,3538,3740]);
        assert_eq!(edits, [3584,3587,3517,3517,3532]);
        assert_eq!(returns, edits);
        assert!(FACTORY.iter().any(|r| r.model == model && r.standard));
        let bad = [None, Some(Pick::Paint(Sample::Body([1; 6]))), None];
        assert!(replace(&target, model, bad, true).is_err());
        assert!(
            replace(
                &target,
                model,
                [Some(Pick::Paint(rsx[0].unwrap())), None, None],
                true
            )
            .is_err()
        );
        let mut duplicate = target.clone();
        duplicate.push(rsx[0].unwrap().words()[0]);
        assert!(Mode::Complete.sample(samples(&duplicate), rsx).is_none());
    }
    fn read(save: &Save) -> Overview {
        let (inv, cars) = garage(save).unwrap();
        Overview::read(save, &inv, &cars).unwrap()
    }
    #[test]
    fn library_glass_requires_exact_donor() {
        let red = 0x863bcb88;
        let words = [0x68db4388, 0x2fa4bf9e, 0xd5cb132d, 0xe9be03d0, 0x8511acb6];
        assert_eq!(tint::linked_source(&words, &[red]), Some(red));
        for items in [&[][..], &[red, red], &[0xcc268890], &[0]] {
            assert_eq!(tint::linked_source(&words, items), None);
        }
        assert_eq!(tint::linked_source(&words[1..], &[red]), None);
    }

    const FILMS: [Film; 6] = [
        Film::All,
        Film::Front,
        Film::Rear,
        Film::Other,
        Film::Sides,
        Film::WithPaint,
    ];
    fn verify_glass(before: &[u32], after: &[u32], row: &Entry, film: Film) {
        let old = Sample::read(before, 0).unwrap();
        let new = Sample::read(after, 0).unwrap();
        let donor = row.glass.unwrap();
        if matches!(film, Film::WithPaint | Film::All) {
            assert_eq!(new, donor);
        } else {
            let (Sample::Panes(orig), Sample::Panes(result), Sample::Panes(source)) =
                (old, new, donor)
            else {
                panic!("not a pane transfer")
            };
            for i in 0..3 {
                let take = matches!(
                    (i, film),
                    (0, Film::Front | Film::Sides)
                        | (1, Film::Rear | Film::Sides)
                        | (2, Film::Other)
                );
                assert_eq!(result[i], if take { source[i] } else { orig[i] });
            }
        }
        let unselected = |w: &[u32]| {
            let mut remove = group(w, 0).unwrap().sites;
            if !old.is_direct() && !new.is_direct() {
                remove.retain(|&i| tint::channel_name(w[i]).is_some());
            }
            if film == Film::WithPaint {
                for field in [1, 2] {
                    remove.extend(group(w, field).unwrap().sites);
                }
            }
            w.iter()
                .enumerate()
                .filter_map(|(i, &v)| (!remove.contains(&i)).then_some(v))
                .collect::<Vec<_>>()
        };
        assert_eq!(unselected(before), unselected(after));
        if film == Film::WithPaint {
            for (actual, source) in samples(after).into_iter().zip(row.paint) {
                let mut a = actual.unwrap().words().to_vec();
                let mut b = source.unwrap().words().to_vec();
                a.sort_unstable();
                b.sort_unstable();
                assert_eq!(a, b);
            }
        } else if !old.is_direct() && !new.is_direct() {
            assert_eq!(before.len(), after.len());
            for (&a, &b) in before.iter().zip(after) {
                if a != b {
                    assert!(tint::channel_name(a).is_some());
                    assert_eq!(tint::channel_name(a), tint::channel_name(b));
                }
            }
        }
    }
    #[test]
    fn library_glass_factory() {
        let model = game_hash("italirsx");
        let mut rsx = stock::standard_parts(model).unwrap().to_vec();
        rsx.reverse();
        let ref_row = Entry::new(model, "RSX".into(), &rsx, false);
        let mut count = [0; 6];
        let mut edits = [0; 6];
        for (row, (m, _, words)) in FACTORY.iter().zip(stock::glass_sources()) {
            for (idx, film) in FILMS.into_iter().enumerate() {
                for (source, target, parts, vehicle) in [
                    (row, &ref_row, rsx.as_slice(), model),
                    (&ref_row, row, words, m),
                ] {
                    let Some(t) = target.glass else { continue };
                    let Some(plan) = film.sample(t, target.paint, source) else {
                        continue;
                    };
                    count[idx] += 1;
                    if plan == [None; 3] {
                        continue;
                    }
                    assert!(replace(parts, vehicle, plan, false).is_err());
                    let changed = replace(parts, vehicle, plan, true).unwrap();
                    verify_glass(parts, &changed, source, film);
                    edits[idx] += 1;
                }
            }
        }
        println!("Tint transfer eligible {count:?}, changed {edits:?}");
        assert_eq!(count, [5734,5688,5688,5688,5688,5544]);
        assert_eq!(edits,[5720,5530,5158,5506,5596,5540]);
        let Sample::Panes([a, b, c]) = ref_row.glass.unwrap() else {
            panic!()
        };
        for bad in [[a, a, c], [c, b, a], [a, b, 0x11223344]] {
            assert!(
                replace(
                    &rsx,
                    model,
                    [Some(Pick::Paint(Sample::Panes(bad))), None, None],
                    true
                )
                .is_err()
            );
        }
        assert!(Sample::read(&[a, b], 0).is_none());
    }


}

#[cfg(test)]
#[path = "garage_library_route_tests.rs"]
mod route_tests;

#[cfg(test)]
#[path = "garage_palette_donor_acceptance.rs"]
mod palette_acceptance;

#[cfg(test)]
#[cfg(feature = "private-comparison-tests")]
#[test]
fn emergency_candidate_named_local_draft_retains_guarded_paint_and_glass_samples() {
    let rows: Vec<_> = stock::legacy_appearance_sources()
        .filter(|(_, name, _)| ["Police '19 Buffalo", "Police Lowline", "Police Tempesta", "Valiant Tempesta"].contains(name))
        .collect();
    assert_eq!(rows.len(), 4);
    let actual = manual_entries(rows.iter().map(|&(model, title, words)|
        stock::LocalAppearance::read(model, title.to_owned(), words.to_vec())).collect());
    for (sample, (model, title, words)) in actual.iter().zip(rows) {
        assert_eq!((sample.model, sample.title.as_str()), (model, title));
        assert_eq!(sample.glass, Sample::read(words, 0));
        assert_eq!(sample.paint, [Sample::read(words, 1), Sample::read(words, 2)]);
        assert!(!sample.standard && sample.linked.is_none());
    }
}
