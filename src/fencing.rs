//! Story fencing totals, checklist progress and linked challenge scores.
use crate::{
    completion::mirror_integer_stats,
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
    studio_ui,
};
use eframe::egui;
use std::collections::BTreeMap;

const EARNED: &str = "lifetimemoneyearned";
const SOLD: &str = "soldfence";
const CREDITED: &str = "buckme";
const FENCED: &str = "fenced";
const VEHICLE: &str = "vehicle";
const STORY: &str = "story000";
const LUCIA: &str = "charlucia";
const JASON: &str = "charjason";

#[derive(Clone, Copy)]
struct Fence(&'static str, &'static str);

const TYRONE: Fence = Fence("tyrone", "Tyrone");
const YASMANI: Fence = Fence("yasmani", "Yasmani");
const DUNK: Fence = Fence("dunk", "Dunk");
const BRIAN: Fence = Fence("brian", "Brian");
const DONNIE: Fence = Fence("donnie", "Donnie");
const RANDY: Fence = Fence("randy", "Randy");
const MOSES: Fence = Fence("moses", "Moses");
const FENCES: [Fence; 9] = [
    BRIAN,
    DONNIE,
    DUNK,
    MOSES,
    Fence("pilotpete", "Pilot Pete"),
    RANDY,
    Fence("raul", "Raul"),
    TYRONE,
    YASMANI,
];

struct Category {
    stat: &'static str,
    label: &'static str,
    target: i64,
    buyers: &'static [Fence],
    vehicle: bool,
}

const CATEGORIES: [Category; 4] = [
    Category {
        stat: "solddrugs",
        label: "Narcotics",
        target: 100_000,
        buyers: &[TYRONE, YASMANI, DUNK, BRIAN, DONNIE],
        vehicle: false,
    },
    Category {
        stat: "soldjewelry",
        label: "Jewelry",
        target: 100_000,
        buyers: &[YASMANI, DUNK, BRIAN, DONNIE, TYRONE],
        vehicle: false,
    },
    Category {
        stat: "soldcash",
        label: "Marked bills",
        target: 250_000,
        buyers: &[YASMANI, TYRONE, BRIAN, DONNIE],
        vehicle: false,
    },
    Category {
        stat: "soldvehicles",
        label: "Vehicles",
        target: 200_000,
        buyers: &[RANDY, MOSES],
        vehicle: true,
    },
];

pub(crate) fn is_linked_stat(base: u32, qual: u32) -> bool {
    let category = CATEGORIES
        .iter()
        .any(|category| game_hash(category.stat) == qual);
    (base == game_hash(EARNED) && (category || qual == game_hash(SOLD)))
        || (base == game_hash("totalprogressmade") && category)
        || (base == game_hash(FENCED) && qual == game_hash(VEHICLE))
}

