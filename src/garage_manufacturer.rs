//! Factory records can mount a complete manufacturer model instead of its component
//! channels. Inventory uses a different hash. See TINT-RESEARCH.md for the evidence.
use super::*;
use crate::studio_ui as ui_style;
use std::sync::LazyLock;
#[path = "garage_recovery.rs"]
mod recovery;
#[path="garage_respray.rs"]
mod respray;
#[path = "garage_paint_library.rs"]
mod library;
pub(in crate::garage) use library::TrimBrowser;

pub(super) fn fitted_summary(ui: &mut egui::Ui, words: &[u32]) {
    let body = library::Sample::read(words,1);
    let finish = library::Sample::read(words,2);
    let tint = library::Sample::read(words,0);
    ui.horizontal_wrapped(|ui| {
        ui.strong("Fitted paint");
        if body.is_some() {ui.weak("Approximate swatches");}
    });
    if let Some(color) = body { color.colors(ui); }
    for (name, sample, field) in [("Body",body,1), ("Finish",finish,2), ("Glass",tint,0)] {
        let text=sample.map(|s|s.label(field)).or_else(||match field {
            0 => tint::mounted_summary(words),
            _ => paint::mounted_summary(words,field==2),
        });
        if let Some(text)=text.filter(|s|!s.is_empty()) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui_style::ICE,name);
                ui.label(text);
            });
        }
    }
}

