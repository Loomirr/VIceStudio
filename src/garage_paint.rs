//! Named paint components observed as words in saved records and game configurations.
use super::*;
use crate::respray_catalog as shop;
#[path = "garage_swatches.rs"]
mod swatches;
#[path = "garage_trim.rs"]
pub(in crate::garage) mod trim;
#[path = "garage_paint_channels.rs"]
mod channels;
#[path = "garage_paint_fill.rs"]
pub(super) mod fill;
use channels::Layers;
#[cfg(test)]
use channels::{Coverage, TARGETS};
use std::collections::BTreeSet;

const BODY: &[u8] = &[1, 2, 3];
const UNKNOWN: &str = "This paint component is missing, unidentified, or recorded more than once.";
pub(super) const ROOF_COLOR_SLOT: &str = "respray_ext_roof_colour";
pub(super) const ROOF_BLACK_ITEM: u32 = 0x8bf38de0;
pub(super) const ROOF_BLACK_WORD: u32 = 0x7ebfae98;
const ROOF_COLORS: [(u32, &str); 8] = [
    (0x3931662e, "Onyx Black"),
    (0x85cd45ef, "Orange Burst"),
    (0xd4fdc6f6, "Black"),
    (ROOF_BLACK_WORD, "Black 1"),
    (0x2f5c4ba1, "Dark Red"),
    (0x6db0225b, "Hot Pink"),
    (0xada5eed5, "Pure Black"),
    (0xb92d8104, "White"),
];
pub(super) const CHASSIS_PAINT_WORD: u32 = 0x6ca5c600;

pub(super) fn roof_name(id: u32) -> Option<&'static str> {
    ROOF_COLORS
        .iter()
        .find(|(word, _)| *word == id)
        .map(|(_, name)| *name)
        .or_else(|| body::roof::name(id))
}

fn mounted_roof(words: &[u32]) -> Option<(usize, u32)> {
    let mut matches = words
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, word)| roof_name(*word).is_some());
    let part = matches.next()?;
    matches.next().is_none().then_some(part)
}

pub(super) fn roof_switch(model: u32, before: &[u32], after: &[u32]) -> Option<[u32; 2]> {
    let (at, previous) = mounted_roof(before)?;
    let (new_at, choice) = mounted_roof(after)?;
    (at == new_at
        && previous != choice
        && stock::recipe_has_word(model, previous)
        && stock::recipe_has_word(model, choice)
        && before[..at] == after[..at]
        && before[at + 1..] == after[at + 1..])
        .then_some([previous, choice])
}

pub(super) fn roof_without_item(inv: &Inventory, guid: u64, name: &str) -> bool {
    let mount = game_hash(&format!("slotid_vmod_{name}_base_{ROOF_COLOR_SLOT}"));
    !inv.rows
        .values()
        .any(|row| row.parent == guid && row.slot == mount)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Personal,
    Phone,
    Edition,
    SpecialBay,
    SanchezBay,
    PlusElegy,
}

pub(super) struct StoredCar {
    storage: Storage,
    guid: u64,
    key: u32,
    serial: u32,
    model: u32,
    name: &'static str,
    record: Record,
    parts: Vec<body::Installed>,
}

impl StoredCar {
    pub(super) fn read(
        inv: &Inventory,
        row: &Row,
        cols: &Value,
        records: &[Value],
    ) -> Option<Self> {
        if row.list != 1 {
            return None;
        }
        let parent = inv
            .rows
            .get(&row.parent)
            .filter(|parent| parent.list == 0)?;
        let mut storage = match (parent.item, parent.slot) {
            (0x9d966c16, 0x55a21112) => Storage::Personal,
            (0xd74179c5, 0xf5d60055) => Storage::Phone,
            (0xab5bbf65, 0x6b5ed08c) => Storage::Edition,
            (0x46e1135f, 0x48c26615) if row.item == 0xf856efdb && row.slot == 0x1142580e => {
                Storage::SpecialBay
            }
            (0x87d55cde, 0x48c26615) if row.item == 0xbb488490 && row.slot == 0x1142580e => {
                Storage::SanchezBay
            }
            _ => return None,
        };
        if matches!(storage,Storage::SpecialBay | Storage::SanchezBay) {
            // Match whole paths. The two bays have the same slot but different owners.
            let path = match storage {
                Storage::SanchezBay => [
                    (0x29a5f3a0, 0xbbaa729f),
                    (0x3bbf01dd, 0xe99f1e83),
                    (0xbad2e902, 0x7802a00f),
                ],
                _ => [
                    (0x7bcb4aba, 0x8d67a626),
                    (0x007845b8, 0xe99f1e83),
                    (0xf773fc77, 0x7802a00f),
                ],
            };
            let mut ancestor = parent.parent;
            for (item, slot) in path.into_iter().chain([(0x48c58e62, 0xa1212100)]) {
                let node = inv.rows.get(&ancestor)?;
                if (node.item, node.slot, node.list) != (item, slot, 0) {
                    return None;
                }
                ancestor = node.parent;
            }
        } else {
            let root = inv.rows.get(&parent.parent)?;
            if (root.item, root.slot, root.list)
                != (
                    game_hash("vehicle_storage"),
                    game_hash("slotid_vehicle_storage"),
                    0,
                )
            {
                return None;
            }
        }
        let key = *inv.car_keys.get(row.pos)?;
        if key == 0 || inv.keys.get(&key) != Some(&1) {
            return None;
        }
        let serials = array(cols, VEHICLE_SERIAL).ok()?;
        let serial = id(serials.get(row.pos)?)?;
        if matches!(serial, 0 | u32::MAX)
            || serials
                .iter()
                .filter(|value| id(value) == Some(serial))
                .count()
                != 1
        {
            return None;
        }
        let (model, name) = *models().get(&row.item)?;
        let mut matching = records
            .iter()
            .enumerate()
            .filter(|(_, node)| id(&node[REC_ID]) == Some(key));
        let (index, node) = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        let record = if let Some(ordinary) = Record::parse(index, node, model, name) {
            ordinary
        } else if storage == Storage::Edition
            && (row.item, row.slot) == (0xf856efdb, 0x59fa4022)
            && name == "elegy" && model == game_hash("elegy")
        {
            // The GTA+ variant retains elegy_base_spec and the ordinary inventory
            // model. Only the existing edition record may carry this header.
            storage = Storage::PlusElegy;
            Record::parse(index, node, 0x88093e1b, name)?
        } else {
            return None;
        };
        let parts = body::inventory(inv, row.guid, model, name, &record);
        Some(Self {
            storage,
            guid: row.guid,
            key,
            serial,
            model,
            name,
            record,
            parts,
        })
    }

