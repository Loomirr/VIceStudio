//! Read-only views of saved vehicle equipment, including cars outside editable garage bays.
use super::*;
use paint::{ROOF_BLACK_ITEM, ROOF_BLACK_WORD, ROOF_COLOR_SLOT};
use std::collections::{BTreeMap, BTreeSet};

#[path = "garage_appearance_capture.rs"]
mod appearance_capture;
#[path = "garage_tint.rs"]
mod tint;
#[path = "garage_manufacturer.rs"]
mod manufacturer;
#[path = "garage_colorways.rs"]
mod colorways;
#[path = "garage_vehicle_components.rs"]
mod vehicle_components;
pub(super) use manufacturer::Panel as ManufacturerPanel;
pub(super) use manufacturer::TrimBrowser;
pub(super) use tint::Panel as TintPanel;
pub(super) use tint::paint_context;
use crate::respray_catalog as shop;
pub(super) use appearance_capture::sync_paint;

#[cfg(feature="ui-capture")]
pub(crate) fn preview_added_film(save:&mut Save)->Result<(),String>{
    let (inv,cars)=garage(save)?;
    let overview=Overview::read(save,&inv,&cars)?;
    let guid=cars.iter().find(|c|c.name=="growler").ok_or(LAYOUT)?.guid;
    tint::preview_added_film(save,overview.car(guid).ok_or(LAYOUT)?)
}

#[cfg(any(test,feature="ui-capture"))]
pub(crate) fn tuned_film_sample()->Vec<u8>{
    let mut save=Save::load(&compact_trial_sample()).unwrap();
    let (inv,cars)=garage(&save).unwrap();
    let ov=Overview::read(&save,&inv,&cars).unwrap();
    let car=cars.iter().find(|v|v.name=="dominator").unwrap();
    let v=ov.car(car.guid).unwrap();
    tint::Setup::for_car(v,0x57fdbaee).unwrap().apply(&mut save,v).unwrap();
    let current=|s:&Save| garage(s).unwrap().1.into_iter().find(|v|v.guid==car.guid).unwrap();
    for i in 0..UPGRADES.len(){
        let c=current(&save);
        if c.parts[i]!=Part::Conflict { apply(&mut save,&c,Change::Upgrade(i)).unwrap(); }
    }
    let c=current(&save);
    for (i,def) in body::definitions(c.model).iter().enumerate(){
        let c=current(&save);
        if c.body[i].locked || !matches!(def.label(),"Rims"|"Spoiler"|"Exhaust"){continue;}
        if let Some(&word)=def.options.iter().find(|&&id|!c.record.has_word(id)){
            apply(&mut save,&c,Change::Body(i,Some(word))).unwrap();
        }
    }
    save.bytes()
}

#[cfg(test)]
pub(crate) fn paid_glass_sample()->Vec<u8>{
    let mut save=Save::load(&profile_sample()).unwrap();
    let (inv,cars)=garage(&save).unwrap();
    let overview=Overview::read(&save,&inv,&cars).unwrap();
    let guid=cars.iter().find(|car|car.name=="penumbra").unwrap().guid;
    appearance_capture::edit_inventory_tint(&mut save,overview.car(guid).unwrap(),Some(0xd2517b29)).unwrap();
    save.bytes()
}

const LABELS: &[(&str, &str)] = &[
    ("engine", "Engine"),
    ("brakediscs", "Brake discs"),
    ("body_kit", "Body kit"),
    ("bonnet_catches", "Hood catches"),
    ("light_tint_front", "Headlight tint"),
    ("wheel_rim_size", "Wheel size"),
    ("tyre_presets", "Tyres"),
    ("tyres_sidewall_sticker", "Tyre lettering"),
    ("seats", "Seats"),
    ("steering", "Steering wheel"),
    ("interior_shifter_head", "Shifter"),
    ("plaques", "Interior plaque"),
    ("tracker", "Tracker"),
    ("kits", "Vehicle kit"),
    ("wear_bodywork", "Bodywork wear"),
    ("wear_engine", "Engine wear"),
    ("wear_interior", "Interior wear"),
    ("wear_wheels", "Wheel wear"),
    ("wear_tires", "Tyre wear"),
];

const APPEARANCE: &[(&str, &str)] = &[
    (colorways::RIM, "Wheel preset"),
    (colorways::CABIN, "Cabin preset"),
    (colorways::FINISH, "Wheel finish"),
    ("manufacturer_paint", "Body color"),
    ("manufacturer_paint_type", "Paint finish"),
    ("manufacturer_window_tints", "Window tint"),
    ("paynspray_paint", "Pay ’n’ Spray"),
    ("respray_chs_frame", "Chassis paint"),
    (ROOF_COLOR_SLOT, "Roof color"),
];

fn appearance_value(slot: &str, item: u32) -> String {
    if let Some(label) = colorways::item_label(slot,item) {
        return format!("{label} · {item:08X}");
    }
    if slot == ROOF_COLOR_SLOT && item != ROOF_BLACK_ITEM && let Some(label)=body::roof::item_name(item) {
        return format!("{label} · {item:08X}");
    }
    if let Some(p) = shop::find(slot, item) {
        return format!("{} · {item:08X}", p.name);
    }
    match (slot, item) {
        (ROOF_COLOR_SLOT, ROOF_BLACK_ITEM) => "Black 1 · catalogue ID 8BF38DE0".into(),
        _ => format!("Unknown selection · {item:08X}"),
    }
}

#[derive(PartialEq, Eq, Clone)]
struct Attached {
    slot: u32,
    item: u32,
    label: String,
    fields: BTreeMap<String, Value>,
}

struct Vehicle {
    engine_name: Option<&'static str>,
    guid: u64,
    model: Option<u32>,
    serial: u32,
    key: u32,
    title: String,
    reason: Option<String>,
    stored_paint: Option<paint::StoredCar>,
    raw: Option<Vec<u8>>,
    words: Vec<u32>,
    gear: Vec<String>,
    items: BTreeMap<u64, Attached>,
    appearance: BTreeMap<&'static str, Vec<u32>>,
    fields: BTreeMap<String, Value>,
}

impl Vehicle {
    fn appearance_editable(&self) -> bool {
        self.raw.is_some() && (self.reason.is_none() || self.stored_paint.is_some())
    }

