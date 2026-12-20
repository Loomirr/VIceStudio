//! Standalone native spare menu. The caller obtains the stock scope and ownership
//! from the current save and revalidates them before the normal spare writer.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const PAGE_SIZE: usize = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StockScope {
    pub model: u32,
    pub kit: u32,
    pub root_slot: u32,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SectionKey {
    Direct(u32),
    Special(u32),
    Palette(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaletteAccess {
    Hidden,
    Experimental,
}

impl PaletteAccess {
    fn permits(self, key: SectionKey) -> bool {
        self == Self::Experimental || !matches!(key, SectionKey::Palette(_))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Choice {
    pub item: u32,
    pub slot: u32,
    pub title: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection<'a> {
    pub section: SectionKey,
    pub choice: &'a Choice,
}

#[derive(Debug)]
pub struct Section<'a> {
    pub key: SectionKey,
    pub title: &'a str,
    pub available: usize,
}

#[derive(Debug)]
pub struct Page<'a> {
    pub title: &'a str,
    pub total: usize,
    pub more: bool,
    pub choices: Vec<&'a Choice>,
}

#[derive(Debug)]
pub struct MountOption {
    pub slot: u32,
    pub title: String,
}

#[derive(Debug)]
pub struct Experimental {
    pub title: String,
    pub role: String,
    pub mounts: Vec<MountOption>,
}

struct Bucket {
    title: String,
    choices: Vec<Choice>,
}

struct Model {
    scope: StockScope,
    title: String,
    groups: BTreeMap<SectionKey, Bucket>,
}

struct Palette {
    scopes: BTreeSet<(u32, u32)>,
    bucket: Bucket,
}

pub struct Menu {
    models: BTreeMap<u32, Model>,
    experimental: BTreeMap<(u32, u32), Experimental>,
    palettes: BTreeMap<u32, Palette>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    version: u8,
    labels: Vec<String>,
    models: Vec<ModelSource>,
    experimental: Vec<ExperimentalSource>,
}

#[derive(Deserialize)]
struct ModelSource(u32, u32, u32, usize, Vec<GroupSource>);

#[derive(Deserialize)]
struct GroupSource(bool, u32, usize, Vec<(u32, u32, usize)>);

#[derive(Deserialize)]
struct ExperimentalSource(u32, u32, u32, usize, usize, Vec<(u32, usize)>);

#[derive(Deserialize)]
struct ChannelSource {
    slot: u32,
    kind: String,
    channel: u8,
    profiles: Vec<(u32, u32)>,
    items: Vec<(u32, String, String)>,
}

#[derive(Deserialize)]
struct FinishSource {
    slot: u32,
    profiles: Vec<(u32, u32)>,
    items: Vec<u32>,
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|error| error.to_string())
}

fn label(labels: &[String], index: usize) -> Result<String, String> {
    labels
        .get(index)
        .filter(|name| !name.trim().is_empty())
        .cloned()
        .ok_or_else(|| "Unresolved spare display label.".into())
}

fn sort_choices(choices: &mut [Choice]) {
    choices.sort_by_cached_key(|row| (row.title.to_lowercase(), row.item, row.slot));
}

fn palette(
    slot: u32,
    profiles: Vec<(u32, u32)>,
    title: String,
    mut choices: Vec<Choice>,
) -> Result<Palette, String> {
    let mut items = HashSet::new();
    let mut names = HashMap::new();
    for row in &choices {
        if row.item == 0
            || row.slot != slot
            || row.title.trim().is_empty()
            || !items.insert(row.item)
        {
            return Err("Invalid or repeated palette item.".into());
        }
        *names.entry(row.title.to_lowercase()).or_insert(0usize) += 1;
    }
    for row in &mut choices {
        if names[&row.title.to_lowercase()] > 1 {
            row.title.push_str(&format!(" · {:08X}", row.item));
        }
    }
    let final_names: HashSet<_> = choices.iter().map(|row| row.title.to_lowercase()).collect();
    let scopes: BTreeSet<_> = profiles.iter().copied().collect();
    if slot == 0
        || choices.is_empty()
        || final_names.len() != choices.len()
        || scopes.len() != profiles.len()
        || scopes.is_empty()
        || scopes.iter().any(|&(model, kit)| model == 0 || kit == 0)
    {
        return Err("Invalid palette mount or profile scope.".into());
    }
    sort_choices(&mut choices);
    Ok(Palette {
        scopes,
        bucket: Bucket { title, choices },
    })
}

impl Menu {
    /// The four palette arguments are the existing channel, group, title and RGB assets.
    pub fn load(
        compact: &[u8],
        channels: &[u8],
        finishes: &[u8],
        finish_titles: &[u8],
        swatches: &[u8],
    ) -> Result<Self, String> {
        let source: Source = parse(compact)?;
        if source.version != 1 || source.models.is_empty() {
            return Err("Unsupported native spare menu format.".into());
        }
        let mut models = BTreeMap::new();
        for ModelSource(model, kit, root_slot, title, groups) in source.models {
            if model == 0 || kit == 0 || root_slot == 0 {
                return Err("Invalid stock weapon scope.".into());
            }
            let mut buckets = BTreeMap::new();
            let mut items = HashSet::new();
            let mut group_titles = HashSet::new();
            for GroupSource(special, role, title, parts) in groups {
                let key = if special {
                    SectionKey::Special(role)
                } else {
                    SectionKey::Direct(role)
                };
                let title = label(&source.labels, title)?;
                let mut choices = Vec::new();
                let mut titles = HashSet::new();
                if role == 0 || parts.is_empty() || !group_titles.insert(title.to_lowercase()) {
                    return Err("Invalid or repeated native spare role.".into());
                }
                for (item, slot, name) in parts {
                    let name = label(&source.labels, name)?;
                    if item == 0
                        || item == kit
                        || slot == 0
                        || slot == root_slot
                        || !items.insert(item)
                        || !titles.insert(name.to_lowercase())
                    {
                        return Err("Invalid or repeated native spare item.".into());
                    }
                    choices.push(Choice {
                        item,
                        slot,
                        title: name,
                    });
                }
                sort_choices(&mut choices);
                if buckets.insert(key, Bucket { title, choices }).is_some() {
                    return Err("Repeated native spare role.".into());
                }
            }
            let scope = StockScope {
                model,
                kit,
                root_slot,
            };
            let title = label(&source.labels, title)?;
            if models
                .insert(
                    model,
                    Model {
                        scope,
                        title,
                        groups: buckets,
                    },
                )
                .is_some()
            {
                return Err("Repeated stock weapon scope.".into());
            }
        }

        let titles: HashMap<u32, String> = parse(finish_titles)?;
        let colors: HashMap<u32, [u32; 2]> = parse(swatches)?;
        let mut palettes = BTreeMap::new();
        for group in parse::<Vec<ChannelSource>>(channels)? {
            let kind = match group.kind.as_str() {
                "coating" => "Coating",
                "pigment" => "Color",
                _ => return Err("Unrecognized native color channel.".into()),
            };
            if group.channel >= 6 {
                return Err("Native color channel index is out of range.".into());
            }
            let title = format!("{kind} channel {}", group.channel + 1);
            let mut choices = Vec::new();
            for (item, mut title, note) in group.items {
                if title.trim().is_empty() {
                    let &[a, b] = colors.get(&item).ok_or("Missing native swatch.")?;
                    if a > 0xFFFFFF || b > 0xFFFFFF {
                        return Err("Invalid native swatch.".into());
                    }
                    title = if a == b {
                        format!("Shade #{a:06X}")
                    } else {
                        format!("Shade #{a:06X} / #{b:06X}")
                    };
                }
                if !note.is_empty() {
                    title.push_str(" · ");
                    title.push_str(&note);
                }
                choices.push(Choice {
                    item,
                    slot: group.slot,
                    title,
                });
            }
            let parsed = palette(group.slot, group.profiles, title, choices)?;
            if palettes.insert(group.slot, parsed).is_some() {
                return Err("Repeated palette slot.".into());
            }
        }
        for group in parse::<Vec<FinishSource>>(finishes)? {
            let title = match group.slot {
                0x8CF182E6 => "Metal finish",
                0x06FF21B4 => "Camouflage",
                _ => return Err("Unrecognized shared finish slot.".into()),
            };
            let choices = group
                .items
                .into_iter()
                .map(|item| {
                    let title = titles
                        .get(&item)
                        .ok_or("Missing native finish title.")?
                        .clone();
                    Ok(Choice {
                        item,
                        slot: group.slot,
                        title,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let parsed = palette(group.slot, group.profiles, title.into(), choices)?;
            if palettes.insert(group.slot, parsed).is_some() {
                return Err("Repeated palette slot.".into());
            }
        }
        let mut menu = Self {
            models,
            experimental: BTreeMap::new(),
            palettes,
        };
        for model in menu.models.values() {
            let mut items = HashSet::new();
            for (_, bucket) in menu.buckets(model) {
                for row in &bucket.choices {
                    if row.item == model.scope.kit
                        || row.slot == model.scope.root_slot
                        || !items.insert(row.item)
                    {
                        return Err("A stock item has ambiguous native spare eligibility.".into());
                    }
                }
            }
        }

        for ExperimentalSource(model, kit, item, title, role, choices) in source.experimental {
            let entry = menu
                .models
                .get(&model)
                .ok_or("Unknown experimental stock model.")?;
            if entry.scope.kit != kit
                || item == 0
                || item == kit
                || choices.is_empty()
                || menu
                    .lookup_exact(
                        entry.scope,
                        item,
                        &BTreeSet::new(),
                        PaletteAccess::Experimental,
                    )?
                    .is_some()
            {
                return Err("Experimental row conflicts with the verified stock scope.".into());
            }
            let mut addresses = HashSet::new();
            let mut mounts = Vec::new();
            for (slot, index) in choices {
                if slot == 0
                    || slot == entry.scope.root_slot
                    || menu.palettes.contains_key(&slot)
                    || !addresses.insert(slot)
                {
                    return Err("Invalid or repeated experimental mount.".into());
                }
                mounts.push(MountOption {
                    slot,
                    title: label(&source.labels, index)?,
                });
            }
            mounts.sort_unstable_by_key(|row| row.slot);
            let data = Experimental {
                title: label(&source.labels, title)?,
                role: label(&source.labels, role)?,
                mounts,
            };
            if menu.experimental.insert((model, item), data).is_some() {
                return Err("Repeated experimental item.".into());
            }
        }
        Ok(menu)
    }

    pub fn stock_scope(&self, model: u32) -> Option<StockScope> {
        self.models.get(&model).map(|model| model.scope)
    }

    fn checked_model(&self, scope: StockScope) -> Result<&Model, &'static str> {
        self.models
            .get(&scope.model)
            .filter(|model| model.scope == scope)
            .ok_or("Choose the authorized stock kit on this weapon.")
    }

    pub fn model_title(&self, scope: StockScope) -> Result<&str, &'static str> {
        Ok(&self.checked_model(scope)?.title)
    }

    fn buckets<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = (SectionKey, &'a Bucket)> {
        let scope = (model.scope.model, model.scope.kit);
        model
            .groups
            .iter()
            .map(|(key, bucket)| (*key, bucket))
            .chain(
                self.palettes
                    .iter()
                    .filter(move |(_, group)| group.scopes.contains(&scope))
                    .map(|(&slot, group)| (SectionKey::Palette(slot), &group.bucket)),
            )
    }

    pub fn sections(
        &self,
        scope: StockScope,
        owned: &BTreeSet<u32>,
        palette: PaletteAccess,
    ) -> Result<Vec<Section<'_>>, &'static str> {
        let mut sections = Vec::new();
        for (key, bucket) in self.buckets(self.checked_model(scope)?) {
            if !palette.permits(key) {
                continue;
            }
            let available = bucket
                .choices
                .iter()
                .filter(|row| !owned.contains(&row.item))
                .count();
            if available > 0 {
                sections.push(Section {
                    key,
                    title: &bucket.title,
                    available,
                });
            }
        }
        sections.sort_by_cached_key(|entry| {
            (
                section_lane(entry.key),
                entry.title.to_lowercase(),
                entry.key,
            )
        });
        Ok(sections)
    }

    pub fn page(
        &self,
        scope: StockScope,
        key: SectionKey,
        owned: &BTreeSet<u32>,
        palette: PaletteAccess,
        query: &str,
        page: usize,
    ) -> Result<Page<'_>, &'static str> {
        let bucket = self
            .buckets(self.checked_model(scope)?)
            .find_map(|(candidate, bucket)| {
                (candidate == key && palette.permits(candidate)).then_some(bucket)
            })
            .ok_or("Choose an available spare section.")?;
        let query = query.trim().to_lowercase();
        let query = query.strip_prefix("0x").unwrap_or(&query);
        let start = page.saturating_mul(PAGE_SIZE);
        let mut total = 0;
        let mut choices = Vec::with_capacity(PAGE_SIZE);
        for row in &bucket.choices {
            if owned.contains(&row.item)
                || (!query.is_empty()
                    && !row.title.to_lowercase().contains(query)
                    && !format!("{:08x}", row.item).contains(query))
            {
                continue;
            }
            if total >= start && choices.len() < PAGE_SIZE {
                choices.push(row);
            }
            total += 1;
        }
        Ok(Page {
            title: &bucket.title,
            total,
            more: total > start.saturating_add(PAGE_SIZE),
            choices,
        })
    }

    pub fn lookup_exact(
        &self,
        scope: StockScope,
        item: u32,
        owned: &BTreeSet<u32>,
        palette: PaletteAccess,
    ) -> Result<Option<Selection<'_>>, &'static str> {
        let model = self.checked_model(scope)?;
        if owned.contains(&item) {
            return Ok(None);
        }
        Ok(self
            .buckets(model)
            .filter(|(section, _)| palette.permits(*section))
            .find_map(|(section, bucket)| {
                bucket
                    .choices
                    .iter()
                    .find(|row| row.item == item)
                    .map(|choice| Selection { section, choice })
            }))
    }

    pub fn experimental_options(
        &self,
        scope: StockScope,
        item: u32,
        owned: &BTreeSet<u32>,
    ) -> Result<Option<&Experimental>, &'static str> {
        self.checked_model(scope)?;
        Ok((!owned.contains(&item))
            .then(|| self.experimental.get(&(scope.model, item)))
            .flatten())
    }

    /// Neither validation method writes rows. The caller must recheck current ownership and capacity.
    pub fn exact_selection(
        &self,
        scope: StockScope,
        item: u32,
        slot: u32,
        owned: &BTreeSet<u32>,
    ) -> Result<Selection<'_>, &'static str> {
        self.lookup_exact(scope, item, owned, PaletteAccess::Hidden)?
            .filter(|selection| selection.choice.slot == slot)
            .ok_or("Choose a verified spare mount on this stock kit.")
    }

    pub fn confirm_palette(
        &self,
        scope: StockScope,
        item: u32,
        slot: u32,
        owned: &BTreeSet<u32>,
    ) -> Result<Selection<'_>, &'static str> {
        self.lookup_exact(scope, item, owned, PaletteAccess::Experimental)?
            .filter(|row| matches!(row.section, SectionKey::Palette(_)) && row.choice.slot == slot)
            .ok_or("Choose an exact palette spare on this stock kit.")
    }

    pub fn confirm_experimental(
        &self,
        scope: StockScope,
        item: u32,
        slot: u32,
        owned: &BTreeSet<u32>,
    ) -> Result<&MountOption, &'static str> {
        self.experimental_options(scope, item, owned)?
            .and_then(|row| row.mounts.iter().find(|mount| mount.slot == slot))
            .ok_or("Choose an available experimental mount on this stock kit.")
    }
}

fn section_lane(key: SectionKey) -> u8 {
    match key {
        SectionKey::Direct(_) => 0,
        SectionKey::Palette(_) => 1,
        SectionKey::Special(_) => 2,
    }
}

impl Menu {
    pub(super) fn mounts_for<'a>(&'a self, scope: StockScope, owned: &'a BTreeSet<u32>)
        -> impl Iterator<Item=(u32,&'a Experimental)> {
        self.experimental.range((scope.model,0)..=(scope.model,u32::MAX))
            .filter_map(move |(&(_,item),_)|self.experimental_options(scope,item,owned).ok().flatten().map(|r|(item,r)))
    }
}
