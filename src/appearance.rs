//! Story and salon hair. Recorded kit names use native role and mesh data.
//! Earlier appearance handling follows Save Garage
//! 1.52.0, engine/storyhair.py and hairdata.py. See NOTICE and CREDITS.md.
use crate::{catalog, save::Save, wardrobe::OUTFIT_SLOTS};
use eframe::egui;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};
#[path = "barber.rs"]
mod barber;
#[path = "character_looks.rs"]
mod character_looks;
pub(crate) fn compare_reload(before:&[u8],after:&[u8])->String{
    match (Save::load(before),Save::load(after)){
        (Ok(a),Ok(b))=>character_looks::compare_reload(&a,&b),
        _=>String::new(),
    }
}
#[path = "face_kits.rs"]
mod face_kits;
#[path = "hair_options.rs"]
mod options;
#[path = "salon_cosmetics.rs"]
mod salon_cosmetics;
use options::{Body, Choice, Choices};

const APPEARANCE: u32 = 0x9653b39d;
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
const RECORDS: &str = "$0x05d6ce7c";
const KITS: &str = "$0xfb5bb20d";
const KIT: &str = "$0x65121749";
const STATE: &str = "$0x3eaddcd7";
const BASE: u32 = 0x44e21c90;
const BASE_LOOK: u32 = 0x3db5f65a;
const STYLES: [u32; 9] = [
    0xa187dec1, 0x6680f06e, 0x15a16cb0, 0x45cbd48b, 0xf7d5f3de, 0xa1d959d6, 0xafbc682d, 0x1b4a8b04,
    0xc3705dc9,
];

