//! Remove registered leaf rows while keeping GUID identities and parent links intact.
use super::{GUID, ITEMS, LAYOUT, LISTS, PARENT, PARENTS, guid, weapons::rows};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn array(column: &Value) -> Result<(&[Value], &'static str), String> {
    if let Some(values) = column.as_array() {
        return Ok((values, ""));
    }
    if !matches!(
        column["$content"].as_str(),
        Some("int_array" | "int64_array" | "char_array")
    ) {
        return Err(LAYOUT.into());
    }
    match column.get("$data") {
        Some(values) => Ok((values.as_array().ok_or(LAYOUT)?, "/$data")),
        None => Ok((&[], "/$data")),
    }
}

pub(crate) fn remove_inventory_leaves(
    inv: &Value,
    root: &str,
    victims: &[(usize, usize)],
    allowed_empty_parents: &[u32],
) -> Result<Vec<(String, Value)>, String> {
    let mut drop = BTreeMap::<usize, BTreeSet<usize>>::new();
    for &(list, index) in victims {
        if list >= LISTS.len() || !drop.entry(list).or_default().insert(index) {
            return Err("Duplicate or invalid inventory removal row.".into());
        }
    }
    if drop.is_empty() {
        return Ok(Vec::new());
    }
    let rows_by_list = (0..LISTS.len())
        .map(|list| rows(inv, list))
        .collect::<Result<Vec<_>, _>>()?;
    for (list, indices) in &drop {
        for index in indices {
            let victim = rows_by_list[*list].get(*index).ok_or(LAYOUT)?;
            if rows_by_list
                .iter()
                .flatten()
                .any(|row| row.parent == victim.guid)
            {
                return Err("An item selected for removal owns other inventory rows.".into());
            }
        }
    }
    let (parents, parent_suffix) = array(&inv[PARENTS])?;
    let mut used = BTreeSet::new();
    for (list, key) in LISTS.into_iter().enumerate() {
        for (index, pointer) in array(&inv[key][PARENT])?.0.iter().enumerate() {
            let parent = pointer
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .filter(|&p| p < parents.len())
                .ok_or(LAYOUT)?;
            if !drop
                .get(&list)
                .is_some_and(|indices| indices.contains(&index))
            {
                used.insert(parent);
            }
        }
    }
    let mut remap = vec![None; parents.len()];
    let mut kept_parents = Vec::new();
    for (index, value) in parents.iter().enumerate() {
        if used.contains(&index) {
            remap[index] = Some(kept_parents.len());
            kept_parents.push(value.clone());
        } else {
            let parent = guid(value)?;
            if !rows_by_list[0]
                .iter()
                .any(|row| row.guid == parent && allowed_empty_parents.contains(&row.item))
            {
                return Err("An unexpected inventory container would be left empty.".into());
            }
        }
    }
    let compacted = kept_parents.len() != parents.len();
    let mut edits = Vec::new();
    if compacted {
        edits.push((
            format!("{root}/{PARENTS}{parent_suffix}"),
            Value::Array(kept_parents),
        ));
    }
    for (list, list_key) in LISTS.into_iter().enumerate() {
        let columns = inv[list_key].as_object().ok_or(LAYOUT)?;
        let dropping = drop.get(&list);
        let n = array(&inv[list_key][GUID])?.0.len();
        for (key, column) in columns {
            if dropping.is_none() && !(compacted && key == PARENT) {
                continue;
            }
            let (previous, suffix) = array(column)?;
            if previous.len() != n {
                return Err(LAYOUT.into());
            }
            let mut after = Vec::with_capacity(previous.len());
            for (index, value) in previous.iter().enumerate() {
                if dropping.is_some_and(|indices| indices.contains(&index)) {
                    continue;
                }
                if key == PARENT && compacted {
                    let parent = value
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .and_then(|n| remap.get(n))
                        .copied()
                        .flatten()
                        .ok_or(LAYOUT)?;
                    after.push(Value::from(parent));
                } else {
                    after.push(value.clone());
                }
            }
            if after != previous {
                edits.push((
                    format!("{root}/{list_key}/{key}{suffix}"),
                    Value::Array(after),
                ));
            }
        }
    }
    let (old_registry, suffix) = array(&inv[ITEMS])?;
    let mut registry = Vec::new();
    for value in old_registry {
        let entry = value.as_u64().ok_or(LAYOUT)?;
        if let Some(indices) = drop.get(&((entry & 15).checked_sub(1).ok_or(LAYOUT)? as usize)) {
            let index = usize::try_from(entry >> 4).map_err(|_| LAYOUT)?;
            if !indices.contains(&index) {
                registry.push(Value::from(
                    entry - ((indices.range(..index).count() as u64) << 4),
                ));
            }
        } else {
            registry.push(value.clone());
        }
    }
    edits.push((format!("{root}/{ITEMS}{suffix}"), Value::Array(registry)));
    Ok(edits)
}
