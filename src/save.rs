//! Readable story-slot format. Field identities come from game field names and
//! game-written saves.
use serde_json::{Value, value::RawValue};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    sync::OnceLock,
};

pub const SLOT_LIMIT: usize = 32 << 20;
const INVENTORY: u32 = 0xd3f59a5e;
const STATS: u32 = 0x0635cbd9;
const LEDGER: u32 = 0x6296c122;
const INVENTORIES: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const STAT_ROOT: &str = "/$0x7a47cb05/$0x0635cbd9";
const STAT_GROUP: &str = "/$0x7a47cb05/$0x0635cbd9/$0x97232209";
const MAIN: &str = "$0xfc8f2620";
const QUANTITY: &str = "$0xe3fead7a";
const STAT_VALUES: &str = "$0x450ce2f0";
const CHARACTERS: [&str; 2] = ["lucia", "jason"];

#[derive(Clone, Debug)]
struct Section {
    id: u32,
    span: Range<usize>,
}

#[derive(Clone, Debug)]
pub struct Save {
    revision: u64,
    data: Vec<u8>,
    sections: Vec<Section>,
    cash: OnceLock<Result<Vec<Wallet>, String>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Wallet {
    character: usize,
    row: usize,
    amount: i64,
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

pub(crate) fn game_hash(name: &str) -> u32 {
    let mut hash = 0u32;
    for byte in name.bytes() {
        hash = hash.wrapping_add(byte.into());
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

fn number_array<'a>(root: &'a Value, key: &str) -> Result<&'a [Value], String> {
    root.get(key)
        .and_then(|v| v.get("$data").unwrap_or(v).as_array())
        .map(Vec::as_slice)
        .ok_or_else(|| format!("Missing or unsupported array {key}."))
}

fn json_u32(v: &Value) -> Option<u32> {
    let n = v.as_i64()?;
    (i32::MIN as i64..=u32::MAX as i64)
        .contains(&n)
        .then_some(n as u32)
}

fn guid(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_i64().map(|n| n as u64))
}

fn data_suffix(value: &Value) -> &'static str {
    if value.is_array() { "" } else { "/$data" }
}

pub(crate) fn raw_at<'a>(section: &'a [u8], path: &str) -> Result<&'a str, String> {
    let mut token: &RawValue = serde_json::from_slice(section).map_err(|e| e.to_string())?;
    if !path.is_empty() {
        let parts = path.strip_prefix('/').ok_or("Expected a JSON pointer.")?;
        for part in parts.split('/') {
            let key = part.replace("~1", "/").replace("~0", "~");
            let value = token.get();
            token = match value.as_bytes().first() {
                Some(b'{') => {
                    let fields: BTreeMap<String, &RawValue> =
                        serde_json::from_str(value).map_err(|e| e.to_string())?;
                    fields.get(key.as_str()).copied()
                }
                Some(b'[') => {
                    let index = key
                        .parse::<usize>()
                        .map_err(|_| "Expected an array index.")?;
                    let values: Vec<&RawValue> =
                        serde_json::from_str(value).map_err(|e| e.to_string())?;
                    values.get(index).copied()
                }
                _ => None,
            }
            .ok_or_else(|| format!("No such save field: {path}"))?;
        }
    }
    Ok(token.get())
}

fn patch_json(section: &[u8], operations: &[(&str, Value)]) -> Result<Vec<u8>, String> {
    let mut edits = Vec::with_capacity(operations.len());
    for (path, value) in operations {
        let token = raw_at(section, path)?;
        let offset = token.as_ptr() as usize - section.as_ptr() as usize;
        edits.push((
            offset..offset + token.len(),
            serde_json::to_vec(value).map_err(|e| e.to_string())?,
        ));
    }
    edits.sort_by_key(|e| e.0.start);
    let mut result = Vec::with_capacity(section.len());
    let mut start = 0;
    for (span, replacement) in edits {
        if start > span.start {
            return Err("Overlapping save edits.".into());
        }
        result.extend_from_slice(&section[start..span.start]);
        result.extend_from_slice(&replacement);
        start = span.end;
    }
    result.extend_from_slice(&section[start..]);
    Ok(result)
}

