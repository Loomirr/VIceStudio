//! Parked vehicle inventory and record layout. Header constants and the CRC-32 of the raw
//! record were checked against parked cars in game-written saves.
//! A performance part is represented in both the vehicle record and the owner's inventory.
use crate::{
    catalog,
    save::{Save, game_hash},
};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};
#[path = "garage_parts.rs"]
mod body;
#[path = "garage_observed_part.rs"]
mod observed;
#[path = "garage_shared_livery.rs"]
mod shared_livery;
#[path = "garage_equipment.rs"]
mod equipment;
#[cfg(feature="ui-capture")]
pub(crate) use equipment::preview_added_film;
#[path = "garage_condition.rs"]
mod condition;
#[path = "garage_mounts.rs"]
mod mounts;
#[path = "garage_power.rs"]
mod power;
#[path = "garage_paint.rs"]
pub(crate) mod paint;
#[path = "garage_part_panel.rs"]
mod part_panel;
#[path = "garage_shop_links.rs"]
mod shop_links;
#[path = "garage_stock.rs"]
mod stock;
#[path = "garage_tracker.rs"]
mod tracker;

const INV: u32 = 0xd3f59a5e;
const VEH: u32 = 0x7e56d644;
const INVENTORIES: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const RECORDS: &str = "/$0x7a47cb05/$0x7e56d644/$0x74b31be3";
const LISTS: [&str; 5] = [
    "$0xfc8f2620",
    "$0x6ebbccb1",
    "$0xc500ddf4",
    "$0x9098d12e",
    "$0x1085013f",
];
const GUID: &str = "$0xb4bfeab1";
const PARENT: &str = "$0xc5730137";
const ITEM: &str = "$0xbe8e255c";
const SLOT: &str = "$0x12ae4287";
const QTY: &str = "$0xe3fead7a";
const FLAG: &str = "$0x63b44f39";
const PARENTS: &str = "$0xd558e4da";
const ITEMS: &str = "$0xabb1e011";
const KEY: &str = "$0xd65b1f97";
const VEHICLE_SERIAL: &str = "$0x851442d9";
const REC_ID: &str = "$0x1b60404d";
const CRC: &str = "$0x5405a4f4";
const RAW: &str = "$0x08ccb621";
const LAYOUT: &str = "This slot has an unsupported garage layout.";
#[cfg(feature="ui-capture")]
pub(crate) fn firebug_sample() -> Save {
    stock::glass_examples(|m,_|m==game_hash("dominator"))
        .find(|(name,_,_)|*name=="Firebug Dominator").unwrap().1
}
#[cfg(any(test,feature="ui-capture"))]
pub(crate) fn restore_sample() -> Vec<u8> {
    let (_,mut save,guid)=stock::glass_examples(|m,_|m==game_hash("dominator"))
        .find(|(name,_,_)|*name=="Firebug Dominator").unwrap();
    let mut car=garage(&save).unwrap().1.into_iter().find(|c|c.guid==guid).unwrap();
    let mut words=car.record.words();
    let (pink,_)=paint::body_layers("medium_pink",false).unwrap();
    let (sky,_)=paint::body_layers("bright_blue",false).unwrap();
    let (finish,_)=paint::body_layers("colorshift",true).unwrap();
    for word in &mut words {
        if let Some(i)=paint::body_site(*word,false) {
            *word=if i%2==0 {pink[i]}else{sky[i]};
        }else if let Some(i)=paint::body_site(*word,true){*word=finish[i];}
    }
    car.record.set_words(&words).unwrap();
    car.record.write(&mut save).unwrap();
    save.bytes()
}
#[cfg(any(test,feature="ui-capture"))]
pub(crate) fn compact_trial_sample() -> Vec<u8> {
    stock::glass_examples(|m,_|m==game_hash("dominator"))
        .find(|(name,_,_)|*name=="Dominator").unwrap().1.bytes()
}
#[cfg(any(test,feature="ui-capture"))]
pub(crate) fn rsx_mix_sample() -> Vec<u8> {
    stock::glass_examples(|model, _| model == game_hash("italirsx")).next().unwrap().1.bytes()
}
#[cfg(any(test,feature="ui-capture"))]
pub(crate) fn profile_sample() -> Vec<u8> {
    stock::glass_examples(|m,_|m==game_hash("penumbra"))
        .find(|(name,_,_)|*name=="Penumbra").unwrap().1.bytes()
}
#[cfg(test)]
pub(crate) use equipment::paid_glass_sample;
#[cfg(any(test,feature="ui-capture"))]
pub(crate) use equipment::tuned_film_sample;
#[cfg(test)]
pub(crate) fn layer_studio_sample() -> Vec<u8> {
    stock::glass_examples(|m,_|m==game_hash("dubsta")).find(|(name,_,_)|*name=="Red Queen Dubsta").unwrap().1.bytes()
}
const UPGRADES: [(&str, &str, u32, u32); 3] = [
    ("Turbo", "induction", 0xd543d54b, 0x03b0dbd7),
    ("Transmission", "transmission", 0xd82793df, 0x20d4dd0a),
    ("Nitrous", "boost", 237209429, 1484464372),
];

fn models() -> &'static HashMap<u32, (u32, &'static str)> {
    static MAP: OnceLock<HashMap<u32, (u32, &str)>> = OnceLock::new();
    MAP.get_or_init(|| {
        let supplemental = include_str!("../assets/garage-model-supplement.txt").lines();
        parked_model_lookup(stock::native_model_names().chain(supplemental))
            .expect("ambiguous parked vehicle model identities")
    })
}

fn parked_model_lookup<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Option<HashMap<u32, (u32, &'a str)>> {
    let mut items = HashMap::new();
    let mut models = HashSet::new();
    for name in names {
        let model = game_hash(name);
        let item = game_hash(&format!("vehiclespec_{name}_base_spec_item"));
        if !models.insert(model) || items.insert(item, (model, name)).is_some() {
            return None;
        }
    }
    Some(items)
}
fn array<'a>(v: &'a Value, k: &str) -> Result<&'a [Value], String> {
    let field = v.get(k).ok_or(LAYOUT)?;
    if let Some(a) = field.as_array().or_else(|| field["$data"].as_array()) {
        return Ok(a.as_slice());
    }
    // Empty typed columns in game saves may omit $data.
    if field["$content"].is_string() && field.get("$data").is_none() {
        return Ok(&[]);
    }
    Err(LAYOUT.into())
}
fn id(v: &Value) -> Option<u32> {
    let n = v.as_i64()?;
    (i32::MIN as i64..=u32::MAX as i64)
        .contains(&n)
        .then_some(n as u32)
}
fn guid(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_i64().map(|n| n as u64))
}
fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}
fn plate_code(s: &str) -> Result<[u8; 8], String> {
    if !s.is_ascii() {
        return Err("Use letters A–Z and digits 0–9.".into());
    }
    let input = s.to_ascii_uppercase();
    let (left, right) = match input.split_once(' ') {
        Some((l, r)) => (l, r.trim_start_matches(' ')),
        None if (4..=6).contains(&input.len()) => input.split_at(input.len() - 3),
        _ => return Err("Enter one to three letters or digits, followed by three more.".into()),
    };
    if !(1..=3).contains(&left.len())
        || right.len() != 3
        || !left
            .bytes()
            .chain(right.bytes())
            .all(|b| b.is_ascii_alphanumeric())
    {
        return Err("Use a plate such as VC1 305 or VI 321.".into());
    }
    let mut bytes = [b' '; 8];
    // In-game plates start at the first position and pad the left group on its right.
    bytes[..left.len()].copy_from_slice(left.as_bytes());
    bytes[5..].copy_from_slice(right.as_bytes());
    Ok(bytes)
}

