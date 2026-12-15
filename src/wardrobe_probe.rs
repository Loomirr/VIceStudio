//! Built-in offline texture lookup for the NPC collection.
use super::*;
use crate::studio_ui::{AMBER, ICE};
use wardrobe::{
    Owner,
    pools::{self, Entry},
};

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    source: usize,
    query: String,
    pager: Pager,
    context: Option<(Owner, u64)>,
    rows: Vec<(String, u32, Entry)>,
    presets: Vec<(String, u32, Entry)>,
    error: Option<String>,
}

fn rows(records: BTreeMap<u32, Entry>, who: Owner) -> Vec<(String, u32, Entry)> {
    let mut rows = records
        .into_iter()
        .map(|(id, r)| (garment_name(id, who), id, r))
        .collect::<Vec<_>>();
    rows.sort_by_cached_key(|(name, id, r)| {
        (
            *id != KODAK_PENDANT,
            !r.active,
            r.maps.count() == 0,
            name.starts_with("Garment "),
            name.to_lowercase(),
        )
    });
    rows
}

fn label(group: u32) -> String {
    match group {
        0x04d4c7f4 => "Masks".into(),
        0x3d13303b => "Eyewear".into(),
        0x851ebbd3 => "Hats".into(),
        0x7f201a24 => "Stolen hats".into(),
        0x8a5f032a => "Stolen glasses".into(),
        pools::NECKLACE_CATEGORY => "Necklaces".into(),
        pools::BOTTOMS_CATEGORY => "Bottoms".into(),
        0xe1452659 => "Tops".into(),
        _ => format!("Group {group:08X}"),
    }
}

impl Panel {
    #[cfg(feature = "ui-capture")]
    pub(super) fn preview(&mut self) {
        self.open = true;
        self.source = 1;
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, v: &Wardrobe, save: &Save) {
        if self.context != Some((v.owner, save.revision())) {
            self.context = Some((v.owner, save.revision()));
            self.query.clear();
            self.presets = rows(pools::presets(v.owner), v.owner);
            self.rows.clear();
            self.error = None;
            match pools::collect(save, v) {
                Ok(data) => self.rows = rows(data, v.owner),
                Err(e) => self.error = Some(e),
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("← NPC pieces").clicked() {
                self.open = false;
            }
            ui.strong("Appearance check");
            ui.weak("Built in · Xbox 1.0.2.1");
        });
        ui.weak("Checks saved IDs offline. A match alone can’t confirm closet visibility.");
        let old = self.source;
        crate::ocean::tabs(ui, &mut self.source, [(0, "This save"), (1, "NPC presets")]);
        if self.source != old {
            self.query.clear();
        }
        ui.add_space(5.);
        if self.source == 0
            && let Some(e) = &self.error
        {
            ui.colored_label(AMBER, e);
            return;
        }
        let list = if self.source == 0 {
            &self.rows
        } else {
            &self.presets
        };
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Item name or ID")
                    .desired_width(185.),
            );
            if !self.query.is_empty() && ui.button("Clear search").clicked() {
                self.query.clear();
            }
            ui.weak(if self.source == 0 {
                "Outfits, cached looks and script items"
            } else {
                "Built-in reference looks only"
            });
        });
        let query = self.query.trim().to_lowercase();
        let items = list
            .iter()
            .filter(|(name, id, r)| {
                query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || r.groups
                        .iter()
                        .chain(&r.categories)
                        .any(|&k| label(k).to_lowercase().contains(&query))
                    || format!("{id:08x}").contains(query.trim_start_matches("0x"))
            })
            .collect::<Vec<_>>();
        if items.is_empty() {
            ui.weak(if list.is_empty() {
                "No appearance records to show."
            } else {
                "No matches."
            });
            return;
        }
        for i in self.pager.range(
            ui,
            items.len(),
            5,
            (
                "game-files",
                v.owner.name(),
                save.revision(),
                self.source,
                &query,
            ),
        ) {
            let (name, id, r) = items[i];
            crate::studio_ui::surface(10).show(ui,|ui|{
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui|{
                    ui.strong(name).on_hover_text(format!("Item {id:08X}"));
                    if self.source==0 {
                        ui.colored_label(if r.owned{ICE}else{AMBER},if r.owned{"In inventory"}else{"No inventory record"});
                    }else{ui.weak("Preset");}
                });
                if self.source==0{
                    let mut where_seen=Vec::new();
                    if r.active{where_seen.push("Worn".to_owned())}
                    if r.cached{where_seen.push("Appearance cache".to_owned())}
                    for n in &r.outfits{where_seen.push(format!("Outfit {n}"))}
                    for group in &r.groups{where_seen.push(format!("Script · {}",label(*group)))}
                    for group in &r.categories{where_seen.push(format!("Category · {}",label(*group)))}
                    ui.label(where_seen.join("   /   "));
                    if let Some(message)=&r.equipment_warning {
                        ui.colored_label(AMBER,message);
                    }
                    let coin=*id==pools::COIN;
                    let reference=if coin {KODAK_PENDANT} else {*id};
                    if let Some((_,_,preset))=self.presets.iter().find(|(_,k,_)| *k==reference){
                        match r.check(preset){
                            Ok(()) if coin=>{ui.colored_label(AMBER,"Kodak appearance data on the Sovereign item. The game may still show the coin.");}
                            Ok(())=>{ui.colored_label(ICE,"Appearance matches · model, material and both texture IDs");}
                            Err(reason) if !coin=>{ui.colored_label(AMBER,reason);}
                            Err(_)=>{}
                        }

                    }
                }
                if r.maps.count()==0{
                    ui.weak("No texture IDs in this record.");
                }else{
                    ui.horizontal_wrapped(|ui|{
                        for (name,ids) in [("Color",&r.maps.color),("Surface detail",&r.maps.normal)]{
                            if ids.is_empty(){continue}
                            let (indexed,story)=pools::coverage(ids);
                            let total=indexed+story;
                            ui.colored_label(if total==ids.len(){ICE}else{AMBER},format!("{name}   {total}/{} matched",ids.len()))
                                .on_hover_text(format!("{indexed} in the texture index · {story} additional story references. Unmatched IDs may occur elsewhere."));
                        }
                    });
                }
            });
        }
    }
}