impl Save {
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 || bytes.len() > SLOT_LIMIT || &bytes[..8] != b"JSAV\x03\0\0\0" {
            return Err("Choose a readable GTA VI JSAV v3 story slot (up to 32 MiB).".into());
        }
        let count = word(bytes, 8) as u64 + word(bytes, 12) as u64;
        if !(1..=4096).contains(&count) {
            return Err("Invalid save section count.".into());
        }
        let mut last = 16 + count as usize * 20;
        if last > bytes.len() {
            return Err("The save section table is truncated.".into());
        }
        let mut sections = Vec::with_capacity(count as usize);
        let mut seen = HashSet::new();
        for n in 0..count as usize {
            let entry = 16 + 20 * n;
            let id = word(bytes, entry);
            let offset = word(bytes, entry + 12) as usize;
            let size = word(bytes, entry + 16) as usize;
            if !seen.insert(id)
                || offset < last
                || size == 0
                || size > bytes.len().saturating_sub(offset)
            {
                return Err(format!(
                    "Invalid bounds or duplicate save section {id:08x}."
                ));
            }
            let span = offset..offset + size;
            serde_json::from_slice::<&RawValue>(&bytes[span.clone()])
                .map_err(|e| format!("Invalid JSON in save section {id:08x}: {e}"))?;
            last = span.end;
            sections.push(Section { id, span });
        }
        if ![INVENTORY, STATS, LEDGER].iter().all(|k| seen.contains(k)) {
            return Err("Missing GTA VI inventory, statistics, or story ledger.".into());
        }
        if bytes.get(last..last + 4) != Some(b"]\r\n}") || bytes[last + 4..].iter().any(|&v| v != 0)
        {
            return Err("Unrecognized or incomplete story-slot trailer.".into());
        }
        static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            revision: NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
            data: bytes.to_vec(),
            sections,
            cash: OnceLock::new(),
        })
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.data.clone()
    }

    pub(crate) fn byte_len(&self) -> usize {
        self.data.len()
    }

    // A reversible edit may grow the slot. Only pad back to the length before
    // that edit, while still accommodating any subsequent, unrelated changes.
    pub(crate) fn with_section_from_draft(
        &self,
        id: u32,
        body: Vec<u8>,
        original_size: usize,
    ) -> Result<Self, String> {
        if self.section_bytes(id).is_none() || original_size > SLOT_LIMIT {
            return Err("Invalid draft section or original size.".into());
        }
        let mut next = self.rebuilt(&[(id, body)], original_size)?;
        // Some loose JSAVs have just two zero bytes after the trailer and no
        // block alignment. Reuse that length if the complete result fits.
        let trailer_end = next
            .sections
            .last()
            .ok_or("Missing section table.")?
            .span
            .end
            + 4;
        if trailer_end + 2 <= original_size && original_size < next.data.len() {
            next.data.truncate(original_size);
            return Self::load(&next.data);
        }
        Ok(next)
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub fn section_bytes(&self, id: u32) -> Option<&[u8]> {
        self.sections
            .iter()
            .find(|s| s.id == id)
            .map(|s| &self.data[s.span.clone()])
    }

    pub(crate) fn section_bodies(&self) -> impl Iterator<Item = (u32, &[u8])> {
        self.sections
            .iter()
            .map(|s| (s.id, &self.data[s.span.clone()]))
    }

    pub fn section_json(&self, id: u32) -> Result<Value, String> {
        serde_json::from_slice(
            self.section_bytes(id)
                .ok_or_else(|| format!("Missing save section {id:08x}."))?,
        )
        .map_err(|e| e.to_string())
    }

    fn rebuilt(&self, replacements: &[(u32, Vec<u8>)], min_size: usize) -> Result<Self, String> {
        let mut copy = Vec::with_capacity(self.data.len());
        let mut last = 0;
        for (index, section) in self.sections.iter().enumerate() {
            copy.extend_from_slice(&self.data[last..section.span.start]);
            let body = replacements
                .iter()
                .find(|r| r.0 == section.id)
                .map_or(&self.data[section.span.clone()], |r| r.1.as_slice());
            let offset = copy.len();
            if offset + body.len() > SLOT_LIMIT {
                return Err("Edited story slot exceeds 32 MiB.".into());
            }
            copy.extend_from_slice(body);
            let entry = 16 + 20 * index;
            copy[entry + 12..entry + 16].copy_from_slice(&(offset as u32).to_le_bytes());
            copy[entry + 16..entry + 20].copy_from_slice(&(body.len() as u32).to_le_bytes());
            last = section.span.end;
        }
        copy.extend_from_slice(&self.data[last..last + 4]);
        // The game reserves a NUL, then pads to the next 16-byte boundary.
        let size = (copy.len() + 2).next_multiple_of(16).max(min_size);
        copy.resize(size, 0);
        Self::load(&copy)
    }

    /// The same slot with only the game's padding after the trailer: a reserved NUL,
    /// then 16-byte alignment. Game-written story slots keep no other reserve.
    pub(crate) fn game_aligned(&self) -> Result<Self, String> {
        self.rebuilt(&[], 0)
    }

    pub fn replace_section(&mut self, id: u32, body: Vec<u8>) -> Result<(), String> {
        let current = self
            .section_bytes(id)
            .ok_or_else(|| format!("Missing save section {id:08x}."))?;
        if current != body {
            *self = self.rebuilt(&[(id, body)], 0)?;
        }
        Ok(())
    }

    pub(crate) fn replace_preserving_size(&mut self, id: u32, body: Vec<u8>) -> Result<(), String> {
        if self.section_bytes(id).ok_or("Missing save section.")? != body {
            *self = self.rebuilt(&[(id, body)], self.data.len())?;
        }
        Ok(())
    }
    pub fn patch_section(&mut self, id: u32, operations: &[(&str, Value)]) -> Result<(), String> {
        let original = self
            .section_bytes(id)
            .ok_or_else(|| format!("Missing save section {id:08x}."))?;
        self.replace_section(id, patch_json(original, operations)?)
    }

    pub(crate) fn patch_sections(
        &mut self,
        operations: BTreeMap<u32, Vec<(String, Value)>>,
    ) -> Result<(), String> {
        let mut replacements = Vec::with_capacity(operations.len());
        for (section, edits) in operations {
            let raw = self.section_bytes(section).ok_or("Missing save section.")?;
            let refs: Vec<_> = edits
                .iter()
                .map(|(path, value)| (path.as_str(), value.clone()))
                .collect();
            let edited = patch_json(raw, &refs)?;
            if edited != raw {
                replacements.push((section, edited));
            }
        }
        if !replacements.is_empty() {
            *self = self.rebuilt(&replacements, self.data.len())?;
        }
        Ok(())
    }

    /// Append a numeric or boolean member to each named array, keeping the original tokens intact.
    pub(crate) fn append_columns(
        &mut self,
        id: u32,
        columns: &[(String, Value)],
    ) -> Result<(), String> {
        self.append_array_entries(
            id,
            columns
                .iter()
                .map(|(path, value)| (path.as_str(), std::slice::from_ref(value))),
        )
    }

    pub(crate) fn append_array_entries<'a>(
        &mut self,
        id: u32,
        arrays: impl IntoIterator<Item = (&'a str, &'a [Value])>,
    ) -> Result<(), String> {
        let section = self.section_bytes(id).ok_or("Missing inventory section.")?;
        let mut edits = BTreeMap::new();
        for (path, values) in arrays {
            if values.is_empty() {
                continue;
            }
            let token = raw_at(section, path)?;
            let interior = token
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .ok_or("Expected an inventory array.")?;
            let offset = token.as_ptr() as usize - section.as_ptr() as usize + token.len() - 1;
            let mut insert = if interior.trim().is_empty() {
                Vec::new()
            } else {
                vec![b',']
            };
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    insert.push(b',');
                }
                serde_json::to_writer(&mut insert, value).map_err(|e| e.to_string())?;
            }
            if edits.insert(offset, insert).is_some() {
                return Err("Duplicate inventory column.".into());
            }
        }
        let mut out = Vec::with_capacity(section.len() + 128);
        let mut start = 0;
        for (offset, insert) in edits {
            out.extend_from_slice(&section[start..offset]);
            out.extend_from_slice(&insert);
            start = offset;
        }
        out.extend_from_slice(&section[start..]);
        self.replace_section(id, out)
    }

    fn read_wallets(&self) -> Result<Vec<Wallet>, String> {
        let section = self.section_json(INVENTORY)?;
        let inventories = section
            .pointer(INVENTORIES)
            .and_then(Value::as_array)
            .ok_or("Unsupported inventory layout.")?;
        let mut found = Vec::new();
        for (character, inv) in inventories.iter().take(2).enumerate() {
            let Some(main) = inv.get(MAIN) else { continue };
            let quantities = number_array(main, QUANTITY)?;
            if quantities.is_empty() {
                continue;
            }
            let items = number_array(main, "$0xbe8e255c")?;
            let slots = number_array(main, "$0x12ae4287")?;
            let guids = number_array(main, "$0xb4bfeab1")?;
            let parents = number_array(main, "$0xc5730137")?;
            if [items, slots, guids, parents]
                .iter()
                .any(|a| a.len() != quantities.len())
            {
                return Err("Inconsistent inventory row lengths.".into());
            }
            let parent_guids = number_array(inv, "$0xd558e4da")?;
            let registered: HashSet<u64> = number_array(inv, "$0xabb1e011")?
                .iter()
                .filter_map(Value::as_u64)
                .collect();
            let by_guid: HashMap<_, _> = guids
                .iter()
                .enumerate()
                .filter_map(|(i, v)| Some((guid(v)?, i)))
                .collect();
            let excluded = [
                game_hash("property_storage"),
                game_hash("bank_checking"),
                game_hash("bank_savings"),
                0x72151ac3,
            ];
            let currency = game_hash("currency_cash");
            let pocket_slot = game_hash("slotid_currency_cash_20000");
            for (row, item) in items.iter().enumerate() {
                if json_u32(item) != Some(currency)
                    || json_u32(&slots[row]) != Some(pocket_slot)
                    || !registered.contains(&(((row as u64) << 4) | 1))
                {
                    continue;
                }
                let mut cursor = row;
                let mut chain = HashSet::new();
                loop {
                    if !chain.insert(cursor) {
                        return Err("Cyclic wallet inventory hierarchy.".into());
                    }
                    if json_u32(&items[cursor]).is_some_and(|id| excluded.contains(&id)) {
                        break;
                    }
                    let pi = parents[cursor]
                        .as_u64()
                        .and_then(|i| usize::try_from(i).ok());
                    let parent = pi
                        .and_then(|i| parent_guids.get(i))
                        .and_then(guid)
                        .and_then(|id| by_guid.get(&id))
                        .copied();
                    if parent.is_none() || parent == Some(cursor) {
                        found.push(Wallet {
                            character,
                            row,
                            amount: quantities[row].as_i64().ok_or("Invalid wallet quantity.")?,
                        });
                        break;
                    }
                    cursor = parent.unwrap();
                }
            }
        }
        Ok(found)
    }

    fn wallet_rows(&self) -> Result<&[Wallet], String> {
        self.cash
            .get_or_init(|| self.read_wallets())
            .as_deref()
            .map_err(Clone::clone)
    }

    pub fn wallets(&self) -> Vec<(String, i64)> {
        self.wallet_rows()
            .unwrap_or_default()
            .iter()
            .map(|w| (CHARACTERS[w.character].into(), w.amount))
            .collect()
    }

    pub fn set_cash(&mut self, character: &str, value: i64) -> Result<(), String> {
        if !(0..=20000).contains(&value) {
            return Err("Wallet cash must be between $0 and $20,000.".into());
        }
        let owner = CHARACTERS
            .iter()
            .position(|name| name.eq_ignore_ascii_case(character))
            .ok_or("Choose Lucia or Jason.")?;
        let mut before = self.wallet_rows()?.to_vec();
        let mut candidates = before.iter_mut().filter(|w| w.character == owner);
        let wallet = candidates
            .next()
            .ok_or("No supported wallet in this slot for that character.")?;
        if candidates.next().is_some() {
            return Err("Several wallets match that character.".into());
        }
        let old = wallet.amount;
        if old == value {
            return Ok(());
        }
        let quantity = format!("{INVENTORIES}/{owner}/{MAIN}/{QUANTITY}");
        let source = self.section_bytes(INVENTORY).unwrap();
        let suffix = if raw_at(source, &quantity)?.starts_with('[') {
            ""
        } else {
            "/$data"
        };
        let pointer = format!("{quantity}{suffix}/{}", wallet.row);
        let inventory = patch_json(source, &[(&pointer, value.into())])?;
        wallet.amount = value;
        let stat = self.section_json(STATS)?;
        let root = stat
            .pointer(STAT_ROOT)
            .ok_or("Unsupported statistics block.")?;
        let group = stat
            .pointer(STAT_GROUP)
            .ok_or("Missing integer statistics.")?;
        let names = root
            .get("$0x50983a95")
            .map(|_| number_array(root, "$0x50983a95"))
            .transpose()?
            .unwrap_or_default();
        let base = |name: &str, fallback: usize| -> Option<u64> {
            names
                .iter()
                .position(|v| json_u32(v) == Some(game_hash(name)))
                .or_else(|| (fallback >= names.len()).then_some(fallback))
                .map(|n| n as u64)
        };
        let pocket = base("moneyownednowpocket", 265);
        let combined = base("moneyownednow", 274);
        let values = number_array(group, STAT_VALUES)?;
        let ids = number_array(group, "$0x92f37a48")?;
        let owners = number_array(group, "$0x46be9d78")?;
        let values_path = format!(
            "{STAT_GROUP}/{STAT_VALUES}{}",
            data_suffix(&group[STAT_VALUES])
        );
        if ids.len() != values.len() || owners.len() != values.len() {
            return Err("Inconsistent statistic row lengths.".into());
        }
        let own_stat = |i: usize, target: Option<u64>| {
            target.is_some()
                && ids[i].as_u64() == target
                && owners[i].as_u64() == Some(owner as u64 + 1)
        };
        let mut mirrors: Vec<(String, Value)> = Vec::new();
        for i in 0..values.len() {
            if own_stat(i, pocket) && values[i].as_i64() == Some(old) {
                mirrors.push((format!("{values_path}/{i}"), value.into()));
            }
        }
        let mut changes = vec![(INVENTORY, inventory)];
        if !mirrors.is_empty() {
            for (i, v) in values.iter().enumerate() {
                if own_stat(i, combined) {
                    let current = v.as_i64().ok_or("Invalid combined wallet statistic.")?;
                    if current >= old {
                        let total = current
                            .checked_sub(old)
                            .and_then(|v| v.checked_add(value))
                            .ok_or("Combined wallet statistic would overflow.")?;
                        mirrors.push((format!("{values_path}/{i}"), total.into()));
                    }
                }
            }
            let ops: Vec<_> = mirrors
                .iter()
                .map(|(p, v)| (p.as_str(), v.clone()))
                .collect();
            changes.push((STATS, patch_json(self.section_bytes(STATS).unwrap(), &ops)?));
        }
        let updated = self.rebuilt(&changes, 0)?;
        if updated.wallet_rows()? != before {
            return Err("The edited wallet failed read-back verification.".into());
        }
        *self = updated;
        Ok(())
    }
}