    pub(super) fn location(&self) -> &'static str {
        match self.storage {
            Storage::Personal => "Personal vehicle",
            Storage::Phone => "Phone-list vehicle",
            Storage::Edition => "Edition vehicle",
            Storage::SpecialBay => "Special garage vehicle",
            Storage::SanchezBay => "Special motorcycle bay",
            Storage::PlusElegy => "GTA+ edition",
        }
    }

    pub(super) fn record(&self) -> &Record {
        &self.record
    }

    pub(super) fn show(
        &self,
        ui: &mut egui::Ui,
        save: &mut Save,
        enabled: bool,
        panel: &mut Panel,
        roof_without_item: bool,
        shop_items: [Option<u32>; 2],
        overview: &equipment::Overview,
    ) -> Option<Result<bool, String>> {
        ui.push_id(self.guid, |ui| {
            panel.show(ui, &self.record, enabled, roof_without_item, shop_items, (overview,self.guid))
        })
        .inner
        .map(|edit| self.apply(save, &edit))
    }

    pub(super) fn show_parts(
        &self,
        ui: &mut egui::Ui,
        save: &mut Save,
        panel: &mut part_panel::Panel,
        pending: &mut Option<PartEdit>,
    ) -> Option<Result<bool, String>> {
        match panel.show(ui, save.revision(), self.guid, self.model, &self.record, &self.parts, pending)? {
            PartEdit::Body(index, choice) => Some(self.apply_part(save, index, choice)),
            PartEdit::SharedConfirmed(proof) => {
                let (index, choice) = proof.change();
                Some(self.apply_part_with_shared(save, index, choice, Some(proof)))
            }
            PartEdit::ObservedConfirmed(proof) => {
                let (index, choice) = proof.change();
                Some(self.apply_part_confirmed(save, index, choice, None, Some(proof)))
            }
            _ => None,
        }
    }

    fn refresh(&self, save: &Save) -> Result<(Inventory, Self), String> {
        let inv = Inventory::parse(save)?;
        let data = save.section_json(INV)?;
        let columns = data
            .pointer(&format!("{INVENTORIES}/0/{}", LISTS[1]))
            .ok_or(LAYOUT)?;
        let veh = save.section_json(VEH)?;
        let records = veh
            .pointer(RECORDS)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let current = inv
            .rows
            .get(&self.guid)
            .and_then(|row| Self::read(&inv, row, columns, records))
            .filter(|other| {
                other.storage == self.storage
                    && other.key == self.key
                    && other.serial == self.serial
                    && other.model == self.model
                    && other.record.raw == self.record.raw
                    && other.parts == self.parts
            })
            .ok_or("The stored vehicle changed. Reopen the Garage.")?;
        Ok((inv, current))
    }

    pub(super) fn apply_part(
        &self,
        save: &mut Save,
        index: usize,
        choice: Option<u32>,
    ) -> Result<bool, String> {
        self.apply_part_confirmed(save, index, choice, None, None)
    }

    pub(super) fn apply_part_with_shared(
        &self,
        save: &mut Save,
        index: usize,
        choice: Option<u32>,
        proof: Option<shared_livery::Confirmed>,
    ) -> Result<bool, String> {
        self.apply_part_confirmed(save, index, choice, proof, None)
    }

    pub(super) fn apply_part_confirmed(
        &self,
        save: &mut Save,
        index: usize,
        choice: Option<u32>,
        proof: Option<shared_livery::Confirmed>,
        observed: Option<observed::Confirmed>,
    ) -> Result<bool, String> {
        let (inv, current) = self.refresh(save)?;
        let def = body::definitions(self.model)
            .get(index)
            .ok_or("Unknown vehicle part slot.")?;
        let installed = current.parts.get(index).ok_or(LAYOUT)?;
        let authorization = proof.map(|confirmed| confirmed.validate(save, self.guid, self.model, &inv, def, installed)).transpose()?;
        let mut edited = current.record.clone();
        let mut staged = save.clone();
        if !body::edit_with_confirmation(
            &mut staged,
            &inv,
            self.guid,
            &mut edited,
            def,
            installed,
            choice,
            authorization,
            observed,
        )? {
            return Ok(false);
        }
        edited.write(&mut staged)?;
        verify_vehicle_section(save, &staged, &current.record, &edited)?;
        let after_inv = Inventory::parse(&staged)?;
        let after_parts = body::inventory(&after_inv, self.guid, self.model, self.name, &edited);
        if !body::verified(def,&current.parts, &after_parts, index, choice) {
            return Err("The stored vehicle part did not pass read-back.".into());
        }
        body::verify_scope(save, &staged, &inv, &after_inv, self.guid, installed)?;
        *save = staged;
        Ok(true)
    }

    fn apply(&self, save: &mut Save, edit: &Operation) -> Result<bool, String> {
        let (inv, current) = self.refresh(save)?;
        let mut edited = current.record.clone();
        fill::check_inventory(edit,&inv,self.guid,self.name)?;
        if matches!(edit, Operation::RoofColor(_)) && !roof_without_item(&inv, self.guid, self.name)
        {
            return Err("This roof uses a separate shop entry. Use an appearance capture.".into());
        }
        if !edit.apply(&mut edited)? {
            return Ok(false);
        }
        let mut staged = save.clone();
        edited.write(&mut staged)?;
        verify_record_only(save, &staged, &current.record, &edited)?;
        edit.sync_shop(&mut staged, self.guid, self.name)?;
        let data = staged.section_json(VEH)?;
        let at = data
            .pointer(&format!("{RECORDS}/{}", edited.index))
            .ok_or(LAYOUT)?;
        if Record::parse(edited.index, at, current.model, current.name)
            .is_none_or(|after| after.raw != edited.raw)
        {
            return Err("The stored vehicle paint did not pass read-back.".into());
        }
        *save = staged;
        Ok(true)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    Color,
    Specular,
    Finish,
}

impl Field {
    const ALL: [Self; 3] = [Self::Color, Self::Specular, Self::Finish];

    fn label(self) -> &'static str {
        match self {
            Self::Color => "Color",
            Self::Specular => "Specular color",
            Self::Finish => "Finish",
        }
    }
}

struct Component {
    name: String,
    channel: u8,
    field: Field,
    selection: &'static str,
    evidence: Evidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Evidence {
    Recorded,
    Parallel,
    ShopOnly,
}

impl Evidence {
    fn mark(self) -> &'static str {
        match self {
            Self::Recorded => "",
            Self::Parallel => " *",
            Self::ShopOnly => " **",
        }
    }
}

fn numbered_highlights() -> impl Iterator<Item=(u32, &'static str)> {
    include_str!("../assets/garage-numbered-highlights.tsv").lines().map(|line| {
        let (hex, name) = line.split_once('\t').unwrap();
        let id = u32::from_str_radix(hex, 16).unwrap();
        assert_eq!(game_hash(name), id);
        (id, name)
    })
}

fn catalogue() -> &'static HashMap<u32, Component> {
    static DATA: OnceLock<HashMap<u32, Component>> = OnceLock::new();
    DATA.get_or_init(|| {
        // The archive contains one component for each supported role and
        // channel. Keep factory observations separate from catalog presence.
        let observed: BTreeSet<u32> = stock::glass_sources()
            .flat_map(|(_, _, parts)| parts.iter().copied()).collect();
        let mut data = HashMap::new();
        for row in include_str!("../assets/channel-bindings.tsv").lines() {
            let mut cells = row.split('\t');
            let role = cells.next().unwrap();
            let suffix = cells.next().unwrap();
            let field = match role {
                "colour" => Field::Color,
                "specular" => Field::Specular,
                "type" => Field::Finish,
                _ => panic!("Unknown paint role"),
            };
            let selection = match (field, suffix) {
                (Field::Finish, "ior_07") => "colorshift",
                (Field::Color | Field::Specular, "dark_beechwood_brown") => "dark_beechwood",
                _ => suffix,
            };
            for channel in 1..=5 {
                let id = u32::from_str_radix(cells.next().unwrap(), 16).unwrap();
                let name = format!("cmn_paint{channel}_{role}_{suffix}");
                assert_eq!(id, game_hash(&name), "Channel binding mismatch");
                let evidence = if observed.contains(&id) { Evidence::Recorded } else { Evidence::Parallel };
                assert!(data.insert(id, Component { name, channel, field, selection, evidence }).is_none());
            }
            assert!(cells.next().is_none());
        }
        // Carbon is a factory word outside the archive's regular type groups.
        let carbon = game_hash("cmn_paint1_type_carbon");
        if observed.contains(&carbon) {
            data.insert(carbon, Component { name:"cmn_paint1_type_carbon".into(),
                channel:1, field:Field::Finish, selection:"carbon", evidence:Evidence::Recorded });
        }
        // Numbered specular components are not base coats or retail products.
        for (id, name) in numbered_highlights() {
            let Some(tail) = name.strip_prefix("cmn_paint") else {continue};
            let (channel, selection) = tail.split_once("_specular_").unwrap();
            assert!(data.insert(id, Component {
                name: name.to_owned(), channel: channel.parse().unwrap(),
                selection, field: Field::Specular, evidence: Evidence::Recorded,
            }).is_none());
        }
        // Factory triplets without a hashed name are never expanded to other channels.
        for (selection, ids) in FACTORY_FINISHES {
            for (channel, id) in (1..=3).zip(ids) {
                assert!(data.insert(id, Component {
                    name: format!("{} · channel {channel} · {id:08X}", pretty(selection)),
                    channel,
                    field: Field::Finish,
                    selection,
                    evidence: Evidence::Recorded,
                }).is_none());
            }
        }
        // Use the literal component suffix, including ior_07 for Flip.
        // Never extrapolate factory triplets whose names are still unknown.
        let finishes:BTreeSet<_>=data.values().filter_map(|p|{
            if p.field!=Field::Finish{return None;}
            Some((p.selection,p.name.split_once("_type_")?.1.to_owned()))
        }).collect();
        for (selection,suffix) in finishes {
            for channel in 1..=5 {
                let name=format!("cmn_paint{channel}_type_{suffix}");
                let id=game_hash(&name);
                if let Some(p)=data.get(&id){assert_eq!(p.name,name,"finish ID collision");}
                else {
                    data.insert(id,Component{
                        name:format!("{name} · derived"),channel,field:Field::Finish,
                        selection,evidence:Evidence::Parallel,
                    });
                }
            }
        }
        // Never invent a body or specular word by concatenating a shop label.
        data
    })
}

