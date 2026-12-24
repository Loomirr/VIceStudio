//! Story clock, active health and saved armour. Field names match their game hashes.
//! Six story slots showed how the values relate: months count from zero, both clocks
//! agree, and the last spawn time is the same moment in seconds since 1970.
use crate::save::Save;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SIMPLE: u32 = 0x765fb4e3; // SimpleVariables
const PERSIST: u32 = 0x5399d3f4; // Persistence
const SPAWN: u32 = 0xec2a7ce9; // ScriptInitialSpawn
const PED: u32 = 0xe528fe31; // PlayerPed
const LOOKS: u32 = 0x9653b39d; // PlayerAppearance
const CLOCKS: [u32; 2] = [SIMPLE, PERSIST];
const LAST_TIME: &str = "/$0x24d043f2/$0xec2a7ce9/$0x45a134ec/$0xdee94c27/$0x98775f68";
const HEALTH: &str = "/$0x7a47cb05/$0xe528fe31/$0x0834e1d0";
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
/// 250 is the highest health seen in a story slot.
const HEALTH_RANGE: std::ops::RangeInclusive<f64> = 1.0..=250.0;
const UNSUPPORTED: &str = "This slot has unsupported world records.";

fn clock_path(section: u32, field: &str) -> String {
    format!("/$0x7a47cb05/$0x{section:08x}/{field}")
}

fn whole(doc: &Value, path: &str) -> Result<i64, String> {
    doc.pointer(path).and_then(Value::as_i64).ok_or_else(|| UNSUPPORTED.into())
}

fn finite(value: Option<&Value>) -> Result<f64, String> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite()).ok_or_else(|| UNSUPPORTED.into())
}

fn clock(save: &Save, section: u32) -> Result<NaiveDateTime, String> {
    let doc = save.section_json(section)?;
    let part = |field: &str| {
        u32::try_from(whole(&doc, &clock_path(section, field))?).map_err(|_| UNSUPPORTED.to_string())
    };
    let year = i32::try_from(part("$0x9ebbbabf")?).map_err(|_| UNSUPPORTED)?;
    let month = part("$0xbb64a995")?.checked_add(1).ok_or(UNSUPPORTED)?;
    NaiveDate::from_ymd_opt(year, month, part("$0xdbcb068b")?)
        .and_then(|day| {
            let [hour, minute, second] = TIME_FIELDS.map(|(field, _)| part(field).ok());
            day.and_hms_opt(hour?, minute?, second?)
        })
        .ok_or_else(|| UNSUPPORTED.into())
}

/// Hour, minute and second fields, each with the reader for its value.
const TIME_FIELDS: [(&str, fn(&NaiveTime) -> u32); 3] = [
    ("$0xc8893d05", NaiveTime::hour),
    ("$0xfb8c5018", NaiveTime::minute),
    ("$0xae65d6cb", NaiveTime::second),
];

struct Part {
    path: String,
    current: f64,
    maximum: f64,
}
struct World {
    clock: NaiveDateTime,
    clocks_agree: bool,
    health: f64,
    armour: Vec<Part>,
}

impl World {
    fn read(save: &Save) -> Result<Self, String> {
        let now = clock(save, SIMPLE)?;
        let last = whole(&save.section_json(SPAWN)?, LAST_TIME)?;
        let health = finite(save.section_json(PED)?.pointer(HEALTH))?;
        let looks = save.section_json(LOOKS)?;
        let players = looks.pointer(PLAYERS).and_then(Value::as_array).ok_or(UNSUPPORTED)?;
        let mut armour = Vec::new();
        for (player, record) in players.iter().enumerate() {
            let parts = record["$0x5e8a4ee1"].as_array().ok_or(UNSUPPORTED)?;
            for (index, part) in parts.iter().enumerate() {
                armour.push(Part {
                    path: format!("{PLAYERS}/{player}/$0x5e8a4ee1/{index}/$0x45b925e3"),
                    current: finite(part.get("$0x45b925e3"))?,
                    maximum: finite(part.get("$0x9f8e2fa0"))?,
                });
            }
        }
        Ok(Self {
            clock: now,
            clocks_agree: clock(save, PERSIST)? == now && last == now.and_utc().timestamp(),
            health,
            armour,
        })
    }

