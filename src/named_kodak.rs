//! Private console experiment. No change to ordinary character or outfit commands.
use super::*;
use crate::session::{Draft, Source};

fn splice(raw: &[u8], changes: &[(&str, &str)]) -> Vec<u8> {
    let mut ranges: Vec<_> = changes
        .iter()
        .map(|&(path, replacement)| {
            let old = raw_at(raw, path).unwrap();
            let start = old.as_ptr() as usize - raw.as_ptr() as usize;
            (start, start + old.len(), replacement)
        })
        .collect();
    ranges.sort_unstable_by_key(|r| r.0);
    let mut data = raw.to_vec();
    let mut limit = raw.len();
    for (start, end, replacement) in ranges.into_iter().rev() {
        assert!(end <= limit);
        data.splice(start..end, replacement.bytes());
        limit = start;
    }
    data
}

#[test]
#[ignore = "Local K control only. Prepare a spare outfit copy, never transfer."]
fn named_kodak_control() {
    run_named_control(0);
}

#[test]
#[ignore = "Private in-memory control with the remaining base group entries. No output."]
fn named_kodak_group_coverage() {
    run_named_control(2);
}

#[test]
#[ignore = "In-memory copy including all eleven preset entries directly on outfit 9."]
fn named_kodak_complete_group() {
    run_named_control(4);
}