fn is_fixed_plate_id(id: u32) -> bool {
    static IDS: OnceLock<Vec<u32>> = OnceLock::new();
    IDS.get_or_init(|| {
        include_str!("../assets/garage-fixed-plate-ids.txt")
            .lines()
            .map(|id| u32::from_str_radix(id, 16).expect("fixed plate identifier"))
            .collect()
    })
    .binary_search(&id)
    .is_ok()
}
#[derive(Clone, Debug)]
struct Row {
    guid: u64,
    parent: u64,
    item: u32,
    slot: u32,
    list: usize,
    pos: usize,
}
struct Inventory {
    rows: HashMap<u64, Row>,
    keys: HashMap<u32, usize>,
    used_guids: HashSet<u64>,
    own_hi: u64,
    parent_ids: Vec<u64>,
    car_keys: Vec<u32>,
}
impl Inventory {
    fn parse(save: &Save) -> Result<Self, String> {
        let root = save.section_json(INV)?;
        let invs = root
            .pointer(INVENTORIES)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let inv = invs.first().ok_or(LAYOUT)?;
        if id(&inv["$0x3e226822"]) != Some(0xc0000002) {
            return Err(LAYOUT.into());
        }
        let parent_ids: Vec<_> = array(inv, PARENTS)?
            .iter()
            .map(guid)
            .collect::<Option<Vec<_>>>()
            .ok_or(LAYOUT)?;
        let mut rows = HashMap::new();
        let mut entries = HashSet::new();
        let mut used_parents = HashSet::new();
        for (list, name) in LISTS.iter().enumerate() {
            let cols = inv[*name].as_object().ok_or(LAYOUT)?;
            let guids = array(&inv[*name], GUID)?;
            for k in [GUID, PARENT, ITEM, SLOT, QTY, FLAG] {
                if !cols.contains_key(k) {
                    return Err(LAYOUT.into());
                }
            }
            if list == 0 && cols.len() != 6 {
                return Err(LAYOUT.into());
            }
            for key in cols.keys() {
                if array(&inv[*name], key)?.len() != guids.len() {
                    return Err(LAYOUT.into());
                }
            }
            for (pos, value) in guids.iter().enumerate() {
                let at = |k| Ok::<_, String>(&array(&inv[*name], k)?[pos]);
                let guid = guid(value).ok_or(LAYOUT)?;
                let parent = *parent_ids
                    .get(at(PARENT)?.as_u64().ok_or(LAYOUT)? as usize)
                    .ok_or(LAYOUT)?;
                let row = Row {
                    guid,
                    parent,
                    item: id(at(ITEM)?).ok_or(LAYOUT)?,
                    slot: id(at(SLOT)?).ok_or(LAYOUT)?,
                    list,
                    pos,
                };
                if rows.insert(guid, row).is_some() {
                    return Err(LAYOUT.into());
                }
                entries.insert(((pos as u64) << 4) | ((list + 1) as u64));
                used_parents.insert(parent);
            }
        }
        if used_parents.len() != parent_ids.len()
            || parent_ids.iter().any(|g| !rows.contains_key(g))
        {
            return Err(LAYOUT.into());
        }
        let items = array(inv, ITEMS)?;
        if items.len() != entries.len()
            || !items
                .iter()
                .all(|v| v.as_u64().is_some_and(|n| entries.remove(&n)))
        {
            return Err(LAYOUT.into());
        }
        let mut storages = rows
            .values()
            .filter(|r| r.list == 0 && r.item == game_hash("property_storage"));
        let own_hi = storages.next().ok_or(LAYOUT)?.guid >> 32;
        if storages.next().is_some() {
            return Err(LAYOUT.into());
        }
        let mut used_guids = HashSet::new();
        let mut keys = HashMap::new();
        for inv in invs {
            for name in LISTS {
                if let Some(v) = inv.get(name) {
                    for x in array(v, GUID)? {
                        used_guids.insert(guid(x).ok_or(LAYOUT)?);
                    }
                }
            }
            if let Some(vehicles) = inv.get(LISTS[1]) {
                for x in array(vehicles, KEY)? {
                    *keys.entry(id(x).ok_or(LAYOUT)?).or_insert(0) += 1;
                }
            }
            if inv.get(PARENTS).is_some() {
                for x in array(inv, PARENTS)? {
                    used_guids.insert(guid(x).ok_or(LAYOUT)?);
                }
            }
        }
        let car_keys = array(&inv[LISTS[1]], KEY)?
            .iter()
            .map(id)
            .collect::<Option<Vec<_>>>()
            .ok_or(LAYOUT)?;
        Ok(Self {
            rows,
            keys,
            used_guids,
            own_hi,
            parent_ids,
            car_keys,
        })
    }
    fn free_guid(&self) -> Result<u64, String> {
        let mut lows = self
            .used_guids
            .iter()
            .filter(|g| *g >> 32 == self.own_hi)
            .map(|g| *g as u32)
            .collect::<Vec<_>>();
        lows.sort_unstable();
        let last = lows.last().copied().unwrap_or(0);
        let next = if let Some(n) = last.checked_add(1000) {
            n
        } else {
            let mut prev = -1i64;
            let mut next = None;
            for high in lows
                .iter()
                .map(|x| i64::from(*x))
                .chain(std::iter::once(1i64 << 32))
            {
                if high - prev - 1 >= 2001 {
                    next = Some((prev + 1001) as u32);
                    break;
                }
                prev = high;
            }
            next.ok_or("No free garage item identifier.")?
        };
        Ok((self.own_hi << 32) | u64::from(next))
    }
    fn add_part(&self, save: &mut Save, car: u64, slot: u32, item: u32) -> Result<(), String> {
        if self.rows.len() >= 5328 {
            return Err("The vehicle owner's inventory is full.".into());
        }
        let root = format!("{INVENTORIES}/0");
        let parent = self.parent_ids.iter().position(|&id| id == car);
        let row = self.rows.values().filter(|r| r.list == 0).count();
        let fields = [
            (GUID, json!(self.free_guid()? as i64)),
            (PARENT, json!(parent.unwrap_or(self.parent_ids.len()))),
            (ITEM, json!(item)),
            (SLOT, json!(slot)),
            (QTY, json!(1)),
            (FLAG, json!(false)),
        ];
        let mut additions: Vec<_> = fields
            .into_iter()
            .map(|(key, value)| {
                let tail = if key == FLAG { "" } else { "/$data" };
                (format!("{root}/{}/{key}{tail}", LISTS[0]), value)
            })
            .collect();
        if parent.is_none() {
            additions.push((format!("{root}/{PARENTS}/$data"), json!(car as i64)));
        }
        additions.push((format!("{root}/{ITEMS}/$data"), json!((row << 4) | 1)));
        save.append_columns(INV, &additions)
    }
}
#[derive(Clone, Debug)]
struct Record {
    index: usize,
    raw: Vec<u8>,
    plate_at: usize,
    word_count: usize,
    negative_crc: bool,
}
impl Record {
    fn parse(index: usize, record: &Value, model: u32, name: &str) -> Option<Self> {
        if record.as_object()?.len() != 4
            || record["$0x68c27e33"].as_i64() != Some(1)
            || record[RAW]["$content"] != "char_array"
        {
            return None;
        }
        let raw: Vec<_> = array(record, RAW)
            .ok()?
            .iter()
            .map(|v| u8::try_from(v.as_u64()?).ok())
            .collect::<Option<_>>()?;
        let word_count = word(&raw, 38)? as usize;
        if raw.len() < 74
            || word_count > 65535
            || word(&raw, 0)? as usize != raw.len()
            || word(&raw, 4)? != 0
            || word(&raw, 8)? != 10
            || word(&raw, 12)? != 1
            || word(&raw, 16)? != game_hash(&format!("{name}_base_spec"))
            || word(&raw, 20)? != model
            || word(&raw, 26)? != 1
            || word(&raw, 30)? as usize != 4 * word_count + 4
            || word(&raw, 34)? != 0
            || id(&record[CRC])? != crc32(&raw)
        {
            return None;
        }
        // Preserve the optional condition and customization sections after the
        // parts array. Locate the one plate field without interpreting other TLVs.
        let mut cursor = 42 + 4 * word_count;
        let mut last_tag = 1;
        let mut plate_at = None;
        loop {
            let tag = word(&raw, cursor)?;
            let length = word(&raw, cursor + 4)? as usize;
            let flags = word(&raw, cursor + 8)?;
            if tag == u32::MAX {
                if raw.len() != cursor + 12 || flags != 0 {
                    return None;
                }
                break;
            }
            if !(2..=9).contains(&tag) || tag <= last_tag {
                return None;
            }
            if tag == 7 {
                if length != 8 || flags != 0 {
                    return None;
                }
                plate_at = Some(cursor + 12);
            }
            last_tag = tag;
            cursor = cursor.checked_add(12 + length)?;
        }
        Some(Self {
            index,
            raw,
            plate_at: plate_at?,
            word_count,
            negative_crc: record[CRC].as_i64()? < 0,
        })
    }
    fn plate(&self) -> String {
        String::from_utf8_lossy(&self.raw[self.plate_at..self.plate_at + 8])
            .trim_matches([' ', '\0'])
            .to_owned()
    }
    fn plate_only_layout(&self) -> bool {
        self.raw.len() == 42 + 4 * self.word_count + 32
    }
    fn has_word(&self, part: u32) -> bool {
        (0..self.word_count).any(|i| word(&self.raw, 42 + 4 * i) == Some(part))
    }
    fn words(&self) -> Vec<u32> {
        self.raw[42..42 + self.word_count * 4]
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect()
    }
    fn install(&mut self, value: u32) -> Result<(), String> {
        let mut words = self.words();
        words.push(value);
        self.set_words(&words)
    }
    fn set_words(&mut self, words: &[u32]) -> Result<(), String> {
        if words.len() > 65535 {
            return Err("The parts list is full.".into());
        }
        let cut = 42 + 4 * self.word_count;
        let plate_offset = self.plate_at - cut;
        self.raw
            .splice(42..cut, words.iter().flat_map(|w| w.to_le_bytes()));
        self.word_count = words.len();
        let len = self.raw.len() as u32;
        for (at, n) in [
            (0, len),
            (30, 4 * self.word_count as u32 + 4),
            (38, self.word_count as u32),
        ] {
            self.raw[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        self.plate_at = 42 + 4 * self.word_count + plate_offset;
        Ok(())
    }
    fn write(&self, save: &mut Save) -> Result<(), String> {
        let base = format!("{RECORDS}/{}", self.index);
        let check = crc32(&self.raw);
        let crc = if self.negative_crc {
            i64::from(check as i32)
        } else {
            i64::from(check)
        };
        save.patch_section(
            VEH,
            &[
                (&format!("{base}/{RAW}/$data"), json!(self.raw)),
                (&format!("{base}/{CRC}"), json!(crc)),
            ],
        )
    }
}

fn verify_record_edit(
    source: &Save,
    staged: &Save,
    car: &Car,
    expected: &Record,
    change: &Change<'_>,
) -> Result<(), String> {
    let plate_edit = matches!(change, Change::Plate(_));
    let after = &car.record;
    let before_tail = 42 + 4 * expected.word_count;
    let after_tail = 42 + 4 * after.word_count;
    if !expected
        .words()
        .into_iter()
        .filter(|&id| {
            if plate_edit {
                !is_fixed_plate_id(id)
            } else {
                tracker::word_label(id).is_none()
            }
        })
        .eq(after.words())
        || expected.raw[4..30] != after.raw[4..30]
        || expected.raw[34..38] != after.raw[34..38]
        || expected.raw[before_tail..expected.plate_at] != after.raw[after_tail..after.plate_at]
        || expected.raw[expected.plate_at + 8..] != after.raw[after.plate_at + 8..]
        || (!plate_edit
            && expected.raw[expected.plate_at..expected.plate_at + 8]
                != after.raw[after.plate_at..after.plate_at + 8])
        || source.section_bodies().any(|(key, bytes)| {
            key != VEH && (plate_edit || key != INV) && staged.section_bytes(key) != Some(bytes)
        })
    {
        return Err("A vehicle edit changed another field or save section.".into());
    }
    verify_vehicle_section(source, staged, expected, after)
}

fn verify_vehicle_section(
    source: &Save,
    staged: &Save,
    expected: &Record,
    after: &Record,
) -> Result<(), String> {
    let mut whole = source.section_json(VEH)?;
    let target = whole
        .pointer_mut(&format!("{RECORDS}/{}", expected.index))
        .ok_or(LAYOUT)?;
    target[RAW]["$data"] = json!(after.raw);
    let checksum = crc32(&after.raw);
    target[CRC] = if expected.negative_crc {
        json!(checksum as i32)
    } else {
        json!(checksum)
    };
    if whole != staged.section_json(VEH)? {
        return Err("An additional vehicle record changed.".into());
    }
    Ok(())
}

fn verify_record_only(
    source: &Save,
    staged: &Save,
    before: &Record,
    after: &Record,
) -> Result<(), String> {
    if source
        .section_bodies()
        .any(|(id, bytes)| id != VEH && staged.section_bytes(id) != Some(bytes))
    {
        return Err("The paint edit changed another save section.".into());
    }
    verify_vehicle_section(source, staged, before, after)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Available,
    InventoryOnly,
    Replace(usize, u32),
    Installed,
    Conflict,
}
impl Part {
    fn description(self) -> &'static str {
        match self {
            Self::Replace(_,id) => body::word_name(id).unwrap_or("Existing upgrade"),
            Self::Available => "No upgrade recorded",
            Self::InventoryOnly => "Part in inventory only",
            Self::Conflict => "Conflicting parts",
            Self::Installed => "Already fitted",
        }
    }
}
#[derive(Clone, Debug)]
struct Car {
    guid: u64,
    key: u32,
    model: u32,
    name: &'static str,
    title: String,
    spot: usize,
    record: Record,
    parts: [Part; 3],
    body: Vec<body::Installed>,
    tracker: tracker::Tracker,
}
fn base_ratings(name: &str) -> Option<[f32; 5]> {
    static SCORES: OnceLock<HashMap<String, [f32; 5]>> = OnceLock::new();
    SCORES.get_or_init(|| serde_json::from_str(include_str!("../assets/vehicle-base-ratings.json"))
        .expect("vehicle base ratings")).get(name).copied()
}

#[test]
fn base_scores_match_the_vehicle_menu() {
    let scores = base_ratings("baller8").unwrap();
    assert_eq!(scores.map(|n| (10. * n).round() as u16), [53,64,42,50,30]);
    assert_eq!(base_ratings("italirsx").unwrap()[0],7.5);
    assert!(base_ratings("unknown").is_none());
}

fn garage(save: &Save) -> Result<(Inventory, Vec<Car>), String> {
    let inv = Inventory::parse(save)?;
    let section = save.section_json(VEH)?;
    let records = section
        .pointer(RECORDS)
        .and_then(Value::as_array)
        .ok_or(LAYOUT)?;
    let mut indices: HashMap<u32, Vec<usize>> = HashMap::new();
    for (index, rec) in records.iter().enumerate() {
        let key = id(&rec[REC_ID]).ok_or(LAYOUT)?;
        indices.entry(key).or_default().push(index);
    }
    let spots = ["slotid_vehicle_0", "slotid_vehicle_1", "slotid_vehicle_2"].map(game_hash);
    let mut cars = Vec::new();
    for row in inv.rows.values().filter(|r| r.list == 1) {
        let Some(spot) = spots.iter().position(|&s| s == row.slot) else {
            continue;
        };
        let Some(bay) = inv
            .rows
            .get(&row.parent)
            .filter(|p| p.list == 0 && p.slot == game_hash("slotid_garage"))
        else {
            continue;
        };
        let Some(container) = inv
            .rows
            .get(&bay.parent)
            .filter(|p| p.list == 0 && p.slot != game_hash("slotid_garage_container_ambient"))
        else {
            continue;
        };
        let Some(prop) = inv
            .rows
            .get(&container.parent)
            .filter(|p| p.list == 0 && p.slot == game_hash("slotid_property"))
        else {
            continue;
        };
        if !inv
            .rows
            .get(&prop.parent)
            .is_some_and(|p| p.list == 0 && p.item == game_hash("property_storage"))
        {
            continue;
        }
        let key = inv.car_keys[row.pos];
        let Some((model, name)) = models().get(&row.item).copied() else {
            continue;
        };
        let Some([index]) = indices.get(&key).map(Vec::as_slice) else {
            continue;
        };
        if key == 0 || inv.keys.get(&key) != Some(&1) {
            continue;
        }
        let Some(record) = Record::parse(*index, &records[*index], model, name) else {
            continue;
        };
        let body=body::inventory(&inv, row.guid, model, name, &record);
        let parts = UPGRADES.map(|(_, suffix, item, word)| {
            let slot = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
            let owners: Vec<_> = inv
                .rows
                .values()
                .filter(|r| r.parent == row.guid && r.slot == slot)
                .collect();
            if let Some((i,def))=body::definitions(model).iter().enumerate().find(|(_,d)|d.suffix()==suffix) {
                let installed=&body[i];
                if installed.locked {return Part::Conflict;}
                if let Some(old)=installed.word && old!=word {
                    if def.options.contains(&old) && def.options.contains(&word)
                        && body::shop_item(word)==Some(item) && body::word_name(old).is_some(){
                        return Part::Replace(i,old);
                    }
                    return Part::Conflict;
                }
            }
            if owners.len() > 1 || owners.iter().any(|r| r.item != item || r.list != 0) {
                Part::Conflict
            } else if record.has_word(word) {
                Part::Installed
            } else if !owners.is_empty() {
                Part::InventoryOnly
            } else {
                Part::Available
            }
        });
        cars.push(Car {
            guid: row.guid,
            key,
            model,
            name,
            title: catalog::item_name("Vehicles", &format!("{model:08x}"), "")
                .unwrap_or_else(|| name.into()),
            spot,
            body,
            tracker: tracker::inspect(&inv, name, row.guid, &record),
            record,
            parts,
        });
    }
    cars.sort_by_key(|c| inv.rows[&c.guid].pos);
    Ok((inv, cars))
}
fn editable_plate(record: &Record) -> bool {
    let p = &record.raw[record.plate_at..record.plate_at + 8];
    (p.iter().all(|b| b.is_ascii_alphanumeric() || *b == b' ')
        && !p.ends_with(b" ")
        && record.plate() != "BOB  RU")
        || (record.words().into_iter().any(is_fixed_plate_id)
            && p.iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | 0)))
}
enum Change<'a> {
    Plate(&'a str),
    RemoveTracker,
    Upgrade(usize),
    Body(usize, Option<u32>),
    PackedPaint(paint::Operation),
    SharedLivery(shared_livery::Confirmed),
    ObservedBody(observed::Confirmed),
}
fn apply(save: &mut Save, expected: &Car, change: Change<'_>) -> Result<bool, String> {
    let (inv, cars) = garage(save)?;
    let mut car = cars
        .iter()
        .find(|c| c.key == expected.key && c.guid == expected.guid && c.model == expected.model)
        .cloned()
        .ok_or("That parked vehicle changed. Reopen the garage.")?;
    if car.record.raw != expected.record.raw
        || car.parts != expected.parts
        || car.body != expected.body
        || car.tracker != expected.tracker
    {
        return Err("The vehicle changed. Reopen the garage.".into());
    }
    let mut staged = save.clone();
    let part_request = match change {
        Change::Body(index, word) => Some((index, word)),
        Change::SharedLivery(confirmed) => Some(confirmed.change()),
        Change::ObservedBody(confirmed) => Some(confirmed.change()),
        _ => None,
    };
    match &change {
        Change::Plate(text) => {
            if !editable_plate(&car.record) {
                return Err("This plate is not an editable game-issued plate.".into());
            }
            let new = plate_code(text)?;
            let mut parts = car.record.words();
            let old_count = parts.len();
            parts.retain(|&id| !is_fixed_plate_id(id));
            let drop_fixed = parts.len() != old_count;
            if !drop_fixed && car.record.raw[car.record.plate_at..car.record.plate_at + 8] == new {
                return Ok(false);
            }
            if drop_fixed {
                car.record.set_words(&parts)?;
            }
            car.record.raw[car.record.plate_at..car.record.plate_at + 8].copy_from_slice(&new);
        }
        Change::Upgrade(i) => {
            let &(_, suffix, item, mod_word) = UPGRADES.get(*i).ok_or("Unknown part.")?;
            match car.parts[*i] {
                Part::Installed => return Ok(false),
                Part::Conflict => return Err("A different part already occupies this slot.".into()),
                Part::Replace(slot,_) => {
                    // The body editor updates the linked item and the fitted
                    // word together, then verifies every other slot.
                    return apply(save,expected,Change::Body(slot,Some(mod_word)));
                }
                _ => {}
            }
            let slot = game_hash(&format!("slotid_vmod_{}_base_{suffix}", car.name));
            if !inv
                .rows
                .values()
                .any(|r| r.parent == car.guid && r.slot == slot && r.item == item)
            {
                inv.add_part(&mut staged, car.guid, slot, item)?;
            }
            car.record.install(mod_word)?;
        }
        Change::Body(..) | Change::SharedLivery(_) | Change::ObservedBody(_) => {
            let (index, part) = part_request.ok_or(LAYOUT)?;
            let def = body::definitions(car.model)
                .get(index)
                .ok_or("Unknown vehicle part slot.")?;
            let installed = car.body.get(index).ok_or(LAYOUT)?;
            let authorization = match change {
                Change::SharedLivery(proof) => Some(proof.validate(save, car.guid, car.model, &inv, def, installed)?),
                _ => None,
            };
            let confirmation = match change {
                Change::ObservedBody(proof) => Some(proof),
                _ => None,
            };
            if !body::edit_with_confirmation(
                &mut staged,
                &inv,
                car.guid,
                &mut car.record,
                def,
                installed,
                part,
                authorization,
                confirmation,
            )? {
                return Ok(false);
            }
        }
        Change::RemoveTracker => {
            if !tracker::remove(&mut staged, &inv, &mut car)? {
                return Ok(false);
            }
        }
        Change::PackedPaint(edit) => {
            paint::fill::check_inventory(edit,&inv,car.guid,car.name)?;
            if matches!(edit, paint::Operation::RoofColor(_))
                && !paint::roof_without_item(&inv, car.guid, car.name)
            {
                return Err(
                    "This roof uses a separate shop entry. Use an appearance capture.".into(),
                );
            }
            if !edit.apply(&mut car.record)? {
                return Ok(false);
            }
        }
    }
    car.record.write(&mut staged)?;
    if matches!(change, Change::Plate(_) | Change::RemoveTracker) {
        verify_record_edit(save, &staged, &car, &expected.record, &change)?;
    }
    if let Change::PackedPaint(edit) = &change {
        verify_record_only(save, &staged, &expected.record, &car.record)?;
        edit.sync_shop(&mut staged, car.guid, car.name)?;
    }
    let (after_inventory, after) = garage(&staged)?;
    let verified = after
        .iter()
        .find(|v| v.guid == car.guid && v.key == car.key && v.model == car.model)
        .ok_or("Vehicle missing on verification.")?;
    if verified.record.raw != car.record.raw
        || matches!(change,Change::Upgrade(i) if verified.parts[i]!=Part::Installed)
        || part_request.is_some_and(|(i, w)| !body::verified(&body::definitions(car.model)[i], &car.body, &verified.body, i, w))
        || matches!(change, Change::RemoveTracker if verified.tracker != tracker::Tracker::Absent
            || !tracker::same_inventory(&inv, &after_inventory, expected.tracker))
    {
        return Err("The garage edit did not pass read-back.".into());
    }
    if let Some((index, _)) = part_request {
        verify_vehicle_section(save, &staged, &expected.record, &car.record)?;
        body::verify_scope(
            save,
            &staged,
            &inv,
            &after_inventory,
            car.guid,
            &expected.body[index],
        )?;
    }
    *save = staged;
    Ok(true)
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Customize,
    Upgrades,
    Condition,
    Parts,
    Replace,
    Inspect,
}
/// A 22-point line drawing for each garage tool.
fn tool_icon(p: &egui::Painter, c: egui::Pos2, mode: Mode, color: egui::Color32) {
    use egui::{Shape, Stroke, vec2};
    let pen = Stroke::new(1.6, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: &[(f32, f32)]| { p.add(Shape::line(points.iter().map(|q| at(q.0, q.1)).collect(), pen)); };
    match mode {
        Mode::Customize => {
            // A paint drop.
            let mut drop = vec![at(0., -11.)];
            for i in 0..=14 {
                let a = -0.52 + (std::f32::consts::PI + 1.04) * i as f32 / 14.;
                drop.push(at(7.2 * a.cos(), 3.2 + 7.2 * a.sin()));
            }
            p.add(Shape::closed_line(drop, pen));
        }
        Mode::Parts => {
            p.circle_stroke(c, 9.4, pen);
            p.circle_stroke(c, 2.6, pen);
            for i in 0..5 {
                let d = egui::Vec2::angled(std::f32::consts::TAU * i as f32 / 5. - std::f32::consts::FRAC_PI_2);
                p.line_segment([c + d * 3.8, c + d * 9.], pen);
            }
        }
        Mode::Upgrades => {
            let arc: Vec<_> = (0..=18).map(|i| at(0., 4.) + egui::Vec2::angled(std::f32::consts::PI * (0.92 + 1.16 * i as f32 / 18.)) * 11.).collect();
            p.add(Shape::line(arc, pen));
            line(&[(0., 4.), (5.5, -2.5)]);
            p.circle_filled(at(0., 4.), 2., color);
        }
        Mode::Condition => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(22., 13.)), 3, pen, egui::StrokeKind::Inside);
            line(&[(-6., 0.), (-1.5, 0.)]);
            line(&[(2., 0.), (6., 0.)]);
        }
        Mode::Replace => {
            line(&[(-10., -4.), (9., -4.), (5., -8.)]);
            line(&[(10., 4.), (-9., 4.), (-5., 8.)]);
        }
        Mode::Inspect => {
            p.circle_stroke(at(-2., -2.), 6.8, pen);
            line(&[(3., 3.), (9.5, 9.5)]);
        }
    }
}
#[derive(Clone, Copy)]
enum PartEdit {
    Body(usize, Option<u32>),
    Performance(usize),
    SharedProposal(shared_livery::Proposal),
    SharedConfirmed(shared_livery::Confirmed),
    ObservedProposal(observed::Proposal),
    ObservedConfirmed(observed::Confirmed),
}

