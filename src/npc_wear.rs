//! The current look is separate from named outfit templates and inventory.
//! Game record provenance and console caveats are in CREDITS.md.
use super::*;
#[path = "garment_tints.rs"]
pub(crate) mod tints;
use crate::save::raw_at;
use npc_clothing::KODAK_PENDANT as PENDANT;
use serde_json::value::RawValue;
#[path = "garment_layers.rs"]
mod garment_layers;
#[path = "outfit_layers.rs"]
pub(crate) mod layers;
const NECK: u32 = 0xa94cdcc3;
const BOTTOMS: u32 = 0x7b3af719;
const DOOK: [(u32, &str); 3] = [
    (0xc3eec7e4, "Light blue · black cross patches"),
    (0x4928ba55, "Dark blue loose-fit"),
    (0x5cab126b, "Blue distressed"),
];

fn jeans(id: u32) -> bool {
    DOOK.iter().any(|(item, _)| *item == id)
}

// Jason's stock cache reserves row 22. Use a vacant position in 12..21
// only when its entire contents match the empty template, including flags.
fn vacant(cache: &[Value]) -> Option<usize> {
    let blank = cache.get(22)?;
    if !is_reserved_blank(blank) {
        return None;
    }
    (12..22).find(|&i| &cache[i] == blank)
}

pub(crate) fn is_reserved_blank(blank: &Value) -> bool {
    if blank.as_object().is_none_or(|fields| fields.len() != 12)
        || [
            GARMENT,
            "$0x080eec39",
            "$0xb53667be",
            "$0x5ecf9331",
            "$0xe13ebaf8",
        ]
        .iter()
        .any(|&k| hash(&blank[k]["$data"]) != Ok(0))
        || ["$0xebacf18c", "$0x12f85293", "$0x9a289423"]
            .iter()
            .any(|&k| !blank[k].as_array().is_some_and(Vec::is_empty))
        || ["$0xc4d75d79", "$0xf4fb3dec", "$0xab5d2a85"]
            .iter()
            .any(|&k| blank[k] != 255)
        || blank["$0xa41d353b"] != 15
    {
        return false;
    }
    true
}
pub(super) const SOVEREIGN: u32 = 0x9f53559e;
const WORN: u32 = 0x9d26590d;
const CACHE: &str = "$0xcabbe057";
const BASE: u32 = 0x44e21c90;
const ACTIVE: &str = "$0x6a7e136d";
const SECOND: &str = "$0x8272bc03";

fn render() -> Result<Value, String> {
    let row: Value = serde_json::from_str(include_str!("../assets/cast-pendant.json"))
        .map_err(|_| "Invalid pendant data.")?;
    if hash(&row[GARMENT]["$data"])? != PENDANT
        || hash(&row["$0xebacf18c"][0][STATE]["$data"])? != BASE
    {
        return Err("Unexpected pendant data.".into());
    }
    Ok(row)
}

// Each of these pieces is present in the worn list and cache of an existing
// Lucia preset. Keep the six slots explicit, never infer a slot from a name.
const LUCIA: [(u32, u32, &str); 6] = [
    (0x4f04ec27, NECK, "Valentina’s chain"),
    (0x210dae17, 0x01add2ee, "Valentina’s watch"),
    (0x335d8185, 0x259c49af, "Valentina’s rings"),
    (0xda26a2e7, 0x5f8d7725, "Valentina’s earrings"),
    (0x0505c0fb, 0x025dd593, "Vicki’s black tank"),
    (0x2bef8f94, 0x85fc2386, "Vicki’s white flip-flops"),
];
fn item(id: u32) -> Result<(Owner, u32, Value), String> {
    if jeans(id) {
        // wear_rendered places the exact garment record after the worn-kit edit.
        return Ok((Owner::Jason, BOTTOMS, Value::Null));
    }
    if id == SOVEREIGN {
        // The owned ID remains the key. Only the appearance payload comes
        // from the NPC. The game may rebuild the payload from its own data.
        let mut row = render()?;
        row[GARMENT]["$data"] = json!(format!("0x{id:08x}"));
        return Ok((Owner::Jason, NECK, row));
    }
    if id == PENDANT {
        return Ok((Owner::Jason, NECK, render()?));
    }
    let &(_, slot, _) = LUCIA
        .iter()
        .find(|e| e.0 == id)
        .ok_or("No recorded render data.")?;
    let row = single_source(id)?;
    let value: Value = serde_json::from_str(row).map_err(|e| e.to_string())?;
    if !value["$0xebacf18c"].as_array().is_some_and(|states| states.iter().any(|s| {
        hash(&s[STATE]["$data"]) == Ok(BASE) &&
        hash64(&s["$0xe7cb9e1b"]["$0x41acf8eb"]["$data"]).is_some_and(|h| h != 0)
    })) {
        return Err("No matching worn state.".into());
    }
    Ok((Owner::Lucia, slot, value))
}

struct BundledRenderRow {
    raw: &'static str,
    drawable_states: BTreeSet<u32>,
}

impl BundledRenderRow {
    fn new(raw: &'static str, value: &Value) -> Self {
        let drawable_states = value["$0xebacf18c"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|style| {
                let guid = hash64(&style["$0xe7cb9e1b"]["$0x41acf8eb"]["$data"])?;
                hash(&style[STATE]["$data"]).ok().filter(|_| guid != 0)
            })
            .collect();
        Self {
            raw,
            drawable_states,
        }
    }
}

fn single_render_row(id: u32) -> Result<&'static BundledRenderRow, String> {
    type SingleRows = BTreeMap<&'static str, BundledRenderRow>;
    static ROWS: OnceLock<Result<SingleRows, String>> = OnceLock::new();
    let pointer = format!("/{GARMENT}/$data");
    let rows = ROWS
        .get_or_init(|| {
            let mut rows = BTreeMap::new();
            for raw in original_rows(include_str!("../assets/cast-singles.json"))? {
                if let Ok(token) = raw_at(raw.as_bytes(), &pointer) {
                    // The previous scan matched the exact token and chose the first row.
                    rows.entry(token).or_insert_with(|| {
                        let value = serde_json::from_str(raw).unwrap_or(Value::Null);
                        BundledRenderRow::new(raw, &value)
                    });
                }
            }
            Ok(rows)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let wanted = format!("\"0x{id:08x}\"");
    rows.get(wanted.as_str())
        .ok_or_else(|| "No matching individual garment.".into())
}

fn single_source(id: u32) -> Result<&'static str, String> {
    single_render_row(id).map(|row| row.raw)
}
struct Change {
    player: usize,
    index: usize,
    kits: Vec<Value>,
    cache: Vec<Value>,
    prior: Option<u32>,
    outgoing: Option<usize>,
    insert_at: Option<usize>,
}
fn plan(save: &Save, target: u32) -> Result<Change, String> {
    let (owner, slot, canonical) = item(target)?;
    layer_plan(
        save,
        owner,
        slot,
        Piece {
            garment: target,
            state: BASE,
        },
        canonical,
    )
}

// Cross-body jewelry and inferred states remain available in the research
// browser, but are insufficient evidence for a direct current-look action.
pub(super) fn direct_states(owner: Owner, id: u32) -> Option<&'static BTreeSet<u32>> {
    static PAIRS: OnceLock<BTreeMap<(Owner, u32), BTreeSet<u32>>> = OnceLock::new();
    PAIRS
        .get_or_init(|| {
            let mut table = BTreeMap::new();
            let mut insert = |body: Owner, p: Piece| {
                if p.state != 0
                    && !npc_clothing::player_item(body, p.garment)
                    && npc_clothing::inventory_slot(body, p.garment).is_some()
                    && npc_clothing::contains(body, p)
                {
                    if (p.garment == PENDANT
                        || jeans(p.garment)
                        || LUCIA.iter().any(|e| e.0 == p.garment))
                        && (p.state != BASE || item(p.garment).map(|e| e.0) != Ok(body))
                    {
                        return;
                    }
                    table
                        .entry((body, p.garment))
                        .or_insert_with(BTreeSet::new)
                        .insert(p.state);
                }
            };
            for o in npc_clothing::outfits() {
                for p in o.pieces() {
                    insert(o.body, p);
                }
            }
            for j in npc_clothing::jewelry().iter().filter(|j| !j.inferred || npc_clothing::archived(j.piece).is_some()) {
                insert(j.body, j.piece);
            }
            table
        })
        .get(&(owner, id))
}

fn layer_plan(
    save: &Save,
    owner: Owner,
    slot: u32,
    piece: Piece,
    canonical: Value,
) -> Result<Change, String> {
    let Piece {
        garment: target,
        state,
    } = piece;
    let doc = save.section_json(APPEARANCE)?;
    let players = doc
        .pointer(PLAYERS)
        .and_then(Value::as_array)
        .ok_or("Missing appearances.")?;
    let mut matches = players
        .iter()
        .enumerate()
        .filter(|(_, p)| hash(&p["$key"]) == Ok(owner.appearance_key()));
    let (player, p) = matches.next().ok_or("Missing character.")?;
    if matches.next().is_some() {
        return Err("Duplicate character.".into());
    }
    if [ACTIVE, SECOND]
        .iter()
        .any(|&key| hash(&p[key]["$data"]) != Ok(WORN))
    {
        return Err("Choose an unsaved outfit in-game first.".into());
    }
    let records = p[RECORDS].as_array().ok_or("Missing current look.")?;
    if target == SOVEREIGN {
        let (_, rows) = inventory_rows(save, owner)?;
        if !rows.iter().any(|r| r.garment == target && r.slot == slot) {
            return Err("Requires Jason’s Silver Sovereign Pendant.".into());
        }
        if records.iter().any(|r| {
            hash(&r["$key"]) != Ok(WORN)
                && r[KITS].as_array().is_some_and(|pieces| {
                    pieces
                        .iter()
                        .any(|kit| hash(&kit[GARMENT]["$data"]) == Ok(target))
                })
        }) {
            return Err("This pendant is used by another outfit. Choose a different save.".into());
        }
    }
    let mut worn = records
        .iter()
        .enumerate()
        .filter(|(_, r)| hash(&r["$key"]) == Ok(WORN));
    let (index, r) = worn.next().ok_or("Missing worn outfit.")?;
    if worn.next().is_some() || !r["$0x890aca98"].as_array().is_some_and(Vec::is_empty) {
        return Err(
            "This look has extra layers or duplicate records. Choose a regular outfit.".into(),
        );
    }
    let outfit = parse_record(r)?;
    let mut kits = r[KITS].as_array().unwrap().clone();
    let mut cache = p[CACHE]
        .as_array()
        .filter(|a| (23..=128).contains(&a.len()))
        .ok_or("Unsupported appearance cache.")?
        .clone();
    let mut prior = None;
    let mut pos = None;
    for (i, piece) in outfit.pieces.iter().enumerate() {
        let id = piece.garment;
        if id == target
            || clothing::catalogue()
                .get(&id)
                .is_some_and(|c| c.fits(owner) && c.slot == slot)
        {
            if pos.replace(i).is_some() {
                return Err(
                    "Multiple pieces share this slot. Remove the extra layer first.".into(),
                );
            }
            prior = Some(id);
        } else if npc_clothing::inventory_slot(owner, id) == Some(slot) {
            if pos.replace(i).is_some() || !clothing::linked(save, owner, id, piece.state)? {
                return Err(
                    "Another NPC item conflicts with this layer. Check the current outfit first."
                        .into(),
                );
            }
            prior = Some(id);
        }
    }

    let mut render_at = None;
    for (at, row) in cache.iter().enumerate() {
        if (target == SOVEREIGN && hash(&row[GARMENT]["$data"])? == PENDANT)
            || (target == PENDANT && hash(&row[GARMENT]["$data"])? == SOVEREIGN)
        {
            return Err("Start with a fresh copy for each pendant test.".into());
        }
        if hash(&row[GARMENT]["$data"])? != target {
            continue;
        }
        // A saved outfit may have already supplied the exact raw render row.
        // Compare original tokens to retain repeated keys in the game's tags.
        let reusable = (12..22).contains(&at) && (owner == Owner::Lucia || target == PENDANT
            || render_record(owner, piece).is_some_and(|expected| {
                save.section_bytes(APPEARANCE).and_then(|bytes|
                    raw_at(bytes, &format!("{PLAYERS}/{player}/{CACHE}/{at}")).ok()
                ).is_some_and(|row| layers::disabled(expected, row).is_ok())
            }));
        if (at < 23 && !reusable) || render_at.replace(at).is_some()
            || (!canonical.is_null() && row != &canonical)
        {
            return Err("Conflicting render data. Reopen a clean copy.".into());
        }
    }
    if prior == Some(target)
        && (render_at.is_some() || canonical.is_null())
        && outfit.pieces[pos.unwrap()].state == state
        && clothing::linked(save, owner, target, state)?
    {
        return Err(
            "Already linked to this outfit and inventory. Check visibility in-game.".into(),
        );
    }
    if prior.is_none()
        && inventory_rows(save, owner)?
            .1
            .iter()
            .any(|r| r.slot == slot && r.equipped)
    {
        return Err("Your current swap hides an equipped piece. Try this layer on the original character first.".into());
    }
    if let Some(i) = pos {
        kits.remove(i);
    }
    if kits.is_empty() && prior.is_none() {
        return Err("Empty current outfit.".into());
    }
    if kits.len() >= 60 {
        return Err("This current look has no space left.".into());
    }
    kits.push(json!({(GARMENT):{"$data":format!("0x{target:08x}")},(STATE):{"$data":format!("0x{state:08x}")}}));
    let mut insert_at = None;
    if render_at.is_none() && !canonical.is_null() {
        if target == PENDANT
            && let Some(at) = vacant(&cache)
        {
            insert_at = Some(at);
            cache[at] = canonical;
        } else if cache.len() == 128 {
            return Err("This save has no space for another render entry.".into());
        } else {
            insert_at = Some(cache.len());
            cache.push(canonical);
        }
    }
    Ok(Change {
        player,
        index,
        kits,
        cache,
        prior,
        outgoing: pos,
        insert_at,
    })
}

