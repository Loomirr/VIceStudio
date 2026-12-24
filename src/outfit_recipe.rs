//! Local outfit recipes. Version 1 recipes from earlier builds and other tools are recognized by their schema.
use super::*;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use super::npc_wear::layers::{self, Hidden};

const FORMAT: &str = "vice-studio-outfit";
const MAX_BYTES: u64 = 64 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    character: String,
    // The ten wardrobe positions use fixed keys shared by all story saves.
    // Never select a destination from this field.
    slot: String,
    label: String,
    #[serde(rename = "labelName", default, skip_serializing_if = "Option::is_none")]
    label_name: Option<String>,
    flag: u64,
    kits: Vec<[String; 2]>,
    #[serde(
        default,
        rename = "hiddenDecorations",
        skip_serializing_if = "Vec::is_empty"
    )]
    hidden: Vec<[String; 2]>,
    #[serde(default, rename = "playerRepresentation", skip_serializing_if = "Vec::is_empty")]
    player_representation: Vec<[String; 2]>,
}

/// Another tool's version 1 tag: a lowercase identifier ending in "-outfit". Hidden decorations,
/// player representation and version 2 belong to VIce's own format.
fn foreign_v1_tag(tag: &str) -> bool {
    tag != FORMAT
        && tag.len() <= 64
        && tag.strip_suffix("-outfit").is_some_and(|stem| {
            !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn parse_id(s: &str) -> Result<u32, String> {
    let raw = s.strip_prefix("0x").unwrap_or(s);
    if raw.len() != 8 || !raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid eight-digit outfit ID.".into());
    }
    u32::from_str_radix(raw, 16).map_err(|_| "Invalid outfit ID.".into())
}

fn read_json(raw: &[u8], who: Owner) -> Result<Outfit, String> {
    read_with_layers(raw, who).map(|pair| pair.0)
}
fn read_with_layers(raw: &[u8], who: Owner) -> Result<(Outfit, Hidden), String> {
    read_with_player(raw, who).map(|(outfit, hidden, _)| (outfit, hidden))
}

fn read_with_player(raw: &[u8], who: Owner) -> Result<(Outfit, Hidden, BTreeSet<Piece>), String> {
    if raw.len() as u64 > MAX_BYTES {
        return Err("This outfit file exceeds 64 KiB.".into());
    }
    let doc: Document =
        serde_json::from_slice(raw).map_err(|_| "This file is not a recognized outfit recipe.")?;
    let own = doc.format == FORMAT;
    if !(own || foreign_v1_tag(&doc.format))
        || !matches!((doc.version, doc.hidden.is_empty()), (1, true) | (2, false))
        || doc.hidden.len() > 240
        || doc.player_representation.len() > 60
        || (!own && (doc.version != 1 || !doc.player_representation.is_empty()))
    {
        return Err("Unsupported outfit recipe format or version.".into());
    }
    if doc.character != who.name() {
        return Err("Switch to the recipe’s character before importing.".into());
    }
    if !OUTFIT_SLOTS.contains(&parse_id(&doc.slot)?)
        || doc.flag > 999
        || !(1..=60).contains(&doc.kits.len())
    {
        return Err("Invalid outfit slot, piece count or flags.".into());
    }
    let label = parse_id(&doc.label)?;
    if label == 0 {
        return Err("This recipe has no in-game outfit label.".into());
    }
    let mut ids = BTreeSet::new();
    let pieces = doc
        .kits
        .into_iter()
        .map(|[g, s]| {
            let garment = parse_id(&g)?;
            let state = parse_id(&s)?;
            if garment == 0 || !ids.insert(garment) {
                return Err("The recipe contains an empty or duplicate garment.".to_string());
            }
            Ok(Piece { garment, state })
        })
        .collect::<Result<_, _>>()?;
    let edit = Outfit {
        pieces,
        label,
        flag: doc.flag,
    };
    let mut hidden = Hidden::new();
    for [garment, layer] in doc.hidden {
        if !hidden
            .entry(parse_id(&garment)?)
            .or_default()
            .insert(parse_id(&layer)?)
        {
            return Err("Duplicate hidden decoration.".into());
        }
    }
    layers::validate(who, &edit, &hidden)?;
    let mut player = BTreeSet::new();
    for [garment, state] in doc.player_representation {
        let piece = Piece { garment: parse_id(&garment)?, state: parse_id(&state)? };
        if !edit.pieces.contains(&piece) || !verified_player_representation(who, piece)
            || hidden.contains_key(&piece.garment) || !player.insert(piece)
        {
            return Err("The recipe contains an unverified or conflicting player representation.".into());
        }
    }
    Ok((edit, hidden, player))
}

fn encode_player(player: &BTreeSet<Piece>) -> Vec<[String; 2]> {
    player.iter().map(|piece| [format!("{:08x}", piece.garment), format!("{:08x}", piece.state)]).collect()
}

pub(super) fn encode(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
) -> Result<Vec<u8>, String> {
    let hidden = layers::read(save, view, edit);
    encode_layers(save, view, target, original, edit, grants, &hidden)
}
pub(super) fn encode_layers(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
    hidden: &Hidden,
) -> Result<Vec<u8>, String> {
    encode_layers_with_player(save, view, target, original, edit, grants, hidden, &BTreeSet::new())
}

pub(super) fn encode_layers_with_player(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
    hidden: &Hidden,
    player: &BTreeSet<Piece>,
) -> Result<Vec<u8>, String> {
    layers::validate(view.owner, edit, hidden)?;
    let row = view
        .slots
        .iter()
        .find(|s| s.key == target && &s.record == original)
        .ok_or("Reopen the source outfit slot.")?;
    if &row.record != edit {
        let mut scratch = save.clone();
        Wardrobe::apply_composition(&mut scratch, view.owner, target, original, edit, grants)?;
    }
    let doc = Document {
        format: FORMAT.into(),
        version: if hidden.is_empty() { 1 } else { 2 },
        player_representation: encode_player(player),
        hidden: hidden
            .iter()
            .flat_map(|(&id, keys)| {
                keys.iter()
                    .map(move |k| [format!("{id:08x}"), format!("{k:08x}")])
            })
            .collect(),
        character: view.owner.name().into(),
        slot: format!("{target:08x}"),
        label: format!("{:08x}", edit.label),
        label_name: Some(super::ui::outfit_name(edit.label)),
        flag: edit.flag,
        kits: edit
            .pieces
            .iter()
            .map(|p| [format!("{:08x}", p.garment), format!("{:08x}", p.state)])
            .collect(),
    };
    let mut raw = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    raw.push(b'\n');
    if read_with_player(&raw, view.owner)? != (edit.clone(), hidden.clone(), player.clone()) {
        return Err("Outfit recipe failed its export check.".into());
    }
    Ok(raw)
}

pub(super) fn preview(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    original: &Outfit,
    raw: &[u8],
) -> Result<(Outfit, BTreeSet<u32>), String> {
    let (edit, _, player) = read_with_player(raw, view.owner)?;
    let preset = view.preset_for(&edit);
    let exact = preset.is_some()
        || view.slots.iter().any(|s| s.record == edit)
        || view.active_has_plain_kits
            && view
                .active_record
                .as_ref()
                .is_some_and(|(_, r)| r.pieces == edit.pieces);
    let grants = edit
        .pieces
        .iter()
        .filter_map(|p| {
            // An imported preset must pass the same ownership check as the
            // costume browser, even if a story look has identical pieces.
            // The story browser offers missing ordinary items explicitly.
            (!exact
                && !recipe_npc(view.owner, *p, &player)
                && !view.owned.contains_key(&p.garment)
                && clothing::catalogue()
                    .get(&p.garment)
                    .is_some_and(|g| g.ordinary && g.fits(view.owner)))
            .then_some(p.garment)
        })
        .collect();
    let mut scratch = save.clone();
    Wardrobe::apply_composition(&mut scratch, view.owner, target, original, &edit, &grants)?;
    Ok((edit, grants))
}

pub(super) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a regular outfit JSON file.".into());
    }
    let mut raw = Vec::new();
    f.take(MAX_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() as u64 > MAX_BYTES {
        return Err("This outfit file exceeds 64 KiB.".into());
    }
    Ok(raw)
}

pub(super) fn write_new(path: &Path, raw: &[u8]) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a new filename ending in .json.".into());
    }
    let dir = path.parent().ok_or("Choose an outfit file destination.")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(raw)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "That file already exists. Choose a new outfit filename.".into()
        } else {
            e.error.to_string()
        }
    })?;
    Ok(())
}

