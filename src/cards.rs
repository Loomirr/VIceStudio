//! Story collectible cards and their linked pocket items. See CREDITS.md.
use crate::{
    armory,
    collectibles::{SECTION, saved_pickup_time},
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

const ROOT: &str = "/$0x7a47cb05/$0xe4fcc5fa/$0xa474d047";
const KEYS: &str = "$0x2c99b768";
const TIME: &str = "$0xa7cc5745";
const FLAGS: &str = "$0xcab27d5f";
const FOUND: &str = "$0x69e24cfe";
const TURNED_IN: &str = "$0x9607f9af";
const INVENTORY: u32 = 0xd3f59a5e;
const OWNERS: [&str; 2] = ["Lucia", "Jason"];

const TEAMS: [(&str, &str); 18] = [
    ("amhero", "Right Wing: America’s Hero"),
    ("bywrestling", "Backyard Wrestling"),
    ("clubfutbol", "Vice City Club de Fútbol"),
    ("corkers", "Los Santos Corkers"),
    ("delights", "Delights Dancers"),
    ("eduni", "Ed Comics Universe"),
    ("flamingos", "Vice City Flamingos"),
    ("hooker", "America’s Next Top Hooker"),
    ("joh", "Jack of Hearts Dancers"),
    ("manatees", "Vice City Manatees"),
    ("n1n", "Nine1Nine Dancers"),
    ("narcos", "Vice City Narcos"),
    ("panic", "Los Santos Panic"),
    ("penetrators", "Liberty City Penetrators"),
    ("pounders", "Los Santos Pounders"),
    ("ratface", "The Legends of Ratface"),
    ("swingers", "Liberty City Swingers"),
    ("wrath", "Liberty City Wrath"),
];

struct Card {
    key: u32,
    item: u32,
    team: usize,
    player: &'static str,
    name: &'static str,
}

static CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
    include_str!("../assets/collectible-cards.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let parts: Vec<_> = line.split('\t').collect();
            let [key, item, team, player, name] = parts.as_slice() else {
                panic!("Invalid card catalogue row");
            };
            Card {
                key: u32::from_str_radix(key, 16).expect("card key"),
                item: u32::from_str_radix(item, 16).expect("card item"),
                team: TEAMS
                    .iter()
                    .position(|(id, _)| id == team)
                    .expect("card team"),
                player,
                name,
            }
        })
        .collect()
});

static CARD_ITEMS: LazyLock<BTreeSet<u32>> =
    LazyLock::new(|| CARDS.iter().map(|card| card.item).collect());

#[derive(Clone, Copy, Eq, PartialEq)]
struct State {
    at: usize,
    time: u64,
    flags: u8,
    found: u32,
    turned_in: u32,
}

impl State {
    fn untouched(self) -> bool {
        (self.time, self.flags, self.found, self.turned_in) == (0, 0, 0, 0)
    }
    fn discovered(self) -> bool {
        matches!(self.flags, 5 | 7) && self.found > 0
    }
    fn can_restore(self) -> bool {
        self.flags == 5 && self.found > 0 && self.turned_in == 0
    }
}

