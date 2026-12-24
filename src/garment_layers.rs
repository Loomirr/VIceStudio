//! Lossless reader/editor for decoration attachments in native wardrobe rows.
//!
//! `serde_json::Value` is intentionally avoided: game objects can contain
//! repeated `$0x063fa3f2` keys, and normalizing them would lose attachments.
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

const TAGS: &str = "$0x12f85293";
const TAG_KEY: &str = "$key";
const DECORATION: &str = "$0x063fa3f2";
const DATA: &str = "$data";
const STATE: &str = "$0x3eaddcd7";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Layer {
    pub(crate) id: u32,
    /// `None` is a garment-level decoration; `Some` is a state-level style.
    pub(crate) state: Option<u32>,
}

#[derive(Debug)]
struct Node {
    start: usize,
    end: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Object(Vec<Member>),
    Array(Vec<Node>),
    String(String),
    Other,
}

#[derive(Debug)]
struct Member {
    key: String,
    key_start: usize,
    value: Node,
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.at < self.bytes.len() && self.bytes[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn string(&mut self) -> Result<(usize, usize, String), String> {
        self.ws();
        let start = self.at;
        if self.bytes.get(self.at) != Some(&b'"') {
            return Err("Expected JSON string".into());
        }
        self.at += 1;
        let mut escaped = false;
        while self.at < self.bytes.len() {
            let b = self.bytes[self.at];
            self.at += 1;
            if escaped {
                escaped = false;
                continue;
            }
            if b == b'\\' {
                escaped = true;
                continue;
            }
            if b == b'"' {
                let raw =
                    std::str::from_utf8(&self.bytes[start..self.at]).map_err(|e| e.to_string())?;
                let value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
                return Ok((start, self.at, value));
            }
        }
        Err("Unterminated JSON string".into())
    }

    fn value(&mut self) -> Result<Node, String> {
        self.ws();
        let start = self.at;
        let Some(&first) = self.bytes.get(self.at) else {
            return Err("Missing JSON value".into());
        };
        let kind = match first {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                self.ws();
                if self.bytes.get(self.at) != Some(&b'}') {
                    loop {
                        let (key_start, _, key) = self.string()?;
                        self.ws();
                        if self.bytes.get(self.at) != Some(&b':') {
                            return Err("Expected ':'".into());
                        }
                        self.at += 1;
                        let value = self.value()?;
                        members.push(Member {
                            key,
                            key_start,
                            value,
                        });
                        self.ws();
                        match self.bytes.get(self.at) {
                            Some(b',') => self.at += 1,
                            Some(b'}') => break,
                            _ => return Err("Expected ',' or '}'".into()),
                        }
                    }
                }
                if self.bytes.get(self.at) != Some(&b'}') {
                    return Err("Unclosed object".into());
                }
                self.at += 1;
                Kind::Object(members)
            }
            b'[' => {
                self.at += 1;
                let mut values = Vec::new();
                self.ws();
                if self.bytes.get(self.at) != Some(&b']') {
                    loop {
                        values.push(self.value()?);
                        self.ws();
                        match self.bytes.get(self.at) {
                            Some(b',') => self.at += 1,
                            Some(b']') => break,
                            _ => return Err("Expected ',' or ']'".into()),
                        }
                    }
                }
                if self.bytes.get(self.at) != Some(&b']') {
                    return Err("Unclosed array".into());
                }
                self.at += 1;
                Kind::Array(values)
            }
            b'"' => {
                let (_, end, text) = self.string()?;
                self.at = end;
                Kind::String(text)
            }
            _ => {
                while self.at < self.bytes.len()
                    && !self.bytes[self.at].is_ascii_whitespace()
                    && !matches!(self.bytes[self.at], b',' | b']' | b'}')
                {
                    self.at += 1;
                }
                if self.at == start {
                    return Err("Invalid JSON token".into());
                }
                Kind::Other
            }
        };
        Ok(Node {
            start,
            end: self.at,
            kind,
        })
    }
}

fn parse(raw: &str) -> Result<Node, String> {
    serde_json::from_str::<&serde_json::value::RawValue>(raw).map_err(|e| e.to_string())?;
    let mut parser = Parser {
        bytes: raw.as_bytes(),
        at: 0,
    };
    let root = parser.value()?;
    parser.ws();
    if parser.at != raw.len() {
        return Err("Trailing data after JSON row".into());
    }
    if !matches!(&root.kind, Kind::Object(_)) {
        return Err("Expected one appearance object".into());
    }
    Ok(root)
}

