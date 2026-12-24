use super::*;
#[cfg(test)]
#[test]
#[ignore = "local story archive"]
fn story269_roundtrip() {
    let path = std::env::var_os("VICE_STORY_TRIAL").unwrap();
    let package = crate::package::Package::open(std::path::Path::new(&path)).unwrap();
    let mut checked = 0;
    for i in 0..package.slots.len() {
        let save = Save::load(&package.read_slot(i).unwrap()).unwrap();
        let doc = save.section_json(APPEARANCE).unwrap();
        for player in 0..2 {
            let base = format!("{PLAYERS}/{player}/{CACHE}");
            for (idx, row) in doc
                .pointer(&base)
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let Some((_, _, mut colors)) = read(row) else {
                    continue;
                };
                colors[1] = colors[1].wrapping_add(1);
                let mut draft = save.clone();
                apply(&mut draft, &format!("{base}/{idx}"), row, colors).unwrap();
                assert!(
                    save.section_bodies()
                        .filter(|(k, _)| *k != APPEARANCE)
                        .eq(draft.section_bodies().filter(|(k, _)| *k != APPEARANCE))
                );
                checked += 1;
                break;
            }
        }
    }
    println!("verified {checked} cases in {} slots", package.slots.len());
    assert!(checked > 0);
}
use eframe::egui;

const KEYS: [&str; 3] = ["$0xc4d75d79", "$0xf4fb3dec", "$0xab5d2a85"];

fn read(row: &Value) -> Option<(u32, u32, [u8; 3])> {
    let id = hash(&row[GARMENT]["$data"]).ok()?;
    let palette = hash(&row["$0x5ecf9331"]["$data"]).ok()?;
    if id == 0 || palette == 0 {
        return None;
    }
    let mut colors = [0; 3];
    for (c, k) in colors.iter_mut().zip(KEYS) {
        *c = row[k].as_u64()?.try_into().ok()?;
    }
    Some((id, palette, colors))
}

fn apply(save: &mut Save, path: &str, original: &Value, colors: [u8; 3]) -> Result<String, String> {
    let mut expected = save.section_json(APPEARANCE)?;
    if expected.pointer(path) != Some(original) || read(original).is_none() {
        return Err("Reopen the garment and try again.".into());
    }
    let mut edits = Vec::new();
    for (key, c) in KEYS.into_iter().zip(colors) {
        if original[key] != c {
            expected.pointer_mut(path).unwrap()[key] = json!(c);
            edits.push((format!("{path}/{key}"), json!(c)));
        }
    }
    let mut draft = save.clone();
    draft.patch_sections([(APPEARANCE, edits)].into())?;
    if Save::load(&draft.bytes())?.section_json(APPEARANCE)? != expected {
        return Err("Couldn’t verify the color change.".into());
    }
    *save = draft;
    Ok("Updated garment colors.".into())
}

pub(crate) fn panel(
    ui: &mut egui::Ui,
    view: &Wardrobe,
    save: &mut Save,
    name: fn(u32, Owner) -> String,
) -> Option<Result<String, String>> {
    let mut result = None;
    ui.collapsing("Clothing colors · Experimental",|ui|{
 ui.label("Saved palette numbers. Changes may affect every outfit sharing the piece. Some colors may have no visible effect.");
 let path=format!("{PLAYERS}/{}/{CACHE}",view.player_index);
 let mut found=false;
 if let Some(raw)=save.section_bytes(APPEARANCE)
 && let Ok(text)=raw_at(raw,&path)
 && let Ok(rows)=serde_json::from_str::<Vec<Value>>(text){
 for (i,row) in rows.iter().enumerate(){
 let Some((id,palette,old))=read(row) else {continue};
 found=true;
 let key=ui.make_persistent_id((save.revision(),view.player_index,i,id,palette,old));
 let mut colors=ui.data_mut(|d|d.get_temp::<[u8;3]>(key)).unwrap_or(old);
 ui.separator();
 let worn = view.active_record.as_ref().is_some_and(|(_,o)|o.pieces.iter().any(|p| p.garment==id));
 let label = if worn { "Worn" } else { "Cached" };
 ui.strong(format!("{} · {label} · #{}", name(id,view.owner), i+1)).on_hover_text(format!("Item {id:08X} · Palette {palette:08X}"));
 let labels=if id==0xf8d36144 {["Fur","Spots","Belly & forearms"]}else{["Color 1","Color 2","Color 3"]};
 ui.horizontal_wrapped(|ui|{
 for (c,label) in colors.iter_mut().zip(labels){
 ui.label(label);
 ui.add(egui::DragValue::new(c).range(0..=255));
 }
 if ui.add_enabled(colors!=old,egui::Button::new("Apply colors")).clicked(){
 result=Some(apply(save,&format!("{path}/{i}"),row,colors));
 if matches!(result,Some(Ok(_))){colors=old;}
 }
 if ui.button("Reset fields").clicked(){colors=old;}
 });
 ui.data_mut(|d|d.insert_temp(key,colors));
 }
 }
 if !found {ui.label("No saved palettes for this character.");}
 });
    result
}

#[cfg(test)]
#[test]
#[ignore = "requires a local outfit trial ZIP"]
fn garment_palette_roundtrip() {
    let path = std::env::var_os("VICE_TINT_TRIAL").unwrap();
    let package = crate::package::Package::open(std::path::Path::new(&path)).unwrap();
    let mut save = Save::load(&package.read_slot(0).unwrap()).unwrap();
    let path = format!("{PLAYERS}/0/{CACHE}/18");
    let original = save.section_json(APPEARANCE).unwrap();
    let row = original.pointer(&path).unwrap();
    assert_eq!(read(row).unwrap().0, 0xfe65abc4);
    apply(&mut save, &path, row, [59, 86, 59]).unwrap();
    let changed = Save::load(&save.bytes())
        .unwrap()
        .section_json(APPEARANCE)
        .unwrap();
    assert!(apply(&mut save, &path, row, [1, 2, 3]).is_err());
    apply(
        &mut save,
        &path,
        changed.pointer(&path).unwrap(),
        [59, 59, 59],
    )
    .unwrap();
    assert!(save.section_json(APPEARANCE).unwrap() == original);
}

#[cfg(test)]
#[test]
fn garment_palette_fields() {
    let mut row = json!({"$0x65121749":{"$data":"0xf8d36144"},"$0x5ecf9331":{"$data":"0x1a5e6fbf"},"$0xc4d75d79":144,"$0xf4fb3dec":132,"$0xab5d2a85":6});
    assert_eq!(read(&row), Some((0xf8d36144, 0x1a5e6fbf, [144, 132, 6])));
    row[KEYS[1]] = json!(256);
    assert!(read(&row).is_none());
    row[KEYS[1]] = json!(255);
    row["$0x5ecf9331"]["$data"] = json!("0x00000000");
    assert!(read(&row).is_none());
}
