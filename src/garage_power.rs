//! What fitted upgrades do to a car, from the game's handling data. The five menu
//! ratings are fixed per model; the game publishes none for a tuned car, so VIce
//! shows the changes themselves instead of inventing a new score.
use super::*;
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
struct Data {
    /// Handling entry -> field, operation, value.
    effects: HashMap<String, Vec<(String, String, f64)>>,
    /// Class tables that swap a general entry for the class's own.
    swaps: Vec<HashMap<String, String>>,
    /// Part word -> kind, stage, handling entry, word name.
    upgrades: HashMap<String, (String, Option<u8>, String, String)>,
    /// Model -> electric, stock values, class table.
    models: HashMap<String, (Option<bool>, BTreeMap<String, Option<f64>>, usize)>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../assets/vehicle-performance.json")).expect("vehicle performance"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mod {
    Add(f64),
    Percent(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fitted {
    pub label: String,
    pub effects: Vec<(&'static str, Mod)>,
}

/// Fields with a plain meaning: key, label, unit, factor from the stored value.
const FIELDS: &[(&str, &str, &str, f64)] = &[
    ("torque", "Engine torque", "N·m", 1.),
    ("rev1", "Rev limit", "rpm", 1.),
    ("shift1", "Gear change", "s", 1.),
    ("top", "Gearing limit", "mph", 2.23694),
    ("brake", "Brake force", "", 1.),
    ("drag", "Air drag", "", 1.),
    ("ride", "Ride height", "cm", 100.),
];

fn field(key: &str) -> Option<&'static (&'static str, &'static str, &'static str, f64)> {
    FIELDS.iter().find(|f| f.0 == key)
}

/// Known upgrades among the car's parts, with this car class's own numbers.
pub(super) fn fitted(model: u32, words: &[u32]) -> Vec<Fitted> {
    let data = data();
    let Some((electric, base, swap)) = data.models.get(&format!("{model:08x}")) else {
        return Vec::new();
    };
    let table = &data.swaps[*swap];
    let mut found = Vec::new();
    for word in words {
        let Some((kind, stage, entry, name)) = data.upgrades.get(&format!("{word:08x}")) else {
            continue;
        };
        // A race kit without a level is one kit only where the class merges its levels.
        if kind == "race_prep" && stage.is_none() && (matches!(swap, 0 | 8 | 12 | 13 | 14) || name.ends_with("rally")) {
            continue;
        }
        let entry = table.get(entry).unwrap_or(entry);
        let effects = data
            .effects
            .get(entry)
            .into_iter()
            .flatten()
            .filter_map(|(key, op, value)| {
                let f = field(key)?;
                // Stock 0 or missing means the car has no such value (an EV's revs).
                base.get(key).copied().flatten().filter(|b| *b != 0.)?;
                match op.as_str() {
                    "add" => Some((f.0, Mod::Add(*value))),
                    "percent" => Some((f.0, Mod::Percent(*value))),
                    _ => None,
                }
            })
            .collect();
        let title = match kind.as_str() {
            "engine" if *electric == Some(true) => "Motor",
            "engine" => "Engine",
            "motor" => "Motor",
            "transmission" => "Transmission",
            "supercharger" => "Supercharger",
            "turbo" => "Turbo",
            "suspension" => "Suspension",
            "brakes" => "Brakes",
            "weight" => "Weight reduction",
            "aero" => "Aero kit",
            "intake" => "Intake",
            "air_filter" => "Air filter",
            "exhaust" => "Exhaust",
            "race_prep" => "Race kit",
            "nitrous" => "Nitrous",
            "kers" => "KERS boost",
            _ => continue,
        };
        let label = stage.map_or_else(|| title.to_owned(), |n| format!("{title} {n}"));
        found.push(Fitted { label, effects });
    }
    found
}

fn change(key: &str, m: Mod) -> String {
    let (_, _, unit, factor) = field(key).unwrap();
    match m {
        Mod::Percent(p) if key == "shift1" && p < 0. => format!("{:.0}% quicker", -p * 100.),
        Mod::Percent(p) => format!("{:+.0}%", p * 100.),
        Mod::Add(v) if unit.is_empty() => format!("{:+.2}", v * factor),
        Mod::Add(v) => format!("{:+.0} {unit}", v * factor),
    }
}

/// One upgrade in a sentence, for this model: "Engine torque +200 N·m, rev limit +20%".
pub(super) fn describe(model: u32, word: u32) -> Option<String> {
    let kit = fitted(model, &[word]).pop()?;
    let mut text = Vec::new();
    for (key, m) in &kit.effects {
        let label = field(key)?.1;
        text.push(format!("{} {}", if text.is_empty() { label.to_owned() } else { label.to_lowercase() }, change(key, *m)));
    }
    (!text.is_empty()).then(|| text.join(", "))
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub label: &'static str,
    pub stock: String,
    /// The value with upgrades, only when a single upgrade touches it: how the game
    /// stacks two changes to one field isn't known.
    pub now: Option<String>,
    pub changes: Vec<String>,
    pub better: bool,
}

fn number(key: &str, v: f64) -> String {
    let (_, _, unit, factor) = field(key).unwrap();
    let v = v * factor;
    match (key, unit.is_empty()) {
        ("shift1", _) => format!("{v:.2} s"),
        (_, true) if v < 0.01 => format!("{:.2}", v * 10_000.),
        (_, true) => format!("{v:.2}"),
        _ => format!("{v:.0} {unit}"),
    }
}

pub(super) fn sheet(model: u32, words: &[u32]) -> Vec<Row> {
    let Some((_, base, _)) = data().models.get(&format!("{model:08x}")) else {
        return Vec::new();
    };
    let kits = fitted(model, words);
    FIELDS
        .iter()
        .filter_map(|(key, label, ..)| {
            let stock = base.get(*key).copied().flatten().filter(|v| *v != 0.)?;
            let mods: Vec<Mod> = kits.iter().flat_map(|k| &k.effects).filter(|(k, _)| k == key).map(|(_, m)| *m).collect();
            if *key == "ride" && mods.is_empty() {
                return None;
            }
            let now = match mods[..] {
                [Mod::Add(v)] => Some(stock + v),
                [Mod::Percent(p)] => Some(stock * (1. + p)),
                _ => None,
            };
            let up = mods.iter().all(|m| matches!(m, Mod::Add(v) | Mod::Percent(v) if *v > 0.));
            let down = mods.iter().all(|m| matches!(m, Mod::Add(v) | Mod::Percent(v) if *v < 0.));
            Some(Row {
                label,
                stock: number(key, stock),
                now: now.map(|v| number(key, v)),
                changes: mods.iter().map(|m| change(key, *m)).collect(),
                better: !mods.is_empty() && if matches!(*key, "shift1" | "drag") { down } else { up },
            })
        })
        .collect()
}

pub(super) fn show(ui: &mut egui::Ui, name: &str, model: u32, words: &[u32]) {
    use crate::studio_ui::{self as skin, ICE, MUTED, WHITE};
    if let Some(scores) = base_ratings(name) {
        for (label, score) in ["Speed", "Acceleration", "Asphalt handling", "Off-road handling", "Strength"].into_iter().zip(scores) {
            skin::meter(ui, ("rating", model, label), label, score / 10., &format!("{score:.1}"));
        }
        ui.label(egui::RichText::new("Stock ratings from the game's menu").size(12.).color(MUTED));
        ui.add_space(8.);
    }
    let rows = sheet(model, words);
    if rows.is_empty() {
        ui.label(egui::RichText::new("No handling data for this model.").color(MUTED));
        return;
    }
    egui::Grid::new(("power", model)).num_columns(3).spacing([22., 6.]).show(ui, |ui| {
        for row in &rows {
            ui.label(egui::RichText::new(row.label).color(MUTED));
            ui.label(egui::RichText::new(&row.stock).color(if row.changes.is_empty() { WHITE } else { MUTED }));
            if !row.changes.is_empty() {
                let text = match &row.now {
                    Some(now) => format!("{now}   ({})", row.changes[0]),
                    None => row.changes.join(" and "),
                };
                ui.label(egui::RichText::new(text).strong().color(if row.better { ICE } else { WHITE }));
            }
            ui.end_row();
        }
    });
    let kits = fitted(model, words);
    if !kits.is_empty() {
        ui.add_space(4.);
        ui.label(egui::RichText::new(format!("Fitted: {}", kits.iter().map(|k| k.label.as_str()).collect::<Vec<_>>().join(", "))).color(MUTED));
        if kits.iter().any(|k| k.effects.is_empty()) {
            ui.label(egui::RichText::new("Some fitted parts have no known numbers in the game data.").size(12.).color(MUTED));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(model: &str, words: &[&str], label: &str) -> Row {
        let words: Vec<_> = words.iter().map(|w| game_hash(w)).collect();
        sheet(game_hash(model), &words).into_iter().find(|r| r.label == label).unwrap()
    }

    #[test]
    fn upgrades_use_the_numbers_of_the_cars_own_class() {
        let sultan = &["sport_statmod_engine4"];
        assert_eq!(row("sultan", sultan, "Engine torque").now.as_deref(), Some("501 N·m"));
        assert_eq!(row("sultan", sultan, "Engine torque").stock, "301 N·m");
        assert_eq!(row("sultan", sultan, "Rev limit").now.as_deref(), Some("11400 rpm"));
        let banshee = &["cmn_statmod_engine1", "cmn_statmod_transmission3"];
        assert_eq!(row("banshee", banshee, "Engine torque").now.as_deref(), Some("524 N·m"));
        assert_eq!(row("banshee", banshee, "Gear change").now.as_deref(), Some("0.10 s"));
        // Two changes to one value: both are listed, no result is claimed.
        let limit = row("banshee", banshee, "Gearing limit");
        assert_eq!((limit.now, limit.changes.len()), (None, 2));
        let stacked = row("ganado", &["muscle_statmod_engine3", "cmn_statmod_induction_supercharger_3"], "Engine torque");
        assert_eq!((stacked.now, stacked.changes), (None, vec!["+150 N·m".into(), "+36%".into()]));
        assert_eq!(row("neon", &["cmn_statmod_motor2"], "Engine torque").now.as_deref(), Some("800 N·m"));
        assert!(sheet(game_hash("neon"), &[]).iter().all(|r| r.label != "Rev limit"), "an EV has no revs");
    }

    #[test]
    fn every_reference_in_the_table_resolves() {
        let d = data();
        for (word, (_, _, entry, name)) in &d.upgrades {
            assert_eq!(game_hash(name), u32::from_str_radix(word, 16).unwrap());
            for table in &d.swaps {
                assert!(d.effects.contains_key(table.get(entry).unwrap_or(entry)), "{name}");
            }
        }
        assert!(d.models.values().all(|m| m.2 < d.swaps.len()));
        assert!(sheet(1, &[1]).is_empty() && fitted(1, &[1]).is_empty());
    }
}