// Share ordered garment IDs and states. The recipient always chooses the destination.
pub(super) fn npc(owner: Owner, p: Piece) -> bool {
    npc_clothing::contains(owner, p) && !npc_clothing::player_item(owner, p.garment)
}

// Older compact codes carry the sender's exact player representation. The
// native item and fit establish that role without conferring ownership.
fn verified_player_representation(owner: Owner, p: Piece) -> bool {
    clothing::catalogue().get(&p.garment).is_some_and(|entry| {
        entry.ordinary && !entry.source_protected && entry.fits(owner)
    }) && npc_clothing::contains(owner, p) && !npc_wear::fixed_npc_representation(owner, p)
}

pub(super) fn recipe_npc(owner: Owner, p: Piece, player: &BTreeSet<Piece>) -> bool {
    npc(owner, p) && !player.contains(&p)
}

// A game costume can share IDs with the NPC catalogue. Ask exactly the
// same question here and in the builder before writing additional visuals.
pub(super) fn prepare_visuals(save: &Save, view: &Wardrobe, edit: &Outfit, count: usize) -> bool {
    prepare_recipe_visuals(save, view, edit, count, &BTreeSet::new())
}

pub(super) fn prepare_recipe_visuals(save: &Save, view: &Wardrobe, edit: &Outfit, count: usize, player: &BTreeSet<Piece>) -> bool {
    count > 0
        && npc_wear::has_visual_cache(save, view)
        && edit
            .pieces
            .iter()
            .filter(|&&p| recipe_npc(view.owner, p, player))
            .all(|&p| npc_wear::named_visual(view.owner, p))
}

fn checksum(s: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(s.as_bytes()))[..12].to_owned()
}

pub(super) fn share_code(raw: &[u8], who: Owner) -> Result<String, String> {
    share_code_with_player(raw, who, &BTreeSet::new())
}

pub(super) fn share_code_with_player(raw: &[u8], who: Owner, player: &BTreeSet<Piece>) -> Result<String, String> {
    use std::fmt::Write;
    let (edit, hidden, file_player) = read_with_player(raw, who)?;
    let player: BTreeSet<_> = file_player.union(player).copied().collect();
    let actor = match who {
        Owner::Jason => 'J',
        Owner::Lucia => 'L',
    };
    let version = if hidden.is_empty() { 1 } else { 2 };
    let mut s = format!("VSO{version}-{actor}-{:08x}{:04x}-", edit.label, edit.flag);
    for &p in &edit.pieces {
        let kind = if recipe_npc(who, p, &player) { 'N' } else { 'P' };
        write!(s, "{kind}{:08x}{:08x}", p.garment, p.state).unwrap();
    }
    if !hidden.is_empty() {
        s.push('-');
        for (id, marks) in hidden {
            for mark in marks {
                write!(s, "{id:08x}{mark:08x}").unwrap();
            }
        }
    }
    Ok(format!("{s}-{}", checksum(&s)))
}

struct DecodedCode {
    raw: Vec<u8>,
    player: BTreeSet<Piece>,
}