// The engine can write several $0x063fa3f2 fields in one object. A Value
// round-trip loses all but the last. Read the original game tokens even for
// the new row when a preset supplies one.
fn source_row(id: u32) -> Result<String, String> {
    match id {
        PENDANT => Ok(include_str!("../assets/cast-pendant.json").trim().into()),
        SOVEREIGN => Ok(item(id)?.2.to_string()),
        _ => single_source(id).map(str::to_owned),
    }
}

fn original_rows(text: &str) -> Result<Vec<&str>, String> {
    let rows: Vec<&RawValue> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(rows.into_iter().map(|r| r.get()).collect())
}

fn update_arrays(
    raw: &[u8],
    active: &str,
    render: &str,
    change: &Change,
    target: u32,
) -> Result<Vec<u8>, String> {
    let worn = raw_at(raw, active)?;
    let mut worn_rows = original_rows(worn)?;
    if let Some(pos) = change.outgoing {
        if pos >= worn_rows.len() {
            return Err("Missing outgoing garment.".into());
        }
        worn_rows.remove(pos);
    }
    let added = change
        .kits
        .last()
        .ok_or("Missing new garment.")?
        .to_string();
    worn_rows.push(&added);
    let mut edits = vec![(worn, format!("[{}]", worn_rows.join(",")))];
    if let Some(i) = change.insert_at {
        let original = raw_at(raw, render)?;
        let mut rows = original_rows(original)?;
        let entry = source_row(target)?;
        if i == rows.len() {
            rows.push(&entry);
        } else {
            let old = rows.get_mut(i).ok_or("Missing render position.")?;
            // A row that only looks empty after parsing may contain hidden data.
            if i >= 22 || original_rows(original)?.get(22) != Some(&*old) {
                return Err("Appearance entry is not a clean blank.".into());
            }
            *old = &entry;
        }
        edits.push((original, format!("[{}]", rows.join(","))));
    }
    let mut updated = raw.to_vec();
    edits.sort_by_key(|(token, _)| token.as_ptr() as usize);
    let mut end = raw.len();
    for (token, text) in edits.into_iter().rev() {
        let start = token.as_ptr() as usize - raw.as_ptr() as usize;
        if start + token.len() > end {
            return Err("Overlapping appearance records.".into());
        }
        updated.splice(start..start + token.len(), text.bytes());
        end = start;
    }
    Ok(updated)
}

// Some early exports wrote the necklace and correct cache, but left the
// previous necklace equipped. Preserve the raw outfit order and duplicate keys.
fn pendant_relink(save: &Save, change: &Change) -> Result<bool, String> {
    if change.prior != Some(PENDANT) || change.insert_at.is_some() {
        return Ok(false);
    }
    let view = Wardrobe::read(save, Owner::Jason)?;
    let intended = Piece { garment: PENDANT, state: BASE };
    let worn = view.active_record.as_ref().is_some_and(|(_,o)| o.pieces.contains(&intended));
    let count = view.rows.iter().filter(|r| r.garment == PENDANT && r.slot == NECK).count();
    Ok(worn && count == 1 && !clothing::linked(save, Owner::Jason, PENDANT, BASE)?)
}

fn wear(save: &mut Save, target: u32) -> Result<(), String> {
    let change = plan(save, target)?;
    if target == PENDANT && pendant_relink(save, &change)? {
        let mut next = save.clone();
        clothing::link_npc(&mut next, Owner::Jason, PENDANT, BASE, Some(PENDANT))?;
        if next.section_bytes(APPEARANCE) != save.section_bytes(APPEARANCE)
            || !clothing::linked(&next, Owner::Jason, PENDANT, BASE)?
            || inventory_rows(&next, Owner::Lucia)? != inventory_rows(save, Owner::Lucia)?
        {
            return Err("Could not verify the inventory repair. No changes applied.".into());
        }
        *save = next;
        return Ok(());
    }
    apply_layer(
        save,
        item(target)?.0,
        Piece {
            garment: target,
            state: BASE,
        },
        change,
    )
}

pub(super) fn wear_piece(save: &mut Save, owner: Owner, piece: Piece) -> Result<(), String> {
    let id = piece.garment;
    if !direct_states(owner, id).is_some_and(|states| states.contains(&piece.state)) {
        return Err("This piece has no matching body, layer and wearing state.".into());
    }
    if id == PENDANT || jeans(id) || LUCIA.iter().any(|e| e.0 == id) {
        return wear(save, id);
    }
    let slot = npc_clothing::inventory_slot(owner, id).ok_or("Unknown clothing layer.")?;
    let change = layer_plan(save, owner, slot, piece, Value::Null)?;
    apply_layer(save, owner, piece, change)
}

pub(super) const NPC_LAYER_NOTE: &str = "NPC clothes layer over the character’s regular clothes. Pieces can overlap or clip. The in-game wardrobe may not list them.";

fn kit_batch(prefix: u8) -> &'static str {
    use std::io::{Cursor, Read};
    static BATCHES: [OnceLock<String>; 256] = [const { OnceLock::new() }; 256];
    BATCHES[prefix as usize].get_or_init(|| {
        let bytes = include_bytes!("../assets/native-kit-rows.zip");
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).expect("kit archive");
        let mut file = zip.by_index(prefix as usize).expect("kit batch");
        assert_eq!(file.name(), format!("{prefix:02x}.json"));
        let mut text = String::new();
        file.read_to_string(&mut text).expect("kit rows");
        text
    })
}

fn kit_rows(prefix: u8) -> &'static BTreeMap<u32, BundledRenderRow> {
    type Batch = OnceLock<BTreeMap<u32, BundledRenderRow>>;
    static ROWS: [Batch; 256] = [const { OnceLock::new() }; 256];
    ROWS[prefix as usize].get_or_init(|| {
        let mut batch = BTreeMap::new();
        for source in [kit_batch(prefix), include_str!("../assets/cast-layers.json")] {
            for raw in original_rows(source).expect("appearance records") {
                let value: Value = serde_json::from_str(raw).expect("appearance row");
                let id = hash(&value[GARMENT]["$data"]).expect("garment ID");
                if (id >> 24) as u8 == prefix {
                    batch.insert(id, BundledRenderRow::new(raw, &value));
                }
            }
        }
        batch
    })
}

fn render_record(owner: Owner, piece: Piece) -> Option<&'static str> {
    let from_preset = if owner == Owner::Lucia && LUCIA.iter().any(|entry| entry.0 == piece.garment) {
        single_render_row(piece.garment).ok()
    } else {
        None
    };
    let native = npc_clothing::archived(piece).map(|row| row.record);
    // Keep the original PS5-tested layouts for F, H, I, J and K.
    if native.is_some() && from_preset.is_none() && !DOOK.iter().any(|r| r.0 == piece.garment)
        && !matches!(piece.garment, PENDANT | 0xfb742b85 | 0xfe65abc4 | 0x6d82a4a8
            | 0x2413b688 | 0x6e642a0a | 0x74147033 | 0xf612293f | 0xac629c44 | 0x6c1832c8)
    {
        return native;
    }
    let game = kit_rows((piece.garment >> 24) as u8);
    [from_preset, game.get(&piece.garment)]
        .into_iter()
        .flatten()
        .find(|row| row.drawable_states.contains(&piece.state))
        .map(|row| row.raw)
        .or(native)
}

fn hash64(value: &Value) -> Option<u64> {
    u64::from_str_radix(value.as_str()?.strip_prefix("0x")?, 16).ok()
}

pub(super) fn render_states(owner: Owner, garment: u32) -> Vec<u32> {
    direct_states(owner, garment).into_iter().flatten().copied()
        .filter(|&state| render_record(owner, Piece { garment, state }).is_some())
        .collect()
}

pub(super) fn named_visual(owner: Owner, piece: Piece) -> bool {
    if !npc_clothing::contains(owner, piece) || npc_clothing::player_item(owner, piece.garment)
        || matches!(piece.garment, 0x39fc8baa | 0xe54125f5 | 0xd63d6549) {
        return false;
    }
    if direct_states(owner, piece.garment).is_some_and(|s| s.contains(&piece.state)) {
        return render_record(owner, piece).is_some();
    }
    // Unmapped layers can carry their original visual in a saved outfit.
    // A shared jewellery entry for the opposite body is not fit evidence.
    npc_clothing::archived(piece).is_some() && npc_clothing::observed_on(owner, piece)
}

pub(super) const MALL_RATS: [Piece; 5] = [
    Piece { garment: 0xc3eec7e4, state: BASE },
    Piece { garment: 0xfb742b85, state: BASE },
    Piece { garment: 0xfe65abc4, state: BASE },
    Piece { garment: 0x6d82a4a8, state: 0x1e2f0834 },
    Piece { garment: PENDANT, state: BASE },
];

pub(super) fn fixed_npc_representation(owner: Owner, piece: Piece) -> bool {
    if owner == Owner::Jason {
        MALL_RATS.contains(&piece) || jeans(piece.garment) && piece.state == BASE
    } else {
        piece.state == BASE && LUCIA.iter().any(|entry| entry.0 == piece.garment)
    }
}

pub(super) fn mall_rats(view: &Wardrobe) -> Result<Outfit, String> {
    if view.owner != Owner::Jason {
        return Err("Choose Jason to use the tested look.".into());
    }
    let mut edit = Outfit::blank();
    if view.labels.contains(&0x845ad609) { edit.label = 0x845ad609; }
    for piece in MALL_RATS {
        if !named_visual(view.owner, piece) || view.stage_npc_piece(&mut edit, piece, None)?.is_some() {
            return Err("This save cannot fit every piece of Mall Rats.".into());
        }
    }
    Ok(edit)
}

pub(super) fn wear_rendered(save: &mut Save, owner: Owner, piece: Piece) -> Result<(), String> {
    let view = Wardrobe::read(save,owner)?;
    let hidden = layers::read(save,&view,&Outfit {label:GENERIC,flag:0,pieces:vec![piece]});
    wear_with_layers(save,owner,piece,&hidden)
}

pub(super) fn wear_with_layers(save:&mut Save,owner:Owner,piece:Piece,hidden:&layers::Hidden) -> Result<(),String> {
    let outfit = Outfit {label:GENERIC,flag:0,pieces:vec![piece]};
    layers::validate(owner,&outfit,hidden)?;
    let record = layers::row(owner,piece,hidden)?;
    let before = Wardrobe::read(save,owner)?;
    let mut draft = save.clone();
    let worn = before.active == WORN
        && before.active_record.as_ref().is_some_and(|(_, look)| look.pieces.contains(&piece))
        && clothing::linked(&draft, owner, piece.garment, piece.state)?;
    if !worn && (piece.garment != PENDANT || !clothing::linked(&draft, owner, PENDANT, piece.state)?) {
        wear_piece(&mut draft, owner, piece)?;
    }
    if !worn && jeans(piece.garment) && jeans_reference(&draft).is_ok() {
        sync_jeans(&mut draft)?;
    }
    if !layers::replace(&mut draft,&before,WORN,piece,&record)? {
        place_render_record(&mut draft, owner, piece.garment, &record)?;
    }
    *save = draft;
    Ok(())
}