struct KitInfo {
    inferred: bool,
    is_style: bool,
    name: &'static str,
}
fn kits() -> &'static BTreeMap<u32, KitInfo> {
    static DATA: OnceLock<BTreeMap<u32, KitInfo>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut catalog: BTreeMap<_, _> = include_str!("../assets/hair-kits.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let mut fields = line.splitn(4, '\t');
                let id = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
                let is_style = fields.next().unwrap() == "style";
                (
                    id,
                    KitInfo {
                        is_style,
                        name: fields.next().unwrap(),
                        inferred: fields.next().expect("hair evidence") != "record",
                    },
                )
            })
            .collect();
        // Include character-specific native fits when reading purchased styles back.
        // This reader must not call options::catalogue(), which itself consults kits().
        for line in include_str!("../assets/hair-options.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let fields: Vec<_> = line.splitn(5, '\t').collect();
            let id = u32::from_str_radix(fields[1], 16).unwrap();
            let is_style = fields[2] == "style";
            let kit = catalog.entry(id).or_insert(KitInfo { inferred: false, is_style, name: fields[4] });
            assert_eq!(kit.is_style, is_style);
        }
        for (id, _, name) in options::scalp_dyes() {
            catalog.entry(id).or_insert(KitInfo { inferred: false, is_style: false, name });
        }
        catalog
    })
}
fn hash(v: &Value) -> Option<u32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    if hex.len() != 8 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}
#[derive(Clone)]
struct Kit {
    path: String,
    id: u32,
    state: u32,
}
struct Look {
    key: u32,
    style: Kit,
    colour: Option<Kit>,
}
struct Hair {
    looks: Vec<Look>,
    skipped: usize,
    choices: Choices,
}
impl Hair {
    fn read(save: &Save, body: Body, sample: &Choices) -> Result<Self, String> {
        let mut choices = options::available(save, body);
        for (&id, choice) in sample {
            let entry = choices.entry(id).or_insert_with(|| choice.clone());
            if entry.source == options::EXTRA_DYE {
                *entry = choice.clone();
            }
        }
        let data = save.section_json(APPEARANCE)?;
        let players = data
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or("Missing character appearance records.")?;
        let mut found = players
            .iter()
            .enumerate()
            .filter(|(_, p)| hash(&p["$key"]) == Some(body.player()));
        let (player, entry) = found
            .next()
            .ok_or_else(|| format!("{} has no appearance record here.", body.name()))?;
        if found.next().is_some() {
            return Err(format!("Duplicate appearance records for {}.", body.name()));
        }
        let rows = entry[RECORDS]
            .as_array()
            .ok_or("Missing character appearance looks.")?;
        let mut looks = Vec::new();
        let mut skipped = 0;
        for (row, r) in rows.iter().enumerate() {
            let Some(key) = hash(&r["$key"]) else {
                skipped += 1;
                continue;
            };
            if OUTFIT_SLOTS.contains(&key) {
                continue;
            }
            let Some(pieces) = r[KITS].as_array() else {
                skipped += 1;
                continue;
            };
            let mut style = None;
            let mut colour = None;
            let mut ambiguous = false;
            for (i, piece) in pieces.iter().enumerate() {
                let Some(id) = hash(&piece[KIT]["$data"]) else {
                    ambiguous = true;
                    break;
                };
                let Some(is_style) = options::kind(body, id, &choices) else {
                    continue;
                };
                let Some(state) = hash(&piece[STATE]["$data"]) else {
                    ambiguous = true;
                    break;
                };
                let target = if is_style { &mut style } else { &mut colour };
                if target.is_some() {
                    ambiguous = true;
                    break;
                }
                *target = Some(Kit {
                    path: format!("{PLAYERS}/{player}/{RECORDS}/{row}/{KITS}/{i}/{KIT}/$data"),
                    id,
                    state,
                });
            }
            if ambiguous {
                skipped += 1;
                continue;
            }
            if let Some(style) = style {
                for kit in std::iter::once(&style).chain(colour.iter()) {
                    let choice = choices.entry(kit.id).or_insert_with(|| Choice {
                        style: kits()[&kit.id].is_style,
                        name: kits()[&kit.id].name.to_owned(),
                        source: if kits()[&kit.id].inferred { "Recorded look · inferred style" } else { "Recorded character look" },
                        owned: false,
                    });
                    if choice.source == options::EXTRA_DYE {
                        choice.source = "Recorded character look";
                    }
                }
                looks.push(Look { key, style, colour });
            }
        }
        if looks.is_empty() {
            return Err(format!(
                "No unambiguous scalp hairstyle was found for {}.",
                body.name()
            ));
        }
        Ok(Self {
            looks,
            skipped,
            choices,
        })
    }
    fn current(&self) -> &Look {
        self.looks
            .iter()
            .find(|l| l.key == BASE_LOOK)
            .unwrap_or(&self.looks[0])
    }
    fn changes(&self, style: Option<u32>, colour: Option<u32>) -> Vec<(&str, u32)> {
        let mut edits = Vec::new();
        for look in &self.looks {
            if let Some(style) = style
                && look.style.id != style
                && (look.style.state == BASE || STYLES.contains(&style))
            {
                edits.push((look.style.path.as_str(), style));
            }
            if let Some(colour) = colour
                && look.style.state == BASE
                && let Some(c) = &look.colour
                && c.state == BASE
                && c.id != colour
            {
                edits.push((c.path.as_str(), colour));
            }
        }
        edits
    }
    fn apply(
        save: &mut Save,
        body: Body,
        sample: &Choices,
        style: Option<u32>,
        colour: Option<u32>,
    ) -> Result<bool, String> {
        let before = Self::read(save, body, sample)?;
        for (id, kind) in [(style, true), (colour, false)] {
            if id.is_some_and(|id| before.choices.get(&id).is_none_or(|c| c.style != kind)) {
                return Err(format!(
                    "Choose a supported scalp style or colour for {}.",
                    body.name()
                ));
            }
        }
        let plan = before.changes(style, colour);
        if plan.is_empty() {
            return Ok(false);
        }
        let values: Vec<_> = plan
            .iter()
            .map(|(p, id)| (*p, json!(format!("0x{id:08x}"))))
            .collect();
        let mut next = save.clone();
        next.patch_section(APPEARANCE, &values)?;
        let after = Self::read(&next, body, sample)?;
        if after.looks.len() != before.looks.len()
            || before.looks.iter().zip(&after.looks).any(|(old, new)| {
                old.key != new.key
                    || old.style.path != new.style.path
                    || old.style.state != new.style.state
                    || old.colour.as_ref().map(|c| (&c.path, c.state))
                        != new.colour.as_ref().map(|c| (&c.path, c.state))
            })
            || after.skipped != before.skipped
            || !after.changes(style, colour).is_empty()
            || save.section_bytes(APPEARANCE).map(<[u8]>::len)
                != next.section_bytes(APPEARANCE).map(<[u8]>::len)
        {
            return Err("The edited hairstyle failed verification.".into());
        }
        *save = next;
        Ok(true)
    }
}

