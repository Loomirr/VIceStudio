//! Packed rim and interior fields. Never add a missing field or alter the wheel kit.
use super::*;
use crate::studio_ui::{ICE, MUTED, PINK};

const N: usize = 13;
pub(in crate::garage) const METALS: [&str; 5] = ["m_chrome", "m_gold_18k", "m_gold_12k", "m_copper", "m_brass"];
pub(in crate::garage) const FINISHES: [&str; 13] = [
    "chrome_polished",
    "chrome_brushed",
    "anodized",
    "gloss",
    "matte_solid",
    "satin_solid",
    "metallic",
    "metallic_premium",
    "matte_metallic",
    "satin_metallic",
    "ior_00",
    "ior_01",
    "ior_08",
];
fn finish(i: usize) -> bool {
    i < 9 && i % 3 == 2
}
fn prefix(i: usize) -> String {
    if i < 9 {
        format!(
            "cmn_respray_wheel_rim{}_{}_",
            i / 3 + 1,
            ["colour", "specular", "type"][i % 3]
        )
    } else {
        format!("cmn_respray_int_swatch{}_colour_", i - 8)
    }
}
fn title(i: usize) -> String {
    if i < 9 {
        format!(
            "Rim {} · {}",
            i / 3 + 1,
            ["Color", "Highlight", "Finish"][i % 3]
        )
    } else {
        format!("Cabin {}", i - 8)
    }
}
pub(super) struct Part {
    site: usize,
    key: &'static str,
    pub(super) name: String,
    pub(super) evidence: Evidence,
}
struct Index {
    map: HashMap<u32, Part>,
    keys: [Vec<&'static str>; N],
}
fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let observed: BTreeSet<_> = stock::glass_sources()
            .flat_map(|(_, _, p)| p.iter().copied())
            .collect();

        let colors: BTreeSet<_> = color_keys().collect();
        let mut map = HashMap::new();
        let mut keys: [Vec<&'static str>; N] = Default::default();
        let mut elsewhere = BTreeSet::new();
        for (site, row) in keys.iter_mut().enumerate() {
            if finish(site) {
                row.extend(FINISHES)
            } else {
                row.extend(colors.iter().copied());
                if matches!(site, 0 | 3 | 6) {
                    row.extend(METALS);
                }
                if matches!(site, 1 | 4 | 7) {
                    let tag = prefix(site);
                    row.extend(numbered_highlights().filter_map(|(_, name)| name.strip_prefix(tag.as_str())));
                }
                if site >= 9 {
                    row.push("dark_beechwood_brown");
                }
            }
            for &key in row.iter() {
                let name = format!("{}{key}", prefix(site));
                let id = game_hash(&name);
                let evidence = if observed.contains(&id) {
                    elsewhere.insert((site >= 9, key));
                    Evidence::Recorded
                } else {
                    Evidence::ShopOnly
                };
                assert!(!catalogue().contains_key(&id));
                assert!(
                    map.insert(
                        id,
                        Part {
                            site,
                            key,
                            name,
                            evidence
                        }
                    )
                    .is_none()
                );
            }
        }
        for p in map.values_mut() {
            if p.evidence != Evidence::Recorded && elsewhere.contains(&(p.site >= 9, p.key)) {
                p.evidence = Evidence::Parallel
            }
        }
        Index { map, keys }
    })
}
pub(super) fn lookup(id: u32) -> Option<&'static Part> {
    index().map.get(&id)
}
pub(in crate::garage) fn layer(id:u32) -> Option<(usize,&'static str)> {
    lookup(id).map(|p|(p.site,p.key))
}
pub(in crate::garage) fn layer_word(site:usize,key:&str) -> Option<(u32,bool)> {
    let p=part(site,key)?;
    Some((game_hash(&p.name),p.evidence==Evidence::Recorded))
}
pub(super) fn part(site: usize, key: &str) -> Option<&'static Part> {
    let name = format!("{}{key}", prefix(site));
    lookup(game_hash(&name)).filter(|p| p.name == name)
}
fn mounted_trim(words: &[u32]) -> [Option<(usize, u32)>; N] {
    let mut slots = [None; N];
    let mut seen = [false; N];
    for (at, &id) in words.iter().enumerate() {
        if let Some(p) = lookup(id) {
            slots[p.site] = (!seen[p.site]).then_some((at, id));
            seen[p.site] = true;
        }
    }
    slots
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::garage) struct Plan([Option<(u32, u32)>; N]);
#[derive(Clone, Copy)]
pub(in crate::garage) struct Sample([Option<u32>; N]);

