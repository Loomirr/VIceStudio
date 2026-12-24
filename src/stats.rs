//! VIce story counter directory. Historical format and total-linking research credited in NOTICE.
use crate::save::{Save, game_hash};
use eframe::egui;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    sync::OnceLock,
};

const SECTION: u32 = 0x0635cbd9;
const GROUPS: [(&str, &str); 9] = [
    ("$0x085ee24c", "int32"),
    ("$0x0d49085d", "float"),
    ("$0x77096582", "bool"),
    ("$0x21b27639", "bool"),
    ("$0x456ae73c", "u8"),
    ("$0xa17a2c2b", "int16"),
    ("$0x40ee3695", "u32"),
    ("$0x97232209", "int64"),
    ("$0x35e4daa8", "int64"),
];
const OWNERS: [&str; 3] = ["story000", "charlucia", "charjason"];
const FILTERS: [&str; 5] = ["All owners", "Story", "Lucia", "Jason", "Other"];

#[derive(Deserialize, Default)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(deny_unknown_fields)]
struct Names {
    #[serde(default)]
    bases: HashMap<u32, String>,
    qualifiers: HashMap<u32, String>,
    owners: HashMap<u32, String>,
    game: HashMap<String, String>,
    #[serde(default)]
    menu_access: std::collections::HashSet<String>,
    #[serde(default)]
    featured: HashMap<String, (String, String, String, Option<u64>)>,
    #[serde(default, skip_serializing)]
    model_titles: HashMap<u32, String>,
    #[serde(default, skip_serializing)]
    search_game: HashMap<String, String>,
    #[serde(default, skip_serializing)]
    search_owners: HashMap<u32, String>,
    #[serde(default, skip_serializing)]
    search_qualifiers: HashMap<u32, String>,
}

impl Names {
    // A localized caption is display evidence only. Keep the write policy separate.
    fn permits(&self, base: u32, identity: &str) -> bool {
        self.bases.contains_key(&base)
            || self.menu_access.contains(identity)
            || self.featured.contains_key(identity)
    }

    fn detail_name(&self, id: u32) -> Option<&str> {
        self.model_titles.get(&id).or_else(|| self.qualifiers.get(&id)).map(String::as_str)
    }
    fn add_aliases(&self, text: &mut String, identity: &str, qualifier: u32, owner: u32) {
        for name in [
            self.search_game.get(identity),
            self.search_qualifiers.get(&qualifier),
            self.search_owners.get(&owner),
        ].into_iter().flatten() {
            text.push(' ');
            text.push_str(name);
        }
    }
}
fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/stat-dictionary.json"))
            .expect("native statistics dictionary")
    })
}

#[test]
fn previous_stat_permissions_and_limits_are_intact() {
    use sha2::{Digest, Sha256};
    let data = names();
    assert_eq!(data.bases.len(), 340);
    for (key, name) in &data.bases {
        assert_eq!(game_hash(name), *key);
    }
    let mut ids: Vec<_> = data.bases.keys().copied().collect();
    ids.sort_unstable();
    let bases: Vec<_> = ids.iter().map(u32::to_string).collect();
    let mut limited: Vec<_> = data.menu_access.iter().collect();
    limited.sort_unstable();
    assert_eq!(limited.len(), 30);
    assert!(limited.iter().all(|k| data.game.contains_key(*k)));
    let mut value = serde_json::to_value((bases, limited, &data.featured)).unwrap();
    value.sort_all_objects();
    let hash = Sha256::digest(serde_json::to_vec(&value).unwrap());
    assert_eq!(format!("{hash:x}"), "f284e6088126c512d1969ab39743028e16c364c5d380a3a42e817279d5c5c4d3");
}

#[test]
fn descriptive_menu_labels_do_not_grant_writes() {
    let data = names();
    let base = game_hash("crimecountlifetime");
    let story = game_hash("story000");
    let id = |name| format!("{base}:{}:{story}", game_hash(name));
    assert!(data.game.contains_key(&id("partnerdecoy")));
    assert!(!data.permits(base, &id("partnerdecoy")));
    assert!(data.permits(base, &id("totalreported")));
    assert!(!data.permits(base, &format!("{base}:0:{story}")));
    for (key, venue) in [
        (0x3ccdd7c7, "Penthouse"),
        (0x02ee1e5a, "Jacob's Tavern"),
        (0x6a0a7d57, "Tiki Touchdown"),
    ] {
        assert_eq!(data.qualifiers[&key], format!("Pool - {venue}"));
    }
}

#[test]
#[ignore = "Compare an external baseline dictionary and one private manual copy in memory."]
fn local_stat_access_and_edit_plans() {
    let input = |key| std::fs::read(std::env::var_os(key).unwrap()).unwrap();
    let mut previous: Names = serde_json::from_slice(&input("VICE_STAT_BASELINE")).unwrap();
    previous.menu_access = previous.game.keys().cloned().collect();
    let save = Save::load(&input("VICE_STAT_CONTROL")).unwrap();
    let original = save.bytes();
    let before = Table::read_using(&save, &previous).unwrap();
    let after = Table::read(&save).unwrap();
    assert_eq!(before.rows.len(), after.rows.len());
    assert_eq!(before.categories, after.categories);
    let mut categories = std::collections::BTreeSet::new();
    let mut plans = 0;
    let mut changed = 0;
    for (index, (a, b)) in before.rows.iter().zip(&after.rows).enumerate() {
        assert_eq!(a.key, b.key);
        assert_eq!((&a.category, &a.unit, a.locked, a.cap), (&b.category, &b.unit, b.locked, b.cap));
        assert!(a.value == b.value && a.span == b.span);
        let sample = match b.value {
            Scalar::Flag(v) => Scalar::Flag(!v),
            Scalar::Int(v) => Scalar::Int(if v == 1 { 0 } else { 1 }),
            Scalar::Float(v) => Scalar::Float(if v == 1.0 { 0.0 } else { 1.0 }),
        };
        let old_plan = before.plan(index, sample);
        let new_plan = after.plan(index, sample);
        assert!(old_plan == new_plan, "Changed plan at row {index}");
        plans += 1;
        if let Some(max) = b.cap {
            let over = match b.value {
                Scalar::Float(_) => Scalar::Float((max + 1) as f64),
                _ => Scalar::Int((max + 1) as i64),
            };
            assert!(before.plan(index, over).is_err() && after.plan(index, over).is_err());
        }
        if new_plan.is_ok() && categories.insert(b.category.clone()) {
            let mut left = save.clone();
            let mut right = save.clone();
            let rev = save.revision();
            let text = sample.token();
            let l = before.apply(&mut left, rev, index, &text).unwrap();
            let r = after.apply(&mut right, rev, index, &text).unwrap();
            assert_eq!(l, r);
            assert!(r > 0 && left.bytes() == right.bytes());
            let reread = Save::load(&right.bytes()).unwrap();
            assert!(Table::read(&reread).unwrap().rows[index].value == sample);
            changed += 1;
        }
    }
    assert!(original == save.bytes());
    assert!(plans >= 23_760 && changed >= 7);
    println!("{plans} plans compared, {changed} category edits reopened byte-identically");
}