type Key = (&'static str, &'static str, &'static str);

fn increment(totals: &mut BTreeMap<Key, i64>, key: Key, amount: i64) -> Result<(), String> {
    let current = totals.entry(key).or_default();
    *current = current
        .checked_add(amount)
        .ok_or("The combined sale amount is out of range.")?;
    Ok(())
}

fn statistic(stats: &Table, (base, qualifier, owner): Key) -> Result<i64, String> {
    let qual = if qualifier.is_empty() {
        0
    } else {
        game_hash(qualifier)
    };
    match stats.owned_value(game_hash(base), qual, game_hash(owner))? {
        Some(Scalar::Int(value)) if value >= 0 => Ok(value),
        _ => Err(format!(
            "Missing or invalid sale statistic for {base} {qualifier} · {owner}."
        )),
    }
}

struct Line {
    earned: i64,
    lucia: i64,
    jason: i64,
    buyers: Vec<i64>,
    counted_by_contacts: i64,
}

impl Line {
    fn read(stats: &Table, category: &Category) -> Result<Self, String> {
        let read = |owner| statistic(stats, (EARNED, category.stat, owner));
        let earned = read(STORY)?;
        let lucia = read(LUCIA)?;
        let jason = read(JASON)?;
        let buyers = category
            .buyers
            .iter()
            .map(|fence| read(fence.0))
            .collect::<Result<_, _>>()?;
        let counted_by_contacts = FENCES.iter().try_fold(0_i64, |total, fence| {
            total
                .checked_add(read(fence.0)?)
                .ok_or_else(|| String::from("Fence earnings are out of range."))
        })?;
        if lucia.checked_add(jason) != Some(earned)
            || counted_by_contacts > earned
            || (!category.vehicle && counted_by_contacts != earned)
        {
            return Err(format!(
                "The saved {} totals disagree with the character or contact records.",
                category.label.to_lowercase()
            ));
        }
        Ok(Self {
            earned,
            lucia,
            jason,
            buyers,
            counted_by_contacts,
        })
    }

    fn default_buyer(&self) -> usize {
        self.buyers
            .iter()
            .enumerate()
            .max_by_key(|(index, earned)| (**earned, std::cmp::Reverse(*index)))
            .map_or(0, |(index, _)| index)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Character {
    #[default]
    Lucia,
    Jason,
}

impl Character {
    fn owner(self) -> &'static str {
        match self {
            Self::Lucia => LUCIA,
            Self::Jason => JASON,
        }
    }
}

#[derive(Clone, Copy)]
struct Sale {
    category: usize,
    buyer: usize,
    dollars: i64,
}

fn apply(save: &mut Save, sales: &[Sale], who: Character) -> Result<usize, String> {
    if sales.is_empty() {
        return Ok(0);
    }
    let stats = Table::read(save)?;
    let mut totals: BTreeMap<Key, i64> = BTreeMap::new();
    let mut checklist = Vec::with_capacity(sales.len());
    for sale in sales {
        let category = CATEGORIES
            .get(sale.category)
            .ok_or("Unknown fencing category.")?;
        let fence = category
            .buyers
            .get(sale.buyer)
            .ok_or("This contact does not buy the selected goods.")?
            .0;
        if sale.dollars <= 0 {
            return Err("Enter a positive sale amount in whole dollars.".into());
        }
        if checklist
            .iter()
            .any(|&(qual, _)| qual == game_hash(category.stat))
        {
            return Err("Stage one sale per category in each edit.".into());
        }
        let old = Line::read(&stats, category)?;
        let new = old
            .earned
            .checked_add(sale.dollars)
            .ok_or("The category earnings total is full.")?;
        let percent = new.min(category.target) as f32 / category.target as f32 * 100.;
        checklist.push((game_hash(category.stat), percent));
        for owner in [STORY, who.owner(), fence] {
            increment(&mut totals, (EARNED, category.stat, owner), sale.dollars)?;
            increment(&mut totals, (EARNED, SOLD, owner), sale.dollars)?;
        }
        for owner in [STORY, who.owner()] {
            increment(&mut totals, (EARNED, "", owner), sale.dollars)?;
            increment(&mut totals, (EARNED, CREDITED, owner), sale.dollars)?;
        }
        if category.vehicle {
            for owner in [STORY, fence] {
                increment(&mut totals, (FENCED, VEHICLE, owner), 1)?;
            }
        }
    }

    let mut changes = BTreeMap::new();
    for (key @ (base, qualifier, owner), delta) in &mut totals {
        let old = statistic(&stats, *key)?;
        let new = old
            .checked_add(*delta)
            .ok_or("A linked earnings total is full.")?;
        let qual = if qualifier.is_empty() {
            0
        } else {
            game_hash(qualifier)
        };
        stats.queue_owned(
            &mut changes,
            game_hash(base),
            qual,
            game_hash(owner),
            Scalar::Int(new),
        )?;
        *delta = new;
    }
    queue_checklist_changes(&stats, &mut changes, &checklist)?;
    let mut updated = save.clone();
    stats.write_changes(&mut updated, &changes)?;
    let mut trackers = stats.integer_changes(&changes);
    trackers.retain(|&(_, _, owner), _| owner == game_hash(STORY));
    mirror_integer_stats(&mut updated, &trackers)?;
    let verified = Table::read(&updated)?;
    for (key, expected) in totals {
        if statistic(&verified, key)? != expected {
            return Err("The fencing edit failed read-back.".into());
        }
    }
    *save = updated;
    Ok(sales.len())
}

#[derive(Default)]
struct DraftLine {
    selected: bool,
    buyer: usize,
    amount: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Checklist,
    Amount,
}

#[derive(Default)]
pub(crate) struct Panel {
    vehicle_history: Option<(usize, usize)>,
    cache: Option<(u64, Result<[Line; 4], String>)>,
    edits: [DraftLine; 4],
    who: Character,
    mode: Mode,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.vehicle_history = save.section_json(0xdd2f5bec).ok().and_then(|doc| {
                let data = doc.pointer("/$0x24d043f2/$0xdd2f5bec/$0x45a134ec")?;
                let records = |key: &str| {
                    let rows = data.get(key)?.as_array()?;
                    Some(rows.iter().filter(|row| row["$0xd2a6db1e"].as_u64().is_some_and(|v| v != 0)).count())
                };
                Some((records("$0x46223446")?, records("$0xc25cfb09")?))
            });
            let view = Table::read(save).and_then(|stats| {
                Ok([
                    Line::read(&stats, &CATEGORIES[0])?,
                    Line::read(&stats, &CATEGORIES[1])?,
                    Line::read(&stats, &CATEGORIES[2])?,
                    Line::read(&stats, &CATEGORIES[3])?,
                ])
            });
            if let Ok(lines) = &view {
                for (draft, line) in self.edits.iter_mut().zip(lines) {
                    *draft = DraftLine {
                        buyer: line.default_buyer(),
                        ..DraftLine::default()
                    };
                }
            }
            self.cache = Some((save.revision(), view));
        }
        if let Some((sold, stored)) = self.vehicle_history {
            ui.label(format!("Vehicle records · {sold} sold · {stored} in fence slots"))
                .on_hover_text("Nonempty records in the save. Changing totals below leaves this history intact.");
        }
        let lines = match &self.cache.as_ref().unwrap().1 {
            Ok(lines) => lines,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        studio_ui::tabs(
            ui,
            &mut self.mode,
            [
                (Mode::Checklist, "Fill checklist targets"),
                (Mode::Amount, "Enter sale amounts"),
            ],
        );
        ui.label("Credit sales to");
        studio_ui::tabs(
            ui,
            &mut self.who,
            [(Character::Lucia, "Lucia"), (Character::Jason, "Jason")],
        );
        if self.mode == Mode::Checklist && ui.button("Select unfinished fencing targets").clicked()
        {
            for ((draft, line), category) in self.edits.iter_mut().zip(lines).zip(&CATEGORIES) {
                draft.selected = line.earned < category.target;
            }
        }
        let mut sales = Vec::with_capacity(4);
        for (index, ((draft, line), category)) in self
            .edits
            .iter_mut()
            .zip(lines)
            .zip(&CATEGORIES)
            .enumerate()
        {
            ui.push_id(index, |ui| {
                let missing = (category.target - line.earned).max(0);
                let eligible = self.mode == Mode::Amount || missing > 0;
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(
                        eligible,
                        egui::Checkbox::new(&mut draft.selected, category.label),
                    );
                    ui.label(format!(
                        "{} / {}",
                        dollars(line.earned),
                        dollars(category.target)
                    ));
                    if missing == 0 {
                        ui.weak("Checklist target reached");
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!(
                        "Lucia {} · Jason {}",
                        dollars(line.lucia),
                        dollars(line.jason)
                    ));
                    if category.vehicle && line.earned > line.counted_by_contacts {
                        ui.weak(format!(
                            "Outside fence contacts {}",
                            dollars(line.earned - line.counted_by_contacts)
                        ));
                    }
                });
                if eligible && draft.selected {
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("fence")
                            .selected_text(category.buyers[draft.buyer].1)
                            .show_ui(ui, |ui| {
                                for (buyer, fence) in category.buyers.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut draft.buyer,
                                        buyer,
                                        format!("{} · {}", fence.1, dollars(line.buyers[buyer])),
                                    );
                                }
                            });
                        let amount = if self.mode == Mode::Checklist {
                            ui.label(format!("Record {}", dollars(missing)));
                            missing
                        } else {
                            ui.label("Sale amount");
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.amount)
                                    .desired_width(110.)
                                    .hint_text("Whole dollars"),
                            );
                            draft.amount.trim().parse().unwrap_or_default()
                        };
                        sales.push(Sale {
                            category: index,
                            buyer: draft.buyer,
                            dollars: amount,
                        });
                    });
                }
                ui.separator();
            });
        }
        ui.weak("Applies to saved earnings, vehicle sale counts, and checklist progress.");
        if ui
            .add_enabled(
                !sales.is_empty() && sales.iter().all(|sale| sale.dollars > 0),
                egui::Button::new("Record selected sales"),
            )
            .clicked()
        {
            match apply(save, &sales, self.who) {
                Ok(count) => {
                    self.status = format!("Recorded {count} sales in the draft.");
                    return true;
                }
                Err(error) => self.status = error,
            }
        }
        ui.weak(&self.status);
        false
    }
}

fn dollars(value: i64) -> String {
    let digits = value.to_string();
    let mut result = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    result.push('$');
    for (i, digit) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_fencing_targets_as_whole_dollars() {
        assert_eq!(dollars(0), "$0");
        assert_eq!(dollars(105_160), "$105,160");
        assert_eq!(dollars(i64::MAX), "$9,223,372,036,854,775,807");
    }


}
