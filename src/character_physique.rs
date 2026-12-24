//! Layout research is credited in CREDITS.md. All edits use VIce's native save writer.
use super::{
    CHARACTER, CHARACTERS, IntegerStats, STATS, array, attributes, integer_stats, stat_owner,
};
use crate::{
    save::{Save, game_hash},
    studio_ui,
};
use eframe::egui;
use serde_json::Value;
use std::collections::BTreeMap;

const PHYSIQUE: u32 = 0x46f14889;
const ROOT: &str = "/$0x24d043f2/$0x46f14889/$0x45a134ec";
const ACTORS: [&str; 2] = ["$0x149f1b42", "$0x6e3c5198"];
const STRENGTH_LOOK: [&[u32]; 2] = [&[40, 60, 80, 90, 100], &[40, 60, 80, 100]];
const WEIGHT_LOOK: [u32; 4] = [40, 60, 80, 100];
const PACKED_BODY: &str = "$0x98a91935";
const NAMES: [&str; 3] = ["Body shape", "Cardio", "Focus"];
const OUTFITS: u32 = 0x9653b39d;
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
const LOOKS: &str = "$0x05d6ce7c";
const KITS: &str = "$0xfb5bb20d";
const KIT: &str = "$0x65121749";
/// Body kits in saved outfits, as game-written story slots pair them with
/// (character, strength level, weight level). Every slot agrees; levels not
/// listed have not been seen yet, so their kits are left as they are.
const BODY_KITS: [(usize, u32, u32, u32); 4] = [
    (0, 0, 0, 0x9d40f390),
    (0, 3, 0, 0x4f23a9d1),
    (1, 2, 0, 0x8595c4c1),
    (1, 3, 0, 0x01b58f25),
];
/// Lucia's top strength level is only seen with the lowest weight level:
/// the packed state stays below 17.
const TOP_STRENGTH: u32 = 4;

fn body_kit(person: usize, level: u32, weight: u32) -> Option<u32> {
    BODY_KITS
        .iter()
        .find(|k| (k.0, k.1, k.2) == (person, level, weight))
        .map(|k| k.3)
}

struct Layout {
    qualifier: &'static str,
    level: &'static str,
    points: &'static str,
    sessions: Option<&'static str>,
}

const MUSCLE: Layout = Layout {
    qualifier: "muscle",
    level: "$0x2c4379f2",
    points: "$0x6d5fdcac",
    sessions: Some("$0x9e5680ec"),
};
const WEIGHT: Layout = Layout {
    qualifier: "weight",
    level: "$0x1f03ac22",
    points: "$0x08afad69",
    sessions: None,
};
const CARDIO: Layout = Layout {
    qualifier: "cardio",
    level: "$0x381bd0ae",
    points: "$0xbbacaf36",
    sessions: Some("$0x62d12a89"),
};
const FOCUS: Layout = Layout {
    qualifier: "focus",
    level: "$0xd3de8c6b",
    points: "$0x168792d9",
    sessions: None,
};

#[derive(PartialEq, Eq)]
struct Field {
    section: u32,
    path: String,
    value: u32,
}

impl Field {
    fn new(section: u32, path: String, value: &Value) -> Option<Self> {
        Some(Self {
            section,
            path,
            value: value.as_u64()?.try_into().ok()?,
        })
    }

    fn staged<'a>(&'a self, edits: &mut Vec<(&'a Field, u32)>, value: u32) {
        if self.value != value {
            edits.push((self, value));
        }
    }
}

#[derive(PartialEq, Eq)]
struct Level {
    script: Field,
    stat: Field,
    points: Field,
    sessions: Option<Field>,
    counts: Option<(Field, Field)>,
}