pub(super) fn has_visual_cache(save: &Save, view: &Wardrobe) -> bool {
    let path = format!("{PLAYERS}/{}/{CACHE}", view.player_index);
    save.section_bytes(APPEARANCE).and_then(|raw| raw_at(raw, &path).ok())
        .is_some_and(|s| s.trim() != "[]")
}

// Stage inventory grants, slot and visuals as a single undoable draft change.
pub(super) fn apply_prepared(
    save: &mut Save, owner: Owner, key: u32, expected: &Outfit, edit: &Outfit,
    grants: &BTreeSet<u32>,
) -> Result<(), String> {
    let mut draft = save.clone();
    Wardrobe::apply_composition(&mut draft, owner, key, expected, edit, grants)?;
    prepare_named(&mut draft, owner, key, edit)?;
    *save = draft;
    Ok(())
}

// Put exact render data behind one named outfit without equipping it. The
// appearance cache is shared, so never replace an existing different record.
pub(super) fn prepare_named(
    save: &mut Save, owner: Owner, key: u32, expected: &Outfit,
) -> Result<usize, String> {
    let view = Wardrobe::read(save,owner)?;
    let hidden = layers::read(save,&view,expected);
    prepare_with_layers(save, owner, key, expected, &hidden, &BTreeSet::new())
}

fn prepare_with_layers(save: &mut Save, owner: Owner, key: u32, expected: &Outfit, hidden: &layers::Hidden, player: &BTreeSet<Piece>) -> Result<usize, String> {
    layers::validate(owner,expected,hidden)?;
    let before = Wardrobe::read(save, owner)?;
    if key == before.active || !before.slots.iter().any(|s| s.key == key && &s.record == expected) {
        return Err("Reopen the saved outfit before preparing its clothes.".into());
    }
    let pieces: Vec<_> = expected.pieces.iter().copied().filter(|p|
        super::recipe::recipe_npc(owner, *p, player)
    ).collect();
    if pieces.is_empty() {
        return Err("Choose an outfit with NPC pieces.".into());
    }
    let path = format!("{PLAYERS}/{}/{CACHE}", before.player_index);
    let mut draft = save.clone();
    let mut layers = BTreeSet::new();
    for &piece in &pieces {
        if !named_visual(owner, piece) {
            return Err(format!("No matching render data for {:08X}. The outfit was not changed.", piece.garment));
        }
        let slot = npc_clothing::inventory_slot(owner, piece.garment);
        if slot.is_some_and(|s| !layers.insert(s)) {
            return Err("Choose only one NPC piece per layer.".into());
        }
        let record = layers::row(owner,piece,hidden)?;
        if !layers::replace(&mut draft,&before,key,piece,&record)? {
            place_render_record(&mut draft, owner, piece.garment, &record)?;
        }
        let Some(slot) = slot else { continue };
        let mut inventory = before.rows.iter().filter(|r| r.garment == piece.garment);
        if let Some(existing) = inventory.next() {
            if existing.slot != slot || inventory.next().is_some() {
                return Err("Conflicting inventory entries. Nothing changed.".into());
            }
        } else {
            clothing::append_item(&mut draft, owner, piece.garment, slot, Some(piece.state))?;
        }
    }
    let after = Wardrobe::read(&draft, owner)?;
    let raw = draft.section_bytes(APPEARANCE).ok_or("Missing appearance.")?;
    let rows = original_rows(raw_at(raw, &path)?)?;
    if before.active != after.active || before.active_record != after.active_record
        || !after.rows.starts_with(&before.rows)
        || after.rows[before.rows.len()..].iter().any(|r| r.equipped)
        || !before.slots.iter().map(|s| (s.key, &s.record)).eq(after.slots.iter().map(|s| (s.key, &s.record)))
        || !pieces.iter().all(|&p| (npc_clothing::inventory_slot(owner, p.garment).is_none() || after.owned.contains_key(&p.garment))
            && layers::row(owner, p,hidden).is_ok_and(|r| rows.contains(&r.as_ref()))) {
        return Err("The saved layers failed verification. Nothing changed.".into());
    }
    *save = draft;
    Ok(pieces.len())
}

// Copy the supported layers of a named outfit to the unsaved look. Keep the
// source outfit intact and publish only after all three representations agree.
pub(super) fn wear_from_outfit(
    save: &mut Save, owner: Owner, key: u32, pieces: &[Piece],
) -> Result<(), String> {
    let before = Wardrobe::read(save, owner)?;
    let source = before.slots.iter().find(|s| s.key == key && s.key != before.active)
        .ok_or("Choose a saved outfit that is not currently worn.")?;
    if pieces.is_empty() {
        return Err("Choose an NPC piece first.".into());
    }
    let hidden = layers::read(save,&before,&source.record);
    let mut layers = BTreeSet::new();
    for &piece in pieces {
        if !source.record.pieces.contains(&piece)
            || !render_states(owner, piece.garment).contains(&piece.state)
        {
            return Err("This outfit changed or has no matching appearance. Select it again.".into());
        }
        let layer = npc_clothing::inventory_slot(owner, piece.garment)
            .ok_or("This piece has no clothing layer.")?;
        if !layers.insert(layer) {
            return Err("Two pieces use the same layer. Pick one of them individually.".into());
        }
    }
    let mut draft = save.clone();
    let cache_path = format!("{PLAYERS}/{}/{CACHE}", before.player_index);
    for &piece in pieces {
        let already_worn = before.active_record.as_ref()
            .is_some_and(|(_, look)| look.pieces.contains(&piece))
            && clothing::linked(&draft, owner, piece.garment, piece.state)?;
        if already_worn {
            let record = layers::row(owner,piece,&hidden)?;
            if !layers::replace(&mut draft, &before, WORN, piece, &record)? {
                place_render_record(&mut draft, owner, piece.garment, &record)?;
            }
        } else {
            wear_rendered(&mut draft, owner, piece)?;
        }
    }
    let after = Wardrobe::read(&draft, owner)?;
    if before.active != after.active || !before.slots.iter().map(|s| (s.key, &s.record))
        .eq(after.slots.iter().map(|s| (s.key, &s.record))) {
        return Err("A saved outfit would change. Nothing applied.".into());
    }
    let raw = draft.section_bytes(APPEARANCE).ok_or("Missing appearance.")?;
    let rows = original_rows(raw_at(raw, &cache_path)?)?;
    for &piece in pieces {
        if !after.active_record.as_ref().is_some_and(|(_, look)| look.pieces.contains(&piece))
            || !clothing::linked(&draft, owner, piece.garment, piece.state)?
            || !layers::row(owner,piece,&hidden).is_ok_and(|record| rows.contains(&record.as_ref()))
        {
            return Err("Could not verify every worn piece. Nothing applied.".into());
        }
    }
    if draft.revision() == save.revision() {
        return Err("Already wearing the selected pieces.".into());
    }
    *save = draft;
    Ok(())
}

fn wear_dook_party(save: &mut Save) -> Result<String, String> {
    let outfit = npc_clothing::outfits().iter().find(|o| o.id == "dook" && o.outfit == 3)
        .ok_or("Dook’s party outfit is unavailable.")?;
    let mut draft = save.clone();
    for piece in outfit.pieces() {
        wear_rendered(&mut draft, Owner::Jason, piece)?;
    }
    *save = draft;
    Ok("Dook’s party outfit staged on Jason’s current look.".into())
}

fn place_render_record(save: &mut Save, owner: Owner, garment: u32, record: &str) -> Result<(), String> {
    let player = Wardrobe::read(save, owner)?.player_index;
    let pointer = format!("{PLAYERS}/{player}/{CACHE}");
    let raw = save.section_bytes(APPEARANCE).ok_or("Missing appearance.")?;
    let cache = raw_at(raw, &pointer)?;
    let mut rows = original_rows(cache)?;
    // Row 22 can be occupied on Lucia. Never clear it or use it as the
    // empty template unless the entire record has the stock blank shape.
    if rows.len() < 23 { return Err("Incomplete appearance layout.".into()); }
    let reserved = (12..=22).rev().map(|i| rows[i]).find(|row| {
        serde_json::from_str::<Value>(row).is_ok_and(|v| is_reserved_blank(&v))
    });
    let mut existing = rows.iter().enumerate().filter_map(|(index, row)|
        (layers::row_garment(row) == Ok(garment)).then_some(index));
    let previous = existing.next();
    if existing.next().is_some() || previous.is_some_and(|index| index < 12 || index == 22) {
        return Err("Conflicting appearance records for this garment.".into());
    }
    if previous.is_some_and(|index| rows[index] == record) && garment != PENDANT {
        return Ok(());
    }
    let preferred = match garment {
        0x2413b688 => 17,
        0xac629c44 => 18,
        PENDANT | 0x4928ba55 => 19,
        0xf612293f => 20,
        0x6c1832c8 => 21,
        0x6e642a0a => 23,
        0x74147033 => 24,
        _ => 19,
    };
    let available = |index: usize| reserved.is_some_and(|blank| rows.get(index) == Some(&blank));
    let position = if available(preferred) || (preferred >= 23 && preferred == rows.len()) {
        preferred
    } else {
        (12..22).find(|&index| available(index)).or(previous)
            .or_else(|| (23..rows.len()).find(|&index| available(index)))
            .unwrap_or(rows.len())
    };
    if position >= 128 {
        return Err("This appearance has no free space.".into());
    }
    if let Some(index) = previous.filter(|&index| index != position) {
        rows[index] = reserved.ok_or("Cannot relocate an occupied entry without a blank template.")?;
    }
    if position == rows.len() {
        rows.push(record);
    } else {
        rows[position] = record;
    }
    let replacement = format!("[{}]", rows.join(","));
    let at = cache.as_ptr() as usize - raw.as_ptr() as usize;
    let mut bytes = raw.to_vec();
    bytes.splice(at..at + cache.len(), replacement.bytes());
    let next = save.with_section_from_draft(APPEARANCE, bytes, save.byte_len())?;
    if raw_at(next.section_bytes(APPEARANCE).ok_or("Missing appearance.")?, &pointer)? != replacement {
        return Err("Could not verify the appearance edit.".into());
    }
    *save = next;
    Ok(())
}

fn apply_layer(save: &mut Save, owner: Owner, piece: Piece, change: Change) -> Result<(), String> {
    let Piece {
        garment: target,
        state,
    } = piece;
    let Change {
        player,
        index,
        prior,
        ..
    } = change;
    let path = format!("{PLAYERS}/{player}");
    let active = format!("{path}/{RECORDS}/{index}/{KITS}");
    let render = format!("{path}/{CACHE}");
    let mut expected = save.section_json(APPEARANCE)?;
    let raw = save
        .section_bytes(APPEARANCE)
        .ok_or("Missing appearance.")?;
    let patched = update_arrays(raw, &active, &render, &change, target)?;
    *expected.pointer_mut(&active).ok_or("Missing outfit.")? = Value::Array(change.kits);
    *expected
        .pointer_mut(&render)
        .ok_or("Missing appearance cache.")? = Value::Array(change.cache);
    let mut next = save.with_section_from_draft(APPEARANCE, patched, save.byte_len())?;
    clothing::link_npc(&mut next, owner, target, state, prior)?;
    if next.section_json(APPEARANCE)? != expected || !clothing::linked(&next, owner, target, state)?
    {
        return Err("Could not verify this piece. No changes applied.".into());
    }
    *save = next;
    Ok(())
}
#[derive(Debug, PartialEq, Eq)]
struct Evidence {
    inventory: usize,
    equipped: bool,
    worn: bool,
    saved: Vec<usize>,
    cache: Option<usize>,
}
fn inspect(save: &Save, view: &Wardrobe, id: u32) -> Result<Evidence, String> {
    let (_, slot, _) = item(id)?;
    let doc = save.section_json(APPEARANCE)?;
    let cache = doc
        .pointer(PLAYERS)
        .and_then(|p| p[view.player_index][CACHE].as_array())
        .ok_or("No readable appearance data.")?;
    let has = |look: &Outfit| look.pieces.iter().any(|p| p.garment == id);
    Ok(Evidence {
        inventory: view
            .rows
            .iter()
            .filter(|r| r.garment == id && r.slot == slot)
            .count(),
        equipped: clothing::linked(save, Owner::Jason, id, BASE)?,
        worn: view.active_record.as_ref().is_some_and(|(_, r)| has(r)),
        saved: view
            .slots
            .iter()
            .filter(|s| has(&s.record))
            .map(|s| s.number)
            .collect(),
        cache: cache
            .iter()
            .position(|r| hash(&r[GARMENT]["$data"]) == Ok(id)),
    })
}

