//! Vehicle-specific trim has two representations: separate fields or one preset.
//! Only replace the group the user reviewed. Never manufacture an inventory row.
use super::*;
use crate::studio_ui::{self as style, BG, EDGE, ICE, MUTED, PINK, WHITE};
use paint::trim::{layer, layer_word};
use std::sync::LazyLock;
pub(super) const RIM: &str = "manufacturer_wheel_colourway";
pub(super) const CABIN: &str = "manufacturer_interior_colourway";
pub(super) const FINISH: &str = "manufacturer_wheel_paint_type";
const SLOTS: [&str; 3] = [RIM, CABIN, FINISH];
// Confirmed by seven independent pairs from the wheel paint type category.
const FINISHES: [(&str, u32, u32); 7] = [
    ("matte_metallic", 0x902033B9, 0x84607BEB),
    ("anodized", 0x3D0E5521, 0xA1546AFC),
    ("satin_solid", 0x10A365C5, 0xA23608DA),
    ("gloss", 0x11B191F9, 0xA93C3DBC),
    ("satin_metallic", 0x1D81117E, 0xC3EE5E70),
    ("metallic", 0x1859188F, 0xD0B597F3),
    ("matte_solid", 0xC3771857, 0xF06A7C51),
];
fn finish_key(id: u32) -> Option<&'static str> {
    FINISHES.iter().find(|row| row.1 == id).map(|r| r.0)
}
fn layer_area(site: usize) -> usize {
    if site >= 9 {
        1
    } else if site % 3 == 2 {
        2
    } else {
        0
    }
}
const FULL: [usize; 3] = [6, 4, 3];

struct Preset {
    area: usize,
    word: u32,
    item: u32,
    paint: Option<&'static shop::Product>,
    title: String,
    builds: Vec<&'static str>,
}

static PRESETS: LazyLock<Vec<Preset>> = LazyLock::new(|| {
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    let mut rows = Vec::new();
    let mut examples = HashMap::<u32, Vec<&'static str>>::new();
    for (_, title, words) in stock::glass_sources() {
        for &word in words {
            examples.entry(word).or_default().push(title);
        }
    }
    let mut seen = BTreeSet::new();
    let mut items = BTreeSet::new();
    for line in include_str!("../assets/garage-colorways.tsv").lines() {
        let mut fields = line.split('\t');
        let area = match fields.next().unwrap() {
            "rim" => 0,
            "cabin" => 1,
            _ => unreachable!(),
        };
        let word = hex(fields.next().unwrap());
        let item = hex(fields.next().unwrap());
        let link = fields.next().unwrap();
        let name = fields.next().unwrap();
        assert!(fields.next().is_none() && seen.insert(word) && items.insert(item));
        let paint = (link != "-").then(|| shop::find(shop::BODY, hex(link)).unwrap());
        let builds = examples.remove(&word).unwrap_or_default();
        let title = if let Some(p) = paint {
            let key = p.stem.expect("verified color name");
            let (w, i) = [(0xbf7b08e3, 0x7a719f4f), (0xa13d1897, 0x00609e10)][area];
            assert_eq!((word, item), (shop::extend(w, key), shop::extend(i, key)));
            if name != p.name {
                assert_eq!((area, name, p.name), (1, "Painted", "Industrial"));
            }
            name.to_owned()
        } else if let Some(model) = builds.first() {
            format!("{model} · {word:08X}")
        } else {
            format!("Preset {word:08X}")
        };
        rows.push(Preset {
            area,
            word,
            item,
            paint,
            title,
            builds,
        });
    }
    for (key, word, item) in FINISHES {
        assert_eq!(
            (word, item),
            (shop::extend(0xb5b6ccf8, key), shop::extend(0x35fee542, key))
        );
        assert!(seen.insert(word) && items.insert(item));
        rows.push(Preset {
            area: 2,
            word,
            item,
            paint: None,
            title: paint::pretty(key),
            builds: examples.remove(&word).unwrap_or_default(),
        });
    }
    rows.sort_by_key(|p| {
        (
            p.area,
            p.paint.is_none(),
            p.builds.is_empty(),
            p.title.to_lowercase(),
        )
    });
    rows
});
static BY_WORD: LazyLock<HashMap<u32, &'static Preset>> =
    LazyLock::new(|| PRESETS.iter().map(|p| (p.word, p)).collect());
