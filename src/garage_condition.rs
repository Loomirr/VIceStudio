//! What a saved car went through: damage, dirt, glass and theft. A repaired car is
//! written in the exact form the game uses for an undamaged one.
use super::*;
use std::collections::BTreeMap;

const TRACKED: u32 = 0x39f9d084;
const TRACKED_CARS: &str = "/$0x24d043f2/$0x39f9d084/$0x45a134ec/$0x0e889caa";
const TRACKED_SERIAL: &str = "$0xfc9de891";
const TRACKED_COST: &str = "$0x19c179a3";
const COST: &str = "$0xa0481ea1";
const SHOP: &str = "$0x3ac987de";
const BITS: &str = "$0x28ce0fff";
const ACTIVE: i64 = 2048;
const IMPOUNDED: i64 = 1024;
const STOLEN: u32 = 0x18a68431;

/// Parts whose names the game's own scripts or handling data use.
const PARTS: &[(&str, &str)] = &[
    ("engine", "Engine"), ("bodyshell", "Body"), ("bonnet", "Hood"), ("boot", "Trunk"),
    ("windscreen", "Windshield"), ("exhaust", "Exhaust"), ("fueltank", "Fuel tank"),
    ("bumperf", "Front bumper"), ("bumperr", "Rear bumper"), ("bumper_f", "Front bumper"), ("bumper_r", "Rear bumper"),
    ("doordsidef", "Driver door"), ("doorpsidef", "Passenger door"), ("doorpsider", "Rear passenger door"),
    ("winglf", "Left fender"), ("wingrf", "Right fender"), ("windowlf", "Left window"), ("windowrf", "Right window"),
    ("headlight_l", "Left headlight"), ("headlight_r", "Right headlight"),
    ("headlightcasinglf", "Left headlight"), ("headlightcasingrf", "Right headlight"),
    ("taillight_l", "Left taillight"), ("taillight_r", "Right taillight"), ("brakelight_l", "Left brake light"),
    ("mirrorl", "Left mirror"), ("mirrorr", "Right mirror"), ("mirror_r", "Right mirror"),
    ("platef", "Front plate"), ("plater", "Rear plate"), ("plate_f", "Front plate"), ("plate_r", "Rear plate"),
    ("platelight", "Plate light"), ("indicator_lf", "Left indicator"), ("indicator_lr", "Left indicator"),
];

fn part_name(id: u32) -> Option<&'static str> {
    static NAMES: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    NAMES
        .get_or_init(|| PARTS.iter().map(|(n, label)| (game_hash(n), *label)).collect())
        .get(&id)
        .copied()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Condition {
    /// Part and damage taken, worst first.
    pub damaged: Vec<(u32, f32)>,
    pub missing: Vec<u32>,
    pub glass: usize,
    pub marks: usize,
    pub dented: bool,
    /// 0 is clean, 1 is filthy.
    pub dirt: f32,
    pub stolen: bool,
}

impl Condition {
    /// None for a stored car: the game keeps no condition for those.
    pub(super) fn read(raw: &[u8]) -> Option<Self> {
        let blocks = blocks(raw)?;
        let get = |tag: u32| blocks.iter().find(|b| b.0 == tag).map(|b| b.2);
        if blocks.len() != 8 {
            return None;
        }
        let float = |b: &[u8], at| word(b, at).map(f32::from_bits);
        let dents = get(2)?;
        let (missing, marks, owned, dirt, damage, glass) = (get(3)?, get(4)?, get(5)?, get(6)?, get(8)?, get(9)?);
        let n = word(missing, 0)? as usize;
        let d = word(damage, 0)? as usize;
        let (m, g) = (word(marks, 0)? as usize, word(glass, 0)? as usize);
        // Fixed row sizes: anything else is a layout VIce doesn't know.
        if missing.len() != 4 + 4 * n || damage.len() != 4 + 8 * d || marks.len() != 4 + 77 * m || glass.len() != 4 + 34 * g || dirt.len() != 12 {
            return None;
        }
        let mut damaged: Vec<_> = (0..d)
            .map(|i| Some((word(damage, 4 + 8 * i)?, float(damage, 8 + 8 * i)?)))
            .collect::<Option<_>>()?;
        damaged.sort_by(|a, b| b.1.total_cmp(&a.1));
        Some(Self {
            damaged,
            missing: (0..n).map(|i| word(missing, 4 + 4 * i)).collect::<Option<_>>()?,
            glass: g,
            marks: m,
            dented: word(dents, 4)? != 0,
            dirt: float(dirt, 8)?,
            stolen: stolen(owned)?,
        })
    }