impl Level {
    fn read(
        layout: &Layout,
        record: &Value,
        root: &str,
        stats: &IntegerStats<'_>,
        owner: u32,
        counted: bool,
    ) -> Option<Self> {
        let field = |name| Field::new(PHYSIQUE, format!("{root}/{name}"), record.get(name)?);
        let stat = |name| {
            let row = stats.row(name, layout.qualifier, owner)?;
            Field::new(STATS, stats.path(row), stats.values.get(row)?)
        };
        let sessions = match layout.sessions.filter(|key| record.get(key).is_some()) {
            Some(key) => Some(field(key)?),
            None => None,
        };
        let counts = if counted {
            Some((stat("numlevelups")?, stat("numleveldowns")?))
        } else {
            None
        };
        Some(Self {
            script: field(layout.level)?,
            stat: stat("currentlevel")?,
            points: field(layout.points)?,
            sessions,
            counts,
        })
    }

    fn stage<'a>(&'a self, edits: &mut Vec<(&'a Field, u32)>, choice: u32) -> Result<(), String> {
        self.script.staged(edits, choice);
        self.stat.staged(edits, choice);
        if let Some((ups, downs)) = &self.counts {
            let count = downs
                .value
                .checked_add(choice)
                .ok_or("The saved training counter would overflow.")?;
            ups.staged(edits, count);
        }
        if self.script.value != choice {
            self.points.staged(edits, 0);
            if let Some(sessions) = &self.sessions {
                sessions.staged(edits, 0);
            }
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq)]
struct Weight {
    level: Level,
    look: Field,
}

/// One body kit row in a saved outfit.
#[derive(PartialEq, Eq)]
struct OutfitKit {
    path: String,
    kit: u32,
}

#[derive(PartialEq, Eq)]
struct Body {
    packed: Field,
    strength_look: Field,
    weight: Option<Weight>,
    kits: Vec<OutfitKit>,
}

#[derive(Default)]
struct Plan<'a> {
    fields: Vec<(&'a Field, u32)>,
    kits: Vec<(&'a OutfitKit, u32)>,
    /// Outfits carry a body kit, but this level has no confirmed kit.
    kits_kept: bool,
}

impl Plan<'_> {
    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.kits.is_empty()
    }
}

#[derive(PartialEq, Eq)]
struct Control {
    level: Level,
    body: Option<Body>,
    max: u32,
}

impl Control {
    fn stored(&self) -> [u32; 2] {
        let weight = self
            .body
            .as_ref()
            .and_then(|b| b.weight.as_ref())
            .map_or(0, |w| w.level.script.value);
        [self.level.script.value, weight]
    }

    fn plan(&self, person: usize, [level, weight]: [u32; 2]) -> Result<Plan<'_>, String> {
        if level > self.max
            || weight >= WEIGHT_LOOK.len() as u32
            || (weight != 0 && !self.has_weight())
        {
            return Err("The selected level is unavailable for this character.".into());
        }
        if self.body.is_some() && level == TOP_STRENGTH && weight != 0 {
            return Err(format!(
                "Strength level {} is only available at weight level 1.",
                TOP_STRENGTH + 1
            ));
        }
        let mut plan = Plan::default();
        let edits = &mut plan.fields;
        self.level.stage(edits, level)?;
        if let Some(body) = &self.body {
            body.strength_look
                .staged(edits, STRENGTH_LOOK[person][level as usize]);
            let packed_weight = match &body.weight {
                Some(w) => {
                    w.level.stage(edits, weight)?;
                    w.look.staged(edits, WEIGHT_LOOK[weight as usize]);
                    weight
                }
                None => body.packed.value % 4,
            };
            body.packed.staged(edits, 4 * level + packed_weight);
            if !edits.is_empty() {
                if self.level.script.value == level {
                    self.level.points.staged(edits, 0);
                }
                if let Some(w) = &body.weight
                    && w.level.script.value == weight
                {
                    w.level.points.staged(edits, 0);
                }
            }
            if !body.kits.is_empty() {
                match body_kit(person, level, packed_weight) {
                    Some(kit) => plan.kits.extend(
                        body.kits.iter().filter(|k| k.kit != kit).map(|k| (k, kit)),
                    ),
                    None => plan.kits_kept = true,
                }
            }
        }
        Ok(plan)
    }

    fn has_weight(&self) -> bool {
        self.body.as_ref().is_some_and(|b| b.weight.is_some())
    }

    fn initial_choice(&self) -> [u32; 2] {
        let [level, weight] = self.stored();
        [level.min(self.max), weight.min(3)]
    }
}