#[derive(Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Hair,
    Tattoos,
    Cosmetics,
    Looks,
}

#[derive(Default)]
pub struct AppearancePanel {
    tab: Tab,
    looks: character_looks::Panel,
    faces: face_kits::Panel,
    barber: barber::Panel,
    tattoos: crate::tattoos::Panel,
    cosmetics: salon_cosmetics::Panel,
    protagonist: Option<&'static str>,
    body: Body,
    samples: BTreeMap<Body, Choices>,
    hair: Option<(u64, Result<Hair, String>)>,
    style: Option<u32>,
    colour: Option<u32>,
    query: String,
    notice: String,
}

impl AppearancePanel {
    pub(crate) fn open_preset(&mut self, jason: bool) {
        if self.has_pending() { return; }
        self.open_looks(jason);
        self.looks.open_preset(jason);
    }
    pub(crate) fn open_looks(&mut self,jason:bool){
        if self.has_pending(){return;}
        self.tab=Tab::Looks;
        self.body=if jason {Body::Jason}else{Body::Lucia};
        self.hair=None;
        self.style=None;
        self.colour=None;
        self.query.clear();
    }
    #[cfg(feature = "ui-capture")]
    pub(crate) fn preview_looks(&mut self) {
        self.tab = Tab::Looks;
        self.body = Body::Lucia;
    }
    pub(crate) fn preview_salon(&mut self, owner: &str, id: &str, save: &Save) -> bool {
        let Ok(id) = u32::from_str_radix(id, 16) else {
            return false;
        };
        let body = if owner == "jason" {
            Body::Jason
        } else {
            Body::Lucia
        };
        if self.has_pending() || !self.barber.preview(body, id) {
            return false;
        }
        self.body = body;
        self.tab = Tab::Hair;
        self.hair = Some((
            save.revision(),
            Hair::read(save, body, self.samples.entry(body).or_default()),
        ));
        self.protagonist = Self::protagonist(save);
        true
    }
    pub fn preview_style(&mut self, id: &str, save: &Save) -> bool {
        let Ok(id) = u32::from_str_radix(id, 16) else {
            return false;
        };
        if self.has_pending() {
            return false;
        }
        let empty = Choices::new();
        let picked = [
            self.body,
            if self.body == Body::Lucia {
                Body::Jason
            } else {
                Body::Lucia
            },
        ]
        .into_iter()
        .find_map(|body| {
            let hair = Hair::read(save, body, self.samples.get(&body).unwrap_or(&empty)).ok()?;
            hair.choices
                .get(&id)
                .is_some_and(|c| c.style)
                .then_some((body, hair))
        });
        let Some((body, hair)) = picked else {
            return false;
        };
        self.body = body;
        self.hair = Some((save.revision(), Ok(hair)));
        self.protagonist = Self::protagonist(save);
        self.tab = Tab::Hair;
        self.style = Some(id);
        self.colour = None;
        self.notice.clear();
        true
    }