    pub(super) fn spotless(&self) -> bool {
        self.damaged.is_empty() && self.missing.is_empty() && self.glass == 0 && self.marks == 0 && !self.dented && self.dirt == 0.
    }
}

/// The ownership block lists why the car changed hands; "Stolen" is one reason.
fn stolen(b: &[u8]) -> Option<bool> {
    let flags = word(b, 4)? as usize;
    let mut at = 8 + 4 * flags;
    let records = word(b, at)?;
    at += 4;
    let mut found = false;
    for _ in 0..records {
        at += 28;
        let reasons = word(b, at)? as usize;
        found |= (0..reasons).any(|i| word(b, at + 4 + 4 * i) == Some(STOLEN));
        at += 4 + 4 * reasons;
        at += 4 + 4 * word(b, at)? as usize;
    }
    (at == b.len()).then_some(found)
}

/// Tag, flags and payload of every block after the parts list, in order.
fn blocks(raw: &[u8]) -> Option<Vec<(u32, u32, &[u8])>> {
    let mut at = 42 + 4 * word(raw, 38)? as usize;
    let mut found = Vec::new();
    loop {
        let (tag, len, flags) = (word(raw, at)?, word(raw, at + 4)? as usize, word(raw, at + 8)?);
        at += 12;
        if tag == u32::MAX {
            return (at == raw.len()).then_some(found);
        }
        found.push((tag, flags, raw.get(at..at + len)?));
        at += len;
    }
}

/// The same record without damage and dirt. Parts, plate, ownership and the end
/// marker (whose middle value is leftover memory) stay as they are.
fn repaired(raw: &[u8]) -> Option<Vec<u8>> {
    Condition::read(raw)?;
    let head = 42 + 4 * word(raw, 38)? as usize;
    let mut out = raw[..head].to_vec();
    for (tag, flags, body) in blocks(raw)? {
        let body = match tag {
            2 => [&body[..4], &[0; 12]].concat(),
            3 | 4 | 8 | 9 => vec![0; 4],
            6 => [&body[..8], &[0; 4]].concat(),
            _ => body.to_vec(),
        };
        for n in [tag, body.len() as u32, flags] {
            out.extend(n.to_le_bytes());
        }
        out.extend(body);
    }
    out.extend(&raw[raw.len() - 12..]);
    let len = (out.len() as u32).to_le_bytes();
    out[..4].copy_from_slice(&len);
    Some(out)
}

/// The repair bill, stored with the car and again for the active personal car.
#[derive(Clone, Debug, PartialEq)]
struct Bill {
    path: String,
    cost: i64,
    mirror: Option<(String, i64)>,
}

