//! Optional completion from a different factory configuration of the SAME model.
//! Preserve the full original sequence. Never infer that an unrecognized word
//! is disposable, even when an alternate build has a matching component.
use super::*;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::garage) struct Fill {
    donor: &'static str,
    model: u32,
    original: Vec<u32>,
    added: Vec<u32>,
}

const GROUPS: [&str; 3] = [shop::BODY, shop::FINISH, shop::BASIC];

pub(in crate::garage) fn check_inventory(
    edit: &Operation,
    inv: &Inventory,
    guid: u64,
    name: &str,
) -> Result<(), String> {
    if !matches!(edit, Operation::Fill(_) | Operation::FillAndPaint(..)) {
        return Ok(());
    }
    let slots = GROUPS.map(|s| game_hash(&format!("slotid_vmod_{name}_base_{s}")));
    if inv
        .rows
        .values()
        .any(|r| r.parent == guid && slots.contains(&r.slot))
    {
        return Err("A paint purchase is linked to this vehicle. Keep the existing layout.".into());
    }
    Ok(())
}

fn index(id: u32) -> Option<usize> {
    let part = catalogue().get(&id)?;
    BODY.contains(&part.channel)
        .then(|| usize::from(part.channel - 1) * 3 + part.field as usize)
}

fn mask(words: &[u32]) -> Option<[bool; 9]> {
    let mut seen = [false; 9];
    for &word in words {
        if shop::mounted_product(word).is_some_and(|p| GROUPS.contains(&p.slot)) {
            return None;
        }
        if let Some(i) = index(word)
            && std::mem::replace(&mut seen[i], true)
        {
            return None;
        }
    }
    Some(seen)
}

// Match the original order of unclassified words and all paint channels.
// Only recognized glass and unambiguous model-specific equipment may change
// length. Never pass this comparison-only representation to set_words.
pub(in crate::garage) fn compatible(model: u32, factory: &[u32], live: &[u32]) -> bool {
    let factory: Vec<_> = factory.iter().copied().filter(|&id| !is_fixed_plate_id(id)).collect();
    // In-place paint changes remain valid even on layouts with unusual glass.
    if factory.len()==live.len() && factory.iter().zip(live).all(|(&old,&new)|
        old==new || index(old).is_some_and(|i|index(new)==Some(i))) {return true;}
    let Some(a) = equipment::paint_context(&factory) else {return false};
    let Some(b) = equipment::paint_context(live) else {return false};
    if a.len() != factory.len() && b.len() == live.len() {return false;}
    if a.len() == factory.len() && b.len() != live.len()
        && !stock::glass_sources().any(|(m,_,parts)| m==model
            && equipment::paint_context(parts).is_some_and(|v| v.len() < parts.len())) {
        return false;
    }
    let defs = body::definitions(model);
    let normalize = |words: &[u32]| {
        let mut mounts = BTreeSet::new();
        let mut order = Vec::new();
        for &id in words {
            if let Some(p) = catalogue().get(&id) {
                order.push((0u8, 3 * u32::from(p.channel) + p.field as u32));
            } else if let Some((site,_)) = trim::layer(id) {
                order.push((1, site as u32));
            } else if let Some(&(_,slot,_,_))=UPGRADES.iter().find(|entry|entry.3==id) {
                if !mounts.insert(slot) {return None;}
            } else {
                let mut slots = defs.iter().filter(|d| d.options.contains(&id));
                if let Some(slot) = slots.next() && slots.next().is_none() {
                    if !mounts.insert(slot.suffix()) {return None;}
                } else {
                    order.push((2, id));
                }
            }
        }
        let fixed=defs.iter().filter(|d|!d.nullable && mounts.contains(d.suffix()))
            .map(|d|d.suffix()).collect::<Vec<_>>();
        Some((order,fixed))
    };
    normalize(&a).is_some_and(|expected| normalize(&b).as_ref()==Some(&expected))
}

pub(in crate::garage) fn choices(record: &Record) -> Vec<Fill> {
    let Some(model) = word(&record.raw, 20) else {return vec![]};
    options(model, &record.words())
}

// Matching the base spec and inventory item only establishes layout evidence.
// Keep every live word. The actual paint always comes from the selected model.
fn optional_word(model:u32, parts:&[u32]) -> Option<u32> {
    let fixed:Vec<_>=parts.iter().copied().filter(|&id|
        !is_fixed_plate_id(id) && !catalogue().contains_key(&id) && trim::layer(id).is_none()
    ).collect();
    stock::related_paint_omission(model,&fixed)
}

