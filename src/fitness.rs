//! Gym documents and meditation progress. See CREDITS.md for the save-format research.
use crate::{
    armory,
    completion::mirror_integer_stats,
    completion_progress::queue_checklist_changes,
    save::{Save, game_hash},
    stats::{Scalar, Table},
    studio_ui,
};
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};

const INVENTORY: u32 = 0xd3f59a5e;
const MEMBERSHIPS: &str = "gymmembershipowned";
const GYM_USED: &str = "gymused";
const SPOT_FLAG: u32 = 0xa74bee3d;
const UNIQUE: &str = "uniquemeditations";
const MEDITATIONS: &str = "totalmeditations";
const STORY: &str = "story000";
const PARTNER: &str = "withpartner";
const CHECKLIST: i64 = 15;
const INTRO: u32 = 0x8335543e;

struct Gym {
    id: &'static str,
    used: &'static str,
    name: &'static str,
    district: &'static str,
    observed: bool,
}

impl Gym {
    fn document(&self) -> u32 {
        game_hash(&format!("document_membership_gym_{}", self.id))
    }
}

const GYMS: [Gym; 8] = [
    Gym {
        id: "ajax",
        used: "ajax",
        name: "Ajax Gym",
        district: "Catalan Bay",
        observed: true,
    },
    Gym {
        id: "bayside",
        used: "dynamix",
        name: "Dynamix Fitness",
        district: "Bayside",
        observed: true,
    },
    Gym {
        id: "aichi",
        used: "aichi",
        name: "Aichi",
        district: "Washington Beach",
        observed: false,
    },
    Gym {
        id: "majestic_hotel",
        used: "grandmajestic",
        name: "Grand Majestic Gym",
        district: "Tequesta",
        observed: false,
    },
    Gym {
        id: "ocean_beach",
        used: "venus",
        name: "Venus Fitness",
        district: "Ocean Beach",
        observed: false,
    },
    Gym {
        id: "vice7",
        used: "viceseven",
        name: "Vice Seven Gym",
        district: "Tequesta",
        observed: false,
    },
    Gym {
        id: "zenith",
        used: "zenith",
        name: "Zenith",
        district: "Downtown",
        observed: false,
    },
    Gym {
        id: "zenith_y_hotel",
        used: "yhotel",
        name: "Zenith at the Y Hotel",
        district: "Washington Beach",
        observed: true,
    },
];

const LOCATIONS: [(&str, &[u32]); 10] = [
    ("Learn to meditate together", &[INTRO]),
    ("Smooth Sand", &[0xa0cfdd13, 0x2eeb9ddd]),
    ("Swamp", &[0xba2d8fce, 0xea10142f]),
    ("Worn Stone", &[0x4e7cb866, 0x67c08f86]),
    ("Red Rocks", &[0xaaacf0cd, 0xa3088621]),
    ("Water Wheel", &[0xc37fa272, 0xb448a8a1]),
    ("Jutting Cliff", &[0x7c6a1448, 0x555feac5]),
    ("Waterfall", &[0x8c9bb4ab, 0xc7a54f5a]),
    ("Seaside", &[0xe7db6b29, 0x9132e266]),
    ("Ascent Mountain", &[0x64a7f37a]),
];

pub(crate) fn is_linked_stat(base: u32, qual: u32) -> bool {
    base == SPOT_FLAG
        || (qual == 0
            && [MEMBERSHIPS, UNIQUE, MEDITATIONS]
                .map(game_hash)
                .contains(&base))
        || (base == game_hash("totalprogressmade") && qual == game_hash(UNIQUE))
}

fn number(stats: &Table, base: &str, owner: &str) -> Result<i64, String> {
    match stats.owned_value(game_hash(base), 0, game_hash(owner))? {
        Some(Scalar::Int(value)) if value >= 0 => Ok(value),
        _ => Err(format!("Missing or invalid count for {base}.")),
    }
}

fn used(stats: &Table, gym: &str) -> Result<bool, String> {
    match stats.story_value(GYM_USED, game_hash(gym))? {
        Some(Scalar::Flag(value)) => Ok(value),
        None => Ok(false),
        _ => Err("The saved gym visit flag has an unexpected type.".into()),
    }
}