pub(super) fn color_keys() -> impl Iterator<Item = &'static str> {
    catalogue().values().filter(|p| p.field != Field::Finish && crate::paint_palette::numbered(p.selection).is_none()).map(|p| p.selection)
}

pub(super) fn word_name(id: u32) -> Option<&'static str> {
    catalogue().get(&id).map(|part| part.name.as_str()).or_else(|| trim_name(id))
}

pub(super) fn trim_name(id: u32) -> Option<&'static str> {
    trim::lookup(id).map(|p| p.name.as_str())
}

// Return the canonical component order for a complete body respray.
// No partial or guessed finish triplets. Flip uses the recorded IOR 07 words.
pub(super) fn body_layers(key:&'static str, finish:bool)->Option<(Vec<u32>,bool)>{
    let fields:&[Field]=if finish{&[Field::Finish]}else{&[Field::Color,Field::Specular]};
    let mut parts=Vec::with_capacity(fields.len()*3);
    let mut recorded=true;
    for &ch in BODY{
        for &field in fields{
            let word=component_id(ch,field,key)?;
            recorded &= catalogue().get(&word)?.evidence==Evidence::Recorded;
            parts.push(word);
        }
    }
    Some((parts,recorded))
}

pub(super) fn paint_key(id: u32) -> Option<&'static str> {
    catalogue().get(&id).map(|part| part.selection)
}

// The save stores a different word for each destination. A highlight can
// supply a base and vice versa, but a finish can only supply a finish.
pub(super) fn project_layer(source: u32, destination: usize) -> Option<(u32, bool)> {
    let from = catalogue().get(&source)?;
    let field = *Field::ALL.get(destination % 3)?;
    if destination >= 15 || (from.field == Field::Finish) != (field == Field::Finish) {
        return None;
    }
    let id = component_id((destination / 3 + 1) as u8, field, from.selection)?;
    Some((id, catalogue().get(&id)?.evidence == Evidence::Recorded))
}

// Ordered by paint channel, then by base, highlight and finish. The body
// preset covers 1–3 only, while sparse trim roles may still occupy 4 and 5.
pub(super) fn layer_slot(id: u32) -> Option<usize> {
    let part = catalogue().get(&id)?;
    let channel = part.channel.checked_sub(1)?;
    (channel < 5).then_some(usize::from(channel) * 3 + part.field as usize)
}

// Only the first three paint channels form the common body group. Leave
// additional material slots, trim, interior and roof components untouched.
pub(super) fn body_site(word: u32, finish: bool) -> Option<usize> {
    let part = catalogue().get(&word)?;
    if !BODY.contains(&part.channel) || (part.field == Field::Finish) != finish { return None; }
    let index = usize::from(part.channel - 1);
    Some(if finish { index } else { 2 * index + usize::from(part.field == Field::Specular) })
}

pub(super) fn preserves_fields(before: &[u32], after: &[u32], color: bool, finish: bool) -> bool {
    let preserve = |id: &&u32| {
        shop::mounted_product(**id).is_some_and(|p| match p.slot {
            shop::BODY => !color, shop::FINISH => !finish, _ => false,
        }) || catalogue().get(id).is_some_and(|part| match part.field {
            Field::Color | Field::Specular => !color,
            Field::Finish => !finish,
        })
    };
    before
        .iter()
        .filter(preserve)
        .eq(after.iter().filter(preserve))
}

pub(super) fn paint_colors(record: &Record) -> [Option<&'static str>;3] {
    let words = record.words();
    [1,2,3].map(|ch|mounted(&words,ch,Field::Color).map(|(_,p)|p.selection))
}

fn mounted(words: &[u32], channel: u8, field: Field) -> Option<(usize, &'static Component)> {
    let mut matches = words.iter().enumerate().filter_map(|(at, id)| {
        let part = catalogue().get(id)?;
        (part.channel == channel && part.field == field).then_some((at, part))
    });
    let part = matches.next()?;
    matches.next().is_none().then_some(part)
}

#[derive(Clone, Copy)]
pub(super) struct Edit {
    channels: &'static [u8],
    field: Field,
    selection: &'static str,
}