// A remembered category item can differ from the equipped item by design.
// Only offer the isolated experiment for an already worn pair of Dook jeans.
fn jeans_reference(save:&Save)->Result<(usize,u32,u32),String>{
    let view=Wardrobe::read(save,Owner::Jason)?;
    let mut active=view.rows.iter().filter(|r|r.equipped && r.slot==BOTTOMS);
    let item=active.next().ok_or("No equipped bottoms.")?.garment;
    if !jeans(item) || active.next().is_some() || !clothing::linked(save,Owner::Jason,item,BASE)?
        || !view.active_record.as_ref().is_some_and(|(_,r)|r.pieces.contains(&Piece{garment:item,state:BASE})) {
        return Err("Equip one pair of Dook’s jeans first.".into());
    }
    let doc=save.section_json(pools::SECTION)?;
    let rows=doc.pointer(pools::CATEGORY_ITEMS).and_then(Value::as_array).ok_or("No outfit categories.")?;
    let mut found=rows.iter().enumerate().filter(|(_,r)|
        game_word(&r["$0x3e226822"])==Some(Owner::Jason.inventory_key()) &&
        game_word(&r["$0x91e5dfe8"])==Some(pools::BOTTOMS_CATEGORY));
    let (i,r)=found.next().ok_or("No existing bottoms reference.")?;
    let old=game_word(&r["$0x29162931"]).ok_or("Missing category item.")?;
    if found.next().is_some() || old==item || !view.rows.iter().any(|r|r.slot==BOTTOMS && r.garment==old && !r.equipped) {
        return Err("No single previous pair to update.".into());
    }
    Ok((i,old,item))
}

fn sync_jeans(save:&mut Save)->Result<String,String>{
    let (i,_,item)=jeans_reference(save)?;
    let path=format!("{}/{i}/$0x29162931",pools::CATEGORY_ITEMS);
    let mut expected=save.section_json(pools::SECTION)?;
    let value=json!(item as i32);
    *expected.pointer_mut(&path).ok_or("Missing reference.")?=value.clone();
    let mut next=save.clone();
    next.patch_section(pools::SECTION,&[(&path,value)])?;
    if next.section_json(pools::SECTION)?!=expected ||
        next.section_bytes(APPEARANCE)!=save.section_bytes(APPEARANCE) ||
        next.section_bytes(INVENTORY)!=save.section_bytes(INVENTORY) {
        return Err("Could not verify the bottoms reference.".into())
    }
    *save=next;
    Ok("Jason’s script reference now points to Dook’s jeans. Test on a spare copy.".into())
}

pub(crate) fn panel(ui: &mut eframe::egui::Ui, save: &mut Save) -> Option<Result<String, String>> {
    use crate::studio_ui::*;
    let mut action = None;
    surface(12).show(ui,|ui|{
        ui.set_min_width(ui.available_width());
        ui.strong("NPC pieces on Jason");
        ui.colored_label(AMBER,"Use a spare save. These pieces may not appear in your wardrobe.");
        ui.label(NPC_LAYER_NOTE);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Wear Dook’s party outfit").clicked() {
                action = Some(wear_dook_party(save));
            }
            Console::PlayStation.confirmed(ui, "The outfit appeared on Jason. Player clothing can show through.");
        });
        ui.horizontal_wrapped(|ui|{
            match plan(save,PENDANT) {
                Ok(c)=>{
                    let repair=pendant_relink(save,&c).unwrap_or(false);
                    if repair {
                        ui.colored_label(AMBER,"The outfit uses Kodak’s chain, but the inventory disagrees. Repair updates only Jason’s equipped necklace and wear state.");
                    }
                    if ui.add(primary(if repair {"Repair necklace link"} else {"Wear Kodak’s chain"})).clicked(){
                        action=Some(wear_rendered(save,Owner::Jason,Piece{garment:PENDANT,state:BASE}).map(|_|"Kodak’s chain staged on the current look.".into()));
                    }
                    if !repair {
                        Console::PlayStation.confirmed(ui, "The chain appeared on the Kodak look. Changing jewelry can remove it.");
                    }
                    if let Some(id)=c.prior && id!=PENDANT {
                        let name=super::ui::garment_name(id,Owner::Jason);
                        ui.label(format!("Replaces {}",name.split(", style").next().unwrap_or(&name)));
                    }
                }
                Err(msg)=>{ui.label(msg);}
            }
        });
        ui.collapsing("Dook’s jeans",|ui|{
            ui.label("Apply one of Dook’s three jeans styles to the current look.");
            if let Ok((_,old,_))=jeans_reference(save) {
                let name=super::ui::garment_name(old,Owner::Jason);
                ui.label(format!("The script still references {name}. This experiment changes only that reference."));
                if ui.add_enabled(action.is_none(),eframe::egui::Button::new("Match bottoms to Dook’s jeans")).clicked(){
                    action=Some(sync_jeans(save));
                }
            }
            for (id,label) in DOOK {
                ui.horizontal_wrapped(|ui|match plan(save,id) {
                    Ok(c)=>{
                        if ui.add_enabled(action.is_none(),eframe::egui::Button::new(label)).clicked(){
                            action=Some(wear_rendered(save,Owner::Jason,Piece{garment:id,state:BASE}).map(|_|format!("Dook’s jeans staged ({label}). Check the fit after loading.")));
                        }
                        if matches!(id, 0xc3eec7e4 | 0x4928ba55) {
                            Console::PlayStation.confirmed(ui, "This style appeared on Jason’s current look.");
                        }
                        if let Some(old)=c.prior && old!=id {
                            let name=super::ui::garment_name(old,Owner::Jason);
                            ui.label(format!("Replaces {}",name.split(", style").next().unwrap_or(&name)));
                        }
                    }
                    Err(reason)=>{ui.label(format!("{label} · {reason}"));}
                });
            }
        });
        ui.collapsing("Check what survived a reload",|ui|{
            let Ok(view)=Wardrobe::read(save, Owner::Jason) else {ui.label("No readable wardrobe.");return;};
            ui.label("Reopen a fresh export saved in-game for a real readback. This shows the open draft only. A stored item can still be missing from the closet.");
            for (id,label) in [(PENDANT,"Kodak’s chain"),(DOOK[0].0,"Dook · Blue"),(DOOK[1].0,"Dook · Dark blue"),(DOOK[2].0,"Dook · Distressed")] {
                ui.horizontal_wrapped(|ui|{
                    ui.strong(label).on_hover_text(format!("{id:08X}"));
                    match inspect(save,&view,id) {
                        Err(msg)=>{ui.label(msg);}
                        Ok(info)=>{
                            let state=match (info.inventory,info.equipped) {
                                (0,_)=>"Missing from inventory",
                                (1,true)=>"Equipped",
                                (1,false)=>"Stored",
                                _=>"Duplicate rows",
                            };
                            ui.colored_label(ICE,state);
                            if info.worn {ui.label("Current outfit");}
                            if !info.saved.is_empty(){ui.label(format!("Saved outfits {:?}",info.saved));}
                            if let Some(i)=info.cache {ui.label(format!("Render row {i}"));}
                        }
                    }
                });
            }
        });
        ui.collapsing("Silver Sovereign comparison",|ui|{
            ui.label("This kept the original silver coin.");
            match plan(save,SOVEREIGN){
                Err(reason)=>{ui.label(reason);}
                Ok(_) => {
                    if ui.add_enabled(action.is_none(),eframe::egui::Button::new("Repeat Sovereign test")).clicked() {
                        action=Some(wear(save,SOVEREIGN).map(|_|"Sovereign comparison staged.".into()));
                    }
                }
            }
        });
    });
    ui.add_space(6.);
    action
}