fn decode_code(input: &str, who: Owner, target: u32) -> Result<DecodedCode, String> {
    const BAD: &str = "Check the outfit code. Copy the entire outfit code.";
    if input.len() > 5000 || !input.is_ascii() {
        return Err(BAD.into());
    }
    let (payload, sum) = input
        .trim()
        .trim_matches('\x60')
        .trim()
        .rsplit_once('-')
        .ok_or(BAD)?;
    if checksum(payload) != sum {
        return Err(BAD.into());
    }
    let fields: Vec<_> = payload.split('-').collect();
    let (actor, meta, parts, marks) = match fields.as_slice() {
        ["VSO1", a, m, p] => (a, m, p, ""),
        ["VSO2", a, m, p, marks]
            if !marks.is_empty() && marks.len() <= 240 * 16 && marks.len() % 16 == 0 =>
        {
            (a, m, p, *marks)
        }
        _ => return Err(BAD.into()),
    };
    let owner = match *actor {
        "L" => Owner::Lucia,
        "J" => Owner::Jason,
        _ => return Err(BAD.into()),
    };
    if owner != who {
        return Err(format!(
            "This recipe is for {}. Switch characters and choose an unworn slot.",
            if owner == Owner::Jason {
                "Jason"
            } else {
                "Lucia"
            }
        ));
    }
    if meta.len() != 12 || parts.len() % 17 != 0 || !(1..=60).contains(&(parts.len() / 17)) {
        return Err(BAD.into());
    }
    let mut kits = Vec::new();
    let mut player = BTreeSet::new();
    for i in (0..parts.len()).step_by(17) {
        let block = &parts[i..i + 17];
        let garment = &block[1..9];
        let state = &block[9..];
        let p = Piece {
            garment: parse_id(garment)?,
            state: parse_id(state)?,
        };
        let marker = if npc(who, p) { "N" } else { "P" };
        if &block[..1] == "P" && marker == "N" && verified_player_representation(who, p) {
            player.insert(p);
        } else if &block[..1] != marker {
            return Err(format!(
                "This build can't match clothing item {garment} to the sender's wardrobe data. No pieces were skipped."
            ));
        }
        kits.push([garment.to_owned(), state.to_owned()]);
    }
    let doc = Document {
        format: FORMAT.into(),
        version: if marks.is_empty() { 1 } else { 2 },
        player_representation: encode_player(&player),
        hidden: (0..marks.len())
            .step_by(16)
            .map(|i| [marks[i..i + 8].to_owned(), marks[i + 8..i + 16].to_owned()])
            .collect(),
        character: owner.name().into(),
        slot: format!("{target:08x}"),
        label: meta[..8].into(),
        label_name: None,
        flag: u64::from_str_radix(&meta[8..], 16).map_err(|_| BAD)?,
        kits,
    };
    let raw = serde_json::to_vec(&doc).map_err(|_| BAD.to_owned())?;
    Ok(DecodedCode { raw, player })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecipeEffect {
    AddToWardrobe,
    RecordUnownedPiece,
    NpcInventoryRecord,
    NpcVisualOverride,
    NpcEntryOnly,
}

impl RecipeEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::AddToWardrobe => "Add to wardrobe inventory",
            Self::RecordUnownedPiece => "Use in this outfit without adding to wardrobe inventory",
            Self::NpcInventoryRecord => "Add an NPC inventory record (wardrobe visibility stays the same)",
            Self::NpcVisualOverride => "Apply NPC visual for this outfit",
            Self::NpcEntryOnly => "Add NPC entry for editing",
        }
    }
}

pub(super) struct Review {
    pub owner: Owner,
    pub key: u32,
    pub original: Outfit,
    pub outfit: Outfit,
    pub grants: BTreeSet<u32>,
    pub visuals: usize,
    pub hidden: Hidden,
    pub costume: bool,
    pub visual_error: Option<String>,
    pub revision: u64,
    pub player: BTreeSet<Piece>,
    effects: Vec<Vec<RecipeEffect>>,
    confirmed: bool,
}

impl Review {
    pub fn reviewed_pieces(&self) -> impl Iterator<Item = (Piece, &[RecipeEffect])> + '_ {
        self.outfit.pieces.iter().copied().zip(self.effects.iter().map(Vec::as_slice))
    }

    pub fn requires_confirmation(&self) -> bool {
        self.effects.iter().any(|effects| !effects.is_empty())
    }

    pub fn confirm_effects(&mut self, confirmed: bool) {
        self.confirmed = confirmed;
    }

    pub fn effects_confirmed(&self) -> bool {
        self.confirmed || !self.requires_confirmation()
    }

    pub fn apply(&self, save: &mut Save) -> Result<(), String> {
        if let Some(message) = &self.visual_error {
            return Err(message.clone());
        }
        if self.revision != save.revision() {
            return Err("The save changed. Preview the recipe again.".into());
        }
        if !self.effects_confirmed() {
            return Err("Review and approve the listed piece changes first.".into());
        }
        self.apply_reviewed(save)
    }

    fn apply_reviewed(&self, save: &mut Save) -> Result<(), String> {
        if self.visuals > 0 {
            layers::apply_with_player(
                save,
                self.owner,
                self.key,
                &self.original,
                &self.outfit,
                &self.grants,
                &self.hidden,
                &self.player,
            )
        } else {
            Wardrobe::apply_composition(
                save,
                self.owner,
                self.key,
                &self.original,
                &self.outfit,
                &self.grants,
            )
        }
    }
}

