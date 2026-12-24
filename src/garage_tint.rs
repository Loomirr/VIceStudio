//! Three independent glass words. See TINT-RESEARCH.md for reproducible matches.
//! Only replace existing words at their own indices. Never assume vector order.
use super::*;
use crate::studio_ui::{self, ICE, PINK};
use std::sync::LazyLock;
#[path="garage_film.rs"]
mod film;
#[path="garage_glass_experiment.rs"]
mod experiment;
#[path="garage_glass_mix.rs"]
mod mixer;
#[path="garage_saved_glass.rs"]
mod saved;
pub(super) use saved::SavedGlass;
#[cfg(feature="ui-capture")]
pub(super) fn preview_added_film(save:&mut Save, car:&Vehicle)->Result<(),String>{
    film::apply(save,car,film::Choice::StartFilm(0xd2517b29))
}
#[path="garage_glass_sets.rs"]
mod sets;

// Only the reviewed studio flow may opt into either missing-film path.
// Portable look codes never carry consent to add a compact preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setup {
    Compact(u32),
    Purchased(u32),
}
#[cfg(test)]
pub(super) fn remove_test_film(save:&mut Save, car:&Vehicle)->Result<(),String>{
    film::apply(save,car,film::Choice::RemoveTrial)
}
impl Setup {
    pub(super) fn for_car(car:&Vehicle,id:u32)->Option<Self>{
        let links=car.appearance.get(shop::TINT)?;
        let old=film::previous(links).ok()?;
        if old.is_some_and(|p|p!=id) || pane_words(&car.words).ok()?!=[None;3] || film::direct(&car.words).is_some(){
            return None;
        }
        if film::trial_available(car.model?,&car.words){Some(Self::Compact(id))}
        else if old==Some(id) && manufacturer::film_base(&car.words,car.model?).is_some(){
            Some(Self::Purchased(id))
        } else if old.is_none() && film::trial::reviewed_basis(car.model?, &car.words).is_some() {
            let trial = Self::Compact(id);
            trial.preview(&car.words, car.model?, links).ok()?;
            Some(trial)
        } else {None}
    }
    fn choice(self)->film::Choice{
        match self {Self::Compact(id)=>film::Choice::Trial(id),Self::Purchased(id)=>film::Choice::StartFilm(id)}
    }
    pub(super) fn preview(self,parts:&[u32], model:u32, links:&[u32])->Result<Vec<u32>,String>{
        film::preview_setup(parts,model,links,self.choice())
    }
    pub(super) fn apply(self,save:&mut Save,car:&Vehicle)->Result<(),String>{
        film::apply(save,car,self.choice())
    }
}

pub(super) fn plan_film(words:&[u32],model:u32,links:&[u32],id:u32)->Result<Vec<u32>,String>{
    film::preview_for_look(words,model,links,id)
}
pub(super) fn apply_film(save:&mut Save,v:&Vehicle,id:u32)->Result<(),String>{
    film::apply(save,v,film::Choice::Film(id))
}

pub(super) fn film_starter(words:&[u32],model:u32)->Option<Vec<u32>> {
    // A shop film replaces every pane, so the donor's starting shade never
    // decides the result. Require the same three positions for every option.
    let mut base=None;
    for &source in film::pane_options(words,model,&[]) {
        let assembled=source.assemble(words,model,&[]).ok()?;
        if !assembled.starts_with(words) || assembled.len()!=words.len()+3 {return None;}
        let sites=group_sites(&assembled).ok()?;
        if !matches!(sites.len(),3|5)
            || !(words.len()..assembled.len()).all(|i|sites.contains(&i)) {return None;}
        base.get_or_insert(assembled);
    }
    base
}