#[derive(Default, Clone, Copy, PartialEq)]
enum PaintTask {
    #[default]
    Studio, Body, Glass, Layers, Presets, Records,
}

/// Which cars the row at the bottom shows.
#[derive(Default, Clone, Copy, PartialEq, Hash)]
enum CarRow {
    #[default]
    All,
    Parked,
    Elsewhere,
    Repair,
}

/// The pages the side menu can open directly.
#[derive(Clone, Copy)]
pub(crate) enum Tool {
    Paint,
    Parts,
    Performance,
    Condition,
}

#[derive(Default)]
pub struct GaragePanel {
    document: Option<u64>,
    paint_task: PaintTask,
    mode: Mode,
    condition: condition::Panel,
    /// The wide layout shows the tools as icons beside the car.
    rail: bool,
    replacement: stock::ReplacePanel,
    revision: u64,
    cars: Vec<Car>,
    error: Option<String>,
    selected: Option<u64>,
    plate_input: String,
    inventory: crate::ocean::Inventory,
    edited_only: bool,
    baseline: Option<std::collections::HashMap<u64, (Vec<u8>, [Part; 3])>>,
    vehicle_filter: String,
    stored_list: bool,
    row: CarRow,
    part_panel: part_panel::Panel,
    pending_part: Option<PartEdit>,
    paint_panel: paint::Panel,
    tint_panel: equipment::TintPanel,
    manufacturer: equipment::ManufacturerPanel,
    message: String,
    stock: stock::Panel,
    equipment: equipment::Overview,
    comparison: equipment::Comparison,
}
fn choose_car(
    ui: &mut egui::Ui,
    cars: &[Car],
    equipment: &equipment::Overview,
    selected: &mut Option<u64>,
    enabled: bool,
) {
    let current = cars.iter().position(|c| Some(c.guid) == *selected);
    let label = |c: &Car| format!("{}  ·  {}", c.title, c.record.plate());
    let selection = current
        .map(|i| label(&cars[i]))
        .or_else(|| selected.and_then(|g| equipment.title(g)))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            egui::ComboBox::from_id_salt("garage-vehicle")
                .width((ui.available_width() - 22.).clamp(85., 300.))
                .height(240.0)
                .truncate()
                .selected_text(selection)
                .show_ui(ui, |ui| {
                    for (i, c) in cars.iter().enumerate() {
                        ui.selectable_value(
                            selected,
                            Some(c.guid),
                            format!("{}. {}", i + 1, label(c)),
                        );
                    }
                    equipment.stored_choices(ui, selected, None);
                });
        });
        if let Some(index) = current {
            ui.weak(format!("{} of {} parked", index + 1, cars.len()));
        } else if let Some(location) = selected.and_then(|g| equipment.stored_location(g)) {
            ui.weak(location);
        } else {
            ui.weak("Inspection only");
        }
    });
}
impl GaragePanel {
    pub(crate) fn open_tool(&mut self, tool: Tool) {
        self.mode = match tool {
            Tool::Paint => Mode::Customize,
            Tool::Parts => Mode::Parts,
            Tool::Performance => Mode::Upgrades,
            Tool::Condition => {
                // Go to a car that needs it, when there is one.
                if let Some(worn) = self.equipment.worn().next() {
                    self.selected = Some(worn);
                }
                Mode::Condition
            }
        };
    }
    pub(crate) fn needs_repair(&mut self, save: &Save) -> usize {
        self.refresh_cars(save);
        self.equipment.worn().count()
    }
    pub(crate) fn note(&self) -> Option<String> {
        let id = self.selected?;
        let what = match self.mode {
            Mode::Customize => "Paint & tint",
            Mode::Parts => "Parts & wheels",
            Mode::Upgrades => "Performance",
            Mode::Condition => "Plate & condition",
            Mode::Replace => "Replaced",
            Mode::Inspect => "Equipment",
        };
        let title = self.cars.iter().find(|c| c.guid == id).map(|c| c.title.clone()).or_else(|| self.equipment.title(id))?;
        Some(if self.cars.iter().any(|c| c.guid == id) { format!("{title} · {what}") } else { title })
    }
    pub(crate) fn bind_document(&mut self, document: u64) {
        if self.document.is_some_and(|previous| previous != document) {
            *self = Self::default();
        }
        self.document = Some(document);
    }