type Controls = [[Option<Control>; 3]; 2];

fn inspect(save: &Save) -> Result<Controls, String> {
    let document = save.section_json(PHYSIQUE)?;
    let physique = document
        .pointer(ROOT)
        .and_then(Value::as_object)
        .ok_or("No physique progression records in this slot.")?;
    let stats = save.section_json(STATS)?;
    let stats = integer_stats(&stats)?;
    let appearance = save.section_json(CHARACTER).ok();
    let appearance = appearance
        .as_ref()
        .and_then(|doc| attributes(doc).ok())
        .unwrap_or_default();
    let outfits = save.section_json(OUTFITS).ok();

    Ok(std::array::from_fn(|person| {
        let Some(record) = physique.get(ACTORS[person]) else {
            return [None, None, None];
        };
        let root = format!("{ROOT}/{}", ACTORS[person]);
        let owner = stat_owner(person);
        let body = (|| {
            let (values, path) = appearance[person].as_ref()?;
            let look = |slot| Field::new(CHARACTER, format!("{path}/{slot}"), values.get(slot)?);
            let weight =
                if record.get(WEIGHT.level).is_some() || record.get(WEIGHT.points).is_some() {
                    Some(Weight {
                        level: Level::read(&WEIGHT, record, &root, &stats, owner, true)?,
                        look: look(14)?,
                    })
                } else {
                    None
                };
            Some(Control {
                level: Level::read(&MUSCLE, record, &root, &stats, owner, false)?,
                body: Some(Body {
                    packed: Field::new(
                        PHYSIQUE,
                        format!("{root}/{PACKED_BODY}"),
                        record.get(PACKED_BODY)?,
                    )?,
                    strength_look: look(29)?,
                    weight,
                    kits: outfits
                        .as_ref()
                        .map(|doc| outfit_kits(doc, person))
                        .unwrap_or_default(),
                }),
                max: (STRENGTH_LOOK[person].len() - 1) as u32,
            })
        })();
        let training = |layout| {
            Some(Control {
                level: Level::read(layout, record, &root, &stats, owner, true)?,
                body: None,
                max: 3,
            })
        };
        [body, training(&CARDIO), training(&FOCUS)]
    }))
}

/// Body kit rows in this character's saved outfits.
fn outfit_kits(doc: &Value, person: usize) -> Vec<OutfitKit> {
    let player = game_hash(&format!("player_{}", CHARACTERS[person].to_lowercase()));
    let known = |kit| BODY_KITS.iter().any(|k| k.0 == person && k.3 == kit);
    let Some(players) = doc.pointer(PLAYERS).and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (p, record) in players.iter().enumerate() {
        if record.get("$key").and_then(hex_word) != Some(player) {
            continue;
        }
        let Some((looks, looks_suffix)) = record.get(LOOKS).and_then(array) else {
            continue;
        };
        for (l, look) in looks.iter().enumerate() {
            let Some((kits, kits_suffix)) = look.get(KITS).and_then(array) else {
                continue;
            };
            for (k, row) in kits.iter().enumerate() {
                if let Some(kit) = row.get(KIT).and_then(|v| v.get("$data")).and_then(hex_word)
                    && known(kit)
                {
                    found.push(OutfitKit {
                        path: format!(
                            "{PLAYERS}/{p}/{LOOKS}{looks_suffix}/{l}/{KITS}{kits_suffix}/{k}/{KIT}/$data"
                        ),
                        kit,
                    });
                }
            }
        }
    }
    found
}

fn hex_word(value: &Value) -> Option<u32> {
    let text = value.as_str()?.strip_prefix("0x")?;
    (text.len() == 8).then(|| u32::from_str_radix(text, 16).ok())?
}

fn kit_text(kit: u32) -> Value {
    Value::from(format!("0x{kit:08x}"))
}