fn related_layout(model: u32, words: &[u32], seen: [bool; 9]) -> bool {
    stock::related_paint_layouts(model).iter().any(|parts| {
        if mask(parts) != Some([true; 9]) { return false; }
        let mut layout: Vec<_> = parts.iter().copied()
            .filter(|&id| !is_fixed_plate_id(id) && index(id).is_none_or(|i| seen[i])).collect();
        if layout.len() == words.len() { return compatible(model, &layout, words); }
        if layout.len() != words.len()+1 { return false; }
        let Some(skip)=optional_word(model,parts) else {return false};
        let Some(pos)=layout.iter().position(|&id| id==skip) else {return false};
        layout.remove(pos);
        compatible(model, &layout, words)
    })
}

fn options(model: u32, words: &[u32]) -> Vec<Fill> {
    let Some(seen) = mask(words) else {
        return vec![];
    };
    if !seen.contains(&false) || !seen.contains(&true) {
        return vec![];
    }
    let recipes = stock::model_appearance(model);
    if !recipes.iter().any(|(_, _, parts)| compatible(model,parts,words))
        && !related_layout(model, words, seen) {
        return vec![];
    }
    let mut results = Vec::new();
    for &(_, donor, parts) in recipes {
        if mask(parts) != Some([true; 9]) {
            continue;
        }
        let added = parts
            .iter()
            .copied()
            .filter(|&w| index(w).is_some_and(|i| !seen[i]))
            .collect::<Vec<_>>();
        if added
            .iter()
            .any(|id| catalogue()[id].evidence != Evidence::Recorded)
            || results.iter().any(|f: &Fill| f.added == added)
        {
            continue;
        }
        results.push(Fill {
            donor,
            model,
            original: words.to_vec(),
            added,
        });
    }
    results
}

// The look replaces every value in the requested group. Compare the final
// result across all possible sources, without adding any unselected group.
pub(in crate::garage) fn look_bases(
    model: u32, words: &[u32], color: bool, finish: bool,
) -> impl Iterator<Item = Vec<u32>> {
    let mut order = Vec::new();
    options(model, words).into_iter().map(move |mut fill| {
        // Factory variants can permute the new fields. Use one recorded order
        // for the suffix only so comparisons test values at the same sites.
        // A validated mask has one occurrence of each missing role.
        if order.is_empty() {
            order.extend(fill.added.iter().map(|&id| index(id)));
        } else {
            fill.added.sort_by_key(|&id| order.iter().position(|role| *role == index(id)));
        }
        let mut base = fill.original;
        base.extend(fill.added.into_iter().filter(|&id| {
            if catalogue()[&id].field == Field::Finish { finish } else { color }
        }));
        base
    })
}

impl Fill {
    #[cfg(test)]
    pub(in crate::garage) fn test_mix(self) -> (Operation, Vec<u32>) {
        let mut panel=Panel::default();
        self.clone().customize(&mut panel);
        let coverage=panel.coverage(&self.preview());
        let picks=[Some("black"),Some("black"),Some("gloss")];
        let edits=coverage.expand(std::array::from_fn(|i|
            if coverage.sites[i].is_empty(){None}else{picks[i]}),false).unwrap();
        let mut expected=self.original.clone();
        for &id in &self.added {
            let part=&catalogue()[&id];
            let suffix=["colour_black","specular_black","type_gloss"][part.field as usize];
            expected.push(game_hash(&format!("cmn_paint{}_{suffix}",part.channel)));
        }
        (Operation::FillAndPaint(self,edits),expected)
    }

    pub(super) fn preview(&self) -> Vec<u32> {
        self.original.iter().chain(&self.added).copied().collect()
    }

    fn masks(&self) -> [u8;3] {
        let mut masks=[0;3];
        for id in &self.added {
            let part=&catalogue()[id];
            masks[part.field as usize] |= 1 << (part.channel-1);
        }
        masks
    }

    pub(super) fn customize(self,panel: &mut Panel) {
        let masks=self.masks();
        *panel=Panel {
            starter:Some(self),
            active:masks.iter().position(|&m|m!=0).unwrap_or(0),
            custom_sites:Some(masks),
            derived:panel.derived,
            ..Panel::default()
        };
    }

    pub(super) fn summary(&self, ui:&mut egui::Ui) {
        use crate::studio_ui::{ICE,PINK};
        ui.horizontal_wrapped(|ui| {
            ui.weak("From");
            ui.colored_label(ICE,egui::RichText::new(self.donor).strong());
            ui.weak(format!("{} missing {}",self.added.len(),if self.added.len()==1 {"layer"} else {"layers"}));
        });
        for field in Field::ALL {
            let mut row=self.added.iter().map(|id|(id,&catalogue()[id])).filter(|(_,p)|p.field==field).collect::<Vec<_>>();
            if row.is_empty() {continue;}
            row.sort_by_key(|(_,p)|p.channel);
            ui.horizontal_wrapped(|ui| {
                ui.add_sized([80.,22.],egui::Label::new(["Color","Highlight","Finish"][field as usize]));
                for (id,part) in row {
                    if field!=Field::Finish && let Some([r,g,b])=crate::paint_palette::rgb(part.selection) {
                        let (rect,_)=ui.allocate_exact_size(egui::vec2(16.,16.),egui::Sense::hover());
                        ui.painter().rect_filled(rect,4,egui::Color32::from_rgb(r,g,b));
                    }
                    ui.colored_label([ICE,egui::Color32::from_rgb(201,184,255),PINK][field as usize],
                        format!("P{} · {}",part.channel,pretty(part.selection)))
                        .on_hover_text(format!("{id:08X}   {}",part.name));
                }
            });
        }
    }