pub(super) fn review(
    save: &Save,
    view: &Wardrobe,
    target: u32,
    input: &[u8],
) -> Result<Review, String> {
    if input.len() as u64 > MAX_BYTES {
        return Err("Outfit recipe exceeds 64 KiB.".into());
    }
    let original = &view
        .slots
        .iter()
        .find(|s| s.key == target && target != view.active)
        .ok_or("Choose an unworn outfit slot first.")?
        .record;
    let text = std::str::from_utf8(input).map_err(|_| "Use an outfit code or recipe JSON.")?;
    let json_file = text.trim_start().starts_with('{');
    let decoded = if json_file { None } else { Some(decode_code(text, view.owner, target)?) };
    let raw = decoded.as_ref().map_or(input, |code| code.raw.as_slice());
    let (outfit, grants) = preview(save, view, target, original, raw)?;
    let (_, hidden, player) = read_with_player(raw, view.owner)?;
    debug_assert!(decoded.as_ref().is_none_or(|code| code.player == player));
    if player.iter().any(|piece| hidden.contains_key(&piece.garment)) {
        return Err("Choose an NPC representation before importing decoration changes for this garment.".into());
    }
    let visuals = outfit
        .pieces
        .iter()
        .filter(|&&p| recipe_npc(view.owner, p, &player))
        .count();
    let visual_ready = prepare_recipe_visuals(save, view, &outfit, visuals, &player);
    // Entry-only imports can never change a known suppressed cache row.
    let entries_only =
        !visual_ready && hidden.is_empty() && layers::read(save, view, &outfit).is_empty();
    // Only an entire recognized costume may take the ordinary builder path.
    let costume = entries_only && visuals > 0 && view.preset_for(&outfit).is_some();
    let mut review = Review {
        owner: view.owner,
        key: target,
        original: original.clone(),
        outfit,
        grants,
        hidden,
        visuals: if costume { 0 } else { visuals },
        costume,
        visual_error: None,
        revision: save.revision(),
        player,
        effects: Vec::new(),
        confirmed: false,
    };
    let mut added = BTreeSet::new();
    if review.visuals > 0 {
        let mut staged = save.clone();
        let check = if npc_wear::has_visual_cache(save, view) {
            review.apply_reviewed(&mut staged)
        } else {
            Err("This save has no NPC visual cache. No outfit was changed.".into())
        };
        if let Err(message) = check {
            // Keep entry-only editing for JSON recipes missing visual data.
            // Conflicts during a supported visual write cannot use that fallback.
            if !json_file || !entries_only {
                return Err(message);
            }
            review.visual_error = Some(message);
        } else {
            let after = Wardrobe::read(&staged, view.owner)?;
            for row in after.rows.iter().skip(view.rows.len()) {
                if !review.outfit.pieces.iter().any(|p| p.garment == row.garment) {
                    return Err("Inventory change outside the selected outfit.".into());
                }
                added.insert(row.garment);
            }
        }
    }
    review.effects = review
        .outfit
        .pieces
        .iter()
        .map(|&piece| {
            let mut effects = Vec::new();
            if review.grants.contains(&piece.garment) {
                effects.push(RecipeEffect::AddToWardrobe);
            } else if added.contains(&piece.garment) {
                effects.push(RecipeEffect::NpcInventoryRecord);
            }
            if review.visuals > 0 && recipe_npc(review.owner, piece, &review.player) {
                effects.push(if review.visual_error.is_some() {
                    RecipeEffect::NpcEntryOnly
                } else {
                    RecipeEffect::NpcVisualOverride
                });
            }
            if effects.is_empty() && !view.owned.contains_key(&piece.garment) {
                effects.push(RecipeEffect::RecordUnownedPiece);
            }
            effects
        })
        .collect();
    Ok(review)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
    const EXISTING: u32 = 0xe251a9c6;
    const EMPTY: u32 = 0x563e915a;
    const EXTRA: u32 = 0x03ca8ee1;
    // A version 1 recipe for the original fixture outfit, written by another tool.
    const V1_JSON:&[u8]=br#"{"format":"earlier-outfit","version":1,"character":"lucia","slot":"e251a9c6","label":"cbe62f7c","labelName":"Outfit","flag":0,"kits":[["49b92d9f","44e21c90"],["ae5dbc02","44e21c90"]]}"#;

    #[test]
    fn version_one_recipes_are_recognized_by_schema_not_by_tag() {
        let file: Value = serde_json::from_slice(V1_JSON).unwrap();
        let with = |name: &str, value: Value| {
            let mut doc = file.clone();
            doc[name] = value;
            read_json(&serde_json::to_vec(&doc).unwrap(), Owner::Lucia)
        };
        for tag in ["earlier-outfit", "another-tool-outfit", "tool2-outfit", FORMAT] {
            assert!(with("format", json!(tag)).is_ok(), "{tag}");
        }
        for tag in ["", "outfit", "-outfit", "earlier", "EARLIER-OUTFIT", "earlier_outfit", "earlier-outfit "] {
            assert!(with("format", json!(tag)).is_err(), "{tag}");
        }
        let mut doc = file.clone();
        doc["version"] = json!(2);
        doc["hiddenDecorations"] = json!([["49b92d9f", "00000001"]]);
        assert!(read_json(&serde_json::to_vec(&doc).unwrap(), Owner::Lucia).is_err());
        let mut doc = file.clone();
        doc["playerRepresentation"] = json!([["49b92d9f", "44e21c90"]]);
        assert!(read_json(&serde_json::to_vec(&doc).unwrap(), Owner::Lucia).is_err());
    }

    #[test]
    fn native_export_and_legacy_import_preserve_the_selected_target() {
        let mut save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let source = &view
            .slots
            .iter()
            .find(|s| s.key == EXISTING)
            .unwrap()
            .record;
        let target = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        let raw = encode(&save, &view, EXISTING, source, source, &BTreeSet::new()).unwrap();
        let exported: Value = serde_json::from_slice(&raw).unwrap();
        let mut expected: Value = serde_json::from_slice(V1_JSON).unwrap();
        expected["format"] = json!(FORMAT);
        assert_eq!(exported, expected);
        let (draft, grants) = preview(&save, &view, EMPTY, target, V1_JSON).unwrap();
        assert_eq!(save.bytes(), FIXTURE);
        assert_eq!(&draft, source);
        assert!(grants.is_empty());
        Wardrobe::apply_composition(&mut save, Owner::Lucia, EMPTY, target, &draft, &grants)
            .unwrap();
        let verified = Wardrobe::read(&save, Owner::Lucia).unwrap();
        for (a, b) in view.slots.iter().zip(&verified.slots) {
            assert_eq!(if a.key == EMPTY { source } else { &a.record }, &b.record);
        }
    }

    #[test]
    fn missing_ordinary_piece_is_previewed_as_a_grant_and_wrong_character_is_refused() {
        let save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let source = &view
            .slots
            .iter()
            .find(|s| s.key == EXISTING)
            .unwrap()
            .record;
        let target = &view.slots.iter().find(|s| s.key == EMPTY).unwrap().record;
        let mut edit = source.clone();
        view.stage_piece(&mut edit, EXTRA).unwrap();
        let grants = BTreeSet::from([EXTRA]);
        let bytes = encode(&save, &view, EXISTING, source, &edit, &grants).unwrap();
        assert_eq!(
            preview(&save, &view, EMPTY, target, &bytes).unwrap(),
            (edit, grants)
        );
        let mut corrupt: Value = serde_json::from_slice(&bytes).unwrap();
        corrupt["kits"][0][1] = json!("ffffffff");
        assert!(
            preview(
                &save,
                &view,
                EMPTY,
                target,
                &serde_json::to_vec(&corrupt).unwrap()
            )
            .is_err()
        );
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap();
        assert!(
            preview(
                &save,
                &jason,
                EMPTY,
                &jason.slots.iter().find(|s| s.key == EMPTY).unwrap().record,
                &bytes
            )
            .is_err()
        );
        let code = share_code(&bytes, view.owner).unwrap();
        for input in [bytes.as_slice(), code.as_bytes()] {
            let mut received = Save::load(FIXTURE).unwrap();
            let mut reviewed = review(&received, &view, EMPTY, input).unwrap();
            assert!(reviewed.requires_confirmation());
            assert_eq!(
                reviewed.reviewed_pieces()
                    .filter_map(|(piece, effect)| (piece.garment == EXTRA).then_some(effect))
                    .collect::<Vec<_>>(),
                vec![&[RecipeEffect::AddToWardrobe][..]]
            );
            assert!(reviewed.apply(&mut received).unwrap_err().contains("approve"));
            assert_eq!(received.bytes(), FIXTURE);
            reviewed.confirm_effects(true);
            reviewed.confirm_effects(false);
            assert!(reviewed.apply(&mut received).is_err());
            assert_eq!(received.bytes(), FIXTURE);
            reviewed.confirm_effects(true);
            reviewed.apply(&mut received).unwrap();
            let reopened = Save::load(&received.bytes()).unwrap();
            let after = Wardrobe::read(&reopened, view.owner).unwrap();
            assert!(after.owned.contains_key(&EXTRA));
            assert_eq!(after.active_record, view.active_record);
            assert!(view.slots.iter().zip(&after.slots).all(|(before, after)| {
                if before.key == EMPTY { after.record == reviewed.outfit }
                else { before.record == after.record }
            }));
        }
        assert_eq!(save.bytes(), FIXTURE);
    }

    #[test]
    fn recipe_size_version_shape_and_existing_files_are_protected() {
        let file: Value = serde_json::from_slice(V1_JSON).unwrap();
        for (name, value) in [
            ("version", json!(2)),
            ("character", json!("jason")),
            ("slot", json!("deadcafe")),
            ("flag", json!(1000)),
            ("kits", json!([["junk", "44e21c90"]])),
            ("kits", json!(vec![["00000001", "44e21c90"]; 61])),
            ("savePath", json!("private")),
        ] {
            let mut bad = file.clone();
            bad[name] = value;
            assert!(read_json(&serde_json::to_vec(&bad).unwrap(), Owner::Lucia).is_err());
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("look.json");
        write_new(&path, V1_JSON).unwrap();
        assert!(write_new(&path, b"another recipe").is_err());
        assert_eq!(read_file(&path).unwrap(), V1_JSON);
        assert!(write_new(&dir.path().join("story.sav"), V1_JSON).is_err());
        let big = dir.path().join("too-big.json");
        std::fs::write(&big, vec![0; MAX_BYTES as usize + 1]).unwrap();
        assert!(read_file(&big).is_err());
    }

    #[test]
    fn share_code_targets_only_the_selected_slot_and_rechecks_the_draft() {
        let mut save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let from = view.slots.iter().find(|s| s.key == EXISTING).unwrap();
        let raw = encode(
            &save,
            &view,
            from.key,
            &from.record,
            &from.record,
            &BTreeSet::new(),
        )
        .unwrap();
        let code = share_code(&raw, view.owner).unwrap();
        assert!(code.starts_with("VSO1-L-") && !code.contains("e251a9c6"));
        let mut recipe = review(&save, &view, EMPTY, code.as_bytes()).unwrap();
        assert_eq!(save.bytes(), FIXTURE);
        assert_eq!(recipe.key, EMPTY);
        assert_eq!(recipe.outfit, from.record);
        assert!(review(&save, &view, view.active, code.as_bytes()).is_err());
        assert!(review(&save, &view, 0, code.as_bytes()).is_err());
        let jason = Wardrobe::read(&save, Owner::Jason).unwrap();
        assert!(review(&save, &jason, EMPTY, code.as_bytes()).is_err());
        assert!(review(&save, &view, EMPTY, &code.as_bytes()[..code.len() - 1]).is_err());
        recipe.confirm_effects(true);
        recipe.apply(&mut save).unwrap();
        let bytes = save.bytes();
        assert_ne!(bytes, FIXTURE);
        assert!(recipe.apply(&mut save).is_err());
        assert_eq!(save.bytes(), bytes);
        let restored = Save::load(&bytes).unwrap();
        let after = Wardrobe::read(&restored, view.owner).unwrap();
        for (before, now) in view.slots.iter().zip(&after.slots) {
            assert_eq!(now.key, before.key);
            assert_eq!(
                now.record,
                if now.key == EMPTY {
                    from.record.clone()
                } else {
                    before.record.clone()
                }
            );
        }
        assert_eq!(view.active_record, after.active_record);
        let imported = after.slots.iter().find(|s| s.key == EMPTY).unwrap();
        let out = encode(
            &restored,
            &after,
            EMPTY,
            &imported.record,
            &imported.record,
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(share_code(&out, view.owner).unwrap(), code);
    }

    #[test]
    fn code_roundtrip_preserves_all_sixty_ordered_states_and_rejects_damage() {
        let mut doc: Document = serde_json::from_slice(V1_JSON).unwrap();
        doc.flag = 1;
        doc.kits = (1..=60)
            .map(|i| [format!("{i:08x}"), format!("{:08x}", 0x1000 + i)])
            .collect();
        let raw = serde_json::to_vec(&doc).unwrap();
        let code = share_code(&raw, Owner::Lucia).unwrap();
        assert!(code.len() < 1100);
        let decoded = decode_code(&code, Owner::Lucia, EMPTY).unwrap();
        assert_eq!(
            read_json(&decoded.raw, Owner::Lucia).unwrap(),
            read_json(&raw, Owner::Lucia).unwrap()
        );
        let damaged = code.replacen("P00000001", "P000000ff", 1);
        assert!(decode_code(&damaged, Owner::Lucia, EMPTY).is_err());
        let wrong_kind = code.replacen("P00000001", "N00000001", 1);
        let (body, _) = wrong_kind.rsplit_once('-').unwrap();
        assert!(decode_code(&format!("{body}-{}", checksum(body)), Owner::Lucia, EMPTY).is_err());
        for invalid in ["", "VSO1", "🍕", "VSO1-L-", "01", "VSO1-L-000000000001-x"] {
            let input = format!("{invalid}-{}", checksum(invalid));
            assert!(decode_code(&input, Owner::Lucia, EMPTY).is_err());
        }
    }

    #[test]
    fn imports_cannot_grant_missing_costume_items_through_an_identical_story_look() {
        let save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
        let story = presets()
            .iter()
            .find(|s| {
                s.owner == view.owner
                    && s.outfit.label == 0x97628e9f
                    && s.required.contains(&0x6539db49)
                    && s.required.contains(&0xc3a087dc)
                    && super::super::costume_picker::find(view.owner, &s.outfit).is_some()
            })
            .expect("Coming Home is both a costume and a story look");
        let slot = view.slots.iter().find(|s| s.key != view.active).unwrap();
        let required = story
            .required
            .iter()
            .copied()
            .filter(|k| !view.owned.contains_key(k))
            .collect::<BTreeSet<_>>();
        assert!(!required.is_empty());
        // Explicit staging through the story browser can supply the missing items.
        let raw = encode(
            &save,
            &view,
            slot.key,
            &slot.record,
            &story.outfit,
            &required,
        )
        .unwrap();
        let code = share_code(&raw, view.owner).unwrap();
        for input in [raw.as_slice(), code.as_bytes()] {
            let err = review(&save, &view, slot.key, input)
                .err()
                .expect("ownership gate");
            assert!(err.contains("needs wardrobe item"), "{err}");
        }
        assert_eq!(save.bytes(), FIXTURE);
    }

    #[test]
    fn shareable_costumes_use_the_same_writer_as_the_builder() {
        let save = Save::load(FIXTURE).unwrap();
        let mut shared = 0;
        let mut overlapping = 0;
        for owner in [Owner::Jason, Owner::Lucia] {
            let view = Wardrobe::read(&save, owner).unwrap();
            let target = view
                .slots
                .iter()
                .find(|s| s.key != view.active && !s.record.empty())
                .or_else(|| view.slots.iter().find(|s| s.key != view.active))
                .unwrap();
            for row in gallery_costumes().filter(|p| p.owner == owner) {
                let mut expected = save.clone();
                if view
                    .apply(&mut expected, target.key, &target.record, &row.outfit)
                    .is_err()
                {
                    assert_eq!(expected.bytes(), FIXTURE);
                    continue;
                }
                let raw = encode(
                    &save,
                    &view,
                    target.key,
                    &target.record,
                    &row.outfit,
                    &BTreeSet::new(),
                )
                .unwrap();
                let code = share_code(&raw, owner).unwrap();
                let mut verified = review(&save, &view, target.key, code.as_bytes()).expect(row.id);
                assert_eq!(verified.outfit, row.outfit);
                assert!(verified.grants.is_empty());
                let mut received = save.clone();
                verified.confirm_effects(true);
                verified.apply(&mut received).unwrap();
                assert!(received.bytes() == expected.bytes(), "{}", row.id);
                shared += 1;
                overlapping += usize::from(verified.costume);
            }
        }
        assert_eq!(shared, 243);
        assert!(overlapping > 0);
        assert_eq!(save.bytes(), FIXTURE);
    }

    #[test]
    fn npc_recipe_keeps_patch_state_and_pendant_even_when_preview_cannot_fit() {
        let mut doc: Document = serde_json::from_slice(V1_JSON).unwrap();
        doc.character = "jason".into();
        doc.kits = npc_wear::MALL_RATS
            .iter()
            .map(|p| [format!("{:08x}", p.garment), format!("{:08x}", p.state)])
            .collect();
        let raw = serde_json::to_vec(&doc).unwrap();
        let code = share_code(&raw, Owner::Jason).unwrap();
        let decoded = decode_code(&code, Owner::Jason, EMPTY).unwrap();
        assert_eq!(
            read_json(&decoded.raw, Owner::Jason).unwrap().pieces,
            npc_wear::MALL_RATS
        );
        let mut save = Save::load(FIXTURE).unwrap();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        if !npc_wear::has_visual_cache(&save, &view) {
            assert!(review(&save, &view, EMPTY, code.as_bytes()).is_err());
            let staged = review(&save, &view, EMPTY, &raw).unwrap();
            assert!(staged.visual_error.is_some());
            assert_eq!(staged.outfit.pieces, npc_wear::MALL_RATS);
            assert!(staged.apply(&mut save).is_err());
        }
        assert_eq!(save.bytes(), FIXTURE);
    }
}

#[cfg(test)]
mod visible_recipe_conflict_regressions {
    use super::*;

    const OWNER: Owner = Owner::Jason;
    const JEANS: Piece = npc_wear::MALL_RATS[0];
    const CROSS: u32 = 0x6d48fc16;

    fn suppressed() -> (Save, u32) {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let cache = format!("{PLAYERS}/{}/$0xcabbe057", view.player_index);
        let blank = json!({(GARMENT): {"$data": "0x00000000"}});
        save.patch_section(APPEARANCE, &[(&cache, Value::Array(vec![blank; 23]))])
            .unwrap();
        let slot = view.slots.iter().find(|slot| slot.record.empty()).unwrap();
        let mut look = Outfit::blank();
        view.stage_npc_piece(&mut look, JEANS, None).unwrap();
        let hidden = Hidden::from([(JEANS.garment, BTreeSet::from([CROSS]))]);
        layers::apply(
            &mut save,
            OWNER,
            slot.key,
            &slot.record,
            &look,
            &BTreeSet::new(),
            &hidden,
        )
        .unwrap();
        (save, slot.key)
    }

    fn visible_recipe(save: &Save, view: &Wardrobe, key: u32) -> (Vec<u8>, String) {
        let slot = view.slots.iter().find(|slot| slot.key == key).unwrap();
        let raw = encode_layers(
            save,
            view,
            key,
            &slot.record,
            &slot.record,
            &BTreeSet::new(),
            &Hidden::new(),
        )
        .unwrap();
        let code = share_code(&raw, OWNER).unwrap();
        assert!(code.starts_with("VSO1-J-"));
        (raw, code)
    }

    #[test]
    fn visible_recipe_cannot_change_a_sibling_or_the_active_look() {
        let (mut save, key) = suppressed();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let (json, code) = visible_recipe(&save, &view, key);
        let target = view
            .slots
            .iter()
            .find(|slot| slot.key != key && slot.record.empty())
            .unwrap()
            .key;
        let before = save.bytes();
        for input in [json.as_slice(), code.as_bytes()] {
            let error = review(&save, &view, target, input).err().unwrap();
            assert!(error.contains("decorations are shared"), "{error}");
            assert_eq!(save.bytes(), before);
        }

        // Sharing the same suppressed cache row is allowed, even when it becomes reused.
        let slot = view.slots.iter().find(|slot| slot.key == key).unwrap();
        let raw = encode(
            &save,
            &view,
            key,
            &slot.record,
            &slot.record,
            &BTreeSet::new(),
        )
        .unwrap();
        let hidden = share_code(&raw, OWNER).unwrap();
        let mut reviewed = review(&save, &view, target, hidden.as_bytes()).unwrap();
        let cache = format!("{PLAYERS}/{}/$0xcabbe057", view.player_index);
        let appearance = save.section_json(APPEARANCE).unwrap();
        let shared_cache = appearance.pointer(&cache).unwrap();
        let mut shared = save.clone();
        assert!(reviewed.apply(&mut shared).is_err());
        assert_eq!(shared.bytes(), save.bytes());
        reviewed.confirm_effects(true);
        reviewed.apply(&mut shared).unwrap();
        assert_eq!(
            shared.section_json(APPEARANCE).unwrap().pointer(&cache),
            Some(shared_cache)
        );

        let worn = view.active_record.as_ref().unwrap().0;
        let kits = format!("{PLAYERS}/{}/{RECORDS}/{worn}/{KITS}", view.player_index);
        let worn_piece = json!([{
            (GARMENT): {"$data": format!("0x{:08x}", JEANS.garment)},
            (STATE): {"$data": format!("0x{:08x}", JEANS.state)},
        }]);
        save.patch_section(APPEARANCE, &[(&kits, worn_piece)])
            .unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let before = save.bytes();
        for input in [json.as_slice(), code.as_bytes()] {
            assert!(review(&save, &view, view.active, input).is_err());
            let error = review(&save, &view, key, input).err().unwrap();
            assert!(error.contains("current look"), "{error}");
            assert_eq!(save.bytes(), before);
        }
        let active = format!("{PLAYERS}/{}/$0x6a7e136d/$data", view.player_index);
        save.patch_section(APPEARANCE, &[(&active, json!(format!("0x{key:08x}")))])
            .unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let before = save.bytes();
        for input in [json.as_slice(), code.as_bytes()] {
            let error = review(&save, &view, key, input).err().unwrap();
            assert!(error.contains("Choose an unworn outfit slot"), "{error}");
            assert_eq!(save.bytes(), before);
        }
    }

    #[test]
    fn corrupted_and_aliased_duplicate_recipe_fields_are_rejected() {
        let (save, key) = suppressed();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let (_, valid) = visible_recipe(&save, &view, key);
        let (body, _) = valid.rsplit_once('-').unwrap();
        assert!(review(&save, &view, key, format!("{body}-corrupted").as_bytes()).is_err());
        let meta_and_kits = body.strip_prefix("VSO1-J-").unwrap();
        let repeated_marks = format!(
            "VSO2-J-{meta_and_kits}-{:08x}{CROSS:08x}{:08X}{CROSS:08X}",
            JEANS.garment, JEANS.garment,
        );
        let repeated_code = format!("{repeated_marks}-{}", checksum(&repeated_marks));
        let error = review(&save, &view, key, repeated_code.as_bytes())
            .err()
            .unwrap();
        assert!(error.contains("Duplicate hidden decoration"), "{error}");

        let slot = view.slots.iter().find(|slot| slot.key == key).unwrap();
        let raw = encode(
            &save,
            &view,
            key,
            &slot.record,
            &slot.record,
            &BTreeSet::new(),
        )
        .unwrap();
        let mut doc: Value = serde_json::from_slice(&raw).unwrap();
        doc["kits"].as_array_mut().unwrap().push(json!([
            format!("0x{:08X}", JEANS.garment),
            format!("{:08x}", JEANS.state)
        ]));
        let bad = serde_json::to_vec(&doc).unwrap();
        let error = review(&save, &view, key, &bad).err().unwrap();
        assert!(error.contains("duplicate garment"), "{error}");
        let duplicate_version = format!(
            r#"{{"version":2,{}"#,
            &std::str::from_utf8(&raw).unwrap()[1..]
        );
        assert!(review(&save, &view, key, duplicate_version.as_bytes()).is_err());
    }

    #[test]
    fn duplicated_cache_row_is_not_an_entry_only_json_import() {
        use crate::save::raw_at;
        use serde_json::value::RawValue;

        let (mut save, key) = suppressed();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let (json, code) = visible_recipe(&save, &view, key);
        let raw = save.section_bytes(APPEARANCE).unwrap();
        let path = format!("{PLAYERS}/{}/$0xcabbe057", view.player_index);
        let cached = raw_at(raw, &path).unwrap();
        let rows: Vec<&RawValue> = serde_json::from_str(cached).unwrap();
        let garment = format!("/{GARMENT}/$data");
        let duplicated = rows
            .iter()
            .find(|row| {
                raw_at(row.get().as_bytes(), &garment)
                    .ok()
                    .and_then(|token| serde_json::from_str::<Value>(token).ok())
                    .is_some_and(|value| hash(&value) == Ok(JEANS.garment))
            })
            .unwrap()
            .get();
        let insert = cached.as_ptr() as usize - raw.as_ptr() as usize + cached.len() - 1;
        let mut bytes = raw.to_vec();
        bytes.splice(insert..insert, format!(",{duplicated}").bytes());
        save = save
            .with_section_from_draft(APPEARANCE, bytes, save.byte_len())
            .unwrap();
        let view = Wardrobe::read(&save, OWNER).unwrap();
        let before = save.bytes();
        for input in [json.as_slice(), code.as_bytes()] {
            let error = review(&save, &view, key, input).err().unwrap();
            assert!(
                error.contains("Duplicate garment appearance rows"),
                "{error}"
            );
            assert_eq!(save.bytes(), before);
        }
    }
}

#[cfg(test)]
mod code_representation_tests {
    use super::*;

    #[test]
    fn shared_player_representations_remain_valid_without_reclassifying_npc_overlays() {
        let cases = [
            (Owner::Jason, Piece { garment: 0x020ebcbf, state: 0x44e21c90 }),
            (Owner::Jason, Piece { garment: 0x19755ec5, state: 0x44e21c90 }),
            (Owner::Lucia, Piece { garment: 0xad9d1171, state: 0x44e21c90 }),
        ];
        for (owner, piece) in cases {
            assert!(npc(owner, piece));
            assert!(verified_player_representation(owner, piece));
            let actor = if owner == Owner::Jason { "J" } else { "L" };
            let base = format!("VSO1-{actor}-000000010000-P{:08x}{:08x}", piece.garment, piece.state);
            let code = format!("{base}-{}", checksum(&base));
            let target = OUTFIT_SLOTS[0];
            let decoded = decode_code(&code, owner, target).unwrap();
            assert_eq!(decoded.player, BTreeSet::from([piece]));
            assert!(!recipe_npc(owner, piece, &decoded.player));
            assert_eq!(share_code_with_player(&decoded.raw, owner, &decoded.player).unwrap(), code);
            let other = if owner == Owner::Jason { Owner::Lucia } else { Owner::Jason };
            assert!(!verified_player_representation(other, piece));
        }

        for piece in npc_wear::MALL_RATS {
            let base = format!("VSO1-J-000000010000-N{:08x}{:08x}", piece.garment, piece.state);
            let code = format!("{base}-{}", checksum(&base));
            let decoded = decode_code(&code, Owner::Jason, OUTFIT_SLOTS[0]).unwrap();
            assert!(decoded.player.is_empty());
            assert!(recipe_npc(Owner::Jason, piece, &decoded.player));
            assert!(!verified_player_representation(Owner::Jason, piece));
        }
    }
}

#[cfg(test)]
mod json_representation_tests {
    use super::*;

    #[test]
    fn legacy_code_reexports_with_its_player_role_and_json_rejects_unrelated_roles() {
        let item = 0x020ebcbf;
        let state = 0x44e21c90;
        let payload = format!("VSO1-J-{GENERIC:08x}0000-P{item:08x}{state:08x}");
        let input = format!("{payload}-{}", checksum(&payload));
        let decoded = decode_code(&input, Owner::Jason, OUTFIT_SLOTS[0]).unwrap();
        let (edit, _, player) = read_with_player(&decoded.raw, Owner::Jason).unwrap();
        assert_eq!(player, BTreeSet::from([Piece { garment: item, state }]));
        assert_eq!(share_code(&decoded.raw, Owner::Jason).unwrap(), input);

        let mut doc: Document = serde_json::from_slice(&decoded.raw).unwrap();
        doc.player_representation.clear();
        let earlier_json = serde_json::to_vec(&doc).unwrap();
        assert_eq!(read_with_player(&earlier_json, Owner::Jason).unwrap(), (edit, Hidden::new(), BTreeSet::new()));

        doc.player_representation = vec![["19755ec5".into(), "44e21c90".into()]];
        let unrelated = serde_json::to_vec(&doc).unwrap();
        assert!(read_with_player(&unrelated, Owner::Jason).is_err());
    }

    #[test]
    fn visual_role_does_not_propose_an_ordinary_wardrobe_record() {
        let save = Save::load(include_bytes!("../fixtures/wardrobe-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        let slot = view.slots.iter().find(|slot| slot.key != view.active && slot.record.empty()).unwrap();
        let garment = 0x19755ec5;
        assert!(!view.owned.contains_key(&garment));
        let state = 0x44e21c90;
        let base = format!("VSO1-J-{GENERIC:08x}0000-");
        for marker in ['N', 'P'] {
            let payload = format!("{base}{marker}{garment:08x}{state:08x}");
            let input = format!("{payload}-{}", checksum(&payload));
            let decoded = decode_code(&input, Owner::Jason, slot.key).unwrap();
            let (_, grants) = preview(&save, &view, slot.key, &slot.record, &decoded.raw).unwrap();
            assert_eq!(grants.contains(&garment), marker == 'P');
        }
    }
}
