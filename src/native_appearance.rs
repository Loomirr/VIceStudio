//! Independent appearance references from native configurations and typed fitted links.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

struct Reference {
    model: u32,
    configuration: u32,
    name: String,
    parts: &'static [u32],
    kit: bool,
    children: Vec<(u32, u32)>,
}

#[derive(Default)]
struct Sources {
    references: Vec<Reference>,
    factory: BTreeMap<u32, (u32, u32)>,
    fitted: BTreeMap<u32, BTreeSet<(u32, u32)>>,
}

fn sources() -> &'static Sources {
    static DATA: OnceLock<Sources> = OnceLock::new();
    DATA.get_or_init(|| {
        let Ok((menu, backing)) = draft_bridge::backing() else { return Sources::default() };
        let suffixes: BTreeMap<_, _> = backing.child_mounts.iter().map(|(item, suffix)| (*item, suffix.as_str())).collect();
        let mut items_by_part = BTreeMap::<u32, BTreeSet<(u32, &str)>>::new();
        for (item, links) in &menu.item_bindings {
            let Some(&suffix) = suffixes.get(item) else { continue };
            if suffix.starts_with('@') || suffix.is_empty() { continue; }
            for &ordinal in links {
                let (part, slot) = menu.typed_parts[ordinal as usize];
                if menu.slots[slot as usize] == game_hash(suffix) {
                    items_by_part.entry(part).or_default().insert((*item, suffix));
                }
            }
        }
        let mut data = Sources::default();
        for model in &menu.models {
            let metadata = &backing.models[&model.model];
            let display = metadata.title.as_deref().unwrap_or(&metadata.name);
            let spec = game_hash(&format!("{}_base_spec", metadata.name));
            if let Ok(config) = assembly::draft_base_configuration(model.model, spec) {
                data.factory.insert(model.model, (spec, config));
            }
            for &(spec, key) in &model.configurations {
                let row = &backing.configurations[&(model.model, spec, key)];
                let children: Vec<_> = row.ordered_words.iter().flat_map(|word| items_by_part.get(word).into_iter().flatten())
                    .map(|&(item, suffix)| (item, game_hash(&format!("slotid_vmod_{}_base_{suffix}", metadata.name))))
                    .collect::<BTreeSet<_>>().into_iter().collect();
                let name = if let Some(title) = &row.kit_title {
                    title.clone()
                } else if data.factory.get(&model.model) == Some(&(spec, key)) {
                    display.to_owned()
                } else {
                    format!("{display} · Configuration {key:08X}")
                };
                data.fitted.entry(model.model).or_default().extend(children.iter().copied());
                data.references.push(Reference { model: model.model, configuration: key, name, parts: &row.ordered_words,
                                                 kit: row.kit_title.is_some(), children });
            }
        }
        data.references.sort_by(|left, right| (left.model, left.name.as_str()).cmp(&(right.model, right.name.as_str())));
        data.references.dedup_by(|right, left| right.model == left.model && right.name == left.name && right.parts == left.parts);
        let mut start = 0;
        while start < data.references.len() {
            let first = &data.references[start];
            let length = data.references[start..].iter()
                .take_while(|row| (row.model, &row.name) == (first.model, &first.name)).count();
            if length > 1 {
                for row in &mut data.references[start..start + length] {
                    row.name.push_str(&format!(" · {:08X}", row.configuration));
                }
            }
            start += length;
        }
        data
    })
}

pub(super) fn configurations() -> impl Iterator<Item = (u32, &'static str, &'static [u32])> {
    sources().references.iter().map(|row| (row.model, row.name.as_str(), row.parts))
}

pub(super) fn liveries() -> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>)> {
    let backing = draft_bridge::backing().ok().map(|(_, backing)| backing);
    sources().references.iter().map(move |row| {
        let mounted = backing.and_then(|backing| {
            let name = &backing.models.get(&row.model)?.name;
            let slot = game_hash(&format!("slotid_vmod_{name}_base_livery"));
            let mut items = row.children.iter().filter(|&&(_, mount)| mount == slot);
            let first = items.next()?.0;
            items.next().is_none().then_some(first)
        });
        (row.model, row.name.as_str(), row.parts, mounted)
    })
}

pub(super) fn standard(model: u32) -> Option<&'static [u32]> {
    let &(spec, config) = sources().factory.get(&model)?;
    let (_, native) = draft_bridge::backing().ok()?;
    Some(&native.configurations.get(&(model, spec, config))?.ordered_words)
}

pub(super) fn has_mount(model: u32, item: u32, mount: u32) -> bool {
    sources().fitted.get(&model).is_some_and(|items| items.contains(&(item, mount)))
}

pub(super) fn has_word(model: u32, word: u32) -> bool {
    draft_bridge::backing().ok().and_then(|(_, native)| native.models.get(&model))
        .is_some_and(|entry| entry.installed_words.contains(&word))
}

pub(super) fn mounted_items(model: u32, slot: u32) -> impl Iterator<Item = (u32, &'static str)> {
    sources().references.iter().filter(move |row| row.model == model).flat_map(move |row| {
        row.children.iter().filter_map(move |&(item, mount)| (mount == slot).then_some((item, row.name.as_str())))
    })
}

pub(super) fn special_reference(model: u32, parts: &[u32]) -> Option<(&'static str, &'static [u32])> {
    let mut candidates = sources().references.iter().filter(|row| row.model == model && row.kit && row.parts == parts);
    let candidate = candidates.next()?;
    if candidates.next().is_some() { return None; }
    Some((candidate.name.as_str(), standard(model)?))
}

pub(super) fn named_liveries() -> impl Iterator<Item = (u32, &'static str, &'static [u32], Option<u32>)> {
    let named: BTreeSet<_> = sources().references.iter().filter(|row| row.kit)
        .map(|row| (row.model, row.name.as_str())).collect();
    liveries().filter(move |(model, name, _, item)| item.is_some() && named.contains(&(*model, *name)))
}
