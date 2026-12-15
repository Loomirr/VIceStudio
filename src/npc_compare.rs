//! Compare the selected draft with a user-selected re-export, locally.
//! Never import a row, an inventory GUID or a file from the comparison.
use super::*;
use crate::package::{Package, SlotInfo};
use crate::studio_ui::{AMBER, ICE};
use crate::wardrobe::{APPEARANCE, GARMENT, Owner, PLAYERS, game_word, hash};
use chrono::{Local, TimeZone};

#[derive(Debug, Default, PartialEq, Eq)]
struct Record {
    visibility: clothing::Visibility,
    script_groups: Vec<u32>,
    category_items: Vec<u32>,
    rows: Vec<(u32, bool, u32)>,
    active: Vec<u32>,
    saved: Vec<(usize, u32)>,
    render: Vec<(usize, [u8; 32])>,
    assets: Vec<AssetRefs>,
}

// Keep references paired with the wearing state so a reassignment is
// visible even if the overall set of texture IDs stays the same.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AssetRefs {
    state: Option<u32>,
    fields: [Option<u64>; 4],
}
impl Record {
    fn track_assets(&mut self, row: &serde_json::Value) {
        for state in row["$0xebacf18c"].as_array().into_iter().flatten() {
            let asset = &state["$0xe7cb9e1b"];
            let fields = ["$0xead733fc", "$0xd689b17f", "$0x41acf8eb", "$0x9d1000d8"].map(|key| {
                let v = asset[key]["$data"].as_str()?.strip_prefix("0x")?;
                if v.len() != 16 {
                    return None;
                }
                u64::from_str_radix(v, 16).ok()
            });
            self.assets.push(AssetRefs {
                state: hash(&state["$0x3eaddcd7"]["$data"]).ok(),
                fields,
            });
        }
    }
    fn summary(&self) -> String {
        let mut s = Vec::new();
        if !self.rows.is_empty() {
            s.push(if self.rows.iter().any(|r| r.1) {
                "Equipped flag".to_owned()
            } else {
                "Stored".to_owned()
            });
            if self.rows.len() > 1 {
                s.push(format!("{} entries", self.rows.len()));
            }
        }
        if !self.script_groups.is_empty() {
            s.push("Script outfit".into());
        }
        if !self.category_items.is_empty() {s.push("Category reference".into());}
        if !self.active.is_empty() {
            s.push("Worn".into());
        }
        if !self.saved.is_empty() {
            s.push(format!(
                "Outfit {}",
                self.saved
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !self.render.is_empty() {
            s.push(format!(
                "Render row {}",
                self.render
                    .iter()
                    .map(|(i, _)| i.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        match self.visibility {
            clothing::Visibility::State(n) => s.push(format!("Unlock value {n}")),
            clothing::Visibility::Unclear => s.push("Unclear unlock entry".into()),
            _ => {}
        }
        if s.is_empty() {
            "Absent".into()
        } else {
            s.join(" · ")
        }
    }
}

type Snapshot = BTreeMap<u32, Record>;

fn snapshot(save: &Save, v: &Wardrobe) -> Result<Snapshot, String> {
    use sha2::{Digest, Sha256};
    let mut map = Snapshot::new();
    let is_npc = |id| {
        npc_clothing::details(v.owner, id).is_some()
            || (npc_clothing::shared().contains_key(&id) && npc_clothing::player_item(v.owner, id))
    };
    if save.section_bytes(wardrobe::pools::SECTION).is_some() {
        let doc = save.section_json(wardrobe::pools::SECTION)?;
        for (group,id) in wardrobe::pools::category_items(&doc,v.owner)? {
            if id!=0 && is_npc(id) {map.entry(id).or_default().category_items.push(group);}
        }
        for (group, id) in wardrobe::pools::references(&doc, v.owner)? {
            if id != 0 && is_npc(id) {
                map.entry(id).or_default().script_groups.push(group);
            }
        }
    }
    let inv = save.section_json(wardrobe::INVENTORY)?;
    let states = inv
        .pointer(&format!(
            "{}/{}/$0x9098d12e/$0x9dac6294/$data",
            wardrobe::INV_PLAYERS,
            v.inventory_index
        ))
        .and_then(|a| a.as_array());
    if states.map_or(0, Vec::len) != v.rows.len() {
        return Err("Incomplete wardrobe states.".into());
    }
    for (r, k) in v.rows.iter().zip(states.into_iter().flatten()) {
        if is_npc(r.garment) {
            map.entry(r.garment).or_default().rows.push((
                r.slot,
                r.equipped,
                game_word(k).ok_or("Unrecognized wardrobe state.")?,
            ));
        }
    }
    if let Some((_, look)) = &v.active_record {
        for p in &look.pieces {
            if is_npc(p.garment) {
                map.entry(p.garment).or_default().active.push(p.state);
            }
        }
    }
    for slot in &v.slots {
        for p in &slot.record.pieces {
            if is_npc(p.garment) {
                map.entry(p.garment)
                    .or_default()
                    .saved
                    .push((slot.number, p.state));
            }
        }
    }
    let doc = save.section_json(APPEARANCE)?;
    let cache = doc
        .pointer(PLAYERS)
        .and_then(|arr| arr[v.player_index]["$0xcabbe057"].as_array())
        .ok_or("Unsupported appearance data.")?;
    // Compare the actual serialized rows. JSON object normalization hides
    // repeated game fields and misses changes to their values.
    let raw = crate::save::raw_at(
        save.section_bytes(APPEARANCE)
            .ok_or("Missing appearance.")?,
        &format!("{PLAYERS}/{}/$0xcabbe057", v.player_index),
    )?;
    let rows: Vec<&serde_json::value::RawValue> =
        serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if rows.len() != cache.len() {
        return Err("Unexpected render row count.".into());
    }
    for (index, (r, token)) in cache.iter().zip(rows).enumerate() {
        let id = hash(&r[GARMENT]["$data"])?;
        if is_npc(id) {
            let item = map.entry(id).or_default();
            item.track_assets(r);
            item.render
                .push((index, Sha256::digest(token.get().as_bytes()).into()));
        }
    }
    for record in map.values_mut() {
        record.rows.sort_unstable();
        record.saved.sort_unstable();
        record.active.sort_unstable();
        record.render.sort_unstable();
        record.assets.sort_unstable();
    }
    Ok(map)
}

struct Change {
    id: u32,
    name: String,
    before: Record,
    after: Record,
}
impl Change {
    fn diff(&self) -> String {
        let a = &self.before;
        let b = &self.after;
        let mut detail = vec![];
        if a.visibility != b.visibility {
            detail.push("Unlock entry changed");
        }
        if a.rows != b.rows {
            detail.push(if a.rows.is_empty() {
                "Inventory added"
            } else if b.rows.is_empty() {
                "Inventory removed"
            } else {
                "Inventory details changed"
            });
        }
        if a.script_groups != b.script_groups {
            detail.push("Script outfit references changed");
        }
        if a.category_items!=b.category_items {detail.push("Category references changed");}
        if a.active != b.active {
            detail.push("Current outfit changed");
        }
        if a.saved != b.saved {
            detail.push("Saved outfits changed");
        }
        if a.assets != b.assets && !a.render.is_empty() && !b.render.is_empty() {
            if !a
                .assets
                .iter()
                .map(|r| r.state)
                .eq(b.assets.iter().map(|r| r.state))
            {
                detail.push("Render states changed");
            } else {
                let previous = detail.len();
                for (i, label) in [
                    "Color texture changed",
                    "Surface texture changed",
                    "Model reference changed",
                    "Material changed",
                ]
                .into_iter()
                .enumerate()
                {
                    let values = |r: &Record| {
                        let mut ids = r
                            .assets
                            .iter()
                            .map(|x| (x.state, x.fields[i]))
                            .collect::<Vec<_>>();
                        ids.sort_unstable();
                        ids
                    };
                    if values(a) != values(b) {
                        detail.push(label);
                    }
                }
                if detail.len() == previous {
                    detail.push("Render references regrouped");
                }
            }
        } else if a.render != b.render {
            detail.push(if a.render.is_empty() {
                "Render data added"
            } else if b.render.is_empty() {
                "Render data removed"
            } else if a
                .render
                .iter()
                .map(|(_, h)| h)
                .eq(b.render.iter().map(|(_, h)| h))
            {
                "Render position changed"
            } else {
                "Render bytes changed"
            });
        }
        if detail.is_empty() {
            "Unchanged".into()
        } else {
            detail.join(" · ")
        }
    }
}
struct Report {
    rows: Vec<Change>,
    identical: bool,
    slot: SlotInfo,
}
fn compare(before: &Save, v: &Wardrobe, package: &Package, index: usize) -> Result<Report, String> {
    let slot = package
        .slots
        .get(index)
        .ok_or("Select a valid slot.")?
        .clone();
    let after = Save::load(&package.read_slot(index)?)?;
    let second = Wardrobe::read(&after, v.owner)?;
    let old_unlocks = clothing::VisibilityIndex::read(before)?;
    let new_unlocks = clothing::VisibilityIndex::read(&after)?;
    let mut a = snapshot(before, v)?;
    let mut b = snapshot(&after, &second)?;
    let mut rows = a
        .keys()
        .chain(b.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|id| Change {
            id,
            name: garment_name(id, v.owner),
            before: Record {
                visibility: old_unlocks.get(id),
                ..a.remove(&id).unwrap_or_default()
            },
            after: Record {
                visibility: new_unlocks.get(id),
                ..b.remove(&id).unwrap_or_default()
            },
        })
        .collect::<Vec<_>>();
    rows.sort_by_cached_key(|r| {
        (
            !matches!(r.id, KODAK_PENDANT | 0xc3eec7e4 | 0x4928ba55 | 0x5cab126b),
            r.id != KODAK_PENDANT,
            r.before == r.after,
            r.name.to_lowercase(),
        )
    });
    Ok(Report {
        rows,
        identical: before.bytes() == after.bytes(),
        slot,
    })
}

fn label(slot: &SlotInfo) -> String {
    let time = slot
        .timestamp
        .and_then(|t| Local.timestamp_opt(t, 0).single())
        .map(|t| t.format("%b %d, %Y %H:%M").to_string())
        .unwrap_or_else(|| "Time unknown".into());
    format!(
        "{} · {} · {time}",
        crate::privacy::slot(&slot.name),
        slot.mission.as_deref().unwrap_or("Story save")
    )
}

#[derive(Default)]
pub(super) struct Panel {
    context: Option<(u64, Owner)>,
    package: Option<Package>,
    result: Option<Result<Report, String>>,
    only_changes: bool,
    query: String,
    pager: Pager,
}
impl Panel {
    pub(super) fn active(&self) -> bool {
        self.result.is_some() || self.package.is_some()
    }
    pub(super) fn launch(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &Save) {
        let key = Some((save.revision(), view.owner));
        if self.context != key {
            *self = Self {
                context: key,
                ..Default::default()
            };
        }
        if self.package.is_none() && self.result.is_none() {
            if ui
                .button("Compare a re-export…")
                .on_hover_text("Read another save locally. No edits or uploads.")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose the readable save made after loading")
                    .pick_file()
            {
                match Package::open(&path) {
                    Ok(p) => self.package = Some(p),
                    Err(e) => self.result = Some(Err(e)),
                }
            }
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, view: &Wardrobe, save: &Save) -> bool {
        if self.package.is_none() && self.result.is_none() {
            return false;
        }
        if ui.button("← Close comparison").clicked() {
            *self = Self::default();
            return false;
        }
        ui.label("Open draft → comparison save   ·   Read only");
        if let Some(p) = &self.package {
            ui.strong("Choose the slot saved after loading");
            let mut choice = None;
            for (i, s) in p.slots.iter().enumerate() {
                if ui.button(format!("{}   {}", i + 1, label(s))).clicked() {
                    choice = Some(i);
                }
            }
            if let Some(i) = choice {
                self.result = Some(compare(save, view, p, i));
                self.package = None;
                ui.ctx().request_repaint();
            }
            return true;
        }
        let report = match &self.result {
            Some(Ok(r)) => r,
            Some(Err(e)) => {
                ui.colored_label(AMBER, crate::privacy::message(e));
                return true;
            }
            None => return false,
        };
        ui.strong(label(&report.slot));
        if report.identical {
            ui.colored_label(
                AMBER,
                "Identical slot bytes. This cannot establish an in-game reload.",
            );
        }
        ui.label("Counts cover tracked NPC items only. A retained row does not prove the wardrobe lists it.");
        let stored = report
            .rows
            .iter()
            .filter(|r| !r.before.rows.is_empty())
            .count();
        let kept = report
            .rows
            .iter()
            .filter(|r| !r.before.rows.is_empty() && !r.after.rows.is_empty())
            .count();
        ui.colored_label(
            ICE,
            format!("{kept} of {stored} inventory IDs in both saves"),
        );
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.only_changes, "Changes only");
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Name or item ID")
                    .desired_width(184.),
            );
        });
        let filter = self.query.trim().to_lowercase();
        let results: Vec<_> = report
            .rows
            .iter()
            .filter(|r| {
                (!self.only_changes || r.before != r.after)
                    && (r.name.to_lowercase().contains(&filter)
                        || format!("{:08x}", r.id).contains(filter.trim_start_matches("0x")))
            })
            .collect();
        if results.is_empty() {
            ui.label("No matching NPC items.");
        }
        for index in self.pager.range(
            ui,
            results.len(),
            4,
            ("npc-return", self.only_changes, &filter),
        ) {
            let r = results[index];
            crate::studio_ui::surface(9).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(&r.name).on_hover_text(format!("{:08X}", r.id));
                if r.before == r.after {
                    ui.label(format!("Both · {}", r.before.summary()));
                } else {
                    ui.colored_label(AMBER, r.diff());
                    ui.label(format!("Draft · {}", r.before.summary()));
                    ui.colored_label(ICE, format!("Comparison · {}", r.after.summary()));
                }
            });
            ui.add_space(4.);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_names_the_changed_asset_without_guessing_from_positions() {
        let mut row: serde_json::Value =
            serde_json::from_str(include_str!("../assets/cast-pendant.json")).unwrap();
        let mut change = Change {
            id: KODAK_PENDANT,
            name: String::new(),
            before: Record::default(),
            after: Record::default(),
        };
        change.before.track_assets(&row);
        change.after.track_assets(&row);
        change.before.render.push((12, [0; 32]));
        change.after.render.push((17, [0; 32]));
        assert_eq!(change.diff(), "Render position changed");
        for (key, label) in [
            ("$0xead733fc", "Color texture changed"),
            ("$0xd689b17f", "Surface texture changed"),
            ("$0x41acf8eb", "Model reference changed"),
            ("$0x9d1000d8", "Material changed"),
        ] {
            let old = row.clone();
            row["$0xebacf18c"][0]["$0xe7cb9e1b"][key]["$data"] =
                serde_json::json!("0x0000000000000001");
            change.after.assets.clear();
            change.after.track_assets(&row);
            change.after.render[0] = (12, [1; 32]);
            assert_eq!(change.diff(), label);
            row = old;
        }
    }

    #[test]
    fn clothing_state_change_is_visible_without_row_loss() {
        let mut change = Change {
            id: KODAK_PENDANT,
            name: String::new(),
            before: Record::default(),
            after: Record::default(),
        };
        change.before.rows.push((1, true, 1));
        change.after.rows.push((1, true, 2));
        assert_eq!(change.diff(), "Inventory details changed");
        change.after.rows.clear();
        assert_eq!(change.diff(), "Inventory removed");
        change.before.rows.clear();
        change.before.visibility = clothing::Visibility::State(0);
        change.after.visibility = clothing::Visibility::State(15);
        assert_eq!(change.diff(), "Unlock entry changed");
        assert_eq!(change.after.summary(), "Unlock value 15");
    }
    #[test]
    #[ignore = "local decrypted exports, comparison only"]
    fn npc_return_comparison_on_two_exports() {
        let open = |key: &str| {
            Package::open(&std::path::PathBuf::from(std::env::var_os(key).unwrap())).unwrap()
        };
        let test = open("VICE_COMPARE_TRIAL");
        let baseline = open("VICE_PENDANT_SOURCE");
        let save = Save::load(&test.read_slot(0).unwrap()).unwrap();
        let original = save.bytes().to_vec();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        let same = compare(&save, &view, &test, 0).unwrap();
        assert!(same.identical && same.rows.iter().all(|r| r.before == r.after));
        let report = compare(&save, &view, &baseline, 0).unwrap();
        assert!(!report.identical);
        let changed = report
            .rows
            .iter()
            .filter(|r| r.before != r.after)
            .map(|r| r.id)
            .collect::<BTreeSet<_>>();
        assert_eq!(changed, BTreeSet::from([KODAK_PENDANT, 0xc3eec7e4]));
        let chain = report.rows.iter().find(|r| r.id == KODAK_PENDANT).unwrap();
        assert_eq!(
            chain.before.summary(),
            "Equipped flag · Worn · Render row 17"
        );
        assert_eq!(chain.after.summary(), "Stored");
        assert!(compare(&save, &view, &baseline, usize::MAX).is_err());
        assert_eq!(save.bytes(), original);
    }
}
