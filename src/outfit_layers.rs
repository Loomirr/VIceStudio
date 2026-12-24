//! Per-garment print choices. The game stores one raw appearance row per
//! wearer and garment, shared by their active look and all saved outfits.
use super::garment_layers::{cached_ids, inspect, mentions_word, suppress};
use super::*;
use std::borrow::Cow;

pub(crate) type Hidden = BTreeMap<u32, BTreeSet<u32>>;

pub(crate) fn ids(owner: Owner, piece: Piece) -> BTreeSet<u32> {
    let Some(source) = render_record(owner, piece) else {
        return BTreeSet::new();
    };
    cached_ids(source, piece.state)
}

pub(crate) fn validate(owner: Owner, outfit: &Outfit, hidden: &Hidden) -> Result<(), String> {
    for (&id, choice) in hidden {
        let piece = outfit
            .pieces
            .iter()
            .find(|p| p.garment == id)
            .ok_or("An appearance option has no matching garment.")?;
        if choice.is_empty()
            || !named_visual(owner, *piece)
            || !choice.is_subset(&ids(owner, *piece))
        {
            return Err(format!(
                "A decoration is unavailable for garment {id:08X} in this fit."
            ));
        }
    }
    Ok(())
}

pub(super) fn disabled(source: &str, saved: &str) -> Result<BTreeSet<u32>, String> {
    if source == saved {
        return Ok(BTreeSet::new());
    }
    let mut missing: BTreeSet<_> = inspect(source)?.into_iter().map(|layer| layer.id).collect();
    for layer in inspect(saved)? {
        missing.remove(&layer.id);
    }
    // Only accept our exact reversible transformation. Never canonicalize the
    // record through serde_json::Value, which loses repeated fields.
    if missing.is_empty() || suppress(source, &missing)? != saved {
        return Err("The saved appearance differs from this garment's original layers.".into());
    }
    Ok(missing)
}

fn hash_token(token: &str) -> Result<u32, String> {
    let value = serde_json::from_str::<Value>(token).map_err(|err| err.to_string())?;
    hash(&value)
}

pub(super) fn row_garment(row: &str) -> Result<u32, String> {
    hash_token(raw_at(row.as_bytes(), &format!("/{GARMENT}/$data"))?)
}

fn cached<'a>(save: &'a Save, player: usize, garment: u32) -> Result<Option<&'a str>, String> {
    let raw = save
        .section_bytes(APPEARANCE)
        .ok_or("Missing appearance.")?;
    let rows = original_rows(raw_at(raw, &format!("{PLAYERS}/{player}/{CACHE}"))?)?;
    let mut matches = rows
        .into_iter()
        .filter(|row| row_garment(row) == Ok(garment));
    let first = matches.next();
    if matches.next().is_some() {
        return Err("Duplicate garment appearance rows.".into());
    }
    Ok(first)
}

pub(crate) fn read(save: &Save, view: &Wardrobe, outfit: &Outfit) -> Hidden {
    let mut hidden = Hidden::new();
    for &piece in &outfit.pieces {
        if let Some(source) = render_record(view.owner, piece)
            && let Ok(Some(row)) = cached(save, view.player_index, piece.garment)
            && let Ok(missing) = disabled(source, row)
            && !missing.is_empty()
        {
            hidden.insert(piece.garment, missing);
        }
    }
    hidden
}

pub(super) fn row(
    owner: Owner,
    piece: Piece,
    hidden: &Hidden,
) -> Result<Cow<'static, str>, String> {
    let raw = render_record(owner, piece).ok_or("Missing appearance record.")?;
    match hidden.get(&piece.garment) {
        None => Ok(Cow::Borrowed(raw)),
        Some(off) => suppress(raw, off).map(Cow::Owned),
    }
}