#[test]
fn native_context_adds_location_and_objective_without_expanding_scope() {
    let data = names();
    let mut terms = String::new();
    data.add_aliases(&mut terms, "", 843_149_652, 0);
    assert!(terms.contains("Grayson Rail Tunnel"));
    assert!(terms.contains("Land the jump over a train"));
    assert!(data.search_qualifiers[&game_hash("hermes_base_spec")].contains("hermes"));
    // A valid map marker by itself must never create a counter.
    assert!(!data.qualifiers.contains_key(&1_622_357_461));
    assert!(!data.search_qualifiers.contains_key(&1_622_357_461));
}

#[test]
fn contextual_stat_names_recover_the_same_ordered_sightings_and_activities() {
    let bundled: Names = serde_json::from_str(include_str!("../assets/stat-dictionary.json")).unwrap();
    assert_eq!(bundled.qualifiers.len(), 3743);
    for (label, count) in [
        ("Race", 41),
        ("Golf hole", 18),
        ("Meditation spot", 18),
        ("Tenebrae arcade game", 33),
    ] {
        assert_eq!(bundled.qualifiers.values().filter(|v| v.as_str() == label).count(), count);
    }
    assert_eq!(bundled.qualifiers[&269_780_300], "Shadow Creature Sighting 1 (Tenebrae Lux)");
    for n in 1..=20 {
        let label = format!("Shadow Creature Sighting {n} (Tenebrae Lux)");
        assert_eq!(bundled.qualifiers.values().filter(|v| **v == label).count(), 1);
    }
}

#[test]
fn related_menu_labels_keep_their_character_and_story_scope() {
    let bundled: Names = serde_json::from_str(include_str!("../assets/stat-dictionary.json")).unwrap();
    assert_eq!(bundled.game.len(), 1509);
    assert_eq!(bundled.owners.len(), 236);
    let key = |base, item, owner| format!("{}:{}:{}", game_hash(base), game_hash(item), game_hash(owner));
    for (who, expected) in [("charjason", "AIRCRAFT (Jason)"), ("charlucia", "AIRCRAFT (Lucia)"), ("story000", "AIRCRAFT")] {
        let id = key("favoriteid", "aircraft", who);
        assert_eq!(bundled.game[&id], expected);
        assert_eq!(bundled.search_game[&id], "Favorites");
    }
    let story = key("totalprogressmade", "wainklocations", "story000");
    assert_eq!(bundled.game[&story], "WAiNK LOCATIONS SCANNED");
    assert_eq!(bundled.search_game[&story], "100% Completion");
    assert!(!bundled.search_game.contains_key(&key("totalprogressmade", "wainklocations", "charlucia")));
    // The menu has an additional category that did not exist in this editor.
    let extra = key("totalprogressmade", "musicmixsets", "story000");
    assert!(!names().game.contains_key(&extra));
    assert!(!names().search_game.contains_key(&extra));
}

#[test]
fn stat_menu_captions_and_vehicle_names_follow_exact_keys() {
    let native: Names = serde_json::from_str(include_str!("../assets/stat-dictionary.json")).unwrap();
    let key = |base, item| format!("{}:{}:{}", game_hash(base), game_hash(item), game_hash("story000"));
    assert_eq!(native.game[&key("timetraveling", "jet2_base_spec")], "BOTTCHER 015A: TIME FLOWN");
    assert_eq!(native.game[&key("timetraveling", "airgator_base_spec")], "AIRGATOR AIRBOAT 09: TIME DRIVEN");
    assert_eq!(native.game[&key("totalprogressmade", "huntingsetscompleted")],
        "BRET'S TARGET DECKS | BRET VOGEL: TARGET DECKS COMPLETED");
    assert_eq!(native.qualifiers[&game_hash("beachslidingpuzzle2")], "beachslidingpuzzle2");
    assert_eq!(native.qualifiers[&game_hash("staminamax")], "staminamax");
    assert_eq!(native.model_titles.len(), 4);
    for (model, title) in [
        ("lasso", "'90 WILLARD LASSO"),
        ("yakuruna", "CALDER YAKURUNA"),
        ("ambulance", "DECLASSE AMBULANCE"),
        ("ambulance2", "INTERSTATE AMBULANCE"),
    ] {
        let spec = format!("{model}_base_spec");
        let id = game_hash(&spec);
        assert_eq!(qualifier_name(id), Some(title));
        assert!(names().qualifiers.contains_key(&id));
        assert!(names().search_qualifiers[&id].contains(&spec));
    }
    assert_eq!(names().featured.len(), 245);
}

#[test]
fn alternative_stat_terms_are_search_only() {
    let data = names();
    assert_eq!(data.search_game.len(), 593);
    assert_eq!(data.search_owners.len(), 171);
    assert_eq!(data.search_qualifiers.len(), 1913);
    for (id, word) in &data.search_qualifiers {
        assert!(data.qualifiers.contains_key(id));
        let mut text = String::new();
        data.add_aliases(&mut text, "", *id, 0);
        assert!(text.contains(word));
    }
    assert!(data.search_owners.keys().all(|k| data.owners.contains_key(k)));
    assert!(data.search_game.keys().all(|k| data.game.contains_key(k)));
}