pub(super) fn label(word: u32) -> Option<&'static str> {
    Some(BY_WORD.get(&word)?.title.as_str())
}
pub(super) fn word_label(slot: &str, word: u32) -> Option<&'static str> {
    let p = BY_WORD.get(&word)?;
    (SLOTS[p.area] == slot).then_some(&p.title)
}
pub(super) fn item_label(slot: &str, item: u32) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|p| p.item == item && SLOTS[p.area] == slot)
        .map(|p| p.title.as_str())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    area: usize,
    direct: Option<u32>,
    // Positions in the existing array. They need not be adjacent or sorted by layer.
    sites: Vec<usize>,
}
fn group(words: &[u32], area: usize) -> Result<Group, &'static str> {
    let mut direct = None;
    let mut sites = vec![];
    let mut mask = 0u16;
    for (at, &w) in words.iter().enumerate() {
        if BY_WORD.get(&w).is_some_and(|p| p.area == area) {
            if direct.replace((w, at)).is_some() {
                return Err("Multiple presets occupy this area.");
            }
        } else if let Some((site, _)) = layer(w)
            && layer_area(site) == area
        {
            if mask & (1 << site) != 0 {
                return Err("A saved trim layer is duplicated.");
            }
            mask |= 1 << site;
            sites.push(at);
        }
    }
    if let Some((w, i)) = direct {
        // The Airport Bus retains specular overrides alongside its wheel preset.
        if !sites.is_empty() && !(area == 0 && mask & !0b010010010 == 0) {
            return Err("Preset overlaps existing color or finish layers.");
        }
        return Ok(Group {
            area,
            direct: Some(w),
            sites: vec![i],
        });
    }
    if sites.is_empty() {
        return Err("No identified layers for this area.");
    }
    Ok(Group {
        area,
        direct: None,
        sites,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Color(u32, bool),
    Preset(u32),
    Factory,
}
#[derive(Debug)]
struct ChangeSet {
    words: Vec<u32>,
    old: Vec<u32>,
    new: Vec<u32>,
    inferred: usize,
    linked: Option<u32>,
}

fn plan(
    words: &[u32],
    model: u32,
    area: usize,
    pick: Pick,
    links: &[u32],
) -> Result<ChangeSet, &'static str> {
    let g = group(words, area)?;
    let mut next = words.to_vec();
    let mut inferred = 0;
    let mut linked = None;
    let mut old = vec![];
    let mut new = vec![];
    match pick {
        Pick::Color(id, highlights) => {
            if g.direct.is_some() {
                return Err("Use a preset for this linked area.");
            }
            let chosen = BY_WORD
                .get(&id)
                .filter(|p| p.area == area)
                .ok_or("Wrong preset family.")?;
            let key = finish_key(id)
                .or_else(|| chosen.paint.and_then(|p| p.stem))
                .ok_or("This color is available as a preset only.")?;
            if !links.is_empty() {
                let [item] = links else {
                    return Err("Multiple purchases on this mount.");
                };
                if g.sites.len() != FULL[area] {
                    return Err("The linked purchase needs a complete set of layers.");
                }
                if item_label(SLOTS[area], *item).is_none() {
                    return Err("Unknown previous purchase.");
                }
                if area == 0 && !highlights {
                    return Err("A linked wheel color includes its highlights.");
                }
                if chosen.item != *item {
                    linked = Some(chosen.item);
                }
            }
            for &i in &g.sites {
                let (site, _) = layer(words[i]).unwrap();
                if area == 0 && !highlights && site % 3 == 1 {
                    continue;
                }
                let (word, seen) = layer_word(site, key).ok_or("No exact layer mapping.")?;
                if words[i] == word {
                    continue;
                }
                inferred += usize::from(!seen);
                old.push(words[i]);
                new.push(word);
                next[i] = word;
            }
        }
        Pick::Preset(id) => {
            let p = BY_WORD
                .get(&id)
                .filter(|p| p.area == area)
                .ok_or("Wrong preset family.")?;
            if area != 2 && p.paint.is_none() && p.builds.is_empty() {
                return Err("No verified factory example for this unnamed preset.");
            }
            if g.direct.is_none() && g.sites.len() != FULL[area] {
                return Err("Use individual colors on this partial layer set.");
            }
            if !links.is_empty() {
                let [item] = links else {
                    return Err("Multiple purchases on this mount.");
                };
                let prev = PRESETS
                    .iter()
                    .find(|q| q.area == area && q.item == *item)
                    .ok_or("Unknown previous purchase.")?;
                if g.direct.is_some_and(|word| word != prev.word) {
                    return Err("The preset and the purchase disagree.");
                }
                if p.item != *item {
                    linked = Some(p.item);
                }
            }
            old.extend(g.sites.iter().map(|&i| words[i]));
            new.push(id);
            next[g.sites[0]] = id;
            for &i in g.sites[1..].iter().rev() {
                next.remove(i);
            }
            if group(&next, area)?.direct != Some(id) {
                return Err("Preset verification failed.");
            }
        }
        Pick::Factory => {
            if g.direct.is_none() || !links.is_empty() {
                return Err("Restore requires an unlinked preset.");
            }
            let source = stock::standard_parts(model).ok_or("No factory layer set on file.")?;
            let base = group(source, area)?;
            if base.direct.is_some() {
                return Err("The factory build also uses a preset.");
            }
            old.push(words[g.sites[0]]);
            new.extend(base.sites.iter().map(|&i| source[i]));
            next.splice(g.sites[0]..=g.sites[0], new.iter().copied());
            if group(&next, area)?.sites.len() != new.len() {
                return Err("Existing overrides conflict with the factory layers.");
            }
        }
    }
    if next == words && linked.is_none() {
        return Err("Already fitted.");
    }
    if matches!(pick, Pick::Color(..)) && group(&next, area)? != g {
        return Err("Trim layout changed.");
    }
    Ok(ChangeSet {
        words: next,
        old,
        new,
        inferred,
        linked,
    })
}