    fn storage(&self) -> Option<&'static str> {
        self.stored_paint.as_ref().map(paint::StoredCar::location)
    }

    fn appearance_record<'a>(&'a self, parked: &'a [Car]) -> Option<&'a Record> {
        if !self.appearance_editable() {
            return None;
        }
        self.stored_paint
            .as_ref()
            .map(paint::StoredCar::record)
            .or_else(|| {
                parked
                    .iter()
                    .find(|car| {
                        car.guid == self.guid
                            && car.key == self.key
                            && Some(car.model) == self.model
                    })
                    .map(|car| &car.record)
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PackedBlock<'a> {
    flags: u32,
    payload: &'a [u8],
}

fn packed_blocks(raw: &[u8]) -> Option<BTreeMap<u32, PackedBlock<'_>>> {
    let count = word(raw, 38)? as usize;
    if count > 65535 {
        return None;
    }
    let mut offset = 42 + 4 * count;
    let mut blocks = BTreeMap::new();
    loop {
        let tag = word(raw, offset)?;
        let length = word(raw, offset + 4)? as usize;
        let flags = word(raw, offset + 8)?;
        let start = offset + 12;
        if tag == u32::MAX {
            return (start == raw.len() && flags == 0).then_some(blocks);
        }
        let end = start.checked_add(length)?;
        let payload = raw.get(start..end)?;
        if !(1..=9).contains(&tag) || blocks.insert(tag, PackedBlock { flags, payload }).is_some() {
            return None;
        }
        offset = end;
    }
}

fn packed(record: &Value, model: Option<u32>) -> Option<(Vec<u8>, Vec<u32>)> {
    let raw: Vec<_> = array(record, RAW)
        .ok()?
        .iter()
        .map(|v| u8::try_from(v.as_u64()?).ok())
        .collect::<Option<_>>()?;
    if word(&raw, 0)? as usize != raw.len()
        || word(&raw, 4)? != 0
        || word(&raw, 8)? != 10
        || word(&raw, 12)? != 1
        || model.is_none_or(|m| word(&raw, 20) != Some(m))
        || id(&record[CRC])? != crc32(&raw)
        || word(&raw, 26)? != 1
        || word(&raw, 34)? != 0
    {
        return None;
    }
    let n = word(&raw, 38)? as usize;
    if n > 65535 || word(&raw, 30)? as usize != 4 + 4 * n {
        return None;
    }
    packed_blocks(&raw)?;
    let words = (0..n)
        .map(|i| word(&raw, 42 + 4 * i))
        .collect::<Option<_>>()?;
    Some((raw, words))
}

#[derive(Default)]
pub(super) struct Overview {
    vehicles: Vec<Vehicle>,
    unlinked: Vec<String>,
    error: Option<String>,
}
impl Overview {
    pub(super) fn read(save: &Save, inv: &Inventory, cars: &[Car]) -> Result<Self, String> {
        let root = save.section_json(VEH)?;
        let records = root
            .pointer(RECORDS)
            .and_then(Value::as_array)
            .ok_or(LAYOUT)?;
        let cols = save.section_json(INV)?;
        let owner = cols.pointer(&format!("{INVENTORIES}/0")).ok_or(LAYOUT)?;
        let cols = &owner[LISTS[1]];
        let mut result = vec![];
        let mut rows: Vec<_> = inv.rows.values().filter(|r| r.list == 1).collect();
        rows.sort_by_key(|r| r.pos);
        for row in rows {
            let key = inv.car_keys[row.pos];
            let edit = cars.iter().find(|c| c.guid == row.guid);
            let model = models().get(&row.item).copied();
            let hashes: Vec<_> = records
                .iter()
                .filter(|r| id(&r[REC_ID]) == Some(key))
                .collect();
            let linked = key != 0 && inv.keys.get(&key) == Some(&1) && hashes.len() == 1;
            // A second inventory identity can describe the same vehicle. Only
            // use it for display after validating its uniquely linked record.
            let alternate = if model.is_none() && linked {
                stock::native_equipment_identity(row.item, hashes[0])
            } else {
                None
            };
            let model = model.or(alternate);
            let stored_paint = (edit.is_none() && linked)
                .then(|| paint::StoredCar::read(inv, row, cols, records))
                .flatten();
            // A stored record has already passed its location-specific header,
            // model, serial, base spec, part count, block and checksum checks.
            let data = if let Some(stored) = &stored_paint {
                let record = stored.record();
                Some((record.raw.clone(), record.words()))
            } else if linked {
                packed(hashes[0], model.map(|m| m.0))
            } else {
                None
            };
            let reason = if edit.is_some() {
                None
            } else {
                Some(
                    if stored_paint.is_some() {
                        "This linked vehicle supports model-specific parts, packed paint, tint selections and appearance captures."
                    } else if key == 0 && hashes.is_empty() && row.item == 0x8c1c772f
                        && row.slot == 0x8963c745 && inv.rows.get(&row.parent)
                            .is_some_and(|p| (p.item,p.slot,p.list)==(0xab5bbf65,0x6b5ed08c,0)) {
                        "This edition entry has no saved car parts yet. Check a later save after collecting and parking the Buggy."
                    } else if key == 0 || hashes.is_empty() {
                        "No linked vehicle record."
                    } else if hashes.len() != 1 || inv.keys.get(&key) != Some(&1) {
                        "Save key is shared or ambiguous."
                    } else if alternate.is_some() {
                        "Recognized by the game’s base inventory item. Equipment is read-only for this variant."
                    } else if model.is_none() {
                        "Unknown vehicle model."
                    } else if data.is_none() {
                        "Unrecognized record layout, model or checksum."
                    } else {
                        "Outside an editable garage bay or using another record layout."
                    }
                    .to_owned(),
                )
            };
            let (raw, words) = data.map(|(r, w)| (Some(r), w)).unwrap_or_default();
            let mut gear = vec![];
            let mut labels = HashMap::new();
            let mounts = model.map(|(_, name)| super::mounts::Classifier::new(name));
            if let Some((mh, name)) = model {
                let slot = |suffix: &str| game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
                for (suffix, title) in LABELS.iter().chain(APPEARANCE) {
                    labels.insert(slot(suffix), title.to_string());
                }
                labels.insert(game_hash("slotid_trunk"), "Trunk".into());
                for (title, suffix, item, word) in UPGRADES {
                    let id = slot(suffix);
                    labels.insert(id, title.into());
                    let installed = words.contains(&word);
                    let linked = inv
                        .rows
                        .values()
                        .any(|c| c.parent == row.guid && c.slot == id && c.item == item);
                    if installed || linked {
                        let via = match (installed, linked) {
                            (true, true) => "record + inventory",
                            (true, false) => "record only",
                            _ => "inventory only",
                        };
                        gear.push(format!("{title} · {via}"));
                    }
                }
                for def in body::definitions(mh) {
                    let id = slot(def.suffix());
                    labels.insert(id, def.label().into());
                    let recorded: Vec<_> = words
                        .iter()
                        .copied()
                        .filter(|&w| def.accepts_saved(w))
                        .collect();
                    let attached: Vec<_> = inv
                        .rows
                        .values()
                        .filter(|c| c.parent == row.guid && c.slot == id)
                        .collect();
                    let via = match (recorded.as_slice(), attached.as_slice()) {
                        ([], []) => continue,
                        ([], [_]) => "inventory only",
                        ([_], []) => "record only",
                        ([w], [r]) if body::shop_item(*w) == Some(r.item) => "record + inventory",
                        _ => "inspect conflicting evidence",
                    };
                    let via = if recorded.len() == 1 && def.observed_structural(recorded[0])
                        && !def.options.contains(&recorded[0])
                        && observed::product(recorded[0]).is_some_and(|product| product.2 != mh)
                    {
                        format!("{via} · receiving model unverified")
                    } else {
                        via.to_owned()
                    };
                    let options = recorded
                        .iter()
                        .map(|&w| def.option_label(Some(w)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    gear.push(if options.is_empty() {
                        format!("{} · {via}", def.label())
                    } else {
                        format!("{} · {options} · {via}", def.label())
                    });
                }
                for (suffix, title) in LABELS {
                    if body::definitions(mh).iter().any(|d|d.suffix()==*suffix) {continue;}
                    if inv
                        .rows
                        .values()
                        .any(|c| c.parent == row.guid && c.slot == slot(suffix))
                    {
                        gear.push(format!("{title} · inventory slot"));
                    }
                }
            }
            let items = inv
                .rows
                .values()
                .filter(|c| c.parent == row.guid)
                .map(|c| {
                    let list = &owner[LISTS[c.list]];
                    let fields = list
                        .as_object()
                        .ok_or(LAYOUT)?
                        .keys()
                        .map(|k| Ok((k.to_owned(), array(list, k)?[c.pos].clone())))
                        .collect::<Result<_, String>>()?;
                    Ok((
                        c.guid,
                        Attached {
                            slot: c.slot,
                            item: c.item,
                            fields,
                            label: if c.list == 0 {
                                labels
                                    .get(&c.slot)
                                    .cloned()
                                    .or_else(|| {
                                        mounts
                                            .as_ref()
                                            .and_then(|m| m.classify(c.item, c.slot))
                                    })
                                    .unwrap_or_else(|| {
                                        "Unmapped slot · protected from replacement".into()
                                    })
                            } else {
                                "Personal inventory · protected from replacement".into()
                            },
                        },
                    ))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()?;
            let mut appearance = BTreeMap::new();
            if let Some((_, name)) = model {
                for &(suffix, _) in APPEARANCE {
                    let hash = game_hash(&format!("slotid_vmod_{name}_base_{suffix}"));
                    let entries = items
                        .iter()
                        .filter(|(guid, item)| item.slot == hash && inv.rows[guid].list == 0)
                        .map(|(_, item)| item.item);
                    appearance.insert(suffix, entries.collect());
                }
            }
            let title = model
                .map(|(m, n)| {
                    catalog::item_name("Vehicles", &format!("{m:08x}"), "")
                        .unwrap_or_else(|| n.into())
                })
                .unwrap_or_else(|| format!("Unknown vehicle {:08X}", row.item));
            let fields = cols
                .as_object()
                .ok_or(LAYOUT)?
                .keys()
                .map(|k| Ok((k.clone(), array(cols, k)?[row.pos].clone())))
                .collect::<Result<_, String>>()?;
            result.push(Vehicle {
                engine_name: model.map(|m| m.1),
                guid: row.guid,
                model: model.map(|m| m.0),
                serial: id(&array(cols, VEHICLE_SERIAL)?[row.pos]).ok_or(LAYOUT)?,
                key,
                title,
                reason,
                stored_paint,
                raw,
                words,
                gear,
                items,
                appearance,
                fields,
            });
        }
        let unlinked = records
            .iter()
            .filter(|r| !id(&r[REC_ID]).is_some_and(|k| inv.keys.contains_key(&k)))
            .map(|r| {
                let key = id(&r[REC_ID])
                    .map(|k| format!("{k:08X}"))
                    .unwrap_or_else(|| "unrecognized".into());
                let mh = array(r, RAW)
                    .ok()
                    .and_then(|a| a.get(20..24))
                    .and_then(|b| {
                        let u: Vec<_> = b
                            .iter()
                            .map(|x| u8::try_from(x.as_u64()?).ok())
                            .collect::<Option<_>>()?;
                        Some(u32::from_le_bytes(u.try_into().ok()?))
                    });
                let name = mh
                    .and_then(|m| catalog::item_name("Vehicles", &format!("{m:08x}"), ""))
                    .unwrap_or_else(|| "Unidentified model".into());
                format!("{name} · record {key}")
            })
            .collect();
        Ok(Self {
            vehicles: result,
            unlinked,
            error: None,
        })
    }
    fn car(&self, g: u64) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.guid == g)
    }
    pub(super) fn unavailable(error: String) -> Self {
        Self {
            error: Some(error),
            ..Default::default()
        }
    }
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub(super) fn contains(&self, g: u64) -> bool {
        self.car(g).is_some()
    }
    pub(super) fn has_unlinked(&self) -> bool {
        !self.unlinked.is_empty() || self.vehicles.iter().any(|vehicle| vehicle.reason.is_some())
    }
    pub(super) fn first(&self) -> Option<u64> {
        self.vehicles.first().map(|v| v.guid)
    }
    pub(super) fn title(&self, g: u64) -> Option<String> {
        self.car(g).map(|v| v.title.clone())
    }

    pub(super) fn stored_location(&self, g: u64) -> Option<&'static str> {
        self.stored_car(g).map(paint::StoredCar::location)
    }

    #[cfg(feature="ui-capture")]
    pub(super) fn edition_preview(&self) -> Option<u64> {
        self.vehicles.iter().find(|v|v.storage()==Some("GTA+ edition")).map(|v|v.guid)
    }

    /// Cars kept outside a garage that have damage or dirt.
    pub(super) fn worn(&self) -> impl Iterator<Item = u64> {
        self.vehicles.iter().filter(|v| {
            v.stored_paint.as_ref().is_some_and(|car| {
                condition::Condition::read(&car.record().raw).is_some_and(|c| !c.spotless())
            })
        }).map(|v| v.guid)
    }

    pub(super) fn stored_car(&self, g: u64) -> Option<&paint::StoredCar> {
        self.car(g)?.stored_paint.as_ref()
    }

    pub(super) fn paint_unlinked(&self, guid:u64) -> bool {
        self.car(guid).is_some_and(|car|[shop::BODY,shop::FINISH,shop::BASIC].iter()
            .all(|slot|car.appearance.get(slot).is_some_and(Vec::is_empty)))
    }

    pub(super) fn shop_paint(&self, guid: u64) -> [Option<u32>; 2] {
        [shop::BODY, shop::FINISH].map(|slot| {
            let [item] = self.car(guid)?.appearance.get(slot)?.as_slice() else { return None };
            Some(*item)
        })
    }

    pub(super) fn show_stored_paint(
        &self,
        ui: &mut egui::Ui,
        save: &mut Save,
        g: u64,
        enabled: bool,
        panel: &mut paint::Panel,
    ) -> Option<Result<bool, String>> {
        self.car(g)?.stored_paint.as_ref()?.show(
            ui,
            save,
            enabled,
            panel,
            self.roof_without_item(g),
            self.shop_paint(g),
            self,
        )
    }

    pub(super) fn roof_without_item(&self, guid: u64) -> bool {
        self.car(guid)
            .and_then(|car| car.appearance.get(ROOF_COLOR_SLOT))
            .is_some_and(Vec::is_empty)
    }
    pub(super) fn inventory_cards(
        &self,
        selected: Option<u64>,
    ) -> impl Iterator<Item = crate::ocean::Card<'_>> {
        self.vehicles
            .iter()
            .filter(|v| v.reason.is_some())
            .map(move |v| crate::ocean::Card {
                id: v.guid,
                title: &v.title,
                image: v.model,
                selected: selected == Some(v.guid),
                repair: v.stored_paint.as_ref().is_some_and(|car| {
                    condition::Condition::read(&car.record().raw).is_some_and(|c| !c.spotless())
                }),
                detail: v.stored_paint.as_ref().map_or_else(
                    || "Inspect only".into(),
                    |car| format!("{} · {}", car.record().plate(), car.location()),
                ),
            })
    }

    pub(super) fn stored_choices(
        &self,
        ui: &mut egui::Ui,
        selected: &mut Option<u64>,
        search: Option<&str>,
    ) {
        let read_only: Vec<_> = self
            .vehicles
            .iter()
            .filter(|v| v.reason.is_some())
            .collect();
        if !read_only.is_empty() && search.is_none() {
            ui.separator();
            ui.weak("Other saved vehicles");
        }
        let mut count = 0;
        for v in read_only {
            let detail = v.stored_paint.as_ref().map_or_else(
                || if v.key==0 { "No linked record".to_owned() } else { format!("Inspect only · {:08X}", v.key) },
                |car| format!("{} · {}", car.record().plate(), car.location()),
            );
            let label = format!("{} · {detail}", v.title);
            if search.is_some_and(|query| !label.to_lowercase().contains(query)) {
                continue;
            }
            count += 1;
            if search.is_some() {
                let photo=v.model.and_then(|m|catalog::vehicle_texture(ui.ctx(),&format!("{m:08x}")));
                if ui.allocate_ui_with_layout(egui::vec2(220.,52.), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(220.);
                    crate::studio_ui::record_row_with_photo(ui,&v.title,&detail,crate::studio_ui::Icon::Car,
                        *selected==Some(v.guid),photo.as_ref())
                }).inner.clicked() {
                    *selected=Some(v.guid);
                }
            } else {
                ui.selectable_value(selected, Some(v.guid), label);
            }
        }
        if count == 0 && search.is_some_and(|query| !query.is_empty()) {
            ui.weak("No matching stored vehicles.");
        }
        if search.is_none_or(str::is_empty) {
            self.show_unlinked(ui);
        }
    }
    pub(super) fn show_unlinked(&self, ui: &mut egui::Ui) {
        if !self.unlinked.is_empty() {
            ui.collapsing(
                format!("{} unlinked vehicle records", self.unlinked.len()),
                |ui| {
                    for entry in &self.unlinked {
                        ui.weak(entry);
                    }
                },
            );
        }
    }
    pub(super) fn show(&self, ui: &mut egui::Ui, g: u64) {
        let Some(v) = self.car(g) else {
            return;
        };
        if let Some(stored) = &v.stored_paint {
            ui.horizontal_wrapped(|ui|{
                ui.label(egui::RichText::new(&v.title).font(crate::studio_ui::display(22.)));
                ui.colored_label(crate::studio_ui::ICE,stored.record().plate());
                ui.weak(stored.location());
            });
        } else if let Some(reason) = &v.reason {
            ui.heading(&v.title);
            ui.weak(reason);
        }
        self.show_appearance(ui, g);
        ui.push_id(("garage-equipment", g), |ui| {
            ui.collapsing(format!("Saved equipment  ·  {} entries",v.gear.len()), |ui| {
                let id = ui.id().with("equipment-search");
                let (mut tab,mut query,mut page)=ui.data(|d|d.get_temp::<(usize,String,usize)>(id)).unwrap_or_default();
                ui.horizontal_wrapped(|ui|{
                    for (index,name) in ["Equipment","Inventory","Part IDs","Component values"].into_iter().enumerate() {
                        if ui.selectable_value(&mut tab,index,name).changed(){page=0;}
                    }
                    if ui.add(egui::TextEdit::singleline(&mut query).desired_width(185.).hint_text("Find a part or ID…")).changed(){page=0;}
                    if !query.is_empty() && ui.button("Clear").clicked(){query.clear(); page=0;}
                });
                let needle=query.trim().to_lowercase();
                let rows:Vec<(String,String)> = match tab {
                    1 => v.items.values().map(|a| {
                        // Keep the comparison labels and replacement rules independent of
                        // this model-specific annotation in the inventory viewer.
                        let name=super::mounts::attached_item_name(a.item);
                        let mut label=name.map_or_else(||a.label.clone(),|n|format!("{} · {n}",a.label));
                        if let Some(detail) = v.engine_name.and_then(|m| stock::fitted_label(m, a.item, a.slot))
                            && !label.to_lowercase().contains(&detail.to_lowercase())
                        {
                            label = format!("{detail} · {label}");
                        }
                        (label, format!("Item {:08X} · slot {:08X}",a.item,a.slot))
                    }).collect(),
                    2 => v.words.iter().copied().map(part_id_row).collect(),
                    3 => match v.raw.as_deref().and_then(packed_blocks) {
                        Some(blocks) => match blocks.get(&8) {
                            Some(block) => {
                                ui.weak("Read only · Component ID, saved value and raw bits. The units are unknown.");
                                match vehicle_components::rows(block.payload) {
                                    Some(rows) if rows.len() == 0 => {
                                        ui.weak("Block 8 contains no entries.");
                                        Vec::new()
                                    }
                                    Some(rows) => rows.collect(),
                                    None => {
                                        ui.weak("Block 8 length does not match its entry count.");
                                        Vec::new()
                                    }
                                }
                            }
                            None => {
                                ui.weak("This vehicle has no packed block 8.");
                                Vec::new()
                            }
                        },
                        None => {
                            ui.weak("No verified packed vehicle record.");
                            Vec::new()
                        }
                    },
                    _ => v.gear.iter().map(|line|{
                        let (title,details)=line.split_once(" · ").unwrap_or((line.as_str(),""));
                        (title.to_owned(),details.to_owned())
                    }).collect(),
                };
                let matches:Vec<_>=rows.iter().filter(|(name,detail)|needle.is_empty()
                    || name.to_lowercase().contains(&needle)||detail.to_lowercase().contains(&needle)).collect();
                const PAGE:usize=7;
                let pages=matches.len().div_ceil(PAGE).max(1);
                page=page.min(pages-1);
                ui.horizontal_wrapped(|ui|{
                    ui.weak(format!("{} of {}", matches.len(),rows.len()));
                    if pages>1{
                        if ui.add_enabled(page>0,egui::Button::new("Previous")).clicked(){page-=1;}
                        ui.label(format!("{} / {pages}",page+1));
                        if ui.add_enabled(page+1<pages,egui::Button::new("Next")).clicked(){page+=1;}
                    }
                });
                if matches.is_empty() && !(tab==3 && rows.is_empty()){
                    ui.weak(if !rows.is_empty(){"No matches in this tab."}else if tab==2 && v.raw.is_none(){"No verified parts record."}else{"No entries in this tab."});
                }
                for (title,details) in matches.into_iter().skip(page*PAGE).take(PAGE) {
                    ui.separator();
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(crate::studio_ui::ICE,title);
                        if tab==0 {ui.label(details);} else {ui.monospace(details);}
                    });
                }
                ui.data_mut(|d|d.insert_temp(id,(tab,query,page)));
            });
        });
    }

    pub(super) fn show_appearance(&self, ui: &mut egui::Ui, g: u64) {
        let Some(v) = self.car(g).filter(|v| !v.appearance.is_empty()) else {
            return;
        };
        crate::studio_ui::surface(13).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if v.appearance_editable() {
                manufacturer::fitted_summary(ui,&v.words);
            }
            ui.push_id(("mounts", g), |ui| ui.collapsing("Paint & tint records",|ui| {
            for &(slot, title) in APPEARANCE {
                let values = &v.appearance[slot];
                let packed: Vec<_> = match slot {
                    colorways::RIM | colorways::CABIN | colorways::FINISH => v.words.iter().filter_map(|&word|
                        colorways::word_label(slot,word).map(|name|(word,name))).collect(),
                    ROOF_COLOR_SLOT => v.words.iter().filter_map(|&word| paint::roof_name(word).map(|name| (word, name))).collect(),
                    "respray_chs_frame" => v.words.iter().filter(|&&word| word == paint::CHASSIS_PAINT_WORD).map(|&word| (word, "Paint 1")).collect(),
                    shop::TINT | shop::BODY | shop::FINISH => v.words.iter().filter_map(|&word| {
                        shop::mounted_product(word).filter(|p| p.slot == slot).map(|p|(word,p.name))
                    }).collect(),
                    _ => Vec::new(),
                };
                if values.is_empty() && packed.is_empty() && matches!(slot, "paynspray_paint" | "respray_chs_frame" | ROOF_COLOR_SLOT | colorways::RIM | colorways::CABIN | colorways::FINISH) {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(title);
                    for (word, name) in &packed {
                        ui.label(format!("{name} · packed part {word:08X}"));
                    }
                    match values.as_slice() {
                        [] if packed.is_empty() => { ui.weak("No separate inventory entry"); }
                        [] => {}
                        [value] => { ui.label(appearance_value(slot, *value)); }
                        _ => { ui.weak("Multiple inventory entries"); }
                    }
                });
            }
            ui.weak("Shop purchases can differ from the fitted paint and glass.");
            }));
        });
    }

    pub(super) fn has_paint_studio(&self, guid:u64) -> bool {
        self.car(guid).is_some_and(|v| v.appearance_editable() && v.model.is_some())
    }

    pub(super) fn show_tint_picker(
        &self,
        ui: &mut egui::Ui,
        save: &mut Save,
        guid: u64,
        enabled: bool,
        panel: &mut TintPanel,
        task: Option<crate::garage::PaintTask>,
    ) -> Option<Result<(), String>> {
        let view = self
            .car(guid)
            .filter(|vehicle| vehicle.appearance_editable())?;
        let current = view.appearance.get(appearance_capture::TINT)?;
        if task != Some(crate::garage::PaintTask::Records) && let Some(result) = ui.push_id(("packed-glass",guid), |ui| panel.show(ui, save, view, self, enabled, task.is_some())).inner {
            return Some(result);
        }
        if panel.has_pending() || task == Some(crate::garage::PaintTask::Glass) {
            return None;
        }
        let mut options = appearance_capture::tint_options(view, self);
        for item in current {
            options.remove(item);
        }
        if (options.is_empty() && current.is_empty()) || current.len() > 1 {
            return None;
        }
        let mut picked = None;
        ui.collapsing("Tint purchase", |ui| {
            ui.weak("Changes the shop record only. Choose Window tint to edit the glass.");
            ui.horizontal_wrapped(|ui|{
                for (item,source) in options{
                    let label=shop::find(shop::TINT,item).map_or_else(||format!("{item:08X}"),|p|p.name.to_owned());
                    if ui.add_enabled(enabled,egui::Button::new(label)).on_hover_text(format!("{source} · {item:08X}")).clicked(){picked=Some(Some(item));}
                }
            });
            if !current.is_empty()
                && ui.add_enabled(enabled, egui::Button::new("Clear saved tint selection")).clicked()
            {
                picked = Some(None);
            }
        });
        if let Some(item) = picked {
            return Some(appearance_capture::edit_inventory_tint(save, view, item));
        }
        let mut shop_change = None;
        ui.collapsing("Shop selections only   /   250 colors · 40 finishes · 5 basic",|ui|{
            ui.label("These edit the inventory entry only. The saved body may still look different. Use Packed paint for mounted channels. Shop availability varies.");
            let key=ui.make_persistent_id(("shop-query",guid));
            let mut filter=ui.data_mut(|d|d.get_temp::<String>(key)).unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search name or ID")).changed(){ui.data_mut(|d|d.insert_temp(key,filter.clone()))}
            let q=filter.trim().to_lowercase();
            ui.collapsing("Indexed shop colors  ·  8 palettes", |ui| {
                ui.weak("Each row is a group of eight shop IDs. Model recommendations are unknown. Choosing a swatch changes only the shop entry.");
                for (i,group) in shop::indexed_colors().iter().enumerate() {
                    let visible:Vec<_>=group.iter().filter(|p|q.is_empty() || format!("{} {:08x}",p.name,p.id).to_lowercase().contains(&q)).collect();
                    if visible.is_empty() {continue;}
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{:02}",i+1));
                        for p in visible {
                            let color=egui::Color32::from_rgb(p.rgb[0],p.rgb[1],p.rgb[2]);
                            let selected = view.appearance[shop::BODY].contains(&p.id);
                            let border=if selected {egui::Stroke::new(2.,crate::studio_ui::PINK)}else{egui::Stroke::new(1.,egui::Color32::GRAY)};
                            let chip=egui::Button::new("").fill(color).stroke(border).min_size(egui::vec2(34.,26.));
                            if ui.add_enabled(enabled&&!selected,chip).on_hover_text(format!("{} · {:08X} · shop only",p.name,p.id)).clicked(){shop_change=Some((shop::BODY,p.id));}
                        }
                    });
                }
            });
            for (slot,label) in [(shop::FINISH,"Paint finish"),(shop::BASIC,"Pay ’n’ Spray"),(shop::BODY,"Body color")]{
                ui.push_id(slot,|ui|{
                    let current=&view.appearance[slot];
                    ui.strong(label);
                    let mut render=|ui:&mut egui::Ui,family:&str|{
                        ui.horizontal_wrapped(|ui|{
                            for p in shop::products().iter().filter(|p|p.slot==slot && p.family==family && (q.is_empty()||format!("{} {:08x}",p.name,p.id).to_lowercase().contains(&q))){
                                let text=if slot==shop::BODY && p.stem.is_none(){format!("{} · {:08X}",p.name,p.id)}else{p.name.to_owned()};
                                let active=current.contains(&p.id);
                                let b=egui::Button::new(text).selected(active);
                                if ui.add_enabled(enabled && !active,b).on_hover_text(format!("{} · {:08X} · shop entry only",p.name,p.id)).clicked(){shop_change=Some((slot,p.id));}
                            }
                        });
                    };
                    if slot==shop::BODY{
                        for family in shop::FAMILIES{
                            egui::CollapsingHeader::new(family).id_salt((family,!q.is_empty())).default_open(!q.is_empty()).show(ui,|ui|render(ui,family));
                        }
                    }else{render(ui,"-");}
                });
            }
        });
        shop_change
            .map(|(slot, item)| appearance_capture::edit_selection(save, view, slot, Some(item)))
    }

    pub(super) fn show_preset_import(
        &self,
        ui: &mut egui::Ui,
        save: &mut Save,
        guid: u64,
        enabled: bool,
    ) -> Option<Result<(), String>> {
        let view = self
            .car(guid)
            .filter(|vehicle| vehicle.appearance_editable())?;
        let clicked = ui
            .add_enabled(enabled, egui::Button::new("Apply appearance preset…"))
            .clicked();
        if !clicked {
            return None;
        }
        let path = rfd::FileDialog::new()
            .set_title("Open a captured appearance preset")
            .add_filter("VIce appearance preset", &["json"])
            .pick_file()?;
        Some((|| {
            let preset = appearance_capture::Preset::read(&path)?;
            let (_, parked) = garage(save)?;
            let record = view.appearance_record(&parked).ok_or(LAYOUT)?;
            preset.for_vehicle(view, record)?.write(save)
        })())
    }
}