fn read(save: &Save) -> Result<Vec<State>, String> {
    let doc = save.section_json(SECTION)?;
    let root = doc
        .pointer(ROOT)
        .ok_or("The card discovery table is missing.")?;
    let column = |key, kind| {
        root.get(key)
            .filter(|value| value["$content"] == kind)
            .and_then(|value| value["$data"].as_array())
            .ok_or("The card table has an unsupported column.")
    };
    let keys = column(KEYS, "int_array")?;
    let times = column(TIME, "int64_array")?;
    let flags = column(FLAGS, "char_array")?;
    let found = column(FOUND, "int_array")?;
    let turned = column(TURNED_IN, "int_array")?;
    if [times.len(), flags.len(), found.len(), turned.len()]
        .into_iter()
        .any(|n| n != keys.len())
    {
        return Err("The card table columns have different lengths.".into());
    }
    let mut positions = BTreeMap::new();
    for (at, value) in keys.iter().enumerate() {
        let key = value
            .as_i64()
            .filter(|v| (i32::MIN as i64..=u32::MAX as i64).contains(v))
            .ok_or("Invalid collectible key.")? as u32;
        positions
            .entry(key)
            .and_modify(|pos| *pos = None)
            .or_insert(Some(at));
    }
    let count = |value: &Value| {
        value
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or("Invalid saved card count.")
    };
    CARDS
        .iter()
        .map(|card| {
            let at = positions.get(&card.key).copied().flatten().ok_or_else(|| {
                format!("Card {:08X} has a missing or duplicate record.", card.key)
            })?;
            Ok(State {
                at,
                time: times[at].as_u64().ok_or("Invalid card timestamp.")?,
                flags: flags[at]
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or("Invalid card state.")?,
                found: count(&found[at])?,
                turned_in: count(&turned[at])?,
            })
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Action {
    Track,
    Collect(usize),
    Restore(usize),
}

#[derive(Default)]
struct Outcome {
    tracked: usize,
    items: usize,
    changed: bool,
}

fn apply(save: &mut Save, selected: &BTreeSet<usize>, action: Action) -> Result<Outcome, String> {
    let mut states = read(save)?;
    let mut edited = save.clone();
    let mut outcome = Outcome::default();
    if !matches!(action, Action::Restore(_)) {
        let mut edits = Vec::new();
        let time = saved_pickup_time(save);
        for &i in selected {
            let state = states
                .get_mut(i)
                .ok_or("Choose a known collectible card.")?;
            if state.discovered() {
                continue;
            }
            if !state.untouched() {
                return Err(format!(
                    "The save has an unrecognized state for {}.",
                    CARDS[i].name
                ));
            }
            let time = time.ok_or("The save has no usable collectible timestamp.")?;
            let at = state.at;
            for (field, value) in [(TIME, time), (FLAGS, 5), (FOUND, 1)] {
                edits.push((format!("{ROOT}/{field}/$data/{at}"), json!(value)));
            }
            *state = State {
                at,
                time,
                flags: 5,
                found: 1,
                turned_in: 0,
            };
            outcome.tracked += 1;
        }
        if !edits.is_empty() {
            let stats = Table::read(save)?;
            let mut changes = BTreeMap::new();
            for qual in ["collectibles", "collectiblecards"].map(game_hash) {
                let Some(Scalar::Int(before)) = stats.story_value("numcollected", qual)? else {
                    return Err("A collectible card counter is missing.".into());
                };
                let after = before
                    .checked_add(outcome.tracked as i64)
                    .ok_or("The card counter is full.")?;
                stats.queue_story(&mut changes, "numcollected", qual, Scalar::Int(after))?;
            }
            let complete = [(game_hash("soldsportscards"), 100.0)];
            queue_checklist_changes(
                &stats,
                &mut changes,
                if states.iter().all(|state| state.discovered()) {
                    &complete
                } else {
                    &[]
                },
            )?;
            stats.write_changes(&mut edited, &changes)?;
            edited.patch_sections(BTreeMap::from([(SECTION, edits)]))?;
        }
    }
    if let Action::Collect(owner) | Action::Restore(owner) = action {
        let restore_all = matches!(action, Action::Restore(_));
        let requested: Vec<_> = states
            .iter()
            .enumerate()
            .filter(|(i, state)| state.can_restore() && (restore_all || selected.contains(i)))
            .map(|(i, _)| CARDS[i].item)
            .collect();
        outcome.items = armory::give_unique_pocket_items(&mut edited, owner, &requested)?;
    }
    outcome.changed = save.revision() != edited.revision();
    if outcome.changed {
        if read(&edited)? != states {
            return Err("The card collection failed read-back.".into());
        }
        *save = edited;
    }
    Ok(outcome)
}

fn leave_for_pickup(
    states: &[State],
    held: &BTreeSet<u32>,
    team: Option<usize>,
) -> (BTreeSet<usize>, Vec<usize>) {
    let mut pick = BTreeSet::new();
    let mut leave = Vec::new();
    for t in (0..TEAMS.len()).filter(|&index| team.is_none_or(|team| team == index)) {
        let mut players: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, card) in CARDS.iter().enumerate().filter(|(_, card)| card.team == t) {
            players.entry(card.player).or_default().push(i);
        }
        let Some(untouched) = players
            .values()
            .filter(|cards| {
                cards
                    .iter()
                    .all(|&i| states[i].untouched() && !held.contains(&CARDS[i].item))
            })
            .min_by_key(|cards| (cards.len(), cards[0]))
        else {
            continue;
        };
        for i in players
            .values()
            .flatten()
            .copied()
            .filter(|i| !untouched.contains(i))
        {
            if states[i].untouched() || (states[i].can_restore() && !held.contains(&CARDS[i].item))
            {
                pick.insert(i);
            }
        }
        leave.extend(untouched);
    }
    (pick, leave)
}

struct Snapshot {
    cards: Vec<State>,
    held: BTreeSet<u32>,
}

impl Snapshot {
    fn read(save: &Save) -> Result<Self, String> {
        Ok(Self {
            cards: read(save)?,
            held: armory::held_items(&save.section_json(INVENTORY)?, &CARD_ITEMS)?,
        })
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    team: Option<usize>,
    owner: usize,
    search: String,
    only_missing: bool,
    selected: BTreeSet<usize>,
    left: Vec<usize>,
    cached: Option<(u64, Result<Snapshot, String>)>,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cached.as_ref().map(|(rev, _)| *rev) != Some(save.revision()) {
            self.cached = Some((save.revision(), Snapshot::read(save)));
            self.selected.clear();
            self.left.clear();
        }
        let snapshot = match &self.cached.as_ref().unwrap().1 {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        let pending_item =
            |i: usize| snapshot.cards[i].can_restore() && !snapshot.held.contains(&CARDS[i].item);
        let missing = (0..CARDS.len()).filter(|&i| pending_item(i)).count();
        let mut counts = [0; TEAMS.len()];
        let mut totals = [0; TEAMS.len()];
        for (card, state) in CARDS.iter().zip(&snapshot.cards) {
            totals[card.team] += 1;
            counts[card.team] += usize::from(state.discovered());
        }
        ui.label(format!(
            "{} of {} cards found · {} missing from pockets",
            counts.iter().sum::<usize>(),
            CARDS.len(),
            missing
        ));
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("card-set")
                .selected_text(self.team.map_or("All card sets", |i| TEAMS[i].1))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.team, None, "All card sets");
                    for (i, (_, label)) in TEAMS.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.team,
                            Some(i),
                            format!("{label} · {} / {}", counts[i], totals[i]),
                        );
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.search).hint_text("Find a card name or ID…"),
            );
            ui.checkbox(&mut self.only_missing, "Missing pocket items");
        });
        let needle = self.search.trim().to_lowercase();
        let visible: Vec<_> = CARDS
            .iter()
            .enumerate()
            .filter(|(i, card)| {
                self.team.is_none_or(|t| card.team == t)
                    && (!self.only_missing || pending_item(*i))
                    && (needle.is_empty()
                        || card.name.to_lowercase().contains(&needle)
                        || format!("{:08x}", card.key).contains(&needle))
            })
            .collect();
        let selectable = |i: usize| snapshot.cards[i].untouched() || pending_item(i);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select shown cards").clicked() {
                self.selected.extend(visible.iter().map(|(i, _)| *i).filter(|&i| selectable(i)));
                self.left.clear();
            }
            if ui.button("Leave a pickup per set").clicked() {
                (self.selected, self.left) = leave_for_pickup(&snapshot.cards, &snapshot.held, self.team);
                self.status = if self.left.is_empty() { "No untouched player is available to reserve in those sets.".into() }
                    else { format!("{} variants left on the map. Use Collect selected cards to prepare their sets.", self.left.len()) };
            }
            if ui.button("Clear card selection").clicked() { self.selected.clear(); self.left.clear(); }
            let shown = visible.iter().filter(|(i, _)| self.selected.contains(i)).count();
            let hidden = self.selected.len() - shown;
            if hidden == 0 {
                ui.label(format!("{shown} selected"));
            } else {
                ui.label(format!("{} selected · {hidden} outside the filter", self.selected.len()));
            }
        });
        if !self.left.is_empty() {
            ui.collapsing("Cards left for pickup", |ui| {
                let list = egui::ScrollArea::vertical()
                    .id_salt("reserved-cards-list")
                    .max_height(142.);
                crate::studio_ui::vice_scroll(ui, list, |ui| {
                    for &i in &self.left {
                        ui.label(format!("{} · {}", CARDS[i].name, TEAMS[CARDS[i].team].1));
                    }
                });
            });
        }
        let list = egui::ScrollArea::vertical()
            .id_salt("collectible-card-list")
            .max_height(228.);
        crate::studio_ui::vice_scroll(ui, list, |ui| {
            let mut previous_team = self.team;
            let mut visible = visible;
            visible.sort_by_key(|(_, card)| (card.team, card.name));
            for (i, card) in visible {
                if previous_team != Some(card.team) {
                    ui.strong(TEAMS[card.team].1);
                    previous_team = Some(card.team);
                }
                let mut selected = self.selected.contains(&i);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(selectable(i), egui::Checkbox::new(&mut selected, card.name))
                        .changed()
                    {
                        if selected {
                            self.selected.insert(i);
                            self.left.retain(|&n| n != i);
                        } else {
                            self.selected.remove(&i);
                        }
                    }
                    let state = snapshot.cards[i];
                    let label = if self.left.contains(&i) {
                        "Left for pickup"
                    } else if state.turned_in > 0 && snapshot.held.contains(&card.item) {
                        "Previously turned in · held"
                    } else if state.turned_in > 0 {
                        "Turned in"
                    } else if snapshot.held.contains(&card.item) {
                        "In inventory"
                    } else if pending_item(i) {
                        "Found · missing item"
                    } else if state.untouched() {
                        "Undiscovered"
                    } else {
                        "Other saved state"
                    };
                    ui.weak(label);
                    ui.weak(format!("{:08X}", card.key));
                });
            }
        });
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            for (index, name) in OWNERS.iter().enumerate() {
                ui.selectable_value(&mut self.owner, index, *name);
            }
            if ui
                .add_enabled(
                    !self.selected.is_empty(),
                    crate::studio_ui::primary("Collect selected cards"),
                )
                .clicked()
            {
                action = Some(Action::Collect(self.owner));
            }
            if ui
                .add_enabled(
                    !self.selected.is_empty(),
                    egui::Button::new("Record discoveries only"),
                )
                .clicked()
            {
                action = Some(Action::Track);
            }
            if ui
                .add_enabled(
                    missing > 0,
                    egui::Button::new("Restore missing pocket cards"),
                )
                .clicked()
            {
                action = Some(Action::Restore(self.owner));
            }
        });
        if let Some(action) = action {
            match apply(save, &self.selected, action) {
                Ok(result) if result.changed => {
                    self.status = format!(
                        "{} cards discovered · {} cards added to pockets",
                        result.tracked, result.items
                    );
                    return true;
                }
                Ok(_) => {
                    self.status = "The selected cards already have the requested state.".into()
                }
                Err(error) => self.status = error,
            }
        }
        ui.weak(&self.status);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_ids_and_item_ids_are_unique_across_eighteen_sets() {
        let mut counts = [0; TEAMS.len()];
        let mut players = BTreeSet::new();
        for card in CARDS.iter() {
            counts[card.team] += 1;
            players.insert((card.team, card.player));
        }
        assert_eq!(
            counts,
            [
                36, 12, 30, 24, 18, 36, 24, 24, 36, 24, 36, 24, 24, 24, 24, 36, 24, 24
            ]
        );
        assert_eq!(players.len(), 222);
        assert_eq!(
            CARDS
                .iter()
                .map(|card| card.key)
                .collect::<BTreeSet<_>>()
                .len(),
            480
        );
        assert_eq!(CARD_ITEMS.len(), 480);
    }

    fn compare(slug: &str, actual: &Save, expected: &Save) {
        for (id, raw) in expected.section_bodies() {
            if [0x0635cbd9, SECTION, INVENTORY].contains(&id) {
                assert!(
                    actual.section_json(id).unwrap() == expected.section_json(id).unwrap(),
                    "{slug} mismatched section 0x{id:08x}"
                );
            } else {
                assert!(
                    actual.section_bytes(id) == Some(raw),
                    "{slug} changed section 0x{id:08x}"
                );
            }
        }
    }
}