    /// Unchanged values are not rewritten. Any failure leaves the draft untouched.
    fn apply(&self, save: &mut Save, time: NaiveTime, health: f64, refill: bool) -> Result<(), String> {
        let mut edits: BTreeMap<u32, Vec<(String, Value)>> = BTreeMap::new();
        if time != self.clock.time() {
            if !self.clocks_agree {
                return Err("The saved clocks disagree, so the time can’t be changed.".into());
            }
            for section in CLOCKS {
                let fields = TIME_FIELDS.map(|(field, read)| (clock_path(section, field), json!(read(&time))));
                edits.entry(section).or_default().extend(fields);
            }
            let moment = self.clock.date().and_time(time).and_utc().timestamp();
            edits.entry(SPAWN).or_default().push((LAST_TIME.into(), json!(moment)));
        }
        if health != self.health {
            if !HEALTH_RANGE.contains(&health) {
                return Err("Enter a health value from 1 to 250.".into());
            }
            edits.entry(PED).or_default().push((HEALTH.into(), json!(health)));
        }
        if refill {
            for part in self.armour.iter().filter(|part| part.current < part.maximum) {
                edits.entry(LOOKS).or_default().push((part.path.clone(), json!(part.maximum)));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let mut staged = save.clone();
        staged.patch_sections(edits)?;
        let after = Self::read(&Save::load(&staged.bytes())?)?;
        let armour_kept = after.armour.len() == self.armour.len()
            && after.armour.iter().zip(&self.armour).all(|(new, old)| {
                let wanted = if refill { old.current.max(old.maximum) } else { old.current };
                new.current == wanted && new.maximum == old.maximum
            });
        if after.clock != self.clock.date().and_time(time)
            || after.clocks_agree != self.clocks_agree
            || after.health != health
            || !armour_kept
        {
            return Err("The world records changed unexpectedly. Nothing was applied.".into());
        }
        *save = staged;
        Ok(())
    }
}

#[derive(Default)]
pub struct WorldPanel {
    map_tab: bool,
    map: crate::map_reveal::Panel,
    revision: Option<u64>,
    data: Option<Result<World, String>>,
    time: String,
    health: String,
    refill: bool,
    message: String,
}

impl WorldPanel {
    fn reset(&mut self, save: &Save) {
        self.data = Some(World::read(save));
        if let Some(Ok(world)) = &self.data {
            self.time = world.clock.format("%H:%M:%S").to_string();
            self.health = world.health.to_string();
        }
        self.revision = Some(save.revision());
        self.refill = false;
        self.message.clear();
    }
    pub fn has_pending(&self) -> bool {
        self.data.as_ref().is_some_and(|data| {
            data.as_ref().is_ok_and(|w| {
                self.refill
                    || self.time != w.clock.format("%H:%M:%S").to_string()
                    || self.health.parse::<f64>() != Ok(w.health)
            })
        })
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.revision != Some(save.revision()) {
            self.reset(save);
        }
        ui.add_enabled_ui(!self.has_pending(), |ui| {
            crate::ocean::tabs(ui, &mut self.map_tab, [(false, "Clock and health"), (true, "Map exploration")]);
        });
        if self.map_tab {
            return match self.map.show(ui, save) {
                Ok(changed) => changed,
                Err(msg) => {
                    ui.colored_label(ui.visuals().error_fg_color, msg);
                    false
                }
            };
        }
        let Some(Ok(w)) = &self.data else {
            ui.label("This slot has no supported world records.");
            return false;
        };
        ui.add_space(8.);
        let clock = NaiveTime::parse_from_str(self.time.trim(), "%H:%M:%S").unwrap_or(w.clock.time());
        let mut minutes = clock.hour() * 60 + clock.minute();
        if crate::studio_ui::day_dial(ui, &mut minutes, w.clocks_agree) {
            self.time = format!("{:02}:{:02}:00", minutes / 60, minutes % 60);
        }
        crate::studio_ui::group(ui, "In this save", |ui| {
            egui::Grid::new("world-controls")
                .num_columns(2)
                .spacing([20.0, 12.0])
                .show(ui, |ui| {
                    ui.label("In-game date");
                    ui.label(w.clock.date().to_string());
                    ui.end_row();
                    ui.label("Time of day");
                    ui.add_enabled(
                        w.clocks_agree,
                        egui::TextEdit::singleline(&mut self.time)
                            .desired_width(100.)
                            .hint_text("HH:MM:SS"),
                    );
                    ui.end_row();
                    ui.label("Active character health");
                    ui.add(egui::TextEdit::singleline(&mut self.health).desired_width(100.));
                    ui.end_row();
                    let current: f64 = w.armour.iter().map(|p| p.current).sum();
                    let maximum: f64 = w.armour.iter().map(|p| p.maximum).sum();
                    ui.label("Saved armour");
                    ui.label(format!("{current:.1} / {maximum:.1}"));
                    ui.end_row();
                });
            let health = self.health.trim().parse::<f64>().unwrap_or(w.health);
            let armour: (f64, f64) = w.armour.iter().fold((0., 0.), |t, p| (t.0 + if self.refill { p.maximum } else { p.current }, t.1 + p.maximum));
            crate::studio_ui::meter(ui, "world-health", "Health", (health / *HEALTH_RANGE.end()) as f32, &format!("{health:.0}"));
            if armour.1 > 0. {
                crate::studio_ui::meter(ui, "world-armour", "Armour", (armour.0 / armour.1) as f32, &format!("{:.0}%", 100. * armour.0 / armour.1));
            }
            if !w.clocks_agree {
                ui.weak("Time editing is unavailable because the saved clocks disagree.");
            }
            ui.add_enabled(
                w.armour.iter().any(|p| p.current < p.maximum),
                egui::Checkbox::new(&mut self.refill, "Refill both characters’ saved armour"),
            );
        });
        let mut applied = false;
        let mut discard = false;
        let pending = self.has_pending();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(pending, crate::studio_ui::primary("Apply to draft"))
                .clicked()
            {
                let result = NaiveTime::parse_from_str(self.time.trim(), "%H:%M:%S")
                    .map_err(|_| "Use a 24-hour time such as 17:30:00.".to_string())
                    .and_then(|t| {
                        self.health
                            .trim()
                            .parse::<f64>()
                            .map_err(|_| "Enter a numeric health value.".to_string())
                            .and_then(|h| w.apply(save, t, h, self.refill))
                    });
                match result {
                    Ok(()) => applied = true,
                    Err(msg) => self.message = msg,
                };
            }
            discard = ui
                .add_enabled(pending, egui::Button::new("Discard"))
                .clicked();
        });
        if applied || discard {
            self.reset(save);
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &[u8] = include_bytes!("../fixtures/world-story.jsav");
    #[test]
    fn time_health_and_armour_reopen_and_keep_unrelated_sections() {
        let original = Save::load(FIXTURE).unwrap();
        let mut draft = original.clone();
        let w = World::read(&draft).unwrap();
        assert!(w.clocks_agree);
        let time = NaiveTime::from_hms_opt(23, 59, 59).unwrap();
        w.apply(&mut draft, time, 123.125, true).unwrap();
        let reopened = Save::load(&draft.bytes()).unwrap();
        let result = World::read(&reopened).unwrap();
        assert_eq!(result.clock, w.clock.date().and_time(time));
        assert!(result.clocks_agree);
        assert_eq!(result.health, 123.125);
        assert_eq!(
            result.armour.iter().map(|a| a.current).collect::<Vec<_>>(),
            [10., 0., 15., 9.]
        );
        for (id, body) in original
            .section_bodies()
            .filter(|(id, _)| ![SIMPLE, PERSIST, SPAWN, PED, LOOKS].contains(id))
        {
            assert_eq!(reopened.section_bytes(id), Some(body));
        }
    }
    #[test]
    fn no_op_and_invalid_health_leave_all_bytes_intact() {
        let mut draft = Save::load(FIXTURE).unwrap();
        let w = World::read(&draft).unwrap();
        w.apply(&mut draft, w.clock.time(), w.health, false)
            .unwrap();
        assert_eq!(draft.bytes(), FIXTURE);
        assert!(w.apply(&mut draft, NaiveTime::MIN, f64::NAN, true).is_err());
        assert_eq!(draft.bytes(), FIXTURE);
    }

    fn edited(section: u32, path: &str, value: Value) -> Save {
        let mut save = Save::load(FIXTURE).unwrap();
        save.patch_section(section, &[(path, value)]).unwrap();
        save
    }

    #[test]
    fn months_count_from_zero_and_the_spawn_time_is_the_same_moment() {
        // December is 11. A thirteenth month is refused.
        let month = clock_path(SIMPLE, "$0xbb64a995");
        let december = edited(SIMPLE, &month, json!(11));
        assert_eq!(chrono::Datelike::month(&clock(&december, SIMPLE).unwrap()), 12);
        assert!(!World::read(&december).unwrap().clocks_agree);
        assert!(World::read(&edited(SIMPLE, &month, json!(12))).is_err());
        let mut draft = Save::load(FIXTURE).unwrap();
        let world = World::read(&draft).unwrap();
        let time = NaiveTime::from_hms_opt(6, 7, 8).unwrap();
        world.apply(&mut draft, time, world.health, false).unwrap();
        let last = whole(&draft.section_json(SPAWN).unwrap(), LAST_TIME).unwrap();
        assert_eq!(last, world.clock.date().and_time(time).and_utc().timestamp());
        for id in [PED, LOOKS] {
            assert_eq!(draft.section_bytes(id), Save::load(FIXTURE).unwrap().section_bytes(id));
        }
    }

    #[test]
    fn disagreeing_clocks_block_time_but_not_health() {
        let mut draft = edited(SPAWN, LAST_TIME, json!(1));
        let world = World::read(&draft).unwrap();
        assert!(!world.clocks_agree);
        let before = draft.bytes();
        let time = NaiveTime::from_hms_opt(1, 2, 3).unwrap();
        assert!(world.apply(&mut draft, time, world.health, false).is_err());
        assert_eq!(draft.bytes(), before);
        world.apply(&mut draft, world.clock.time(), 77.5, false).unwrap();
        assert_eq!(World::read(&draft).unwrap().health, 77.5);
    }

    #[test]
    fn health_limits_are_atomic() {
        let mut draft = Save::load(FIXTURE).unwrap();
        let world = World::read(&draft).unwrap();
        let time = NaiveTime::from_hms_opt(1, 2, 3).unwrap();
        for health in [0.0, 0.99, -5.0, 250.01, f64::INFINITY, f64::NAN] {
            assert!(world.apply(&mut draft, time, health, true).is_err());
            assert_eq!(draft.bytes(), FIXTURE);
        }
        for health in [1.0, 250.0] {
            let mut draft = Save::load(FIXTURE).unwrap();
            world.apply(&mut draft, world.clock.time(), health, false).unwrap();
            assert_eq!(World::read(&draft).unwrap().health, health);
        }
    }
}