#[derive(Default, Clone, Copy, PartialEq)]
pub(in crate::garage) enum Area {
    #[default]
    Both,
    Wheels,
    Colors,
    Highlights,
    Finishes,
    Cabin,
}
impl Area {
    pub(in crate::garage) fn allows(self, i: usize) -> bool {
        match self {
            Self::Both => true,
            Self::Wheels => i < 9,
            Self::Colors => i < 9 && i % 3 == 0,
            Self::Highlights => i < 9 && i % 3 == 1,
            Self::Finishes => finish(i),
            Self::Cabin => i >= 9,
        }
    }
}

// A donor proves the part is fitted. Verify its native slot before copying.
fn donor_match(p: &Part) -> bool {
    if p.evidence == Evidence::Recorded { return true; }
    if finish(p.site) { return false; }
    let field = prefix(p.site);
    let slot = field.trim_start_matches("cmn_").trim_end_matches('_');
    stock::native_component_slot(game_hash(&p.name)) == Some(game_hash(slot))
}

impl Sample {
    pub(in crate::garage) fn read(words: &[u32]) -> Self {
        Self(mounted_trim(words).map(|pair| pair.map(|(_, id)| id)))
    }

    pub(in crate::garage) fn chips(
        self,
        area: Area,
    ) -> impl Iterator<Item = (usize, String, Option<[u8; 3]>)> {
        self.0.into_iter().enumerate().filter_map(move |(i, id)| {
            let p = lookup(id?)?;
            if !area.allows(i) || !donor_match(p) {
                return None;
            }
            Some((i, pretty(p.key), crate::paint_palette::rgb(p.key)))
        })
    }

