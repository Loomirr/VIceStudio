//! Save discovery tables. Each type stores parallel keys and flags.
use crate::save::Save;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) const SECTION: u32 = 0xdbf71c51;
const ROOT: &str = "/$0x7a47cb05/$0xdbf71c51/$0x1b02caf4";
const TYPE: &str = "$0x53786a88";
const NAMES: &str = "$0x872289a1";
const FLAGS: &str = "$0x4b621302";

fn array(value: &Value) -> Result<&[Value], String> {
    if value["$content"] != "int_array" {
        return Err("Unrecognized compendium columns.".into());
    }
    match value.get("$data") {
        None => Ok(&[]),
        Some(data) => data
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| "Invalid compendium array.".into()),
    }
}

pub(crate) struct Memory {
    kind: u32,
    index: usize,
    pub(crate) entries: Vec<(u32, u32)>,
}

impl Memory {
    pub(crate) fn read(save: &Save, kind: u32) -> Result<Self, String> {
        let doc = save.section_json(SECTION)?;
        let groups = doc
            .pointer(ROOT)
            .and_then(Value::as_array)
            .ok_or("The compendium tables are missing.")?;
        let mut rows = groups
            .iter()
            .enumerate()
            .filter(|(_, row)| row[TYPE] == kind);
        let (index, row) = rows.next().ok_or("This compendium table is missing.")?;
        if rows.next().is_some() {
            return Err("This compendium table is ambiguous.".into());
        }
        let names = array(&row[NAMES])?;
        let flags = array(&row[FLAGS])?;
        if names.len() != flags.len() {
            return Err("The compendium columns have different lengths.".into());
        }
        let entries = names
            .iter()
            .zip(flags)
            .map(|(id, flag)| {
                let id = id
                    .as_i64()
                    .filter(|n| (i32::MIN as i64..=u32::MAX as i64).contains(n))
                    .ok_or("Invalid compendium identity.")? as u32;
                let flag = flag
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or("Invalid compendium flag.")?;
                Ok::<_, String>((id, flag))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            kind,
            index,
            entries,
        })
    }

    pub(crate) fn by_id(&self) -> BTreeMap<u32, u32> {
        self.entries.iter().copied().collect()
    }

    pub(crate) fn append(&self, save: &mut Save, add: &[u32], flag: u32) -> Result<(), String> {
        if add.is_empty() {
            return Ok(());
        }
        if !matches!(flag, 1 | 3) {
            return Err("Unsupported new discovery flag.".into());
        }
        let fresh = Self::read(save, self.kind)?;
        if fresh.index != self.index || fresh.entries != self.entries {
            return Err("The compendium changed while editing.".into());
        }
        let mut seen = self.by_id();
        if add.iter().any(|&key| seen.insert(key, flag).is_some()) {
            return Err("A compendium entry is already recorded.".into());
        }
        let path = format!("{ROOT}/{}", self.index);
        let mut expected = save.section_json(SECTION)?;
        let row = expected
            .pointer_mut(&path)
            .ok_or("The compendium table moved.")?;
        for (field, values) in [(NAMES, add.to_vec()), (FLAGS, vec![flag; add.len()])] {
            let mut column = array(&row[field])?.to_vec();
            column.extend(values.into_iter().map(|value| json!(value)));
            row[field]["$data"] = json!(column);
        }
        let mut edited = save.clone();
        let row = expected.pointer(&path).unwrap();
        edited.patch_section(
            SECTION,
            &[
                (&format!("{path}/{NAMES}"), row[NAMES].clone()),
                (&format!("{path}/{FLAGS}"), row[FLAGS].clone()),
            ],
        )?;
        if edited.section_json(SECTION)? != expected
            || Self::read(&edited, self.kind)?.by_id() != seen
        {
            return Err("The compendium append failed read-back.".into());
        }
        *save = edited;
        Ok(())
    }
}