pub(crate) fn qualifier_name(hash: u32) -> Option<&'static str> {
    names().detail_name(hash)
}

fn label(dictionary: &HashMap<u32, String>, hash: u32) -> String {
    dictionary
        .get(&hash)
        .cloned()
        .unwrap_or_else(|| format!("0x{hash:08X}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scalar {
    Int(i64),
    Float(f64),
    Flag(bool),
}
impl Scalar {
    fn parse(kind: &str, text: &str) -> Result<Self, String> {
        let text = text.trim();
        match kind {
            "bool" => match text {
                "true" | "1" => Ok(Self::Flag(true)),
                "false" | "0" => Ok(Self::Flag(false)),
                _ => Err("Choose true or false.".into()),
            },
            "float" => {
                let v: f64 = text.parse().map_err(|_| "Enter a decimal number.")?;
                if !(0.0..=1e12).contains(&v) {
                    return Err("Enter a finite number from 0 through 1 trillion.".into());
                }
                // Quantize before checking dependent totals or comparing the verified token.
                Ok(Self::Float(
                    format!("{v:.6}")
                        .parse()
                        .map_err(|_| "Invalid decimal value.")?,
                ))
            }
            _ => {
                let max = match kind {
                    "u8" => 127,
                    "int16" => i16::MAX.into(),
                    "u32" => u32::MAX.into(),
                    "int32" => i32::MAX.into(),
                    "int64" => i64::MAX,
                    _ => return Err("Unsupported stat type.".into()),
                };
                let v: i64 = text
                    .parse()
                    .map_err(|_| format!("Enter a whole number from 0 through {max}."))?;
                if !(0..=max).contains(&v) {
                    return Err(format!("Enter a whole number from 0 through {max}."));
                }
                Ok(Self::Int(v))
            }
        }
    }
    fn token(self) -> String {
        match self {
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format!("{v:.6}"),
            Self::Flag(v) => v.to_string(),
        }
    }
    fn equals_sum(self, a: Self, b: Self) -> bool {
        match (self, a, b) {
            (Self::Int(x), Self::Int(y), Self::Int(z)) => y.checked_add(z) == Some(x),
            (Self::Float(x), Self::Float(y), Self::Float(z)) => {
                (x - y - z).abs() <= 1e-6_f64.max((y + z).abs() * 1e-6)
            }
            _ => false,
        }
    }
    fn with_delta(
        self,
        old: Self,
        new: Self,
        kind: &str,
        floor_zero: bool,
    ) -> Result<Self, String> {
        let err = "The edit would overflow a linked stat.";
        match (self, old, new) {
            (Self::Int(start), Self::Int(before), Self::Int(after)) => {
                let sum = i128::from(start) + i128::from(after) - i128::from(before);
                let value = if floor_zero { sum.max(0) } else { sum };
                Self::parse(kind, &value.to_string()).map_err(|_| err.into())
            }
            (Self::Float(start), Self::Float(before), Self::Float(after)) => {
                let value = start + (after - before);
                Self::parse(
                    kind,
                    &(if floor_zero { value.max(0.) } else { value }).to_string(),
                )
                .map_err(|_| err.into())
            }
            _ => Err("Incompatible linked stat types.".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Key {
    group: usize,
    base: u32,
    qual: u32,
    owner: u32,
}
struct Row {
    key: Key,
    value: Scalar,
    span: Range<usize>,
    title: String,
    owner: String,
    category: String,
    unit: String,
    cap: Option<u64>,
    search: String,
    locked: Option<&'static str>,
}
pub(crate) struct Table {
    rows: Vec<Row>,
    by_key: HashMap<Key, Option<usize>>,
    categories: Vec<String>,
}
type Object<'a> = HashMap<&'a str, &'a RawValue>;
fn object(raw: &RawValue) -> Result<Object<'_>, String> {
    serde_json::from_str(raw.get()).map_err(|_| "Unsupported statistics object.".into())
}
fn field<'a>(obj: &Object<'a>, key: &str) -> Result<&'a RawValue, String> {
    obj.get(key)
        .copied()
        .ok_or_else(|| format!("Missing statistics field {key}."))
}
fn array<'a, T: Deserialize<'a>>(object: &Object<'a>, key: &str) -> Result<Vec<T>, String> {
    let Some(mut raw) = object.get(key).copied() else {
        return Ok(vec![]);
    };
    if raw.get().starts_with('{') {
        let wrapper: Object =
            serde_json::from_str(raw.get()).map_err(|_| "Invalid typed column.")?;
        let Some(data) = wrapper.get("$data") else {
            return Ok(vec![]);
        };
        raw = data;
    }
    serde_json::from_str(raw.get()).map_err(|_| format!("Invalid stat column {key}."))
}
fn hashes(obj: &Object, key: &str) -> Result<Vec<u32>, String> {
    array::<i64>(obj, key)?
        .into_iter()
        .map(|v| {
            if (i32::MIN as i64..=u32::MAX as i64).contains(&v) {
                Ok(v as u32)
            } else {
                Err("Out-of-range stat identity.".into())
            }
        })
        .collect()
}
fn protected(key: Key) -> Option<&'static str> {
    if crate::robberies::is_linked_stat(key.base, key.qual) {
        return Some("Change linked location progress in Completion → Robbery progress.");
    }
    if crate::kenton::is_linked_stat(key.base, key.qual) {
        return Some("Change linked dive records in Completion → Kenton’s treasures.");
    }
    if crate::fencing::is_linked_stat(key.base, key.qual) {
        return Some("Change linked sale records in Completion → Fencing progress.");
    }
    if crate::fitness::is_linked_stat(key.base, key.qual) {
        return Some("Change linked fitness progress in Completion → Gyms & meditation.");
    }
    if crate::stunts::is_linked_stat(key.base, key.qual) {
        return Some("Change linked stunt progress in Completion → Stunts.");
    }
    if ["hoopfound", "hoopscored"]
        .map(game_hash)
        .contains(&key.base)
        || (key.base == game_hash("totalprogressmade")
            && key.qual == game_hash("basketballhoopalllocations"))
    {
        return Some("Change linked hoop progress in Completion → Basketball hoops.");
    }
    if [
        "moneyownednow",
        "moneyownednowpocket",
        "moneyownednowbank",
        "moneyownednowsavings",
        "moneyownednowstash",
    ]
    .iter()
    .any(|v| game_hash(v) == key.base)
    {
        return Some("This stat mirrors a wallet, bank or stash balance.");
    }
    if ["points", "rank"].iter().any(|v| game_hash(v) == key.base)
        && [
            "healthmax",
            "staminamax",
            "meleestaminamax",
            "specialabilitymax",
        ]
        .iter()
        .any(|v| game_hash(v) == key.qual)
    {
        return Some("Change this linked capacity on the Character tab.");
    }
    None
}
impl Table {
    pub(crate) fn read(save: &Save) -> Result<Self, String> {
        Self::read_using(save, names())
    }
    fn read_using(save: &Save, names: &Names) -> Result<Self, String> {
        let bytes = save
            .section_bytes(SECTION)
            .ok_or("The slot has no statistics section.")?;
        let top: Object =
            serde_json::from_slice(bytes).map_err(|_| "Unsupported statistics section.")?;
        let parent = object(field(&top, "$0x7a47cb05")?)?;
        let root = object(field(&parent, "$0x0635cbd9")?)?;
        let bases = hashes(&root, "$0x50983a95")?;
        let quals = hashes(&root, "$0x592f1d24")?;
        let owners = hashes(&root, "$0xe93457ea")?;
        let mut rows: Vec<Row> = Vec::new();
        let mut by_key = HashMap::new();
        let mut categories = Vec::new();
        for (group, (id, kind)) in GROUPS.iter().enumerate() {
            let Some(gr) = root.get(id) else {
                continue;
            };
            let columns = object(gr)?;
            let base_idx = array::<usize>(&columns, "$0x92f37a48")?;
            let qual_idx = array::<usize>(&columns, "$0x4d20ff5b")?;
            let owner_idx = array::<usize>(&columns, "$0x46be9d78")?;
            let values = array::<&RawValue>(&columns, "$0x450ce2f0")?;
            if [base_idx.len(), qual_idx.len(), owner_idx.len()]
                .iter()
                .any(|n| *n != values.len())
            {
                return Err("The statistics columns have different lengths.".into());
            }
            for (i, token) in values.iter().enumerate() {
                let (Some(&base), Some(&qual), Some(&owner)) = (
                    bases.get(base_idx[i]),
                    quals.get(qual_idx[i]),
                    owners.get(owner_idx[i]),
                ) else {
                    return Err("A stat points outside its name table.".into());
                };
                let key = Key {
                    group,
                    base,
                    qual,
                    owner,
                };
                let identity = format!("{base}:{qual}:{owner}");
                let base_name = label(&names.bases, base);
                let q = if qual == 0 {
                    String::new()
                } else {
                    label(&names.qualifiers, qual)
                };
                let owner_name = label(&names.owners, owner);
                let featured = names.featured.get(&identity);
                let game = names.game.get(&identity);
                let fallback = if q.is_empty() {
                    base_name.clone()
                } else {
                    let detail = names.detail_name(qual).unwrap_or(&q);
                    format!("{base_name} / {detail}")
                };
                let title = featured.map(|r| &r.0).or(game).cloned().unwrap_or(fallback);
                let category = featured
                    .map(|r| r.1.as_str())
                    .unwrap_or("Other stats")
                    .to_string();
                let unit = featured.map(|r| r.2.clone()).unwrap_or_default();
                let cap = featured.and_then(|r| r.3);
                let value = match *kind {
                    "float" => Scalar::Float(
                        serde_json::from_str(token.get()).map_err(|_| "Invalid stored decimal.")?,
                    ),
                    "bool" => Scalar::Flag(
                        serde_json::from_str(token.get()).map_err(|_| "Invalid stored switch.")?,
                    ),
                    _ => Scalar::Int(
                        serde_json::from_str(token.get()).map_err(|_| "Invalid stored counter.")?,
                    ),
                };
                let mut locked = protected(key);
                if locked.is_none() && !names.permits(base, &identity) {
                    locked = Some("The meaning of this stat has not been identified.");
                }
                let index = rows.len();
                match by_key.entry(key) {
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        let msg = Some("Two rows share this identity.");
                        if let Some(prev) = e.insert(None::<usize>) {
                            rows[prev].locked = msg;
                        }
                        locked = msg;
                    }
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(Some(index));
                    }
                }
                let start = token.get().as_ptr() as usize - bytes.as_ptr() as usize;
                let mut terms = format!("{title} {base_name} {q} {owner_name} {category} {base:08x} {qual:08x} {owner:08x} {kind}");
                names.add_aliases(&mut terms, &identity, qual, owner);
                let search = terms.to_lowercase();
                if !categories.contains(&category) {
                    categories.push(category.clone());
                }
                rows.push(Row {
                    key,
                    value,
                    span: start..start + token.get().len(),
                    title,
                    owner: owner_name,
                    category,
                    unit,
                    cap,
                    search,
                    locked,
                });
            }
        }
        categories.sort();
        Ok(Self {
            rows,
            by_key,
            categories,
        })
    }
    fn find(&self, key: Key) -> Result<Option<usize>, String> {
        match self.by_key.get(&key) {
            Some(None) => Err("A linked stat is ambiguous.".into()),
            other => Ok(other.copied().flatten()),
        }
    }
    fn index_for_owner(&self, base: u32, qual: u32, owner: u32) -> Result<Option<usize>, String> {
        let mut index = None;
        for group in 0..GROUPS.len() {
            if let Some(next) = self.find(Key {
                group,
                base,
                qual,
                owner,
            })? && index.replace(next).is_some()
            {
                return Err("A linked story statistic has multiple types.".into());
            }
        }
        Ok(index)
    }

    pub(crate) fn story_value(&self, base: &str, qual: u32) -> Result<Option<Scalar>, String> {
        self.owned_value(game_hash(base), qual, game_hash(OWNERS[0]))
    }

    pub(crate) fn owned_value(
        &self,
        base: u32,
        qual: u32,
        owner: u32,
    ) -> Result<Option<Scalar>, String> {
        Ok(self
            .index_for_owner(base, qual, owner)?
            .map(|index| self.rows[index].value))
    }

    pub(crate) fn queue_story(
        &self,
        changes: &mut BTreeMap<usize, Scalar>,
        base: &str,
        qual: u32,
        value: Scalar,
    ) -> Result<(), String> {
        self.queue_owned(changes, game_hash(base), qual, game_hash(OWNERS[0]), value)
    }

    pub(crate) fn queue_owned(
        &self,
        changes: &mut BTreeMap<usize, Scalar>,
        base: u32,
        qual: u32,
        owner: u32,
        value: Scalar,
    ) -> Result<(), String> {
        let index = self
            .index_for_owner(base, qual, owner)?
            .ok_or("A linked statistic is missing.")?;
        let row = &self.rows[index];
        if std::mem::discriminant(&row.value) != std::mem::discriminant(&value) {
            return Err("A linked story statistic has a different type.".into());
        }
        let value = Scalar::parse(GROUPS[row.key.group].1, &value.token())?;
        if row.value != value {
            changes.insert(index, value);
        }
        Ok(())
    }

    pub(crate) fn integer_changes(
        &self,
        changes: &BTreeMap<usize, Scalar>,
    ) -> crate::completion::IntegerChanges {
        changes
            .iter()
            .filter_map(|(&index, &value)| {
                let row = &self.rows[index];
                let (Scalar::Int(old), Scalar::Int(new)) = (row.value, value) else {
                    return None;
                };
                Some(((row.key.base, row.key.qual, row.key.owner), (old, new)))
            })
            .collect()
    }
    fn plan(&self, index: usize, new: Scalar) -> Result<BTreeMap<usize, Scalar>, String> {
        let row = &self.rows[index];
        if let Some(reason) = row.locked {
            return Err(reason.into());
        }
        if let Some(cap) = row.cap {
            let over = match new {
                Scalar::Int(v) => v as u64 > cap,
                Scalar::Float(v) => v > cap as f64,
                Scalar::Flag(_) => false,
            };
            if over {
                return Err(format!("The supported limit for {} is {cap}.", row.title));
            }
        }
        let mut changes = BTreeMap::new();
        if new == row.value {
            return Ok(changes);
        }
        changes.insert(index, new);
        let key = row.key;
        let owners = OWNERS.map(game_hash);
        if !owners[1..].contains(&key.owner) || matches!(new, Scalar::Flag(_)) {
            return Ok(changes);
        }
        let [total, lucia, jason] = owners.map(|owner| self.find(Key { owner, ..key }));
        if let (Some(t), Some(l), Some(j)) = (total?, lucia?, jason?) {
            let original = self.rows[t].value;
            if original.equals_sum(self.rows[l].value, self.rows[j].value) {
                // Sum the revised children, even when an original float total was only approximately equal.
                let a = changes.get(&l).copied().unwrap_or(self.rows[l].value);
                let b = changes.get(&j).copied().unwrap_or(self.rows[j].value);
                let zero = if matches!(a, Scalar::Int(_)) {
                    Scalar::Int(0)
                } else {
                    Scalar::Float(0.)
                };
                let sum = a.with_delta(zero, b, GROUPS[key.group].1, false)?;
                if sum != original {
                    changes.insert(t, sum);
                }
            }
        }
        if key.base == 0xd5188146
            && ["tasks", "robberies", "safe", "till", "pickups"]
                .iter()
                .any(|v| game_hash(v) == key.qual)
        {
            for group in 0..GROUPS.len() {
                for owner in [owners[0], key.owner] {
                    if let Some(i) = self.find(Key {
                        group,
                        qual: 0,
                        owner,
                        ..key
                    })? {
                        let v =
                            self.rows[i]
                                .value
                                .with_delta(row.value, new, GROUPS[group].1, true)?;
                        changes.insert(i, v);
                    }
                }
            }
        }
        Ok(changes)
    }
    fn apply(
        &self,
        save: &mut Save,
        revision: u64,
        index: usize,
        input: &str,
    ) -> Result<usize, String> {
        if revision != save.revision() {
            return Err("The slot changed. Reopen the stat before applying.".into());
        }
        let row = self.rows.get(index).ok_or("Select a stat first.")?;
        let changes = self.plan(index, Scalar::parse(GROUPS[row.key.group].1, input)?)?;
        self.write_changes(save, &changes)
    }

    pub(crate) fn write_changes(
        &self,
        save: &mut Save,
        changes: &BTreeMap<usize, Scalar>,
    ) -> Result<usize, String> {
        if changes.is_empty() {
            return Ok(0);
        }
        let source = save
            .section_bytes(SECTION)
            .ok_or("The statistics section is missing.")?;
        let mut spans: Vec<_> = changes
            .iter()
            .map(|(&i, v)| (self.rows[i].span.clone(), v.token()))
            .collect();
        spans.sort_by_key(|(range, _)| range.start);
        let mut edited = Vec::with_capacity(source.len());
        let mut pos = 0;
        for (span, token) in spans {
            if span.start < pos || span.end > source.len() {
                return Err("Inconsistent statistics offsets.".into());
            }
            edited.extend_from_slice(&source[pos..span.start]);
            edited.extend_from_slice(token.as_bytes());
            pos = span.end;
        }
        edited.extend_from_slice(&source[pos..]);
        let mut copy = save.clone();
        copy.replace_section(SECTION, edited)?;
        let readback = Table::read(&copy)?;
        if self.rows.len() != readback.rows.len()
            || self
                .rows
                .iter()
                .zip(&readback.rows)
                .enumerate()
                .any(|(i, (old, got))| {
                    old.key != got.key || changes.get(&i).copied().unwrap_or(old.value) != got.value
                })
        {
            return Err("Stat readback failed. Your draft was preserved.".into());
        }
        *save = copy;
        Ok(changes.len())
    }
}