struct GymProgress {
    owned: BTreeSet<u32>,
    visits: [bool; 8],
    sands: bool,
    reported: i64,
}

impl GymProgress {
    fn read(save: &Save, stats: &Table) -> Result<Self, String> {
        let ids = GYMS.iter().map(Gym::document).collect();
        let owned = armory::held_items(&save.section_json(INVENTORY)?, &ids)?;
        let mut visits = [false; 8];
        for (gym, visited) in GYMS.iter().zip(&mut visits) {
            *visited = used(stats, gym.used)?;
        }
        Ok(Self {
            owned,
            visits,
            sands: used(stats, "musclesands")?,
            reported: number(stats, MEMBERSHIPS, STORY)?,
        })
    }
}

fn grant_gyms(save: &mut Save, selected: &BTreeSet<usize>) -> Result<usize, String> {
    let stats = Table::read(save)?;
    let old = GymProgress::read(save, &stats)?;
    let requested: Vec<_> = selected
        .iter()
        .map(|&i| {
            GYMS.get(i)
                .map(Gym::document)
                .ok_or("Unknown gym membership.")
        })
        .collect::<Result<_, _>>()?;
    if requested.iter().all(|id| old.owned.contains(id)) {
        return Ok(0);
    }
    if old.reported != old.owned.len() as i64 {
        return Err("The membership total disagrees with the saved membership documents.".into());
    }
    let mut next = save.clone();
    let added = armory::give_shared_documents(&mut next, &requested)?;
    let total = old.reported + added as i64;
    let mut changes = BTreeMap::new();
    stats.queue_story(&mut changes, MEMBERSHIPS, 0, Scalar::Int(total))?;
    stats.write_changes(&mut next, &changes)?;
    let new = GymProgress::read(&next, &Table::read(&next)?)?;
    let mut expected = old.owned;
    expected.extend(requested);
    if new.owned != expected
        || new.reported != total
        || new.visits != old.visits
        || new.sands != old.sands
    {
        return Err("The gym membership edit failed read-back.".into());
    }
    *save = next;
    Ok(added)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Solo {
    #[default]
    Lucia,
    Jason,
}

impl Solo {
    fn owner(self) -> &'static str {
        match self {
            Self::Lucia => "charlucia",
            Self::Jason => "charjason",
        }
    }
}

struct Meditation {
    entries: BTreeMap<u32, bool>,
    unique: i64,
    total: i64,
    lucia: i64,
    jason: i64,
    partner: i64,
}

impl Meditation {
    fn read(stats: &Table) -> Result<Self, String> {
        let entries = LOCATIONS
            .iter()
            .flat_map(|(_, ids)| ids.iter().copied())
            .map(
                |id| match stats.owned_value(SPOT_FLAG, id, game_hash(STORY))? {
                    Some(Scalar::Flag(done)) => Ok((id, done)),
                    _ => Err(format!("Missing or invalid meditation record {id:08X}.")),
                },
            )
            .collect::<Result<_, _>>()?;
        Ok(Self {
            entries,
            unique: number(stats, UNIQUE, STORY)?,
            total: number(stats, MEDITATIONS, STORY)?,
            lucia: number(stats, MEDITATIONS, Solo::Lucia.owner())?,
            jason: number(stats, MEDITATIONS, Solo::Jason.owner())?,
            partner: number(stats, MEDITATIONS, PARTNER)?,
        })
    }

    fn solo(&self, who: Solo) -> i64 {
        match who {
            Solo::Lucia => self.lucia,
            Solo::Jason => self.jason,
        }
    }
}