pub(super) enum Operation {
    Trim(trim::Plan),
    #[cfg(test)]
    Replace(Edit),
    Layers(Layers),
    Respray([Option<&'static str>; 3]),
    Linked([Option<&'static str>; 3]),
    LinkedWithNewRows([Option<&'static str>; 3]),
    AddFactoryPair,
    Fill(fill::Fill),
    FillAndPaint(fill::Fill, Layers),
    RemoveExtraFinish,
    RoofColor(u32),
}

impl Operation {
    pub(super) fn sync_shop(&self, save: &mut Save, guid: u64, name: &str) -> Result<(), String> {
        if let Self::Linked([color, _, finish]) | Self::LinkedWithNewRows([color, _, finish]) = self
        {
            for (slot, key) in [(shop::BODY, *color), (shop::FINISH, *finish)] {
                let Some(key) = key else { continue };
                let item=shop::named(key).filter(|p|p.slot==slot).ok_or("No matching shop item for this finish. Uncheck shop sync to edit just the packed record.")?;
                equipment::sync_paint(
                    save,
                    guid,
                    name,
                    slot,
                    item.id,
                    matches!(self, Self::LinkedWithNewRows(_)),
                )?;
            }
        }
        Ok(())
    }
    pub(super) fn apply(&self, record: &mut Record) -> Result<bool, String> {
        match self {
            Self::Trim(plan) => plan.apply(record),
            Self::Fill(plan) => plan.apply(record),
            Self::FillAndPaint(plan,layers) => plan.apply_with(record,*layers),
            #[cfg(test)]
            Self::Replace(edit) => Self::replace(record, [*edit]),
            Self::Layers(layers) => {
                if layers.0[0].iter().any(Option::is_some) {
                    return Err("Whole-body changes need a separate respray.".into());
                }
                Self::replace(record, layers.edits())
            }
            Self::RemoveExtraFinish => {
                let mut words=record.words();
                if !legacy_injection(record,&words){return Err("No exact duplicate Injection finish was found.".into());}
                words.truncate(words.len()-3);
                record.set_words(&words)?;
                Ok(true)
            }
            Self::Respray(choices) | Self::Linked(choices) | Self::LinkedWithNewRows(choices) => {
                Self::replace(
                    record,
                    Field::ALL
                        .into_iter()
                        .zip(choices)
                        .filter_map(|(field, &selection)| {
                            selection.map(|selection| Edit {
                                channels: BODY,
                                field,
                                selection,
                            })
                        }),
                )
            }
            Self::AddFactoryPair => {
                let mut words = record.words();
                let pair = factory_pair(record, &words)
                    .ok_or("This record no longer matches an identified paint preset.")?;
                words.splice(pair.at..pair.at, pair.words);
                record.set_words(&words)?;
                Ok(true)
            }
            Self::RoofColor(choice) => {
                let model = word(&record.raw, 20).ok_or(LAYOUT)?;
                let mut words = record.words();
                let (at, current) = mounted_roof(&words).ok_or(UNKNOWN)?;
                if roof_name(*choice).is_none()
                    || !stock::recipe_has_word(model, *choice)
                    || !stock::recipe_has_word(model, current)
                {
                    return Err("This roof color is unverified for the vehicle’s model.".into());
                }
                if *choice == current {
                    return Ok(false);
                }
                words[at] = *choice;
                record.set_words(&words)?;
                Ok(true)
            }
        }
    }

    fn replace(record: &mut Record, edits: impl IntoIterator<Item = Edit>) -> Result<bool, String> {
        let before = record.words();
        let mut words = before.clone();
        for edit in edits {
            edit.replace(&mut words)?;
        }
        if words == before {
            return Ok(false);
        }
        record.set_words(&words)?;
        Ok(true)
    }
}

// 0.13.9–0.14.2 could append the stock finish after this exact Garnet Red
// tail. Only offer to remove that append when the rest of the record agrees.
fn legacy_injection(record:&Record,words:&[u32])->bool {
    const TAIL:[u32;12]=[
        0x70e70600,0xba13f342,0xaf6f6b80,
        0x0853d6e9,0xe617bab7,0x3fdae19e,0xa5a2d39d,0x81359947,0x39c1842e,
        0xde2f9a81,0x6fdfbf3f,0xfb76ceb1,
    ];
    word(&record.raw,20)==Some(game_hash("bfinjection4"))
        && words.ends_with(&TAIL)
        && !words[..words.len()-TAIL.len()].iter().any(|&w|body_site(w,true).is_some() || body_site(w,false).is_some()
            || shop::mounted_product(w).is_some_and(|p|matches!(p.slot,shop::FINISH|shop::BODY)))
}

struct FactoryPair {
    variant: &'static str,
    channel: u8,
    at: usize,
    words: [u32; 2],
}

fn factory_pair(record: &Record, parts: &[u32]) -> Option<FactoryPair> {
    let (variant, factory) = stock::special_paint_reference(word(&record.raw, 20)?, parts)?;
    let mut missing = None;
    let mut existing = Vec::new();
    for &channel in BODY {
        let matches = parts
            .iter()
            .filter_map(|id| catalogue().get(id))
            .filter(|part| {
                part.channel == channel && matches!(part.field, Field::Color | Field::Specular)
            });
        match matches.count() {
            0 if missing.is_none() => missing = Some(channel),
            2 => {
                let color = mounted(parts, channel, Field::Color)?.0;
                let specular = mounted(parts, channel, Field::Specular)?.0;
                existing.push((channel, color, specular));
            }
            _ => return None,
        }
    }
    let channel = missing?;
    existing.sort_by_key(|&(_, color, specular)| color.min(specular));
    let &[
        (first, first_color, first_specular),
        (second, second_color, second_specular),
    ] = existing.as_slice()
    else {
        return None;
    };
    let color_first = first_color < first_specular;
    if first_color.max(first_specular) >= second_color.min(second_specular)
        || color_first != (second_color < second_specular)
    {
        return None;
    }

    // Keep the variant's order for both channels and components. The factory
    // record supplies only the two IDs from the otherwise unrepresented channel.
    let ordered = |left, right| {
        if first < second {
            left < right
        } else {
            left > right
        }
    };
    let at = if ordered(channel, first) {
        first_color.min(first_specular)
    } else if ordered(channel, second) {
        second_color.min(second_specular)
    } else {
        second_color.max(second_specular) + 1
    };
    let color = factory[mounted(factory, channel, Field::Color)?.0];
    let specular = factory[mounted(factory, channel, Field::Specular)?.0];
    Some(FactoryPair {
        variant,
        channel,
        at,
        words: if color_first {
            [color, specular]
        } else {
            [specular, color]
        },
    })
}

impl Edit {
    fn replace(&self, words: &mut [u32]) -> Result<(), String> {
        for &channel in self.channels {
            let (at, _) = mounted(words, channel, self.field).ok_or(UNKNOWN)?;
            let id = component_id(channel, self.field, self.selection)
                .ok_or("This selection has no saved word for the chosen channel.")?;
            words[at] = id;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn matched_test_finish(record:&Record, expected:usize) -> (Operation,Vec<u8>) {
    let words=record.words();
    let coverage=Coverage::read(&words,0,false);
    let layers=coverage.expand([None,None,Some("gloss")],false).unwrap();
    let mut wanted=record.raw.clone();
    let mut writes=0;
    for (i,&id) in words.iter().enumerate() {
        if let Some(channel)=body_site(id,true) {
            let start=42+4*i;
            let new_id=game_hash(&format!("cmn_paint{}_type_gloss",channel+1));
            wanted[start..start+4].copy_from_slice(&new_id.to_le_bytes());
            writes+=1;
        }
    }
    assert_eq!(writes,expected);
    (Operation::Layers(layers),wanted)
}

const FACTORY_FINISHES: [(&str, [u32; 3]); 1] = [
    ("factory_sandking", [0xbccc1690, 0x6bb68583, 0xb8c35e76]),
];

pub(crate) fn pretty(selection: &str) -> String {
    if let Some((color, number, _)) = crate::paint_palette::numbered(selection) {
        return format!("{color} {number}");
    }
    for (prefix, size) in [("ior_glits_", "Fine"), ("ior_glitm_", "Medium"), ("ior_glitl_", "Large")] {
        if let Some(code) = selection.strip_prefix(prefix) {
            return format!("{size} glitter · IOR {code}");
        }
    }
    if let Some(code) = selection.strip_prefix("ior_") {
        return format!("IOR {code}");
    }
    match selection {
        "chrome_polished" => return "Polished chrome".into(),
        "chrome_brushed" => return "Brushed chrome".into(),
        "m_chrome" => return "Chrome".into(),
        "m_gold_18k" => return "18K gold".into(),
        "m_gold_12k" => return "12K gold".into(),
        "m_copper" => return "Copper".into(),
        "m_brass" => return "Brass".into(),
        "factory_sandking" => return "Sandking XT finish".into(),
        "bad_spray_gloss" => return "Spray gloss".into(),
        "bad_spray_satin" => return "Spray satin".into(),
        "bad_spray_matte" => return "Spray matte".into(),
        "bad_brush_gloss" => return "Brush gloss".into(),
        "bad_brush_satin" => return "Brush satin".into(),
        "bad_brush_matte" => return "Brush matte".into(),
        "bad_rust_gloss" => return "Rusted gloss".into(),
        "bad_rust_satin" => return "Rusted satin".into(),
        "bad_rust_matte" => return "Rusted matte".into(),
        _ => {}
    }
    if let Some(p) = shop::named(selection) {
        return p.name.into();
    }
    selection
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |head| {
                head.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn selected(words: &[u32], channels: &[u8], field: Field) -> Option<Vec<&'static Component>> {
    channels
        .iter()
        .map(|&channel| mounted(words, channel, field).map(|(_, part)| part))
        .collect()
}

fn component_id(channel: u8, field: Field, selection: &'static str) -> Option<u32> {
    type Index = HashMap<(u8, Field, &'static str), u32>;
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            let mut index = Index::new();
            for (&id, part) in catalogue() {
                assert!(
                    index
                        .insert((part.channel, part.field, part.selection), id)
                        .is_none()
                );
            }
            index
        })
        .get(&(channel, field, selection))
        .copied()
}

fn evidence(channels: &[u8], field: Field, key: &'static str) -> Option<Evidence> {
    channels
        .iter()
        .try_fold(Evidence::Recorded, |level, &channel| {
            let id = component_id(channel, field, key)?;
            Some(level.max(catalogue()[&id].evidence))
        })
}

fn options(
    current: &[&Component],
    channels: &[u8],
    field: Field,
    derived: bool,
) -> BTreeSet<&'static str> {
    catalogue()
        .values()
        .filter(|part| part.field == field && part.channel == channels[0])
        .map(|part| part.selection)
        .filter(|choice| {
            !current.iter().all(|part| part.selection == *choice)
                && evidence(channels, field, choice)
                    .is_some_and(|e| derived || e == Evidence::Recorded)
        })
        .collect()
}

fn current_label(parts: &[&Component]) -> String {
    let selection = parts[0].selection;
    if parts.iter().all(|part| part.selection == selection) {
        format!(
            "{}{}",
            pretty(selection),
            parts.iter().map(|p| p.evidence).max().unwrap().mark()
        )
    } else {
        "Mixed".to_owned()
    }
}

pub(super) fn mounted_summary(words:&[u32], finish:bool)->Option<String>{
    let summary=|field| {
        let parts=selected(words,BODY,field)?;
        Some(if parts.iter().all(|p|p.selection==parts[0].selection) {
            current_label(&parts)
        } else {
            parts.iter().map(|p|pretty(p.selection)).collect::<Vec<_>>().join(" / ")
        })
    };
    if finish {return summary(Field::Finish);}
    let base=summary(Field::Color)?;
    let highlight=summary(Field::Specular)?;
    Some(if base==highlight {base} else {format!("{base}   ·   Highlights  {highlight}")})
}

#[derive(Default)]
pub(super) struct Panel {
    trim: trim::Panel,
    starter: Option<fill::Fill>,
    finish_group: usize,
    include_extra: bool,
    custom_sites: Option<[u8; 3]>,
    strict_body: bool,
    active: usize,
    target: usize,
    layers: Layers,
    family: [&'static str; 2],
    search: [String; 2],
    pages: [usize; 2],
    sync: bool,
    derived: bool,
    create: bool,
}

pub(super) fn replacement_finishes(channels: &[u8], derived: bool) -> Vec<&'static str> {
    // Seven body channel groups, each with a recorded and an extended list.
    static LISTS: [std::sync::OnceLock<Vec<&'static str>>; 14] =
        [const { std::sync::OnceLock::new() }; 14];
    let index = match channels {
        [1] => 0, [2] => 1, [3] => 2, [1, 2] => 3,
        [1, 3] => 4, [2, 3] => 5, [1, 2, 3] => 6,
        _ => return collect_finishes(channels, derived),
    };
    LISTS[2 * index + usize::from(derived)]
        .get_or_init(|| collect_finishes(channels, derived))
        .clone()
}

#[test]
fn finish_lists_keep_exact_choices_and_evidence() {
    for channels in [&[1][..], &[2], &[3], &[1, 2], &[1, 3], &[2, 3], &[1, 2, 3], &[], &[2, 1], &[3, 3]] {
        for derived in [true, false] {
            let expected = collect_finishes(channels, derived);
            assert_eq!(replacement_finishes(channels, derived), expected);
            assert_eq!(replacement_finishes(channels, derived), expected);
        }
    }
}

fn collect_finishes(channels: &[u8], derived: bool) -> Vec<&'static str> {
    if channels.is_empty(){return Vec::new();}
    catalogue().values().filter(|part|part.field==Field::Finish && part.channel==channels[0])
        .map(|part|part.selection)
        .filter(|key|evidence(channels,Field::Finish,key).is_some_and(|e|derived||e==Evidence::Recorded))
        .collect::<BTreeSet<_>>().into_iter().collect()
}
impl Panel {
    pub(super) fn finish_picker(
        ui: &mut egui::Ui,
        selected_group: &mut usize,
        enabled: bool,
        channels: &[u8],
        available: &[&'static str],
        choice: &mut Option<&'static str>,
        body: Option<[u8; 3]>,
    ) {
        let group = |name: &str| {
            if shop::named(name).is_some_and(|p| p.slot == shop::FINISH) { 0 }
            else if name.starts_with("ior_glit") { 1 }
            else if name.starts_with("bad_") { 2 }
            else { 3 }
        };
        if !available.iter().any(|key| group(key) == *selected_group) {
            *selected_group = available.first().map_or(0, |key|group(key));
        }
        ui.horizontal_wrapped(|ui| {
            for (index, title) in ["Shop finishes", "Glitter", "Spray, brush & rust", "Other vehicle finishes"].into_iter().enumerate() {
                if available.iter().any(|key|group(key)==index) {
                    ui.selectable_value(selected_group,index,title);
                }
            }
        });
        if *selected_group != 0 {
            ui.weak("Vehicle layers only. IOR numbers distinguish variants. Hover for factory examples.");
        }
        {
            let matches = |name: &str| group(name) == *selected_group;
            ui.add_space(5.);
            use crate::studio_ui::{paint_tile, paint_sample::{Sample, coat, finish}, tile_rows};
            let coat = coat(body);
            let keys: Vec<_> = available.iter().copied().filter(|key| matches(key)).collect();
            tile_rows(ui, &keys, 205., 4, |ui, &key, width| {
                let mark = evidence(channels, Field::Finish, key).unwrap().mark();
                let mut label = pretty(key);
                let sample = Sample::Paint(coat, finish(&label));
                if key == "colorshift" {
                    label.push_str(" · IOR 07");
                }
                label.push_str(mark);
                let selected = *choice == Some(key);
                let tile = ui.add_enabled_ui(enabled, |ui| paint_tile(ui, width, &label, "", "", sample, selected)).inner;
                if tile.on_hover_ui(|ui| {
                    let ids = channels.iter().filter_map(|&ch| component_id(ch, Field::Finish, key)).collect::<Vec<_>>();
                    let examples = stock::glass_sources()
                        .filter(|(_, _, parts)| !ids.is_empty() && ids.iter().all(|id| parts.contains(id)))
                        .map(|(_, title, _)| title).take(3).collect::<Vec<_>>();
                    ui.strong(&label);
                    if !examples.is_empty() {
                        ui.label(examples.join(" · "));
                    }
                    for &channel in channels {
                        if let Some(id) = component_id(channel, Field::Finish, key) {
                            ui.monospace(format!("{id:08X}   {}", catalogue()[&id].name));
                        }
                    }
                }).clicked() {
                    *choice = (!selected).then_some(key);
                }
            });
        }
    }

    pub(super) fn preview(&self, words: &[u32]) -> (u8,[Option<&'static str>; 3]) {
        if self.target == 0 {
            let coverage = self.coverage(words);
            if coverage.grouped {
                let ch = (1..=5u8).max_by_key(|ch| (
                    coverage.sites.iter().enumerate().filter(|(i,s)| self.layers.0[0][*i].is_some() && s.contains(ch)).count(),
                    coverage.sites[self.active].contains(ch),
                    coverage.sites.iter().filter(|s| s.contains(ch)).count(),
                    std::cmp::Reverse(*ch),
                )).unwrap();
                let layers = coverage.expand(self.layers.0[0], self.derived).unwrap_or_default();
                return (ch, layers.values(words,ch));
            }
        }
        let ch = self.target.max(1) as u8;
        (ch, self.layers.values(words, ch))
    }

    pub(super) fn has_pending(&self) -> bool {
        self.starter.is_some() || self.layers.pending() || self.trim.pending()
    }

    fn respray(
        &mut self,
        ui: &mut egui::Ui,
        enabled: bool,
        words: &[u32],
        shop_items: [Option<u32>; 2],
    ) -> Option<Operation> {
        let enabled = enabled || self.has_pending();
        let mut edit = None;
        let completing = self.starter.is_some();
        let header = egui::CollapsingHeader::new("Respray body").open(completing.then_some(true));
        #[cfg(feature = "ui-capture")]
        let header = header.default_open(matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(), Ok("Paint" | "Finishes" | "Matched paint" | "New colors" | "Paint channels")));
        header.show(ui, |ui| {
            #[cfg(feature="ui-capture")]
            if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Paint" | "Finishes" | "Matched paint" | "New colors" | "Paint channels")) {
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Matched paint") {
                    self.custom_sites=Some([0b0101, 0b1010, 0b0111]);
                    self.family[0]="Blue";
                }
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("New colors") { self.derived=true;self.family[0]="New"; }
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Finishes") { self.active=2; }
                if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Paint channels") {
                    self.target=2;
                    self.family[0]="Blue";
                }
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            self.choose_target(ui,words,enabled);
            let t=self.target;
            let mut coverage=self.coverage(words);
            if completing && t==0 {
                // Convert whole-body picks to explicit edits too. A layer fill
                // never adds a shop purchase or removes an existing item.
                coverage.grouped=true;
            } else if coverage.grouped && self.custom_sites.is_none() && !self.include_extra && [0,2].iter().any(|&i|coverage.sites[i]==BODY) {
                ui.add_enabled(!self.has_pending(),egui::Checkbox::new(&mut self.strict_body,"Only complete groups for shop sync"));
                if self.strict_body {
                    coverage.grouped=false;
                    for sites in &mut coverage.sites {if sites.as_slice()!=BODY {sites.clear();}}
                }
            }
            let whole=t==0 && !coverage.grouped;
            let sites=&coverage.sites;
            if coverage.grouped && self.custom_sites.is_none() {coverage.summary(ui);}
            let current=Field::ALL.map(|f| {
                let channels=&sites[f as usize];
                if channels.is_empty(){None}else{selected(words,channels,f)}
            });
            if current[self.active].is_none() {
                self.active=current.iter().position(Option::is_some).unwrap_or(0);
            }
            for (item, slot, field) in [(shop_items[0],shop::BODY,Field::Color),(shop_items[1],shop::FINISH,Field::Finish)] {
                if !whole { break; }
                let Some(product)=item.and_then(|id|shop::find(slot,id)) else { continue };
                let i=field as usize;
                let Some(parts)=&current[i] else {continue};
                let Some(key)=product.stem else {
                    ui.weak(format!("{} · Shop entry {} has no confirmed component name.",field.label(),product.name));
                    continue;
                };
                if parts.iter().all(|part|part.selection==key){continue;}
                ui.horizontal_wrapped(|ui|{
                    ui.label(format!("{} · Mounted {}  /  Shop {}",field.label(),current_label(parts),product.name));
                    match evidence(&sites[i], field,key) {
                        None => {ui.weak("Shop only");}
                        Some(level) if level!=Evidence::Recorded && !self.derived => {ui.weak("Derived paint off");}
                        Some(level) => {
                            if ui.add_enabled(enabled,egui::Button::new(format!("Use {}{}",product.name,level.mark()))).clicked(){
                                self.layers.0[t][i]=Some(key);
                                self.active=i;
                            }
                        }
                    }
                });
            }
            let available=std::array::from_fn::<_,3,_>(|i|{
                let mut list:Vec<_>=current[i].as_ref().map(|v|options(v,&sites[i],Field::ALL[i],self.derived).into_iter().collect()).unwrap_or_default();
                list.sort_by_cached_key(|s|pretty(s));
                list
            });
            use crate::studio_ui::{self, paint_sample::{Sample as Ball, coat, finish}};
            let rgb=|key:&str|crate::paint_palette::rgb(key);
            let paint=|i:usize|self.layers.0[t][i].or_else(||current[i].as_ref().map(|parts|parts[0].selection));
            let body_rgb=paint(0).and_then(rgb);
            let tiles=std::array::from_fn::<_,3,_>(|i|{
                let field=Field::ALL[i];
                let (title,mark)=match (&current[i],self.layers.0[t][i]) {
                    (None,_) if coverage.grouped && self.custom_sites.is_some() => ("No channels selected".to_owned(),""),
                    (None,_) => ("Unidentified".to_owned(),""),
                    (_,Some(key)) => (format!("{}{}",pretty(key),evidence(&sites[i],field,key).unwrap().mark()),"New"),
                    (Some(parts),None) => (current_label(parts),""),
                };
                let sample=if i==2 {Ball::Paint(coat(body_rgb),finish(&paint(2).map(pretty).unwrap_or_default()))}
                    else {let [r,g,b]=paint(i).and_then(rgb).unwrap_or([128;3]); Ball::Paint(egui::Color32::from_rgb(r,g,b),finish("Gloss"))};
                (i,title,mark,sample,format!("{} · {} choices",field.label(),available[i].len()))
            });
            studio_ui::tile_rows(ui,&tiles,205.,3,|ui,(i,title,mark,sample,detail),width|{
                let known=current[*i].is_some();
                let tile=ui.add_enabled_ui(known,|ui|studio_ui::paint_tile(ui,width,title,detail,mark,*sample,known && self.active==*i)).inner;
                if tile.on_disabled_hover_text(UNKNOWN).clicked(){self.active=*i;}
            });
            if let (Some(parts),Some(_))=(&current[self.active],self.layers.0[t][self.active])
                && ui.button(format!("Keep {}",current_label(parts))).on_hover_text("Leave this one as it is on the car.").clicked() {
                self.layers.0[t][self.active]=None;
            }
            if let Some(body) = self.layers.0[t][0]
                && let Some(highlights)=&current[1]
                && let next=(!highlights.iter().all(|p|p.selection==body)).then_some(body)
                && self.layers.0[t][1] != next
                && (next.is_none() || available[1].contains(&body))
                && ui.add_enabled(enabled, egui::Button::new("Match highlights"))
                    .on_hover_text("Use this color for highlights on the selected channels.").clicked() {
                self.layers.0[t][1]=next;
            }
            if whole { ui.checkbox(&mut self.sync,"Also match existing shop color and finish entries"); }
            let unmatched = whole && self.sync && self.layers.0[t][2].is_some_and(|key| shop::named(key).is_none_or(|p| p.slot != shop::FINISH));
            if unmatched {
                ui.colored_label(crate::studio_ui::PINK,"This finish has no matching shop item. Turn off shop matching or choose a shop finish.");
            }
            if whole && self.sync {
                ui.checkbox(&mut self.create,"Create missing shop entries for changed fields");
                if !self.create && ((self.layers.0[t][0].is_some() && shop_items[0].is_none()) || (self.layers.0[t][2].is_some() && shop_items[1].is_none())) {
                    ui.weak("A shop entry is missing or ambiguous. Only existing, unique entries can be matched.");
                }
            }
            let expanded=if coverage.grouped {coverage.expand(self.layers.0[0],self.derived)} else {Some(self.layers)};
            if expanded.is_some_and(|v| v.derived()) {
                ui.colored_label(crate::studio_ui::PINK,"Derived paint selected. Test an exported copy. The game may reset the color or finish.");
            }
            let mut refine=false;
            ui.horizontal_wrapped(|ui|{
                let button=if completing {"Add layers and apply paint"}else if coverage.grouped {"Apply listed channels"}else if whole {"Apply body respray"}else{"Apply paint channels"};
                if ui.add_enabled(enabled && self.layers.pending() && !unmatched && expanded.is_some(),crate::studio_ui::primary(button)).clicked(){
                    let staged=std::mem::take(&mut self.layers);
                    edit=Some(if let Some(fill)=self.starter.take() {
                        Operation::FillAndPaint(fill,expanded.unwrap())
                    }else if whole {match (self.sync,self.create) {
                        (true,true)=>Operation::LinkedWithNewRows(staged.0[0]),
                        (true,false)=>Operation::Linked(staged.0[0]),
                        _=>Operation::Respray(staged.0[0])
                    }}else{Operation::Layers(expanded.unwrap())});
                }
                if coverage.grouped && self.layers.pending() && expanded.is_some() {
                    refine=ui.button("Fine-tune individually").on_hover_text("Keep the preview and edit each channel separately before applying.").clicked();
                }
                if self.layers.pending() && ui.small_button("Reset respray").clicked(){self.layers=Layers::default();}
            });
            if refine && let Some(layers)=expanded {
                self.refine(layers);
                return;
            }
            ui.separator();
            let i=self.active;
            let channels=&sites[i];
            let choice=&mut self.layers.0[t][i];
            if current[i].is_none(){
                ui.weak(if coverage.grouped && self.custom_sites.is_some() {"Select at least one available field above."}else{UNKNOWN});
                return
            }
            if i==2{
                Self::finish_picker(ui,&mut self.finish_group,enabled,channels,&available[i],choice,body_rgb);
                return;
            }
            swatches::palette(ui,enabled,channels,Field::ALL[i],&available[i],choice,&mut self.search[i],&mut self.family[i],&mut self.pages[i],self.derived,None);
        });
        edit
    }
}


impl Panel {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        record: &Record,
        enabled: bool,
        roof_without_item: bool,
        shop_items: [Option<u32>; 2],
        garage: (&equipment::Overview,u64),
    ) -> Option<Operation> {
        let words = record.words();
        if !self.layers.pending() && self.starter.is_none() {
            let trim = self.trim.show(ui, &words, enabled, garage);
            if trim.is_some() || self.trim.pending() { return trim.map(Operation::Trim); }
        }
        let roof = mounted_roof(&words);
        if !words.iter().any(|id| catalogue().contains_key(id)) && roof.is_none() {
            return None;
        }
        let mut body_edit = None;
        let mut roof_edit = None;
        let mut add_factory_pair = false;
        let mut restore_finish=false;
        crate::studio_ui::accent_card(ui, crate::studio_ui::ICE, |ui| {
            ui.heading("Packed paint");
            #[cfg(feature="ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Layer studio") {
                if self.starter.is_none() && let Some(entry)=fill::choices(record).into_iter().next() {
                    entry.customize(self);
                    self.family[0]="Blue";
                }
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            if let Some(fill)=self.starter.clone() {
                let valid=garage.0.paint_unlinked(garage.1) && fill::choices(record).contains(&fill);
                if !valid {
                    ui.colored_label(crate::studio_ui::PINK,"Vehicle changed. Discard this preview and choose the car again.");
                } else {
                    fill.summary(ui);
                    ui.label("Only missing layers start selected. One Undo restores the previous paint.");
                    ui.weak("Unknown parts can override these layers in game. Try a spare copy.");
                }
                if ui.button("Discard layer preview").clicked() {
                    *self=Self::default();
                    return;
                }
                if !valid {return;}
                ui.add_enabled(!self.layers.pending(),egui::Checkbox::new(&mut self.derived,"Show derived colors and finishes · experimental"));
                body_edit=self.respray(ui,true,&fill.preview(),[None;2]);
                return;
            }
            if legacy_injection(record,&words){
                ui.colored_label(crate::studio_ui::PINK,"This ’73 Injection has two finish sets. An earlier VIce build could append the stock set.");
                ui.label("Remove the added Gloss / Gloss / Solid Metallic set to keep the original Rusted satin finish and Garnet Red paint.");
                restore_finish=ui.add_enabled(enabled && !self.has_pending(),egui::Button::new("Remove extra stock finish")).clicked();
            }
            ui.weak("Swatches are approximate. Unmarked choices use recorded components. Console appearance is unverified.");
            ui.add_enabled(
                !self.has_pending(),
                egui::Checkbox::new(
                    &mut self.derived,
                    "Show derived colors and finishes · experimental",
                ),
            );
            if self.derived {
                ui.colored_label(
                    crate::studio_ui::ICE,
                    "* Game data without a factory example     ** Derived from shop IDs only",
                );
                ui.weak("Derived choices use the game's naming pattern. A matching component may not exist. Try a spare manual save.");
            }
            if let Some(pair) = factory_pair(record, &words) {
                ui.label(format!(
                    "{} has no named color pair for paint channel {}.",
                    pair.variant, pair.channel
                ));
                add_factory_pair = ui.add_enabled(enabled, egui::Button::new(format!("Add factory paint channel {}", pair.channel)))
                .on_hover_text("Adds the standard model’s two color words. You can then edit paint channels 1–3 together.")
                .clicked();
            }
            body_edit = self.respray(ui, enabled, &words, shop_items);
            if body_edit.is_none() && !self.has_pending() {
                body_edit=fill::show(ui,record,enabled,garage.0.paint_unlinked(garage.1),self);
                if self.starter.is_some(){return;}
            }
            if word(&record.raw,20).is_some_and(|m| body::definitions(m).iter().any(|d|d.roof_color())) {
                ui.weak("More roof colors in Parts → Paint & finishes → Roof palette.");
            }
            if let (Some((_, current)), Some(model)) = (roof, word(&record.raw, 20))
                && roof_without_item
                && stock::recipe_has_word(model, current)
            {
                let choices: Vec<_> = ROOF_COLORS
                    .into_iter()
                    .filter(|(word, _)| *word != current && stock::recipe_has_word(model, *word))
                    .collect();
                if !choices.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Roof color");
                        ui.add_enabled_ui(enabled, |ui| {
                            ui.menu_button(roof_name(current).unwrap(), |ui| {
                                for (word, name) in choices {
                                    if ui.button(name).clicked() {
                                        roof_edit = Some(Operation::RoofColor(word));
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    });
                }
            }
        });
        if restore_finish {
            Some(Operation::RemoveExtraFinish)
        } else if add_factory_pair {
            Some(Operation::AddFactoryPair)
        } else {
            body_edit.or(roof_edit)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_paint_preserves_observation_boundary_and_reconstructs_words() {
        let rows: Vec<_> = shop::products()
            .iter()
            .filter(|p| p.slot == shop::BODY)
            .filter_map(|p| p.stem)
            .collect();
        assert_eq!(rows.len(), 250);
        let factory: BTreeSet<_> = stock::glass_sources().flat_map(|(_,_,ids)| ids).copied().collect();
        for (field, token) in [(Field::Color, "colour"), (Field::Specular, "specular")] {
            for &key in &rows {
                let mut words = vec![0xdeadbeef];
                for c in [3, 1, 2, 5, 4] {
                    words.push(game_hash(&format!("cmn_paint{c}_{token}_black")));
                }
                let before = words.clone();
                Edit {
                    channels: BODY,
                    field,
                    selection: key,
                }
                .replace(&mut words)
                .unwrap();
                for (at, c) in [(1, 3), (2, 1), (3, 2)] {
                    let suffix = if key == "dark_beechwood" { "dark_beechwood_brown" } else { key };
                    assert_eq!(words[at], game_hash(&format!("cmn_paint{c}_{token}_{suffix}")));
                    assert_eq!(
                        catalogue()[&words[at]].evidence == Evidence::Recorded,
                        factory.contains(&words[at])
                    );
                }
                assert_eq!(words[0], before[0]);
                assert_eq!(words[4..], before[4..]);
                assert!(
                    selected(&words, BODY, field)
                        .unwrap()
                        .iter()
                        .all(|p| p.selection == key)
                );
                assert!(crate::paint_palette::rgb(key).is_some());
            }
        }
        assert_eq!(evidence(BODY, Field::Finish, "pearl"), None);
        assert_eq!(
            evidence(BODY, Field::Color, "sea_green"),
            Some(Evidence::Recorded)
        );
        assert_eq!(
            evidence(BODY, Field::Color, "pure_violet"),
            Some(Evidence::Parallel)
        );
    }


    #[test]
    fn paint_evidence_requires_the_exact_published_channel_words() {
        for (model, spec, config, ids) in [
            (0xF8D48E7A, 0xF6CB23B8, 0x0C1EB74A, &[0x09C74FDC][..]),
            (0x32E37F93, 0xBEA7203B, 0xAA170E9C, &[0x4B777CAE, 0xE4C98211, 0x5FE0CDCE][..]),
            (0x1779BDF3, 0x3C77D337, 0xE6051E1A, &[0xAF6F6B80][..]),
            (0x44546439, 0xF210DC75, 0x564455CE, &[0xBA13F342][..]),
            (0x2EA68690, 0x44A336BF, 0x74D01722, &[0x70E70600][..]),
            (0x185E2FF3, 0x6646A552, 0x44AA1BA8, &[0xA08D75D3, 0x77ECBAE7][..]),
            (0x14D69010, 0xD38D6A75, 0xF5598F67, &[0xEC0EE645][..]),
            (0x39DD8BB8, 0x64C6564F, 0x74850508, &[0xB60C469A, 0x92029F55][..]),
            (0x0BBA2261, 0x6E011784, 0xB3F46357, &[0xFAE21AEF][..]),
            (0x0BBA2261, 0x6E011784, 0xB751A178, &[0x982B1AA5, 0x382F54AF, 0x8DFCF05C][..]),
            (0xD3BE5F0C, 0x05565162, 0x6C897088, &[0xA9EDBE2A, 0x45E7F020, 0x65C39FEA][..]),
        ] {
            let (_, _, _, native) = stock::native_trial_layouts()
                .find(|&(m, s, c, _)| (m, s, c) == (model, spec, config)).unwrap();
            assert!(stock::model_appearance(model).iter().any(|&(_, _, published)| {
                native.iter().copied().filter(|&word| !is_fixed_plate_id(word)).eq(published.iter().copied())
            }));
            for id in ids {
                assert!(native.contains(id));
                assert_eq!(catalogue()[id].evidence, Evidence::Recorded);
            }
        }

        for (field, key, flags) in [
            (Field::Color, "sea_green", [true, true, true, true, false]),
            (Field::Color, "tanker_pewter", [true, true, true, false, false]),
            (Field::Color, "pure_violet", [true, false, true, false, false]),
            (Field::Finish, "bad_rust_gloss", [true, true, true, false, false]),
            (Field::Finish, "bad_rust_satin", [true, true, true, false, false]),
            (Field::Finish, "bad_rust_matte", [true, true, true, true, true]),
            (Field::Finish, "bad_brush_gloss", [true, true, true, false, false]),
            (Field::Finish, "ior_04", [true, true, true, false, false]),
            (Field::Finish, "ior_05", [true, true, true, false, false]),
            (Field::Finish, "ior_glitl_00", [true, false, false, false, false]),
            (Field::Finish, "ior_glits_10", [true, false, false, false, false]),
        ] {
            for (channel, recorded) in (1..=5).zip(flags) {
                let word = component_id(channel, field, key).unwrap();
                let appears = stock::glass_sources().any(|(_, _, words)| words.contains(&word));
                assert_eq!(appears, recorded, "{key} · Paint {channel} · {word:08X}");
                assert_eq!(catalogue()[&word].evidence, if recorded { Evidence::Recorded } else { Evidence::Parallel });
            }
            let original = if field == Field::Finish { "gloss" } else { "black" };
            let words = [1, 2, 3].map(|channel| component_id(channel, field, original).unwrap());
            let mounted = selected(&words, BODY, field).unwrap();
            assert_eq!(options(&mounted, BODY, field, false).contains(key), flags[..3].iter().all(|&recorded| recorded));
            assert!(options(&mounted, BODY, field, true).contains(key));
        }
    }

    #[test]
    fn rust_finish_observations_and_channels() {
        for (key,ids) in [
            ("bad_rust_gloss",[0xe2c5bf64,0x4217c654,0xdc6edc87]),
            ("bad_rust_satin",[0xaf6f6b80,0xba13f342,0x70e70600]),
            ("bad_rust_matte",[0xa08d75d3,0x77ecbae7,0xec0ee645]),
        ] {
            for (ch,id) in (1..=3).zip(ids) {
                assert_eq!(component_id(ch,Field::Finish,key),Some(id));
                assert_eq!(game_hash(&format!("cmn_paint{ch}_type_{key}")),id);
            }
            assert_eq!(evidence(BODY,Field::Finish,key),Some(Evidence::Recorded));
        }
        for p in catalogue().values().filter(|p|p.field==Field::Finish && p.evidence==Evidence::Recorded) {
            if let Some((_,key))=p.name.split_once("_type_") {
                for ch in 1..=5 {
                    assert_eq!(component_id(ch,p.field,p.selection),Some(game_hash(&format!("cmn_paint{ch}_type_{key}"))));
                }
            }
        }
    }

    #[test]
    fn finish_variants_observed_components() {
        let mut count = 0;
        for (&id, part) in catalogue().iter().filter(|(_,p)|p.evidence==Evidence::Recorded) {
            let name = part.name.as_str();
            if !["_type_ior_glit", "_type_bad_spray", "_type_bad_brush"].iter().any(|s| name.contains(s)) { continue; }
            assert_eq!(game_hash(name), id);
            assert!(stock::glass_sources().any(|(_,_,parts)| parts.contains(&id)), "{name}");
            let part = &catalogue()[&id];
            assert_eq!(evidence(&[part.channel],Field::Finish,part.selection),Some(Evidence::Recorded));
            count += 1;
        }
        assert_eq!(count, 43);
        assert_eq!(evidence(BODY, Field::Finish, "bad_brush_gloss"), Some(Evidence::Recorded));
        for key in ["ior_glits_10", "ior_glitl_00"] {
            assert_eq!(evidence(BODY,Field::Finish,key),Some(Evidence::Parallel));
        }
    }

    #[cfg(feature = "private-comparison-tests")]
    #[test]
    fn finish_variants_across_recipes() {
        let mut count = 0;
        let mut available = 0;
        let mut observations = HashMap::new();
        for (label, record) in stock::paint_samples() {
            count += 1;
            let words = record.words();
            let mut sites = [None; 3];
            for (at, word) in words.iter().enumerate() {
                if let Some(p) = catalogue().get(word)
                    && p.field == Field::Finish && BODY.contains(&p.channel)
                {
                    assert!(sites[p.channel as usize - 1].replace(at).is_none(), "{label}");
                }
            }
            let [Some(i), Some(j), Some(k)] = sites else {
                let mut rejected = record.clone();
                assert!(Operation::Respray([None, None, Some("ior_00")]).apply(&mut rejected).is_err());
                assert_eq!(rejected.raw, record.raw);
                continue;
            };
            available += 1;
            let old = selected(&words, BODY, Field::Finish).unwrap();
            if old.iter().all(|p| p.selection == old[0].selection) {
                *observations.entry(old[0].selection).or_insert(0) += 1;
            }
            for key in ["ior_00","ior_03","ior_05","ior_06","colorshift","ior_09","factory_sandking","bad_spray_gloss","bad_rust_gloss","bad_rust_satin","bad_rust_matte","carbon",
                "bad_spray_satin","bad_spray_matte","bad_brush_matte","bad_brush_satin","bad_brush_gloss",
                "ior_glits_05","ior_glitm_05","ior_glitl_05","ior_glitl_00","ior_glits_10"] {
                let expected = match key {
                    "factory_sandking" => [0xbccc1690,0x6bb68583,0xb8c35e76],
                    "bad_spray_gloss" => [0xc925e032,0xc2f7b9f7,0xef776d46],
                    _ => [1,2,3].map(|channel| {
                        let suffix=if key=="colorshift" {"ior_07"} else {key};
                        game_hash(&format!("cmn_paint{channel}_type_{suffix}"))
                    }),
                };
                let mut wanted=record.raw.clone();
                for (site, id) in [i,j,k].into_iter().zip(expected) {
                    let start=42+4*site;
                    wanted[start..start+4].copy_from_slice(&id.to_le_bytes());
                }
                let mut test=record.clone();
                let changed=Operation::Respray([None,None,Some(key)]).apply(&mut test).unwrap();
                assert_eq!(changed, wanted!=record.raw);
                assert_eq!(test.raw,wanted,"{label}: {key}");
                assert!(selected(&test.words(),BODY,Field::Finish).unwrap().iter().all(|p| p.selection==key));
            }
        }
        assert_eq!(count,525);
        assert_eq!(available,513);
        for key in ["ior_00","ior_03","ior_06","colorshift","ior_09","factory_sandking","bad_spray_gloss",
                    "bad_spray_matte","bad_spray_satin","bad_brush_matte","bad_brush_satin",
                    "ior_glits_05","ior_glitm_05","ior_glitl_05"] {
            assert!(observations.contains_key(key),"{key}");
        }
        assert_eq!(evidence(BODY,Field::Finish,"ior_05"),Some(Evidence::Recorded));
        assert_eq!(evidence(&[1],Field::Finish,"ior_05"),Some(Evidence::Recorded));
        assert_eq!(evidence(BODY,Field::Finish,"ior_04"),Some(Evidence::Recorded));
    }

    #[test]
    fn supports_exact_paint_channels_and_rejects_duplicate_mounts() {
        let color = game_hash("cmn_paint1_colour_black");
        let specular = game_hash("cmn_paint1_specular_black");
        assert_eq!(
            catalogue()
                .values()
                .filter(|p| p.evidence == Evidence::Recorded)
                .count(),
            1867 + 47 + 1 + 3
        );
        assert_eq!(word_name(color), Some("cmn_paint1_colour_black"));
        assert_eq!(mounted(&[specular, color], 1, Field::Color).unwrap().0, 1);
        assert!(mounted(&[color, color], 1, Field::Color).is_none());
        assert!(mounted(&[specular], 1, Field::Color).is_none());
        let gloss = game_hash("cmn_paint1_type_gloss");
        let metallic = game_hash("cmn_paint1_type_metallic");
        let blue = game_hash("cmn_paint1_colour_spinnaker_blue");
        assert!(preserves_fields(
            &[color, gloss],
            &[blue, gloss],
            true,
            false
        ));
        assert!(!preserves_fields(
            &[color, gloss],
            &[blue, gloss],
            false,
            false
        ));
        assert!(!preserves_fields(
            &[color, gloss],
            &[color, metallic],
            true,
            false
        ));
    }

}

#[cfg(test)]
#[path = "garage_palette_acceptance.rs"]
mod palette_acceptance;

#[test]
fn numbered_highlights_have_native_factory_witnesses() {
    let mut words = BTreeSet::new();
    for raw in [
        include_str!("../assets/native-stock-configurations.json"),
        include_str!("../assets/factory-additions.json"),
    ] {
        let data: serde_json::Value = serde_json::from_str(raw).unwrap();
        for configs in data.get("extra").unwrap_or(&data).as_object().unwrap().values() {
            for config in configs.as_array().unwrap() {
                for word in config["parts"].as_array().unwrap() {
                    words.insert(u32::try_from(word.as_u64().unwrap()).unwrap());
                }
            }
        }
    }
    let mut distinct = BTreeSet::new();
    for (id, name) in numbered_highlights() {
        assert!(distinct.insert(id) && words.contains(&id), "{name}");
        assert_eq!(word_name(id), Some(name));
    }
    assert_eq!(distinct.len(), 90);
}
