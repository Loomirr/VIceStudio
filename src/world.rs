//! Story clock, active health and saved armour. Format reference: Save Garage
//! 1.52.0, engine/world.py (see NOTICE). The clock is stored in three sections.
use crate::save::Save;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use eframe::egui;
use serde_json::{Value, json};

const SIMPLE: u32 = 0x765fb4e3;
const PERSIST: u32 = 0x5399d3f4;
const SPAWN: u32 = 0xec2a7ce9;
const PED: u32 = 0xe528fe31;
const LOOKS: u32 = 0x9653b39d;
const TIME_KEYS: [&str; 3] = ["$0xc8893d05", "$0xfb8c5018", "$0xae65d6cb"];
const SPAWN_TIME: &str = "/$0x24d043f2/$0xec2a7ce9/$0x45a134ec/$0xdee94c27/$0x98775f68";
const HEALTH: &str = "/$0x7a47cb05/$0xe528fe31/$0x0834e1d0";
const PLAYERS: &str = "/$0x7a47cb05/$0x9653b39d/$0x32fe6867";
const PARTS: &str = "$0x5e8a4ee1";
const ARMOUR: &str = "$0x45b925e3";
const LIMIT: &str = "$0x9f8e2fa0";

fn clock(save: &Save, id: u32) -> Result<NaiveDateTime, String> {
    let section = save.section_json(id)?;
    let node = section
        .pointer(&format!("/$0x7a47cb05/$0x{id:08x}"))
        .ok_or("Missing world clock.")?;
    let number = |key: &str| {
        node[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("Invalid clock field.")
    };
    let year = i32::try_from(number("$0x9ebbbabf")?).map_err(|_| "Invalid game year.")?;
    let month = number("$0xbb64a995")?
        .checked_add(1)
        .ok_or("Invalid game month.")?;
    NaiveDate::from_ymd_opt(year, month, number("$0xdbcb068b")?)
        .and_then(|day| {
            day.and_hms_opt(
                number(TIME_KEYS[0]).ok()?,
                number(TIME_KEYS[1]).ok()?,
                number(TIME_KEYS[2]).ok()?,
            )
        })
        .ok_or_else(|| "Unsupported in-game clock.".to_owned())
}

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
        let time = clock(save, SIMPLE)?;
        let spawn = save.section_json(SPAWN)?;
        let clocks_agree = clock(save, PERSIST)? == time
            && spawn.pointer(SPAWN_TIME).and_then(Value::as_i64)
                == Some(time.and_utc().timestamp());
        let health = save
            .section_json(PED)?
            .pointer(HEALTH)
            .and_then(Value::as_f64)
            .ok_or("Unrecognized player health.")?;
        let looks = save.section_json(LOOKS)?;
        let players = looks
            .pointer(PLAYERS)
            .and_then(Value::as_array)
            .ok_or("Missing saved character appearance.")?;
        let mut armour = Vec::new();
        for (player, value) in players.iter().enumerate() {
            for (index, part) in value[PARTS]
                .as_array()
                .ok_or("Unsupported saved armour.")?
                .iter()
                .enumerate()
            {
                armour.push(Part {
                    path: format!("{PLAYERS}/{player}/{PARTS}/{index}/{ARMOUR}"),
                    current: part[ARMOUR].as_f64().ok_or("Invalid armour value.")?,
                    maximum: part[LIMIT].as_f64().ok_or("Invalid armour capacity.")?,
                });
            }
        }
        Ok(Self {
            clock: time,
            clocks_agree,
            health,
            armour,
        })
    }

    fn apply(
        &self,
        save: &mut Save,
        time: NaiveTime,
        health: f64,
        refill: bool,
    ) -> Result<(), String> {
        if health != self.health && !(1.0..=250.0).contains(&health) {
            return Err("Enter health from 1 to 250.".into());
        }
        let mut next = save.clone();
        if time != self.clock.time() {
            if !self.clocks_agree {
                return Err(
                    "The three saved clock values disagree. This time edit cannot be verified."
                        .into(),
                );
            }
            for id in [SIMPLE, PERSIST] {
                let paths = TIME_KEYS.map(|k| format!("/$0x7a47cb05/$0x{id:08x}/{k}"));
                let values = [time.hour(), time.minute(), time.second()];
                let edits: Vec<_> = paths
                    .iter()
                    .zip(values)
                    .map(|(path, v)| (path.as_str(), json!(v)))
                    .collect();
                next.patch_section(id, &edits)?;
            }
            next.patch_section(
                SPAWN,
                &[(
                    SPAWN_TIME,
                    json!(self.clock.date().and_time(time).and_utc().timestamp()),
                )],
            )?;
        }
        if health != self.health {
            next.patch_section(PED, &[(HEALTH, json!(health))])?;
        }
        if refill {
            let edits: Vec<_> = self
                .armour
                .iter()
                .filter(|p| p.maximum > p.current)
                .map(|p| (p.path.as_str(), json!(p.maximum)))
                .collect();
            if !edits.is_empty() {
                next.patch_section(LOOKS, &edits)?;
            }
        }
        let verified = World::read(&next)?;
        if verified.clock != self.clock.date().and_time(time)
            || (time != self.clock.time() && !verified.clocks_agree)
            || verified.health != health
            || self.armour.len() != verified.armour.len()
            || self.armour.iter().zip(&verified.armour).any(|(a, b)| {
                a.path != b.path
                    || a.maximum != b.maximum
                    || b.current
                        != if refill {
                            a.current.max(a.maximum)
                        } else {
                            a.current
                        }
            })
        {
            return Err("The edited world values failed read-back.".into());
        }
        *save = next;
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
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.map_tab, false, "Clock and health");
                ui.selectable_value(&mut self.map_tab, true, "Map exploration");
            })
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
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(430.));
            ui.heading("In this save");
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
}
