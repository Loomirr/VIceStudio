//! Character scores and skills. Layout research is credited in CREDITS.md.
use super::{ATTRIBUTES, CHARACTER, RECORDS, array, named_records};
use crate::{save::Save, studio_ui};
use eframe::egui;
use serde_json::Value;

const ROOT: &str = "/$0x7a47cb05/$0x22a87829";
const SCORE: &str = "$0x177caa16";
const HOLD: &str = "$0x5a5b3473";
const BOND: &str = "$0xab1347a3";
const BOND_LEVEL: &str = "$0x650b110b";
const LOCKED: &str = "$0x5a51aa09";
const DISABLED: &str = "$0xa166f47a";
const METER_SLOT: usize = 24;
const SKILL_SLOTS: [usize; 7] = [9, 10, 13, 15, 19, 20, 35];
const OBSERVED_RELATIONSHIP: [(i32, i32); 2] = [(85, 2), (98, 3)];

#[derive(Clone, Debug, PartialEq)]
struct CriminalProfile {
    score: f64,
    hold: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
struct Progress {
    path: String,
    meter: u8,
    skills: [u8; SKILL_SLOTS.len()],
}

#[derive(Clone, Debug, PartialEq)]
struct Actor {
    path: String,
    profile: Option<CriminalProfile>,
    progress: Option<Progress>,
}

#[derive(Clone, Debug, PartialEq)]
struct Relationship {
    value: i32,
    lower: i32,
    cap: i32,
    level: i32,
    locked: bool,
    disabled: bool,
}

impl Relationship {
    fn held(&self) -> bool {
        self.locked || self.disabled
    }