pub(super) fn copy_factory_layers(words:&mut [u32],source:&[u32])->Result<(),String>{
    let target=indices(words)?;
    let origin=indices(source)?;
    let full=group_sites(words)?.len()==5;
    let source_len=group_sites(source)?.len();
    if full && source_len!=5{return Err("No matching factory glass pair.".into());}
    if !full && source_len==5 && [source[origin[3].ok_or(LAYOUT)?],source[origin[4].ok_or(LAYOUT)?]]!=PAIRS[0]{
        return Err("These factory panes require a different glass pair.".into());
    }
    for i in 0..if full{5}else{3}{
        words[target[i].ok_or(LAYOUT)?]=source[origin[i].ok_or(LAYOUT)?];
    }
    Ok(())
}
// Shop order is front, rear, remaining field. The packed game names number
// these 2, 3, 1. Do not infer the physical surface for field 1 from its index.
const FIELDS: [u8;3] = [2,3,1];
const LABELS: [&str; 3] = ["Front", "Rear", "Extra shade"];
fn pane_id(ch: usize, token:&str) -> u32 {
    game_hash(&format!("cmn_window_tint{}_{token}",FIELDS[ch]))
}
const BLACK: [u8; 12] = [0, 5, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
const COLORS: [(&str, u32); 8] = [
    ("Red", 0x863bcb88),
    ("Pink", 0xcc268890),
    ("Purple", 0x052b49fc),
    ("Blue", 0xa742640c),
    ("Cyan", 0xd2517b29),
    ("Green", 0x0d9f7cce),
    ("Yellow", 0x17fe6b4c),
    ("Orange", 0x008519a1),
];
// The two associated fields have other states on some factory records.
// Switch only a complete, recognized pair as part of a linked preset.
const PAIRS: [[u32; 2]; 2] = [[0x951d9c0c, 0x3d6b5b2b], [0x68db4388, 0x2fa4bf9e]];
// Neighbours of the linked fields in factory records. Preserve them during
// unrelated appearance imports without treating them as editable shades.
const RELATED: [u32; 7] = [
    0xb370d8b2, 0x2b1c3691, 0x689dbdba, 0x83f17461, 0xfcdfaa9c, 0x082dc138, 0xde6c6db6,
];
const PRESETS: [(u32, [u8; 3]); 6] = [
    (0x012d648b, [10, 40, 5]),
    (0xb06aadb3, [20, 50, 5]),
    (0x74baaf84, [20, 70, 5]),
    (0xce61ea15, [40, 70, 5]),
    (0xe056c07b, [50, 70, 5]),
    (0xbf013b34, [70, 90, 20]),
];
#[derive(Clone, Copy)]
enum Shade {
    Black(u8),
    Color(&'static str),
}
impl Shade {
    fn choices() -> impl Iterator<Item = Self> {
        BLACK
            .into_iter()
            .map(Self::Black)
            .chain(COLORS.into_iter().map(|(name, _)| Self::Color(name)))
    }

    fn word(self, ch: usize) -> u32 {
        let token = match self {
            Self::Black(level) => format!("black_{level:02}"),
            Self::Color(name) => format!("{}_50", name.to_lowercase()),
        };
        pane_id(ch, &token)
    }

    fn button_label(self) -> String {
        match self {
            Self::Black(level) => format!("{level}%"),
            Self::Color(name) => name.to_string(),
        }
    }
}
struct Glass {
    ch: usize,
    label: String,
    observed: bool,
}
static WORDS: LazyLock<HashMap<u32, Glass>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for ch in 0..FIELDS.len() {
        for level in BLACK {
            let id = pane_id(ch, &format!("black_{level:02}"));
            assert!(
                map.insert(
                    id,
                    Glass {
                        ch,
                        label: format!("{level}%"),
                        observed: true
                    }
                )
                .is_none()
            )
        }
        for (color, _) in COLORS {
            let id = pane_id(ch, &format!("{}_50", color.to_lowercase()));
            assert!(
                map.insert(
                    id,
                    Glass {
                        ch,
                        label: format!("{color} 50%"),
                        observed: color != "Green" && !(ch == 2 && color == "Red")
                    }
                )
                .is_none()
            )
        }
    }
    map
});
pub(super) fn channel_name(word: u32) -> Option<&'static str> {
    WORDS.get(&word).map(|s| {
        [
            "Window tint · Front",
            "Window tint · Rear",
            "Window tint · Extra shade",
        ][s.ch]
    })
}
pub(super) fn preserved(before: &[u32], after: &[u32]) -> bool {
    let linked = |w: &&u32| {
        WORDS.contains_key(w)
            || PAIRS.iter().any(|p| p.contains(w))
            || RELATED.contains(w)
            || shop::mounted_product(**w).is_some_and(|p| p.slot == shop::TINT)
    };
    before.iter().filter(linked).eq(after.iter().filter(linked))
}
// Police Coquette and Buffalo builds have this whole sequence even when
// there are no mapped panes. Preserve it as a unit, including the shared P1.
pub(super) fn police_glass(words: &[u32]) -> bool {
    let pattern = [0x2b1c3691, PAIRS[0][0], 0xfcdfaa9c, 0x689dbdba];
    words.windows(4).any(|w| w == pattern)
        && pattern
            .iter()
            .all(|key| words.iter().filter(|w| *w == key).count() == 1)
        && matches!(indices(words), Ok([_, _, _, Some(_), None]))
}
pub(super) fn group_sites(words: &[u32]) -> Result<Vec<usize>, String> {
    // 31 factory builds have three panes alone. 54 have one of the
    // two neutral auxiliaries. Keep that singleton in place on conversion
    // and expansion. Linked shop edits still need all five fields.
    match indices(words)? {
        [Some(a), Some(b), Some(c), Some(d), Some(e)] if PAIRS.contains(&[words[d], words[e]]) => {
            Ok(vec![a, b, c, d, e])
        }
        [a, b, c, d, e] if matches!((d, e), (None, None)) || neutral_singleton(words, d, e) => {
            match (a, b, c) {
                (Some(x), Some(y), Some(z)) => Ok(vec![x, y, z]),
                (None, None, None) => Ok(vec![]),
                _ => Err("Incomplete glass channels. Use the pane mixer.".into()),
            }
        }
        _ => Err("Incomplete or mixed glass channels. Use the pane mixer.".into()),
    }
}
fn neutral_singleton(words: &[u32], d: Option<usize>, e: Option<usize>) -> bool {
    match (d, e) {
        (Some(i), None) => words[i] == PAIRS[0][0],
        (None, Some(i)) => words[i] == PAIRS[0][1],
        _ => false,
    }
}
pub(super) fn has_singleton(words: &[u32]) -> bool {
    indices(words).is_ok_and(|[_, _, _, d, e]| neutral_singleton(words, d, e))
}

// For comparing a partial paint layout only. Do not remove neutral singletons
// or unclassified neighbors, even when glass is stored as a compact film.
pub(in crate::garage) fn paint_context(words: &[u32]) -> Option<Vec<u32>> {
    let mut sites = group_sites(words).ok()?;
    let mut films = words.iter().enumerate().filter(|(_,id)|
        shop::mounted_product(**id).is_some_and(|p| p.slot == shop::TINT));
    if let Some((at,_)) = films.next() {
        if !sites.is_empty() || films.next().is_some() { return None; }
        sites.push(at);
    }
    Some(words.iter().enumerate().filter_map(|(i,&w)| (!sites.contains(&i)).then_some(w)).collect())
}