fn word(node: &Node) -> Result<u32, String> {
    let string = match &node.kind {
        Kind::String(value) => value,
        Kind::Object(fields) => {
            let data = fields
                .iter()
                .find(|field| field.key == DATA)
                .ok_or("Typed word has no $data")?;
            let Kind::String(value) = &data.value.kind else {
                return Err("Typed word is not hexadecimal".into());
            };
            value
        }
        _ => return Err("Expected hexadecimal decoration value".into()),
    };
    let digits = string.strip_prefix("0x").ok_or("Missing 0x prefix")?;
    if digits.len() != 8 {
        return Err("Expected 32-bit hexadecimal value".into());
    }
    u32::from_str_radix(digits, 16).map_err(|e| e.to_string())
}

/// Conservatively recognize a garment word in any value of a saved outfit.
/// Parse strings so escaped spellings and uppercase hexadecimal digits compare numerically.
pub(super) fn mentions_word(raw: &str, wanted: u32) -> Result<bool, String> {
    fn contains(node: &Node, wanted: u32) -> bool {
        match &node.kind {
            Kind::Object(members) => members.iter().any(|member| contains(&member.value, wanted)),
            Kind::Array(items) => items.iter().any(|item| contains(item, wanted)),
            Kind::String(_) => word(node) == Ok(wanted),
            Kind::Other => false,
        }
    }
    Ok(contains(&parse(raw)?, wanted))
}

fn removed_runs(indices: &[usize], len: usize) -> Vec<(usize, usize)> {
    let mut sorted = indices.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut runs = Vec::new();
    for i in sorted {
        if let Some((_, end)) = runs.last_mut()
            && *end == i
        {
            *end += 1;
        } else {
            runs.push((i, i + 1));
        }
    }
    runs.into_iter()
        .filter(|(start, end)| *start < *end && *end <= len)
        .collect()
}

fn array_removal_ranges(nodes: &[Node], indices: &[usize]) -> Vec<Range<usize>> {
    removed_runs(indices, nodes.len())
        .into_iter()
        .map(|(start, end)| {
            if start == 0 && end == nodes.len() {
                nodes[start].start..nodes[end - 1].end
            } else if start == 0 {
                nodes[start].start..nodes[end].start
            } else {
                nodes[start - 1].end..nodes[end - 1].end
            }
        })
        .collect()
}

fn member_removal_ranges(members: &[Member], indices: &[usize]) -> Vec<Range<usize>> {
    removed_runs(indices, members.len())
        .into_iter()
        .map(|(start, end)| {
            if start == 0 && end == members.len() {
                members[start].key_start..members[end - 1].value.end
            } else if start == 0 {
                members[start].key_start..members[end].key_start
            } else {
                members[start - 1].value.end..members[end - 1].value.end
            }
        })
        .collect()
}

fn analyze(
    node: &Node,
    state: Option<u32>,
    hidden: Option<&BTreeSet<u32>>,
    layers: &mut Vec<Layer>,
    edits: &mut Vec<Range<usize>>,
) -> Result<(), String> {
    match &node.kind {
        Kind::Object(members) => {
            let has_decoration_scope = members.iter().any(|m| m.key == TAGS);
            let local_state = if has_decoration_scope {
                members
                    .iter()
                    .find(|m| m.key == STATE)
                    .map(|m| word(&m.value))
                    .transpose()?
                    .or(state)
            } else {
                state
            };
            for member in members.iter().filter(|m| m.key == TAGS) {
                let Kind::Array(groups) = &member.value.kind else {
                    return Err("Decoration tags are not an array".into());
                };
                let mut removed_groups = Vec::new();
                for (gi, group) in groups.iter().enumerate() {
                    let Kind::Object(fields) = &group.kind else {
                        return Err("Decoration tag is not an object".into());
                    };
                    let is_decoration = fields.iter().find(|f| f.key == TAG_KEY).is_some_and(|f| {
                        matches!(&f.value.kind,
                            Kind::String(value) if value.eq_ignore_ascii_case("0xd9f1087b"))
                    });
                    if !is_decoration {
                        continue;
                    }
                    let values: Vec<_> = fields
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.key == DECORATION)
                        .collect();
                    let mut removed = Vec::new();
                    for (fi, field) in &values {
                        let Kind::Object(data) = &field.value.kind else {
                            return Err("Decoration value is not an object".into());
                        };
                        let value = data
                            .iter()
                            .find(|f| f.key == DATA)
                            .ok_or("Decoration value has no $data")?;
                        let id = word(&value.value)?;
                        layers.push(Layer {
                            id,
                            state: local_state,
                        });
                        if hidden.is_some_and(|set| set.contains(&id)) {
                            removed.push(*fi);
                        }
                    }
                    if hidden.is_some() {
                        if !removed.is_empty() {
                            if removed.len() == values.len() {
                                removed_groups.push(gi);
                            } else {
                                edits.extend(member_removal_ranges(fields, &removed));
                            }
                        }
                    }
                }
                if hidden.is_some() {
                    edits.extend(array_removal_ranges(groups, &removed_groups));
                }
            }
            for member in members {
                analyze(&member.value, local_state, hidden, layers, edits)?;
            }
        }
        Kind::Array(items) => {
            for item in items {
                analyze(item, state, hidden, layers, edits)?;
            }
        }
        Kind::String(_) | Kind::Other => {}
    }
    Ok(())
}