    // An unknown/duplicate destination never authorizes inserting a field.
    // A match on the source is useful only at that same site on the recipient.
    pub(in crate::garage) fn borrow(self, source: Self, area: Area) -> Plan {
        Plan(std::array::from_fn(|i| {
            let (old, new) = (self.0[i]?, source.0[i]?);
            let p = lookup(new)?;
            (old != new && area.allows(i) && p.site == i && donor_match(p))
                .then_some((old, new))
        }))
    }
}
impl Plan {
    pub(in crate::garage) fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }
    pub(in crate::garage) fn review(&mut self, ui: &mut egui::Ui) {
        for (site, change) in self.0.iter_mut().enumerate() {
            let Some((old, new)) = *change else { continue };
            let (from, to) = (lookup(old).unwrap(), lookup(new).unwrap());
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button("Remove")
                    .on_hover_text(format!("Keep saved {}", title(site)))
                    .clicked()
                {
                    *change = None;
                }
                ui.colored_label(ICE, title(site));
                ui.label(pretty(from.key));
                ui.weak("→");
                if let Some([r, g, b]) = crate::paint_palette::rgb(to.key) {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(24., 15.), egui::Sense::hover());
                    ui.painter().rect(
                        rect,
                        3,
                        egui::Color32::from_rgb(r, g, b),
                        egui::Stroke::new(1., egui::Color32::from_white_alpha(90)),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.strong(format!("{}{}", pretty(to.key), to.evidence.mark()))
                    .on_hover_text(format!("{}   {new:08X}", to.name));
            });
        }
    }
    pub(super) fn apply(&self, record: &mut Record) -> Result<bool, String> {
        let mut words = record.words();
        let slots = mounted_trim(&words);
        let mut changed = false;
        for (i, change) in self.0.iter().enumerate() {
            let Some((old, new)) = *change else { continue };
            let (at, id) = slots[i].ok_or("Missing or ambiguous rim or interior color.")?;
            if id != old || lookup(new).is_none_or(|p| p.site != i) {
                return Err(format!(
                    "{} has changed or the part belongs to a different layer.",
                    title(i)
                ));
            }
            words[at] = new;
            changed |= old != new;
        }
        if changed {
            record.set_words(&words)?;
        }
        Ok(changed)
    }
}
#[derive(Default)]
pub(super) struct Panel {
    library: equipment::TrimBrowser,
    browsing: bool,
    plan: Plan,
    site: usize,
    derived: bool,
    query: String,
    family: &'static str,
    page: usize,
}
impl Panel {
    pub(super) fn pending(&self) -> bool {
        self.plan.count() > 0
    }
    fn choose(&mut self, site: usize) {
        self.site = site;
        self.query.clear();
        self.family = "";
        self.page = 0;
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        words: &[u32],
        enabled: bool,
        garage: (&equipment::Overview, u64),
    ) -> Option<Plan> {
        let slots = mounted_trim(words);
        let first = slots.iter().position(Option::is_some)?;
        if slots[self.site].is_none() {
            self.choose(first);
        }
        let mut edit = None;
        let head =
            egui::CollapsingHeader::new("Rim & cabin colors").open(self.pending().then_some(true));
        #[cfg(feature = "ui-capture")]
        let head = head.default_open(matches!(
            std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),
            Ok("Rim colors" | "Cabin colors" | "Trim library" | "Trim preview")
        ));
        crate::studio_ui::accent_card(ui, PINK, |ui| {
            head.show(ui,|ui|{
 #[cfg(feature="ui-capture")]
 if let Ok(page @ ("Rim colors"|"Cabin colors"|"Trim library"|"Trim preview"))=std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(){
 if page.starts_with("Trim "){self.browsing=true;}
 if page=="Cabin colors"&&slots[9].is_some(){self.site=9;self.family="Red";}
 if page=="Rim colors"{self.family="Blue";}
 ui.scroll_to_cursor(Some(egui::Align::TOP));
 }
 ui.add_enabled_ui(enabled||self.pending(),|ui|{
 ui.push_id("trim",|ui|{
 ui.horizontal_wrapped(|ui|{
    if ui.selectable_value(&mut self.browsing,false,"Edit layers").changed(){self.library.clear_attribution();}
    ui.selectable_value(&mut self.browsing,true,"Sample trim");
 });
 if self.browsing {
    edit=self.library.show(ui,garage,Sample::read(words),&mut self.plan);
    return;
 }
 ui.horizontal_wrapped(|ui|{
 for (start,end,label) in [(0,3,"Rim 1"),(3,6,"Rim 2"),(6,9,"Rim 3"),(9,13,"Cabin")]{
 let Some(ix)=(start..end).find(|&i|slots[i].is_some()) else{continue};
 let active=(start..end).contains(&self.site);
 let staged=self.plan.0[start..end].iter().any(Option::is_some);
 let text=if staged{format!("{label}  •")}else{label.to_string()};
 if ui.selectable_label(active,text).clicked()&&!active{self.choose(ix)}
 }
 ui.separator();
 ui.checkbox(&mut self.derived,"Include inferred options").on_hover_text("One star means seen on another layer. Two stars mean inferred from a body color. Changing this filter keeps staged edits.");
 });
 let start=if self.site>=9{9}else{self.site/3*3};
 let end=if start==9{13}else{start+3};
 ui.horizontal_wrapped(|ui|{
 for i in start..end{
 let Some((_,old))=slots[i] else{continue};
 let id=self.plan.0[i].map_or(old,|(_,n)|n);
 let p=lookup(id).unwrap();
 let tag=if start==9{title(i)}else{["Color","Highlight","Finish"][i%3].into()};
 let color=if id!=old{PINK}else{ICE};
 let button=egui::Button::new(egui::RichText::new(format!("{tag}  ·  {}{}",pretty(p.key),p.evidence.mark())).color(color)).selected(i==self.site).min_size(egui::vec2(95.,34.));
 if ui.add(button).on_hover_text(format!("Saved  ·  {}\n{}   {id:08X}",pretty(lookup(old).unwrap().key),p.name)).clicked(){self.choose(i);}
 }
 });
 let site=self.site;
 let (_,old)=slots[site].unwrap();
 let current=lookup(old).unwrap().key;
 let mut choice=self.plan.0[site].map(|(_,id)|lookup(id).unwrap().key);
 ui.horizontal_wrapped(|ui|{
 let n=self.plan.count();
 if ui.add_enabled(n>0,crate::studio_ui::primary("Apply trim colors")).clicked(){edit=Some(self.plan);}
 if n>0{
 ui.colored_label(PINK,format!("{n} staged")).on_hover_ui(|ui|{
 for (i,c) in self.plan.0.iter().enumerate(){if let Some((a,b))=*c{ui.label(format!("{}   {} → {}",title(i),pretty(lookup(a).unwrap().key),pretty(lookup(b).unwrap().key)));}}
 });
 if choice.is_some()&&ui.button("Reset layer").clicked(){choice=None;}
 if ui.button("Reset all trim").clicked(){self.plan=Plan::default();choice=None;}
 }
 if site<9&&site%3==0&&slots[site+1].is_some(){
 let (_,before)=slots[site+1].unwrap();
 let target=part(site+1,choice.unwrap_or(current)).filter(|p|self.derived||p.evidence==Evidence::Recorded);
 if ui.add_enabled(target.is_some(),egui::Button::new("Match rim highlight")).on_disabled_hover_text("This highlight is unverified. Enable inferred options to try it.").clicked(){
 let id=game_hash(&target.unwrap().name);
 self.plan.0[site+1]=(id!=before).then_some((before,id));
 }
 }
 });
 ui.colored_label(MUTED,if site>=9{"The panels affected by each cabin color vary by model. Seat kits and interior presets stay unchanged."}else{"Rim layers vary by wheel. Packed colors leave wheel kits, shop presets and brake calipers alone."});
 let available:Vec<_>=index().keys[site].iter().copied().filter(|&k|k!=current&&(self.derived||part(site,k).unwrap().evidence==Evidence::Recorded)).collect();
 if finish(site){
 ui.horizontal_wrapped(|ui|{
 for k in available{
 let p=part(site,k).unwrap();
 if ui.selectable_label(choice==Some(k),format!("{}{}",pretty(k),p.evidence.mark())).on_hover_text(&p.name).clicked(){choice=if choice==Some(k){None}else{Some(k)};}
 }
 });
 }else{
 swatches::palette(ui,true,&[],Field::Color,&available,&mut choice,&mut self.query,&mut self.family,&mut self.page,self.derived,Some(site));
 }
 self.plan.0[site]=choice.map(|k|(old,game_hash(&part(site,k).unwrap().name)));
 ui.weak("Swatches are approximate. Check the result in-game on an exported copy.");
 });
 });
 })
        });
        edit
    }
}
#[cfg(test)]
#[path = "garage_trim_tests.rs"]
pub(super) mod tests;