fn indices(w: &[u32]) -> Result<[Option<usize>; 5], String> {
    let mut out = [None; 5];
    for (i, k) in w.iter().enumerate() {
        let ch = WORDS.get(k).map(|s| s.ch).or_else(|| {
            PAIRS
                .iter()
                .find_map(|p| p.iter().position(|x| x == k).map(|j| j + 3))
        });
        if let Some(c) = ch
            && out[c].replace(i).is_some()
        {
            return Err("Duplicate glass channel. This record needs inspection.".into());
        }
    }
    Ok(out)
}
fn linked(id: u32) -> Option<([u32; 5], bool)> {
    if let Some(&(color, _)) = COLORS.iter().find(|&&(_, item)| item == id) {
        let token = format!("{}_50", color.to_lowercase());
        return Some((
            [
                pane_id(0, &token),
                pane_id(1, &token),
                pane_id(2, "black_00"),
                PAIRS[1][0],
                PAIRS[1][1],
            ],
            matches!(color, "Red" | "Pink" | "Purple" | "Cyan" | "Yellow"),
        ));
    }
    let &(_, levels) = PRESETS.iter().find(|&&(item, _)| item == id)?;
    let mut result = [0, 0, 0, PAIRS[0][0], PAIRS[0][1]];
    for i in 0..3 {
        result[i] = pane_id(i, &format!("black_{:02}", levels[i]))
    }
    Some((result, matches!(id, 0xe056c07b | 0xbf013b34)))
}
#[derive(Clone, Copy)]
enum Pick {
    Mix([Option<u32>; 3]),
    #[cfg(test)]
    Single(usize, u32),
    #[cfg(test)]
    Match(Shade),
    Set(u32),
}
fn change(words: &[u32], pick: Pick) -> Result<Vec<u32>, String> {
    let positions = indices(words)?;
    let mut new = words.to_vec();
    match pick {
        Pick::Mix(values) => {
            for (ch, value) in values.into_iter().enumerate() {
                if let Some(id) = value {
                    if WORDS.get(&id).is_none_or(|s| s.ch != ch) {
                        return Err("Unexpected glass component for this pane.".into());
                    }
                    new[positions[ch].ok_or("Missing tint channel.")?] = id;
                }
            }
            if new == words {
                return Err("Choose a different glass combination.".into());
            }
        }
        #[cfg(test)]
        Pick::Single(ch, k) => {
            if WORDS.get(&k).is_none_or(|s| s.ch != ch) {
                return Err("Wrong tint channel.".into());
            }
            new[positions[ch].ok_or("Missing tint channel.")?] = k;
        }
        #[cfg(test)]
        Pick::Match(shade) => {
            let panes = &positions[..FIELDS.len()];
            if panes.iter().all(Option::is_none) {
                return Err("No mapped glass channels.".into());
            }
            for (ch, &position) in panes.iter().enumerate() {
                if let Some(at) = position {
                    new[at] = shade.word(ch);
                }
            }
        }
        Pick::Set(item) => {
            let (parts, _) = linked(item).ok_or("Unmapped tint selection.")?;
            let [Some(a), Some(b), Some(c), Some(d), Some(e)] = positions else {
                return Err("Missing a linked glass field.".into());
            };
            if !PAIRS.contains(&[words[d], words[e]]) {
                return Err("Mixed factory glass settings.".into());
            }
            for (at, k) in [a, b, c, d, e].into_iter().zip(parts) {
                new[at] = k;
            }
        }
    }
    Ok(new)
}
fn edit(save: &mut Save, v: &Vehicle, pick: Pick) -> Result<(), String> {
    if let Pick::Mix(choices) = pick {
        return apply_mix(save, v, choices);
    }
    let words = change(&v.words, pick)?;
    let item = match pick {
        Pick::Set(id) => Some(id),
        _ => None,
    };
    appearance_capture::write_tint(save, v, words, item)
}

struct GlassDonor {
    name: &'static str,
    components: Vec<u32>,
    neighbors: Vec<u32>,
}

fn glass_donor(model: u32) -> Option<&'static GlassDonor> {
    static DONORS: LazyLock<HashMap<u32, Option<GlassDonor>>> = LazyLock::new(|| {
        let mut donors = HashMap::new();
        for (model, name, words) in stock::glass_sources() {
            let Ok(mut sites) = group_sites(words) else {
                continue;
            };
            if sites.is_empty() || has_singleton(words) || film::direct(words).is_some() {
                continue;
            }
            sites.sort_unstable();
            let components: Vec<_> = sites.into_iter().map(|at| words[at]).collect();
            let neighbors: Vec<_> = words.iter().copied().filter(|word| RELATED.contains(word)).collect();
            donors
                .entry(model)
                .and_modify(|donor: &mut Option<GlassDonor>| {
                    if donor.as_ref().is_some_and(|known| {
                        known.components != components || known.neighbors != neighbors
                    }) {
                        *donor = None;
                    }
                })
                .or_insert_with(|| {
                    Some(GlassDonor {
                        name,
                        components,
                        neighbors,
                    })
                });
        }
        donors
    });
    DONORS.get(&model)?.as_ref()
}

fn expanded_mix_base(
    words: &[u32],
    model: u32,
    links: &[u32],
) -> Result<(Vec<u32>, Option<&'static str>), String> {
    match links {
        [] => (),
        [id] if shop::find(shop::TINT, *id).is_some() => (),
        _ => return Err("Cannot clear an unidentified or duplicate tint purchase.".into()),
    }
    let mut compact = words
        .iter()
        .enumerate()
        .filter(|(_, word)| film::direct(&[**word]).is_some());
    let (at, _) = compact.next().ok_or("No compact film fitted.")?;
    if compact.next().is_some() || !group_sites(words)?.is_empty() {
        return Err("Overlapping glass layouts.".into());
    }
    if let Ok(base) = manufacturer::factory_film(words, model) {
        return Ok((base, None));
    }
    let donor = glass_donor(model)
        .filter(|donor| {
            !has_singleton(words)
                && words
                    .iter()
                    .filter(|word| RELATED.contains(word))
                    .eq(&donor.neighbors)
        })
        .ok_or("No complete, unambiguous pane layout for this model.")?;
    let mut base = words.to_vec();
    base.splice(at..=at, donor.components.iter().copied());
    Ok((base, Some(donor.name)))
}

pub(super) fn plan_mix(
    words: &[u32],
    model: u32,
    links: &[u32],
    choices: [Option<u32>; 3],
) -> Result<Vec<u32>, String> {
    if film::direct(words).is_some() {
        let (base, _) = expanded_mix_base(words, model, links)?;
        return change(&base, Pick::Mix(choices));
    }
    change(words, Pick::Mix(choices))
}