/// Return every attachment value, retaining repeated tag values as occurrences.
pub(crate) fn inspect(raw: &str) -> Result<Vec<Layer>, String> {
    let root = parse(raw)?;
    let mut layers = Vec::new();
    analyze(&root, None, None, &mut layers, &mut Vec::new())?;
    Ok(layers)
}

const MAX_CACHED_ROWS: usize = 4096;
const MAX_CACHED_OCCURRENCES: usize = 32;

type RowIdentity = (usize, usize);

#[derive(Default)]
struct LayerCache {
    rows: HashMap<RowIdentity, Arc<[Layer]>>,
    insertion_order: VecDeque<RowIdentity>,
}

impl LayerCache {
    fn get(&mut self, source: &'static str) -> Arc<[Layer]> {
        // Every caller supplies the original static render token. Its address
        // and length distinguish source variants without hashing the JSON.
        let key = (source.as_ptr() as usize, source.len());
        if let Some(layers) = self.rows.get(&key) {
            return Arc::clone(layers);
        }
        let layers: Arc<[Layer]> = inspect(source).unwrap_or_default().into();
        if layers.len() <= MAX_CACHED_OCCURRENCES {
            if self.rows.len() == MAX_CACHED_ROWS {
                let oldest = self.insertion_order.pop_front().expect("full layer cache");
                self.rows.remove(&oldest);
            }
            self.insertion_order.push_back(key);
            self.rows.insert(key, Arc::clone(&layers));
        }
        layers
    }
}