/// A story slot made from the sections of `base` plus `extra`, for tests.
#[cfg(test)]
pub(crate) fn with_extra_sections(base: &Save, extra: Vec<(u32, Vec<u8>)>) -> Save {
    let mut bodies: Vec<(u32, Vec<u8>)> = base
        .section_bodies()
        .map(|(id, body)| (id, body.to_vec()))
        .collect();
    bodies.extend(extra);
    let mut data = b"JSAV\x03\0\0\0".to_vec();
    data.extend((bodies.len() as u32).to_le_bytes());
    data.extend(0u32.to_le_bytes());
    let mut offset = 16 + 20 * bodies.len();
    for (id, body) in &bodies {
        for word in [*id, 0, 0, offset as u32, body.len() as u32] {
            data.extend(word.to_le_bytes());
        }
        offset += body.len();
    }
    for (_, body) in &bodies {
        data.extend(body);
    }
    data.extend(b"]\r\n}\0\0");
    Save::load(&data).expect("synthetic story slot")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    const SAMPLE: &[u8] = include_bytes!("../fixtures/studio-wallet.jsav");

    #[test]
    fn opens_four_existing_fixture_formats_without_changing_a_byte() {
        for fixture in [
            include_bytes!("../fixtures/character-story.jsav").as_slice(),
            include_bytes!("../fixtures/wardrobe-story.jsav").as_slice(),
            include_bytes!("../fixtures/armory-story.jsav").as_slice(),
            include_bytes!("../fixtures/garage-story.jsav").as_slice(),
        ] {
            assert_eq!(Save::load(fixture).unwrap().bytes(), fixture);
        }
    }

    #[test]
    fn wallet_exports_match_the_independent_reference_byte_for_byte() {
        for (who, change, expected_digest) in [
            (
                "lucia",
                1250,
                "9fe9becaad8f96125711623571fb5379e1823b407bf1e81e77704b9a55e186ee",
            ),
            (
                "jason",
                0,
                "e45d01d9d688dea7542c35b22812dc96af0e5524d8914173acd06c85576c32f0",
            ),
        ] {
            let mut save = Save::load(SAMPLE).unwrap();
            assert_eq!(
                save.wallets(),
                vec![("lucia".into(), 500), ("jason".into(), 725)]
            );
            save.set_cash(who, change).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(save.bytes())),
                expected_digest
            );
            assert!(
                Save::load(&save.bytes())
                    .unwrap()
                    .wallets()
                    .contains(&(who.into(), change))
            );
        }
    }

    #[test]
    fn matching_cash_on_both_characters_keeps_each_stat_mirror_separate() {
        let mut save = Save::load(SAMPLE).unwrap();
        save.set_cash("Jason", 500).unwrap();
        save.set_cash("Lucia", 10).unwrap();
        let stats = save.section_json(STATS).unwrap();
        let group = stats.pointer(STAT_GROUP).unwrap();
        assert_eq!(
            number_array(group, STAT_VALUES).unwrap(),
            [10, 15010, 500, 15500, 15000].map(Value::from)
        );
        let before = save.bytes();
        assert!(save.set_cash("Lucia", 20001).is_err());
        save.set_cash("jason", 500).unwrap();
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn stash_cash_and_unregistered_cash_are_not_wallets() {
        let mut save = Save::load(SAMPLE).unwrap();
        let root_item = format!("{INVENTORIES}/0/{MAIN}/$0xbe8e255c/$data/0");
        let index = format!("{INVENTORIES}/1/$0xabb1e011/$data/1");
        save.patch_section(
            INVENTORY,
            &[
                (&root_item, game_hash("property_storage").into()),
                (&index, 0.into()),
            ],
        )
        .unwrap();
        assert!(save.wallets().is_empty());
        assert!(save.set_cash("lucia", 10).is_err());
    }

    #[test]
    fn invalid_table_and_failed_mirror_edit_preserve_the_source() {
        for data in [&SAMPLE[..20], &[SAMPLE, b"!"].concat(), b"bad"] {
            assert!(Save::load(data).is_err());
        }
        let mut corrupt = SAMPLE.to_vec();
        let first = word(&corrupt, 16);
        corrupt[36..40].copy_from_slice(&first.to_le_bytes());
        assert!(Save::load(&corrupt).is_err());
        let mut save = Save::load(SAMPLE).unwrap();
        let path = format!("{STAT_GROUP}/{STAT_VALUES}/$data");
        save.patch_section(STATS, &[(&path, Value::Array(vec![]))])
            .unwrap();
        let before = save.bytes();
        assert!(save.set_cash("lucia", 123).is_err());
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn targeted_json_edits_preserve_unrelated_object_order_and_number_spelling() {
        let data = br#"{ "z" : [ 2e-1, {"a/b":3.0000,"keep":"original"} ], "a" : 17 }"#;
        let result = patch_json(data, &[("/z/1/a~1b", 9.into())]).unwrap();
        assert_eq!(
            result,
            br#"{ "z" : [ 2e-1, {"a/b":9,"keep":"original"} ], "a" : 17 }"#
        );
        assert!(patch_json(data, &[("/z", Value::Null), ("/z/1", 10.into())]).is_err());
    }
}