pub(super) fn apply_mix(
    save: &mut Save,
    view: &Vehicle,
    choices: [Option<u32>; 3],
) -> Result<(), String> {
    let links = &view.appearance[shop::TINT];
    let packed = film::direct(&view.words).is_some();
    let model = view.model.ok_or(LAYOUT)?;
    let next = plan_mix(&view.words, model, links, choices)?;
    if !packed {
        return appearance_capture::write_tint(save, view, next, None);
    }
    let mut staged = save.clone();
    appearance_capture::write_tint(&mut staged, view, next.clone(), None)?;
    if !links.is_empty() {
        let (inventory, cars) = garage(&staged)?;
        let overview = Overview::read(&staged, &inventory, &cars)?;
        let updated = overview.car(view.guid).ok_or(LAYOUT)?;
        if updated.appearance[shop::TINT] != *links {
            return Err("The tint purchase changed. Reopen the garage.".into());
        }
        appearance_capture::edit_inventory_tint(&mut staged, updated, None)?;
    }
    let (inventory, cars) = garage(&staged)?;
    let overview = Overview::read(&staged, &inventory, &cars)?;
    let updated = overview.car(view.guid).ok_or(LAYOUT)?;
    let mut appearance = view.appearance.clone();
    appearance.insert(shop::TINT, Vec::new());
    if updated.words != next || updated.appearance != appearance {
        return Err("The glass mix and tint purchase failed read-back.".into());
    }
    *save = staged;
    Ok(())
}
// A purchase on its own is not a sample. Require the five mounted fields to
// match the named item on the donor, regardless of their order in the file.
pub(super) fn linked_source(words:&[u32],items:&[u32])->Option<u32>{
    let &[item]=items else{return None};
    if group_sites(words).ok()?.len()!=5 || words.iter().any(|&w|shop::mounted_product(w).is_some_and(|p|p.slot==shop::TINT)){return None;}
    (change(words,Pick::Set(item)).ok()?==words).then_some(item)
}
pub(super) fn linked_preview(words:&[u32],item:u32)->Result<Vec<u32>,String>{
    if group_sites(words)?.len()!=5 || words.iter().any(|&w|shop::mounted_product(w).is_some_and(|p|p.slot==shop::TINT)){return Err("This car needs a complete linked glass layout.".into());}
    change(words,Pick::Set(item))
}
pub(super) fn apply_linked(save:&mut Save,car:&Vehicle,item:u32)->Result<(),String>{
    match car.appearance.get(shop::TINT).map(Vec::as_slice) {
        Some([]) => (),
        Some([id]) if shop::find(shop::TINT,*id).is_some() => (),
        _ => return Err("Cannot replace an unidentified shop selection.".into()),
    }
    let next=linked_preview(&car.words,item)?;
    if linked_source(&car.words,&car.appearance[shop::TINT])==Some(item){return Err("Already fitted.".into());}
    let mut staged=save.clone();
    if next==car.words{
        appearance_capture::edit_inventory_tint(&mut staged,car,Some(item))?;
    }else{
        edit(&mut staged,car,Pick::Set(item))?;
    }
    let (inv,cars)=garage(&staged)?;
    let data=Overview::read(&staged,&inv,&cars)?;
    let after=data.car(car.guid).ok_or(LAYOUT)?;
    if after.words!=next || linked_source(&after.words,&after.appearance[shop::TINT])!=Some(item){
        return Err("The tint and purchase did not match on read-back.".into());
    }
    *save=staged;
    Ok(())
}
pub(super) fn pane_words(words: &[u32]) -> Result<[Option<u32>; 3], String> {
    let [front, rear, third, ..] = indices(words)?;
    Ok([front, rear, third].map(|slot| slot.map(|at| words[at])))
}

fn glass_label(word: Option<u32>) -> &'static str {
    word.map_or("—", |id| WORDS[&id].label.as_str())
}

fn glass_summary(words: [Option<u32>; 3]) -> String {
    let [front, rear, third] = words.map(glass_label);
    format!("Front {front}   /   Rear {rear}   /   Extra shade {third}")
}

// Only show a pane breakdown if the saved layout itself contains those
// values. Never expand a compact shop film for a fitted label.
pub(super) fn fitted_shades(words: &[u32]) -> Option<String> {
    let [Some(front), Some(rear), Some(other)] = pane_words(words).ok()? else { return None };
    let [a,b,c] = [front, rear, other].map(|id| {
        let label = displayed_shade(id);
        label.replace(" 50%", "")
    });
    Some(if a == b && b == c { format!("All · {a}") } else { format!("{a} / {b} / {c}") })
}

pub(super) fn fitted_film(words: &[u32]) -> Option<(u32, bool)> {
    let id = mixer::exact_film(words)?;
    Some((id, linked(id)?.1))
}

pub(super) fn mounted_summary(words: &[u32]) -> Option<String> {
    let panes = pane_words(words).ok()?;
    panes
        .iter()
        .any(Option::is_some)
        .then(|| glass_summary(panes))
}

struct FactorySource {
    model: u32,
    title: &'static str,
    search: String,
}

fn factory_presets() -> &'static BTreeMap<[u32; 3], Vec<FactorySource>> {
    static PRESET_GROUPS: LazyLock<BTreeMap<[u32; 3], Vec<FactorySource>>> = LazyLock::new(|| {
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (model, title, words) in stock::glass_sources() {
            if let Ok([Some(front), Some(rear), Some(third)]) = pane_words(words) {
                groups
                    .entry([front, rear, third])
                    .or_default()
                    .push(FactorySource {
                        model,
                        title,
                        search: title.to_lowercase(),
                    });
            }
        }
        for sources in groups.values_mut() {
            sources.sort_unstable_by_key(|source| (source.title, source.model));
        }
        groups
    });
    &PRESET_GROUPS
}