fn finish_filters(ui: &mut egui::Ui, group: &mut &'static str) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for key in ["", "Standard", "Weathered", "Pop IOR", "Unidentified"] {
            changed |= ui.selectable_value(group, key, if key.is_empty() { "All" } else { key }).changed();
        }
    });
    if *group != "Standard" {
        ui.weak("Weathered, Pop IOR and the unnamed preset are experimental. Their in-game appearance is unverified.");
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(save: &Save) -> Overview {
        let (inv, cars) = garage(save).unwrap();
        Overview::read(save, &inv, &cars).unwrap()
    }
    fn unrelated(words: &[u32], plan: Plan) -> Vec<u32> {
        let skip: BTreeSet<_> = plan
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_some())
            .flat_map(|(i, _)| group(words, i).unwrap().sites)
            .collect();
        words
            .iter()
            .enumerate()
            .filter_map(|(i, &w)| (!skip.contains(&i)).then_some(w))
            .collect()
    }
    fn choice(field: usize, name: &str) -> Pick {
        let p = shop::products()
            .iter()
            .find(|p| {
                p.slot == FIELDS[field]
                    && p.name == name
                    && (field != 1
                        || !shop::indexed_colors()
                            .iter()
                            .flatten()
                            .any(|q| p.id == q.id))
            })
            .unwrap();
        Pick::Model(p.model)
    }
    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn prior_manufacturer_factory_layouts_and_every_selection() {
        let mut direct = [0; 3];
        let mut channels = [0; 3];
        let mut records = 0;
        let mut seen = BTreeSet::new();
        for (model, title, words) in stock::legacy_appearance_sources() {
            let mut packed = false;
            for i in 0..3 {
                let matches: Vec<_> = words
                    .iter()
                    .filter_map(|&w| shop::mounted_product(w).filter(|p| p.slot == FIELDS[i]))
                    .collect();
                if matches.is_empty() {
                    if group(words, i).is_ok() {
                        channels[i] += 1;
                    }
                    continue;
                }
                let g = group(words, i).unwrap_or_else(|e| panic!("{title} {e}"));
                assert_eq!(g.sites.len(), 1);
                assert_eq!(matches.len(), 1);
                let p = g.direct.unwrap();
                let n = g.sites[0];
                assert_eq!(p.id, matches[0].id);
                assert_eq!(record_word_name(p.model), p.name);
                assert!(!words.contains(&p.id));
                packed = true;
                direct[i] += 1;
                seen.insert(p.model);
                let mut distinct = BTreeSet::new();
                for alt in shop::products().iter().filter(|alt| {
                    alt.slot == FIELDS[i]
                        && (i != 1
                            || !shop::indexed_colors()
                                .iter()
                                .flatten()
                                .any(|q| q.id == alt.id))
                }) {
                    assert!(distinct.insert(alt.name));
                    let mut plan = [None; 3];
                    plan[i] = Some(Pick::Model(alt.model));
                    if p.model == alt.model {
                        assert!(replace(words, model, plan, false).is_err());
                        continue;
                    }
                    let updated = replace(words, model, plan, false).unwrap();
                    let mut expected = words.to_vec();
                    expected[n] = alt.model;
                    assert_eq!(updated, expected);
                }
                assert_eq!(distinct.len(), [20, 250, 40][i]);
            }
            records += usize::from(packed);
        }
        println!("factory group coverage {channels:?}");
        assert_eq!(records, 15);
        assert_eq!(direct, [7, 7, 8]);
        assert_eq!(seen.len(), 15);
        assert_eq!(channels[1..], [491, 513]);
        assert_eq!(
            shop::mounted_product(0x1b1b682d).unwrap().name,
            "Dark Smoke"
        );
        assert_eq!(
            shop::mounted_product(0x2cf4cafc).unwrap().name,
            "Deep Smoke"
        );
        assert_eq!(
            shop::mounted_product(0xdf0ecbe5).unwrap().name,
            "Pearlescent"
        );
        assert_eq!(shop::mounted_product(0x201b05cc).unwrap().name, "Licorice");
    }
    #[test]
    fn manufacturer_factory_layouts_and_every_selection() {
        let mut direct = [0; 3];
        let mut channels = [0; 3];
        let mut records = 0;
        let mut seen = BTreeSet::new();
        for (model, title, words) in stock::glass_sources() {
            let mut packed = false;
            for i in 0..3 {
                let matches: Vec<_> = words
                    .iter()
                    .filter_map(|&w| shop::mounted_product(w).filter(|p| p.slot == FIELDS[i]))
                    .collect();
                if matches.is_empty() {
                    if group(words, i).is_ok() {
                        channels[i] += 1;
                    }
                    continue;
                }
                let Ok(g) = group(words, i) else {
                    let layered = words.iter().any(|&w| if i == 0 { tint::channel_name(w).is_some() } else { paint::body_site(w,i==2).is_some() });
                    assert!(matches.len() > 1 || layered, "{title}");
                    let mut proposal = [None; 3];
                    proposal[i] = Some(Pick::Model(matches[0].model));
                    assert!(replace(words, model, proposal, false).is_err());
                    continue;
                };
                assert_eq!(g.sites.len(), 1);
                assert_eq!(matches.len(), 1);
                let p = g.direct.unwrap();
                let n = g.sites[0];
                assert_eq!(p.id, matches[0].id);
                assert_eq!(record_word_name(p.model), p.name);
                assert!(!words.contains(&p.id));
                packed = true;
                direct[i] += 1;
                seen.insert(p.model);
                let mut distinct = BTreeSet::new();
                for alt in shop::products().iter().filter(|alt| {
                    alt.slot == FIELDS[i]
                        && (i != 1
                            || !shop::indexed_colors()
                                .iter()
                                .flatten()
                                .any(|q| q.id == alt.id))
                }) {
                    assert!(distinct.insert(alt.name));
                    let mut plan = [None; 3];
                    plan[i] = Some(Pick::Model(alt.model));
                    if p.model == alt.model {
                        assert!(replace(words, model, plan, false).is_err());
                        continue;
                    }
                    let updated = replace(words, model, plan, false).unwrap();
                    let mut expected = words.to_vec();
                    expected[n] = alt.model;
                    assert_eq!(updated, expected);
                }
                assert_eq!(distinct.len(), [20, 250, 40][i]);
            }
            records += usize::from(packed);
        }
        println!("factory group coverage {channels:?}");
        println!("direct counts {records} {direct:?} unique {}",seen.len()); assert_eq!(records, 111);
        assert_eq!(direct, [23, 70, 69]);
        assert_eq!(seen.len(), 66);
        assert_eq!(channels, [2844, 3538, 3671]);
        assert_eq!(
            shop::mounted_product(0x1b1b682d).unwrap().name,
            "Dark Smoke"
        );
        assert_eq!(
            shop::mounted_product(0x2cf4cafc).unwrap().name,
            "Deep Smoke"
        );
        assert_eq!(
            shop::mounted_product(0xdf0ecbe5).unwrap().name,
            "Pearlescent"
        );
        assert_eq!(shop::mounted_product(0x201b05cc).unwrap().name, "Licorice");
    }
    #[test]
    fn manufacturer_refuses_conflicts_and_unapproved_collapse() {
        let model = game_hash("italirsx");
        let words = stock::standard_parts(model).unwrap();
        for (i, p) in [0x1b1b682d, 0x201b05cc, 0xdf0ecbe5].into_iter().enumerate() {
            let mut plan = [None; 3];
            plan[i] = Some(Pick::Model(p));
            assert!(replace(words, model, plan, false).is_err());
            let out = replace(words, model, plan, true).unwrap();
            assert_eq!(unrelated(words, plan), unrelated(&out, plan));
            for bad in [
                vec![],
                vec![p, p],
                vec![words[group(words, i).unwrap().sites[0]]],
                [words, &[p]].concat(),
            ] {
                assert!(replace(&bad, model, plan, true).is_err());
            }
            for wrong in [
                0xdeadbeef,
                shop::mounted_product(p).unwrap().id,
                if i == 0 { 0x201b05cc } else { 0x1b1b682d },
            ] {
                plan[i] = Some(Pick::Model(wrong));
                assert!(replace(words, model, plan, true).is_err());
            }
            plan[i] = Some(Pick::Standard);
            let expanded = replace(&out, model, plan, true).unwrap();
            assert_eq!(unrelated(words, plan), unrelated(&expanded, plan));
            assert_eq!(
                group(&expanded, i)
                    .unwrap()
                    .sites
                    .iter()
                    .map(|&j| expanded[j])
                    .collect::<Vec<_>>(),
                standard(model, i).unwrap()
            );
        }
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn prior_recovery_factory_glass_all_mapped_panes() {
        let mut full = 0;
        let mut separate = 0;
        let mut recovered = [0; 3];
        let mut substitutions = 0;
        for (model, title, words) in stock::legacy_appearance_sources() {
            for field in 0..3 {
                if let Some(change) = recovery::layout(words, model, field) {
                    let after = change
                        .apply(words, field)
                        .unwrap_or_else(|e| panic!("{title}: {e}"));
                    assert!(after.starts_with(words));
                    assert!(recovery::layout(&after, model, field).is_none());
                    recovered[field] += 1;
                }
            }
            let count = words
                .iter()
                .filter(|&&w| tint::channel_name(w).is_some())
                .count();
            if count != 3 {
                if count != 0 {
                    assert!(group(words, 0).is_err());
                }
                continue;
            }
            let g = group(words, 0).unwrap_or_else(|e| panic!("{title}: {e}"));
            assert!(g.direct.is_none());
            if g.sites.len() == 5 {
                full += 1;
            } else {
                assert_eq!(g.sites.len(), 3);
                separate += 1;
            }
            for product in shop::products().iter().filter(|p| p.slot == shop::TINT) {
                let plan = [Some(Pick::Model(product.model)), None, None];
                let updated =
                    replace(words, model, plan, true).unwrap_or_else(|e| panic!("{title}: {e}"));
                assert_eq!(unrelated(words, plan), unrelated(&updated, plan));
                assert_eq!(group(&updated, 0).unwrap().direct.unwrap().id, product.id);
                if g.sites.len() == 3 {
                    assert!(
                        words
                            .iter()
                            .filter(|&&w| tint::channel_name(w).is_none())
                            .eq(updated.iter().filter(|&&w| w != product.model))
                    );
                }
                substitutions += 1;
            }
        }
        println!(
            "{full} five-part glass, {separate} pane-only conversions, {substitutions} checks. Additional factory layouts {recovered:?}"
        );
        assert_eq!((full, separate, substitutions), (333, 85, 8360));
    }

    #[test]
    fn recovery_factory_glass_all_mapped_panes() {
        let mut full = 0;
        let mut separate = 0;
        let mut recovered = [0; 3];
        let mut substitutions = 0;
        for (model, title, words) in stock::glass_sources() {
            for field in 0..3 {
                if let Some(change) = recovery::layout(words, model, field) {
                    let after = change
                        .apply(words, field)
                        .unwrap_or_else(|e| panic!("{title}: {e}"));
                    assert!(after.starts_with(words));
                    assert!(recovery::layout(&after, model, field).is_none());
                    recovered[field] += 1;
                }
            }
            let count = words
                .iter()
                .filter(|&&w| tint::channel_name(w).is_some())
                .count();
            if count != 3 {
                if count != 0 {
                    assert!(group(words, 0).is_err());
                }
                continue;
            }
            let g = group(words, 0).unwrap_or_else(|e| panic!("{title}: {e}"));
            assert!(g.direct.is_none());
            if g.sites.len() == 5 {
                full += 1;
            } else {
                assert_eq!(g.sites.len(), 3);
                separate += 1;
            }
            for product in shop::products().iter().filter(|p| p.slot == shop::TINT) {
                let plan = [Some(Pick::Model(product.model)), None, None];
                let updated =
                    replace(words, model, plan, true).unwrap_or_else(|e| panic!("{title}: {e}"));
                assert_eq!(unrelated(words, plan), unrelated(&updated, plan));
                assert_eq!(group(&updated, 0).unwrap().direct.unwrap().id, product.id);
                if g.sites.len() == 3 {
                    assert!(
                        words
                            .iter()
                            .filter(|&&w| tint::channel_name(w).is_none())
                            .eq(updated.iter().filter(|&&w| w != product.model))
                    );
                }
                substitutions += 1;
            }
        }
        println!(
            "{full} five-part glass, {separate} pane-only conversions, {substitutions} checks. Additional factory layouts {recovered:?}"
        );
        assert_eq!((full, separate, substitutions), (2314, 530, 56880));
    }

    #[test]
    fn recovery_requires_an_unambiguous_layout() {
        let model = game_hash("coquette4");
        let original = stock::standard_parts(model).unwrap();
        let pane = original
            .iter()
            .copied()
            .find(|&w| tint::channel_name(w).is_some())
            .unwrap();
        let base = unrelated(original, [Some(Pick::Standard), None, None]);
        let clean = recovery::layout(&base, model, 0).unwrap();
        assert!(clean.apply(&base, 0).unwrap().starts_with(&base));
        for extra in [
            vec![pane],
            vec![pane, pane],
            vec![0x951d9c0c, 0x2fa4bf9e],
            vec![0x68db4388],
            vec![0x1b1b682d],
            vec![0x951d9c0c, 0x951d9c0c],
        ] {
            let mut malformed = base.clone();
            malformed.extend(extra);
            assert!(recovery::layout(&malformed, model, 0).is_none());
        }
        assert!(recovery::layout(&base, game_hash("unknown_vehicle"), 0).is_none());
        let mut two = [None; 3];
        two[0] = Some(Pick::Rebuild);
        two[2] = Some(choice(2, "Gloss"));
        assert!(replace(&base, model, two, true).is_err());
        assert!(recovery::layout(&[], model, 0).is_none());
    }

}