/// None when the car is impounded: that field then holds a parking space instead.
fn bill(save: &Save, guid: u64) -> Result<Option<Bill>, String> {
    let doc = save.section_json(INV)?;
    let lists = doc.pointer(INVENTORIES).and_then(Value::as_array).ok_or(LAYOUT)?;
    for (n, inventory) in lists.iter().enumerate() {
        let cars = &inventory[LISTS[1]];
        let Ok(ids) = array(cars, GUID) else { continue };
        let Some(at) = ids.iter().position(|v| v.as_i64().map(|v| v as u64).or(v.as_u64()) == Some(guid)) else {
            continue;
        };
        let value = |key: &str| array(cars, key).ok().and_then(|c| c.get(at)?.as_i64()).ok_or(LAYOUT);
        let bits = value(BITS)?;
        if value(SHOP)? != 0 || bits & IMPOUNDED != 0 {
            return Ok(None);
        }
        let suffix = if cars[COST].is_array() { "" } else { "/$data" };
        let mut mirror = None;
        if bits & ACTIVE != 0 {
            let serial = value(VEHICLE_SERIAL)? as u32;
            let tracked = save.section_json(TRACKED)?;
            let rows = tracked.pointer(TRACKED_CARS).and_then(Value::as_array).ok_or(LAYOUT)?;
            let mut rows = rows.iter().enumerate().filter(|(_, r)| r[TRACKED_SERIAL].as_i64().map(|v| v as u32) == Some(serial));
            let (row, car) = rows.next().ok_or("This car's tracking record is missing.")?;
            if rows.next().is_some() {
                return Err("This car has two tracking records.".into());
            }
            mirror = Some((format!("{TRACKED_CARS}/{row}/{TRACKED_COST}"), car[TRACKED_COST].as_i64().ok_or(LAYOUT)?));
        }
        return Ok(Some(Bill { path: format!("{INVENTORIES}/{n}/{}/{COST}{suffix}/{at}", LISTS[1]), cost: value(COST)?, mirror }));
    }
    Err("This car has no inventory entry.".into())
}

/// Repair and wash one car, and clear its bill in both places.
pub(super) fn repair(save: &mut Save, record: &Record, guid: u64) -> Result<bool, String> {
    let bill = bill(save, guid)?.ok_or("An impounded car can't be repaired here.")?;
    let mut fixed = record.clone();
    if let Some(raw) = repaired(&record.raw) {
        fixed.raw = raw;
        let at = 42 + 4 * fixed.word_count;
        let mut cursor = at;
        while word(&fixed.raw, cursor) != Some(7) {
            cursor += 12 + word(&fixed.raw, cursor + 4).ok_or(LAYOUT)? as usize;
        }
        fixed.plate_at = cursor + 12;
        if fixed.plate() != record.plate() || fixed.words() != record.words() {
            return Err("The repair would change more than the car's condition.".into());
        }
    }
    let mut costs = BTreeMap::new();
    if bill.cost != 0 {
        costs.insert(INV, vec![(bill.path.clone(), json!(0))]);
    }
    if let Some((path, cost)) = &bill.mirror
        && *cost != 0
    {
        costs.insert(TRACKED, vec![(path.clone(), json!(0))]);
    }
    if fixed.raw == record.raw && costs.is_empty() {
        return Ok(false);
    }
    let mut staged = save.clone();
    if fixed.raw != record.raw {
        fixed.write(&mut staged)?;
    }
    staged.patch_sections(costs)?;
    let after = self::bill(&staged, guid)?.ok_or(LAYOUT)?;
    let doc = staged.section_json(VEH)?;
    let written = array(doc.pointer(&format!("{RECORDS}/{}", record.index)).ok_or(LAYOUT)?, RAW)?;
    if after.cost != 0
        || after.mirror.is_some_and(|(_, c)| c != 0)
        || !written.iter().map(|v| v.as_u64()).eq(fixed.raw.iter().map(|b| Some(u64::from(*b))))
        || save.section_bodies().any(|(key, bytes)| ![VEH, INV, TRACKED].contains(&key) && staged.section_bytes(key) != Some(bytes))
    {
        return Err("The repair failed its check. Nothing was changed.".into());
    }
    *save = staged;
    Ok(true)
}

type Cached = (u64, u64, Option<Condition>, Result<Option<Bill>, String>);