pub(crate) fn lucia_panel(
    ui: &mut eframe::egui::Ui,
    save: &mut Save,
) -> Option<Result<String, String>> {
    use crate::studio_ui::*;
    let mut action = None;
    ui.collapsing("Wear NPC pieces on Lucia", |ui| {
        ui.label("Links one piece to Lucia’s inventory and current outfit. Keeps her head and named outfits.");
        ui.colored_label(AMBER, "Experimental · May not appear in game.");
        for (id, _, label) in LUCIA {
            ui.push_id(id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let preview = plan(save, id);
                    if ui
                        .add_enabled(
                            preview.is_ok() && action.is_none(),
                            eframe::egui::Button::new(label),
                        )
                        .clicked()
                    {
                        action = Some(wear_rendered(save, Owner::Lucia, Piece { garment: id, state: BASE }).map(|_| {
                            format!(
                                "{label} staged on the current look. Test on a spare manual slot."
                            )
                        }));
                    }
                    match preview {
                        Ok(c) => {
                            if let Some(old) = c.prior {
                                let name = super::ui::garment_name(old, Owner::Lucia);
                                ui.colored_label(
                                    PINK,
                                    format!(
                                        "Replaces {}",
                                        name.split(", style").next().unwrap_or(&name)
                                    ),
                                );
                            } else {
                                ui.colored_label(ICE, "Free layer");
                            }
                        }
                        Err(reason) => {
                            ui.label(reason);
                        }
                    }
                });
            });
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Package;
    #[test]
    fn reconstructed_boobie_jeans_are_available_for_jason() {
        let garment = 0xce3c567f;
        assert!(render_states(Owner::Jason, garment).contains(&BASE));
        assert!(render_states(Owner::Lucia, garment).is_empty());
    }
    // A worn-kit ID alone did not display the jeans on PS5. Inspect every
    // character's cache, including overflow, without exporting any save data.
    #[test]
    #[ignore = "read-only local NPC render donor search"]
    fn local_party_render_search() {
        let paths = std::env::var_os("VICE_RENDER_INPUTS").unwrap();
        let mut wants = BTreeMap::<u32, BTreeSet<u32>>::new();
        for outfit in npc_clothing::outfits().iter()
            .filter(|o| matches!(o.id.as_str(), "dook" | "boobie_ike"))
        {
            for p in outfit.pieces() {
                wants.entry(p.garment).or_default().insert(p.state);
            }
        }
        assert!(wants.contains_key(&0x4928ba55));
        let mut checked = 0;
        for (file, path) in std::env::split_paths(&paths).enumerate() {
            let pkg = Package::open(&path).unwrap();
            for slot in 0..pkg.slots.len() {
                let save = Save::load(&pkg.read_slot(slot).unwrap()).unwrap();
                let doc = save.section_json(APPEARANCE).unwrap();
                for (actor, p) in doc.pointer(PLAYERS).unwrap().as_array().unwrap().iter().enumerate() {
                    for (row, r) in p[CACHE].as_array().unwrap().iter().enumerate() {
                        let id = hash(&r[GARMENT]["$data"]).unwrap();
                        let Some(states) = wants.get(&id) else { continue };
                        for style in r["$0xebacf18c"].as_array().unwrap() {
                            let state = hash(&style[STATE]["$data"]).unwrap();
                            let assets = &style["$0xe7cb9e1b"];
                            let fields = ["$0x41acf8eb", "$0xead733fc", "$0xd689b17f", "$0x9d1000d8"]
                                .map(|k| assets[k]["$data"].as_str().unwrap_or("missing"));
                            println!("file {file} slot {slot} actor {actor} row {row} item {id:08x} state {state:08x} exact={} resources={fields:?}", states.contains(&state));
                        }
                    }
                }
                checked += 1;
            }
        }
        assert!(checked > 0);
        println!("Checked {checked} slots for {} garments", wants.len());
    }
    #[test]
    fn every_direct_wear_pair_is_reopened_with_its_own_state() {
        let fixture = include_bytes!("../fixtures/wardrobe-equipped-story.jsav");
        for owner in [Owner::Jason, Owner::Lucia] {
            let mut s = Save::load(fixture).unwrap();
            let view = Wardrobe::read(&s, owner).unwrap();
            let player = format!("{PLAYERS}/{}", view.player_index);
            let path = format!("{player}/{CACHE}");
            let active = format!(
                "{player}/{RECORDS}/{}/{KITS}",
                view.active_record.unwrap().0
            );
            // The synthetic story starts without any rendering payload or Jason clothes.
            let blank = json!({(GARMENT):{"$data":"0x00000000"}});
            s.patch_section(
                APPEARANCE,
                &[
                    (&path, Value::Array(vec![blank; 23])),
                    (
                        &active,
                        json!([{(GARMENT):{"$data":"0x89abcdef"},(STATE):{"$data":"0x44e21c90"}}]),
                    ),
                ],
            )
            .unwrap();
            let index = view.inventory_index;
            s.patch_section(
                INVENTORY,
                &[(
                    &format!("{INV_PLAYERS}/{index}/$0x9098d12e/$0x63b44f39"),
                    json!(vec![false; view.rows.len()]),
                )],
            )
            .unwrap();
            let mut count = 0;
            let mut pieces = 0;
            let mut variants = 0;
            for (id, _) in npc_clothing::inventory_candidates(owner) {
                let Some(states) = direct_states(owner, id) else {
                    continue;
                };
                pieces += 1;
                for &state in states {
                    let piece = Piece { garment: id, state };
                    let mut trial = s.clone();
                    wear_piece(&mut trial, owner, piece)
                        .unwrap_or_else(|e| panic!("{owner:?} {id:08x} {state:08x} {e}"));
                    let copy = Save::load(&trial.bytes()).unwrap();
                    assert!(clothing::linked(&copy, owner, id, state).unwrap());
                    let fresh = Wardrobe::read(&copy, owner).unwrap();
                    assert_eq!(fresh.active_record.unwrap().1.pieces.last(), Some(&piece));
                    assert!(
                        fresh
                            .slots
                            .iter()
                            .zip(&view.slots)
                            .all(|(a, b)| a.record == b.record)
                    );
                    count += 1;
                    variants += usize::from(state != BASE);
                }
            }
            println!(
                "{owner:?} tested {pieces} distinct NPC items, {count} states, {variants} non-base"
            );
            assert!(pieces > 100 && count >= pieces && variants > 0);
        }
        assert!(direct_states(Owner::Lucia, PENDANT).is_none());
        assert!(
            direct_states(Owner::Jason, PENDANT)
                .unwrap()
                .contains(&BASE)
        );
    }

    #[test]
    #[ignore = "read-only source, local wardrobe round trip"]
    fn saved_piece_can_be_worn_replaced_and_undone_without_losing_the_outfit() {
        use crate::session::{Draft, Source};
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PENDANT_SOURCE").unwrap());
        let source = Source::open(&input).unwrap();
        let mut d = Draft::load(&source, 0).unwrap();
        let orig = d.save.bytes();
        let j = Owner::Jason;
        let v = Wardrobe::read(&d.save, j).unwrap();
        let slot = v
            .slots
            .iter()
            .find(|s| {
                s.key != v.active
                    && s.record.flag == 0
                    && !s.record.empty()
                    && s.record
                        .pieces
                        .iter()
                        .all(|p| v.garment_slot(p.garment).is_some())
            })
            .unwrap();
        let mut edited = slot.record.clone();
        let belt = Piece {
            garment: DOOK[0].0,
            state: BASE,
        };
        let chain = Piece {
            garment: PENDANT,
            state: BASE,
        };
        for piece in [belt, chain] {
            v.stage_npc_piece(&mut edited, piece, None).unwrap();
        }
        Wardrobe::apply_composition(
            &mut d.save,
            j,
            slot.key,
            &slot.record,
            &edited,
            &BTreeSet::new(),
        )
        .unwrap();
        d.changed();
        let before = Wardrobe::read(&d.save, j).unwrap();
        let target = before.slots.iter().find(|s| s.key == slot.key).unwrap();
        for piece in [chain, belt] {
            assert!(target.record.pieces.contains(&piece));
            wear_piece(&mut d.save, j, piece).unwrap();
        }
        d.changed();
        let first = d.save.bytes();
        for id in [DOOK[1].0, DOOK[2].0, 0xaddc063d, belt.garment] {
            wear_piece(
                &mut d.save,
                j,
                Piece {
                    garment: id,
                    state: BASE,
                },
            )
            .unwrap();
            assert!(clothing::linked(&d.save, j, id, BASE).unwrap());
            assert!(clothing::linked(&d.save, j, PENDANT, BASE).unwrap());
        }
        d.changed();
        let fresh = Wardrobe::read(&d.save, j).unwrap();
        let regular = Piece {
            garment: 0xf454bfe1,
            state: BASE,
        };
        fresh.change_worn(&mut d.save, chain, regular).unwrap();
        let regular_view = Wardrobe::read(&d.save, j).unwrap();
        regular_view
            .change_worn(&mut d.save, regular, chain)
            .unwrap();
        d.changed();
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("wear.zip");
        d.export(&source, output.clone()).unwrap();
        let pkg = Package::open(&output).unwrap();
        let again = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        assert!(again.bytes() == d.save.bytes());
        let checked = Wardrobe::read(&again, j).unwrap();
        assert!(
            checked
                .slots
                .iter()
                .zip(&before.slots)
                .all(|(a, b)| a.record == b.record)
        );
        assert_eq!(inspect(&again, &checked, PENDANT).unwrap().cache, Some(17));
        assert!(clothing::linked(&again, j, PENDANT, BASE).unwrap());
        assert!(clothing::linked(&again, j, belt.garment, BASE).unwrap());
        assert!(
            inventory_rows(&again, Owner::Lucia).unwrap()
                == inventory_rows(&Save::load(&orig).unwrap(), Owner::Lucia).unwrap()
        );
        let mut saw_first = false;
        while d.can_undo() {
            d.undo().unwrap();
            saw_first |= d.save.bytes() == first;
        }
        assert!(
            saw_first && d.save.bytes() == orig && source.package.read_slot(0).unwrap() == orig
        );
    }
    fn assert_preserved(before: &Save, after: &Save, target: u32) {
        let change = plan(before, target).unwrap();
        let path = format!("{PLAYERS}/{}/{}", change.player, CACHE);
        let cache = |s: &Save| {
            original_rows(raw_at(s.section_bytes(APPEARANCE).unwrap(), &path).unwrap())
                .unwrap()
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let mut expected = cache(before);
        if let Some(i) = change.insert_at {
            let row = source_row(target).unwrap();
            if i == expected.len() {
                expected.push(row)
            } else {
                expected[i] = row
            }
        }
        assert!(expected == cache(after), "Unrelated render data changed");
    }
    #[test]
    fn repeated_fields_survive_worn_and_render_changes() {
        let raw = br#"{"w":[{"a":1,"a":2},{"old":0}],"c":[{"b":1,"b":2}],"end":1}"#;
        let change = Change {
            player: 0,
            index: 0,
            kits: vec![json!({"new":1})],
            cache: vec![],
            prior: None,
            outgoing: Some(1),
            insert_at: Some(1),
        };
        let after = update_arrays(raw, "/w", "/c", &change, PENDANT).unwrap();
        let expected = format!(
            r#"{{"w":[{{"a":1,"a":2}},{{"new":1}}],"c":[{{"b":1,"b":2}},{}],"end":1}}"#,
            source_row(PENDANT).unwrap()
        );
        assert_eq!(after, expected.as_bytes());
        for (id, _, _) in LUCIA {
            let v: Value = serde_json::from_str(&source_row(id).unwrap()).unwrap();
            assert_eq!(v, item(id).unwrap().2);
        }
    }
    #[test]
    fn record_is_anchored_to_the_base_state_and_own_layer() {
        for (id, slot, _) in LUCIA {
            let (owner, found, _) = item(id).unwrap();
            assert_eq!(owner, Owner::Lucia);
            assert_eq!(found, slot);
        }
        let r = render().unwrap();
        assert_eq!(r.as_object().unwrap().len(), 12);
        assert!(r.to_string().contains("0x4a2f7f1d"));
        assert!(!npc_clothing::player_item(Owner::Jason, PENDANT));
        assert_eq!(clothing::catalogue()[&0xf454bfe1].slot, NECK);
    }
    #[test]
    #[ignore = "local unlinked necklace test ZIP, read only"]
    fn local_unlinked_necklace() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PENDANT_SOURCE").unwrap());
        let untouched = std::fs::read(&input).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial.zip");
        std::fs::write(&path,&untouched).unwrap();
        let pkg = Package::open(&path).unwrap();
        assert_eq!(pkg.slots.len(),1);
        let original = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let intact=std::env::var_os("VICE_INTACT_KODAK").is_some();
        assert_eq!(pendant_relink(&original, &plan(&original,PENDANT).unwrap()).unwrap(),!intact);
        let mut copy = original.clone();
        wear(&mut copy,PENDANT).unwrap();
        let mut reopened = Save::load(&copy.bytes()).unwrap();
        if intact {
            assert_preserved(&original,&reopened,PENDANT);
            let view=Wardrobe::read(&reopened,Owner::Jason).unwrap();
            let ptr=format!("{PLAYERS}/{}/{CACHE}",view.player_index);
            let rows=|save:&Save|original_rows(raw_at(save.section_bytes(APPEARANCE).unwrap(),&ptr).unwrap()).unwrap().into_iter().map(str::to_owned).collect::<Vec<_>>();
            let before=rows(&original);
            let after=rows(&reopened);
            assert_eq!(before.len(),25);
            assert_eq!(after.len(),26);
            assert!(before==after[..25]);
        }else{
            assert!(original.section_bytes(APPEARANCE)==reopened.section_bytes(APPEARANCE));
        }
        assert!(clothing::linked(&reopened,Owner::Jason,PENDANT,BASE).unwrap());
        assert_eq!(inventory_rows(&original,Owner::Lucia).unwrap(),inventory_rows(&reopened,Owner::Lucia).unwrap());
        let bytes=reopened.bytes();
        assert!(wear(&mut reopened,PENDANT).is_err());
        assert_eq!(bytes,reopened.bytes());
        let identity=pkg.return_identity().unwrap();
        let verify_export=|draft:&Save,name:&str|{
            let path=dir.path().join(name);
            pkg.export_selected_workspace(0,&draft.bytes(),&path).unwrap();
            let result=Package::open(&path).unwrap();
            assert_eq!(result.slots.len(),1);
            assert_eq!(result.return_identity().unwrap(),identity);
            assert!(result.read_slot(0).unwrap()==draft.bytes());
            path
        };
        let linked_path=verify_export(&reopened,"linked.zip");
        // Isolate cache placement on the early Kodak fixture. Swap raw tokens,
        // preserving duplicated JSON keys and all three source item lists.
        if let Some(dest)=std::env::var_os("VICE_KODAK_PLACEMENT_COPY") {
            assert!(intact,"Use an intact pre-chain export for this experiment");
            let jason=Wardrobe::read(&reopened, Owner::Jason).unwrap();
            let pointer=format!("{PLAYERS}/{}/{CACHE}",jason.player_index);
            let appearance=reopened.section_bytes(APPEARANCE).unwrap();
            let cache=raw_at(appearance,&pointer).unwrap();
            let mut rows=original_rows(cache).unwrap();
            let key=|r:&str|hash(&serde_json::from_str::<Value>(r).unwrap()[GARMENT]["$data"]).unwrap();
            assert_eq!(rows.len(),26);
            assert_eq!(key(rows[14]),0x443db09c);
            assert_eq!(key(rows[19]),0x39f2ab3d);
            assert_eq!(key(rows[22]),0);
            assert_eq!(key(rows[25]),PENDANT);
            rows.swap(19,25);
            let mut data=appearance.to_vec();
            let at=cache.as_ptr() as usize-appearance.as_ptr() as usize;
            let payload=format!("[{}]",rows.join(","));
            assert_eq!(payload.len(),cache.len());
            data[at..at+cache.len()].copy_from_slice(payload.as_bytes());
            let moved=reopened.with_section_from_draft(APPEARANCE,data,reopened.byte_len()).unwrap();
            let check=Save::load(&moved.bytes()).unwrap();
            let mut expected=reopened.section_json(APPEARANCE).unwrap();
            expected.pointer_mut(&pointer).unwrap().as_array_mut().unwrap().swap(19,25);
            assert!(check.section_json(APPEARANCE).unwrap()==expected);
            assert!(check.section_bytes(INVENTORY)==reopened.section_bytes(INVENTORY));
            assert!(check.section_bytes(pools::SECTION)==reopened.section_bytes(pools::SECTION));
            assert!(clothing::linked(&check,Owner::Jason,PENDANT,BASE).unwrap());
            let out=verify_export(&check,"placement.zip");
            let mut f=std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(),&mut f).unwrap();
            f.sync_all().unwrap();
        }
        if let Some(dest)=std::env::var_os("VICE_LINKED_COPY"){
            let mut f=std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(linked_path).unwrap(),&mut f).unwrap();
            f.sync_all().unwrap();
        }
        // Research-only branch. No normal editor path writes this category.
        if let Some(dest)=std::env::var_os("VICE_CATEGORY_COPY"){
            use crate::wardrobe::pools::{SECTION,CATEGORY_ITEMS,NECKLACE_CATEGORY,category_items};
            let mut alternate=reopened.clone();
            let mut expected=alternate.section_json(SECTION).unwrap();
            let mut refs=category_items(&expected,Owner::Jason).unwrap();
            assert!(!refs.iter().any(|(k,_)| *k==NECKLACE_CATEGORY));
            let row=json!({"$0x3e226822":Owner::Jason.inventory_key(),"$0x91e5dfe8":NECKLACE_CATEGORY as i32,"$0x29162931":PENDANT as i32});
            expected.pointer_mut(CATEGORY_ITEMS).unwrap().as_array_mut().unwrap().push(row.clone());
            alternate.append_array_entries(SECTION,[(CATEGORY_ITEMS,std::slice::from_ref(&row))]).unwrap();
            let checked=Save::load(&alternate.bytes()).unwrap();
            let result=checked.section_json(SECTION).unwrap();
            assert!(result==expected);
            refs.push((NECKLACE_CATEGORY,PENDANT));
            assert_eq!(category_items(&result,Owner::Jason).unwrap(),refs);
            assert!(checked.section_bytes(APPEARANCE)==original.section_bytes(APPEARANCE));
            assert!(checked.section_bytes(INVENTORY)==reopened.section_bytes(INVENTORY));
            let path=verify_export(&checked,"category.zip");
            let mut f=std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(path).unwrap(),&mut f).unwrap();
            f.sync_all().unwrap();
        }
        assert!(std::fs::read(&input).unwrap()==untouched);
    }

    #[test]
    #[ignore = "local archive and single-slot Test J, read only"]
    fn local_archive_coverage() {
        let archive = npc_clothing::archive();
        assert!(!archive.is_empty());
        let mut ids = BTreeSet::new();
        let mut linked = BTreeSet::new();
        let mut visuals = BTreeSet::new();
        let mut excluded = BTreeSet::new();
        let mut states = 0;
        for (&id, item) in archive {
            let value: Value = serde_json::from_str(item.record).unwrap();
            assert_eq!(hash(&value[GARMENT]["$data"]),Ok(id));
            for &state in &item.states {
                assert_ne!(state,0);
                assert!(value["$0xebacf18c"].as_array().unwrap().iter().any(|style|
                    hash(&style[STATE]["$data"]) == Ok(state) &&
                    hash64(&style["$0xe7cb9e1b"]["$0x41acf8eb"]["$data"]).is_some_and(|id| id != 0)
                ), "Bad drawable for {id:08x} {state:08x}");
                states += 1;
            }
        }
        for o in npc_clothing::outfits() {
            for p in o.pieces() {
                ids.insert(p.garment);
                if npc_clothing::player_item(o.body,p.garment) { continue; }
                if !named_visual(o.body,p) { excluded.insert(p.garment); continue; }
                assert!(render_record(o.body,p).is_some());
                if npc_clothing::inventory_slot(o.body,p.garment).is_some() {
                    linked.insert(p.garment);
                } else {
                    visuals.insert(p.garment);
                }
            }
        }
        println!("{} records, {states} styles, {} outfit IDs, {} linked, {} visual, {} excluded IDs",
            archive.len(), ids.len(), linked.len(), visuals.len(), excluded.len());
        assert!(linked.len()>3000);
        let input = std::path::PathBuf::from(std::env::var_os("VICE_NAMED_SOURCE").unwrap());
        let pkg = Package::open(&input).unwrap();
        let source = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        for owner in [Owner::Jason, Owner::Lucia] {
            let before = Wardrobe::read(&source, owner).unwrap();
            let slot = before.slots.iter().find(|s| s.record.flag == 0 && s.key != before.active).unwrap();
            let mut edit = Outfit::blank();
            let mut target = source.clone();
            if owner == Owner::Jason {
                for garment in [0xfe5c0d45,0xe868390f] {
                    let piece = Piece{garment,state:BASE};
                    assert!(named_visual(owner,piece), "Missing Boobie {garment:08x}");
                    assert_eq!(before.stage_npc_piece(&mut edit,piece,None).unwrap(),None);
                }
            } else {
                let piece = npc_clothing::outfits().iter().filter(|o| o.body == owner)
                    .flat_map(|o| o.pieces()).find(|&p| named_visual(owner,p)
                        && linked.contains(&p.garment) && !before.owned.contains_key(&p.garment)).unwrap();
                before.stage_npc_piece(&mut edit,piece,None).unwrap();
            }
            apply_prepared(&mut target,owner,slot.key,&slot.record,&edit,&BTreeSet::new()).unwrap();
            let saved = Save::load(&target.bytes()).unwrap();
            let after = Wardrobe::read(&saved,owner).unwrap();
            assert_eq!(before.active_record,after.active_record);
            assert_eq!(after.slots.iter().find(|s|s.key==slot.key).unwrap().record,edit);
            let path = format!("{PLAYERS}/{}/{CACHE}/22",before.player_index);
            assert_eq!(raw_at(source.section_bytes(APPEARANCE).unwrap(),&path).unwrap(),
                        raw_at(saved.section_bytes(APPEARANCE).unwrap(),&path).unwrap());
            let bytes=target.bytes();
            assert!(apply_prepared(&mut target,owner,slot.key,&slot.record,&edit,&BTreeSet::new()).is_err());
            assert!(target.bytes()==bytes);
        }
    }

    #[test]
    #[ignore]
    fn local_named_npc_outfit() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_NAMED_SOURCE").unwrap());
        let original = std::fs::read(&input).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.zip");
        std::fs::write(&path, &original).unwrap();
        let pkg = Package::open(&path).unwrap();
        assert_eq!(pkg.slots.len(), 1);
        let owner = Owner::Jason;
        let source = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let before = Wardrobe::read(&source, owner).unwrap();
        let slot = before.slots.iter().filter(|s| s.record.flag == 0 && s.key != before.active)
            .min_by_key(|s| (!s.record.empty(), s.record.label != GENERIC, s.record.pieces.len(), s.number))
            .expect("Test K requires an inactive standard outfit");
        println!("Before · {} · {} pieces", ui::outfit_name(slot.record.label), slot.record.pieces.len());
        let mut edit = Outfit::blank();
        let label = [0xd8f4b594, 0x845ad609, 0xd1e3e73e, 0x97628e9f, GENERIC].into_iter()
            .find(|label| before.labels.contains(label) && !before.slots.iter().any(|s| s.record.label == *label))
            .unwrap_or(GENERIC);
        edit.label = label;
        println!("Test K slot {} · {}", slot.number, ui::outfit_name(label));
        for (id, state) in [(0xc3eec7e4, BASE), (0xfb742b85, BASE), (0xfe65abc4, BASE),
            (0x6d82a4a8, 0x1e2f0834), (PENDANT, BASE)] {
            println!("{} · {:08x}", ui::garment_name(id, owner), id);
            assert!(render_states(owner, id).contains(&state), "Unavailable {:08x}", id);
            assert_eq!(before.stage_npc_piece(&mut edit, Piece{garment:id,state}, None).unwrap(), None);
        }
        let mut draft = source.clone();
        Wardrobe::apply_composition(&mut draft, owner, slot.key, &slot.record, &edit, &BTreeSet::new()).unwrap();
        let pre = draft.clone();
        assert!(prepare_named(&mut draft, owner, slot.key, &slot.record).is_err());
        assert!(draft.bytes() == pre.bytes());
        assert_eq!(prepare_named(&mut draft, owner, slot.key, &edit).unwrap(), 5);
        let mut combined = source.clone();
        let preset = mall_rats(&before).unwrap();
        assert_eq!(preset, edit);
        // A recipient opens the code in another clean draft, independently of the sender.
        let shared = recipe::encode(&source, &before, slot.key, &slot.record, &preset, &BTreeSet::new()).unwrap();
        let code = recipe::share_code(&shared, owner).unwrap();
        assert!(code.len() < 150);
        for input in [code.as_bytes(), shared.as_slice()] {
            let mut review=recipe::review(&source,&before,slot.key,input).unwrap();
            assert_eq!(review.visuals,5);
            let mut received=source.clone();
            review.confirm_effects(true);
            review.apply(&mut received).unwrap();
            assert!(received.bytes()==draft.bytes());
            let reopened=Save::load(&received.bytes()).unwrap();
            let view=Wardrobe::read(&reopened, owner).unwrap();
            assert_eq!(view.active_record,before.active_record);
            let record=&view.slots.iter().find(|s| s.key == slot.key).unwrap().record;
            let again=recipe::encode(&reopened,&view,slot.key,record,record,&BTreeSet::new()).unwrap();
            assert_eq!(recipe::share_code(&again,owner).unwrap(),code);
        }
        apply_prepared(&mut combined, owner, slot.key, &slot.record, &preset, &BTreeSet::new()).unwrap();
        assert!(combined.bytes() == draft.bytes());
        if let Some(reference) = std::env::var_os("VICE_NAMED_REFERENCE") {
            let k = Package::open(&std::path::PathBuf::from(reference)).unwrap();
            assert!(combined.bytes() == k.read_slot(0).unwrap(), "Test K payload changed");
        }
        let out = dir.path().join("trial.zip");
        pkg.export_selected_workspace(0, &draft.bytes(), &out).unwrap();
        let result = Package::open(&out).unwrap();
        assert_eq!(result.slots.len(), 1);
        assert_eq!(result.return_identity().unwrap(), pkg.return_identity().unwrap());
        let saved = Save::load(&result.read_slot(0).unwrap()).unwrap();
        assert!(saved.bytes() == draft.bytes());
        let checked = Wardrobe::read(&saved, owner).unwrap();
        assert_eq!(checked.active_record, before.active_record);
        assert!(checked.rows.starts_with(&before.rows));
        for old in &before.slots {
            let now = &checked.slots.iter().find(|s| s.key == old.key).unwrap().record;
            assert_eq!(now, if old.key == slot.key { &edit } else { &old.record });
        }
        for (sec, path, index) in [(INVENTORY, INV_PLAYERS, before.inventory_index), (APPEARANCE, PLAYERS, before.player_index)] {
            let sibling = format!("{path}/{}", 1-index);
            assert_eq!(raw_at(source.section_bytes(sec).unwrap(), &sibling).unwrap(),
                raw_at(saved.section_bytes(sec).unwrap(), &sibling).unwrap());
        }
        for (id, body) in source.section_bodies() {
            if ![APPEARANCE, INVENTORY].contains(&id) {
                assert!(saved.section_bytes(id) == Some(body));
            }
        }
        let mut repeat = saved.clone();
        prepare_named(&mut repeat, owner, slot.key, &edit).unwrap();
        assert!(repeat.bytes() == saved.bytes());
        wear_from_outfit(&mut repeat, owner, slot.key, &edit.pieces).unwrap();
        let again = Save::load(&repeat.bytes()).unwrap();
        let worn = Wardrobe::read(&again, owner).unwrap().active_record.unwrap().1;
        assert!(edit.pieces.iter().all(|piece| worn.pieces.contains(piece)));
        assert!(std::fs::read(input).unwrap() == original);
        if let Some(dest) = std::env::var_os("VICE_NAMED_COPY") {
            let mut file = std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(), &mut file).unwrap();
            file.sync_all().unwrap();
        }
    }

    #[test]
    #[ignore = "local single-slot source, no export outside the temporary directory"]
    fn local_saved_outfit_layers() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PARTY_SOURCE").unwrap());
        let original = std::fs::read(&input).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.zip");
        std::fs::write(&path, &original).unwrap();
        let pkg = Package::open(&path).unwrap();
        let mut save = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let owner = Owner::Jason;
        let view = Wardrobe::read(&save, owner).unwrap();
        let slot = view.slots.iter().find(|s| s.key != view.active && s.record.flag == 0
            && !s.record.empty() && s.record.pieces.iter().all(|p| view.garment_slot(p.garment).is_some())).unwrap();
        let jeans = Piece { garment: DOOK[0].0, state: BASE };
        let pendant = Piece { garment: PENDANT, state: BASE };
        let mut outfit = slot.record.clone();
        for p in [jeans, pendant] {
            view.stage_npc_piece(&mut outfit, p, None).unwrap();
        }
        Wardrobe::apply_composition(&mut save, owner, slot.key, &slot.record, &outfit, &BTreeSet::new()).unwrap();
        let before = save.clone();
        for invalid in [vec![jeans, jeans], vec![pendant, Piece { garment: DOOK[1].0, state: BASE }]] {
            assert!(wear_from_outfit(&mut save, owner, slot.key, &invalid).is_err());
            assert!(save.bytes() == before.bytes());
        }
        for order in [[jeans, pendant], [pendant, jeans]] {
            let mut draft = before.clone();
            wear_from_outfit(&mut draft, owner, slot.key, &order).unwrap();
            let result = Save::load(&draft.bytes()).unwrap();
            let checked = Wardrobe::read(&result, owner).unwrap();
            assert_eq!(checked.slots.iter().find(|s| s.key == slot.key).unwrap().record, outfit);
            assert!(inventory_rows(&result, Owner::Lucia).unwrap() == inventory_rows(&before, Owner::Lucia).unwrap());
            for p in order {
                assert!(checked.active_record.as_ref().unwrap().1.pieces.contains(&p));
                assert!(clothing::linked(&result, owner, p.garment, p.state).unwrap());
            }
            assert!(wear_from_outfit(&mut draft, owner, slot.key, &order).is_err());
            assert!(draft.bytes() == result.bytes());
        }
        wear_from_outfit(&mut save, owner, slot.key, &[jeans]).unwrap();
        wear_from_outfit(&mut save, owner, slot.key, &[jeans, pendant]).unwrap();
        assert!(std::fs::read(input).unwrap() == original);
    }

    #[test]
    #[ignore = "private single-slot Jason source and confirmed dark-jeans reference"]
    fn local_cross_patch_jeans() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PARTY_SOURCE").unwrap());
        let original = std::fs::read(&input).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.zip");
        std::fs::write(&path, &original).unwrap();
        let pkg = Package::open(&path).unwrap();
        assert_eq!(pkg.slots.len(), 1);
        let source = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let owner = Owner::Jason;
        let mut control = source.clone();
        wear_rendered(&mut control, owner, Piece { garment: 0x4928ba55, state: BASE }).unwrap();
        let reference = Package::open(&std::path::PathBuf::from(
            std::env::var_os("VICE_PARTY_REFERENCE").unwrap(),
        )).unwrap();
        assert!(control.bytes() == reference.read_slot(0).unwrap(), "Source did not reproduce H");

        let piece = Piece { garment: 0xc3eec7e4, state: BASE };
        let mut draft = source.clone();
        wear_rendered(&mut draft, owner, piece).unwrap();
        let out = temp.path().join("cross-patches.zip");
        pkg.export_selected_workspace(0, &draft.bytes(), &out).unwrap();
        let result = Package::open(&out).unwrap();
        assert_eq!(result.slots.len(), 1);
        assert_eq!(result.return_identity().unwrap(), pkg.return_identity().unwrap());
        let saved = Save::load(&result.read_slot(0).unwrap()).unwrap();
        assert!(saved.bytes() == draft.bytes());
        let view = Wardrobe::read(&saved, owner).unwrap();
        let before = Wardrobe::read(&source, owner).unwrap();
        assert!(view.active_record.unwrap().1.pieces.contains(&piece));
        assert!(clothing::linked(&saved, owner, piece.garment, BASE).unwrap());
        assert!(view.slots.iter().map(|s| (&s.key, &s.record))
            .eq(before.slots.iter().map(|s| (&s.key, &s.record))));
        assert!(inventory_rows(&source, Owner::Lucia).unwrap() == inventory_rows(&saved, Owner::Lucia).unwrap());
        for (id, body) in source.section_bodies() {
            if ![APPEARANCE, INVENTORY, pools::SECTION].contains(&id) {
                assert!(saved.section_bytes(id) == Some(body));
            }
        }
        let row = raw_at(saved.section_bytes(APPEARANCE).unwrap(),
            &format!("{PLAYERS}/{}/{CACHE}/19", view.player_index)).unwrap();
        assert_eq!(row, render_record(owner, piece).unwrap());
        let data: Value = serde_json::from_str(row).unwrap();
        assert!(data["$0x12f85293"].as_array().unwrap().iter().any(|tag|
            tag["$key"] == "0xd9f1087b" && tag["$0x063fa3f2"]["$data"] == "0x6d48fc16"));
        assert!(std::fs::read(&input).unwrap() == original);
        if let Some(dest) = std::env::var_os("VICE_CROSS_COPY") {
            let mut file = std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(), &mut file).unwrap();
            file.sync_all().unwrap();
        }
    }

    #[test]
    #[ignore = "private jeans placement trial"]
    fn local_jeans_h() {
        let pkg=Package::open(&std::path::PathBuf::from(std::env::var_os("VICE_PARTY_SOURCE").unwrap())).unwrap();
        assert_eq!(pkg.slots.len(),1);
        let mut draft=Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        wear(&mut draft,0x4928ba55).unwrap();
        sync_jeans(&mut draft).unwrap();
        let who=Wardrobe::read(&draft,Owner::Jason).unwrap().player_index;
        let path=format!("{PLAYERS}/{who}/{CACHE}");
        let raw=draft.section_bytes(APPEARANCE).unwrap();
        let cache=raw_at(raw,&path).unwrap();
        let rows=original_rows(cache).unwrap();
        assert_eq!(rows.len(),23);
        assert_eq!(rows[19],rows[22]);
        let at=rows[19].as_ptr() as usize-raw.as_ptr() as usize;
        let row=std::fs::read_to_string("target/jeans-h.json").unwrap();
        let mut expected=draft.section_json(APPEARANCE).unwrap();
        let value:Value=serde_json::from_str(&row).unwrap();
        assert_eq!(hash(&value[GARMENT]["$data"]),Ok(0x4928ba55));
        expected.pointer_mut(&path).unwrap()[19]=value;
        let mut bytes=raw.to_vec();
        bytes.splice(at..at+rows[19].len(),row.trim().bytes());
        let moved=draft.with_section_from_draft(APPEARANCE,bytes,draft.byte_len()).unwrap();
        let saved=Save::load(&moved.bytes()).unwrap();
        assert!(saved.section_json(APPEARANCE).unwrap()==expected);
        assert!(clothing::linked(&saved,Owner::Jason,0x4928ba55,BASE).unwrap());
        let dir=tempfile::tempdir().unwrap();
        let out=dir.path().join("test.zip");
        pkg.export_selected_workspace(0,&saved.bytes(),&out).unwrap();
        let result=Package::open(&out).unwrap();
        assert_eq!(result.return_identity().unwrap(),pkg.return_identity().unwrap());
        assert!(result.read_slot(0).unwrap()==saved.bytes());
        let mut f=std::fs::File::create_new(std::env::var_os("VICE_PARTY_COPY").unwrap()).unwrap();
        std::io::copy(&mut std::fs::File::open(out).unwrap(),&mut f).unwrap();
    }
    #[test]
    #[ignore = "local unswapped single-slot workspace"]
    fn local_dook_party() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PARTY_SOURCE").unwrap());
        let original = std::fs::read(&input).unwrap();
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("input.zip");
        std::fs::write(&file, &original).unwrap();
        let pkg = Package::open(&file).unwrap();
        assert_eq!(pkg.slots.len(), 1);
        let source = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let mut draft = source.clone();
        let owner = Owner::Jason;
        if std::env::var_os("VICE_VERIFY_PARTY_DEFAULT").is_some() {
            wear_dook_party(&mut draft).unwrap();
            let reference = Package::open(&std::path::PathBuf::from(
                std::env::var_os("VICE_PARTY_REFERENCE").unwrap(),
            )).unwrap();
            assert!(draft.bytes() == reference.read_slot(0).unwrap());
            return;
        }
        let look = npc_clothing::outfits().iter().find(|o| o.id == "dook" && o.outfit == 3).unwrap();
        let pieces: Vec<_> = look.pieces().collect();
        assert_eq!(pieces.len(), 7);
        for &piece in &pieces {
            wear_piece(&mut draft, owner, piece).unwrap_or_else(|e| panic!("{:08x} {e}", piece.garment));
        }
        sync_jeans(&mut draft).unwrap();
        if let Some(path) = std::env::var_os("VICE_PARTY_RENDER_ROWS") {
            let fixture = std::fs::read_to_string(path).unwrap();
            let records: Vec<&RawValue> = serde_json::from_str(&fixture).unwrap();
            // Use the same position as H for the jeans. The ring and stud
            // go after the reserved row because only five main rows are free.
            let positions = [17, 23, 24, 19, 20, 18, 21];
            assert_eq!(records.len(), pieces.len());
            let player = Wardrobe::read(&draft, owner).unwrap().player_index;
            let pointer = format!("{PLAYERS}/{player}/{CACHE}");
            let raw = draft.section_bytes(APPEARANCE).unwrap();
            let cache = raw_at(raw, &pointer).unwrap();
            let mut rows = original_rows(cache).unwrap();
            assert_eq!(rows.len(), 23);
            rows.extend([rows[22]; 2]);
            for ((record, piece), index) in records.iter().zip(&pieces).zip(positions) {
                assert_eq!(rows[index], rows[22]);
                let row: Value = serde_json::from_str(record.get()).unwrap();
                assert_eq!(hash(&row[GARMENT]["$data"]), Ok(piece.garment));
                assert!(row["$0xebacf18c"].as_array().unwrap().iter().any(|style|
                    hash(&style[STATE]["$data"]) == Ok(piece.state)
                ));
                rows[index] = record.get();
            }
            let replacement = format!("[{}]", rows.join(","));
            let at = cache.as_ptr() as usize - raw.as_ptr() as usize;
            let mut bytes = raw.to_vec();
            bytes.splice(at..at + cache.len(), replacement.bytes());
            draft = draft.with_section_from_draft(APPEARANCE, bytes, draft.byte_len()).unwrap();
            assert_eq!(
                raw_at(draft.section_bytes(APPEARANCE).unwrap(), &pointer).unwrap(),
                replacement
            );
        }
        let out = temp.path().join("party.zip");
        pkg.export_selected_workspace(0, &draft.bytes(), &out).unwrap();
        let result = Package::open(&out).unwrap();
        assert_eq!(result.return_identity().unwrap(), pkg.return_identity().unwrap());
        let saved = Save::load(&result.read_slot(0).unwrap()).unwrap();
        assert!(saved.bytes() == draft.bytes());
        for p in pieces {
            assert!(clothing::linked(&saved, owner, p.garment, p.state).unwrap());
        }
        assert!(inventory_rows(&source,Owner::Lucia).unwrap() == inventory_rows(&saved,Owner::Lucia).unwrap());
        assert!(std::fs::read(&input).unwrap() == original);
        if let Some(dest) = std::env::var_os("VICE_PARTY_COPY") {
            let mut f = std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(), &mut f).unwrap();
            f.sync_all().unwrap();
        }
    }

    #[test]
    #[ignore = "local Dook export with a stale category reference"]
    fn local_dook_category_copy() {
        let input=std::path::PathBuf::from(std::env::var_os("VICE_DOOK_SOURCE").unwrap());
        let bytes=std::fs::read(&input).unwrap();
        let dir=tempfile::tempdir().unwrap();
        let path=dir.path().join("input.zip");
        std::fs::write(&path,&bytes).unwrap();
        let pkg=Package::open(&path).unwrap();
        assert_eq!(pkg.slots.len(),1);
        let source=Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let mut copy=source.clone();
        let (_,old,new)=jeans_reference(&source).unwrap();
        assert_eq!((old,new),(0x2722f943,DOOK[0].0));
        sync_jeans(&mut copy).unwrap();
        let mut reopened=Save::load(&copy.bytes()).unwrap();
        assert!(sync_jeans(&mut reopened).is_err());
        assert!(reopened.bytes()==copy.bytes());
        let refs=pools::category_items(&reopened.section_json(pools::SECTION).unwrap(),Owner::Jason).unwrap();
        assert!(refs.contains(&(pools::BOTTOMS_CATEGORY,new)));
        let out=dir.path().join("test.zip");
        pkg.export_selected_workspace(0,&copy.bytes(),&out).unwrap();
        let verified=Package::open(&out).unwrap();
        assert_eq!(verified.return_identity().unwrap(),pkg.return_identity().unwrap());
        assert!(verified.read_slot(0).unwrap()==copy.bytes());
        if let Some(dest)=std::env::var_os("VICE_DOOK_COPY"){
            let mut f=std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(),&mut f).unwrap();
            f.sync_all().unwrap();
        }
        assert!(std::fs::read(&input).unwrap()==bytes);
    }
    #[test]
    #[ignore = "requires a local single-slot PS5 export"]
    fn local_pending_pendant_copy() {
        let input = std::path::PathBuf::from(std::env::var_os("VICE_PENDANT_SOURCE").unwrap());
        let pkg = Package::open(&input).unwrap();
        let identity = pkg.return_identity().unwrap();
        let mut s = Save::load(&pkg.read_slot(0).unwrap()).unwrap();
        let mut lucia = s.clone();
        if std::env::var_os("VICE_TEST_SWAPPED").is_some() {
            // This preset hides Lucia's equipped necklace. Never drop it on a conflict.
            assert!(wear(&mut lucia, LUCIA[0].0).is_err());
            assert_eq!(lucia.bytes(), s.bytes());
        } else {
            for (target, _, _) in LUCIA {
                let last = lucia.clone();
                wear(&mut lucia, target).unwrap();
                lucia = Save::load(&lucia.bytes()).unwrap();
                assert_preserved(&last, &lucia, target);
                assert!(plan(&lucia, target).is_err());
            }
            let lucia_view = Wardrobe::read(&lucia, Owner::Lucia).unwrap();
            let active = &lucia_view.active_record.as_ref().unwrap().1.pieces;
            assert!(
                LUCIA
                    .iter()
                    .all(|(id, _, _)| active.iter().filter(|p| p.garment == *id).count() == 1)
            );
            for (id, _, _) in LUCIA {
                assert!(clothing::linked(&lucia, Owner::Lucia, id, BASE).unwrap());
            }
            assert!(
                inventory_rows(&s, Owner::Jason).unwrap()
                    == inventory_rows(&lucia, Owner::Jason).unwrap()
            );
        }
        let before = s.clone();
        let plan0 = plan(&s, PENDANT).unwrap();
        let mut conflict = before.clone();
        let path = format!("{PLAYERS}/{}/{}", plan0.player, SECOND);
        conflict
            .patch_section(
                APPEARANCE,
                &[(&format!("{path}/$data"), json!("0x563e915a"))],
            )
            .unwrap();
        let bytes = conflict.bytes();
        assert!(wear(&mut conflict, PENDANT).is_err());
        assert!(conflict.bytes() == bytes);
        let old = Wardrobe::read(&s, Owner::Jason).unwrap();
        wear(&mut s, PENDANT).unwrap();
        let reopened = Save::load(&s.bytes()).unwrap();
        assert_preserved(&before, &reopened, PENDANT);
        let new = Wardrobe::read(&reopened, Owner::Jason).unwrap();
        let mut worn = old.active_record.as_ref().unwrap().1.pieces.clone();
        worn.retain(|piece| Some(piece.garment) != plan0.prior);
        worn.push(Piece {
            garment: PENDANT,
            state: BASE,
        });
        assert_eq!(new.active_record.as_ref().unwrap().1.pieces, worn);
        assert!(
            new.slots
                .iter()
                .map(|r| (&r.key, &r.record))
                .eq(old.slots.iter().map(|r| (&r.key, &r.record)))
        );
        for (id, body) in before.section_bodies() {
            if id != APPEARANCE && id != INVENTORY {
                assert!(reopened.section_bytes(id) == Some(body));
            }
        }
        assert!(clothing::linked(&reopened, Owner::Jason, PENDANT, BASE).unwrap());
        let stats = inspect(&reopened, &new, PENDANT).unwrap();
        assert!(stats.worn && stats.equipped && stats.inventory == 1);
        let swapped = std::env::var_os("VICE_TEST_SWAPPED").is_some();
        assert_eq!(stats.cache, Some(if swapped { 25 } else { 17 }));
        if !swapped {
            assert!(stats.saved.is_empty());
            let mut combined = None;
            for (id, _) in DOOK {
                let mut experiment = reopened.clone();
                wear(&mut experiment, id).unwrap();
                let fresh = Save::load(&experiment.bytes()).unwrap();
                assert_preserved(&reopened, &fresh, id);
                let seen = Wardrobe::read(&fresh, Owner::Jason).unwrap();
                assert_eq!(
                    inspect(&fresh, &seen, id).unwrap(),
                    Evidence {
                        inventory: 1,
                        equipped: true,
                        worn: true,
                        saved: vec![],
                        cache: None
                    }
                );
                assert_eq!(inspect(&fresh, &seen, PENDANT).unwrap(), stats);
                assert!(
                    seen.slots
                        .iter()
                        .map(|s| (&s.key, &s.record))
                        .eq(old.slots.iter().map(|s| (&s.key, &s.record)))
                );
                assert!(
                    inventory_rows(&before, Owner::Lucia).unwrap()
                        == inventory_rows(&fresh, Owner::Lucia).unwrap()
                );
                assert!(plan(&fresh, id).is_err());
                if id == DOOK[0].0 {
                    combined = Some(fresh);
                }
            }
            if std::env::var_os("VICE_TEST_DOOK").is_some() {
                s = combined.unwrap();
            }
        }
        assert!(
            inventory_rows(&before, Owner::Lucia).unwrap()
                == inventory_rows(&reopened, Owner::Lucia).unwrap()
        );
        let once = s.bytes();
        assert!(wear(&mut s, PENDANT).is_err() && once == s.bytes());
        let mut host = before.clone();
        wear(&mut host, SOVEREIGN).unwrap();
        let host = Save::load(&host.bytes()).unwrap();
        assert_preserved(&before, &host, SOVEREIGN);
        let h = Wardrobe::read(&host, Owner::Jason).unwrap();
        assert!(clothing::linked(&host, Owner::Jason, SOVEREIGN, BASE).unwrap());
        assert!(h.owned == old.owned && h.rows.len() == old.rows.len());
        assert!(
            h.slots
                .iter()
                .map(|r| (&r.key, &r.record))
                .eq(old.slots.iter().map(|r| (&r.key, &r.record)))
        );
        assert!(
            h.active_record
                .unwrap()
                .1
                .pieces
                .iter()
                .any(|p| p.garment == SOVEREIGN && p.state == BASE)
        );
        assert!(plan(&host, PENDANT).is_err());
        assert!(plan(&host, SOVEREIGN).is_err());
        assert_eq!(
            host.section_json(APPEARANCE)
                .unwrap()
                .pointer(PLAYERS)
                .unwrap()[plan0.player][CACHE]
                .as_array()
                .unwrap()
                .last(),
            Some(&item(SOVEREIGN).unwrap().2)
        );
        if std::env::var_os("VICE_TEST_HOST").is_some() {
            s = host;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("test.zip");
        pkg.export_selected_workspace(0, &s.bytes(), &out).unwrap();
        let p = Package::open(&out).unwrap();
        assert_eq!(p.return_identity().unwrap(), identity);
        assert!(p.read_slot(0).unwrap() == s.bytes());
        if let Some(dest) = std::env::var_os("VICE_PENDANT_TEST_COPY") {
            let mut f = std::fs::File::create_new(dest).unwrap();
            std::io::copy(&mut std::fs::File::open(out).unwrap(), &mut f).unwrap();
            f.sync_all().unwrap();
        }
    }
}