fn staged_words(current: [Option<u32>; 3], proposed: [Option<u32>; 3]) -> [Option<u32>; 3] {
    std::array::from_fn(|ch| {
        proposed[ch].filter(|&word| current[ch].is_some_and(|mounted| mounted != word))
    })
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Auto,
    Linked,
    Starters,
    Sets,
    Mix,
    Presets,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum PresetOrigin {
    #[default]
    Factory,
    Save,
}

#[derive(Default)]
pub(in crate::garage) struct Panel {
    shop: film::Panel,
    experiment: experiment::Panel,
    tab: Tab,
    origin: PresetOrigin,
    query: String,
    page: usize,
    staged: [Option<u32>; 3],
    mixer: mixer::Controls,
    sets: sets::Browser,
}

impl Panel {
    pub(in crate::garage) fn has_pending(&self) -> bool {
        self.experiment.pending() || self.sets.pending() || self.shop.review.is_some() || self.mixer.pair_pending() || self.staged.iter().any(Option::is_some)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        v: &Vehicle,
        overview: &Overview,
        enabled: bool,
        direct_tab: bool,
    ) -> Option<Result<(), String>> {
        let current = match pane_words(&v.words) {
            Ok(words) => words,
            Err(e) => {
                ui.weak(e);
                return None;
            }
        };
        let direct=film::direct(&v.words);
        let missing = current.iter().all(Option::is_none) && direct.is_none();
        let recovery = missing.then(|| manufacturer::missing_glass(v)).flatten();
        let starters=missing && v.model.is_some_and(|model|!film::pane_options(&v.words,model,&v.appearance[shop::TINT]).is_empty());
        let has_sets = sets::available(v, overview);
        let trial=missing && v.model.is_some_and(|model|film::trial_available(model,&v.words));
        let purchased=missing && matches!(film::previous(&v.appearance[shop::TINT]),Ok(Some(_)))
            && v.model.is_some_and(|m|manufacturer::film_base(&v.words,m).is_some() || trial);
        let films_only=trial || purchased || direct.is_some() && v.model.is_some_and(|model|
            film::can_remove_trial(model,&v.words,&v.appearance[shop::TINT]));
        let reviewed_trial = missing && v.model.is_some_and(|model| film::trial::reviewed_basis(model, &v.words).is_some());
        let importable_panes = missing && film::accepts_imported_panes(&v.words, &[]);
        if missing && recovery.is_none() && !starters && !has_sets && !films_only && !reviewed_trial && !importable_panes {
                if v.model.is_some_and(|model|!film::pane_options(&v.words,model,&[]).is_empty()){
                    ui.weak("The saved shop purchase conflicts with adding panes. Check Tint purchase before changing it.");
                } else {
                    ui.weak("No recognized panes or matching factory glass for this model.");
                }
            return None;
        }
        let pending = self.has_pending();
        if films_only { self.tab=Tab::Linked; }
        else if self.tab==Tab::Auto {
            self.tab=if missing && recovery.is_none() && !starters {
                    if has_sets { Tab::Sets } else { Tab::Linked }
                }
                else if missing {Tab::Mix} else {Tab::Linked};
        }
        let enabled = enabled || pending;
        let header = egui::CollapsingHeader::new(format!(
            "Window tint   ·   {}",
            if purchased {"Fit saved purchase".to_owned()} else if trial {"Try a compact film".to_owned()}
            else if missing { "Add factory panes".to_owned() } else {direct.map_or_else(||glass_summary(current),|p|p.name.to_string())}
        ))
        .id_salt("glass")
        .open((direct_tab || pending).then_some(true));
        #[cfg(feature = "ui-capture")]
        let preview_tab = match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            Ok("Tint"|"Glass mix"|"RSX shades"|"Mix repair"|"Glass profile"|"Profile setup") => Some(Tab::Mix),
            Ok("Tint presets") => Some(Tab::Presets),
            Ok("Factory sets") => Some(Tab::Sets),
            Ok("Pane sources") => Some(Tab::Starters),
            Ok("Film shop"|"Film review"|"Film setup"|"Compact trial"|"Tuned film"|"Pane experiment") => Some(Tab::Linked),
            _ => None,
        };
        #[cfg(feature = "ui-capture")]
        let header = header.default_open(preview_tab.is_some());
        let mut mix = None;
        let mut film_edit=None;
        let mut set_edit=None;
        let mut pane_edit=None;
        header.show(ui, |ui| {
            #[cfg(feature = "ui-capture")]
            if let Some(tab) = preview_tab {
                self.tab = tab;
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Film review"){self.shop.review=Some(film::Choice::Film(0x499284a2));}
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Film setup"){self.shop.review=Some(film::Choice::StartFilm(0xd2517b29));}
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Tuned film"){self.shop.review=Some(film::Choice::RemoveTrial);}
                ui.scroll_to_cursor_animation(Some(egui::Align::TOP), egui::style::ScrollAnimation::none());
            }
            if !missing && self.tab==Tab::Starters {self.tab=Tab::Mix;}
            if !has_sets && self.tab==Tab::Sets {self.tab=Tab::Mix;}
            if self.sets.pending() {
                set_edit=self.sets.show(ui,save,v,overview,enabled);
                return;
            }
            if self.tab==Tab::Linked && (!pending || self.experiment.pending()) {
                let reviewing=self.experiment.pending();
                pane_edit=self.experiment.show(ui,save,v,enabled);
                if reviewing || self.experiment.pending() || pane_edit.is_some(){return;}
            }
            if missing && !starters && self.tab==Tab::Starters { self.tab=Tab::Mix; }
            if missing && !films_only && self.shop.review.is_none() {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Linked, "Film shop");
                    if starters {ui.selectable_value(&mut self.tab, Tab::Starters, "Same-model panes");}
                    ui.selectable_value(&mut self.tab, Tab::Mix, "Mix panes");
                    ui.selectable_value(&mut self.tab, Tab::Presets, "Vehicle presets");
                    if has_sets {ui.selectable_value(&mut self.tab,Tab::Sets,"Factory sets");}
                });
            } else if !missing && !films_only && self.shop.review.is_none(){
            if has_sets {
                studio_ui::tabs(ui,&mut self.tab,[
                    (Tab::Linked,"Film shop"),(Tab::Mix,"Mix panes"),
                    (Tab::Presets,"Vehicle presets"),(Tab::Sets,"Factory sets")]);
            } else {
            studio_ui::tabs(
                ui,
                &mut self.tab,
                [
                    (Tab::Linked, "Film shop"),
                    (Tab::Mix, "Mix panes"),
                    (Tab::Presets, "Vehicle presets"),
                ],
            );
            }
            }
            if self.tab != Tab::Mix { self.mixer.revoke(); }
            match self.tab {
                Tab::Auto => unreachable!("initial tab selected above"),
                Tab::Sets => {
                    if self.has_pending() {ui.weak("Apply or discard your mix in Mix panes.");}
                    else {set_edit=self.sets.show(ui,save,v,overview,enabled);}
                }
                Tab::Linked | Tab::Starters => {
                    if self.mixer.pair_pending() || self.staged.iter().any(Option::is_some) {
                        ui.weak("Apply or discard your mix in Mix panes.");
                    }else{
                        film_edit=self.shop.show(ui,v,enabled,self.tab==Tab::Starters);
                    }
                }
                Tab::Mix | Tab::Presets => {
                    let panes = if missing || direct.is_some() {
                        match self.mixer.starting_panes(ui, v, recovery.as_ref(), pending) {
                            Ok(panes) => panes,
                            Err(error) => {
                                ui.weak(error);
                                return;
                            }
                        }
                    } else {
                        self.mixer.clear_source();
                        current
                    };
                    if self.tab == Tab::Mix {
                        mix = self.mixer.show(ui, v, panes, &mut self.staged, enabled, missing);
                    } else {
                        self.preset_controls(ui, v, overview, panes, enabled);
                    }
                }
            }
        });
        if let Some(result)=pane_edit{
            if result.is_ok(){*self=Default::default();}
            return Some(result);
        }
        if set_edit.is_some(){return set_edit;}
        if let Some(choice)=film_edit{
            let result=film::apply(save,v,choice);
            if result.is_ok(){self.shop.review=None;}
            return Some(result);
        }
        mix.map(|request| {
            let result = request.apply(save, v);
            if result.is_ok() {
                self.staged = [None; 3];
                self.mixer = Default::default();
            }
            result
        })
    }

    fn preset_controls(
        &mut self,
        ui: &mut egui::Ui,
        target: &Vehicle,
        overview: &Overview,
        current: [Option<u32>; 3],
        enabled: bool,
    ) {
        ui.colored_label(
            studio_ui::MUTED,
            "Pick a vehicle to preview its tint. Only matching panes carry over.",
        );
        let previous = self.origin;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.origin, PresetOrigin::Factory, "Factory recipes");
            ui.selectable_value(&mut self.origin, PresetOrigin::Save, "From this save");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(160.)
                        .hint_text("Search vehicles"),
                )
                .changed()
            {
                self.page = 0;
            }
        });
        if previous != self.origin {
            self.page = 0;
        }
        let terms: Vec<_> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut rows = Vec::new();
        match self.origin {
            PresetOrigin::Factory => {
                for (&words, sources) in factory_presets() {
                    let mut matches = sources
                        .iter()
                        .filter(|source| terms.iter().all(|term| source.search.contains(term)))
                        .collect::<Vec<_>>();
                    if matches.is_empty() {
                        continue;
                    }
                    matches
                        .sort_by_key(|source| (Some(source.model) != target.model, source.title));
                    let lead = matches[0];
                    let more = matches.len() - 1;
                    let name = if more == 0 {
                        lead.title.to_owned()
                    } else {
                        format!("{} · +{more} sources", lead.title)
                    };
                    let other_names = matches
                        .iter()
                        .skip(1)
                        .take(8)
                        .map(|source| source.title)
                        .collect::<Vec<_>>()
                        .join("\n");
                    let details = if more > 8 {
                        format!("{other_names}\n{} more · search by vehicle name", more - 8)
                    } else {
                        other_names
                    };
                    rows.push(PresetRow {
                        name,
                        details,
                        same_model: Some(lead.model) == target.model,
                        words: words.map(Some),
                    });
                }
            }
            PresetOrigin::Save => {
                for v in &overview.vehicles {
                    let Ok(words) = pane_words(&v.words) else {
                        continue;
                    };
                    if v.guid == target.guid
                        || current
                            .iter()
                            .zip(words)
                            .all(|(a, b)| a.is_none() || b.is_none())
                    {
                        continue;
                    }
                    let storage = v.storage().unwrap_or("");
                    let name = if storage.is_empty() {
                        v.title.clone()
                    } else {
                        format!("{} · {storage}", v.title)
                    };
                    let search = name.to_lowercase();
                    if terms.iter().all(|term| search.contains(term)) {
                        rows.push(PresetRow {
                            name,
                            details: String::new(),
                            same_model: v.model.is_some() && v.model == target.model,
                            words,
                        });
                    }
                }
            }
        }
        rows.sort_unstable_by(|a, b| {
            (!a.same_model, &a.name, a.words).cmp(&(!b.same_model, &b.name, b.words))
        });
        if rows.is_empty() {
            ui.weak(match self.origin {
                PresetOrigin::Factory => "No matching factory recipes.",
                PresetOrigin::Save => "No matching vehicles with usable glass in this save.",
            });
            return;
        }
        const PER_PAGE: usize = 4;
        let pages = rows.len().div_ceil(PER_PAGE);
        self.page = self.page.min(pages - 1);
        if pages > 1 {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.weak(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            });
        }
        for (row, preset) in rows
            .iter()
            .enumerate()
            .skip(self.page * PER_PAGE)
            .take(PER_PAGE)
        {
            ui.push_id(row, |ui| {
                studio_ui::surface(7).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let proposed = staged_words(current, preset.words);
                    ui.horizontal_wrapped(|ui| {
                        let title = ui.strong(&preset.name);
                        if !preset.details.is_empty() {
                            title.on_hover_text(&preset.details);
                        }
                        if preset.same_model {
                            ui.colored_label(ICE, "Same model");
                        }
                        let can_stage = proposed.iter().any(Option::is_some) || self.has_pending();
                        if ui
                            .add_enabled(
                                enabled && can_stage,
                                egui::Button::new(if can_stage {
                                    "Stage glass"
                                } else {
                                    "Already fitted"
                                }),
                            )
                            .clicked()
                        {
                            self.staged = proposed;
                            self.tab = Tab::Mix;
                        }
                    });
                    ui.colored_label(studio_ui::MUTED, glass_summary(preset.words));
                });
            });
        }
    }
}