#[cfg(test)]
#[cfg(feature = "private-comparison-tests")]
#[test]
fn three_retired_emergency_trim_values_restore_in_their_exact_packed_slots() {
    for (model, title) in [
        (0x36F2D2CF, "Police '19 Buffalo"),
        (0x57A536C6, "Police Lowline"),
        (0x1044926F, "Police Tempesta"),
    ] {
        let mut save = stock::bridge_donor_fixture();
        let guid = stock::park_bridge_donor(&mut save, model, title).unwrap();
        let (_, cars) = garage(&save).unwrap();
        let car = cars.iter().find(|car| car.guid == guid).unwrap();
        let exact = car.record.words();
        let sample = Sample::read(&exact);
        let mut record = car.record.clone();
        let mut staged = exact.clone();
        let mut expected = Plan::default();
        for (site, slot) in mounted_trim(&exact).into_iter().enumerate() {
            let Some((position, original)) = slot else { continue };
            let alternative = index().map.iter().filter(|&(&id, part)| part.site == site && id != original)
                .map(|(&id, _)| id).min().unwrap();
            staged[position] = alternative;
            expected.0[site] = Some((alternative, original));
        }
        assert!(expected.count() > 0, "{title}");
        let borrowed = Sample::read(&staged).borrow(sample, Area::Both);
        for site in 0..N {
            if let Some((_, original)) = expected.0[site] {
                assert_eq!(borrowed.0[site], expected.0[site].filter(|_| donor_match(lookup(original).unwrap())));
            }
        }
        record.set_words(&staged).unwrap();
        assert!(expected.apply(&mut record).unwrap());
        assert_eq!(record.words(), exact, "{title}");
    }
}

#[test]
fn trim_donors_require_the_same_native_slot() {
    let mut checked = [0; N];
    for (&word, p) in &index().map {
        let field = prefix(p.site);
        let matched = stock::native_component_slot(word) == Some(game_hash(&field[4..field.len()-1]));
        let old = index().map.iter().find(|(k, q)| q.site == p.site && **k != word).unwrap().0;
        let donor = Sample::read(&[word]);
        let plan = Sample::read(&[*old]).borrow(donor, Area::Both);
        assert_eq!(plan.0[p.site], ((matched && !finish(p.site)) || p.evidence == Evidence::Recorded).then_some((*old, word)));
        assert_eq!(Sample::read(&[]).borrow(donor, Area::Both).count(), 0);
        assert_eq!(Sample::read(&[*old, *old]).borrow(donor, Area::Both).count(), 0);
        assert_eq!(Sample::read(&[*old]).borrow(Sample::read(&[word, word]), Area::Both).count(), 0);
        if matched { checked[p.site] += 1; }
    }
    for (site, n) in checked.into_iter().enumerate() {
        if !finish(site) { assert!(n >= 250, "{}", prefix(site)); }
    }
}
