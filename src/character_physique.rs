//! Layout research is credited in CREDITS.md. All edits use VIce's native save writer.
use super::{CHARACTER, CHARACTERS, IntegerStats, STATS, attributes, integer_stats, stat_owner};
use crate::{save::Save, studio_ui};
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

#[derive(PartialEq, Eq)]
struct Body {
    packed: Field,
    strength_look: Field,
    weight: Option<Weight>,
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

    fn plan(&self, person: usize, [level, weight]: [u32; 2]) -> Result<Vec<(&Field, u32)>, String> {
        if level > self.max
            || weight >= WEIGHT_LOOK.len() as u32
            || (weight != 0 && !self.has_weight())
        {
            return Err("The selected level is unavailable for this character.".into());
        }
        let mut edits = Vec::new();
        self.level.stage(&mut edits, level)?;
        if let Some(body) = &self.body {
            body.strength_look
                .staged(&mut edits, STRENGTH_LOOK[person][level as usize]);
            let packed_weight = match &body.weight {
                Some(w) => {
                    w.level.stage(&mut edits, weight)?;
                    w.look.staged(&mut edits, WEIGHT_LOOK[weight as usize]);
                    weight
                }
                None => body.packed.value % 4,
            };
            body.packed.staged(&mut edits, 4 * level + packed_weight);
            if !edits.is_empty() {
                if self.level.script.value == level {
                    self.level.points.staged(&mut edits, 0);
                }
                if let Some(w) = &body.weight
                    && w.level.script.value == weight
                {
                    w.level.points.staged(&mut edits, 0);
                }
            }
        }
        Ok(edits)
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

fn apply(save: &mut Save, person: usize, index: usize, choice: [u32; 2]) -> Result<bool, String> {
    let controls = inspect(save)?;
    let control = controls
        .get(person)
        .and_then(|row| row.get(index))
        .and_then(Option::as_ref)
        .ok_or("The necessary physique fields could not be verified in this slot.")?;
    let edits = control.plan(person, choice)?;
    if edits.is_empty() {
        return Ok(false);
    }
    let mut patches = BTreeMap::<_, Vec<_>>::new();
    for &(field, value) in &edits {
        patches
            .entry(field.section)
            .or_default()
            .push((field.path.clone(), Value::from(value)));
    }
    let mut draft = save.clone();
    draft.patch_sections(patches)?;
    let updated = inspect(&draft)?;
    if !updated[person][index].as_ref().is_some_and(|record| {
        record
            .plan(person, choice)
            .is_ok_and(|edits| edits.is_empty())
    }) {
        return Err("The linked physique fields did not agree after writing.".into());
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
    Ok(true)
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
        ui.heading("Physique & fitness");
        ui.label("Adjust strength, body weight and training levels for the selected character.");
        ui.add_space(8.0);
        let mut selected = None;
        let controls = &self.cache.as_ref().unwrap().1[person];
        for (index, name) in NAMES.into_iter().enumerate() {
            let Some(control) = &controls[index] else {
                ui.weak(format!("{name} is unavailable in this slot."));
                continue;
            };
            let choice = &mut self.choices[person][index];
            ui.push_id(("physique", person, index), |ui| {
                studio_ui::surface(12).show(ui, |ui| {
                    ui.strong(name);
                    ui.horizontal_wrapped(|ui| {
                        level_picker(ui, if index == 0 { "Strength" } else { name }, &mut choice[0], control.max);
                        if control.has_weight() {
                            level_picker(ui, "Weight", &mut choice[1], 3);
                        }
                        let button = ["Apply body shape", "Apply cardio", "Apply focus"][index];
                        let applicable = control.plan(person, *choice).is_ok_and(|edits| !edits.is_empty());
                        if ui.add_enabled(applicable, studio_ui::primary(button)).clicked() {
                            selected = Some((index, *choice));
                        }
                    });
                    let stored = control.stored();
                    if stored[0] > control.max || stored[1] > 3 || control.plan(person, stored).is_ok_and(|edits| !edits.is_empty()) {
                        ui.weak("Saved values disagree. Applying a level will synchronize its linked fields.");
                    }
                });
            });
            ui.add_space(4.0);
        }
        let mut changed = false;
        if let Some((index, choice)) = selected {
            self.message = match apply(save, person, index, choice) {
                Ok(true) => {
                    changed = true;
                    self.refresh(save);
                    Some((
                        person,
                        format!(
                            "{} · {} applied to draft.",
                            CHARACTERS[person], NAMES[index]
                        ),
                    ))
                }
                Ok(false) => None,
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

fn level_picker(ui: &mut egui::Ui, label: &str, choice: &mut u32, max: u32) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .selected_text(format!("Level {}", *choice + 1))
        .show_ui(ui, |ui| {
            for level in 0..=max {
                ui.selectable_value(choice, level, format!("{label} level {}", level + 1));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC: &[u8] = include_bytes!("../fixtures/character-story.jsav");

    #[test]
    fn synchronizes_body_weight_and_appearance_without_touching_capacity() {
        let mut save = Save::load(SYNTHETIC).unwrap();
        let [_, other] = inspect(&save).unwrap();
        assert!(apply(&mut save, 0, 0, [4, 2]).unwrap());
        let document = save.section_json(PHYSIQUE).unwrap();
        let record = &document.pointer(ROOT).unwrap()[ACTORS[0]];
        assert_eq!(record[PACKED_BODY], 18);
        assert_eq!(record[MUSCLE.level], 4);
        assert_eq!(record[WEIGHT.level], 2);

        let document = save.section_json(CHARACTER).unwrap();
        let attributes = attributes(&document).unwrap();
        let (lucia, _) = attributes[0].as_ref().unwrap();
        assert_eq!(lucia[29], 100);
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
        assert!(!apply(&mut save, 0, 0, [4, 2]).unwrap());
        assert_eq!(save.bytes(), after);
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
        assert!(apply(&mut save, 1, 1, [3, 0]).unwrap());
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
        assert!(apply(&mut save, 1, 2, [0, 0]).unwrap());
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


}
