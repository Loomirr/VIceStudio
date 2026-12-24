//! Jason's cs_tal_kb preset. Research identifiers and game rows credited in CREDITS.md.
use super::*;
use crate::appearance::{BASE, barber, face_kits};

pub(crate) const KB: u32 = 0x443db09c;
pub(crate) const HAIR: u32 = 0xc19cac13;
const BROWS: u32 = 0x95ca904f;
const EYES: u32 = 0x8473d44f;
const FEET: u32 = 0xb54c5b99;
const HANDS: u32 = 0x8669b4b1;
const LASHES: u32 = 0x73c1edb8;
const DRAW: [u32; 7] = [HAIR, BROWS, KB, EYES, FEET, HANDS, LASHES];
const WEAR: [u32; 7] = [HAIR, BROWS, FEET, HANDS, KB, EYES, LASHES];
static RENDER: LazyLock<Vec<Box<RawValue>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/cast-kb.json"))
        .expect("KB game render data")
});

// A community Hitman look has the same head ID and different draw data.
pub(crate) fn check_kodak(entries: &[Value], worn: &str) -> Result<(), String> {
    check_kodak_look(entries, worn, true)
}
/// `own_hair` is false once a player hairstyle has replaced Kodak's dreads.
pub(crate) fn check_kodak_look(entries: &[Value], worn: &str, own_hair: bool) -> Result<(), String> {
    let active: Vec<Value> = serde_json::from_str(worn).map_err(|e| e.to_string())?;
    if RENDER.len() != DRAW.len() {
        return Err("Missing render data.".into());
    }
    for (k, expected) in DRAW.into_iter().zip(RENDER.iter()) {
        if k == HAIR && !own_hair {
            continue;
        }
        let matches = |row: &&Value| hash(&row[KIT]["$data"]) == Some(k);
        let mut draw = entries.iter().filter(matches);
        let mut wear = active.iter().filter(matches);
        let canonical: Value = serde_json::from_str(expected.get()).map_err(|e| e.to_string())?;
        if draw.next() != Some(&canonical)
            || draw.next().is_some()
            || wear.next().and_then(|v| hash(&v[STATE]["$data"])) != Some(BASE)
            || wear.next().is_some()
        {
            return Err("Shared head ID with different or incomplete render data. Cannot verify Kodak Black.".into());
        }
    }
    Ok(())
}

fn replaceable(k: u32) -> Option<usize> {
    if face_kits::is_scalp_style(k)
        || super::super::super::kits()
            .get(&k)
            .is_some_and(|info| info.is_style)
    {
        return Some(1);
    }
    if face_kits::facial_hair_or_lashes(k) {
        return Some(0);
    }
    match k {
        0x025f155a | 0x14e0819e | 0x1e7699ab | 0x1f9f4954 | 0x1ffa54dc | 0x55a08b23
        | 0x61eede34 | 0x6bfbdc1a | 0x7e8e71e1 | 0x8580b9d6 | 0x90355d25 | 0xa5d7a767
        | 0xaa650a4e | 0xb0041d41 | 0xdd236196 | 0xf96ef537 | 0xbf43d9dd | 0x36b6a071
        | 0x9bb292b4 => Some(0),
        0x154286cd | 0x25789079 | 0x36fad0fe | 0x8595c4c1 | 0xac77002e | 0xb9bab173 => Some(2),
        0x72c83830 => Some(1),
        _ => None,
    }
}

fn assemble_kb(before: &Look) -> Result<Look, String> {
    if before.owner != Body::Jason || before.head != 0x1ffa54dc {
        return Err("Start with Jason’s original face.".into());
    }
    let style = Style {
        head: KB,
        groups: [
            [KB, EYES, 0xbf43d9dd, 0x9bb292b4, LASHES, BROWS]
                .map(|k| [k, BASE])
                .to_vec(),
            vec![[HAIR, BASE], [0x72c83830, BASE]],
            [HANDS, FEET, 0xc8679107].map(|k| [k, BASE]).to_vec(),
        ],
        worn: WEAR.map(|k| [k, BASE]).to_vec(),
        clothing: vec![],
        lead: 7,
        render: (0..7).collect(),
    };
    let mut next = before.clone();
    next.head = KB;
    next.name = face(KB).unwrap().1;
    for (&key, (_, raw)) in &mut next.fields {
        if key == 0 {
            (*raw, next.cache) = cache(raw, &style, false, &RENDER)?;
            continue;
        }
        let mut seen = [false; 3];
        let mut output = Vec::new();
        for row in rows(raw)? {
            let k = id(row.get())?;
            if DRAW.contains(&k) || k == 0xc8679107 {
                return Err("Mixed character data. Use an original Jason save.".into());
            }
            if let Some(group) = replaceable(k) {
                if key != WORN && !seen[group] {
                    output.extend(style.groups[group].iter().copied().map(part));
                    seen[group] = true;
                }
            } else {
                output.push(row.get().to_owned())
            }
        }
        if key == WORN {
            output.extend(style.worn.iter().copied().map(part));
            next.pieces = output.len();
        } else {
            for (i, present) in seen.into_iter().enumerate() {
                if !present {
                    output.extend(style.groups[i].iter().copied().map(part));
                }
            }
        }
        *raw = format!("[{}]", output.join(","));
    }
    Ok(next)
}

