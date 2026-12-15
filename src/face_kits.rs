// Face choices use native appearance records. Earlier edit logic references
// Save Garage 1.55.0 barber.py and storyhair.py. See CREDITS.md.
use super::{APPEARANCE, BASE, Body, KIT, KITS, OUTFIT_SLOTS, PLAYERS, RECORDS, STATE, Save, hash};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Catalogue {
    brows: Vec<(u32, String)>,
    lashes: Vec<(u32, String)>,
    beard: Vec<(u32, String)>,
    beard_ids: BTreeSet<u32>,
    colours: BTreeSet<u32>,
}
static DATA: LazyLock<Catalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/face-kits.json")).expect("bundled story face kits")
});
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Brows,
    Lashes,
    Beard,
}
impl Kind {
    fn options(self) -> &'static [(u32, String)] {
        match self {
            Self::Brows => &DATA.brows,
            Self::Lashes => &DATA.lashes,
            Self::Beard => &DATA.beard,
        }
    }
    fn identifies(self, id: u32) -> bool {
        match self {
            Self::Beard => DATA.beard_ids.contains(&id),
            _ => self.options().iter().any(|(n, _)| *n == id),
        }
    }
    fn body(self) -> Body {
        match self {
            Self::Beard => Body::Jason,
            _ => Body::Lucia,
        }
    }
}
fn apply(save: &mut Save, kind: Kind, choice: u32) -> Result<usize, String> {
    if !kind.options().iter().any(|(id, _)| *id == choice) {
        return Err("Choose a story look for this character.".into());
    }
    apply_look(save, kind, choice)
}

pub(super) fn apply_barber_beard(save: &mut Save, choice: u32) -> Result<usize, String> {
    if !is_beard(choice) {
        return Err("Unknown beard appearance kit.".into());
    }
    apply_look(save, Kind::Beard, choice)
}

pub(super) fn facial_hair_or_lashes(id: u32) -> bool {
    Kind::Brows.identifies(id) || Kind::Lashes.identifies(id) || is_beard(id)
}
pub(super) fn is_beard(id: u32) -> bool {
    DATA.beard_ids.contains(&id)
}
pub(super) fn is_scalp_style(id: u32) -> bool {
    super::kits().get(&id).is_some_and(|kit| kit.is_style)
}
pub(super) fn is_scalp_colour(id: u32) -> bool {
    DATA.colours.contains(&id)
}

fn apply_look(save: &mut Save, kind: Kind, choice: u32) -> Result<usize, String> {
    let doc = save.section_json(APPEARANCE)?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing character looks.")?;
    let mut matches = players
        .iter()
        .enumerate()
        .filter(|(_, p)| hash(&p["$key"]) == Some(kind.body().player()));
    let (p, player) = matches.next().ok_or("Missing character.")?;
    if matches.next().is_some() {
        return Err("Ambiguous character record.".into());
    }
    let rows = player[RECORDS]
        .as_array()
        .ok_or("Missing appearance list.")?;
    let mut edits = Vec::new();
    let mut eligible = 0;
    for (i, row) in rows.iter().enumerate() {
        let Some(slot) = hash(&row["$key"]) else {
            continue;
        };
        if OUTFIT_SLOTS.contains(&slot) {
            continue;
        }
        let Some(pieces) = row[KITS].as_array() else {
            continue;
        };
        let parsed = pieces
            .iter()
            .map(|v| {
                let obj = v.as_object()?;
                if obj.len() != 2
                    || v[KIT].as_object()?.len() != 1
                    || v[STATE].as_object()?.len() != 1
                {
                    return None;
                }
                Some((hash(&v[KIT]["$data"])?, hash(&v[STATE]["$data"])?))
            })
            .collect::<Option<Vec<_>>>();
        let Some(kits) = parsed else { continue };
        if !kits.iter().any(|(id, _)| is_scalp_style(*id)) {
            continue;
        }
        let candidates: Vec<_> = kits
            .iter()
            .enumerate()
            .filter(|(_, v)| kind.identifies(v.0))
            .collect();
        let path = format!("{PLAYERS}/{p}/{RECORDS}/{i}/{KITS}");
        match candidates.as_slice() {
            [(k, (id, _))] => {
                eligible += 1;
                if *id != choice {
                    edits.push((
                        format!("{path}/{k}/{KIT}/$data"),
                        json!(format!("0x{choice:08x}")),
                    ));
                }
            }
            [] if kind == Kind::Beard => {
                let anchor = kits
                    .iter()
                    .rposition(|(id, _)| is_scalp_style(*id) || DATA.colours.contains(id))
                    .ok_or("Missing beard anchor.")?;
                let mut next = pieces.clone();
                next.insert(anchor+1,json!({(KIT):{"$data":format!("0x{choice:08x}")},(STATE):{"$data":format!("0x{BASE:08x}")}}));
                edits.push((path, Value::Array(next)));
                eligible += 1;
            }
            _ => {}
        }
    }
    if eligible == 0 {
        return Err("No compatible story look for this feature in this slot.".into());
    }
    let count = edits.len();
    if count == 0 {
        return Ok(0);
    }
    let mut next = save.clone();
    next.patch_sections(BTreeMap::from([(APPEARANCE, edits.clone())]))?;
    let reopened = next.section_json(APPEARANCE)?;
    if edits.iter().any(|(p, v)| reopened.pointer(p) != Some(v)) {
        return Err("Story appearance failed read-back.".into());
    }
    *save = next;
    Ok(count)
}
#[derive(Default)]
pub(super) struct Panel {
    message: String,
}
impl Panel {
    pub fn show(&mut self, ui: &mut egui::Ui, save: &mut Save, body: Body) -> bool {
        let mut changed = false;
        ui.collapsing("Story facial appearance",|ui|{
            ui.label("Apply to this character’s story looks. Saved outfit slots keep their existing kits.");
            let kinds:&[Kind]=if body==Body::Jason{&[Kind::Beard]}else{&[Kind::Brows,Kind::Lashes]};
            for &kind in kinds{
                egui::ComboBox::from_id_salt(("story-face",kind as u8)).selected_text(format!("Choose {kind:?}")).show_ui(ui,|ui|{
                    for (id,label) in kind.options(){if ui.button(label).clicked(){
                        match apply(save,kind,*id){Ok(n)=>{self.message=format!("{label} · {n} looks changed");changed=n>0},Err(e)=>self.message=e}
                        ui.close_menu();
                    }}
                });
            }
            if !self.message.is_empty(){ui.label(&self.message);}
        });
        changed
    }
}
#[cfg(test)]
mod tests {

}