pub(super) fn cached_ids(source: &'static str, state: u32) -> BTreeSet<u32> {
    static CACHE: OnceLock<Mutex<LayerCache>> = OnceLock::new();
    let layers = CACHE
        .get_or_init(|| Mutex::new(LayerCache::default()))
        .lock()
        .expect("layer cache lock")
        .get(source);
    layers
        .iter()
        .filter(|layer| layer.state.is_none_or(|scope| scope == state))
        .map(|layer| layer.id)
        .collect()
}
/// Remove selected attachment values without normalizing any surrounding JSON.
pub(crate) fn suppress(raw: &str, hidden: &BTreeSet<u32>) -> Result<String, String> {
    if hidden.is_empty() {
        parse(raw)?;
        return Ok(raw.to_owned());
    }
    let root = parse(raw)?;
    let mut layers = Vec::new();
    let mut edits = Vec::new();
    analyze(&root, None, Some(hidden), &mut layers, &mut edits)?;
    let present: BTreeSet<_> = layers.iter().map(|layer| layer.id).collect();
    if !hidden.is_subset(&present) {
        return Err("A selected decoration is not present".into());
    }
    edits.sort_by_key(|range| range.start);
    if edits.windows(2).any(|pair| pair[0].end > pair[1].start) {
        return Err("Overlapping decoration edits".into());
    }
    let mut result = raw.to_owned();
    for range in edits.into_iter().rev() {
        result.replace_range(range, "");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r#"{"unknown":{"keep":"\u0061"},"$0x12f85293":[{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x6d48fc16"},"$0x063fa3f2":{"$data":"0x12345678"}},{"$key":"0x002f77d9","$0x063fa3f2":{"$data":"0xdeadbeef"}}],"tail":7}"#;

    #[test]
    fn reads_and_suppresses_duplicate_keys_losslessly() {
        assert_eq!(
            inspect(ROW).unwrap(),
            [
                Layer {
                    id: 0x6d48fc16,
                    state: None
                },
                Layer {
                    id: 0x12345678,
                    state: None
                }
            ]
        );
        let result = suppress(ROW, &BTreeSet::from([0x6d48fc16])).unwrap();
        assert!(result.contains("\\u0061"));
        assert!(result.contains("\"$0x063fa3f2\":{\"$data\":\"0x12345678\"}"));
        assert!(!result.contains("\"$data\":\"0x6d48fc16\""));
        assert_eq!(suppress(&result, &BTreeSet::new()).unwrap(), result);
        assert!(suppress(ROW, &BTreeSet::from([0xabcdef01])).is_err());
    }

    #[test]
    fn whole_decoration_group_is_removed_but_other_tags_survive() {
        let result = suppress(ROW, &BTreeSet::from([0x6d48fc16, 0x12345678])).unwrap();
        assert!(!result.contains("0xd9f1087b"));
        assert!(result.contains("0x002f77d9"));
        assert!(result.contains("0xdeadbeef"));
    }

    #[test]
    fn state_level_styles_retain_their_state_and_duplicate_values() {
        let row = r#"{"$0xebacf18c":[{"$0x3eaddcd7":{"$data":"0x44e21c90"},"$0x12f85293":[{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x11111111"},"$0x063fa3f2":{"$data":"0x22222222"}}]}]}"#;
        assert_eq!(
            inspect(row).unwrap(),
            [
                Layer {
                    id: 0x11111111,
                    state: Some(0x44e21c90)
                },
                Layer {
                    id: 0x22222222,
                    state: Some(0x44e21c90)
                },
            ]
        );
        let changed = suppress(row, &BTreeSet::from([0x11111111])).unwrap();
        assert!(changed.contains("0x22222222"));
        assert!(!changed.contains("0x11111111"));
        assert_eq!(
            inspect(&changed).unwrap(),
            [Layer {
                id: 0x22222222,
                state: Some(0x44e21c90)
            }]
        );
    }

    #[test]
    fn full_native_closet_archive_coverage() {
        // Use the same build-provided archive in both normal/local and
        // portable builds; never depend on a checkout-local target file.
        let rows = super::super::npc_clothing::archive();
        let mut count = 0;
        for prefix in 0..=255u8 {
            let source = super::super::kit_batch(prefix);
            let batch = super::super::kit_rows(prefix);
            for raw in super::super::original_rows(source).unwrap() {
                let value: serde_json::Value = serde_json::from_str(raw).unwrap();
                let key = super::super::hash(&value[super::super::GARMENT]["$data"]).unwrap();
                assert_eq!((key >> 24) as u8, prefix);
                assert!(batch.contains_key(&key));
                inspect(raw).unwrap();
                count += 1;
            }
        }
        assert_eq!(count, 12291);
        for source in [include_str!("../assets/cast-layers.json")] {
            for row in super::super::original_rows(source).unwrap() {
                inspect(row).unwrap();
            }
        }
        let mut printed = 0;
        let mut stacked = 0;
        let mut styles = 0;
        for (&id, row) in rows {
            let layers = inspect(row.record)
                .unwrap_or_else(|e| panic!("wardrobe archive row {id:08x}: {e}"));
            printed += usize::from(!layers.is_empty());
            stacked += usize::from(layers.len() > 1);
            styles += row.states.len();
            for choice in &layers {
                let result = suppress(row.record, &BTreeSet::from([choice.id])).unwrap();
                let expected: Vec<_> = layers
                    .iter()
                    .copied()
                    .filter(|l| l.id != choice.id)
                    .collect();
                assert_eq!(inspect(&result).unwrap(), expected);
            }
        }
        eprintln!(
            "{} archive items, {styles} states, {printed} decorated, {stacked} stacked",
            rows.len()
        );
        if rows.len() == 24585 {
            assert_eq!((printed, stacked), (2757, 21));
        }
    }
}

#[cfg(test)]
mod token_regressions {
    use super::*;

    #[test]
    fn duplicate_decoration_members_and_groups_keep_other_attachments_in_order() {
        let row = concat!(
            r#"{"$0x12f85293":["#,
            r#"{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x11223344"},"#,
            r#""$0x063fa3f2":{"$data":"0x55667788"},"$0x063fa3f2":{"$data":"0x11223344"} },"#,
            r#"{"$key":"0x002f77d9","$0x063fa3f2":{"$data":"0x11223344"}},"#,
            r#"{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x11223344"}},"#,
            r#"{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x55667788"}}],"#,
            r#""tail":{"keep":"\u0061"}}"#,
        );
        let expected = concat!(
            r#"{"$0x12f85293":["#,
            r#"{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x55667788"} },"#,
            r#"{"$key":"0x002f77d9","$0x063fa3f2":{"$data":"0x11223344"}},"#,
            r#"{"$key":"0xd9f1087b","$0x063fa3f2":{"$data":"0x55667788"}}],"#,
            r#""tail":{"keep":"\u0061"}}"#,
        );
        let hidden = BTreeSet::from([0x11223344]);
        assert_eq!(inspect(row).unwrap().len(), 5);
        assert_eq!(suppress(row, &hidden).unwrap(), expected);
        assert_eq!(
            inspect(expected).unwrap(),
            [Layer {
                id: 0x55667788,
                state: None
            }; 2],
        );
    }

    #[test]
    fn reference_scan_sees_escaped_and_duplicate_member_values() {
        assert!(mentions_word(r#"{"kit":["0xC3\u0045EC7E4"]}"#, 0xc3eec7e4).unwrap());
        assert!(mentions_word(r#"{"kit":"0xc3eec7e4","kit":"0xc3eec7e5"}"#, 0xc3eec7e4,).unwrap());
        assert!(!mentions_word(r#"{"0xc3eec7e4":"ordinary text"}"#, 0xc3eec7e4).unwrap());
    }
}