    pub(super) fn apply(&self, record: &mut Record) -> Result<bool, String> {
        self.apply_with(record, Layers::default())
    }

    pub(super) fn apply_with(&self, record: &mut Record, layers: Layers) -> Result<bool, String> {
        if !choices(record).contains(self) {
            return Err("The vehicle or paint layout changed. Choose the donor again.".into());
        }
        if layers.0[0].iter().any(Option::is_some) {return Err(LAYOUT.into());}
        let mut next = self.preview();
        for edit in layers.edits() {edit.replace(&mut next)?;}
        if mask(&next) != Some([true; 9]) {
            return Err(LAYOUT.into());
        }
        record.set_words(&next)?;
        Ok(true)
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    record: &Record,
    enabled: bool,
    unlinked: bool,
    panel: &mut Panel,
) -> Option<Operation> {
    let items = choices(record);
    if items.is_empty() {
        return None;
    }
    let mut op = None;
    ui.collapsing("Complete body layers from this model · experimental",|ui|{
        ui.label("Keep your parts and add only the missing color, highlight or finish IDs from one factory build. Unknown parts may override them in game. Test a spare copy.");
        if !unlinked {ui.colored_label(crate::studio_ui::PINK,"A linked paint purchase prevents adding layers.");return;}
        for fill in items {
            ui.separator();
            fill.summary(ui);
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(enabled,egui::Button::new("Customize layers")).clicked() {
                    fill.clone().customize(panel);
                }
                if ui.add_enabled(enabled,egui::Button::new(format!("Stage {} {}",fill.added.len(),if fill.added.len()==1 {"layer"} else {"layers"}))).clicked(){
                    op=Some(Operation::Fill(fill.clone()));
                }
            });
        }
    });
    op
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn layer_studio_customized_records() {
        let mut counts=[0usize;6];
        for (label,record) in stock::paint_samples() {
            let options=choices(&record);
            if options.is_empty(){continue;}
            let model=options[0].model;
            let src=record.words();
            let mut changed=src.clone();
            let mut seen=[false;4];
            for (i,&id) in src.iter().enumerate() {
                if let Some((site,_))=trim::layer(id) {
                    let name=if site<9 && site%3==2 {"gloss"} else {"black"};
                    if let Some((next,_))=trim::layer_word(site,name) && next!=id {
                        changed[i]=next;
                        seen[usize::from(site>=9)]=true;
                    }
                }
                for ch in 1..=3 {
                    let tint=|suffix:&str|game_hash(&format!("cmn_window_tint{ch}_{suffix}"));
                    if ["black_00","black_05","black_10","black_20","black_30","black_40","black_50","black_60","black_70","black_80","black_90","black_100"].iter().any(|s|tint(s)==id) {
                        changed[i]=tint("cyan_50");
                        seen[2]=true;
                    }
                }
            }
            for def in body::definitions(model) {
                if let Some(at)=src.iter().position(|w|def.options.contains(w))
                    && changed[at]==src[at] && !catalogue().contains_key(&src[at])
                    && let Some(&alt)=def.options.iter().find(|w|!src.contains(w)) {
                    changed[at]=alt;
                    if compatible(model,&src,&changed){seen[3]=true;break;}
                    changed[at]=src[at];
                }
            }
            if src==changed {println!("Unchanged fixture {label}");continue;}
            let mut live=record.clone();
            live.set_words(&changed).unwrap();
            let current=choices(&live);
            assert_eq!(current.len(),options.len(),"{label}");
            assert!(options[0].apply(&mut live).is_err());
            assert_eq!(live.words(),changed);
            counts[0]+=1;
            for (i,hit) in seen.into_iter().enumerate(){counts[i+1]+=usize::from(hit);}
            for fill in current {
                let mut panel=Panel::default();
                fill.clone().customize(&mut panel);
                let coverage=panel.coverage(&fill.preview());
                let picks=[Some("black"),Some("black"),Some("gloss")];
                let edits=coverage.expand(std::array::from_fn(|i|
                    if coverage.sites[i].is_empty(){None}else{picks[i]}),false).unwrap();
                let mut wanted=changed.clone();
                for &id in &fill.added {
                    let part=&catalogue()[&id];
                    let suffix=["colour_black","specular_black","type_gloss"][part.field as usize];
                    wanted.push(game_hash(&format!("cmn_paint{}_{suffix}",part.channel)));
                }
                let mut tmp=live.clone();
                let mut bad=edits;
                bad.0[3][2]=Some("unknown");
                assert!(fill.apply_with(&mut tmp,bad).is_err());
                assert_eq!(live.raw,tmp.raw);
                assert!(fill.apply_with(&mut tmp,edits).unwrap());
                assert_eq!(tmp.words(),wanted);
                assert_eq!(tmp.plate(),live.plate());
                counts[5]+=1;
            }
            let mut unknown=changed.clone();
            unknown.push(0xa1b2c3d4);
            live.set_words(&unknown).unwrap();
            assert!(choices(&live).is_empty());
            let mut duplicate=changed.clone();
            duplicate.push(*src.iter().find(|&&w|index(w).is_some()).unwrap());
            live.set_words(&duplicate).unwrap();
            assert!(choices(&live).is_empty());
        }
        println!("Layer studio records/rims/cabins/glass/parts/options {counts:?}");
        assert!(counts.iter().all(|&n|n>0));
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn matched_respray_donors_preserve_existing_words() {
        let mut supported = 0;
        let mut fills = 0;
        let mut has_dubsta = false;
        let mut has_stallion = false;
        for (label, raw) in stock::paint_samples() {
            let entries = choices(&raw);
            if entries.is_empty() {
                continue;
            }
            let original = raw.words();
            supported += 1;
            has_dubsta |= label == "Red Queen Dubsta";
            has_stallion |= label == "Apocalypse Stallion";
            for entry in entries {
                let mut edited = raw.clone();
                let expected = entry.added.clone();
                assert!(
                    stock::glass_sources().any(|(m, name, parts)| m == entry.model
                        && name == entry.donor
                        && expected.iter().all(|x| parts.contains(x)))
                );
                assert!(entry.apply(&mut edited).unwrap());
                assert_eq!(edited.plate(), raw.plate());
                let words = edited.words();
                assert!(words.starts_with(&original));
                assert_eq!(words[original.len()..], expected);
                for n in 1..=3 {
                    for field in Field::ALL {
                        assert!(mounted(&words, n, field).is_some());
                    }
                }
                let after = edited.raw.clone();
                assert!(entry.apply(&mut edited).is_err());
                assert!(after == edited.raw);
                assert!(choices(&edited).is_empty());
                let mut changed = raw.clone();
                let mut unexpected = original.clone();
                unexpected.push(0xabcd1234);
                changed.set_words(&unexpected).unwrap();
                assert!(choices(&changed).is_empty());
                assert!(entry.apply(&mut changed).is_err());
                assert_eq!(changed.words(), unexpected);
                fills += 1;
            }
        }
        println!("Matched respray donors {supported} variants, {fills} distinct options");
        assert!(has_dubsta && has_stallion);
        assert!(supported >= 20);
    }
}