fn complete_meditations(
    save: &mut Save,
    selected: &BTreeSet<u32>,
    who: Solo,
) -> Result<usize, String> {
    let stats = Table::read(save)?;
    let mut meditation = Meditation::read(&stats)?;
    if meditation.entries.values().filter(|&&v| v).count() as i64 != meditation.unique {
        return Err("The meditation total disagrees with the saved completion flags.".into());
    }
    let story = game_hash(STORY);
    let mut changes = BTreeMap::new();
    let mut solo_added = 0_i64;
    let mut partner_added = 0_i64;
    for &id in selected {
        let done = meditation
            .entries
            .get_mut(&id)
            .ok_or("Unknown meditation entry.")?;
        if *done {
            continue;
        }
        stats.queue_owned(&mut changes, SPOT_FLAG, id, story, Scalar::Flag(true))?;
        *done = true;
        if id == INTRO {
            partner_added += 1;
        } else {
            solo_added += 1;
        }
    }
    let added = solo_added + partner_added;
    if added == 0 {
        return Ok(0);
    }
    let unique = meditation.unique + added;
    stats.queue_story(&mut changes, UNIQUE, 0, Scalar::Int(unique))?;
    for (owner, old, extra) in [
        (STORY, meditation.total, added),
        (who.owner(), meditation.solo(who), solo_added),
        (PARTNER, meditation.partner, partner_added),
    ] {
        if extra > 0 {
            let count = old
                .checked_add(extra)
                .ok_or("The meditation count is full.")?;
            stats.queue_owned(
                &mut changes,
                game_hash(MEDITATIONS),
                0,
                game_hash(owner),
                Scalar::Int(count),
            )?;
        }
    }
    let percentage = unique.min(CHECKLIST) as f32 / CHECKLIST as f32 * 100.;
    queue_checklist_changes(&stats, &mut changes, &[(game_hash(UNIQUE), percentage)])?;
    let mut next = save.clone();
    stats.write_changes(&mut next, &changes)?;
    let mut trackers = stats.integer_changes(&changes);
    trackers.retain(|&(_, _, owner), _| owner == story);
    mirror_integer_stats(&mut next, &trackers)?;
    let new = Meditation::read(&Table::read(&next)?)?;
    let other = if who == Solo::Lucia {
        Solo::Jason
    } else {
        Solo::Lucia
    };
    if new.entries != meditation.entries
        || new.unique != unique
        || new.total != meditation.total + added
        || new.solo(who) != meditation.solo(who) + solo_added
        || new.solo(other) != meditation.solo(other)
        || new.partner != meditation.partner + partner_added
    {
        return Err("The meditation edit failed read-back.".into());
    }
    *save = next;
    Ok(added as usize)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Gyms,
    Meditation,
}

struct Snapshot {
    gyms: Result<GymProgress, String>,
    meditation: Result<Meditation, String>,
}

#[derive(Default)]
pub(crate) struct Panel {
    tab: Tab,
    cache: Option<(u64, Result<Snapshot, String>)>,
    gyms: BTreeSet<usize>,
    meditations: BTreeSet<u32>,
    credit: Solo,
    status: String,
}