fn part_id_row(word: u32) -> (String, String) {
    let name = record_word_name(word);
    let details = match body::saved_slot_label(word) {
        Some(slot) if slot != name => format!("{slot} · {word:08X}"),
        _ => format!("{word:08X}"),
    };
    (name.to_owned(), details)
}

pub(super) fn record_word_name(word: u32) -> &'static str {
    if let Some(p)=colorways::label(word){return p;}
    if let Some(product)=shop::mounted_product(word) { return product.name; }
    if let Some(label)=tint::channel_name(word) { return label; }
    if is_fixed_plate_id(word) {
        return "Fixed license plate";
    }
    paint::word_name(word)
        .or_else(|| body::word_name(word))
        .or_else(|| tracker::word_label(word))
        .or_else(|| super::mounts::record_word_name(word))
        .or_else(|| body::saved_slot_label(word))
        .unwrap_or("Unresolved ID")
}

fn plate(blocks: &BTreeMap<u32, PackedBlock<'_>>) -> Option<String> {
    let field = blocks.get(&7)?.payload;
    (field.len() == 8).then(|| String::from_utf8_lossy(field).into_owned())
}
fn column_label(k: &str) -> &str {
    match k {
        GUID => "Vehicle ID",
        PARENT => "Parent index",
        ITEM => "Item",
        SLOT => "Placement",
        QTY => "Quantity",
        FLAG => "Equipped",
        KEY => "Record key",
        "$0x3ac987de" => "Impound",
        "$0xc63eb2eb" => "Parking",
        "$0x851442d9" => "Serial",
        "$0x28ce0fff" => "Vehicle flags",
        "$0xfb1eff6a" => "Registered owner",
        "$0xb4ca9f4d" => "Property",
        "$0xa0481ea1" => "Repair",
        "$0xcba9e511" => "Preset",
        "$0x6a775761" => "Radio",
        _ => k,
    }
}
fn changes(left: &Vehicle, other: &Overview) -> Result<(String, Vec<String>), String> {
    let right=other.car(left.guid).ok_or("The same inventory vehicle ID is absent in the comparison slot. A same-model car cannot identify this vehicle.")?;
    if left.model.is_none()
        || left.model != right.model
        || left.serial != right.serial
        || (left.serial == 0 && (left.key == 0 || left.key != right.key))
    {
        return Err("The vehicle ID exists but its model or serial differs, or it has no stable serial or record key.".into());
    }
    let (a,b)=left.raw.as_ref().zip(right.raw.as_ref()).ok_or("A record key is shared, missing or unsupported in one of these saves. The vehicle comparison is inconclusive.")?;
    let (before, after) = packed_blocks(a)
        .zip(packed_blocks(b))
        .ok_or("A packed vehicle block is missing, truncated or ambiguous.")?;
    let mut detail = vec![];
    if let (Some(pa), Some(pb)) = (plate(&before), plate(&after))
        && pa != pb
    {
        detail.push(format!("Plate [{pa}] → [{pb}]"));
    }
    for &(slot, title) in APPEARANCE {
        let before = left
            .appearance
            .get(slot)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let after = right
            .appearance
            .get(slot)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if before != after {
            let describe = |values: &[u32]| {
                if values.is_empty() {
                    "No separate inventory entry".into()
                } else {
                    values
                        .iter()
                        .map(|&id| appearance_value(slot, id))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            detail.push(format!(
                "{title} · {} → {}",
                describe(before),
                describe(after)
            ));
        }
    }
    let mut word_counts = BTreeMap::<u32, i64>::new();
    for &id in &left.words {
        *word_counts.entry(id).or_default() -= 1;
    }
    for &id in &right.words {
        *word_counts.entry(id).or_default() += 1;
    }
    for (id, delta) in word_counts.into_iter().filter(|&(_, count)| count != 0) {
        let label = record_word_name(id);
        detail.push(format!("Part count {delta:+} · {id:08X} · {label}"));
    }
    for line in &left.gear {
        if !right.gear.contains(line) {
            detail.push(format!("Removed equipment evidence · {line}"));
        }
    }
    for line in &right.gear {
        if !left.gear.contains(line) {
            detail.push(format!("Added equipment evidence · {line}"));
        }
    }
    let n = left.words.len().max(right.words.len());
    let mut changed_words = 0;
    for i in 0..n {
        let (x, y) = (left.words.get(i), right.words.get(i));
        if x != y {
            changed_words += 1;
            let f = |p: Option<&u32>| p.map_or("absent".to_owned(), |w| format!("{w:08X}"));
            detail.push(format!("Part word {} · {} → {}", i + 1, f(x), f(y)));
        }
    }
    let keys: std::collections::BTreeSet<_> = left.items.keys().chain(right.items.keys()).collect();
    let mut changed_children = 0;
    for g in keys {
        match (left.items.get(g), right.items.get(g)) {
            (Some(l), Some(r)) if l.fields != r.fields => {
                changed_children += 1;
                for (field, v) in &l.fields {
                    if r.fields.get(field) != Some(v) {
                        detail.push(format!(
                            "{} item {g:016X} · {} · {v} → {}",
                            l.label,
                            column_label(field),
                            r.fields.get(field).unwrap_or(&Value::Null)
                        ));
                    }
                }
                for (field, v) in &r.fields {
                    if !l.fields.contains_key(field) {
                        detail.push(format!(
                            "{} item {g:016X} · new {} · {v}",
                            r.label,
                            column_label(field)
                        ));
                    }
                }
            }
            (Some(l), None) => {
                changed_children += 1;
                detail.push(format!(
                    "Removed {} · item {:08X} · slot {:08X} · ID {g:016X}",
                    l.label, l.item, l.slot
                ));
            }
            (None, Some(r)) => {
                changed_children += 1;
                detail.push(format!(
                    "Added {} · item {:08X} · slot {:08X} · ID {g:016X}",
                    r.label, r.item, r.slot
                ));
            }
            _ => {}
        }
    }
    for k in left
        .fields
        .keys()
        .chain(right.fields.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if left.fields.get(k) != right.fields.get(k) {
            detail.push(format!(
                "{} · {} → {}",
                column_label(k),
                left.fields.get(k).unwrap_or(&Value::Null),
                right.fields.get(k).unwrap_or(&Value::Null)
            ));
        }
    }
    let hex = |v: Option<&u8>| v.map_or("absent".into(), |v| format!("{v:02X}"));
    let mut changed_header = 0;
    for i in (4..30).chain(34..38).filter(|&i| a[i] != b[i]) {
        changed_header += 1;
        detail.push(format!("Header byte {i} · {:02X} → {:02X}", a[i], b[i]));
    }
    let mut changed_blocks = 0;
    for tag in before
        .keys()
        .chain(after.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let old = before.get(&tag);
        let new = after.get(&tag);
        if old == new {
            continue;
        }
        changed_blocks += 1;
        let title = if tag == 7 {
            "Plate block".to_owned()
        } else {
            format!("Packed block {tag}")
        };
        let (old_bytes, new_bytes) = (
            old.map(|b| b.payload).unwrap_or_default(),
            new.map(|b| b.payload).unwrap_or_default(),
        );
        if old.map(|b| b.flags) != new.map(|b| b.flags) || old_bytes.len() != new_bytes.len() {
            let describe = |b: Option<&PackedBlock<'_>>| {
                b.map_or("absent".into(), |b| {
                    format!("{} bytes · flags {:08X}", b.payload.len(), b.flags)
                })
            };
            detail.push(format!("{title} · {} → {}", describe(old), describe(new)));
        }
        for i in (0..old_bytes.len().max(new_bytes.len()))
            .filter(|&i| old_bytes.get(i) != new_bytes.get(i))
        {
            detail.push(format!(
                "{title} byte {i} · {} → {}",
                hex(old_bytes.get(i)),
                hex(new_bytes.get(i))
            ));
        }
    }
    let summary = format!(
        "{changed_words} changed part positions · {changed_children} changed inventory items · {changed_blocks} changed packed blocks · {changed_header} changed header bytes"
    );
    Ok((summary, detail))
}

#[derive(Default)]
pub(super) struct Comparison {
    package: Option<crate::package::Package>,
    filename: String,
    result: Option<Result<(String, Vec<String>), String>>,
    context: Option<(u64, u64)>,
    other_slot: String,
    allow_other_slot: bool,
    capture: Option<Result<appearance_capture::Capture, &'static str>>,
    packed_setting: Option<appearance_capture::PackedSetting>,
    confirm_capture: bool,
    capture_status: Option<String>,
}
fn slot_label(s: &crate::package::SlotInfo) -> String {
    use chrono::{Local, TimeZone};
    let time = s
        .timestamp
        .and_then(|t| Local.timestamp_opt(t, 0).single())
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "time unknown".into());
    format!(
        "{} · {} · {time}",
        crate::privacy::slot(&s.name),
        s.mission.as_deref().unwrap_or("mission unknown")
    )
}
fn slot_matches(
    expected: Option<&crate::package::SlotInfo>,
    candidate: &crate::package::SlotInfo,
    allow_other_slot: bool,
) -> bool {
    allow_other_slot
        || expected.is_none_or(|s| {
            let n = s.name.to_ascii_uppercase();
            let is_slot = n.strip_prefix("SARC").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            });
            !is_slot || s.name.eq_ignore_ascii_case(&candidate.name)
        })
}
impl Comparison {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        source: Option<&crate::package::SlotInfo>,
        save: &mut Save,
        overview: &Overview,
        guid: u64,
    ) -> bool {
        let revision = save.revision();
        if self.context != Some((revision, guid)) {
            *self = Self {
                context: Some((revision, guid)),
                ..Self::default()
            };
        }
        if ui.button("Compare with another save…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Open a readable comparison save or ZIP")
                .pick_file()
        {
            self.filename = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            self.package = None;
            self.result = None;
            self.other_slot.clear();
            self.allow_other_slot = false;
            self.capture = None;
            self.packed_setting = None;
            self.confirm_capture = false;
            self.capture_status = None;
            match crate::package::Package::open(&path) {
                Ok(p) => self.package = Some(p),
                Err(e) => self.result = Some(Err(e)),
            }
        }
        if let Some(pkg) = &self.package {
            ui.weak(format!("Comparison file · {}", crate::privacy::label(&self.filename,"Selected")));
            if let Some(s) = source {
                ui.label(format!("Open draft · {}", slot_label(s)));
                if pkg
                    .slots
                    .iter()
                    .any(|row| !slot_matches(Some(s), row, false))
                {
                    ui.checkbox(&mut self.allow_other_slot, "Compare a different save slot");
                }
            }
            ui.label("Select the slot to compare against this vehicle");
            let mut chosen = None;
            for (i, s) in pkg.slots.iter().enumerate() {
                if ui
                    .add_enabled(
                        slot_matches(source, s, self.allow_other_slot),
                        egui::Button::new(format!("{} · {}", slot_label(s), crate::privacy::label(&s.member, "Slot"))),
                    )
                    .clicked()
                {
                    chosen = Some(i);
                }
            }
            if let Some(i) = chosen {
                self.other_slot = slot_label(&pkg.slots[i]);
                self.result = Some((|| {
                    let donor = Save::load(&pkg.read_slot(i)?)?;
                    let (inv, cars) = garage(&donor)?;
                    let other = Overview::read(&donor, &inv, &cars)?;
                    let left = overview.car(guid).ok_or(LAYOUT)?;
                    let result = changes(left, &other)?;
                    if let Some(right) = other.car(guid)
                        && (appearance_capture::Capture::differs(left, right)
                            || left.words != right.words)
                    {
                        self.capture =
                            Some(appearance_capture::Capture::from_pair(left, right, &inv));
                    }
                    Ok(result)
                })());
                self.package = None;
            }
        }
        if let Some(result) = &self.result {
            ui.weak(format!(
                "Open draft → {} · {}",
                crate::privacy::label(&self.filename,"Comparison"), crate::privacy::label(&self.other_slot, "Selected slot")
            ));
            match result {
                Ok((summary, details)) => {
                    ui.label(summary);
                    if !details.is_empty() {
                        ui.collapsing("Show vehicle differences", |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("car-comparison-details")
                                .max_height(240.)
                                .show_rows(
                                    ui,
                                    ui.text_style_height(&egui::TextStyle::Body),
                                    details.len(),
                                    |ui, range| {
                                        for i in range {
                                            ui.add(egui::Label::new(&details[i]).truncate())
                                                .on_hover_text(&details[i]);
                                        }
                                    },
                                );
                        });
                    }
                }
                Err(e) => {
                    ui.label(e);
                }
            }
        }
        if let Some(result) = &self.capture {
            ui.separator();
            match result {
                Ok(capture) => {
                    let mut label = Some(capture.label);
                    if capture.needs_setting() {
                        ui.weak(
                            "Only packed part IDs changed. Select the setting you changed in-game.",
                        );
                        let previous = self.packed_setting;
                        egui::ComboBox::from_id_salt("captured-vehicle-setting")
                            .selected_text(
                                previous
                                    .map_or("Choose the exact setting", |setting| setting.label()),
                            )
                            .show_ui(ui, |ui| {
                                for setting in appearance_capture::PackedSetting::ALL {
                                    if !capture.supports_setting(setting) {
                                        continue;
                                    }
                                    ui.selectable_value(
                                        &mut self.packed_setting,
                                        Some(setting),
                                        setting.label(),
                                    );
                                }
                            });
                        if previous != self.packed_setting {
                            self.confirm_capture = false;
                        }
                        label = self
                            .packed_setting
                            .filter(|&setting| capture.supports_setting(setting))
                            .map(|setting| setting.label());
                    }
                    let Some(label) = label else {
                        return false;
                    };
                    ui.checkbox(
                        &mut self.confirm_capture,
                        format!(
                            "The comparison was saved in-game after changing only {}",
                            label
                        ),
                    );
                    if ui
                        .add_enabled(
                            self.confirm_capture,
                            egui::Button::new(format!("Apply captured {label}")),
                        )
                        .clicked()
                    {
                        match capture.write(save) {
                            Ok(()) => return true,
                            Err(error) => self.capture_status = Some(error),
                        }
                    }
                    if ui
                        .add_enabled(
                            self.confirm_capture,
                            egui::Button::new("Save appearance preset…"),
                        )
                        .clicked()
                        && let Some(preset) = capture.preset(self.packed_setting)
                        && let Some(path) = rfd::FileDialog::new()
                            .set_title("Save the captured appearance as a reusable preset")
                            .set_file_name("appearance-preset.json")
                            .add_filter("VIce appearance preset", &["json"])
                            .save_file()
                    {
                        self.capture_status = Some(match preset.write_file(&path) {
                            Ok(()) => "Appearance preset saved.".into(),
                            Err(error) => error,
                        });
                    }
                }
                Err(reason) => {
                    ui.weak(format!("Appearance capture unavailable · {reason}"));
                }
            }
            if let Some(status) = &self.capture_status {
                ui.label(status);
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "garage_tint_pair_probe.rs"]
mod tint_pair_probe;

#[cfg(test)]
mod tests {
    use super::*;
    fn inspect(save: &Save) -> Overview {
        let (inv, cars) = garage(save).unwrap();
        Overview::read(save, &inv, &cars).unwrap()
    }

    fn fixture() -> Save {
        Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap()
    }

    #[test]
    fn appearance_reports_exact_inventory_slot_and_packed_changes_independently() {
        let mut save = fixture();
        let (inv, cars) = garage(&save).unwrap();
        let car = &cars[0];
        let before = inspect(&save);
        let insert = |inv: &Inventory, save: &mut Save, slot: &str, item| {
            let mount = game_hash(&format!("slotid_vmod_{}_base_{slot}", car.name));
            inv.add_part(save, car.guid, mount, item).unwrap();
        };
        insert(&inv, &mut save, "paynspray_paint", 0x61a1131a);
        let current = Inventory::parse(&save).unwrap();
        insert(&current, &mut save, "manufacturer_window_tints", 0xc001c0de);
        let mut record = car.record.clone();
        record.install(0x77afc2e1).unwrap();
        record.write(&mut save).unwrap();
        let after = inspect(&Save::load(&save.bytes()).unwrap());
        let view = after.car(car.guid).unwrap();
        assert!(view.appearance["manufacturer_paint"].is_empty());
        assert_eq!(view.appearance["manufacturer_window_tints"], [0xc001c0de]);
        let (summary, report) = changes(before.car(car.guid).unwrap(), &after).unwrap();
        assert!(summary.contains("0 changed packed blocks · 0 changed header bytes"));
        assert!(
            report
                .iter()
                .any(|r| r == "Pay ’n’ Spray · No separate inventory entry → Gray · 61A1131A")
        );
        assert!(report.iter().any(
            |r| r == "Window tint · No separate inventory entry → Unknown selection · C001C0DE"
        ));
        assert!(
            report
                .iter()
                .any(|r| r == "Part count +1 · 77AFC2E1 · Unresolved ID")
        );
        assert_eq!(
            appearance_value("manufacturer_paint", 0x61a1131a),
            "Unknown selection · 61A1131A"
        );

        let offset = record.plate_at - 12;
        let mut block = [5u32, 2, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        block.extend([0xA1, 0xE2]);
        record.plate_at += block.len();
        record.raw.splice(offset..offset, block);
        let size = record.raw.len() as u32;
        record.raw[0..4].copy_from_slice(&size.to_le_bytes());
        record.write(&mut save).unwrap();
        let changed = inspect(&save);
        let (summary, details) = changes(after.car(car.guid).unwrap(), &changed).unwrap();
        assert!(summary.contains("1 changed packed blocks · 0 changed header bytes"));
        assert!(
            details
                .iter()
                .any(|line| line == "Packed block 5 byte 1 · absent → E2")
        );
        assert!(details.iter().all(|line| !line.starts_with("Plate")));
    }

    #[test]
    fn roof_color_links_a_published_part_and_item_without_treating_it_as_body_paint() {
        assert_eq!(
            game_hash("cmn_respray_ext_roof_colour_black1"),
            ROOF_BLACK_WORD
        );
        assert_eq!(
            game_hash("vehiclemod_cmn_respray_ext_roof_colour_black1"),
            ROOF_BLACK_ITEM
        );
        assert!(appearance_value(ROOF_COLOR_SLOT, ROOF_BLACK_ITEM).starts_with("Black 1"));
        assert!(appearance_value("manufacturer_paint", ROOF_BLACK_ITEM).starts_with("Unknown"));
    }
    #[test]
    fn populated_car_keeps_named_unknown_and_linked_equipment_after_plate_only_edit() {
        let mut save = fixture();
        let (inv, cars) = garage(&save).unwrap();
        let car = &cars[0];
        let mut rec = car.record.clone();
        let mut packed = rec.words();
        packed.extend((0..150).map(|w| 0xfaff0000 + w));
        rec.set_words(&packed).unwrap();
        rec.write(&mut save).unwrap();
        inv.add_part(
            &mut save,
            car.guid,
            game_hash(&format!("slotid_vmod_{}_base_engine", car.name)),
            0x12345678,
        )
        .unwrap();
        for change in [
            Change::Upgrade(0),
            Change::Upgrade(2),
            Change::Body(0, Some(0x3cda748b)),
        ] {
            let c = garage(&save).unwrap().1.remove(0);
            apply(&mut save, &c, change).unwrap();
        }
        let baseline = save.clone();
        let c = garage(&save).unwrap().1.remove(0);
        apply(&mut save, &c, Change::Plate("ZZZ 001")).unwrap();
        let before = inspect(&baseline);
        let after = inspect(&save);
        let src = before.car(c.guid).unwrap();
        let dst = after.car(c.guid).unwrap();
        assert!(dst.gear.iter().any(|s| s == "Engine · inventory slot"));
        assert!(dst.gear.iter().any(|s| s == "Turbo · record + inventory"));
        assert!(
            dst.gear
                .iter()
                .any(|s| s == "Front bumper · Single Bash Bar · record + inventory")
        );
        assert!(dst.gear.iter().any(|s| s == "Nitrous · record + inventory"));
        assert_eq!(src.words, dst.words);
        assert!(src.items == dst.items);
        assert_eq!(baseline.section_bytes(INV), save.section_bytes(INV));
        let (summary, details) = changes(src, &after).unwrap();
        assert!(summary.starts_with("0 changed part positions · 0 changed inventory items"));
        assert!(
            details
                .iter()
                .all(|s| s.starts_with("Plate [") || s.starts_with("Plate block byte "))
        );
        assert_eq!(changes(&before.vehicles[1], &after).unwrap().1.len(), 0);
        // A subsequent real change is detected on the same stable identity.
        let c = garage(&save).unwrap().1.remove(0);
        apply(&mut save, &c, Change::Body(0, None)).unwrap();
        let lost = changes(src, &inspect(&save)).unwrap();
        assert!(
            lost.1
                .iter()
                .any(|line| line.starts_with("Removed equipment evidence · Front bumper"))
        );
        assert!(
            lost.1
                .iter()
                .any(|line| line.starts_with("Removed Front bumper · item"))
        );
    }
    #[test]
    fn unknown_linked_slot_is_inspectable_and_never_replaced_with_stock() {
        let mut save = fixture();
        let (inv, cars) = garage(&save).unwrap();
        let car = &cars[0];
        let slot = game_hash(&format!("slotid_vmod_{}_base_bumper_f", car.name));
        inv.add_part(&mut save, car.guid, slot, 0xfaabcdef).unwrap();
        let c = garage(&save).unwrap().1.remove(0);
        assert!(c.body[0].locked);
        let frozen = save.bytes();
        assert!(apply(&mut save, &c, Change::Body(0, None)).is_err());
        assert!(apply(&mut save, &c, Change::Body(0, Some(0x3cda748b))).is_err());
        assert_eq!(frozen, save.bytes());
        let work = inspect(&save);
        let row = work.car(c.guid).unwrap();
        assert!(
            row.items
                .values()
                .any(|a| a.item == 0xfaabcdef && a.slot == slot)
        );
    }
    #[test]
    fn comparator_rejects_sibling_slot_same_model_different_identity_and_ambiguous_record() {
        use crate::package::SlotInfo;
        let source = SlotInfo {
            member: "SARC0012".into(),
            name: "SARC0012".into(),
            mission: None,
            timestamp: None,
        };
        let mut sibling = source.clone();
        sibling.name = "SARC0013".into();
        assert!(slot_matches(Some(&source), &source, false));
        assert!(!slot_matches(Some(&source), &sibling, false));
        assert!(slot_matches(Some(&source), &sibling, true));
        let mut save = fixture();
        let before = inspect(&save);
        let original = &before.vehicles[0];
        let mut changed = inspect(&save);
        changed.vehicles[0].guid += 900;
        assert!(changes(original, &changed).is_err());
        let mut changed = inspect(&save);
        changed.vehicles[0].serial = changed.vehicles[0].serial.wrapping_add(1);
        assert!(changes(original, &changed).is_err());
        save.patch_section(
            INV,
            &[(
                &format!("{INVENTORIES}/0/{}/{KEY}/$data/1", LISTS[1]),
                json!(original.key),
            )],
        )
        .unwrap();
        let stale = inspect(&save);
        assert_eq!(stale.vehicles.len(), 2);
        assert!(
            stale
                .vehicles
                .iter()
                .all(|v| v.reason.as_deref() == Some("Save key is shared or ambiguous."))
        );
        assert!(changes(original, &stale).is_err());
    }

}