pub(in crate::garage) fn layout_orders(model:u32, live:&[u32], added:&[u32]) -> Vec<(&'static str, Vec<usize>)> {
    let mut orders = Vec::new();
    if added.len() < 2 || added.iter().any(|&id| index(id).is_none()) { return orders; }
    for fill in options(model,live) {
        let order: Vec<_> = fill.added.iter().filter_map(|&word|
            added.iter().position(|&id| index(id) == index(word))).collect();
        if order.len() == added.len() && order.iter().copied().ne(0..added.len())
            && !orders.iter().any(|(_,prior)| prior == &order) {
            orders.push((fill.donor,order));
        }
    }
    orders
}


// Rebuild comparison inputs only. The purchase must replay on the live vehicle.
pub(in crate::garage) fn related_before_purchase(model:u32, live:&[u32], field:usize) -> Vec<Vec<u32>> {
    let mut present = [false;9];
    for &id in live {
        if let Some(site) = index(id) { present[site]=true; }
    }
    let mut result=Vec::new();
    for &parts in stock::related_paint_layouts(model) {
        if mask(parts) != Some([true;9]) { continue; }
        let base:Vec<_>=parts.iter().copied().filter(|&id| !is_fixed_plate_id(id)
            && index(id).is_none_or(|i| present[i] || (i%3==2)==(field==2))).collect();
        let size = if field==2 {3} else {6};
        if base.len() < live.len() || base.len() > live.len()+size {continue;}
        if let Some(skip)=optional_word(model,parts)
            && let Some(at)=base.iter().position(|&id|id==skip) {
            let mut smaller=base.clone();
            smaller.remove(at);
            result.push(smaller);
        }
        result.push(base);
    }
    result
}