#[cfg(test)]
#[path = "garage_tint_mix_tests.rs"]
mod compact_mix_tests;

struct PresetRow {
    name: String,
    details: String,
    same_model: bool,
    words: [Option<u32>; 3],
}

pub(super) fn tint_preview(word: u32) -> ([u8; 3], u8) {
    let glass = &WORDS[&word];
    for shade in Shade::choices() {
        if shade.word(glass.ch) != word {
            continue;
        }
        let color = match shade {
            Shade::Black(percent) => return ([5, 6, 12], (percent as u16 * 255 / 100) as u8),
            Shade::Color("Blue") => [20, 60, 220],
            Shade::Color("Cyan") => [0, 228, 234],
            Shade::Color("Yellow") => [255, 201, 8],
            Shade::Color("Green") => [0, 175, 89],
            Shade::Color("Red") => [231, 17, 38],
            Shade::Color("Pink") => [241, 33, 156],
            Shade::Color("Purple") => [136, 22, 242],
            Shade::Color("Orange") => [247, 97, 3],
            _ => continue,
        };
        return (color, 164);
    }
    ([0; 3], 0)
}

/// What a shop film does to the front and rear windows, for a drawn sample.
/// Smoke films save no level of their own, so theirs follow the order of their names.
pub(super) fn film_sample(id: u32) -> [([u8; 3], u8); 2] {
    if let Some((values, _)) = linked(id) {
        return [tint_preview(values[0]), tint_preview(values[1])];
    }
    let hide = match shop::find(shop::TINT, id).map_or("", |p| p.name) {
        "Light Smoke" => 80,
        "Medium Smoke" => 118,
        "Dark Smoke" => 156,
        "Deep Smoke" => 184,
        "Limo Tint" => 216,
        "Blackout" => 246,
        _ => 0,
    };
    [([5, 6, 12], hide); 2]
}