const FIELDS: [&str; 3] = [shop::TINT, shop::BODY, shop::FINISH];
const NAMES: [&str; 3] = ["Window tint", "Body color", "Finish"];
static EXAMPLES: LazyLock<HashMap<u32, Vec<&'static str>>> = LazyLock::new(|| {
    let mut map = HashMap::<_, Vec<_>>::new();
    for (_, title, words) in stock::glass_sources() {
        for &id in words {
            if shop::mounted_product(id).is_some() {
                map.entry(id).or_default().push(title);
            }
        }
    }
    map
});

struct Group {
    sites: Vec<usize>,
    direct: Option<&'static shop::Product>,
}

// Some factory records have just the first channel. Require every role
// exactly once and reject a second channel or an overlapping preset.
fn first_channel<const N: usize>(words: &[u32], finish: bool) -> Option<[usize; N]> {
    let mut sites = [usize::MAX; N];
    for (i, &word) in words.iter().enumerate() {
        if shop::mounted_product(word).is_some_and(|p| p.slot == FIELDS[1 + usize::from(finish)]) {
            return None;
        }
        if let Some(role) = paint::body_site(word, finish) {
            let at = sites.get_mut(role)?;
            if *at != usize::MAX { return None; }
            *at = i;
        }
    }
    (!sites.contains(&usize::MAX)).then_some(sites)
}