/// Ok(None) when nothing changes, Ok(Some(true)) when outfit body kits were left as they are.
fn apply(
    save: &mut Save,
    person: usize,
    index: usize,
    choice: [u32; 2],
) -> Result<Option<bool>, String> {
    let controls = inspect(save)?;
    let control = controls
        .get(person)
        .and_then(|row| row.get(index))
        .and_then(Option::as_ref)
        .ok_or("The necessary physique fields could not be verified in this slot.")?;
    let plan = control.plan(person, choice)?;
    if plan.is_empty() {
        return Ok(None);
    }
    let edits = &plan.fields;
    let mut patches = BTreeMap::<_, Vec<_>>::new();
    for &(field, value) in edits {
        patches
            .entry(field.section)
            .or_default()
            .push((field.path.clone(), Value::from(value)));
    }
    for &(row, kit) in &plan.kits {
        patches
            .entry(OUTFITS)
            .or_default()
            .push((row.path.clone(), kit_text(kit)));
    }
    let mut draft = save.clone();
    draft.patch_sections(patches)?;
    let updated = inspect(&draft)?;
    if !updated[person][index].as_ref().is_some_and(|record| {
        record
            .plan(person, choice)
            .is_ok_and(|plan| plan.is_empty())
    }) {
        return Err("The linked physique fields did not agree after writing.".into());
    }
    if !plan.kits.is_empty() {
        let parsed = draft.section_json(OUTFITS)?;
        if !plan
            .kits
            .iter()
            .all(|(row, kit)| parsed.pointer(&row.path) == Some(&kit_text(*kit)))
        {
            return Err("The outfit body kit failed read-back.".into());
        }
    }
    for section in [PHYSIQUE, STATS, CHARACTER] {
        let mut wanted = edits
            .iter()
            .filter(|(field, _)| field.section == section)
            .peekable();
        if wanted.peek().is_some() {
            let parsed = draft.section_json(section)?;
            if !wanted.all(|(field, value)| {
                parsed.pointer(&field.path).and_then(Value::as_u64) == Some(u64::from(*value))
            }) {
                return Err("The physique edit failed read-back.".into());
            }
        }
    }
    *save = draft;
    Ok(Some(plan.kits_kept))
}

fn name_of(index: usize) -> &'static str {
    ["Strength", "Cardio", "Focus"][index]
}

#[derive(Default)]
pub(super) struct Panel {
    cache: Option<(u64, Controls)>,
    choices: [[[u32; 2]; 3]; 2],
    message: Option<(usize, String)>,
}

impl Panel {
    fn refresh(&mut self, save: &Save) {
        if self
            .cache
            .as_ref()
            .is_some_and(|(revision, _)| *revision == save.revision())
        {
            return;
        }
        let controls = inspect(save).unwrap_or_default();
        for (person, row) in controls.iter().enumerate() {
            for (index, control) in row.iter().enumerate() {
                let previous = self
                    .cache
                    .as_ref()
                    .and_then(|(_, old)| old[person][index].as_ref());
                if previous != control.as_ref() {
                    self.choices[person][index] =
                        control.as_ref().map_or([0, 0], Control::initial_choice);
                }
            }
        }
        self.cache = Some((save.revision(), controls));
    }

    pub(super) fn note(&self, person: usize) -> Option<&str> {
        self.message.as_ref().filter(|(who, _)| *who == person)?.1.split(" applied to").next()
    }