#[cfg(test)]
mod current_look_decoration_regressions {
    use super::*;

    const OWNER: Owner = Owner::Jason;
    const JEANS: Piece = Piece {
        garment: DOOK[0].0,
        state: BASE,
    };
    const CROSS: u32 = 0x6d48fc16;
    const CACHE_INDEX: usize = 19;

    fn stock_blank() -> Value {
        let zero = json!({"$data": "0x00000000"});
        let row = json!({
            (GARMENT): zero,
            "$0x080eec39": zero,
            "$0xb53667be": zero,
            "$0x5ecf9331": zero,
            "$0xe13ebaf8": zero,
            "$0xebacf18c": [],
            "$0x12f85293": [],
            "$0x9a289423": [],
            "$0xc4d75d79": 255,
            "$0xf4fb3dec": 255,
            "$0xab5d2a85": 255,
            "$0xa41d353b": 15
        });
        assert!(is_reserved_blank(&row));
        row
    }

    fn source() -> Save {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        assert_eq!(view.active, WORN);
        let cache = format!("{PLAYERS}/{}/{CACHE}", view.player_index);
        let worn = view.active_record.as_ref().unwrap().0;
        let kits = format!("{PLAYERS}/{}/{RECORDS}/{worn}/{KITS}", view.player_index);
        let shirt = MALL_RATS[1];
        let stock_kits = json!([{
            (GARMENT): {"$data": format!("0x{:08x}", shirt.garment)},
            (STATE): {"$data": format!("0x{:08x}", shirt.state)}
        }]);
        save.patch_section(
            APPEARANCE,
            &[
                (&cache, Value::Array(vec![stock_blank(); 23])),
                (&kits, stock_kits),
            ],
        )
        .unwrap();
        save
    }