// An existing cache entry can only change if no other record uses it.
// Check the raw outfit table too, including hidden and unlisted keys.
pub(super) fn replace(
    save: &mut Save,
    view: &Wardrobe,
    allowed_key: u32,
    piece: Piece,
    requested: &str,
) -> Result<bool, String> {
    let Some(old) = cached(save, view.player_index, piece.garment)? else {
        return Ok(false);
    };
    if old == requested {
        return Ok(true);
    }
    let source = render_record(view.owner, piece).ok_or("Missing original garment layers.")?;
    disabled(source, old)?;
    disabled(source, requested)?;
    let raw = save
        .section_bytes(APPEARANCE)
        .ok_or("Missing appearance.")?;
    let records = raw_at(raw, &format!("{PLAYERS}/{}/{RECORDS}", view.player_index))?;
    for record in original_rows(records)? {
        let key = hash_token(raw_at(record.as_bytes(), "/$key")?)?;
        if key != allowed_key && mentions_word(record, piece.garment)? {
            return Err("Another outfit or the current look uses this garment. Its decorations are shared. Choose a different garment to keep that look intact.".into());
        }
    }
    let cache = raw_at(raw, &format!("{PLAYERS}/{}/{CACHE}", view.player_index))?;
    let pos = original_rows(cache)?
        .iter()
        .position(|&v| v == old)
        .ok_or("Missing appearance row.")?;
    if pos < 12 || pos == 22 {
        return Err("This garment uses a reserved appearance position.".into());
    }
    let at = old.as_ptr() as usize - raw.as_ptr() as usize;
    let mut next = raw.to_vec();
    next.splice(at..at + old.len(), requested.bytes());
    let edited = save.with_section_from_draft(APPEARANCE, next, save.byte_len())?;
    if cached(&edited, view.player_index, piece.garment)? != Some(requested) {
        return Err("Decoration change did not reopen correctly.".into());
    }
    *save = edited;
    Ok(true)
}

pub(crate) fn apply(
    save: &mut Save,
    owner: Owner,
    key: u32,
    expected: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
    hidden: &Hidden,
) -> Result<(), String> {
    apply_with_player(save, owner, key, expected, edit, grants, hidden, &BTreeSet::new())
}

pub(crate) fn apply_with_player(
    save: &mut Save,
    owner: Owner,
    key: u32,
    expected: &Outfit,
    edit: &Outfit,
    grants: &BTreeSet<u32>,
    hidden: &Hidden,
    player: &BTreeSet<Piece>,
) -> Result<(), String> {
    validate(owner, edit, hidden)?;
    let mut draft = save.clone();
    if expected != edit || !grants.is_empty() {
        Wardrobe::apply_composition(&mut draft, owner, key, expected, edit, grants)?;
    }
    prepare_with_layers(&mut draft, owner, key, edit, hidden, player)?;
    *save = draft;
    Ok(())
}