/// Record ownership after creating a stock garage vehicle. Only a matching story-wide
/// Boolean in the existing slot is eligible; purchase counters are independent.
pub(crate) fn mark_vehicle_owned(save: &mut Save, qualified_spec: u32) -> Result<(), String> {
    let table = Table::read(save)?;
    let base = game_hash("ownednow");
    let owner = game_hash("story000");
    let mut matches = table.rows.iter().enumerate().filter(|(_, row)| {
        row.key.base == base && row.key.qual == qualified_spec && row.key.owner == owner
    });
    let Some((index, row)) = matches.next() else {
        return Ok(());
    };
    if matches.next().is_some() {
        return Err("Multiple story ownership stats match this model.".into());
    }
    match row.value {
        Scalar::Flag(true) => Ok(()),
        Scalar::Flag(false) => table
            .apply(save, save.revision(), index, "true")
            .map(|_| ()),
        _ => Err("The matching vehicle ownership stat has an unsupported type.".into()),
    }
}

#[derive(Default)]
pub struct StatsPanel {
    revision: u64,
    table: Option<Result<Table, String>>,
    query: String,
    owner_filter: usize,
    category: String,
    editable_only: bool,
    results: Vec<usize>,
    results_page: usize,
    selected: Option<usize>,
    old: String,
    input: String,
    message: String,
}
impl StatsPanel {
    pub fn has_pending(&self) -> bool {
        self.selected.is_some() && self.old != self.input
    }