fn run_named_control(extra_count: usize) {
    let input = std::path::PathBuf::from(std::env::var_os("VICE_NAMED_REFERENCE").unwrap());
    let original = std::fs::read(&input).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("control.zip");
    std::fs::write(&path, &original).unwrap();
    let source = Source::open(&path).unwrap();
    assert_eq!(source.package.slots.len(), 1);
    let mut draft = Draft::load(&source, 0).unwrap();
    let before = draft.save.clone();
    let doc = before.section_json(APPEARANCE).unwrap();
    let players = doc.pointer(PLAYERS).unwrap().as_array().unwrap();
    let locate = |list: &[Value], key: u32| {
        let mut positions = list
            .iter()
            .enumerate()
            .filter(|(_, r)| hash(&r["$key"]) == Some(key));
        let i = positions.next().unwrap().0;
        assert!(positions.next().is_none());
        i
    };
    let p = locate(players, 0x072b3ff4);
    let player = &players[p];
    let records = player[RECORDS].as_array().unwrap();
    let target = crate::wardrobe::OUTFIT_SLOTS[8];
    let n = locate(records, target);
    assert!(
        LINKS
            .iter()
            .all(|&link| hash(&player[link]["$data"]) != Some(target))
    );
    let count = |row: &Value, item| {
        row[KITS]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| hash(&v[KIT]["$data"]) == Some(item))
            .count()
    };
    let base = &records[locate(records, BASE_LOOK)];
    assert_eq!(count(base, 0x1ffa54dc), 1, "Control needs original Jason");
    assert!(records.iter().all(|row| count(row, KB) == 0));
    let named = &records[n];
    assert_eq!(hash(&named["$0xce95106e"]["$data"]), Some(0x845ad609));
    let clothing = [0xc3eec7e4, 0xfb742b85, 0xfe65abc4, 0x6d82a4a8, 0x958612ae];
    assert_eq!(named[KITS].as_array().unwrap().len(), clothing.len());
    assert!(clothing.iter().all(|&id| count(named, id) == 1));
    let kits_path = format!("{PLAYERS}/{p}/{RECORDS}/{n}/{KITS}");
    let render_path = format!("{PLAYERS}/{p}/{CACHE}");
    let raw = before.section_bytes(APPEARANCE).unwrap();
    let old_kits = raw_at(raw, &kits_path).unwrap();
    let old_cache = raw_at(raw, &render_path).unwrap();
    let mut worn: Vec<_> = rows(old_kits)
        .unwrap()
        .iter()
        .map(|r| r.get().to_owned())
        .collect();
    worn.extend(WEAR.map(|k| part([k, BASE])));
    // The last two entries are already on Jason's base. Check whether the
    // outfit also retains explicit copies without modifying the base record.
    let group = [0x72c83830, 0xc8679107, 0xbf43d9dd, 0x9bb292b4];
    for (i, &item) in group.iter().enumerate() {
        assert_eq!(count(base, item), usize::from(i >= 2));
        assert_eq!(count(named, item), 0);
    }
    for &item in &group[..extra_count] {
        worn.push(part([item, BASE]));
    }
    let expected = clothing.len() + WEAR.len() + extra_count;
    let kits = format!("[{}]", worn.join(","));
    let mut cache: Vec<_> = rows(old_cache)
        .unwrap()
        .into_iter()
        .map(|r| r.get())
        .collect();
    assert!((23..=128).contains(&cache.len()));
    let initial = cache.clone();
    let blank = initial[22];
    let blank_value: Value = serde_json::from_str(blank).unwrap();
    assert!(crate::wardrobe::npc_wear::is_reserved_blank(&blank_value));
    let mut placed = Vec::new();
    for (kit, render) in DRAW.into_iter().zip(RENDER.iter()) {
        assert_eq!(id(render.get()).unwrap(), kit);
        let present: Vec<_> = cache
            .iter()
            .enumerate()
            .filter(|(_, r)| id(r).unwrap() == kit)
            .collect();
        if let [(index, existing)] = present.as_slice() {
            assert_eq!(**existing, render.get(), "conflicting visual for {kit:08x}");
            placed.push(*index);
            continue;
        }
        assert!(present.is_empty());
        let index = (12..22).find(|&i| cache[i] == blank).unwrap_or(cache.len());
        if index == cache.len() {
            cache.push(render.get())
        } else {
            cache[index] = render.get()
        }
        placed.push(index);
    }
    assert!(cache.len() <= 128);
    for (i, row) in initial.iter().enumerate() {
        if *row != blank || !(12..22).contains(&i) {
            assert_eq!(cache[i], *row)
        }
    }
    let rendered = format!("[{}]", cache.join(","));
    // The English story text table includes a literal "Kodak" label.
    // Keep a control to distinguish an unsupported label from an ignored kit.
    let label_path = format!("{PLAYERS}/{p}/{RECORDS}/{n}/$0xce95106e/$data");
    let original_label = raw_at(raw, &label_path).unwrap();
    for (label, title, export_var) in [
        (original_label, "Mall Rats", "VICE_CONTROL_LOOK_COPY"),
        ("\"0x3b0c33c9\"", "Kodak", "VICE_NAMED_LOOK_COPY"),
    ] {
        let data = splice(
            raw,
            &[
                (&kits_path, &kits),
                (&render_path, &rendered),
                (&label_path, label),
            ],
        );
        draft.save = before
            .with_section_from_draft(APPEARANCE, data, before.byte_len())
            .unwrap();
        draft.changed();
        let out = dir.path().join(format!("{title}.zip"));
        draft.export(&source, out.clone()).unwrap();
        let reread = Source::open(&out).unwrap();
        assert_eq!(reread.package.slots.len(), 1);
        assert_eq!(
            reread.package.return_identity().unwrap(),
            source.package.return_identity().unwrap()
        );
        let check = Draft::load(&reread, 0).unwrap();
        assert!(check.save.bytes() == draft.save.bytes());
        let after = check.save.section_bytes(APPEARANCE).unwrap();
        assert_eq!(raw_at(after, &label_path).unwrap(), label);
        assert!(
            splice(
                after,
                &[
                    (&kits_path, old_kits),
                    (&render_path, old_cache),
                    (&label_path, original_label)
                ]
            ) == raw
        );
        assert_eq!(
            crate::wardrobe::check_named_trial(&check.save, target),
            (
                expected,
                if title == "Kodak" {
                    0x3b0c33c9
                } else {
                    0x845ad609
                }
            )
        );
        for (section, body) in before.section_bodies() {
            if section != APPEARANCE {
                assert!(check.save.section_bytes(section) == Some(body))
            }
        }
        let final_cache = raw_at(after, &render_path).unwrap();
        let final_kits = raw_at(after, &kits_path).unwrap();
        assert!(final_cache == rendered && final_kits == kits);
        let checked: Vec<Value> = serde_json::from_str(final_cache).unwrap();
        check_kodak(&checked, final_kits).unwrap();
        assert_eq!(rows(final_kits).unwrap().len(), expected);
        let after_doc = check.save.section_json(APPEARANCE).unwrap();
        let restored_player = &after_doc.pointer(PLAYERS).unwrap()[p];
        let restored_named = &restored_player[RECORDS][n];
        for (i, &item) in group.iter().enumerate() {
            assert_eq!(count(restored_named, item), usize::from(i < extra_count));
        }
        if extra_count == group.len() {
            // Two different operations. Selecting the saved slot resolves its whole list.
            // "Wear listed pieces" copies clothing layers into Jason's current record.
            let original_look = inspect(&check.save, Body::Jason).unwrap();
            assert_eq!(original_look.head, 0x1ffa54dc);
            let base_worn = crate::wardrobe::trial_outfit_selection(&check.save, target, false);
            let mut selected = check.save.clone();
            let edits = LINKS.into_iter().map(|link| {
                (format!("{PLAYERS}/{p}/{link}/$data"), serde_json::json!(format!("0x{target:08x}")))
            }).collect();
            selected.patch_sections(std::collections::BTreeMap::from([(APPEARANCE, edits)])).unwrap();
            let selected = Save::load(&selected.bytes()).unwrap();
            let active = crate::wardrobe::trial_outfit_selection(&selected, target, true);
            assert_eq!(active, [clothing.as_slice(), &WEAR, &group].concat());
            let back = prepare(&selected, Body::Jason).unwrap().unwrap();
            assert_eq!(crate::wardrobe::trial_outfit_selection(&back, target, false), base_worn);
            assert!(back.bytes() == check.save.bytes());
            let mut wear = Draft::load(&reread, 0).unwrap();
            let applied = crate::wardrobe::trial_wear_listed(&mut wear.save, target);
            println!("Named selection {} entries, Wear listed pieces selected {}.", active.len(), applied.len());
            assert_eq!(applied, clothing);
            wear.changed();
            let worn_copy = Save::load(&wear.save.bytes()).unwrap();
            let on_body = crate::wardrobe::trial_outfit_selection(&worn_copy, target, false);
            assert!(clothing.iter().all(|k| on_body.contains(k)));
            assert!(!on_body.contains(&KB));
            assert_eq!(inspect(&worn_copy, Body::Jason).unwrap().head, original_look.head);
            let new_section = worn_copy.section_bytes(APPEARANCE).unwrap();
            let unchanged = raw_at(new_section, &kits_path).unwrap();
            assert_eq!(unchanged, final_kits);
            let cache_text = raw_at(new_section, &render_path).unwrap();
            let cache_rows: Vec<Value> = serde_json::from_str(cache_text).unwrap();
            check_kodak(&cache_rows, unchanged).unwrap();
            wear.undo().unwrap();
            assert!(wear.save.bytes() == check.save.bytes());
        }
        draft.undo().unwrap();
        assert!(draft.save.bytes() == before.bytes());
        assert!(std::fs::read(&input).unwrap() == original);
        println!(
            "{title} Â· {expected} entries including 7 identity pieces, placements {placed:?}, cache {} to {}. Exact reverse diff and Undo passed.",
            initial.len(),
            cache.len()
        );
        if extra_count != 0 {
            continue;
        }
        if let Some(dest) = std::env::var_os(export_var) {
            let mut file = std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(), &mut file).unwrap();
            file.sync_all().unwrap();
        }
    }
}