    #[cfg(feature = "ui-capture")]
    pub(crate) fn preview_parts(&mut self, wheels: bool) {
        self.mode = Mode::Parts;
        if wheels {
            self.part_panel.preview_wheels();
        }
    }

    pub fn has_pending(&self) -> bool {
        self.pending_part.is_some()
            || self.paint_panel.has_pending()
            || self.tint_panel.has_pending()
            || self.manufacturer.has_pending()
            || self
                .cars
                .iter()
                .find(|car| Some(car.guid) == self.selected)
                .is_some_and(|car| self.plate_input != car.record.plate())
    }

    #[cfg(test)]
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        self.show_with_slot(ui, save, None)
    }
    fn refresh_cars(&mut self,save:&Save) {
        if self.revision != save.revision() {
            self.paint_panel = Default::default();
            self.tint_panel = Default::default();
            self.manufacturer = self.manufacturer.after_revision();
            let old_selection = self.selected;
            let preserve_input = self.has_pending();
            self.revision = save.revision();
            match garage(save) {
                Ok((inv, cars)) => {
                    self.equipment = equipment::Overview::read(save, &inv, &cars)
                        .unwrap_or_else(equipment::Overview::unavailable);
                    self.cars = cars;
                    self.error = None;
                }
                Err(e) => {
                    self.equipment = Default::default();
                    self.cars.clear();
                    self.error = Some(e);
                }
            }
            #[cfg(feature = "ui-capture")]
            if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Replacement finish" | "Save history"|"Restore layers"|"Pane experiment"|"Compact trial"|"Compact look"|"Tuned film"|"Fitted look")) {
                self.selected=self.cars.iter().find(|c|c.name=="dominator").map(|c|c.guid);
                if std::env::var("VICE_PREVIEW_GLASS_HISTORY").as_deref()==Ok("original"){
                    self.selected=self.cars.iter().find(|c|c.name=="growler").map(|c|c.guid);
                }
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Stored vehicles") {
                self.selected=self.equipment.edition_preview();
                self.stored_list=true;
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Configurations") {
                self.mode = Mode::Replace;
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("RSX shades") {
                self.selected=self.cars.iter().find(|c|c.name=="italirsx").map(|c|c.guid);
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Profile setup") {
                self.selected=self.cars.iter().find(|c|c.name=="penumbra").map(|c|c.guid);
            }
            #[cfg(feature = "ui-capture")]
            if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(), Ok("Layer studio" | "Paint repair")) {
                self.selected=self.cars.iter().find(|c|!paint::fill::choices(&c.record).is_empty()).map(|c|c.guid);
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Emerus wraps"){
                self.selected=self.cars.iter().find(|c|c.name=="emerus").map(|c|c.guid);
            }
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Roof colors"){
                self.selected=self.cars.iter().filter_map(|c|body::definitions(c.model).iter().position(|d|d.roof_color()).map(|i|(c.body[i].is_recorded(),c.guid))).max().map(|(_,id)|id);
            }
            #[cfg(feature = "ui-capture")]
            if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Glass recovery" | "Studio repair" | "Mix repair" | "Pane sources" | "Film setup")){
                self.selected=self.cars.iter().find(|c|c.name=="growler").map(|c|c.guid);
            }
            self.selected = self
                .selected
                .filter(|g| self.cars.iter().any(|c| c.guid == *g) || self.equipment.contains(*g))
                .or_else(|| self.cars.first().map(|c| c.guid))
                .or_else(|| self.equipment.first());
            if old_selection != self.selected {
                self.manufacturer = Default::default();
            }
            if !preserve_input || old_selection != self.selected {
                self.plate_input = self
                    .cars
                    .iter()
                    .find(|c| Some(c.guid) == self.selected)
                    .map(|c| c.record.plate())
                    .unwrap_or_default();
            }
        }
    }

    #[cfg(feature = "ui-capture")]
    pub(crate) fn preview_mode(&mut self, power: bool) {
        self.mode = if power { Mode::Upgrades } else { Mode::Condition };
    }
    fn tool_rail(ui: &mut egui::Ui, area: egui::Rect, enabled: bool, selected: Mode) -> Mode {
        use crate::studio_ui::{self as skin, ICE, MUTED, WHITE};
        use egui::{Stroke, vec2};
        ui.painter().rect_filled(area, 0, crate::ocean::NIGHT);
        let tools = [
            (Mode::Customize, "Paint & tint"),
            (Mode::Parts, "Parts & wheels"),
            (Mode::Upgrades, "Performance"),
            (Mode::Condition, "Plate & condition"),
            (Mode::Replace, "Replace"),
            (Mode::Inspect, "Inspect"),
        ];
        let gap = 8.;
        let mut picked = selected;
        let height = ((area.height() - 32. + gap) / tools.len() as f32 - gap).min(92.);
        let slot = |n: f32| egui::Rect::from_min_size(area.min + vec2(16., 16. + n * (height + gap)), vec2(92., height));
        let at = tools.iter().position(|t| t.0 == selected).unwrap_or(0) as f32;
        let spot = slot(skin::glide(ui.ctx(), ui.id().with("rail-spot"), at, 0.28));
        for (n, (mode, label)) in tools.into_iter().enumerate() {
            let r = slot(n as f32);
            let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
            let response = ui.interact(r, ui.id().with(("rail", label)), sense);
            let on = mode == selected;
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, on, label));
            let lit = skin::glow(ui.ctx(), response.id, enabled && (response.hovered() || response.has_focus()));
            let p = ui.painter();
            p.rect(r, 13, egui::Color32::from_rgb(18, 26, 42).lerp_to_gamma(skin::HOVER, lit), Stroke::new(1., skin::EDGE), egui::StrokeKind::Inside);
            if n == 0 {
                p.rect(spot, 13, skin::ACTIVE, Stroke::new(1.4, ICE), egui::StrokeKind::Inside);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = mode;
            }
        }
        for (n, (mode, label)) in tools.into_iter().enumerate() {
            let r = slot(n as f32);
            let on = mode == selected;
            let color = if !enabled && !on { skin::EDGE } else if on { WHITE } else { MUTED };
            let text = ui.painter().layout(label.into(), egui::FontId::proportional(12.5), color, r.width() - 8.);
            let icon = r.center() - vec2(0., text.size().y * 0.5 + 3.);
            tool_icon(ui.painter(), icon, mode, if on { ICE } else { color });
            let mut job = (*text.job).clone();
            job.halign = egui::Align::Center;
            let text = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(r.center().x, icon.y + 16.), text, color);
        }
        picked
    }

    pub(crate) fn ocean(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        original: &[u8],
        source: Option<(&crate::package::Package, usize)>,
    ) -> bool {
        use crate::ocean::{self, Card};
        self.refresh_cars(save);
        if self.error.is_some() || (self.cars.is_empty() && self.equipment.first().is_none()) {
            return crate::studio_ui::vice_scroll(ui, egui::ScrollArea::vertical(), |ui| {
                self.show_with_slot(ui, save, source)
            })
            .inner;
        }
        let previous = self.selected;
        let can_select = !self.has_pending();
        let (mut scene, dock) = ocean::layout(ui, self.inventory.expanded, true);
        self.rail = scene.is_positive() && scene.width() >= 1180. && scene.height() >= 430. && !self.cars.is_empty();
        let query = self.vehicle_filter.trim().to_lowercase();
        let accept = |c: &Card| {
            query.is_empty()
                || format!("{} {}", c.title, c.detail)
                    .to_lowercase()
                    .contains(&query)
        };
        let edited = self.edited_only && matches!(self.row, CarRow::All | CarRow::Parked);
        let worn = self.equipment.worn().count();
        if worn == 0 && self.row == CarRow::Repair {
            self.row = CarRow::All;
        }
        let row = self.row;
        if edited && self.baseline.is_none() {
            self.baseline = Save::load(original)
                .and_then(|base| garage(&base))
                .ok()
                .map(|(_, cars)| {
                    cars.into_iter()
                        .map(|c| (c.guid, (c.record.raw, c.parts)))
                        .collect()
                });
        }
        let elsewhere = self.equipment.inventory_cards(self.selected)
            .filter(|c| row != CarRow::Repair || c.repair)
            .filter(accept)
            .filter(|_| !edited && row != CarRow::Parked);
        let items: Vec<_> = if matches!(row, CarRow::Elsewhere | CarRow::Repair) {
            elsewhere.collect()
        } else {
            // Cars that need a repair come first, so they are never pages away.
            let (first, rest): (Vec<_>, Vec<_>) = elsewhere.partition(|c| c.repair);
            first.into_iter().chain(self.cars
                .iter()
                .filter(|c| {
                    !edited
                        || self.baseline.as_ref().is_some_and(|b| {
                            b.get(&c.guid).is_none_or(|(record, parts)| {
                                *record != c.record.raw || *parts != c.parts
                            })
                        })
                })
                .map(|c| Card {
                    id: c.guid,
                    title: &c.title,
                    detail: c.record.plate(),
                    selected: Some(c.guid) == self.selected,
                    image: Some(c.model),
                    repair: condition::Condition::read(&c.record.raw).is_some_and(|c| !c.spotless()),
                })
                .filter(accept))
                .chain(rest)
                .collect()
        };
        let has_stored = self.equipment.has_unlinked();
        let picked=self.inventory.show(ui,dock,None,(&query,row,edited),&items,can_select,|ui|{
            if has_stored {
                ui.selectable_value(&mut self.row, CarRow::All, "All cars");
                ui.selectable_value(&mut self.row, CarRow::Parked, "Parked");
                ui.selectable_value(&mut self.row, CarRow::Elsewhere, "Elsewhere").on_hover_text("Vehicles stored outside parking spaces");
            } else {
                let _ = ui.selectable_label(true, "Parked");
            }
            if worn > 0 {
                ui.selectable_value(&mut self.row, CarRow::Repair, egui::RichText::new(format!("Needs repair {worn}")).color(crate::studio_ui::AMBER));
            }
            if matches!(row, CarRow::All | CarRow::Parked) {ui.toggle_value(&mut self.edited_only,"Edited").on_hover_text("Changed vehicle records and performance upgrades since opening this slot");}
            ui.add(egui::TextEdit::singleline(&mut self.vehicle_filter).desired_width(if ui.available_width()<260.{110.}else{165.}).hint_text("Model or plate"));
        });
        if let Some(id) = picked {
            self.selected = Some(id);
        }
        self.sync_selection(previous);
        if !scene.is_positive() {
            return false;
        }
        let current = self
            .cars
            .iter()
            .enumerate()
            .find(|(_, c)| Some(c.guid) == self.selected);
        let total = self.cars.len();
        let (name, tag, desc, model) = if let Some((i, c)) = current {
            (
                c.title.clone(),
                format!("PARKED VEHICLE    {:02}  /  {total:02}", i + 1),
                format!("{}    /    Spot {}", c.record.plate(), c.spot + 1),
                Some(c.model),
            )
        } else {
            self.equipment
                .inventory_cards(self.selected)
                .find(|v| v.selected)
                .map(|v| {
                    (
                        v.title.to_owned(),
                        "STORED VEHICLE".into(),
                        v.detail,
                        v.image,
                    )
                })
                .unwrap_or_default()
        };
        if self.rail {
            let strip = egui::Rect::from_min_size(scene.min, egui::vec2(132., scene.height()));
            self.mode = Self::tool_rail(ui, strip, can_select && current.is_some(), self.mode);
            scene.min.x += 112.;
        }
        let photo = model
            .filter(|_| !crate::studio_ui::focus_mode(ui.ctx()))
            .and_then(|m| catalog::vehicle_texture(ui.ctx(), &format!("{m:08x}")));
        let scroll = (
            "vehicle",
            self.selected,
            self.mode as u8,
            self.paint_task as u8,
        );
        let wide = current.is_none()
            || !matches!(self.mode, Mode::Customize | Mode::Upgrades | Mode::Condition)
            || !matches!(
                self.paint_task,
                PaintTask::Studio | PaintTask::Body | PaintTask::Glass
            );
        ocean::scene(ui, scene, photo, None, &tag, &name, &desc, scroll, wide, |ui| {
            if let Some(problem) = self.equipment.error() {
                ui.weak(format!("Equipment inspection unavailable · {problem}"));
            }
            if row == CarRow::Elsewhere {
                self.equipment.show_unlinked(ui);
            }
            if edited && self.baseline.is_none() {
                ui.weak("Original garage unavailable for comparison.");
            }
            self.paint_vehicle(ui, save, source, can_select, self.selected, true)
        })
    }

    pub fn show_with_slot(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        source: Option<(&crate::package::Package,usize)>,
    ) -> bool {
        self.refresh_cars(save);
        if let Some(e) = &self.error {
            ui.label(e);
            return false;
        }
        if let Some(problem) = self.equipment.error() {
            ui.weak(format!("Equipment inspection unavailable · {problem}"));
        }
        if self.cars.is_empty() && self.equipment.first().is_none() {
            ui.label("This slot contains no supported parked vehicle records.");
            self.equipment.show_unlinked(ui);
            if let Some(guid) = self.stock.show(ui, save, &self.cars, self.document) {
                self.selected = Some(guid);
                self.message = if self.stock.added_composed() { "Composed vehicle staged in its parking space." }
                    else { "Stock vehicle staged in its parking space." }.into();
                return true;
            }
            return false;
        }
        let previous = self.selected;
        let can_select = !self.has_pending();
        if ui.available_width() >= 760. {
            let content_width = ui.available_width();
            let has_stored = self.equipment.has_unlinked();
            let show_stored = has_stored && self.stored_list;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(175.);
                    if has_stored {
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(can_select, |ui| {
                                if ui.selectable_label(!show_stored,format!("Parked · {}",self.cars.len())).clicked() && show_stored {
                                    self.stored_list = false;
                                    self.vehicle_filter.clear();
                                }
                                if ui.selectable_label(show_stored,"Elsewhere").on_hover_text("Saved elsewhere").clicked() && !show_stored {
                                    self.stored_list = true;
                                    self.vehicle_filter.clear();
                                }
                            });
                        });
                    } else { ui.weak(format!("Parked vehicles · {}", self.cars.len())); }
                    ui.add_sized([170., 29.], egui::TextEdit::singleline(&mut self.vehicle_filter).hint_text("Model or plate"));
                });
                let needle = self.vehicle_filter.trim().to_lowercase();
                let strip_width = (content_width - 194.).max(100.);
                ui.allocate_ui_with_layout(egui::vec2(strip_width, 66.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    crate::studio_ui::vice_scroll(ui, egui::ScrollArea::horizontal().id_salt("garage-vehicle-strip").max_height(66.), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        if show_stored {
                            ui.add_enabled_ui(can_select, |ui| self.equipment.stored_choices(ui, &mut self.selected, Some(&needle)));
                        } else {
                            for car in &self.cars {
                                if !format!("{} {}", car.title, car.record.plate()).to_lowercase().contains(&needle) { continue; }
                                let selected = self.selected == Some(car.guid);
                                let photo = catalog::vehicle_texture(ui.ctx(), &format!("{:08x}", car.model));
                                let detail = format!("Spot {} · {}", car.spot + 1, car.record.plate());
                                let (rect, response) = ui.add_enabled_ui(can_select, |ui| ui.allocate_exact_size(egui::vec2(177., 54.), egui::Sense::click())).inner;
                                let response = response.on_hover_text(format!("{} · {} · reference photo", car.title, detail));
                                response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &car.title));
                                ui.painter().rect(rect, 7., if selected { crate::studio_ui::ACTIVE } else if response.hovered() || response.has_focus() { crate::studio_ui::HOVER } else { crate::studio_ui::RAIL }, egui::Stroke::new(1., if selected || response.has_focus() { crate::studio_ui::ICE } else { crate::studio_ui::EDGE }), egui::StrokeKind::Inside);
                                if let Some(photo) = &photo {
                                    crate::studio_ui::cover(ui, photo, egui::Rect::from_min_size(rect.min + egui::vec2(5., 5.), egui::vec2(54., 43.)), 0.6, egui::Color32::WHITE);
                                }
                                let text = ui.painter_at(rect.shrink(3.));
                                let x = if photo.is_some() {65.} else {10.};
                                text.text(rect.min + egui::vec2(x, 16.), egui::Align2::LEFT_CENTER, &car.title, crate::studio_ui::display(14.), crate::studio_ui::WHITE);
                                text.text(rect.min + egui::vec2(x, 36.), egui::Align2::LEFT_CENTER, detail, egui::FontId::proportional(12.), crate::studio_ui::MUTED);
                                if response.clicked() { self.selected = Some(car.guid); }
                            }
                            if self.cars.iter().all(|c| !format!("{} {}", c.title, c.record.plate()).to_lowercase().contains(&needle)) {
                                ui.weak("No matching parked vehicles.");
                            }
                        }
                    });
                });
            });
            let photo_in_list = self.selected;
            self.sync_selection(previous);
            return self.paint_vehicle(ui, save, source, can_select, photo_in_list,false);
        }
        choose_car(ui, &self.cars, &self.equipment, &mut self.selected, can_select);
        self.sync_selection(previous);
        self.paint_vehicle(ui, save, source, can_select, None,false)
    }

    fn sync_selection(&mut self, previous: Option<u64>) {
        if self.selected == previous {
            return;
        }
        self.tint_panel = Default::default();
        self.paint_task = PaintTask::Studio;
        self.manufacturer = Default::default();
        if !self.paint_panel.has_pending() {
            self.paint_panel = Default::default();
        }
        self.message.clear();
        self.part_panel = Default::default();
        self.pending_part = None;
        self.plate_input = self
            .cars
            .iter()
            .find(|c| Some(c.guid) == self.selected)
            .map(|c| c.record.plate())
            .unwrap_or_default();
    }

    fn paint_vehicle(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        source: Option<(&crate::package::Package,usize)>,
        can_select: bool,
        photo_in_list: Option<u64>,
        ocean:bool,
    ) -> bool {
        let source_slot=source.and_then(|(package,index)|package.slots.get(index));
        let mut want_plate = false;
        let mut remove_tracker = false;
        let mut part_edit = None;
        let mut changed_condition = false;
        let Some(car) = self.cars.iter().find(|c| Some(c.guid) == self.selected) else {
            self.plate_input.clear();
            if let Some(guid) = self.selected {
                let mut repaired = false;
                if let Some(car) = self.equipment.stored_car(guid) && self.pending_part.is_none() {
                    crate::studio_ui::group(ui, "Condition", |ui| repaired = self.condition.show(ui, save, car.record(), guid));
                    ui.add_space(6.);
                }
                if repaired {
                    return true;
                }
                if let Some(car) = self.equipment.stored_car(guid) {
                    crate::model_view::show(
                        ui,
                        ("stored", guid),
                        Some(self.manufacturer.preview(&self.paint_panel,car.record())),
                    );
                    let result =
                        egui::CollapsingHeader::new("Model-specific parts for this vehicle")
                            .open(self.pending_part.is_some().then_some(true))
                            .show(ui, |ui| {
                                if self.tint_panel.has_pending() || self.manufacturer.has_pending() { return None; }
                                car.show_parts(
                                    ui,
                                    save,
                                    &mut self.part_panel,
                                    &mut self.pending_part,
                                )
                            })
                            .body_returned
                            .flatten();
                    if let Some(result) = result {
                        self.pending_part = None;
                        match result {
                            Ok(true) => {
                                self.message = "Stored vehicle part staged in the draft.".into();
                                return true;
                            }
                            Ok(false) => {}
                            Err(error) => self.message = error,
                        }
                    }
                }
                if self.pending_part.is_some() {
                    return false;
                }
                self.equipment.show(ui, guid);
                if let Some(result) = self.manufacturer.show(ui, save, &self.equipment, guid, can_select,source, None) {
                    match result {
                        Ok(()) => { self.message = "Manufacturer appearance applied to the draft.".into(); return true; }
                        Err(e) => self.message = e,
                    }
                }
                if self.manufacturer.has_pending() {
                    if !self.message.is_empty() { ui.label(&self.message); }
                    return false;
                }
                if let Some(result) = self.equipment.show_tint_picker(ui, save, guid, can_select, &mut self.tint_panel, None) {
                    match result {
                        Ok(()) => {
                            self.message = "Vehicle appearance staged in the draft.".into();
                            return true;
                        }
                        Err(error) => self.message = error,
                    }
                }
                if self.tint_panel.has_pending() {
                    if !self.message.is_empty() { ui.label(&self.message); }
                    return false;
                }
                if let Some(result) = self.equipment.show_stored_paint(
                    ui,
                    save,
                    guid,
                    can_select,
                    &mut self.paint_panel,
                ) {
                    match result {
                        Ok(true) => {
                            self.message = "Packed paint change staged in the draft.".into();
                            return true;
                        }
                        Ok(false) => (),
                        Err(error) => self.message = error,
                    }
                }
                if let Some(result) = self
                    .equipment
                    .show_preset_import(ui, save, guid, can_select)
                {
                    match result {
                        Ok(()) => {
                            self.message = "Appearance preset staged in the draft.".into();
                            return true;
                        }
                        Err(error) => self.message = error,
                    }
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
            }
            if let Some(guid) = self.selected
                && self
                    .comparison
                    .show(ui, source_slot, save, &self.equipment, guid)
            {
                self.message = "Captured vehicle appearance staged in the draft.".into();
                return true;
            }
            if let Some(guid) = self.stock.show(ui, save, &self.cars, self.document) {
                self.selected = Some(guid);
                return true;
            }
            return false;
        };
        if ocean {
            ui.horizontal(|ui| {
                let heading = match self.mode {
                    Mode::Customize => "Respray",
                    Mode::Parts => "Parts & wheels",
                    Mode::Upgrades => "Performance",
                    Mode::Condition => "Plate & condition",
                    Mode::Replace => "Replace vehicle",
                    Mode::Inspect => "Equipment",
                };
                ui.label(egui::RichText::new(heading).font(crate::studio_ui::display(25.)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("Editing {}", car.title))
                                .size(13.)
                                .color(crate::studio_ui::ICE),
                        )
                        .truncate(),
                    );
                });
            });
            if !self.rail { ui.add_enabled_ui(can_select, |ui| {
                crate::ocean::tabs(
                    ui,
                    &mut self.mode,
                    [
                        (Mode::Customize, "Paint & tint"),
                        (Mode::Parts, "Parts & wheels"),
                        (Mode::Upgrades, "Performance"),
                        (Mode::Condition, "Plate & condition"),
                        (Mode::Replace, "Replace"),
                        (Mode::Inspect, "Inspect"),
                    ],
                );
            }); }
        } else {
            crate::studio_ui::accent_card(ui, crate::studio_ui::ICE, |ui| {
                if photo_in_list == Some(car.guid) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Editing {}", car.title))
                                .font(crate::studio_ui::display(22.)),
                        );
                        ui.colored_label(crate::studio_ui::ICE, car.record.plate());
                        ui.weak(format!("Spot {}", car.spot + 1));
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        let size = egui::vec2(ui.available_width().min(235.), 116.);
                        let has_photo = catalog::item_art(
                            ui,
                            "Vehicles",
                            &format!("{:08x}", car.model),
                            "",
                            size,
                        );
                        if !has_photo {
                            catalog::glyph_preview(ui, "Vehicles", egui::vec2(116., 80.));
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(&car.title)
                                    .font(crate::studio_ui::display(22.))
                                    .color(crate::studio_ui::WHITE),
                            );
                            ui.weak(format!("Parking spot {}", car.spot + 1));
                            ui.monospace(car.record.plate());
                            if has_photo {
                                ui.weak("Model reference photo");
                            }
                        });
                    });
                }
                ui.separator();
                ui.add_enabled_ui(can_select, |ui| {
                    crate::studio_ui::tabs(
                        ui,
                        &mut self.mode,
                        [
                            (Mode::Customize, "Paint & tint"),
                            (Mode::Parts, "Parts & wheels"),
                            (Mode::Upgrades, "Performance"),
                        (Mode::Condition, "Plate & condition"),
                            (Mode::Replace, "Replace"),
                            (Mode::Inspect, "Inspect"),
                        ],
                    );
                });
            });
            ui.add_space(4.);
        }
        if self.mode == Mode::Parts
            || (self.mode == Mode::Customize && self.paint_task == PaintTask::Records)
        {
            crate::model_view::show(
                ui,
                ("parked", car.guid),
                Some(self.manufacturer.preview(&self.paint_panel, &car.record)),
            );
        }
        if self.mode == Mode::Inspect {
            self.equipment.show(ui, car.guid);
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
            if self
                .comparison
                .show(ui, source_slot, save, &self.equipment, car.guid)
            {
                self.message = "Captured vehicle appearance staged in the draft.".into();
                return true;
            }
            return false;
        }
        if self.mode == Mode::Replace {
            if let Some(guid) = self.replacement.show_bound(ui, save, car, self.document) {
                self.selected = Some(guid);
                // A removed highest GUID may be reissued. Discard the stale row
                // before rebuilding the plate input for the replacement.
                self.cars.clear();
                self.plate_input.clear();
                self.part_panel = Default::default();
                self.mode = Mode::Customize;
                self.message = "Vehicle replaced in the draft.".into();
                return true;
            }
            return false;
        }
        if self.mode == Mode::Parts {
            part_edit =
                self.part_panel
                    .show(ui, save.revision(), car.guid, car.model, &car.record, &car.body, &mut self.pending_part);
        } else if self.mode == Mode::Customize {
            use PaintTask::*;
            #[cfg(feature = "ui-capture")]
            match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
                Ok("Body shop" | "Body review" | "Basic shop" | "Restore paint" | "Paint links" | "Restore layers" | "Replacement finish" | "Save history") => self.paint_task=Body,
                Ok("Tint" | "Tint presets" | "Film shop" | "Film review" | "Film setup" | "Glass mix" | "RSX shades" | "Mix repair" | "Glass profile" | "Profile setup" | "Pane sources" | "Pane experiment" | "Compact trial" | "Tuned film" | "Factory sets") => self.paint_task=Glass,
                Ok("Manufacturer" | "Respray colors" | "Respray finish" | "Glass recovery" | "Paint library" | "Garage donors" | "Glass library" | "Glass donors") => self.paint_task=Presets,
                Ok("Layer studio" | "Paint" | "New colors" | "Paint channels" | "Rim colors" | "Trim library" | "Trim preview" | "Cabin colors" | "Finishes") => self.paint_task=Layers,
                _ => {}
            }
            if !self.equipment.has_paint_studio(car.guid) && can_select {
                self.paint_task = Layers;
                ui.weak("Only recorded paint layers can be inspected for this vehicle.");
            } else {
                ui.add_enabled_ui(can_select, |ui| {
                    if ocean {
                        ui.spacing_mut().button_padding=egui::vec2(6.,4.);
                        ui.spacing_mut().item_spacing.x=4.;
                        ui.horizontal_wrapped(|ui|{
                            for (task,label,tip) in [(Studio,"Paint & glass studio","Combine color, finish and glass"),(Body,"Body shop","Body shop"),(Glass,"Window tint","Window tint"),(Layers,"Paint layers","Paint layers"),(Presets,"Factory","Factory & samples"),(Records,"3D","Saved values & 3D")]{
                                ui.selectable_value(&mut self.paint_task,task,egui::RichText::new(label).size(13.)).on_hover_text(tip);
                            }
                        });
                    }else{
                    crate::studio_ui::tabs(ui, &mut self.paint_task, [
                        (Studio, "Paint & glass studio"), (Body, "Body shop"), (Glass, "Window tint"),
                        (Layers, "Paint layers"), (Presets, "Factory & samples"), (Records, "Saved values & 3D")
                    ]);
                    }
                });
            }
            let task = self.paint_task;
            if task==Records {
                self.equipment.show_appearance(ui, car.guid);
            }
            if matches!(task, Studio | Body | Presets)
                && let Some(result) = self.manufacturer.show(ui, save, &self.equipment, car.guid, can_select,source, Some(task)) {
                match result {
                    Ok(()) => { self.message = "Manufacturer appearance applied to the draft.".into(); return true; }
                    Err(e) => self.message = e,
                }
            }
            if self.manufacturer.has_pending() {
                if !self.message.is_empty() { ui.label(&self.message); }
                return false;
            }
            if task==Layers && let Some(edit) = ui
                .push_id(car.guid, |ui| {
                    self.paint_panel.show(
                        ui,
                        &car.record,
                        can_select,
                        self.equipment.roof_without_item(car.guid),
                        self.equipment.shop_paint(car.guid),
                        (&self.equipment,car.guid),
                    )
                })
                .inner
            {
                match apply(save, car, Change::PackedPaint(edit)) {
                    Ok(true) => {
                        self.message = "Packed paint change staged in the draft.".into();
                        return true;
                    }
                    Ok(false) => {}
                    Err(error) => self.message = error,
                }
            }
            if matches!(task, Glass | Records) && let Some(result) = self
                .equipment
                .show_tint_picker(ui, save, car.guid, can_select, &mut self.tint_panel, Some(task))
            {
                match result {
                    Ok(()) => {
                        self.message = "Vehicle appearance staged in the draft.".into();
                        return true;
                    }
                    Err(error) => self.message = error,
                }
            }
            if self.tint_panel.has_pending() {
                if !self.message.is_empty() { ui.label(&self.message); }
                return false;
            }
            if task==Presets && let Some(result) = self
                .equipment
                .show_preset_import(ui, save, car.guid, can_select)
            {
                match result {
                    Ok(()) => {
                        self.message = "Appearance preset staged in the draft.".into();
                        return true;
                    }
                    Err(error) => self.message = error,
                }
            }
        } else if self.mode == Mode::Condition {
            crate::studio_ui::group(ui, "License plate", |ui| {
                let fixed = car.record.words().into_iter().any(is_fixed_plate_id);
                if fixed {
                    ui.weak("This car has a fixed plate override. Applying a custom plate removes it.");
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(
                        self.pending_part.is_none() && editable_plate(&car.record),
                        egui::TextEdit::singleline(&mut self.plate_input)
                            .char_limit(8)
                            .desired_width(128.0),
                    );
                    let changed = self.plate_input != car.record.plate();
                    let valid = plate_code(&self.plate_input).is_ok();
                    want_plate = ui
                        .add_enabled(
                            self.pending_part.is_none() && editable_plate(&car.record) && valid && (changed || fixed),
                            egui::Button::new("Apply plate"),
                        )
                        .clicked();
                    if changed && ui.button("Discard plate edit").clicked() {
                        self.plate_input = car.record.plate();
                    }
                });
                if editable_plate(&car.record) {
                    match plate_code(&self.plate_input) {
                        Ok(_) => {}
                        Err(_) => {
                            ui.weak("Use 1–3 letters or digits on the left and exactly 3 on the right, e.g. VC1 305.");
                        }
                    }
                }
            });
            crate::studio_ui::group(ui, "Condition", |ui| {
                if self.condition.show(ui, save, &car.record, car.guid) {
                    changed_condition = true;
                }
            });
            match car.tracker {
                tracker::Tracker::Removable { name, .. } => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(name);
                        remove_tracker = ui
                            .add_enabled(can_select, egui::Button::new("Remove tracker"))
                            .clicked();
                    });
                }
                tracker::Tracker::Unsupported => {
                    ui.weak("Tracker layout available for inspection only.");
                }
                tracker::Tracker::Absent => {}
            }
        } else {
            power::show(ui, car.name, car.model, &car.record.words());
            crate::studio_ui::group(ui, "Quick upgrades", |ui| {
                if body::definitions(car.model)
                    .iter()
                    .any(|def| matches!(def.suffix(), "engine" | "transmission" | "boost"))
                    && ui
                        .add_enabled(
                            can_select,
                            egui::Button::new("Engine, transmission and boost…"),
                        )
                        .clicked()
                {
                    self.part_panel.open_performance();
                    self.mode = Mode::Parts;
                }
                let columns = if ui.available_width() >= 535. { 3 } else { 1 };
                for (row, upgrades) in UPGRADES.chunks(columns).enumerate() {
                    ui.columns(columns, |cols| {
                        for (col, (ui, (title, _, _, _))) in
                            cols.iter_mut().zip(upgrades).enumerate()
                        {
                            let index = row * columns + col;
                            let label =
                                ["Fit turbo kit", "Upgrade to Level 3", "Add nitrous kit"][index];
                            let status = car.parts[index];
                            egui::Frame::new()
                                .fill(crate::studio_ui::BG)
                                .corner_radius(7)
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.strong(*title);
                                    if let Some(effect) = power::describe(car.model, UPGRADES[index].3) {
                                        ui.label(egui::RichText::new(effect).size(12.5).color(crate::studio_ui::ICE));
                                    }
                                    match status {
                                        Part::Installed => {
                                            ui.colored_label(
                                                crate::studio_ui::ICE,
                                                if index == 1 {
                                                    "Level 3"
                                                } else {
                                                    "Kit recorded"
                                                },
                                            );
                                        }
                                        Part::Conflict => {
                                            ui.colored_label(
                                                crate::studio_ui::AMBER,
                                                "Occupied by a different item",
                                            );
                                        }
                                        Part::Available | Part::InventoryOnly | Part::Replace(_,_) => {
                                            ui.weak(status.description());
                                            let button = match status {
                                                Part::InventoryOnly => "Apply existing upgrade",
                                                Part::Replace(_,_) if index==2 => "Replace with nitrous",
                                                _ => label,
                                            };
                                            if ui
                                                .add_enabled(
                                                    self.pending_part.is_none()
                                                        && self.plate_input == car.record.plate(),
                                                    egui::Button::new(button).wrap(),
                                                )
                                                .clicked()
                                            {
                                                self.pending_part =
                                                    Some(PartEdit::Performance(index));
                                            }
                                        }
                                    }
                                });
                        }
                    });
                }
                if let Some(PartEdit::Performance(index)) = self.pending_part {
                    let (title, _, _, _) = UPGRADES[index];
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(crate::studio_ui::PINK, title);
                        ui.label(format!(
                            "{} → {}",
                            car.parts[index].description(),
                            ["Turbo kit","Transmission Upgrade Level 3","Nitrous Boost"][index]
                        ));
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(crate::studio_ui::primary("Apply upgrade to draft"))
                            .clicked()
                        {
                            part_edit = self.pending_part;
                        }
                        if ui.button("Discard upgrade").clicked() {
                            self.pending_part = None;
                        }
                    });
                }
            });
        }
        let action = if want_plate {
            Some(Change::Plate(&self.plate_input))
        } else if remove_tracker {
            Some(Change::RemoveTracker)
        } else {
            part_edit.and_then(|edit| match edit {
                PartEdit::Body(index, word) => Some(Change::Body(index, word)),
                PartEdit::Performance(index) => Some(Change::Upgrade(index)),
                PartEdit::SharedConfirmed(proof) => Some(Change::SharedLivery(proof)),
                PartEdit::ObservedConfirmed(proof) => Some(Change::ObservedBody(proof)),
                PartEdit::SharedProposal(_) | PartEdit::ObservedProposal(_) => None,
            })
        };
        let mut changed = changed_condition;
        if let Some(action) = action.filter(|_| !changed_condition) {
            match apply(save, car, action) {
                Ok(true) => {
                    self.pending_part = None;
                    self.message = "Staged on this parked vehicle.".into();
                    // Refresh the canonical plate from the new save revision on the next frame.
                    self.plate_input = car.record.plate();
                    changed = true;
                }
                Ok(false) => {
                    self.pending_part = None;
                    self.plate_input = car.record.plate();
                    self.message = "Already set.".into();
                }
                Err(e) => self.message = e,
            }
        }
        if !self.message.is_empty() {
            ui.label(egui::RichText::new(&self.message).color(crate::studio_ui::ICE));
        }
        if !changed && !self.has_pending() && self.mode == Mode::Customize {
            ui.separator();
            if let Some(guid) = self.stock.show(ui, save, &self.cars, self.document) {
                self.selected = Some(guid);
                self.part_panel = Default::default();
                self.message = if self.stock.added_composed() { "Composed vehicle staged in its parking space." }
                    else { "Stock vehicle staged in its parking space." }.into();
                return true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const SYNTHETIC: &[u8] = include_bytes!("../fixtures/garage-story.jsav");

    #[test]
    fn extended_vehicle_fields_survive_a_part_array_resize() {
        let (mut save, cars) = sample();
        let mut record = cars[0].record.clone();
        let tag = [5u32, 4, 1, 0x3f800000]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        let start = 42 + 4 * record.word_count;
        record.raw.splice(start..start, tag.iter().copied());
        record.plate_at += tag.len();
        let len = record.raw.len() as u32;
        record.raw[..4].copy_from_slice(&len.to_le_bytes());
        record.write(&mut save).unwrap();
        let selected = garage(&save).unwrap().1.remove(0);
        assert!(!selected.record.plate_only_layout());
        let old_plate = selected.record.plate();
        assert!(apply(&mut save, &selected, Change::Body(0, Some(0x3cda748b))).unwrap());
        let updated = garage(&Save::load(&save.bytes()).unwrap())
            .unwrap()
            .1
            .remove(0);
        let start = 42 + 4 * updated.record.word_count;
        assert_eq!(
            &updated.record.raw[start..start + tag.len()],
            tag.as_slice()
        );
        assert_eq!(updated.record.plate(), old_plate);
    }

    fn sample() -> (Save, Vec<Car>) {
        let save = Save::load(SYNTHETIC).unwrap();
        let cars = garage(&save).unwrap().1;
        assert_eq!(cars.len(), 2);
        assert_eq!(cars[0].record.plate(), "VC2  146");
        assert_eq!(cars[1].record.plate(), "TL7  382");
        (save, cars)
    }

    fn assert_fixture_edit(save: &Save, name: &str) {
        static DIGESTS: OnceLock<HashMap<String, String>> = OnceLock::new();
        let digests = DIGESTS.get_or_init(|| serde_json::from_str(include_str!(
            "../fixtures/garage-edit-digests.json"
        )).unwrap());
        assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), digests[name]);
    }

    #[test]
    fn plate_edits_only_the_selected_vehicle_and_matches_authored_bytes() {
        let (mut save, cars) = sample();
        let inv = save.section_bytes(INV).unwrap().to_vec();
        assert!(apply(&mut save, &cars[0], Change::Plate("VI 321")).unwrap());
        let after = garage(&save).unwrap().1;
        assert_eq!(after[1].record.raw, cars[1].record.raw);
        assert_eq!(after[0].record.plate(), "VI   321");
        assert_eq!(save.section_bytes(INV).unwrap(), inv);
        assert_fixture_edit(&save, "plate");
        let stage = save.bytes();
        assert!(apply(&mut save, &cars[0], Change::Plate("HI 123")).is_err());
        assert_eq!(save.bytes(), stage);
    }

    #[test]
    fn a_custom_plate_clears_the_override_even_if_the_text_already_matches() {
        let (mut save, cars) = sample();
        let mut record = cars[0].record.clone();
        record.install(0x8ef0e7d4).unwrap();
        record.write(&mut save).unwrap();
        let selected = garage(&save).unwrap().1.remove(0);
        let inv = save.section_bytes(INV).unwrap().to_vec();
        assert!(apply(&mut save, &selected, Change::Plate("VC2 146")).unwrap());
        let reopened = Save::load(&save.bytes()).unwrap();
        let after = garage(&reopened).unwrap().1;
        assert_eq!(after[0].record.raw, cars[0].record.raw);
        assert_eq!(after[1].record.raw, cars[1].record.raw);
        assert_eq!(reopened.section_bytes(INV).unwrap(), inv);
    }

    #[test]
    fn each_upgrade_matches_authored_bytes_and_leaves_other_car_intact() {
        for (i, edit) in ["turbo", "transmission", "nitrous"].into_iter().enumerate() {
            let (mut save, cars) = sample();
            let initial = save.clone();
            assert!(apply(&mut save, &cars[0], Change::Upgrade(i)).unwrap());
            let (inv, after) = garage(&save).unwrap();
            assert_eq!(after[1].parts, cars[1].parts);
            assert_eq!(after[1].record.raw, cars[1].record.raw);
            assert_eq!(after[0].record.plate(), cars[0].record.plate());
            assert_eq!(after[0].parts[i], Part::Installed);
            assert!(
                inv.rows
                    .values()
                    .any(|r| r.parent == cars[0].guid && r.item == UPGRADES[i].2)
            );
            assert!(!apply(&mut save, &after[0], Change::Upgrade(i)).unwrap());
            for key in [0x0635cbd9, 0x6296c122] {
                assert_eq!(initial.section_bytes(key), save.section_bytes(key));
            }
            assert_fixture_edit(&save, edit);
        }
    }

    #[test]
    fn body_and_livery_round_trip_match_authored_bytes() {
        let (mut save, cars) = sample();
        let sibling = &cars[1];
        // The livery is record-only. The bumper adds, replaces, then removes a shop row.
        for (label, word, edit) in [
            ("Livery", Some(0x13ae22db), "livery"),
            ("Front bumper", Some(0x3cda748b), "livery_single_bar"),
            ("Front bumper", Some(0x67dde3d2), "livery_double_bar"),
            ("Front bumper", None, "livery"),
        ] {
            let car = garage(&save).unwrap().1.remove(0);
            let index = body::definitions(car.model)
                .iter()
                .position(|d| d.label() == label)
                .unwrap();
            assert!(apply(&mut save, &car, Change::Body(index, word)).unwrap());
            assert_fixture_edit(&save, edit);
            let reopened = Save::load(&save.bytes()).unwrap();
            let (_, after) = garage(&reopened).unwrap();
            assert_eq!(sibling.record.raw, after[1].record.raw);
            assert_eq!(sibling.body, after[1].body);
            assert!(!apply(&mut save, &after[0], Change::Body(index, word)).unwrap());
        }
    }

    #[test]
    fn body_choices_reject_wrong_models_ambiguous_words_and_stale_selections() {
        let (mut save, cars) = sample();
        let first = &cars[0];
        let original = save.bytes();
        assert!(apply(&mut save, first, Change::Body(0, Some(0x0d0ac7e7))).is_err());
        assert!(apply(&mut save, first, Change::Body(0, Some(0xbcd8a25f))).is_err());
        assert_eq!(save.bytes(), original);
        let mut record = first.record.clone();
        for word in [0x3cda748b, 0x67dde3d2] {
            record.install(word).unwrap();
        }
        record.write(&mut save).unwrap();
        let car = garage(&save).unwrap().1.remove(0);
        assert!(car.body[0].locked);
        let before = save.bytes();
        assert!(apply(&mut save, first, Change::Body(0, None)).is_err());
        assert!(apply(&mut save, &car, Change::Body(0, None)).is_err());
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn clearing_a_part_before_another_cars_item_preserves_its_identity() {
        let (mut save, rows) = sample();
        assert!(apply(&mut save, &rows[0], Change::Body(0, Some(0x3cda748b))).unwrap());
        let rows = garage(&save).unwrap().1;
        assert!(apply(&mut save, &rows[1], Change::Body(0, Some(0x0d0ac7e7))).unwrap());
        let (before, rows) = garage(&save).unwrap();
        assert!(apply(&mut save, &rows[0], Change::Body(0, None)).unwrap());
        let (after, cars) = garage(&save).unwrap();
        assert_eq!(before.rows.len(), after.rows.len() + 1);
        for row in after.rows.values() {
            let old = &before.rows[&row.guid];
            assert_eq!(
                (old.parent, old.item, old.slot),
                (row.parent, row.item, row.slot)
            );
        }
        assert_eq!(rows[1].body, cars[1].body);
        assert_eq!(rows[1].record.raw, cars[1].record.raw);
    }

    #[test]
    fn crowded_garage_picker_leaves_the_detail_panel_near_the_top() {
        let (mut save, source) = sample();
        let cars: Vec<_> = (0..40)
            .map(|index| {
                let mut car = source[index % 2].clone();
                car.guid = (index + 1) as u64;
                car.title = format!("Crowded garage vehicle with a long name {index}");
                car
            })
            .collect();
        for (width, mode) in [(880.0, Mode::Upgrades), (1150.0, Mode::Upgrades), (880.0, Mode::Condition), (1150.0, Mode::Condition)] {
            let mut panel = GaragePanel {
                cars: cars.clone(),
                mode,
                revision: save.revision(),
                selected: Some(cars[39].guid),
                plate_input: cars[39].record.plate(),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            crate::studio_ui::configure(&ctx);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 640.0),
                )),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::SidePanel::left("sidebar")
                    .exact_width(185.0)
                    .show(ctx, |_| {});
                egui::CentralPanel::default().show(ctx, |ui| {
                    let max = ui.max_rect();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            assert!(!panel.show(ui, &mut save));
                            assert!(ui.min_rect().max.x <= max.max.x + 1.);
                        });
                });
            });
            assert_eq!(panel.selected, Some(cars[39].guid));
            let visible: HashMap<_, _> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::epaint::Shape::Text(text) = &shape.shape
                        && shape.clip_rect.contains(text.pos)
                    {
                        return Some((text.galley.text().to_owned(), text.pos));
                    }
                    None
                })
                .collect();
            let count = if width < 1_000. {
                "40 of 40 parked"
            } else {
                "Parked vehicles · 40"
            };
            assert!(visible[count].y < 50.);
            if width >= 1_000. {
                assert!(visible.contains_key(&cars[3].title));
            }
            let heading = if width < 1_000. { cars[39].title.clone() } else { format!("Editing {}", cars[39].title) };
            assert!(visible[&heading].y < 160.);
            // The first control of each tab stays on the first screen.
            let first = if mode == Mode::Condition { "License plate" } else { "Speed" };
            assert!(visible[first].y < 420., "{first} at {width}");
        }
    }

    #[test]
    fn rejects_shared_or_corrupt_records_and_invalid_plate_text() {
        let (mut save, cars) = sample();
        save.patch_section(
            INV,
            &[(
                &format!("{INVENTORIES}/0/{}/{KEY}/$data/1", LISTS[1]),
                json!(cars[0].key),
            )],
        )
        .unwrap();
        assert!(garage(&save).unwrap().1.is_empty());
        let stage = save.bytes();
        assert!(apply(&mut save, &cars[0], Change::Upgrade(0)).is_err());
        assert_eq!(save.bytes(), stage);
        let (mut save, cars) = sample();
        save.patch_section(VEH, &[(&format!("{RECORDS}/0/{CRC}"), json!(0))])
            .unwrap();
        assert_eq!(garage(&save).unwrap().1.len(), 1);
        assert!(apply(&mut save, &cars[0], Change::Plate("VI1 321")).is_err());
        for v in ["", "-", "V!123", "x Y", "VI 123 ", "V12345A", "LOOMIRR"] {
            assert!(plate_code(v).is_err());
        }
    }
}
/// Parked cars, their fitted engine and the engine choices that can be applied.
#[cfg(test)]
pub(crate) fn rehearse_engines(save: &Save) -> Vec<(String, String, Vec<String>)> {
    let cars = garage(save).unwrap().1;
    cars.iter().filter_map(|c| {
        let (i, def) = body::definitions(c.model).iter().enumerate().find(|(_, d)| d.suffix() == "engine")?;
        let name = |w: u32| body::word_name(w).unwrap_or("unnamed").to_owned();
        let now = c.body[i].word.map_or("stock".into(), name);
        let works = def.options.iter().filter(|w| {
            let mut trial = save.clone();
            apply(&mut trial, c, Change::Body(i, Some(**w))).unwrap_or(false) && Save::load(&trial.bytes()).is_ok()
        }).map(|w| name(*w)).collect();
        Some((format!("{} {}", c.title, c.record.plate()), format!("{now}{}", if c.body[i].locked { " locked" } else { "" }), works))
    }).collect()
}
/// Cars listed under Elsewhere that need a repair: title, plate and place.
#[cfg(test)]
pub(crate) fn rehearse_elsewhere(save: &Save) -> Vec<(String, String, &'static str)> {
    let (inv, cars) = garage(save).unwrap();
    let seen = equipment::Overview::read(save, &inv, &cars).unwrap();
    let ids: Vec<_> = seen.inventory_cards(None).map(|c| c.id).collect();
    ids.into_iter().filter_map(|g| {
        let car = seen.stored_car(g)?;
        let worn = condition::Condition::read(&car.record().raw).is_some_and(|c| !c.spotless());
        worn.then(|| (seen.title(g).unwrap(), car.record().plate(), car.location()))
    }).collect()
}
/// Parked cars, and how many can take a turbo.
#[cfg(test)]
pub(crate) fn rehearse_counts(save: &Save) -> (usize, usize) {
    let cars = garage(save).unwrap().1;
    (cars.len(), cars.iter().filter(|c| matches!(c.parts[0], Part::Available)).count())
}
/// Repairs the first damaged car under Elsewhere.
#[cfg(test)]
pub(crate) fn rehearse_repair_elsewhere(save: &mut Save) -> Result<bool, String> {
    let (inv, cars) = garage(save)?;
    let seen = equipment::Overview::read(save, &inv, &cars)?;
    let ids: Vec<_> = seen.inventory_cards(None).map(|c| c.id).collect();
    for guid in ids {
        let Some(car) = seen.stored_car(guid) else { continue };
        if condition::Condition::read(&car.record().raw).is_some_and(|c| !c.spotless()) {
            return condition::repair(save, car.record(), guid);
        }
    }
    Ok(false)
}
/// Engine stage 4 on the first parked car that can take it.
#[cfg(test)]
pub(crate) fn rehearse_engine(save: &mut Save) -> Result<bool, String> {
    for car in garage(save)?.1 {
        let Some((i, def)) = body::definitions(car.model).iter().enumerate().find(|(_, d)| d.suffix() == "engine") else { continue };
        let stage4 = def.options.iter().copied().find(|w| body::word_name(*w) == Some("Engine Upgrade Stage 4"));
        if let Some(word) = stage4.filter(|w| car.body[i].word != Some(*w) && !car.body[i].locked) {
            return apply(save, &car, Change::Body(i, Some(word)));
        }
    }
    Ok(false)
}
#[cfg(test)]
pub(crate) fn rehearse_turbo(save: &mut Save) -> Result<bool, String> {
    let cars = garage(save)?.1;
    let Some(car) = cars.iter().find(|c| matches!(c.parts[0], Part::Available)) else { return Ok(false) };
    apply(save, car, Change::Upgrade(0))
}