// A respray writes in place or folds all the roles into the first site.
// Expanding a compact preset again leaves the roles together at that site.
// Match both legal layouts, including interleaved factory components. A
// simple filter on paint IDs would also accept moved or duplicated groups.
pub(super) fn same_except_respray(factory: &[u32], actual: &[u32]) -> bool {
    if factory == actual {return true;}
    let mut edits = Vec::new();
    for field in [1, 2] {
        let (Ok(from), Ok(to)) = (group(factory,field), group(actual,field)) else {
            if field == 1 && let Some(before) = first_channel::<2>(factory, false)
                && let Some(after) = first_channel::<2>(actual, false) {
                for (i, j) in before.into_iter().zip(after) {
                    edits.push((vec![i], vec![j], vec![actual[j]]));
                }
                continue;
            }
            return false;
        };
        if from.sites == to.sites && from.sites.iter().all(|&i| factory[i] == actual[i]) {
            continue;
        }
        let Some(sample) = library::Sample::read(actual,field) else {return false;};
        let Ok(ordered) = sample.for_target(factory,&from,field) else {return false;};
        edits.push((from.sites, to.sites, ordered));
    }
    // Try each group independently in the original or re-expanded order.
    (0..(1 << edits.len())).any(|mask:usize| {
        let mut changes = BTreeMap::new();
        for (n,(from,to,values)) in edits.iter().enumerate() {
            if mask & (1 << n) == 0 {
                if from.len()!=values.len() {return false;}
                for (&i,&v) in from.iter().zip(values) {
                    if changes.insert(i,vec![v]).is_some(){return false;}
                }
            } else {
                if !to.windows(2).all(|p|p[1]==p[0]+1){return false;}
                for (i,&at) in from.iter().enumerate() {
                    let value = if i==0 {to.iter().map(|&k|actual[k]).collect()} else {Vec::new()};
                    if changes.insert(at,value).is_some(){return false;}
                }
            }
        }
        factory.iter().enumerate().flat_map(|(i,w)|changes.get(&i)
            .map_or(std::slice::from_ref(w),Vec::as_slice)).eq(actual)
    })
}
fn group(words: &[u32], field: usize) -> Result<Group, String> {
    let slot = FIELDS[field];
    let mut compact = words.iter().enumerate().filter_map(|(at, &word)| {
        shop::mounted_product(word)
            .filter(|p| p.slot == slot)
            .map(|p| (at, p))
    });
    let mut sites = if slot == shop::TINT {
        tint::group_sites(words)?
    } else {
        let finish = slot == shop::FINISH;
        let mut found = vec![None; if finish { 3 } else { 6 }];
        for (at, &word) in words.iter().enumerate() {
            if let Some(index) = paint::body_site(word, finish)
                && found[index].replace(at).is_some()
            {
                return Err("Duplicate paint channels.".into());
            }
        }
        if found.iter().any(Option::is_some) && found.iter().any(Option::is_none) {
            return Err(
                "Incomplete paint group. Check Packed paint for a missing factory channel.".into(),
            );
        }
        found.into_iter().flatten().collect()
    };
    if let Some((at, p)) = compact.next() {
        if !sites.is_empty() || compact.next().is_some() {
            return Err("Overlapping appearance presets.".into());
        }
        return Ok(Group {
            sites: vec![at],
            direct: Some(p),
        });
    }
    if sites.is_empty() {
        return Err("No matching preset or complete channel group on this vehicle.".into());
    }
    sites.sort_unstable();
    Ok(Group {
        sites,
        direct: None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Model(u32),
    Paint(library::Sample),
    Linked(u32),
    Standard,
    Rebuild,
}
type Plan = [Option<Pick>; 3];

fn standard(model: u32, field: usize) -> Option<Vec<u32>> {
    let parts = stock::standard_parts(model)?;
    let found = group(parts, field).ok()?;
    found
        .direct
        .is_none()
        .then(|| found.sites.iter().map(|&i| parts[i]).collect())
}

fn model_channels(words: &[u32], model: u32, field: usize) -> Option<Vec<u32>> {
    let mut channels = standard(model, field)?;
    if field == 0 && tint::has_singleton(words) {
        channels.retain(|w| tint::channel_name(*w).is_some());
        if channels.len() != 3 {
            return None;
        }
    }
    Some(channels)
}

// Only the glass editor can request this conversion. Share the same checks
// for complete panes, direct models, auxiliary pairs and retained singletons.
pub(super) fn compact_film(words:&[u32], model:u32, id:u32)->Result<Vec<u32>,String>{
    let source=group(words,0)?;
    if source.direct.is_some_and(|p|p.model==id){return Ok(words.to_vec());}
    replace(words,model,[Some(Pick::Model(id)),None,None],true)
}

pub(super) fn factory_film(words:&[u32],model:u32)->Result<Vec<u32>,String>{
    let source=group(words,0)?;
    let layers=model_channels(words,model,0).ok_or("No standard glass layers for this model.")?;
    if source.direct.is_some(){return replace(words,model,[Some(Pick::Standard),None,None],true);}
    // On existing layers keep the exact ordering and all neighboring parts.
    let mut out=words.to_vec();
    tint::copy_factory_layers(&mut out,&layers)?;
    if group(&out,0)?.sites!=source.sites{return Err("Glass layout changed.".into());}
    Ok(out)
}

fn replace(
    words: &[u32],
    model: u32,
    plan: Plan,
    allow_conversion: bool,
) -> Result<Vec<u32>, String> {
    if let [Some(Pick::Linked(id)),None,None]=plan && allow_conversion {
        return tint::linked_preview(words,id);
    }
    if let Some(field) = plan.iter().position(|pick| *pick == Some(Pick::Rebuild)) {
        if !allow_conversion || plan.iter().flatten().count() != 1 {
            return Err("Review one experimental layout change at a time.".into());
        }
        return recovery::layout(words, model, field)
            .ok_or("The vehicle no longer matches this layout.")?
            .apply(words, field);
    }
    let mut replacements = BTreeMap::new();
    let mut remove = BTreeSet::new();
    for (field, choice) in plan.into_iter().enumerate() {
        let Some(choice) = choice else { continue };
        let from = group(words, field)?;
        if let Pick::Paint(sample) = choice {
            if !allow_conversion {
                return Err("Review the paint changes first.".into());
            }
            let values = sample.for_target(words, &from, field)?;
            if values.len() == from.sites.len() {
                // Repaint at the original positions, even with interleaved trim.
                for (&at, value) in from.sites.iter().zip(values) {
                    if !remove.insert(at) {
                        return Err("Overlapping paint positions.".into());
                    }
                    replacements.insert(at, vec![value]);
                }
                continue;
            }
        }
        let insert = match choice {
            Pick::Paint(sample) => sample.for_target(words, &from, field)?,
            Pick::Model(id) => {
                if shop::mounted_product(id).is_none_or(|p| p.slot != FIELDS[field]) {
                    return Err("That preset does not belong to this setting.".into());
                }
                if from.direct.is_none() && !allow_conversion {
                    return Err("Review the channel conversion before applying.".into());
                }
                vec![id]
            }
            Pick::Standard if from.direct.is_some() && allow_conversion => {
                model_channels(words, model, field).ok_or("No standard channels for this model.")?
            }
            _ => return Err("No confirmed preset to expand.".into()),
        };
        replacements.insert(from.sites[0], insert);
        for at in from.sites {
            if !remove.insert(at) {
                return Err("Overlapping preset positions.".into());
            }
        }
    }
    let mut out = Vec::with_capacity(words.len());
    for (i, &w) in words.iter().enumerate() {
        if let Some(new) = replacements.get(&i) {
            out.extend_from_slice(new);
        }
        if !remove.contains(&i) {
            out.push(w);
        }
    }
    if out == words {
        return Err("Already fitted.".into());
    }
    for (field, choice) in plan.into_iter().enumerate() {
        if let Some(choice) = choice {
            let got = group(&out, field)?;
            let expected = match choice {
                Pick::Model(id) => vec![id],
                Pick::Paint(sample) => sample.for_target(words, &group(words, field)?, field)?,
                Pick::Standard => model_channels(words, model, field).ok_or(LAYOUT)?,
                Pick::Rebuild|Pick::Linked(_) => return Err(LAYOUT.into()),
            };
            if !got.sites.iter().map(|&i| out[i]).eq(expected) {
                return Err("Appearance verification failed.".into());
            }
        }
    }
    Ok(out)
}

pub(super) fn missing_glass(view: &Vehicle) -> Option<(Vec<u32>, &'static str)> {
    if !view.appearance_editable() || !recovery::unlinked(view, 0) { return None; }
    let layout = recovery::layout(&view.words, view.model?, 0)?;
    Some((layout.apply(&view.words, 0).ok()?, layout.evidence))
}

// Only for a reviewed shop film that replaces the complete missing group.
// A free-form mixer still needs an explicit choice between different donors.
pub(super) fn film_base(words: &[u32], model: u32) -> Option<(Vec<u32>, &'static str)> {
    if words.is_empty() || tint::pane_words(words).ok()? != [None;3]
        || words.iter().any(|&w|shop::mounted_product(w).is_some_and(|p|p.slot==shop::TINT)) {
        return None;
    }
    if let Some(layout)=recovery::layout(words,model,0) {
        return Some((layout.apply(words,0).ok()?,layout.evidence));
    }
    let parts=tint::film_starter(words,model)?;
    Some((parts,"Uses this model’s recorded pane layout for the film. Unknown parts stay in place and may override the result."))
}

fn apply(save: &mut Save, view: &Vehicle, plan: Plan, convert: bool) -> Result<(), String> {
    let (inv, cars) = garage(save)?;
    let overview = Overview::read(save, &inv, &cars)?;
    let car = overview
        .car(view.guid)
        .filter(|car| {
            car.raw == view.raw
                && car.model == view.model
                && car.key == view.key
                && car.serial == view.serial
                && car.items == view.items
                && car.storage() == view.storage()
                && car.fields == view.fields
                && car.appearance == view.appearance
        })
        .ok_or("The vehicle changed. Reopen the garage.")?;
    let before = car.appearance_record(&cars).ok_or(LAYOUT)?;
    let model = car.model.ok_or(LAYOUT)?;
    if let [Some(Pick::Linked(id)),None,None]=plan && convert{
        return tint::apply_linked(save,car,id);
    }
    if let Some(field) = plan.iter().position(|pick| *pick == Some(Pick::Rebuild))
        && !recovery::unlinked(car, field)
    {
        return Err("A purchase conflicts with this experimental layout.".into());
    }
    let next = replace(&car.words, model, plan, convert)?;
    let mut record = before.clone();
    record.set_words(&next)?;
    if record.raw[4..30] != before.raw[4..30]
        || record.raw[34..38] != before.raw[34..38]
        || record.raw[42 + 4 * record.word_count..] != before.raw[42 + 4 * before.word_count..]
    {
        return Err("A non-appearance field changed.".into());
    }
    let mut staged = save.clone();
    record.write(&mut staged)?;
    verify_record_only(save, &staged, before, &record)?;
    // No matching inventory entry was required by any of the factory examples.
    // Update only a known existing purchase. Never create or remove inventory.
    let mut expected = car.appearance.clone();
    for (field, pick) in plan.into_iter().enumerate() {
        let Some(pick) = pick else { continue };
        // A paint sample describes mounted components only. Never infer a purchase.
        if matches!(pick, Pick::Paint(_)) { continue; }
        let slot = FIELDS[field];
        let entries = expected.get_mut(slot).ok_or(LAYOUT)?;
        if entries.is_empty() {
            continue;
        }
        let [old] = entries.as_mut_slice() else {
            return Err("Multiple shop purchases on this mount.".into());
        };
        if shop::find(slot, *old).is_none() {
            return Err("Unknown shop purchase on this mount.".into());
        }
        let Pick::Model(id) = pick else {
            return Err("Standard channels would conflict with a saved purchase.".into());
        };
        let new = shop::mounted_product(id).ok_or(LAYOUT)?.id;
        if new != *old {
            let (current, parked) = garage(&staged)?;
            let data = Overview::read(&staged, &current, &parked)?;
            appearance_capture::edit_selection(
                &mut staged,
                data.car(car.guid).ok_or(LAYOUT)?,
                slot,
                Some(new),
            )?;
            *old = new;
        }
    }
    let (inv, parked) = garage(&staged)?;
    let data = Overview::read(&staged, &inv, &parked)?;
    let result = data.car(car.guid).ok_or(LAYOUT)?;
    if result
        .appearance_record(&parked)
        .is_none_or(|v| v.raw != record.raw)
        || result.appearance != expected
        || result.words != next
        || result.model != car.model
        || result.serial != car.serial
        || result.key != car.key
        || result.storage() != car.storage()
    {
        return Err("The mounted presets did not pass read-back.".into());
    }
    *save = staged;
    Ok(())
}

#[derive(Default)]
pub(in crate::garage) struct Panel {
    body_shop: respray::Panel,
    trim_presets: colorways::Panel,
    library: library::Browser,
    field: usize,
    query: String,
    family: &'static str,
    page: usize,
    plan: Plan,
    convert: bool,
}
impl Panel {
    pub(in crate::garage) fn after_revision(&mut self) -> Self {
        Self { body_shop: self.body_shop.after_revision(), ..Self::default() }
    }

    pub(in crate::garage) fn preview(
        &self,
        paint: &paint::Panel,
        record: &Record,
    ) -> (u8,[Option<&'static str>; 3]) {
        let original = record.words();
        let words = if self.body_shop.pending() {
            self.body_shop.preview(&original)
        } else if self.has_pending() {
            word(&record.raw, 20).and_then(|model| replace(&original, model, self.plan, true).ok())
        } else {
            None
        };
        let w = words.as_deref().unwrap_or(&original);
        let (channel,mut values) = paint.preview(w);
        if channel!=1 && !self.has_pending() { return (channel,values); }
        if channel!=1 {values=paint::Panel::default().preview(w).1;}
        if let Ok(Group {
            direct: Some(p), ..
        }) = group(w, 1)
        {
            values[0] = Some(p.stem.unwrap_or(p.name));
            values[1] = None;
        }
        if let Ok(Group {
            direct: Some(p), ..
        }) = group(w, 2)
        {
            values[2] = p.stem;
        }
        (1,values)
    }
    pub(in crate::garage) fn reviewing_tint(&self) -> bool {
        self.body_shop.reviewing_tint()
    }

    pub(in crate::garage) fn has_pending(&self) -> bool {
        self.plan.iter().any(Option::is_some) || self.trim_presets.pending() || self.body_shop.pending()
    }
    pub(in crate::garage) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
        overview: &Overview,
        guid: u64,
        enabled: bool,
        source: Option<(&crate::package::Package,usize)>,
        task: Option<crate::garage::PaintTask>,
    ) -> Option<Result<(), String>> {
        let car = overview.car(guid).filter(|v| v.appearance_editable())?;
        let model = car.model?;
        if !enabled && !self.has_pending() {
            return None;
        }
        if !self.plan.iter().any(Option::is_some) {
            if !self.trim_presets.pending() && task != Some(crate::garage::PaintTask::Presets) {
                let result=self.body_shop.show(ui,save,car,overview,source,task);
                if task.is_some() || result.is_some() || self.body_shop.pending(){return result;}
            }
            let result=self.trim_presets.show(ui,save,car);
            if result.is_some() || self.trim_presets.pending() { return result; }
        }
        let offer = [0, 1, 2].map(|i| {
            recovery::unlinked(car, i)
                .then(|| recovery::layout(&car.words, model, i))
                .flatten()
        });
        let available = offer.iter().position(Option::is_some);
        let title = available.map_or_else(
            || "Manufacturer presets   /   Tint, body & finish".to_owned(),
            |n| {
                format!(
                    "Manufacturer presets   /   Test layout for {}",
                    NAMES[n].to_lowercase()
                )
            },
        );
        let mut header = egui::CollapsingHeader::new(title).id_salt(("direct-appearance", guid));
        #[cfg(feature = "ui-capture")]
        if let Ok(name) = std::env::var("VICE_STUDIO_PREVIEW_PAGE")
            && let Some(i) = [
                "Manufacturer",
                "Respray colors",
                "Respray finish",
                "Glass recovery",
            ]
            .iter()
            .position(|s| *s == name)
        {
            self.field = i % 3;
            header = header.default_open(true);
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        if self.has_pending() || task.is_some() {
            header = header.open(Some(true));
        }
        let mut commit = false;
        #[cfg(feature="ui-capture")]
        if let Ok(name) = std::env::var("VICE_STUDIO_PREVIEW_PAGE")
            && matches!(name.as_str(),"Paint library"|"Garage donors"|"Glass library"|"Glass donors") {
            self.field = if name.starts_with("Glass"){4}else{3};
            self.library.origin = if name.ends_with("donors"){library::Origin::Current}else{library::Origin::Factory};
            header = header.default_open(true);
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        header.show(ui, |ui|{
            ui_style::accent_card(ui,ui_style::ICE,|ui|{
                ui.horizontal_wrapped(|ui|{
                    let title=match self.field{3=>"Sample a paint job",4=>"Sample window tint",_=>"Manufacturer presets"};
                    ui.label(egui::RichText::new(title).font(ui_style::display(21.)));
                    ui.colored_label(ui_style::PINK,"Experimental");
                });
                if self.field==4{ui.weak("Front, rear, then an extra shade with no confirmed window. Shades are approximate.");}
                else if self.field!=3{ui.label("One preset replaces the selected channels. Swatches are approximate. Test a spare save.");}
                else{ui.weak("Swatches show the base with a highlight strip below. Colors are approximate.");}
                ui.horizontal_wrapped(|ui|{
                    for (i,name) in NAMES.iter().enumerate(){
                        let label=if self.plan[i].is_some(){format!("{name}  •")}else if offer[i].is_some(){format!("{name}  ·  Test")}else{name.to_string()};
                        if ui.selectable_value(&mut self.field,i,label).changed(){
                            self.query.clear();self.page=0;self.family="";
                        }
                    }
                    ui.selectable_value(&mut self.field,3,"Paint library");
                    ui.selectable_value(&mut self.field,4,"Glass library");
                });
                let i=self.field;
                if i>=3 {
                    if self.plan.contains(&Some(Pick::Rebuild)){
                        ui.weak("Apply or clear the layout change before sampling.");
                    } else if let Some(picks)=self.library.show(ui,car,overview,self.plan,i==4){
                        self.plan=picks;
                        self.convert=false;
                    }
                } else {match group(&car.words,i){
                    Err(e)=>{
                        if let Some(change)=&offer[i]{
                            ui.colored_label(ui_style::AMBER,format!("Test layout  /  {}",change.summary()));
                            ui.label(change.evidence);
                            let available=!self.has_pending() || self.plan[i]==Some(Pick::Rebuild);
                            if ui.add_enabled(available,egui::Button::new(change.title).selected(self.plan[i]==Some(Pick::Rebuild))).clicked(){
                                self.select(Pick::Rebuild);
                            }
                            if !available{ui.weak("Finish the other preset first.");}
                        }else{ui.weak(e);}
                    }
                    Ok(group)=>{
                        let current=mounted(&car.words,i,&group);
                        ui.colored_label(ui_style::ICE,format!("Mounted  /  {current}"));
                        if matches!(self.plan[0],Some(Pick::Linked(_))) {
                            ui.weak("Apply or clear the linked tint before choosing another preset.");
                        }else if self.plan.contains(&Some(Pick::Rebuild)){
                            ui.weak("Apply or clear the layout change before editing another group.");
                        }else{
                        if group.direct.is_some() && car.appearance.get(FIELDS[i]).is_some_and(Vec::is_empty)
                            && model_channels(&car.words,model,i).is_some() && ui.selectable_label(self.plan[i]==Some(Pick::Standard),"Use this model’s standard channels").clicked(){
                            self.select(Pick::Standard);
                        }
                        self.browser(ui,group.direct,library::Sample::read(&car.words,1).and_then(|s|s.rgb()));
                        }
                    }
                }}
                if !self.has_pending(){return;}
                ui.separator();
                ui.strong("Review changes");
                let mut conversion=false;
                for (j,pick) in self.plan.into_iter().enumerate(){
                    let Some(pick)=pick else{continue};
                    if pick==Pick::Rebuild{
                        conversion=true;
                        if let Some(change)=&offer[j]{
                            ui.colored_label(ui_style::ICE,format!("{}  →  {}",NAMES[j],change.summary()));
                            if i!=j {ui.label(change.evidence);}
                        }
                        continue;
                    }
                    let Ok(g)=group(&car.words,j) else{continue};
                    let current=mounted(&car.words,j,&g);
                    if let Pick::Linked(id)=pick{
                        conversion=true;
                        if let Ok(new)=tint::linked_preview(&car.words,id){
                            ui.colored_label(ui_style::ICE,format!("{current}  →  {}",tint::mounted_summary(&new).unwrap_or_default()));
                        }
                        let previous=car.appearance[shop::TINT].first().and_then(|&item|shop::find(shop::TINT,item)).map_or("No purchase",|p|p.name);
                        let next=shop::find(shop::TINT,id).unwrap().name;
                        ui.colored_label(ui_style::AMBER,format!("Shop selection  /  {previous}  →  {next}"));
                        if ui.small_button("Clear linked tint").clicked(){self.plan[0]=None;self.convert=false;}
                        continue;
                    }
                    if let Pick::Paint(sample)=pick {
                        conversion=true;
                        ui.colored_label(ui_style::ICE,NAMES[j]);
                        ui.label(format!("{current}  →  {}",sample.label(j)));
                        if j==0{
                            if sample.is_direct() && g.sites.len()==5 {
                                ui.colored_label(ui_style::AMBER,"This single preset replaces three panes and both paired settings.");
                            }else if g.direct.is_some() && !sample.is_direct(){
                                ui.colored_label(ui_style::AMBER,"This replaces the preset with three separate pane values.");
                            }else if !sample.is_direct(){
                                ui.weak("Only the chosen panes change. Separate glass settings remain on this car.");
                            }
                        }
                        if ui.small_button(format!("Clear {}",NAMES[j])).clicked(){self.plan[j]=None; self.convert=false;}
                        continue;
                    }
                    let next=match pick{
                        Pick::Standard=>"Standard channels",
                        Pick::Rebuild|Pick::Paint(_)|Pick::Linked(_)=>continue,
                        Pick::Model(id)=>shop::mounted_product(id).unwrap().name,
                    };
                    conversion|=g.direct.is_none()||pick==Pick::Standard;
                    let sync=if car.appearance.get(FIELDS[j]).is_some_and(|v| !v.is_empty()) {"  ·  match shop entry"}else{""};
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(ui_style::ICE,NAMES[j]);
                        ui.label(format!("{current}  →  {next}{sync}"));
                        if ui.small_button(format!("Clear {}",NAMES[j])).clicked(){self.plan[j]=None; self.convert=false;}
                    });
                }
                if conversion{
                    let notice=if matches!(self.plan[0],Some(Pick::Linked(_))){"Update all three panes, the paired settings and the shop selection"}else if self.plan.contains(&Some(Pick::Rebuild)){"I’m using a spare copy to test this unverified layout"}else{"Replace the listed groups, including any custom shades or highlights"};
                    ui.checkbox(&mut self.convert,notice);
                }
                ui.horizontal_wrapped(|ui|{
                    let action=if self.plan.contains(&Some(Pick::Rebuild)){"Add channels to draft"}else{"Apply presets to draft"};
                    commit=ui.add_enabled(self.has_pending() && (!conversion||self.convert),ui_style::primary(action)).clicked();
                    if ui.button("Discard presets").clicked(){self.plan=Default::default();self.convert=false;}
                });
            });
        });
        if !commit {
            return None;
        }
        let result = apply(save, car, self.plan, self.convert);
        if result.is_ok() {
            *self = Self::default();
        }
        Some(result)
    }

    fn select(&mut self, pick: Pick) {
        let p = &mut self.plan[self.field];
        *p = if *p == Some(pick) { None } else { Some(pick) };
        self.convert = false;
    }

    fn browser(&mut self, ui: &mut egui::Ui, current: Option<&shop::Product>, body: Option<[u8; 3]>) {
        let slot = FIELDS[self.field];
        if slot == shop::FINISH && finish_filters(ui, &mut self.family) {
            self.page = 0;
        }
        let all = shop::products().iter().filter(|p| p.slot == slot);
        let mut rows = Vec::new();
        let mut names = BTreeSet::new();
        for p in all {
            if slot == shop::BODY
                && shop::indexed_colors()
                    .iter()
                    .flatten()
                    .any(|q| p.id == q.id)
            {
                continue;
            }
            names.insert(p.name);
            rows.push(p);
        }
        ui.horizontal_wrapped(|ui| {
            if ui_style::search_field(ui, &mut self.query, "Find a preset or model ID", 270.).changed() {
                self.page = 0;
            }
            ui.weak(format!("{} options", names.len()));
            if !self.query.is_empty() && ui.small_button("Clear search").clicked() {
                self.query.clear();
                self.page = 0;
            }
        });
        if slot == shop::BODY {
            ui.horizontal_wrapped(|ui| {
                for f in std::iter::once("").chain(shop::FAMILIES) {
                    if ui
                        .selectable_value(&mut self.family, f, if f.is_empty() { "All" } else { f })
                        .changed()
                    {
                        self.page = 0;
                    }
                }
            });
        }
        let q = self.query.trim().to_lowercase();
        rows.retain(|p| {
            (self.family.is_empty() || if slot == shop::FINISH {p.finish_group() == self.family} else {p.family == self.family})
                && (q.is_empty()
                    || format!("{} {} {:08x} {:08x}", p.name, p.stem.unwrap_or(""), p.model, p.id)
                        .to_lowercase()
                        .contains(&q))
        });
        const PER: usize = 12;
        let pages = rows.len().div_ceil(PER).max(1);
        ui.horizontal_wrapped(|ui| ui_style::pager(ui, &mut self.page, pages));
        if rows.is_empty() {
            ui.weak("No matching presets.");
            return;
        }
        use ui_style::paint_sample::{Sample, coat, finish};
        ui_style::tile_rows(ui, rows.chunks(PER).nth(self.page).unwrap(), 205., 4, |ui, p, width| {
            let pick = Pick::Model(p.model);
            let examples = EXAMPLES.get(&p.model);
            let selected = self.plan[self.field] == Some(pick);
            let mounted = current.is_some_and(|x| x.model == p.model);
            let sample = match self.field {
                0 => { let [front, rear] = tint::film_sample(p.id); Sample::Glass(front, rear) }
                1 => { let [r, g, b] = p.rgb; Sample::Paint(egui::Color32::from_rgb(r, g, b), finish("Gloss")) }
                _ => Sample::Paint(coat(body), finish(p.name)),
            };
            let detail = if examples.is_some() { "Factory example" } else { "Catalogue only" };
            let response = ui.add_enabled_ui(!mounted, |ui| {
                ui_style::paint_tile(ui, width, p.name, detail, if mounted { "Fitted" } else { "" }, sample, selected)
            }).inner.on_hover_ui(|ui| {
                ui.strong(p.name);
                ui.monospace(format!("Model {:08X}   Item {:08X}", p.model, p.id));
                if let Some(v) = examples {
                    ui.label(v.join("\n"));
                } else {
                    ui.label("No factory example in the local collection.");
                }
            });
            if response.clicked() {
                self.select(pick);
            }
        });
    }
}

fn mounted(words: &[u32], field: usize, g: &Group) -> String {
    if let Some(p) = g.direct {
        return p.name.to_owned();
    }
    let summary = if field == 0 {
        tint::mounted_summary(words)
    } else {
        paint::mounted_summary(words, field == 2)
    };
    summary.unwrap_or_else(|| format!("{} individual components", g.sites.len()))
}