fn displayed_shade(word: u32) -> String {
    let glass = &WORDS[&word];
    if glass.observed {
        glass.label.clone()
    } else {
        format!("{} *", glass.label)
    }
}

fn shade_label(shade: Shade, observed: bool) -> String {
    let label = shade.button_label();
    if observed {
        label
    } else {
        format!("{label} *")
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_shop_film_has_its_own_sample() {
        let films: Vec<_> = shop::products().iter().filter(|p| p.slot == shop::TINT).collect();
        let seen: std::collections::BTreeSet<_> = films.iter().map(|p| film_sample(p.id)).collect();
        assert_eq!((films.len(), seen.len()), (20, 20));
        assert!(seen.iter().flatten().all(|&(_, hide)| hide > 0));
    }
    #[test]
    fn glass_neighbors_are_preserved_without_assigning_pane_names() {
        let before = [Shade::Black(40).word(0), Shade::Black(20).word(1)];
        for key in RELATED {
            let original = [before[0], key, before[1]];
            assert!(!preserved(&original, &before));
            assert!(!preserved(&before, &original));
            assert!(channel_name(key).is_none());
            let new = Shade::Black(10).word(1);
            let mixed = change(&original, Pick::Mix([None, Some(new), None])).unwrap();
            assert_eq!(mixed, [before[0], key, new]);
        }
        let counts = RELATED.map(|k| stock::glass_sources().filter(|(_, _, w)| w.contains(&k)).count());
        assert_eq!(counts, [1, 117, 83, 2321, 77, 241, 1851]);
    }

    #[test]
    fn glass_component_names_match_previous_ids_and_recipes(){
        let old=[0x7bc8d14a,0x7bf870c3,0x78094447];
        let observed=stock::glass_sources().flat_map(|(_,_,words)|words.iter().copied()).collect::<BTreeSet<_>>();
        let mut counts=[0;3];
        for (ch,seed) in old.into_iter().enumerate(){
            for shade in Shade::choices(){
                let token=match shade{
                    Shade::Black(n)=>format!("black_{n:02}"),
                    Shade::Color(s)=>format!("{}_50",s.to_lowercase())
                };
                let id=shade.word(ch);
                assert_eq!(id,shop::extend(seed,&token));
                assert_eq!(ch, WORDS[&id].ch);
                if WORDS[&id].observed {
                    assert!(observed.contains(&id), "Prior verified shade {id:08X} missing from native sources");
                    counts[ch] += 1;
                }
            }
        }
        assert_eq!(counts,[19,19,18]);
    }
    #[test]
    fn glass_paired_evidence_and_guards() {
        let red = [0x68db4388, 0x2fa4bf9e, 0xd5cb132d, 0xe9be03d0, 0x8511acb6];
        let split = [0x951d9c0c, 0x3d6b5b2b, 0x19f49b7b, 0x5f312008, 0xc7962957];
        assert_eq!(change(&red, Pick::Set(0xe056c07b)).unwrap(), split);
        assert_eq!(change(&split, Pick::Set(0x863bcb88)).unwrap(), red);
        assert_eq!(
            change(&split, Pick::Set(0x052b49fc)).unwrap()[3..],
            [0x16a6a568, 0x1d7a8a42]
        );
        assert_eq!(
            change(&red, Pick::Set(0xcc268890)).unwrap()[3..],
            [0x903b6652, 0x3f743d96]
        );
        assert_eq!(WORDS.len(), 60);
        assert!(change(&red, Pick::Single(1, red[3])).is_err());
        assert!(change(&[red[3], red[3]], Pick::Single(0, split[3])).is_err());
        assert!(change(&red[..4], Pick::Set(0xe056c07b)).is_err());
        assert!(
            change(
                &[red[0], split[1], red[2], red[3], red[4]],
                Pick::Set(0xe056c07b)
            )
            .is_err()
        );
        assert!(!preserved(&red, &split));
        for (&id, s) in WORDS.iter() {
            let new = change(&red, Pick::Single(s.ch, id)).unwrap();
            assert_eq!(
                new.iter().zip(red).filter(|(a, b)| **a != *b).count(),
                usize::from(!red.contains(&id))
            );
        }
        for item in COLORS
            .iter()
            .map(|r| r.1)
            .chain(PRESETS.iter().map(|r| r.0))
        {
            assert!(shop::find(shop::TINT, item).is_some());
            let first = change(&red, Pick::Set(item)).unwrap();
            assert_eq!(change(&first, Pick::Set(0x863bcb88)).unwrap(), red);
        }
    }
    #[test]
    fn glass_matches_available_panes_without_linking() {
        let all = [
            0x2fa4bf9e, 0xe9be03d0, 0x12345678, 0xd5cb132d, 0x68db4388, 0x8511acb6,
        ];
        let partial = [0x12345678, 0x8511acb6, 0x3d6b5b2b, 0xe9be03d0, 0x68db4388];
        let single = [0x12345678, 0xd5cb132d];
        let choices: Vec<_> = Shade::choices().collect();
        assert_eq!(choices.len(), 20);
        for shade in choices {
            let label = match shade {
                Shade::Black(level) => format!("{level}%"),
                Shade::Color(name) => format!("{name} 50%"),
            };
            let expected = |ch| {
                WORDS
                    .iter()
                    .find(|(_, glass)| glass.ch == ch && glass.label == label)
                    .map(|(&word, _)| word)
                    .unwrap()
            };
            let [front, rear, glass] = [0, 1, 2].map(expected);
            let pick = Pick::Match(shade);
            let matched = change(&all, pick).unwrap();
            assert_eq!(matched, [all[0], front, all[2], glass, all[4], rear]);
            assert_eq!(change(&matched, pick).unwrap(), matched);
            assert_eq!(
                change(&partial, pick).unwrap(),
                [partial[0], rear, partial[2], front, partial[4]]
            );
            assert_eq!(change(&single, pick).unwrap(), [single[0], glass]);
        }
        let pick = Pick::Match(Shade::Black(50));
        assert!(change(&[0x951d9c0c, 0x3d6b5b2b], pick).is_err());
        assert!(change(&[0x5f312008, 0xe9be03d0], pick).is_err());
        assert!(change(&[0xe9be03d0, 0x951d9c0c, 0x68db4388], pick).is_err());
    }

    #[test]
    fn mixed_glass_replaces_only_selected_panes() {
        let original = [
            0x2fa4bf9e, 0xe9be03d0, 0x12345678, 0xd5cb132d, 0x68db4388, 0x8511acb6,
        ];
        let front = Shade::Black(20).word(0);
        let rear = Shade::Color("Blue").word(1);
        let third = Shade::Black(100).word(2);
        let mix = [Some(front), None, Some(third)];
        assert_eq!(
            change(&original, Pick::Mix(mix)).unwrap(),
            [
                original[0],
                front,
                original[2],
                third,
                original[4],
                original[5]
            ]
        );
        assert!(change(&original, Pick::Mix([None; 3])).is_err());
        assert!(change(&original, Pick::Mix([Some(original[1]), None, None])).is_err());
        assert!(change(&original, Pick::Mix([Some(front), Some(third), None])).is_err());
        assert!(change(&original, Pick::Mix([Some(0x12345678), None, None])).is_err());
        assert!(change(&original[..5], Pick::Mix([Some(front), Some(rear), None])).is_err());
        assert!(change(&[original[1], original[1]], Pick::Mix(mix)).is_err());
        assert_eq!(
            change(&original[..5], Pick::Mix(mix)).unwrap(),
            [original[0], front, original[2], third, original[4]]
        );

        let mut panel = Panel::default();
        assert!(!panel.has_pending());
        panel.staged = staged_words(
            pane_words(&original[..5]).unwrap(),
            [Some(front), Some(rear), Some(original[3])],
        );
        assert_eq!(panel.staged, [Some(front), None, None]);
        assert!(panel.has_pending());
    }

    #[test]
    fn factory_glass_groups_preserve_every_native_source_and_pane_role() {
        let groups = factory_presets();
        assert_eq!(stock::glass_sources().count(), 3791);
        let mut expected = BTreeMap::new();
        for (model, title, words) in stock::glass_sources() {
            let mut positions = [Vec::new(), Vec::new(), Vec::new()];
            for word in words.iter().copied() {
                if let Some(word_info) = WORDS.get(&word) {
                    positions[word_info.ch].push(word);
                }
            }
            if let [[front], [rear], [third]] = positions.each_ref().map(Vec::as_slice)
                && indices(words).is_ok()
            {
                expected.entry([*front, *rear, *third]).or_insert_with(Vec::new).push((title, model));
            }
        }
        assert_eq!(groups.values().map(Vec::len).sum::<usize>(), expected.values().map(Vec::len).sum::<usize>());
        assert_eq!(groups.len(), expected.len());
        for (roles, mut sources) in expected {
            sources.sort_unstable();
            let actual: Vec<_> = groups[&roles].iter().map(|source| (source.title, source.model)).collect();
            assert_eq!(actual, sources);
        }
        for (&words, sources) in groups {
            assert!(!sources.is_empty());
            assert_eq!(pane_words(&words).unwrap(), words.map(Some));
        }
    }

    fn read(save: &Save) -> Overview {
        let (inv, cars) = garage(save).unwrap();
        Overview::read(save, &inv, &cars).unwrap()
    }

}

#[cfg(test)]
#[path = "tint_oracle.rs"]
pub(in crate::garage::equipment) mod tint_oracle;