fn apply(save: &mut Save, view: &Vehicle, area: usize, pick: Pick) -> Result<(), String> {
    let (inv, cars) = garage(save)?;
    let ov = Overview::read(save, &inv, &cars)?;
    let v = ov
        .car(view.guid)
        .filter(|c| {
            c.appearance_editable()
                && c.raw == view.raw
                && c.fields == view.fields
                && c.items == view.items
                && c.serial == view.serial
                && c.model == view.model
                && c.key == view.key
                && c.storage() == view.storage()
        })
        .ok_or("Vehicle changed. Reopen Garage.")?;
    let slot = SLOTS[area];
    let result = plan(
        &v.words,
        v.model.ok_or(LAYOUT)?,
        area,
        pick,
        &v.appearance[slot],
    )?;
    let before = v.appearance_record(&cars).ok_or(LAYOUT)?;
    let mut record = before.clone();
    record.set_words(&result.words)?;
    if record.raw[4..30] != before.raw[4..30]
        || record.raw[34..38] != before.raw[34..38]
        || record.raw[42 + 4 * record.word_count..] != before.raw[42 + 4 * before.word_count..]
    {
        return Err(LAYOUT.into());
    }
    let mut staged = save.clone();
    record.write(&mut staged)?;
    verify_record_only(save, &staged, before, &record)?;
    let mut expected = v.appearance.clone();
    if let Some(item) = result.linked {
        let (inv, cars) = garage(&staged)?;
        let current = Overview::read(&staged, &inv, &cars)?;
        appearance_capture::edit_selection(
            &mut staged,
            current.car(v.guid).ok_or(LAYOUT)?,
            slot,
            Some(item),
        )?;
        expected.insert(slot, vec![item]);
    }
    let (inv, after) = garage(&staged)?;
    let actual = Overview::read(&staged, &inv, &after)?;
    let got = actual.car(v.guid).ok_or(LAYOUT)?;
    if got.raw.as_ref() != Some(&record.raw)
        || got.fields != v.fields
        || got.key != v.key
        || got.serial != v.serial
        || got.model != v.model
        || got.appearance != expected
        || got.storage() != v.storage()
        || got.words != result.words
    {
        return Err("Colorway verification failed.".into());
    }
    *save = staged;
    Ok(())
}