    fn read(root: &Value) -> Option<Self> {
        let num = |key: &str| i32::try_from(root.get(key)?.as_i64()?).ok();
        let state = Self {
            value: num(BOND)?,
            lower: num("$0xe32a3fbf")?,
            cap: num("$0x41319109")?,
            level: num(BOND_LEVEL)?,
            locked: root.get(LOCKED)?.as_bool()?,
            disabled: root.get(DISABLED)?.as_bool()?,
        };
        (state.lower <= state.cap).then_some(state)
    }
}

#[derive(Debug, Default)]
struct State {
    individual: Option<(i64, i64)>,
    actors: [Option<Actor>; 2],
    bond: Option<Relationship>,
}

fn inspect(save: &Save) -> Result<State, String> {
    let document = save.section_json(CHARACTER)?;
    let root = document
        .pointer(ROOT)
        .ok_or("No player records in this slot.")?;
    let actors = named_records(&document)?.map(|found| {
        found.map(|(index, record)| {
            let path = format!("{RECORDS}/{index}");
            let profile = record
                .get(SCORE)
                .and_then(Value::as_f64)
                .map(|score| CriminalProfile {
                    score,
                    hold: record
                        .get(HOLD)
                        .and_then(Value::as_u64)
                        .and_then(|value| u8::try_from(value).ok())
                        .filter(|&level| level <= 3),
                });
            let progress = (|| {
                let (attrs, suffix) = array(record.get(ATTRIBUTES)?)?;
                let read = |slot: usize| {
                    u8::try_from(attrs.get(slot)?.as_u64()?)
                        .ok()
                        .filter(|&v| v <= 100)
                };
                let mut skills = [0; SKILL_SLOTS.len()];
                for (skill, slot) in skills.iter_mut().zip(SKILL_SLOTS) {
                    *skill = read(slot)?;
                }
                Some(Progress {
                    path: format!("{path}/{ATTRIBUTES}{suffix}"),
                    meter: read(METER_SLOT)?,
                    skills,
                })
            })();
            Actor {
                path,
                profile,
                progress,
            }
        })
    });
    Ok(State {
        individual: root["$0x3ad16e12"].as_i64().zip(root["$0x4dd72bd6"].as_i64()),
        actors,
        bond: Relationship::read(root),
    })
}

enum Edit {
    Score { score: f64, clear_hold: bool },
    FillMeter,
    Skills([u8; SKILL_SLOTS.len()]),
    Relationship { score: i32, level: Option<i32> },
    ClearRelationshipHold,
}

fn apply(save: &mut Save, person: usize, edit: Edit) -> Result<bool, String> {
    let state = inspect(save)?;
    let actor = || {
        state
            .actors
            .get(person)
            .and_then(Option::as_ref)
            .ok_or("Character record unavailable.")
    };
    let progress = || {
        actor()?
            .progress
            .as_ref()
            .ok_or("Character attributes unavailable.")
    };
    let mut patches = Vec::new();
    let mut push =
        |root: &str, key: &str, value: Value| patches.push((format!("{root}/{key}"), value));
    match edit {
        Edit::Score { score, clear_hold } => {
            if !(-100.0..=4.0).contains(&score) {
                return Err("Choose a criminal profile score from −100 to 4.".into());
            }
            let actor = actor()?;
            let old = actor
                .profile
                .as_ref()
                .ok_or("Criminal profile unavailable.")?;
            if clear_hold {
                if !old.hold.is_some_and(|level| level > 0) {
                    return Err("This character has no verified profile hold to clear.".into());
                }
                push(&actor.path, HOLD, Value::from(0));
            }
            if score != old.score {
                let rounded = (f64::from(score as f32) * 1_000_000.0).round() / 1_000_000.0;
                if rounded != old.score {
                    push(&actor.path, SCORE, Value::from(rounded));
                }
            }
        }
        Edit::FillMeter => {
            let progress = progress()?;
            if progress.meter < 100 {
                push(&progress.path, &METER_SLOT.to_string(), Value::from(100));
            }
        }
        Edit::Skills(wanted) => {
            let progress = progress()?;
            for ((slot, old), new) in SKILL_SLOTS.into_iter().zip(progress.skills).zip(wanted) {
                if old == new {
                    continue;
                }
                if new < old || new > 99 {
                    return Err(
                        "Raise skill values up to 99, or leave them at their saved values.".into(),
                    );
                }
                push(&progress.path, &slot.to_string(), Value::from(new));
            }
        }
        Edit::Relationship { score, level } => {
            let relationship = state.bond.ok_or("Relationship fields unavailable.")?;
            if relationship.held() {
                return Err("The story currently holds this relationship.".into());
            }
            if !(relationship.lower..=relationship.cap).contains(&score) {
                return Err("Choose a value within the saved relationship limits.".into());
            }
            if score != relationship.value {
                push(ROOT, BOND, Value::from(score));
            }
            if let Some(level) = level {
                if !(1..=4).contains(&level) {
                    return Err("Choose a stored relationship level from 1 to 4.".into());
                }
                if level != relationship.level {
                    push(ROOT, BOND_LEVEL, Value::from(level));
                }
            }
        }
        Edit::ClearRelationshipHold => {
            let relationship = state.bond.ok_or("Relationship fields unavailable.")?;
            if !relationship.held() {
                return Err("The relationship has no hold to clear.".into());
            }
            push(ROOT, LOCKED, Value::from(false));
            push(ROOT, DISABLED, Value::from(false));
            push(ROOT, BOND, Value::from(relationship.cap));
            push(ROOT, BOND_LEVEL, Value::from(4));
        }
    }
    if patches.is_empty() {
        return Ok(false);
    }
    let mut next = save.clone();
    let changes: Vec<_> = patches
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect();
    next.patch_section(CHARACTER, &changes)?;
    let document = next.section_json(CHARACTER)?;
    if patches
        .iter()
        .any(|(path, value)| document.pointer(path) != Some(value))
    {
        return Err("The character edit failed read-back.".into());
    }
    *save = next;
    Ok(true)
}

fn profile_name(profile: &CriminalProfile) -> &'static str {
    match profile.score {
        _ if profile.hold == Some(3) => "Irredeemable hold",
        4.0 => "Professional",
        score if (-27.0..=-24.2).contains(&score) => "Hardened",
        _ => "Unmapped profile score",
    }
}

#[derive(Default)]
pub(super) struct Panel {
    revision: Option<u64>,
    state: State,
    scores: [f64; 2],
    skills: [[u8; SKILL_SLOTS.len()]; 2],
    bond: i32,
    bond_level: i32,
    overrides: bool,
    message: String,
}