    fn off() -> layers::Hidden {
        layers::Hidden::from([(JEANS.garment, BTreeSet::from([CROSS]))])
    }

    fn row_path(view: &Wardrobe) -> String {
        format!("{PLAYERS}/{}/{CACHE}/{CACHE_INDEX}", view.player_index)
    }

    fn cache_row<'a>(save: &'a Save, path: &str) -> &'a str {
        raw_at(save.section_bytes(APPEARANCE).unwrap(), path).unwrap()
    }

    fn assert_only_selected_cache_row_changed(
        before: &Save,
        after: &Save,
        pointer: &str,
        requested: &str,
    ) {
        let before_appearance = before.section_bytes(APPEARANCE).unwrap();
        let old = cache_row(before, pointer);
        let start = old.as_ptr() as usize - before_appearance.as_ptr() as usize;
        let mut expected_appearance = before_appearance.to_vec();
        expected_appearance.splice(start..start + old.len(), requested.bytes());
        assert_eq!(
            after.section_bytes(APPEARANCE),
            Some(expected_appearance.as_slice())
        );
        for (id, body) in before.section_bodies().filter(|(id, _)| *id != APPEARANCE) {
            assert_eq!(after.section_bytes(id), Some(body), "section {id:08x}");
        }
    }

    #[test]
    fn current_look_decoration_toggle_on_linked_jeans_is_cache_only() {
        let mut save = source();
        wear_with_layers(&mut save, OWNER, JEANS, &layers::Hidden::new()).unwrap();
        let original = save.clone();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let pointer = row_path(&view);
        assert_eq!(
            cache_row(&save, &pointer),
            render_record(OWNER, JEANS).unwrap()
        );
        assert!(
            view.active_record
                .as_ref()
                .unwrap()
                .1
                .pieces
                .contains(&JEANS)
        );
        assert!(clothing::linked(&save, OWNER, JEANS.garment, JEANS.state).unwrap());

        let hidden = off();
        let expected = layers::row(OWNER, JEANS, &hidden).unwrap();
        wear_with_layers(&mut save, OWNER, JEANS, &hidden).unwrap();
        assert_only_selected_cache_row_changed(&original, &save, &pointer, &expected);

        let reopened = Save::load(&save.bytes()).unwrap();
        let reopened_view = Wardrobe::read(&reopened, OWNER).unwrap();
        let (_, worn) = reopened_view.active_record.as_ref().unwrap();
        assert_eq!(layers::read(&reopened, &reopened_view, worn), hidden);
        assert!(clothing::linked(&reopened, OWNER, JEANS.garment, JEANS.state).unwrap());

        wear_with_layers(&mut save, OWNER, JEANS, &layers::Hidden::new()).unwrap();
        assert_eq!(save.bytes(), original.bytes());
    }

    #[test]
    fn previously_suppressed_saved_jeans_are_wearable_and_keep_the_sibling_safe() {
        let mut save = source();
        let before = Wardrobe::read(&save, OWNER).unwrap();
        let slot = before
            .slots
            .iter()
            .find(|s| s.key != before.active && s.record.empty())
            .unwrap();
        let mut saved_look = Outfit::blank();
        before
            .stage_npc_piece(&mut saved_look, JEANS, None)
            .unwrap();
        let hidden = off();
        layers::apply(
            &mut save,
            OWNER,
            slot.key,
            &slot.record,
            &saved_look,
            &BTreeSet::new(),
            &hidden,
        )
        .unwrap();
        let pointer = row_path(&before);
        let suppressed = layers::row(OWNER, JEANS, &hidden).unwrap();
        assert_eq!(cache_row(&save, &pointer), suppressed.as_ref());
        assert!((12..22).contains(&CACHE_INDEX));
        assert!(!clothing::linked(&save, OWNER, JEANS.garment, JEANS.state).unwrap());

        let source = save.clone();
        wear_from_outfit(&mut save, OWNER, slot.key, &[JEANS]).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        let view = Wardrobe::read(&reopened, OWNER).unwrap();
        let (_, worn) = view.active_record.as_ref().unwrap();
        assert!(worn.pieces.contains(&JEANS));
        assert!(worn.pieces.contains(&MALL_RATS[1]));
        assert!(clothing::linked(&reopened, OWNER, JEANS.garment, JEANS.state).unwrap());
        assert_eq!(layers::read(&reopened, &view, worn), hidden);
        let cache = format!("{PLAYERS}/{}/{CACHE}", view.player_index);
        let sibling = format!("{PLAYERS}/{}/{RECORDS}/{}", view.player_index, slot.index);
        for pointer in [&cache, &sibling] {
            assert_eq!(cache_row(&source, pointer), cache_row(&reopened, pointer));
        }

        let linked = save.bytes();
        wear_with_layers(&mut save, OWNER, JEANS, &hidden).unwrap();
        assert_eq!(save.bytes(), linked);
        let err = wear_with_layers(&mut save, OWNER, JEANS, &layers::Hidden::new()).unwrap_err();
        assert!(err.contains("decorations are shared"), "{err}");
        assert_eq!(save.bytes(), linked);
    }
}