    pub(super) fn has_pending(&self) -> bool {
        self.cache.as_ref().is_some_and(|(_, controls)| {
            controls.iter().zip(&self.choices).any(|(row, choices)| {
                row.iter().zip(choices).any(|(control, choice)| {
                    control
                        .as_ref()
                        .is_some_and(|c| *choice != c.initial_choice())
                })
            })
        })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, person: usize) -> bool {
        self.refresh(save);
        let mut selected = None;
        let mut missing = Vec::new();
        let controls = &self.cache.as_ref().unwrap().1[person];
        for (index, name) in NAMES.into_iter().enumerate() {
            if controls[index].is_none() {
                missing.push(name);
            }
        }
        let choices = &mut self.choices[person];
        let mut field = |ui: &mut egui::Ui, index: usize| {
            let Some(control) = &controls[index] else { return };
            let choice = &mut choices[index];
            ui.push_id(("physique", person, index), |ui| {
                studio_ui::group(ui, NAMES[index], |ui| {
                    if control.has_weight() {
                        studio_ui::body_pad(ui, "pad", choice, control.max + 1, |pick| control.plan(person, pick).is_ok());
                        ui.label(egui::RichText::new(format!("Strength {} of {}   ·   Weight {} of 4", choice[0] + 1, control.max + 1, choice[1] + 1)).font(studio_ui::display(15.)).color(studio_ui::WHITE));
                        if control.max == TOP_STRENGTH {
                            ui.label(egui::RichText::new("Striped pairs aren't in any save the game wrote.").size(12.5).color(studio_ui::MUTED));
                        }
                    } else {
                        studio_ui::stairs(ui, name_of(index), &mut choice[0], control.max + 1, control.max);
                    }
                    let button = ["Apply body shape", "Apply cardio", "Apply focus"][index];
                    let applicable = control.plan(person, *choice).is_ok_and(|plan| !plan.is_empty());
                    // The row keeps its height, so nothing jumps when the button appears.
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 34.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if applicable && ui.add(studio_ui::primary(button)).clicked() {
                            selected = Some((index, *choice));
                        }
                    });
                    let stored = control.stored();
                    if stored[0] > control.max || stored[1] > 3 || control.plan(person, stored).is_ok_and(|plan| !plan.is_empty()) {
                        ui.weak("Saved values disagree. Applying a level will synchronize its linked fields.");
                    } else if control.plan(person, stored).is_err() {
                        ui.weak("This saved combination is not one the game writes. Choose a supported level and apply.");
                    }
                    if let Err(reason) = control.plan(person, *choice) {
                        ui.weak(reason);
                    }
                });
            });
        };
        if ui.available_width() >= 600. {
            ui.columns(2, |cols| {
                field(&mut cols[0], 0);
                field(&mut cols[1], 1);
                field(&mut cols[1], 2);
            });
        } else {
            (0..3).for_each(|index| field(ui, index));
        }
        if !missing.is_empty() {
            ui.weak(format!("This save has no training record for: {}.", missing.join(", ")));
        }
        let mut changed = false;
        if let Some((index, choice)) = selected {
            self.message = match apply(save, person, index, choice) {
                Ok(Some(kits_kept)) => {
                    changed = true;
                    self.refresh(save);
                    let note = if kits_kept {
                        " Outfit body shape kept: no confirmed look for this level yet."
                    } else {
                        ""
                    };
                    Some((
                        person,
                        format!(
                            "{} · {} applied to draft.{note}",
                            CHARACTERS[person], NAMES[index]
                        ),
                    ))
                }
                Ok(None) => None,
                Err(error) => Some((person, error)),
            };
        }
        if let Some((owner, message)) = &self.message
            && *owner == person
        {
            ui.label(message);
        }
        changed
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const SYNTHETIC: &[u8] = include_bytes!("../fixtures/character-story.jsav");

    #[test]
    fn synchronizes_body_weight_and_appearance_without_touching_capacity() {
        let mut save = Save::load(SYNTHETIC).unwrap();
        let [_, other] = inspect(&save).unwrap();
        assert_eq!(apply(&mut save, 0, 0, [4, 0]).unwrap(), Some(false));
        let document = save.section_json(PHYSIQUE).unwrap();
        let record = &document.pointer(ROOT).unwrap()[ACTORS[0]];
        assert_eq!(record[PACKED_BODY], 16);
        assert_eq!(record[MUSCLE.level], 4);
        assert_eq!(record[WEIGHT.level], 0);

        assert_eq!(apply(&mut save, 0, 0, [3, 2]).unwrap(), Some(false));
        let document = save.section_json(PHYSIQUE).unwrap();
        let record = &document.pointer(ROOT).unwrap()[ACTORS[0]];
        assert_eq!(record[PACKED_BODY], 14);
        let document = save.section_json(CHARACTER).unwrap();
        let attributes = attributes(&document).unwrap();
        let (lucia, _) = attributes[0].as_ref().unwrap();
        assert_eq!(lucia[29], 90);
        assert_eq!(lucia[14], 80);
        assert_eq!(lucia[30], 50);
        let parsed = inspect(&save).unwrap();
        assert!(parsed[1] == other);
        let weight = parsed[0][0]
            .as_ref()
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .weight
            .as_ref()
            .unwrap();
        assert_eq!(weight.level.stat.value, 2);
        assert_eq!(weight.level.counts.as_ref().unwrap().0.value, 2);
        let after = save.bytes();
        assert!(apply(&mut save, 1, 0, [4, 0]).is_err());
        assert_eq!(apply(&mut save, 0, 0, [3, 2]).unwrap(), None);
        assert_eq!(save.bytes(), after);
    }

    #[test]
    fn top_strength_is_refused_above_the_lowest_weight() {
        let mut save = Save::load(SYNTHETIC).unwrap();
        let before = save.bytes();
        for weight in 1..=3 {
            let error = apply(&mut save, 0, 0, [4, weight]).unwrap_err();
            assert!(error.contains("weight level 1"), "{error}");
        }
        assert_eq!(save.bytes(), before);
        // A packed state the game never writes (4 * 4 + 2) is reported, then repaired.
        let parsed = inspect(&save).unwrap();
        let body = parsed[0][0].as_ref().unwrap().body.as_ref().unwrap();
        let (muscle, weight) = (
            &parsed[0][0].as_ref().unwrap().level.script.path,
            &body.weight.as_ref().unwrap().level.script.path,
        );
        let packed = body.packed.path.clone();
        save.patch_section(
            PHYSIQUE,
            &[
                (muscle, Value::from(4)),
                (weight, Value::from(2)),
                (&packed, Value::from(18)),
            ],
        )
        .unwrap();
        let control = inspect(&save).unwrap()[0][0].take().unwrap();
        assert_eq!(control.stored(), [4, 2]);
        assert!(control.plan(0, control.stored()).is_err());
        assert_eq!(apply(&mut save, 0, 0, [4, 0]).unwrap(), Some(false));
        let record = save.section_json(PHYSIQUE).unwrap();
        assert_eq!(record.pointer(&packed), Some(&Value::from(16)));
    }

    /// The character fixture plus a synthetic outfit section, as one story slot.
    fn with_outfits(outfits: &Value) -> Save {
        crate::save::with_extra_sections(
            &Save::load(SYNTHETIC).unwrap(),
            vec![(OUTFITS, serde_json::to_vec(outfits).unwrap())],
        )
    }

    fn kit_row(kit: u32) -> Value {
        serde_json::json!({ KIT: { "$data": format!("0x{kit:08x}") }, "$0x3eaddcd7": { "$data": "0x44e21c90" } })
    }

    fn kits_of(save: &Save, player: usize, look: usize) -> Vec<String> {
        let doc = save.section_json(OUTFITS).unwrap();
        doc.pointer(&format!("{PLAYERS}/{player}/{LOOKS}/{look}/{KITS}"))
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .map(|row| row[KIT]["$data"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn body_kits_in_saved_outfits_follow_confirmed_levels() {
        let jason = format!("0x{:08x}", game_hash("player_jason"));
        let lucia = format!("0x{:08x}", game_hash("player_lucia"));
        assert_eq!((jason.as_str(), lucia.as_str()), ("0x072b3ff4", "0xd058819f"));
        let outfits = serde_json::json!({"$0x7a47cb05": {"$0x9653b39d": {"$0x32fe6867": [
            {"$key": jason, LOOKS: [
                {"$key": "0x3db5f65a", KITS: [kit_row(0x11111111), kit_row(0x8595c4c1)]},
                {"$key": "0x2750d0b2", KITS: [kit_row(0x8595c4c1)]},
                {"$key": "0x13cbed55", KITS: [kit_row(0x22222222)]},
            ]},
            {"$key": lucia, LOOKS: [
                {"$key": "0x3db5f65a", KITS: [kit_row(0x9d40f390)]},
            ]},
        ]}}});
        let mut save = with_outfits(&outfits);
        let original = save.bytes();
        let lucia_before = kits_of(&save, 1, 0);

        // Jason, strength level 2 to 3: both outfit rows move to the level 3 kit.
        assert_eq!(apply(&mut save, 1, 0, [3, 0]).unwrap(), Some(false));
        let reopened = Save::load(&save.bytes()).unwrap();
        assert_eq!(kits_of(&reopened, 0, 0), ["0x11111111", "0x01b58f25"]);
        assert_eq!(kits_of(&reopened, 0, 1), ["0x01b58f25"]);
        assert_eq!(kits_of(&reopened, 0, 2), ["0x22222222"]);
        assert_eq!(kits_of(&reopened, 1, 0), lucia_before);
        let control = inspect(&reopened).unwrap()[1][0].take().unwrap();
        assert!(control.plan(1, [3, 0]).unwrap().is_empty());
        for id in [STATS, CHARACTER, PHYSIQUE, OUTFITS] {
            assert!(reopened.section_json(id).is_ok());
        }
        let first = Save::load(&original).unwrap();
        for (id, body) in first.section_bodies() {
            if ![STATS, CHARACTER, PHYSIQUE, OUTFITS].contains(&id) {
                assert_eq!(reopened.section_bytes(id), Some(body));
            }
        }

        // Level 1 has no confirmed kit: levels change, the kit is kept and reported.
        let mut kept = reopened.clone();
        assert_eq!(apply(&mut kept, 1, 0, [0, 0]).unwrap(), Some(true));
        assert_eq!(kits_of(&kept, 0, 1), ["0x01b58f25"]);
        let control = inspect(&kept).unwrap()[1][0].take().unwrap();
        assert_eq!(control.stored(), [0, 0]);
        assert!(control.plan(1, [0, 0]).unwrap().is_empty());

        // A stale kit alone is repaired without resetting training points.
        let mut stale = reopened.clone();
        let row = format!("{PLAYERS}/0/{LOOKS}/1/{KITS}/0/{KIT}/$data");
        stale
            .patch_section(OUTFITS, &[(&row, Value::from("0x8595c4c1"))])
            .unwrap();
        let points = |save: &Save| inspect(save).unwrap()[1][0].as_ref().unwrap().level.points.value;
        let before = points(&stale);
        assert_eq!(apply(&mut stale, 1, 0, [3, 0]).unwrap(), Some(false));
        assert_eq!(kits_of(&stale, 0, 1), ["0x01b58f25"]);
        assert_eq!(points(&stale), before);

        // Undo restores the earlier snapshot byte for byte.
        assert_eq!(Save::load(&original).unwrap().bytes(), original);
        assert_eq!(kits_of(&Save::load(&original).unwrap(), 0, 1), ["0x8595c4c1"]);
    }

    #[test]
    fn updates_training_without_resetting_history_and_repairs_linked_mirrors() {
        let mut save = Save::load(SYNTHETIC).unwrap();
        let parsed = inspect(&save).unwrap();
        let cardio = &parsed[1][1].as_ref().unwrap().level;
        let (_, downs) = cardio.counts.as_ref().unwrap();
        save.patch_section(STATS, &[(&downs.path, Value::from(2))])
            .unwrap();
        let body = save.section_bytes(CHARACTER).unwrap().to_vec();
        assert_eq!(apply(&mut save, 1, 1, [3, 0]).unwrap(), Some(false));
        let parsed = inspect(&save).unwrap();
        let cardio = &parsed[1][1].as_ref().unwrap().level;
        assert_eq!(cardio.script.value, 3);
        assert_eq!(cardio.stat.value, 3);
        let (ups, downs) = cardio.counts.as_ref().unwrap();
        assert_eq!((ups.value, downs.value), (5, 2));
        assert_eq!(save.section_bytes(CHARACTER).unwrap(), body);
        let focus = &parsed[1][2].as_ref().unwrap().level;
        save.patch_section(STATS, &[(&focus.stat.path, Value::from(1))])
            .unwrap();
        assert_eq!(apply(&mut save, 1, 2, [0, 0]).unwrap(), Some(false));
        let parsed = inspect(&save).unwrap();
        assert_eq!(parsed[1][2].as_ref().unwrap().level.stat.value, 0);
        assert_eq!(parsed[0][1].as_ref().unwrap().level.script.value, 0);
        assert!(
            parsed[1][2]
                .as_ref()
                .unwrap()
                .plan(1, [0, 0])
                .unwrap()
                .is_empty()
        );
    }

    /// Loose decrypted story slots (VICE_STORY_SLOTS folder of .jsav copies).
    pub(crate) fn story_slots() -> Vec<(String, Save)> {
        let folder = std::env::var_os("VICE_STORY_SLOTS").expect("VICE_STORY_SLOTS");
        let mut slots: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "jsav"))
            .map(|path| {
                let save = Save::load(&std::fs::read(&path).unwrap()).unwrap();
                (path.file_name().unwrap().to_string_lossy().into_owned(), save)
            })
            .collect();
        slots.sort_by(|a, b| a.0.cmp(&b.0));
        assert!(!slots.is_empty());
        slots
    }

    #[test]
    #[ignore = "local story slots"]
    fn story_slots_keep_body_kits_in_step_with_strength() {
        let mut checked = 0;
        for (name, save) in story_slots() {
            for person in 0..2 {
                let control = inspect(&save).unwrap()[person][0].take().unwrap();
                let stored = control.stored();
                let body = control.body.as_ref().unwrap();
                assert!(!body.kits.is_empty(), "{name} {person}");
                // Game-written slots already agree with the confirmed kit table.
                let plan = control.plan(person, stored).unwrap();
                assert!(plan.is_empty() && !plan.kits_kept, "{name} {person} {stored:?}");
                let target = match (person, stored[0]) {
                    (0, 0) => 3,
                    (0, _) => 0,
                    (_, 3) => 2,
                    _ => 3,
                };
                let mut draft = save.clone();
                assert_eq!(apply(&mut draft, person, 0, [target, 0]).unwrap(), Some(false));
                let reopened = Save::load(&draft.bytes()).unwrap();
                let after = inspect(&reopened).unwrap()[person][0].take().unwrap();
                let kit = body_kit(person, target, 0).unwrap();
                assert!(after.body.as_ref().unwrap().kits.iter().all(|k| k.kit == kit));
                assert_eq!(after.body.as_ref().unwrap().kits.len(), body.kits.len());
                for (id, bytes) in save.section_bodies() {
                    if ![PHYSIQUE, STATS, CHARACTER, OUTFITS].contains(&id) {
                        assert_eq!(reopened.section_bytes(id), Some(bytes), "{name} {id:08x}");
                    }
                }
                let other = 1 - person;
                assert!(inspect(&reopened).unwrap()[other][0] == inspect(&save).unwrap()[other][0]);
                let mut back = reopened.clone();
                assert!(apply(&mut back, person, 0, stored).unwrap().is_some());
                let restored = inspect(&back).unwrap()[person][0].take().unwrap();
                assert!(restored.body.unwrap().kits == control.body.unwrap().kits);
                checked += 1;
            }
        }
        println!("verified {checked} body edits");
    }
}
/// Lucia at strength 4 of 5 and weight 2 of 4.
#[cfg(test)]
pub(super) fn rehearse(save: &mut Save) -> Result<bool, String> {
    let changed = apply(save, 0, 0, [3, 1])?.is_some();
    assert_eq!(inspect(save)?[0][0].as_ref().unwrap().stored(), [3, 1]);
    Ok(changed)
}
