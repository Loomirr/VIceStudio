// Compare a re-saved slot even when the normal editor refuses its changed
// appearance. Never normalize the active links while producing this report.
use super::*;
fn player(doc: &Value, body: Body) -> Result<&Value, String> {
    let mut items = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing players.")?
        .iter()
        .filter(|p| hash(&p["$key"]) == Some(body.player()));
    let p = items.next().ok_or("No matching player.")?;
    if items.next().is_some() {
        return Err("Duplicate player.".into());
    }
    Ok(p)
}
fn record(p: &Value, key: u32) -> Result<&[Value], String> {
    let mut rows = p[RECORDS]
        .as_array()
        .ok_or("Missing records.")?
        .iter()
        .filter(|r| hash(&r["$key"]) == Some(key));
    let row = rows.next().ok_or("Missing outfit or look.")?;
    if rows.next().is_some() {
        return Err("Duplicate record.".into());
    }
    Ok(row[KITS].as_array().ok_or("Missing kit list.")?)
}
fn kit(v: &Value) -> Option<u32> {
    hash(&v[KIT]["$data"])
}
// Render rows may have repeated fields. Preserve them when checking if the
// game rewrote a row, even when a parsed JSON object would compare equal.
fn raw_cache(save: &Save, body: Body) -> Result<Vec<&str>, String> {
    let doc = save.section_json(APPEARANCE)?;
    let p = player(&doc, body)?;
    let index = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().position(|r| std::ptr::eq(p, r)))
        .ok_or("Missing character.")?;
    let raw = raw_at(
        save.section_bytes(APPEARANCE)
            .ok_or("Missing appearance.")?,
        &format!("{PLAYERS}/{index}/{CACHE}"),
    )?;
    let entries: Vec<&serde_json::value::RawValue> =
        serde_json::from_str(raw).map_err(|e| e.to_string())?;
    Ok(entries.into_iter().map(|r| r.get()).collect())
}
fn style(save: &Save, body: Body) -> String {
    match crate::appearance::barber::current_item(save, body, 0x68146fbf) {
        Ok(None) => "none".into(),
        Ok(Some(0xc19cac13)) if body == Body::Jason => "Kodak dreads".into(),
        Ok(Some(k)) => crate::appearance::kits()
            .get(&k)
            .map(|v| v.name.to_string())
            .unwrap_or_else(|| format!("{k:08X}")),
        Err(_) => "unknown".into(),
    }
}
pub(super) fn compare(before: &Save, after: &Save, body: Body) -> Result<String, String> {
    let (a, b) = (
        before.section_json(APPEARANCE)?,
        after.section_json(APPEARANCE)?,
    );
    let (a, b) = (player(&a, body)?, player(&b, body)?);
    let heads = |p: &Value| -> Result<Vec<u32>, String> {
        Ok(record(p, BASE_LOOK)?
            .iter()
            .filter_map(kit)
            .filter(|&k| face(k).is_some())
            .collect())
    };
    let (old, new) = (heads(a)?, heads(b)?);
    let [target] = old.as_slice() else {
        return Err("Expected one recognized face.".into());
    };
    let label = |h: &[u32], cache: &[Value], worn: &[Value]| match h {
        [presets::KB] if presets::npc::hitman(cache) => "Niko (cache variant)",
        [presets::KB]
            if presets::check_kodak(cache, &Value::Array(worn.to_vec()).to_string()).is_err() =>
        {
            "Shared head (incomplete)"
        }
        [id] => face(*id).map(|v| v.1).unwrap_or("unknown"),
        _ => "ambiguous",
    };
    let (worn, returned) = (record(a, WORN)?, record(b, WORN)?);
    let cache_a = a[CACHE].as_array().ok_or("Missing original cache.")?;
    let cache_b = b[CACHE].as_array().map(Vec::as_slice).unwrap_or_default();
    let raw_a = raw_cache(before, body)?;
    let raw_b = raw_cache(after, body)?;
    let same = |row: &Value| {
        let Some(pos) = cache_a.iter().position(|v| std::ptr::eq(row, v)) else {
            return false;
        };
        cache_b
            .iter()
            .zip(&raw_b)
            .filter(|(e, _)| kit(e) == kit(row))
            .map(|(_, s)| s)
            .eq([&raw_a[pos]])
    };
    let refs: Vec<_> = cache_a
        .iter()
        .filter(|r| kit(r).is_some_and(|k| k != 0 && worn.iter().any(|w| kit(w) == Some(k))))
        .collect();
    let render = match cache_a.iter().find(|r| kit(r) == Some(*target)) {
        None => "no reference",
        Some(row) if same(row) => "matches",
        _ if cache_b.iter().any(|r| kit(r) == Some(*target)) => "changed",
        _ => "missing",
    };
    let links = LINKS
        .iter()
        .filter(|&&k| hash(&b[k]["$data"]) == Some(WORN))
        .count();
    let mut details = String::new();
    let hair = match (body, *target) {
        (Body::Jason, presets::KB) if !presets::npc::hitman(cache_a) => Some(0xc19cac13),
        (Body::Lucia, 0xda41b1ae) => Some(0x4f8b73eb),
        _ => None,
    };
    if let Some(hair) = hair {
        for (label, id) in [("Face", *target), ("Hair", hair)] {
            let contains = |list: &[Value]| list.iter().filter(|v| kit(v) == Some(id)).count() == 1;
            let mut total = 0;
            let mut held = 0;
            for k in [
                BASE_LOOK,
                0x2750d0b2,
                if body == Body::Jason {
                    0xa714bf1a
                } else {
                    0x13cbed55
                },
            ] {
                if record(a, k).is_ok_and(contains) {
                    total += 1;
                    held += usize::from(record(b, k).is_ok_and(contains));
                }
            }
            let worn_status = if contains(returned) {
                "worn"
            } else {
                "absent from outfit"
            };
            let render_status = match cache_a.iter().find(|r| kit(r) == Some(id)) {
                None => "no source",
                Some(r) if same(r) => "identical",
                _ if cache_b.iter().any(|r| kit(r) == Some(id)) => "rewritten",
                _ => "missing",
            };
            details.push_str(&format!("\n{label}   ·   {held}/{total} looks retained   ·   {worn_status}   ·   drawing data {render_status}"));
        }
    }
    Ok(format!(
        "{}    {} → {}\nHead render {}   ·   Matched worn pieces {}/{}   ·   Exact render rows {}/{}\nActive outfit links {links}/2   ·   Salon style {} → {}{details}",
        body.name(),
        label(&old, cache_a, worn),
        label(&new, cache_b, returned),
        render,
        worn.iter().filter(|w| returned.contains(w)).count(),
        worn.len(),
        refs.iter().filter(|r| same(r)).count(),
        refs.len(),
        style(before, body),
        style(after, body)
    ))
}
#[cfg(test)]
mod tests {


}