impl Panel {
    fn refresh(&mut self, save: &Save) {
        if self.revision == Some(save.revision()) {
            return;
        }
        let next = inspect(save).unwrap_or_default();
        for (person, actor) in next.actors.iter().enumerate() {
            let old = self.state.actors[person].as_ref();
            let saved_profile = |actor: Option<&Actor>| {
                actor
                    .and_then(|actor| actor.profile.as_ref())
                    .map(|profile| profile.score)
            };
            let saved_skills = |actor: Option<&Actor>| {
                actor
                    .and_then(|actor| actor.progress.as_ref())
                    .map(|progress| progress.skills)
            };
            let profile = saved_profile(actor.as_ref());
            let skills = saved_skills(actor.as_ref());
            if saved_profile(old) != profile {
                self.scores[person] = profile.unwrap_or_default();
            }
            if saved_skills(old) != skills {
                self.skills[person] = skills.unwrap_or_default();
            }
        }
        if self.state.bond != next.bond {
            self.bond = next.bond.as_ref().map_or(0, |bond| bond.value);
            self.bond_level = next.bond.as_ref().map_or(0, |bond| bond.level);
        }
        self.state = next;
        self.revision = Some(save.revision());
    }

    pub(super) fn has_pending(&self) -> bool {
        self.state.actors.iter().enumerate().any(|(person, actor)| {
            actor.as_ref().is_some_and(|actor| {
                actor
                    .profile
                    .as_ref()
                    .is_some_and(|profile| profile.score != self.scores[person])
                    || actor
                        .progress
                        .as_ref()
                        .is_some_and(|progress| progress.skills != self.skills[person])
            })
        }) || self.state.bond.as_ref().is_some_and(|bond| {
            !bond.held() && (bond.value != self.bond || bond.level != self.bond_level)
        })
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, person: usize) -> bool {
        self.refresh(save);
        let mut edit = None;
        if let Some(actor) = &self.state.actors[person] {
            if let Some(profile) = &actor.profile {
                studio_ui::surface(12).show(ui, |ui| {
                    ui.heading("Criminal profile");
                    ui.weak("GTA VI’s equivalent of honor. Lucia and Jason each have their own profile.");
                    ui.weak(format!("{} · Saved score {:.2}", profile_name(profile), profile.score));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Score");
                        let score = &mut self.scores[person];
                        ui.add(egui::DragValue::new(score).range(-100.0..=4.0).speed(0.2).max_decimals(6).clamp_existing_to_range(false));
                        if ui.button("Professional").clicked() { *score = 4.0; }
                        if ui.button("Hardened").clicked() { *score = -25.0; }
                        if ui.add_enabled(*score != profile.score, studio_ui::primary("Apply profile score")).clicked() {
                            edit = Some(Edit::Score { score: *score, clear_hold: false });
                        }
                        if *score != profile.score && ui.small_button("Reset score").clicked() { *score = profile.score; }
                    });
                    if let Some(level) = profile.hold.filter(|&level| level > 0) {
                        ui.weak(format!("Breaking-point level {level} · This hold can override the score in-game."));
                        if self.overrides && ui.button("Clear profile hold and apply score").clicked() {
                            edit = Some(Edit::Score { score: self.scores[person], clear_hold: true });
                        }
                    }
                });
                ui.add_space(10.0);
            }
            if let Some(progress) = &actor.progress {
                studio_ui::surface(12).show(ui, |ui| {
                    ui.heading("Special meter and skills");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("Special meter · {} / 100", progress.meter));
                        if ui
                            .add_enabled(
                                progress.meter < 100,
                                egui::Button::new("Fill special meter"),
                            )
                            .clicked()
                        {
                            edit = Some(Edit::FillMeter);
                        }
                    });
                    ui.weak(
                        "The game’s names for these seven skill attributes are still unverified.",
                    );
                    let choices = &mut self.skills[person];
                    ui.horizontal_wrapped(|ui| {
                        for ((slot, current), wanted) in SKILL_SLOTS
                            .into_iter()
                            .zip(progress.skills)
                            .zip(choices.iter_mut())
                        {
                            ui.vertical(|ui| {
                                ui.label(format!("Attribute {slot}"));
                                ui.add_enabled(
                                    current < 99,
                                    egui::DragValue::new(wanted).range(current..=current.max(99)),
                                );
                            });
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Raise to at least 60").clicked() {
                            choices
                                .iter_mut()
                                .for_each(|value| *value = (*value).max(60));
                        }
                        if ui.button("Raise to at least 99").clicked() {
                            choices
                                .iter_mut()
                                .for_each(|value| *value = (*value).max(99));
                        }
                        if ui
                            .add_enabled(
                                *choices != progress.skills,
                                studio_ui::primary("Apply skill values"),
                            )
                            .clicked()
                        {
                            edit = Some(Edit::Skills(*choices));
                        }
                        if *choices != progress.skills
                            && ui.small_button("Reset skill choices").clicked()
                        {
                            *choices = progress.skills;
                        }
                    });
                });
                ui.add_space(10.0);
            }
        }
        if let Some(bond) = &self.state.bond {
            studio_ui::surface(12).show(ui, |ui| {
                ui.heading("Lucia & Jason’s relationship");
                if let Some((lucia, jason)) = self.state.individual {
                    ui.label(format!("Individual values · Lucia {lucia} · Jason {jason}"))
                        .on_hover_text("These are separate from the shared score. Their effect is still unknown.");
                }
                ui.weak(format!(
                    "Saved score {} · Stored level {} · Story range {}–{}",
                    bond.value, bond.level, bond.lower, bond.cap
                ));
                if bond.held() {
                    ui.label(if bond.disabled {
                        "The story has disabled this relationship."
                    } else {
                        "The story has locked this relationship."
                    });
                    if self.overrides && ui.button("Clear relationship hold and maximize").clicked()
                    {
                        edit = Some(Edit::ClearRelationshipHold);
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Relationship score");
                        ui.add(
                            egui::DragValue::new(&mut self.bond)
                                .range(bond.lower..=bond.cap)
                                .clamp_existing_to_range(false),
                        );
                        if ui.button("Use story maximum").clicked() {
                            self.bond = bond.cap;
                        }
                    });
                    ui.collapsing("Stored relationship level", |ui| {
                        ui.weak("Experimental. The game may recalculate the visible relationship level after loading.");
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Stored level");
                            ui.add(egui::DragValue::new(&mut self.bond_level).range(1..=4).clamp_existing_to_range(false));
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (score, level) in OBSERVED_RELATIONSHIP {
                                if ui.add_enabled((bond.lower..=bond.cap).contains(&score),
                                    egui::Button::new(format!("Use observed score {score} / level {level}"))).clicked()
                                {
                                    self.bond = score;
                                    self.bond_level = level;
                                }
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        let changed = self.bond != bond.value || self.bond_level != bond.level;
                        if ui.add_enabled(changed, studio_ui::primary("Apply relationship")).clicked() {
                            edit = Some(Edit::Relationship {
                                score: self.bond,
                                level: (self.bond_level != bond.level).then_some(self.bond_level),
                            });
                        }
                        if changed && ui.small_button("Reset relationship").clicked() {
                            self.bond = bond.value;
                            self.bond_level = bond.level;
                        }
                    });
                }
            });
        }
        ui.checkbox(&mut self.overrides, "Show experimental hold overrides");

        let mut changed = false;
        if let Some(edit) = edit {
            let score_edit = matches!(edit, Edit::Score { .. });
            match apply(save, person, edit) {
                Ok(true) => {
                    self.refresh(save);
                    self.message = "Character edit applied to draft.".into();
                    changed = true;
                }
                Ok(false) => {
                    if score_edit
                        && let Some(profile) = self.state.actors[person]
                            .as_ref()
                            .and_then(|actor| actor.profile.as_ref())
                    {
                        self.scores[person] = profile.score;
                    }
                    self.message.clear();
                }
                Err(error) => self.message = error,
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(held: bool) -> Save {
        let mut save = Save::load(include_bytes!("../fixtures/character-story.jsav")).unwrap();
        let mut document = save.section_json(CHARACTER).unwrap();
        let root = document.pointer_mut(ROOT).unwrap().as_object_mut().unwrap();
        for (name, value) in [
            (BOND, Value::from(53)),
            ("$0x41319109", Value::from(69)),
            ("$0xe32a3fbf", Value::from(22)),
            (BOND_LEVEL, Value::from(2)),
            (LOCKED, Value::from(held)),
            (DISABLED, Value::from(false)),
        ] {
            root.insert(name.into(), value);
        }
        let names = named_records(&document)
            .unwrap()
            .map(|actor| actor.unwrap().0);
        for (person, index) in names.into_iter().enumerate() {
            let actor = document
                .pointer_mut(&format!("{RECORDS}/{index}"))
                .unwrap()
                .as_object_mut()
                .unwrap();
            actor.insert(SCORE.into(), Value::from(-27.0));
            actor.insert(
                HOLD.into(),
                Value::from(if held && person == 0 { 3 } else { 0 }),
            );
        }
        save.replace_section(CHARACTER, serde_json::to_vec(&document).unwrap())
            .unwrap();
        save
    }

    #[test]
    fn writes_only_the_selected_skill_and_current_meter_slots() {
        let mut save = fixture(false);
        let before = inspect(&save).unwrap();
        let progress = before.actors[1]
            .as_ref()
            .unwrap()
            .progress
            .as_ref()
            .unwrap();
        let path = progress.path.clone();
        let mut skills = progress.skills;
        skills[4] = 61;
        assert!(apply(&mut save, 1, Edit::Skills(skills)).unwrap());
        assert!(apply(&mut save, 1, Edit::FillMeter).unwrap());
        let mut expected = fixture(false).section_json(CHARACTER).unwrap();
        *expected.pointer_mut(&format!("{path}/19")).unwrap() = Value::from(61);
        *expected.pointer_mut(&format!("{path}/24")).unwrap() = Value::from(100);
        assert_eq!(save.section_json(CHARACTER).unwrap(), expected);
        let bytes = save.bytes();
        skills[4] = 59;
        assert!(apply(&mut save, 1, Edit::Skills(skills)).is_err());
        assert!(!apply(&mut save, 1, Edit::FillMeter).unwrap());
        assert_eq!(save.bytes(), bytes);
    }

    #[test]
    fn respects_story_range_and_keeps_holds_until_explicitly_overridden() {
        let mut save = fixture(true);
        let before = save.bytes();
        assert!(
            apply(
                &mut save,
                1,
                Edit::Relationship {
                    score: 55,
                    level: None
                }
            )
            .is_err()
        );
        assert!(
            apply(
                &mut save,
                1,
                Edit::Score {
                    score: 4.0,
                    clear_hold: true
                }
            )
            .is_err()
        );
        assert_eq!(save.bytes(), before);
        assert!(
            apply(
                &mut save,
                0,
                Edit::Score {
                    score: 4.0,
                    clear_hold: false
                }
            )
            .unwrap()
        );
        let state = inspect(&save).unwrap();
        assert_eq!(
            state.actors[0].as_ref().unwrap().profile,
            Some(CriminalProfile {
                score: 4.0,
                hold: Some(3)
            })
        );
        assert!(
            apply(
                &mut save,
                0,
                Edit::Score {
                    score: 4.0,
                    clear_hold: true
                }
            )
            .unwrap()
        );
        assert!(apply(&mut save, 0, Edit::ClearRelationshipHold).unwrap());
        let state = inspect(&save).unwrap();
        assert_eq!(
            state.actors[0].as_ref().unwrap().profile,
            Some(CriminalProfile {
                score: 4.0,
                hold: Some(0)
            })
        );
        assert_eq!(
            state.actors[1].as_ref().unwrap().profile,
            Some(CriminalProfile {
                score: -27.0,
                hold: Some(0)
            })
        );
        assert_eq!(
            state.bond,
            Some(Relationship {
                value: 69,
                lower: 22,
                cap: 69,
                level: 4,
                locked: false,
                disabled: false
            })
        );
        let bytes = save.bytes();
        assert!(
            apply(
                &mut save,
                0,
                Edit::Relationship {
                    score: 70,
                    level: None
                }
            )
            .is_err()
        );
        assert_eq!(save.bytes(), bytes);
        assert!(
            apply(
                &mut save,
                0,
                Edit::Relationship {
                    score: 22,
                    level: None
                }
            )
            .unwrap()
        );
        assert_eq!(inspect(&save).unwrap().bond.unwrap().level, 4);
    }


}