    fn filter(&mut self) {
        self.results_page = 0;
        let Some(Ok(table)) = &self.table else {
            return;
        };
        let q = self.query.to_lowercase();
        let terms: Vec<_> = q.split_whitespace().collect();
        let owners = OWNERS.map(game_hash);
        self.results = table
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let owner_match = match self.owner_filter {
                    0 => true,
                    4 => !owners.contains(&row.key.owner),
                    n => row.key.owner == owners[n - 1],
                };
                (owner_match
                    && (!self.editable_only || row.locked.is_none())
                    && (self.category.is_empty() || row.category == self.category)
                    && terms.iter().all(|term| row.search.contains(term)))
                .then_some(i)
            })
            .collect();
        // Named featured rows first; stable order within each group follows the save.
        self.results
            .sort_by_key(|&i| table.rows[i].category == "Other stats");
    }
    fn select(&mut self, i: usize) {
        if let Some(Ok(table)) = &self.table {
            self.selected = Some(i);
            self.old = table.rows[i].value.token();
            self.input.clone_from(&self.old);
            self.message.clear();
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save) -> bool {
        if self.table.is_none() || self.revision != save.revision() {
            self.table = Some(Table::read(save));
            self.revision = save.revision();
            self.selected = None;
            self.old.clear();
            self.input.clear();
            self.filter();
        }
        let heading = ui.allocate_response(egui::vec2(0., 0.), egui::Sense::hover());
        let Some(Ok(table)) = &self.table else {
            if let Some(Err(error)) = &self.table {
                ui.label(error);
            }
            return false;
        };
        let mut changed_filter = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search stats by name or ID")
                        .desired_width(220.),
                )
                .changed()
            {
                changed_filter = true;
            }
            egui::ComboBox::from_id_salt("stats_owner")
                .truncate()
                .selected_text(FILTERS[self.owner_filter])
                .show_ui(ui, |ui| {
                    for (i, name) in FILTERS.iter().enumerate() {
                        changed_filter |= ui
                            .selectable_value(&mut self.owner_filter, i, *name)
                            .changed();
                    }
                });
            egui::ComboBox::from_id_salt("stats_category")
                .truncate()
                .selected_text(if self.category.is_empty() {
                    "All categories"
                } else {
                    &self.category
                })
                .show_ui(ui, |ui| {
                    changed_filter |= ui
                        .selectable_value(&mut self.category, String::new(), "All categories")
                        .changed();
                    for cat in &table.categories {
                        changed_filter |= ui
                            .selectable_value(&mut self.category, cat.clone(), cat)
                            .changed();
                    }
                });
            changed_filter |= ui
                .checkbox(&mut self.editable_only, "Editable only")
                .changed();
        });
        if changed_filter {
            self.filter();
        }
        let table = self.table.as_ref().unwrap().as_ref().unwrap();
        if self.query.is_empty() && self.selected.is_none() && self.owner_filter == 0 && self.category.is_empty() && !self.editable_only {
            highlights(ui, table);
        }
        ui.small(format!(
            "{} matching · {} total",
            self.results.len(),
            table.rows.len()
        ));
        let mut applied = false;
        if let Some(i) = self.selected {
            let row = &table.rows[i];
            crate::studio_ui::surface(12).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(&row.title);
                let units = if row.unit.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", row.unit)
                };
                let cap = row.cap.map(|c| format!(" · Max {c}")).unwrap_or_default();
                ui.label(format!("{} · {}{}{}", row.owner, GROUPS[row.key.group].1, units, cap))
                    .on_hover_text(format!("Base {:08X} / qualifier {:08X}", row.key.base, row.key.qual));
                if let Some(reason) = row.locked {
                    ui.label(format!("{} · {reason}", row.value.token()));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if matches!(row.value, Scalar::Flag(_)) {
                            ui.selectable_value(&mut self.input, "true".into(), "True");
                            ui.selectable_value(&mut self.input, "false".into(), "False");
                        } else {
                            ui.add(egui::TextEdit::singleline(&mut self.input).desired_width(145.));
                        }
                        let pending = self.input != self.old;
                        if ui
                            .add_enabled(pending, crate::studio_ui::primary("Apply stat"))
                            .clicked()
                        {
                            match table.apply(save, self.revision, i, &self.input) {
                                Ok(n) => {
                                    self.old.clone_from(&self.input);
                                    self.message = if n == 0 {
                                        "Value already matches.".into()
                                    } else {
                                        format!("Verified {n} changed stat row(s).")
                                    };
                                    applied = n > 0;
                                }
                                Err(e) => self.message = e,
                            }
                        }
                        if ui
                            .add_enabled(pending, egui::Button::new("Discard"))
                            .clicked()
                        {
                            self.input.clone_from(&self.old);
                            self.message.clear();
                        }
                    });
                }
            });
        } else if !self.results.is_empty() {
            ui.label("Select a stat to inspect or edit it.");
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if self.results.is_empty() {
            ui.label("No matching statistics.");
            return applied;
        }
        ui.separator();
        let pending = self.has_pending();
        let mut next = None;
        const PER_PAGE: usize = 12;
        let pages = self.results.len().div_ceil(PER_PAGE);
        self.results_page = self.results_page.min(pages - 1);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.results_page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.results_page -= 1;
            }
            ui.label(format!("Page {} of {pages}", self.results_page + 1));
            if ui
                .add_enabled(self.results_page + 1 < pages, egui::Button::new("Next"))
                .clicked()
            {
                self.results_page += 1;
            }
        });
        for &index in self
            .results
            .iter()
            .skip(self.results_page * PER_PAGE)
            .take(PER_PAGE)
        {
            let row = &table.rows[index];
            let locked = if row.locked.is_some() {
                " · Read only"
            } else {
                ""
            };
            let detail = format!("{}{locked}", row.owner);
            if ui
                .add_enabled_ui(!pending, |ui| crate::studio_ui::value_row(ui, &row.title, &detail, &row.value.token().to_string(), self.selected == Some(index)))
                .inner
                .on_hover_text(&row.title)
                .clicked()
            {
                next = Some(index);
            }
        }
        if pending {
            ui.small("Apply or discard the current value to select another stat.");
        }
        if let Some(i) = next {
            self.select(i);
            heading.scroll_to_me(Some(egui::Align::Min));
        }
        applied
    }
}