    fn protagonist(save: &Save) -> Option<&'static str> {
        let ped = save.section_json(0xe528fe31).ok()?;
        let spawn = save.section_json(0xec2a7ce9).ok()?;
        let model = u32::try_from(
            ped.pointer("/$0x7a47cb05/$0xe528fe31/$0x4e97df33")?
                .as_u64()?,
        )
        .ok()?;
        let spawn_model = spawn
            .pointer("/$0x24d043f2/$0xec2a7ce9/$0x45a134ec/$0xdee94c27/$0x72f469e2")?
            .as_i64()?;
        if i32::try_from(spawn_model).ok()? as u32 != model {
            return None;
        }
        match model {
            0x072b3ff4 => Some("Jason"),
            0xd058819f => Some("Lucia"),
            _ => None,
        }
    }
    pub fn has_pending(&self) -> bool {
        self.hair
            .as_ref()
            .and_then(|(_, h)| h.as_ref().ok())
            .is_some_and(|h| !h.changes(self.style, self.colour).is_empty())
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, original:&[u8]) -> bool {
        if self.hair.as_ref().map(|(v, _)| *v) != Some(save.revision()) {
            self.hair = Some((
                save.revision(),
                Hair::read(save, self.body, self.samples.entry(self.body).or_default()),
            ));
            self.protagonist = Self::protagonist(save);
            self.style = None;
            self.colour = None;
        }
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Hair, "Hair");
                ui.selectable_value(&mut self.tab, Tab::Tattoos, "Tattoos");
                ui.selectable_value(&mut self.tab, Tab::Cosmetics, "Salon cosmetics");
                ui.selectable_value(&mut self.tab, Tab::Looks, "Character looks");
                if let Some(name) = self.protagonist {
                    ui.weak(format!("In story · {name}"));
                }
            })
        });
        if self.tab == Tab::Tattoos {
            return match self.tattoos.show(ui, save) {
                Ok(changed) => changed,
                Err(message) => {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                    false
                }
            };
        }
        let previous = self.body;
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for who in [Body::Lucia, Body::Jason] {
                    ui.selectable_value(&mut self.body, who, who.name());
                }
            });
        });
        if self.body != previous {
            self.hair = Some((
                save.revision(),
                Hair::read(save, self.body, self.samples.entry(self.body).or_default()),
            ));
            self.style = None;
            self.colour = None;
            self.notice.clear();
            self.query.clear();
        }
        if self.tab == Tab::Cosmetics {
            return self.cosmetics.show(ui, save, self.body);
        }
        if self.tab == Tab::Looks {
            return self.looks.show(ui, save, self.body,original);
        }
        let can_apply_face = !self.has_pending();
        if ui
            .add_enabled_ui(can_apply_face, |ui| {
                self.barber.show_scalp(ui, save, self.body)
            })
            .inner
        {
            return true;
        }
        if self.body == Body::Jason
            && ui
                .add_enabled_ui(can_apply_face, |ui| self.barber.show(ui, save))
                .inner
        {
            return true;
        }
        if ui
            .add_enabled_ui(can_apply_face, |ui| self.faces.show(ui, save, self.body))
            .inner
        {
            return true;
        }
        if ui.small_button("Read barber choices from another save…")
            .on_hover_text("Read this character’s scalp slots from a single readable story file or ZIP. Choices stay available while this save is open.")
            .clicked()
            && let Some(path) = rfd::FileDialog::new().set_title("Choose a reference story slot or ZIP").pick_file() {
                match options::sample_file(&path,self.body) {
                    Ok(extra) => {
                        let total = extra.len();
                        let samples = self.samples.entry(self.body).or_default();
                        samples.extend(extra);
                        self.hair=Some((save.revision(),Hair::read(save,self.body,samples)));
                        self.notice = format!("Read {total} scalp items from {}’s reference inventory.",self.body.name());
                    }
                    Err(e) => self.notice=e,
                }
        }
        let hair = match &self.hair.as_ref().unwrap().1 {
            Ok(v) => v,
            Err(e) => {
                ui.label(e);
                if !self.notice.is_empty() {
                    ui.label(&self.notice);
                }
                return false;
            }
        };
        let current = hair.current();
        ui.horizontal_wrapped(|ui| {
            ui.strong(&hair.choices[&current.style.id].name);
            if let Some(c) = &current.colour {
                ui.label(&hair.choices[&c.id].name);
            }
        });
        if hair.skipped > 0 {
            ui.small(format!("{} unavailable looks", hair.skipped))
                .on_hover_text(format!("{} looks recognized. Some records could not be matched safely.",hair.looks.len()));
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Filter hair choices")
                    .desired_width(170.0),
            );
            if !self.query.is_empty() && ui.small_button("Clear filter").clicked() {
                self.query.clear();
            }
        });
        let query = self.query.trim().to_lowercase();
        for (is_style, selection, label, keep) in [
            (true, &mut self.style, "Hairstyle", "Keep current style"),
            (
                false,
                &mut self.colour,
                "Hair colour",
                "Keep current colour",
            ),
        ] {
            let mut choices: Vec<_> = hair
                .choices
                .iter()
                .filter(|(id, c)| {
                    c.style == is_style
                        && (query.is_empty()
                            || c.name.to_lowercase().contains(&query)
                            || format!("{id:08x}").contains(&query))
                })
                .collect();
            choices.sort_by_key(|(id, c)| {
                (
                    STYLES
                        .iter()
                        .position(|style| style == *id)
                        .unwrap_or(usize::MAX),
                    &c.name,
                    **id,
                )
            });
            egui::ComboBox::from_label(label)
                .selected_text(
                    selection
                        .and_then(|id| hair.choices.get(&id))
                        .map_or(keep, |c| c.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(selection, None, keep);
                    if choices.is_empty() {
                        ui.weak("No matches for this filter.");
                    }
                    for (&id, c) in choices {
                        let caption = if c.source == options::EXTRA_DYE {
                            format!("{} (experimental)", c.name)
                        } else { c.name.clone() };
                        ui.selectable_value(selection, Some(id), caption)
                            .on_hover_text(format!("{} · {:08x}", c.source, id));
                    }
                });
            if let Some(c) = selection.and_then(|id| hair.choices.get(&id)) {
                let owned = if c.owned {
                    " · in this character’s barber inventory"
                } else {
                    ""
                };
                if c.source == options::EXTRA_DYE {
                    ui.colored_label(crate::studio_ui::AMBER, "Experimental dye. Color on this character is unverified.");
                }
                ui.weak(format!("{}{owned}", c.source));
            }
        }
        let preview = self.style.unwrap_or(current.style.id);
        catalog::item_art(
            ui,
            "Hair",
            &format!("{preview:08x}"),
            self.body.name(),
            egui::vec2(194., 142.),
        );
        ui.weak("Colour applies to base-state hair. A subsequent salon visit can replace it.");
        let edits = hair.changes(self.style, self.colour).len();
        let mut applied = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(edits > 0, egui::Button::new("Apply hair to draft"))
                .clicked()
            {
                match Hair::apply(
                    save,
                    self.body,
                    self.samples.entry(self.body).or_default(),
                    self.style,
                    self.colour,
                ) {
                    Ok(changed) => {
                        applied = changed;
                        self.notice = format!(
                            "Updated {edits} hair fields in {}’s character looks.",
                            self.body.name()
                        );
                    }
                    Err(e) => self.notice = e,
                }
            }
            if ui
                .add_enabled(
                    self.style.is_some() || self.colour.is_some(),
                    egui::Button::new("Reset selection"),
                )
                .clicked()
            {
                self.style = None;
                self.colour = None;
                self.notice.clear();
            }
        });
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    fn every_offered_scalp_choice_reopens_on_its_own_character() {
        let base = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        let sample = Choices::new();
        for body in [Body::Lucia, Body::Jason] {
            let other = if body == Body::Jason { Body::Lucia } else { Body::Jason };
            let sibling = Hair::read(&base, other, &sample).unwrap();
            let active = Hair::read(&base, body, &sample).unwrap();
            for (id, option) in options::available(&base, body) {
                let mut edit = base.clone();
                let style = option.style.then_some(id);
                let colour = (!option.style).then_some(id);
                Hair::apply(&mut edit, body, &sample, style, colour).unwrap();
                let slot = Save::load(&edit.bytes()).unwrap();
                let result = Hair::read(&slot, body, &sample).unwrap();
                assert_eq!(result.current().style.id, style.unwrap_or(active.current().style.id));
                assert_eq!(result.current().colour.as_ref().unwrap().id,
                    colour.unwrap_or(active.current().colour.as_ref().unwrap().id));
                let preserved = Hair::read(&slot, other, &sample).unwrap();
                assert_eq!(preserved.current().style.id, sibling.current().style.id);
                assert_eq!(preserved.current().colour.as_ref().unwrap().id,
                    sibling.current().colour.as_ref().unwrap().id);
            }
        }
    }

    #[test]
    fn long_braid_matches_independent_writer_including_mission_and_outfit_exclusions() {
        let mut save = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        let sample = Choices::new();
        let dark = 0xb9691420;
        assert_eq!(
            Hair::read(&save, Body::Lucia, &sample).unwrap().looks.len(),
            2
        );
        assert!(
            Hair::apply(
                &mut save,
                Body::Lucia,
                &sample,
                Some(0x6680f06e),
                Some(dark)
            )
            .unwrap()
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(save.bytes())),
            "08b473401bfd8e76ac50fd0e25235333e4e6b78c35dcee15b443e9ebaa712ee2"
        );
        assert!(
            !Hair::apply(
                &mut save,
                Body::Lucia,
                &sample,
                Some(0x6680f06e),
                Some(dark)
            )
            .unwrap()
        );
        assert!(Hair::apply(&mut save, Body::Lucia, &sample, Some(dark), None).is_err());
    }

    #[test]
    fn salon_edits_filter_by_character_slot_and_base_state() {
        let sample = Choices::new();
        let mut save = Save::load(include_bytes!("../fixtures/appearance-story.jsav")).unwrap();
        let before = save.section_json(APPEARANCE).unwrap();
        let mut fixture = before.clone();
        let j = fixture
            .pointer_mut(PLAYERS)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| hash(&entry["$key"]) == Some(Body::Jason.player()))
            .unwrap();
        let jrows = j[RECORDS].as_array_mut().unwrap();
        for row in jrows.iter_mut().filter(|r| {
            [Some(BASE_LOOK), Some(0x13cbed55), Some(OUTFIT_SLOTS[0])].contains(&hash(&r["$key"]))
        }) {
            let key = hash(&row["$key"]).unwrap();
            let pair = |id: u32, state: u32| json!({(KIT):{"$data":format!("0x{id:08x}")},(STATE):{"$data":format!("0x{state:08x}")}});
            row[KITS] = json!([
                pair(
                    0x4c4ecae2,
                    if key == 0x13cbed55 { 0x5981c47e } else { BASE }
                ),
                pair(0xca00e972, BASE),
                pair(0x0f893530, BASE),
                pair(0xaa57d686, BASE)
            ]);
        }
        save.replace_section(APPEARANCE, serde_json::to_vec(&fixture).unwrap())
            .unwrap();
        let original = save.bytes();
        for (style, colour) in [
            (Some(0xa187dec1), None),
            (None, Some(0xb9691420)),
            (None, Some(0x0f893530)),
            (Some(0xaa57d686), None),
        ] {
            assert!(Hair::apply(&mut save, Body::Jason, &sample, style, colour).is_err());
            assert_eq!(save.bytes(), original);
        }
        let hair = Hair::read(&save, Body::Jason, &sample).unwrap();
        assert_eq!(hair.looks.len(), 2);
        let changes = hair.changes(Some(0x98834a42), None);
        assert_eq!(changes.len(), 1);
        let mut expected = fixture;
        *expected.pointer_mut(changes[0].0).unwrap() = json!("0x98834a42");
        assert!(Hair::apply(&mut save, Body::Jason, &sample, Some(0x98834a42), None).unwrap());
        assert_eq!(save.section_json(APPEARANCE).unwrap(), expected);
        assert!(!Hair::apply(&mut save, Body::Jason, &sample, Some(0x98834a42), None).unwrap());
    }

}