pub(crate) fn toggles(ui: &mut eframe::egui::Ui, owner: Owner, piece: Piece, hidden: &mut Hidden) {
    let available = ids(owner, piece);
    let count = available.len();
    for (index, id) in available.into_iter().enumerate() {
        let mut show = !hidden
            .get(&piece.garment)
            .is_some_and(|off| off.contains(&id));
        let label = match (id, count) {
            (0x6d48fc16, _) => "Black cross patches".to_owned(),
            (_, 1) => "Show decoration".to_owned(),
            _ => format!("Decoration {}  ·  {id:08X}", index + 1),
        };
        if ui
            .checkbox(&mut show, label)
            .on_hover_text(format!("Decoration {id:08X}"))
            .changed()
        {
            let choice = hidden.entry(piece.garment).or_default();
            if show {
                choice.remove(&id);
            } else {
                choice.insert(id);
            }
            if choice.is_empty() {
                hidden.remove(&piece.garment);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DENIM: Piece = Piece {
        garment: 0xc3eec7e4,
        state: BASE,
    };
    const CROSS: u32 = 0x6d48fc16;

    fn round_trip(save: Save) {
        let owner = Owner::Jason;
        let original = save.bytes();
        let before = Wardrobe::read(&save, owner).unwrap();
        let slot = before
            .slots
            .iter()
            .filter(|s| s.key != before.active && s.record.flag == 0)
            .min_by_key(|s| (!s.record.empty(), s.record.pieces.len()))
            .unwrap();
        let mut outfit = Outfit::blank();
        before.stage_npc_piece(&mut outfit, DENIM, None).unwrap();
        assert_eq!(ids(owner, DENIM), BTreeSet::from([CROSS]));
        let hide = Hidden::from([(DENIM.garment, BTreeSet::from([CROSS]))]);
        let mut edit = save.clone();
        let grants = BTreeSet::new();
        apply(
            &mut edit,
            owner,
            slot.key,
            &slot.record,
            &outfit,
            &grants,
            &hide,
        )
        .unwrap();
        let plain = Save::load(&edit.bytes()).unwrap();
        let view = Wardrobe::read(&plain, owner).unwrap();
        assert_eq!(read(&plain, &view, &outfit), hide);
        assert_eq!(view.active_record, before.active_record);
        assert!(
            before
                .slots
                .iter()
                .zip(&view.slots)
                .all(|(a, b)| a.key == slot.key || a.record == b.record)
        );
        let raw = recipe::encode(&plain, &view, slot.key, &outfit, &outfit, &grants).unwrap();
        let code = recipe::share_code(&raw, owner).unwrap();
        assert!(code.starts_with("VSO2-J-"));
        for data in [&raw[..], code.as_bytes()] {
            let mut review = recipe::review(&save, &before, slot.key, data).unwrap();
            let mut imported = save.clone();
            review.confirm_effects(true);
            review.apply(&mut imported).unwrap();
            assert_eq!(imported.bytes(), plain.bytes());
        }
        let second = view
            .slots
            .iter()
            .find(|s| s.key != slot.key && s.key != view.active)
            .unwrap();
        let mut shared = plain.clone();
        apply(
            &mut shared,
            owner,
            second.key,
            &second.record,
            &outfit,
            &grants,
            &hide,
        )
        .unwrap();
        let unchanged = shared.bytes();
        assert!(
            apply(
                &mut shared,
                owner,
                slot.key,
                &outfit,
                &outfit,
                &grants,
                &Hidden::new()
            )
            .is_err()
        );
        assert_eq!(unchanged, shared.bytes());
        let mut restored = plain.clone();
        apply(
            &mut restored,
            owner,
            slot.key,
            &outfit,
            &outfit,
            &grants,
            &Hidden::new(),
        )
        .unwrap();
        let mut standard = save.clone();
        apply_prepared(
            &mut standard,
            owner,
            slot.key,
            &slot.record,
            &outfit,
            &grants,
        )
        .unwrap();
        assert_eq!(restored.bytes(), standard.bytes());
        let bad = Hidden::from([(DENIM.garment, BTreeSet::from([0xbaadf00d]))]);
        let unchanged = edit.bytes();
        assert!(apply(&mut edit, owner, slot.key, &outfit, &outfit, &grants, &bad).is_err());
        assert_eq!(edit.bytes(), unchanged);
        assert_eq!(save.bytes(), original);
    }

    #[test]
    fn prints_reopen_share_restore_and_protect_sibling_looks() {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let before = Wardrobe::read(&save, Owner::Jason).unwrap();
        let path = format!("{PLAYERS}/{}/{CACHE}", before.player_index);
        let blank = json!({(GARMENT):{"$data":"0x00000000"}});
        save.patch_section(APPEARANCE, &[(&path, Value::Array(vec![blank; 23]))])
            .unwrap();
        round_trip(save)
    }

    #[test]
    #[ignore = "read-only check on an existing local, decrypted slot"]
    fn local_decoration_round_trip() {
        let p = std::path::PathBuf::from(std::env::var_os("VICE_LAYER_SOURCE").unwrap());
        let package = crate::package::Package::open(&p).unwrap();
        assert_eq!(package.slots.len(), 1);
        round_trip(Save::load(&package.read_slot(0).unwrap()).unwrap());
    }
}

#[cfg(test)]
mod scope_regressions {
    use super::*;

    const CROSS: u32 = 0x6d48fc16;
    const DENIM: Piece = Piece {
        garment: 0xc3eec7e4,
        state: BASE,
    };

    fn source() -> Save {
        let mut save =
            Save::load(include_bytes!("../fixtures/wardrobe-equipped-story.jsav")).unwrap();
        let view = Wardrobe::read(&save, Owner::Jason).unwrap();
        let path = format!("{PLAYERS}/{}/{CACHE}", view.player_index);
        let blank = json!({(GARMENT): {"$data": "0x00000000"}});
        save.patch_section(APPEARANCE, &[(&path, Value::Array(vec![blank; 23]))])
            .unwrap();
        save
    }

    #[test]
    fn hidden_slot_uses_the_same_garment_even_with_uppercase_hex() {
        let mut save = source();
        let owner = Owner::Jason;
        let view = Wardrobe::read(&save, owner).unwrap();
        let mut look = Outfit::blank();
        view.stage_npc_piece(&mut look, DENIM, None).unwrap();
        let slot = view
            .slots
            .iter()
            .find(|s| s.key != view.active && s.record.flag == 0)
            .expect("unworn synthetic slot");
        let hidden = Hidden::from([(DENIM.garment, BTreeSet::from([CROSS]))]);
        apply(
            &mut save,
            owner,
            slot.key,
            &slot.record,
            &look,
            &BTreeSet::new(),
            &hidden,
        )
        .unwrap();

        let records_path = format!("{PLAYERS}/{}/{RECORDS}", view.player_index);
        let appearance = save.section_json(APPEARANCE).unwrap();
        let records = appearance
            .pointer(&records_path)
            .unwrap()
            .as_array()
            .unwrap();
        let sibling = records
            .iter()
            .position(|r| hash(&r["$key"]) == Ok(HIDDEN))
            .unwrap();
        let kits_path = format!("{records_path}/{sibling}/{KITS}");
        save.patch_section(
            APPEARANCE,
            &[(
                &kits_path,
                json!([{
                    (GARMENT): {"$data": "0xC3EEC7E4"},
                    (STATE): {"$data": "0x44e21c90"}
                }]),
            )],
        )
        .unwrap();
        let before = save.bytes();
        let message = apply(
            &mut save,
            owner,
            slot.key,
            &look,
            &look,
            &BTreeSet::new(),
            &Hidden::new(),
        )
        .unwrap_err();
        assert!(message.contains("decorations are shared"), "{message}");
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn a_case_variant_cache_identity_is_found_and_its_payload_is_preserved() {
        let mut save = source();
        let owner = Owner::Jason;
        let view = Wardrobe::read(&save, owner).unwrap();
        let native = render_record(owner, DENIM).unwrap();
        let variant = native.replacen(r#""$data":"0xc3eec7e4""#, r#""$data":"0xC3EEC7E4""#, 1);
        assert_ne!(native, variant);
        let path = format!("{PLAYERS}/{}/{CACHE}/19", view.player_index);
        let raw = save.section_bytes(APPEARANCE).unwrap();
        let token = raw_at(raw, &path).unwrap();
        let start = token.as_ptr() as usize - raw.as_ptr() as usize;
        let mut edited = raw.to_vec();
        edited.splice(start..start + token.len(), variant.bytes());
        save = save
            .with_section_from_draft(APPEARANCE, edited, save.byte_len())
            .unwrap();
        assert_eq!(
            cached(&save, view.player_index, DENIM.garment).unwrap(),
            Some(variant.as_str())
        );
        let before = save.bytes();
        let off = suppress(native, &BTreeSet::from([CROSS])).unwrap();
        assert!(replace(&mut save, &view, 0, DENIM, &off).is_err());
        assert_eq!(save.bytes(), before);
    }

    #[test]
    fn wear_again_preserves_an_unknown_cache_payload_shared_with_a_saved_outfit() {
        let mut save = source();
        let owner = Owner::Jason;
        let view = Wardrobe::read(&save, owner).unwrap();
        let saved = view
            .slots
            .iter()
            .find(|s| s.key != view.active && s.record.flag == 0)
            .unwrap();
        let mut look = Outfit::blank();
        view.stage_npc_piece(&mut look, DENIM, None).unwrap();
        apply(
            &mut save,
            owner,
            saved.key,
            &saved.record,
            &look,
            &BTreeSet::new(),
            &Hidden::new(),
        )
        .unwrap();
        let worn = view.active_record.as_ref().unwrap().0;
        let kits_path = format!("{PLAYERS}/{}/{RECORDS}/{worn}/{KITS}", view.player_index);
        save.patch_section(
            APPEARANCE,
            &[(
                &kits_path,
                json!([{
                    (GARMENT): {"$data": "0xc3eec7e4"},
                    (STATE): {"$data": "0x44e21c90"}
                }]),
            )],
        )
        .unwrap();
        clothing::link_npc(&mut save, owner, DENIM.garment, DENIM.state, None).unwrap();
        let raw = save.section_bytes(APPEARANCE).unwrap();
        let token = cached(&save, view.player_index, DENIM.garment)
            .unwrap()
            .unwrap();
        let at = token.as_ptr() as usize - raw.as_ptr() as usize;
        let mut edited = raw.to_vec();
        edited.splice(
            at + 1..at + 1,
            br#""opaque-extension":"keep","#.iter().copied(),
        );
        save = save
            .with_section_from_draft(APPEARANCE, edited, save.byte_len())
            .unwrap();

        let before = save.bytes();
        let message = wear_from_outfit(&mut save, owner, saved.key, &[DENIM]).unwrap_err();
        assert!(message.contains("differs from this garment"), "{message}");
        assert_eq!(save.bytes(), before);
    }
}