/// The save's biggest shared totals, then how the same stat splits between the two.
fn highlights(ui: &mut egui::Ui, table: &Table) {
    use crate::studio_ui::{self as skin, MUTED, PINK, SKY, WHITE};
    let number = |row: &Row| match row.value {
        Scalar::Int(n) => Some(n as f64),
        Scalar::Float(n) => Some(n),
        Scalar::Flag(_) => None,
    };
    // Raw identifiers aren't headlines.
    let named = |row: &Row| row.title.starts_with(|c: char| c.is_ascii_uppercase()) && !row.title.contains(" / ") && !row.title.contains("0x");
    let text = |n: f64| {
        let whole = skin::dollars(n.round() as i64);
        whole.trim_start_matches('$').to_owned()
    };
    let mut totals: Vec<(&Row, f64)> = table.rows.iter().filter(|r| r.owner == "Story" && named(r)).filter_map(|r| Some((r, number(r).filter(|n| *n >= 1.)?))).collect();
    totals.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.title.cmp(&b.0.title)));
    totals.dedup_by(|a, b| a.0.title == b.0.title);
    totals.truncate(4);
    if !totals.is_empty() {
        ui.columns(totals.len().max(4), |cols| {
            for (ui, (row, n)) in cols.iter_mut().zip(&totals) {
                let top = ui.cursor().min;
                ui.painter().hline(top.x..=top.x + ui.available_width() - 14., top.y, egui::Stroke::new(2., skin::EDGE));
                ui.add_space(10.);
                let shown = skin::counted(ui.ctx(), ui.make_persistent_id(("total", &row.title)), *n);
                ui.label(egui::RichText::new(text(shown)).font(skin::display(36.)).color(WHITE));
                ui.add(egui::Label::new(egui::RichText::new(&row.title).color(MUTED)).truncate());
            }
        });
        ui.add_space(8.);
    }
    let of = |title: &str, owner: &str| table.rows.iter().find(|r| r.owner == owner && r.title == title).and_then(number);
    let mut pairs: Vec<_> = table.rows.iter().filter(|r| r.owner == "Lucia" && named(r))
        .filter_map(|r| Some((r.title.as_str(), number(r)?, of(&r.title, "Jason")?)))
        .filter(|(_, l, j)| l + j >= 1.).collect();
    pairs.sort_by(|a, b| (b.1 + b.2).total_cmp(&(a.1 + a.2)).then(a.0.cmp(b.0)));
    pairs.dedup_by(|a, b| a.0 == b.0);
    pairs.truncate(5);
    if !pairs.is_empty() {
        skin::group(ui, "Who did what", |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(PINK, "●  Lucia");
                ui.add_space(10.);
                ui.colored_label(SKY, "●  Jason");
            });
            for (title, lucia, jason) in pairs {
                skin::split_bar(ui, ("who", title), title, lucia, jason, &format!("{} / {}", text(lucia), text(jason)));
            }
        });
        ui.add_space(8.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    fn sample() -> Save {
        Save::load(include_bytes!("../fixtures/stats-story.jsav")).unwrap()
    }
    fn apply(save: &mut Save, group: usize, offset: usize, value: &str) -> Result<usize, String> {
        let table = Table::read(save)?;
        let index = table
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.key.group == group)
            .nth(offset)
            .unwrap()
            .0;
        table.apply(save, save.revision(), index, value)
    }
    #[test]
    fn reference_earned_and_float_bytes() {
        for (g, row, new, count, golden) in [
            (
                7,
                1,
                "305",
                4,
                "1800901ef4c629f84c4c3988edf6d42b80dab34076d062e5fb4551c066fce138",
            ),
            (
                1,
                1,
                "2.0625",
                2,
                "d2680be799eadfb9e2adf70c1ed45d97442c73869a3fbd7e832985c46a64868f",
            ),
        ] {
            let mut save = sample();
            assert_eq!(apply(&mut save, g, row, new).unwrap(), count);
            assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), golden);
        }
    }
    #[test]
    fn all_numeric_shapes_and_exact_large_counter() {
        assert_eq!(
            Scalar::parse("int64", "9007199254740993").unwrap(),
            Scalar::Int(9007199254740993)
        );
        for (g, bad, good) in [
            (2, "yes", "true"),
            (3, "2", "false"),
            (4, "128", "17"),
            (5, "32768", "17"),
            (6, "4294967296", "17"),
            (8, "9223372036854775808", "17"),
        ] {
            let mut save = sample();
            let original = save.bytes();
            assert!(apply(&mut save, g, 0, bad).is_err());
            assert_eq!(save.bytes(), original);
            assert_eq!(apply(&mut save, g, 0, good).unwrap(), 1);
        }
        assert!(Scalar::parse("float", "NaN").is_err());
        assert!(Scalar::parse("float", "inf").is_err());
    }
    #[test]
    fn reject_protected_or_stale_rows_atomically() {
        let mut save = sample();
        let orig = save.bytes();
        assert!(apply(&mut save, 7, 6, "99").unwrap_err().contains("wallet"));
        assert!(
            apply(&mut save, 0, 3, "2")
                .unwrap_err()
                .contains("Character")
        );
        assert!(apply(&mut save, 0, 1, "101").unwrap_err().contains("limit"));
        assert_eq!(save.bytes(), orig);
        let table = Table::read(&save).unwrap();
        let rev = save.revision();
        apply(&mut save, 0, 1, "4").unwrap();
        let already_edited = save.bytes();
        assert!(table.apply(&mut save, rev, 0, "83").is_err());
        assert_eq!(save.bytes(), already_edited);
    }
    #[test]
    fn search_and_character_filter() {
        let save = sample();
        let mut panel = StatsPanel {
            table: Some(Table::read(&save)),
            query: "side tasks".into(),
            owner_filter: 2,
            ..Default::default()
        };
        panel.filter();
        assert_eq!(panel.results.len(), 1);
        panel.select(panel.results[0]);
        assert_eq!(panel.old, "3");
        panel.input = "4".into();
        assert!(panel.has_pending());
    }

    #[test]
    fn malformed_columns_and_duplicate_companions_refuse_edits() {
        let mut save = sample();
        let mut json = save.section_json(SECTION).unwrap();
        let group = &mut json["$0x7a47cb05"]["$0x0635cbd9"]["$0x085ee24c"];
        // Duplicate the game-wide row for the same count. Editing Lucia must refuse
        // both candidate total rows, including when she has a unique stat herself.
        for key in ["$0x92f37a48", "$0x4d20ff5b", "$0x46be9d78", "$0x450ce2f0"] {
            let col = group[key]["$data"].as_array_mut().unwrap();
            col.push(col[0].clone());
        }
        save.replace_section(SECTION, serde_json::to_vec(&json).unwrap())
            .unwrap();
        let before = save.bytes();
        assert!(
            apply(&mut save, 0, 1, "5")
                .unwrap_err()
                .contains("ambiguous")
        );
        assert_eq!(before, save.bytes());
        json["$0x7a47cb05"]["$0x0635cbd9"]["$0x085ee24c"]["$0x450ce2f0"]["$data"]
            .as_array_mut()
            .unwrap()
            .pop();
        save.replace_section(SECTION, serde_json::to_vec(&json).unwrap())
            .unwrap();
        assert!(Table::read(&save).err().unwrap().contains("lengths"));
    }

    #[test]
    fn independent_story_count_survives_a_character_edit() {
        let mut save = sample();
        apply(&mut save, 0, 0, "14").unwrap();
        assert_eq!(apply(&mut save, 0, 1, "4").unwrap(), 1);
        let table = Table::read(&save).unwrap();
        assert_eq!(table.rows[0].value, Scalar::Int(14));
    }

    #[test]
    fn garage_ownership_updates_only_an_existing_unique_story_boolean() {
        use serde_json::json;
        let spec = game_hash("baller_base_spec");
        let mut save = sample();
        let mut stats = json!({"$0x7a47cb05":{"$0x0635cbd9":{
            "$0x50983a95":[game_hash("ownednow")], "$0x592f1d24":[spec,game_hash("other_base_spec")],
            "$0xe93457ea":[game_hash("story000"),game_hash("charlucia")],
            "$0x77096582":{"$0x92f37a48":[0,0,0], "$0x4d20ff5b":[0,1,0], "$0x46be9d78":[1,0,0], "$0x450ce2f0":[false,false,false]}
        }}});
        save.replace_section(SECTION, serde_json::to_vec(&stats).unwrap())
            .unwrap();
        let original = save.bytes();
        mark_vehicle_owned(&mut save, game_hash("unknown_base_spec")).unwrap();
        assert_eq!(save.bytes(), original);
        mark_vehicle_owned(&mut save, spec).unwrap();
        let vals = |s: &Save| {
            Table::read(s)
                .unwrap()
                .rows
                .into_iter()
                .map(|r| r.value)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            vals(&save),
            [Scalar::Flag(false), Scalar::Flag(false), Scalar::Flag(true)]
        );
        let after = save.bytes();
        mark_vehicle_owned(&mut save, spec).unwrap();
        assert_eq!(save.bytes(), after);

        // Simultaneous different typed groups sharing the ownership triple are ambiguous.
        let root = &mut stats["$0x7a47cb05"]["$0x0635cbd9"];
        root["$0x085ee24c"] =
            json!({"$0x92f37a48":[0],"$0x4d20ff5b":[0],"$0x46be9d78":[0],"$0x450ce2f0":[0]});
        let duplicate = serde_json::to_vec(&stats).unwrap();
        save.replace_section(SECTION, duplicate).unwrap();
        let before = save.bytes();
        assert!(
            mark_vehicle_owned(&mut save, spec)
                .unwrap_err()
                .contains("Multiple")
        );
        assert_eq!(save.bytes(), before);
        stats["$0x7a47cb05"]["$0x0635cbd9"]
            .as_object_mut()
            .unwrap()
            .remove("$0x77096582");
        save.replace_section(SECTION, serde_json::to_vec(&stats).unwrap())
            .unwrap();
        let before = save.bytes();
        assert!(
            mark_vehicle_owned(&mut save, spec)
                .unwrap_err()
                .contains("type")
        );
        assert_eq!(save.bytes(), before);
    }


}