impl Panel {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.cache.as_ref().map(|(revision, _)| *revision) != Some(save.revision()) {
            self.cache = Some((
                save.revision(),
                Table::read(save).map(|stats| Snapshot {
                    gyms: GymProgress::read(save, &stats),
                    meditation: Meditation::read(&stats),
                }),
            ));
            self.gyms.clear();
            self.meditations.clear();
        }
        let view = match &self.cache.as_ref().unwrap().1 {
            Ok(view) => view,
            Err(error) => {
                ui.weak(error);
                return false;
            }
        };
        studio_ui::tabs(
            ui,
            &mut self.tab,
            [(Tab::Gyms, "Memberships"), (Tab::Meditation, "Meditation")],
        );
        let applied = match self.tab {
            Tab::Gyms => match &view.gyms {
                Ok(view) => {
                    ui.label(format!(
                        "{} of {} gym memberships",
                        view.reported,
                        GYMS.len()
                    ));
                    let choices = GYMS
                        .iter()
                        .enumerate()
                        .filter(|(_, gym)| !view.owned.contains(&gym.document()));
                    if ui.button("Select missing memberships").clicked() {
                        self.gyms.extend(choices.map(|(i, _)| i));
                    }
                    for (i, gym) in GYMS.iter().enumerate() {
                        let owned = view.owned.contains(&gym.document());
                        let mut selected = self.gyms.contains(&i);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(!owned, egui::Checkbox::new(&mut selected, gym.name))
                                .changed()
                            {
                                if selected {
                                    self.gyms.insert(i);
                                } else {
                                    self.gyms.remove(&i);
                                }
                            }
                            ui.weak(gym.district);
                            if owned {
                                ui.weak("Owned");
                            }
                            if view.visits[i] {
                                ui.weak("Used");
                            }
                            if !gym.observed && !owned {
                                ui.weak("Console check pending");
                            }
                        });
                    }
                    ui.weak(if view.sands {
                        "Muscle Sands · Free gym · Used"
                    } else {
                        "Muscle Sands · Free gym"
                    });
                    if ui
                        .add_enabled(
                            !self.gyms.is_empty(),
                            egui::Button::new("Add selected memberships"),
                        )
                        .clicked()
                    {
                        Some(
                            grant_gyms(save, &self.gyms).map(|count| {
                                format!("Added {count} gym memberships to the draft.")
                            }),
                        )
                    } else {
                        None
                    }
                }
                Err(error) => {
                    ui.weak(error);
                    None
                }
            },
            Tab::Meditation => match &view.meditation {
                Ok(view) => {
                    ui.label(format!(
                        "{} of {} records · {CHECKLIST} for the story checklist",
                        view.unique,
                        view.entries.len()
                    ));
                    ui.weak(format!(
                        "{} total · Lucia {} · Jason {} · Together {}",
                        view.total, view.lucia, view.jason, view.partner
                    ));
                    ui.label("Credit new solo meditations to");
                    studio_ui::tabs(
                        ui,
                        &mut self.credit,
                        [(Solo::Lucia, "Lucia"), (Solo::Jason, "Jason")],
                    );
                    ui.weak("Each checkbox selects a saved entry. The two entries at a shared location are shown by ID.");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Select unfinished entries").clicked() {
                            self.meditations.extend(
                                view.entries
                                    .iter()
                                    .filter(|(_, done)| !**done)
                                    .map(|(&id, _)| id),
                            );
                        }
                        if ui.button("Clear selection").clicked() {
                            self.meditations.clear();
                        }
                    });
                    let list = egui::ScrollArea::vertical()
                        .id_salt("meditation-entries")
                        .max_height(320.);
                    studio_ui::vice_scroll(ui, list, |ui| {
                        for (name, ids) in LOCATIONS {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(name);
                                for id in ids {
                                    let done = view.entries[id];
                                    let mut selected = self.meditations.contains(id);
                                    let label = if done {
                                        format!("{id:08X} · Done")
                                    } else {
                                        format!("{id:08X}")
                                    };
                                    if ui
                                        .add_enabled(
                                            !done,
                                            egui::Checkbox::new(&mut selected, label),
                                        )
                                        .changed()
                                    {
                                        if selected {
                                            self.meditations.insert(*id);
                                        } else {
                                            self.meditations.remove(id);
                                        }
                                    }
                                }
                            });
                        }
                    });
                    if ui
                        .add_enabled(
                            !self.meditations.is_empty(),
                            egui::Button::new("Complete selected meditations"),
                        )
                        .clicked()
                    {
                        Some(
                            complete_meditations(save, &self.meditations, self.credit).map(
                                |count| {
                                    format!("Completed {count} meditation records in the draft.")
                                },
                            ),
                        )
                    } else {
                        None
                    }
                }
                Err(error) => {
                    ui.weak(error);
                    None
                }
            },
        };
        match applied {
            Some(Ok(status)) => {
                self.status = status;
                true
            }
            Some(Err(error)) => {
                self.status = error;
                ui.weak(&self.status);
                false
            }
            None => {
                ui.weak(&self.status);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        package::Package,
        session::{Draft, Source},
    };


    #[test]
    fn fitness_catalogues_have_unique_entries() {
        assert_eq!(
            GYMS.iter()
                .map(Gym::document)
                .collect::<BTreeSet<_>>()
                .len(),
            8
        );
        let entries: Vec<_> = LOCATIONS.iter().flat_map(|(_, ids)| ids.iter()).collect();
        assert_eq!(entries.len(), 18);
        assert_eq!(entries.into_iter().collect::<BTreeSet<_>>().len(), 18);
    }

    fn reopen(draft: &mut Draft, source: &Source, output: &std::path::Path, label: &str) -> Save {
        if label == "private" {
            draft.export(source, output.to_path_buf()).unwrap();
            let package = Package::open(output).unwrap();
            assert_eq!(
                package.return_identity().unwrap(),
                source.package.return_identity().unwrap()
            );
            Save::load(&package.read_slot(0).unwrap()).unwrap()
        } else {
            Save::load(&draft.save.bytes()).unwrap()
        }
    }
}