#[cfg(test)]
#[path = "garage_colorway_tests.rs"]
mod tests;
#[path = "garage_metals.rs"]
mod metals;
#[derive(Default)]
pub(super) struct Panel {
    mixing: bool,
    mixer: metals::Mixer,
    area: usize,
    compact: bool,
    shine: bool,
    query: String,
    family: &'static str,
    page: usize,
    pending: Option<Pick>,
    confirmed: bool,
}

fn describe(w: u32) -> String {
    if let Some(p) = BY_WORD.get(&w) {
        return p.title.clone();
    }
    let Some((site, key)) = layer(w) else {
        return format!("{w:08X}");
    };
    let field = if site < 9 {
        format!(
            "Rim {} {}",
            1 + site / 3,
            ["color", "highlight", "finish"][site % 3]
        )
    } else {
        format!("Cabin {}", site - 8)
    };
    format!("{field} · {}", paint::pretty(key))
}
fn rgb(w: u32) -> Option<egui::Color32> {
    let [r, g, b] = if let Some(p) = BY_WORD.get(&w) {
        p.paint?.rgb
    } else {
        crate::paint_palette::rgb(layer(w)?.1)?
    };
    Some(egui::Color32::from_rgb(r, g, b))
}
// Schematic material keys. Their tint is independent of the selected rim color.
fn material(painter: &egui::Painter, r: egui::Rect, key: &str) {
    let (base, peak, spread): (f32, f32, f32) = match key {
        "chrome_polished" => (32., 220., 0.105),
        "chrome_brushed" => (78., 149., 0.27),
        "anodized" => (46., 201., 0.18),
        "gloss" => (35., 232., 0.075),
        "metallic" => (68., 230., 0.14),
        "metallic_premium" => (39., 245., 0.22),
        "satin_solid" => (77., 158., 0.27),
        "satin_metallic" => (85., 195., 0.24),
        "matte_metallic" => (95., 143., 0.33),
        _ => (80., 104., 0.4),
    };
    let mut mesh = egui::Mesh::default();
    for i in 0..=32 {
        let t = i as f32 / 32.;
        let a = base + (peak - base) * (-((t - 0.37) / spread).powi(2)).exp();
        let color = if key == "chrome_polished" {
            let reflected = if t > 0.55 { 175. * ((t - 0.55) * 2.2).sqrt() } else { 0. };
            egui::Color32::from_rgb((a + reflected) as u8, (a + reflected + 9.) as u8, (a + reflected + 20.) as u8)
        } else if key == "anodized" {
            egui::Color32::from_rgb((a * 0.67) as u8, a as u8, (a * 1.3) as u8)
        } else {
            egui::Color32::from_rgb((a * 0.93) as u8, a as u8, (a * 1.06) as u8)
        };
        for y in [0., 1.] {
            mesh.colored_vertex(r.min + egui::vec2(t * r.width(), y * r.height()), color);
        }
        if i > 0 {
            let j = 2 * i;
            mesh.add_triangle(j - 2, j - 1, j);
            mesh.add_triangle(j, j - 1, j + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    if key.ends_with("metallic") || key=="metallic_premium" {
        for i in 1..=r.width() as usize {
            let xy = egui::vec2(
                (i * 71 % 101) as f32 / 102. * r.width(),
                (i * 31 % 47) as f32 / 48. * r.height(),
            );
            painter.circle_filled(r.min + xy, 0.55, egui::Color32::from_white_alpha(105));
        }
    }
}
fn chip(ui: &mut egui::Ui, word: u32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(27., 16.), egui::Sense::hover());
    ui.painter().rect(
        r,
        4,
        rgb(word).unwrap_or(BG),
        egui::Stroke::new(1., EDGE),
        egui::StrokeKind::Inside,
    );
    if let Some(key) = finish_key(word).or_else(|| {
        layer(word)
            .filter(|(i, _)| layer_area(*i) == 2)
            .map(|(_, k)| k)
    }) {
        material(ui.painter(), r.shrink(1.), key);
    } else if rgb(word).is_none() {
        ui.painter().line_segment(
            [r.left_bottom(), r.right_top()],
            egui::Stroke::new(1., MUTED),
        );
    }
    ui.label(describe(word))
        .on_hover_text(format!("Packed ID {word:08X}"));
}

impl Panel {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some() || self.mixer.pending()
    }
    fn gallery(&mut self, ui: &mut egui::Ui, current: Option<u32>) {
        ui.horizontal_wrapped(|ui| {
            if self.area == 2 {
                return;
            }
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search trim colors or ID")
                        .desired_width(200.),
                )
                .changed()
            {
                self.page = 0;
            }
            if !self.query.is_empty() && ui.small_button("Clear").clicked() {
                self.query.clear();
                self.page = 0;
            }
            for f in ["All"]
                .into_iter()
                .chain(shop::FAMILIES)
                .chain(self.compact.then_some("Factory"))
            {
                if ui
                    .selectable_value(&mut self.family, if f == "All" { "" } else { f }, f)
                    .changed()
                {
                    self.page = 0;
                }
            }
        });
        let q = self.query.to_lowercase();
        let mut choices = PRESETS
            .iter()
            .filter(|p| {
                if p.area != self.area || Some(p.word) == current {
                    return false;
                }
                if self.area != 2 && p.paint.is_none() && p.builds.is_empty() {
                    return false;
                }
                if self.area != 2 && !self.compact && p.paint.and_then(|c| c.stem).is_none() {
                    return false;
                }
                if self.family == "Factory" {
                    if p.builds.is_empty() {
                        return false;
                    }
                } else if !self.family.is_empty() && p.paint.is_none_or(|c| c.family != self.family)
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                let terms = format!(
                    "{} {} {} {:08x} {:08x}",
                    p.title,
                    p.paint.map(|c| c.name).unwrap_or(""),
                    p.builds.join(" "),
                    p.item,
                    p.word
                )
                .to_lowercase();
                q.split_whitespace()
                    .all(|term| terms.contains(term.trim_start_matches("0x")))
            })
            .collect::<Vec<_>>();
        choices.sort_by_key(|p| {
            p.paint
                .map(|c| {
                    let [r, g, b] = c.rgb.map(u32::from);
                    (
                        shop::FAMILIES.iter().position(|&f| f == c.family),
                        r * 299 + g * 587 + b * 114,
                    )
                })
                .unwrap_or((Some(12), 0))
        });
        if choices.is_empty() {
            ui.weak("No matches. Clear the search or try All.");
            return;
        }
        let cols = ((ui.available_width() + 8.) / 133.).floor().clamp(1., 7.) as usize;
        let per = cols * 3;
        let pages = choices.len().div_ceil(per);
        self.page = self.page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                ICE,
                if choices.len() == 1 {
                    "1 choice".to_owned()
                } else {
                    format!("{} choices", choices.len())
                },
            );
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            }
        });
        let width = ((ui.available_width() + 8.) / cols as f32 - 8.).floor();
        for row in choices.chunks(per).nth(self.page).unwrap().chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for p in row {
                    let (r, b) =
                        ui.allocate_exact_size(egui::vec2(width, 62.), egui::Sense::click());
                    let painter = ui.painter_at(r);
                    let hot = b.hovered() || b.has_focus();
                    painter.rect(
                        r,
                        8,
                        BG,
                        egui::Stroke::new(1., if hot { PINK } else { EDGE }),
                        egui::StrokeKind::Inside,
                    );
                    let swatch = egui::Rect::from_min_max(
                        r.min + egui::vec2(5., 5.),
                        r.right_top() + egui::vec2(-5., 31.),
                    );
                    if let Some(color) = rgb(p.word) {
                        painter.rect_filled(swatch, 5, color);
                    } else if let Some(key) = finish_key(p.word) {
                        material(&painter, swatch, key);
                    } else {
                        painter.text(
                            swatch.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{:08X}", p.word),
                            egui::FontId::monospace(13.),
                            ICE,
                        );
                    }
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        p.title.clone(),
                        egui::FontId::proportional(13.),
                        WHITE,
                    );
                    job.wrap.max_width = r.width() - 12.;
                    job.wrap.max_rows = 1;
                    let title = painter.layout_job(job);
                    painter.galley(
                        r.min + egui::vec2(7., 46. - title.size().y / 2.),
                        title,
                        WHITE,
                    );
                    b.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &p.title)
                    });
                    if b.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.strong(&p.title);
                            ui.label(format!("Preset {:08X} · Item {:08X}", p.word, p.item));
                            if !p.builds.is_empty() {
                                ui.label(p.builds.join(" / "));
                            }
                        })
                        .clicked()
                    {
                        self.pending = Some(if self.compact {
                            Pick::Preset(p.word)
                        } else {
                            Pick::Color(p.word, self.shine)
                        });
                        self.confirmed = false;
                    }
                }
            });
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        v: &Vehicle,
    ) -> Option<Result<(), String>> {
        let model = v.model?;
        let groups = std::array::from_fn::<_, 3, _>(|i| group(&v.words, i));
        if groups.iter().all(Result::is_err) {
            return None;
        }
        if groups[self.area].is_err() && !self.pending() {
            self.area = groups.iter().position(Result::is_ok)?;
            self.family = "";
            self.page = 0;
        }
        let header = egui::CollapsingHeader::new("Wheel & cabin palette")
            .id_salt(("colorways", v.guid))
            .open(self.pending().then_some(true));
        #[cfg(feature = "ui-capture")]
        let header = if let Ok(name) = std::env::var("VICE_STUDIO_PREVIEW_PAGE")
            && matches!(
                name.as_str(),
                "Wheel palette" | "Cabin preset" | "Cabin preview" | "Wheel finish" | "Rim studio" | "Rim preview"
            ) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
            if name.starts_with("Rim ") {
                self.mixing=true;
                self.mixer.capture(v, name=="Rim preview");
            }
            self.area = if name == "Wheel finish" {
                2
            } else {
                usize::from(name != "Wheel palette")
            };
            self.compact = self.area == 1;
            if name == "Cabin preview" {
                self.pending = Some(Pick::Preset(0x704acca0));
            }
            if name == "Wheel palette" {
                self.family = "Blue";
            }
            header.default_open(true)
        } else {
            header
        };
        let mut commit = None;
        let mut metal_commit = None;
        header.show(ui,|ui|{
            style::accent_card(ui,ICE,|ui|{
                let pending=self.pending();
                if !pending{
                    ui.horizontal_wrapped(|ui|{
                        for (i,tab) in ["Wheel colors","Cabin","Wheel finishes"].into_iter().enumerate(){
                            if groups[i].is_ok()&&ui.selectable_label(!self.mixing && self.area==i,tab).clicked(){
                                self.mixing=false;self.area=i;
                                self.page=0;self.family="";self.query.clear();self.compact=false;
                            }
                        }
                        if metals::available(v) && ui.selectable_label(self.mixing,"Rim studio").clicked(){self.mixing=true;}
                    });
                }
                if self.mixing && (self.mixer.pending() || metals::available(v)) {
                    metal_commit=self.mixer.show(ui,v);
                    return;
                }
                self.mixing=false;
                let Ok(g)=&groups[self.area]else{ui.weak("This area changed. Reopen Garage.");self.pending=None;return;};
                let links=&v.appearance[SLOTS[self.area]];
                let area=["Wheels","Cabin","Wheel finishes"][self.area];
                let title=if let Some(word)=g.direct {describe(word)}else{format!("{} saved layers",g.sites.len())};
                if let [id]=links.as_slice(){
                    ui.colored_label(ICE,format!("Purchased  /  {}",item_label(SLOTS[self.area],*id).unwrap_or("Unknown")));
                }
                ui.horizontal_wrapped(|ui|{
                    ui.label(egui::RichText::new(format!("{area}  /  {title}")).font(style::display(19.)).color(WHITE));
                    ui.colored_label(PINK,"Experimental");
                });
                if let Some(pick)=self.pending{
                    match plan(&v.words,model,self.area,pick,links){
                        Err(e)=>{ui.colored_label(PINK,e);}
                        Ok(change)=>{
                            let converting=!matches!(pick,Pick::Color(..));
                            let warn=converting||change.inferred!=0;
                            if converting{
                                ui.columns(2,|cols|{
                                    for (col,label,words) in [(0,"Current",&change.old),(1,"After",&change.new)]{
                                        cols[col].colored_label(if col==0{MUTED}else{ICE},label);
                                        for &w in words{cols[col].horizontal_wrapped(|ui|chip(ui,w));}
                                    }
                                });
                                if change.old.len()>1{ui.colored_label(PINK,"One preset replaces the listed layers. Undo restores them together.");}
                                if pick==Pick::Factory {ui.label("Uses this model’s standard layers. Previous custom values require Undo or the original save.");}
                            }else{
                                for (&a,&b) in change.old.iter().zip(&change.new){ui.horizontal_wrapped(|ui|{chip(ui,a);ui.colored_label(MUTED,"→");chip(ui,b);});}
                                ui.label(if self.area==2{"Wheel colors, highlights and wheel models stay unchanged."}else{"Finishes and wheel models stay unchanged."});
                            }
                            if change.inferred>0{ui.colored_label(PINK,format!("{} inferred layer IDs. Test on a spare save.",change.inferred));}
                            if let (Some(item),[old])=(change.linked,links.as_slice()){
                                let name=|id|item_label(SLOTS[self.area],id).unwrap_or("Unknown");
                                ui.colored_label(ICE,format!("Purchase  /  {} → {}",name(*old),name(item)));
                            }
                            if warn{ui.checkbox(&mut self.confirmed,"I reviewed this experimental change");}
                            if ui.add_enabled(!warn||self.confirmed,style::primary("Apply palette to draft")).clicked(){commit=Some(pick);}
                        }
                    }
                    if ui.button("Back to colors").clicked(){self.pending=None;self.confirmed=false;}
                    return;
                }
                let force=g.direct.is_some();
                if !links.is_empty() && self.area==0 {self.shine=true;}
                if force{self.compact=true;}
                let full=g.direct.is_some()||g.sites.len()==FULL[self.area];
                if !full && !force {self.compact=false;}
                ui.horizontal_wrapped(|ui|{
                    if !force && ui.selectable_value(&mut self.compact,false,if self.area==0{"Keep finishes"}else{"Edit layers"}).changed(){self.page=0;self.family="";}
                    if full && ui.selectable_value(&mut self.compact,true,"Preset").changed(){self.page=0;self.family="";}
                    if !self.compact&&self.area==0{ui.add_enabled(links.is_empty(),egui::Checkbox::new(&mut self.shine,"Match highlights"));}
                    if g.direct.is_some() && plan(&v.words,model,self.area,Pick::Factory,links).is_ok() && ui.button("Preview factory layers").clicked(){self.pending=Some(Pick::Factory);self.confirmed=false;}
                });
                ui.weak(if self.compact{"One manufacturer preset replaces this group. Factory lists combinations seen in vehicle records. Check the preview before applying."}
                    else if self.area==2{"Change all rim finishes together. Samples illustrate sheen only. Use Rim & cabin colors below for individual layers."}
                    else if self.area==0{"Recolor all identified rim layers together. Highlights are optional. The wheel model and finish stay the same."}
                    else{"Set all identified cabin swatches to one color. Upholstery, stitching and exterior paint stay unchanged."});
                if !self.compact{
                    ui.horizontal_wrapped(|ui|{for &i in &g.sites{chip(ui,v.words[i]);}});
                }
                self.gallery(ui,g.direct);
            });
        });
        if let Some(request)=metal_commit {
            let result=request.apply(save,v);
            if result.is_ok(){self.mixer=metals::Mixer::default();}
            return Some(result);
        }
        let result = apply(save, v, self.area, commit?);
        if result.is_ok() {
            *self = Self::default();
        }
        Some(result)
    }
}