#[cfg(all(test, feature = "private-comparison-tests"))]
#[test]
fn removing_a_factory_only_wrap_takes_out_that_one_record() {
    const DESIGN: u32 = 0x538bb369;
    let mut save = Save::load(&rsx_mix_sample()).unwrap();
    let find = |save: &Save| garage(save).unwrap().1.into_iter().find(|c| c.name == "italirsx").unwrap();
    let mut car = find(&save);
    let at = body::definitions(car.model).iter().position(|d| d.wraps()).unwrap();
    let mut words: Vec<u32> = car.record.words().into_iter().filter(|w| Some(*w) != car.body[at].word).collect();
    words.insert(words.len() / 2, DESIGN);
    car.record.set_words(&words).unwrap();
    car.record.write(&mut save).unwrap();
    let before = save.bytes();
    let car = find(&save);
    assert_eq!(car.body[at].word, Some(DESIGN));
    assert!(!car.body[at].locked);
    assert!(apply(&mut save, &car, Change::Body(at, None)).unwrap());
    let after = find(&Save::load(&save.bytes()).unwrap());
    assert_eq!(after.body[at].word, None);
    assert_eq!(after.record.words(), words.iter().copied().filter(|w| *w != DESIGN).collect::<Vec<_>>());
    // It can't be put back from the menu, and a car that doesn't have it can't gain it.
    let clean = save.bytes();
    let now = find(&save);
    assert!(apply(&mut save, &now, Change::Body(at, Some(DESIGN))).is_err());
    assert_eq!(save.bytes(), clean);
    assert_ne!(before, clean);
}