#[derive(Default)]
pub(super) struct Panel {
    cache: Option<Cached>,
    message: String,
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, record: &Record, guid: u64) -> bool {
        use crate::studio_ui::{self as skin, ICE, MUTED, PINK, WHITE};
        if self.cache.as_ref().is_none_or(|c| (c.0, c.1) != (save.revision(), guid)) {
            if self.cache.as_ref().is_some_and(|c| c.1 != guid) {
                self.message.clear();
            }
            self.cache = Some((save.revision(), guid, Condition::read(&record.raw), bill(save, guid)));
        }
        let (_, _, condition, bill) = self.cache.as_ref().unwrap();
        let owed = bill.as_ref().ok().and_then(|b| b.as_ref()).map_or(0, |b| b.cost.max(0));
        let mut wear = false;
        if let Some(c) = condition {
            wear = !c.spotless();
            // How full each ring is only compares cars; the numbers are the saved values.
            ui.columns(4, |cols| {
                for (ui, (label, value, full, unit)) in cols.iter_mut().zip([
                    ("Damaged parts", c.damaged.len() as f32, 40., ""),
                    ("Missing parts", c.missing.len() as f32, 15., ""),
                    ("Broken glass", c.glass as f32, 10., ""),
                    ("Dirt", (c.dirt * 100.).clamp(0., 100.), 100., "%"),
                ]) {
                    let (r, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 104.), egui::Sense::hover());
                    let shown = skin::counted(ui.ctx(), ui.id().with(("condition", guid, label)), f64::from(value)) as f32;
                    let at = r.center_top() + egui::vec2(0., 40.);
                    skin::dial(ui.painter(), at, 31., 7., (shown / full).clamp(0., 1.));
                    ui.painter().text(at, egui::Align2::CENTER_CENTER, format!("{:.0}{unit}", shown), skin::display(19.), if shown < 0.5 { MUTED } else { WHITE });
                    ui.painter().text(r.center_bottom() - egui::vec2(0., 6.), egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(13.), MUTED);
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, true, format!("{label} {value:.0}{unit}")));
                }
            });
            let mut names: Vec<_> = c.missing.iter().map(|id| part_name(*id).map(|n| format!("{n} missing"))).collect();
            names.extend(c.damaged.iter().map(|(id, _)| part_name(*id).map(str::to_owned)));
            let other = names.iter().filter(|n| n.is_none()).count();
            let mut known: Vec<_> = names.into_iter().flatten().collect();
            let mut seen = HashSet::new();
            known.retain(|n| seen.insert(n.clone()));
            if !known.is_empty() || other > 0 {
                let mut text = known.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
                let more = known.len().saturating_sub(8) + other;
                if more > 0 {
                    text.push_str(&if text.is_empty() { format!("{more} parts") } else { format!(" and {more} more") });
                }
                ui.label(egui::RichText::new(text).color(MUTED));
            }
            if c.stolen {
                ui.colored_label(PINK, "Stolen car");
            }
        } else {
            ui.label(egui::RichText::new("No damage or dirt is saved for this car.").color(MUTED));
        }
        let mut changed = false;
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| match bill {
            // Nothing saved and nothing owed: no button to offer.
            Ok(Some(_)) if condition.is_none() && owed == 0 => {}
            Ok(Some(_)) => {
                let label = if condition.is_some() { "Repair and wash" } else { "Clear repair bill" };
                if ui.add_enabled(wear || owed > 0, skin::primary(label)).clicked() {
                    match repair(save, record, guid) {
                        Ok(done) => {
                            changed = done;
                            self.message = "Good as new. Worn-paint styles are separate parts and stay fitted.".into();
                        }
                        Err(e) => self.message = e,
                    }
                }
                if owed > 0 {
                    ui.label(format!("Repair bill ${owed}"));
                } else if !wear {
                    ui.colored_label(ICE, "Nothing to repair");
                }
            }
            Ok(None) => {
                ui.colored_label(PINK, "Impounded. Pick it up in the game first.");
            }
            Err(e) => {
                ui.label(egui::RichText::new(e).color(MUTED));
            }
        });
        if !self.message.is_empty() {
            ui.label(egui::RichText::new(&self.message).color(MUTED));
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A made-up record that touches every block, and its repaired form.
    const WORN: &str = "b3010000000000000a000000010000000100aaaa0200bbbb0000010000000c00000000000000020000001111111122222222020000002e0000000000000010000000020000000000803f0000004000004040000080bf0000003f0000803e03000000000003000500000000000300000008000000010000000100000004030201040000005100000001000000010000000500000006000000000000000000803e0000003f0000403f0000803f0000a03f0000c03f0000e03f0000004000001040000020400000304000004040000050400000604011ffffffff000000000500000040000000010000000000003f0100000007000000010000000000803f0000004000004040e8030000090000000000000000000000010000000a000000020000000b0000000c000000060000000c000000000000001f1e1d003dc77e940000403f070000000800000000000000544553543030303008000000140000000000000002000000200000000000c842210000000000804009000000260000000000000001000000ffff7f7fffff7f7fffff7f7fffff7f7f220064010000000000000200000000000000ffffffffaa55aa5500000000";
    const FIXED: &str = "12010000000000000a000000010000000100aaaa0200bbbb0000010000000c000000000000000200000011111111222222220200000010000000000000001000000000000000000000000000000003000000040000000100000000000000040000000400000001000000000000000500000040000000010000000000003f0100000007000000010000000000803f0000004000004040e8030000090000000000000000000000010000000a000000020000000b0000000c000000060000000c000000000000001f1e1d003dc77e940000000007000000080000000000000054455354303030300800000004000000000000000000000009000000040000000000000000000000ffffffffaa55aa5500000000";
    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn repair_writes_the_games_own_undamaged_form() {
        let (worn, fixed) = (bytes(WORN), bytes(FIXED));
        assert_eq!((crc32(&worn), crc32(&fixed)), (0x75c2ca2d, 0x2ef158da));
        let c = Condition::read(&worn).unwrap();
        assert_eq!((c.damaged.len(), c.missing.len(), c.glass, c.marks, c.dented, c.dirt, c.stolen), (2, 1, 1, 1, true, 0.75, false));
        assert_eq!(c.damaged[0], (0x20, 100.));
        assert_eq!(repaired(&worn).unwrap(), fixed);
        assert!(Condition::read(&fixed).unwrap().spotless());
        assert_eq!(repaired(&fixed).unwrap(), fixed, "repairing twice changes nothing");
        // Cut or padded blocks are never interpreted.
        assert!(Condition::read(&worn[..worn.len() - 1]).is_none());
        let mut odd = worn.clone();
        odd[0x5a] ^= 1;
        assert!(Condition::read(&odd).is_none() || repaired(&odd).is_some());
    }

    #[test]
    fn stored_cars_have_no_condition_and_keep_their_record() {
        let save = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
        for car in garage(&save).unwrap().1 {
            assert!(car.record.plate_only_layout());
            assert!(Condition::read(&car.record.raw).is_none() && repaired(&car.record.raw).is_none());
        }
    }

    #[test]
    #[ignore = "local story slots"]
    fn story_slot_cars_repair_cleanly() {
        let (mut live, mut fixed, mut impounded) = (0, 0, 0);
        for (name, save) in crate::character::physique_story_slots() {
            let doc = save.section_json(VEH).unwrap();
            let inv = save.section_json(INV).unwrap();
            for (index, row) in doc.pointer(RECORDS).unwrap().as_array().unwrap().iter().enumerate() {
                let raw: Vec<u8> = array(row, RAW).unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
                assert_eq!(id(&row[CRC]), Some(crc32(&raw)));
                let model = word(&raw, 20).unwrap();
                let Some(name_of) = models().values().find(|m| m.0 == model).map(|m| m.1) else { continue };
                let Some(car) = Record::parse(index, row, model, name_of) else { continue };
                let Some(condition) = Condition::read(&raw) else { continue };
                live += 1;
                let key = id(&row[REC_ID]).unwrap();
                let found = inv.pointer(INVENTORIES).unwrap().as_array().unwrap().iter().find_map(|i| {
                    let cars = &i[LISTS[1]];
                    let at = array(cars, KEY).ok()?.iter().position(|k| id(k) == Some(key))?;
                    array(cars, GUID).ok()?[at].as_i64().map(|g| g as u64)
                });
                let Some(guid) = found else { continue };
                let mut edit = save.clone();
                match bill(&save, guid).unwrap() {
                    None => {
                        impounded += 1;
                        assert!(repair(&mut edit, &car, guid).is_err());
                        assert_eq!(edit.bytes(), save.bytes(), "{name}");
                    }
                    Some(b) => {
                        assert!(b.mirror.is_none_or(|(_, c)| c == b.cost), "{name}: both bills agree");
                        let changed = repair(&mut edit, &car, guid).unwrap();
                        assert_eq!(changed, !condition.spotless() || b.cost != 0);
                        let again = Save::load(&edit.bytes()).unwrap();
                        let new = again.section_json(VEH).unwrap();
                        let new = &new.pointer(RECORDS).unwrap()[index];
                        let car = Record::parse(index, new, model, name_of).unwrap();
                        assert!(Condition::read(&car.raw).unwrap().spotless());
                        fixed += usize::from(changed);
                    }
                }
            }
        }
        println!("verified {live} live cars, {fixed} repaired, {impounded} impounded");
        assert!(fixed > 0 && impounded > 0);
    }

    #[test]
    #[ignore = "local story slots"]
    fn story_slot_live_cars_and_the_garage_list() {
        let only = std::env::var("VICE_REHEARSE").unwrap_or_default();
        for (name, save) in crate::character::physique_story_slots().into_iter().filter(|(n, _)| n.contains(&only)) {
            let (inv, cars) = garage(&save).unwrap();
            let listed: HashSet<u32> = cars.iter().map(|c| c.key).collect();
            let doc = save.section_json(VEH).unwrap();
            for row in doc.pointer(RECORDS).unwrap().as_array().unwrap() {
                let raw: Vec<u8> = array(row, RAW).unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
                let Some(c) = Condition::read(&raw) else { continue };
                let key = id(&row[REC_ID]).unwrap();
                let owned = inv.rows.values().find(|r| r.list == 1 && inv.car_keys[r.pos] == key);
                let mut path = vec![];
                let mut at = owned.map(|r| (r.guid, r.slot, r.item));
                while let Some((guid, slot, _)) = at {
                    let known = ["slotid_vehicle_0", "slotid_vehicle_1", "slotid_vehicle_2", "slotid_garage", "slotid_garage_container_ambient", "slotid_garage_container", "slotid_property", "slotid_active_vehicle", "slotid_personal_vehicle"];
                    path.push(known.iter().find(|n| game_hash(n) == slot).map_or(format!("{slot:08x}"), |n| n.to_string()));
                    let parent = inv.rows[&guid].parent;
                    at = inv.rows.get(&parent).filter(|_| path.len() < 8).map(|p| (p.guid, p.slot, p.item));
                }
                let model = word(&raw, 20).unwrap();
                let title = models().values().find(|m| m.0 == model).map_or("?", |m| m.1);
                println!("{name} {title} listed {} spotless {} damaged {} missing {} glass {} dirt {:.2} stolen {} bill {:?} path {path:?}", listed.contains(&key), c.spotless(), c.damaged.len(), c.missing.len(), c.glass, c.dirt, c.stolen,
                    owned.map(|r| bill(&save, r.guid).map(|b| b.map(|b| b.cost))));
            }
        }
    }
}