pub(super) fn stage(save: &mut Save, before: &Look) -> Result<(), String> {
    if inspect(save, Body::Jason)? != *before {
        return Err("Jason’s look changed. Reopen the panel.".into());
    }
    let look = assemble_kb(before)?;
    let mut draft = save.clone();
    barber::clear_scalp_for_look(&mut draft, Body::Jason)?;
    apply_with_size(&mut draft, &look, save.byte_len())?;
    *save = draft;
    Ok(())
}
// The separate community dreads variant uses the NPC kit in the purchased
// style slot. Do not write it to ordinary Jason or the shared-ID Niko look.
pub(super) fn stage_dreads(save: &mut Save, current: &Look) -> Result<(), String> {
    if current.head != KB
        || current.owner != Body::Jason
        || current.name != "Kodak Black"
        || inspect(save, Body::Jason)? != *current
    {
        return Err("Apply the Kodak preset first.".into());
    }
    if barber::current_item(save, Body::Jason, 0x68146fbf)?.is_some() {
        return Err("This salon slot is occupied. Start from the original Jason look.".into());
    }
    let mut trial = save.clone();
    barber::update_item(&mut trial, Body::Jason, 0x68146fbf, HAIR)?;
    if barber::current_item(&trial, Body::Jason, 0x68146fbf)? != Some(HAIR)
        || inspect(&trial, Body::Jason)? != *current
    {
        return Err("Dreads variant did not verify.".into());
    }
    *save = trial;
    Ok(())
}
pub(crate) fn show_jason(
    ui: &mut egui::Ui,
    save: &mut Save,
    current: &Look,
    msg: &mut String,
    salon: &Result<Option<u32>, String>,
) -> bool {
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.strong("Kodak Black");
        studio_ui::Console::PlayStation.confirmed(ui, "Jason’s base appearance swap worked after loading the same slot twice. Alternate hair and outfit-triggered swaps are separate experiments.");
    });
    if current.head == KB && current.name == "Kodak Black" {
        ui.colored_label(
            ICE,
            "Kodak’s look is staged. If the face looks wrong, reload the same manual save.",
        );
        if let Some(action)=crate::wardrobe::npc_wear::panel(ui,save){
            return match action {
                Ok(text)=>{*msg=text;true}
                Err(text)=>{*msg=text;false}
            };
        }
        match salon.as_ref().map(|item| *item) {
            Ok(None) => {
                ui.label("Standard hair is selected. The optional dreads may reset or prevent loading. Use a spare manual save.");
                if ui.button("Try Kodak dreads variant").clicked() {
                    match stage_dreads(save, current) {
                        Ok(()) => {
                            *msg = "Dreads variant staged. Undo returns to standard Kodak.".into();
                            return true;
                        }
                        Err(e) => *msg = e,
                    }
                }
            }
            Ok(Some(HAIR)) => {
                ui.colored_label(ICE, "Dreads variant · Experimental salon entry active");
            }
            Ok(Some(_)) => {
                ui.colored_label(
                    PINK,
                    "A different hairstyle is active. Reapply from an original copy.",
                );
            }
            Err(e) => {
                ui.colored_label(PINK, e);
            }
        }
    } else if current.head == 0x1ffa54dc {
        ui.label("Replaces face, hair and body. Clears Jason’s salon hairstyle. Keeps clothes and named outfits. Load the same manual save twice if needed.");
        if ui
            .add(studio_ui::primary("Try Kodak Black on Jason"))
            .clicked()
        {
            match stage(save, current) {
                Ok(()) => {
                    *msg = "Staged in this draft. Test on a copy and load the manual save again."
                        .into();
                    return true;
                }
                Err(e) => *msg = e,
            }
        }
    } else {
        ui.weak("Start from Jason’s original appearance to use this preset.");
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kodak_mismatched_renderer_rejected() {
        let worn = format!("[{}]", WEAR.map(|k| part([k, BASE])).join(","));
        let mut render: Vec<Value> =
            serde_json::from_str(include_str!("../assets/cast-kb.json")).unwrap();
        check_kodak(&render, &worn).unwrap();
        for (row, k) in render.iter().zip(DRAW) {
            assert_eq!(hash(&row[KIT]["$data"]), Some(k));
            assert!(
                row["$0xebacf18c"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| hash(&v[STATE]["$data"]) == Some(BASE))
            );
        }
        render[2]["$0xebacf18c"] = serde_json::json!([]);
        assert!(check_kodak(&render, &worn).is_err());
    }

}

#[cfg(test)]
#[path = "named_kodak.rs"]
mod named_kodak;
