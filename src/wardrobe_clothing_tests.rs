use super::*;
use sha2::{Digest, Sha256};

const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
const EQUIPPED_STORY: &[u8] = include_bytes!("../fixtures/wardrobe-equipped-story.jsav");
const LUCIA_ITEM: u32 = 0x068c4c99;

#[test]
fn independent_catalogue_retains_exact_actor_slot_price_and_review_boundaries() {
    let items = catalogue();
    assert_eq!(items.len(), 8870);
    assert_eq!(items.values().filter(|item| item.ordinary).count(), 8867);
    assert_eq!(items.values().filter(|item| item.player_route()).count(), 213);
    assert_eq!(items.values().filter(|item| item.shop_price.is_some()).count(), 4176);

    let robe = &items[&0xe3c07ceb];
    assert_eq!(robe.slot, 0x2d09b655);
    assert_eq!(robe.shop_price, None);
    assert!(robe.fits(Owner::Lucia) && !robe.fits(Owner::Jason));
    assert!(robe.source_protected && robe.ordinary && !robe.player_route());
    assert_eq!(items[&0x0008a1ae].shop_price, Some(35));
    assert!(!items[&0x56557e79].player_route());
    assert!(!items[&0x649a1afe].player_route());
    for id in [0x39fc8baa, 0xe54125f5, 0xd63d6549] {
        assert!(!items[&id].ordinary);
    }
}

#[test]
fn matching_price_does_not_approve_the_other_variant() {
    const ITEM: u32 = 0x0c6bc76f;
    const SIBLING: u32 = 0x17eee6fa;
    let first = &catalogue()[&ITEM];
    let sibling = &catalogue()[&SIBLING];
    assert_eq!(first.shop_price, Some(245));
    assert_eq!(first.shop_price, sibling.shop_price);
    assert_eq!(first.slot, sibling.slot);

    let mut save = Save::load(STORY).unwrap();
    let before = save.bytes();
    assert!(ReviewGrant::plan(&save, Owner::Lucia, ITEM).is_err());
    assert!(grant(&mut save, Owner::Jason, SIBLING).is_err());
    let reviewed = ReviewGrant::plan(&save, Owner::Jason, ITEM).unwrap();
    assert_eq!(reviewed.item(), ITEM);
    assert_eq!(reviewed.slot(), first.slot);
    assert_eq!(save.bytes(), before);
    reviewed.apply(&mut save).unwrap();
    let reopened = Save::load(&save.bytes()).unwrap();
    let (_, rows) = inventory_rows(&reopened, Owner::Jason).unwrap();
    assert!(rows.iter().any(|row| row.garment == ITEM && row.slot == first.slot));
    assert!(!rows.iter().any(|row| row.garment == SIBLING));
}

#[test]
fn stale_or_reopened_draft_must_review_again() {
    let mut save = Save::load(STORY).unwrap();
    let expected = save.bytes();
    let reviewed = ReviewGrant::plan(&save, Owner::Lucia, LUCIA_ITEM).unwrap();
    assert_eq!(reviewed.owner(), Owner::Lucia);
    assert_eq!(reviewed.revision(), save.revision());
    let mut reopened = Save::load(&expected).unwrap();
    assert!(reviewed.apply(&mut reopened).is_err());
    assert_eq!(reopened.bytes(), expected);

    let pending = ReviewGrant::plan(&save, Owner::Lucia, LUCIA_ITEM).unwrap();
    grant_reviewed(&mut save, Owner::Jason, 0x0008a1ae).unwrap();
    let edited = save.bytes();
    assert!(pending.apply(&mut save).is_err());
    assert_eq!(save.bytes(), edited);
}

#[path = "npc_accessory_audit.rs"]
mod accessory_audit;

// Aggregate only. Never print account, path, slot labels or inventory identifiers.
#[test]
fn optional_local_npc_visibility_survey() {
    let Some(input) = std::env::var_os("VICE_VISIBILITY_ARCHIVE") else { return };
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("visibility.zip");
    std::fs::copy(input, &path).unwrap();
    let package = crate::package::Package::open(&path).unwrap();
    let targets = [npc_clothing::KODAK_PENDANT, 0xc3eec7e4, 0x4928ba55, 0x5cab126b];
    let mut totals = BTreeMap::new();
    let mut references = accessory_audit::Survey::default();
    let mut transitions = BTreeMap::<(Owner,u32),BTreeSet<String>>::new();
    for index in 0..package.slots.len() {
        let source = Save::load(&package.read_slot(index).unwrap()).unwrap();
        references.observe(&source).unwrap();
        let visibility = VisibilityIndex::read(&source).unwrap();
        println!("tables={} distinct={} focus={:?}",visibility.tables,visibility.rows.len(),targets.map(|id|visibility.get(id)));
        for owner in [Owner::Jason,Owner::Lucia] {
            let view = Wardrobe::read(&source,owner).unwrap();
            let mut tally = |group:&str,id:u32| {
                let state = visibility.get(id);
                *totals.entry(format!("{owner:?} {group} {state:?}")).or_insert(0usize)+=1;
            };
            for (id,_) in npc_clothing::inventory_candidates(owner) {
                if !npc_clothing::player_item(owner,id) { tally("NPC",id); }
            }
            for &id in npc_clothing::shared().keys().filter(|&&id|npc_clothing::player_item(owner,id)) {
                tally("Shared",id);
            }
            for &id in view.owned.keys() {
                tally("Owned",id);
                if catalogue().get(&id).is_some_and(|c|c.ordinary && c.fits(owner)) {
                    tally("Ordinary",id);
                    transitions.entry((owner,id)).or_default().insert(format!("{:?}",visibility.get(id)));
                }
            }
            for id in targets {
                if view.owned.contains_key(&id) { tally("Focus owned",id); }
                if view.active_record.as_ref().is_some_and(|(_,r)|r.pieces.iter().any(|p|p.garment==id)) {
                    tally("Focus worn",id);
                }
                if view.slots.iter().any(|slot|slot.record.pieces.iter().any(|p|p.garment==id)) {
                    tally("Focus named",id);
                }
            }
        }
    }
    references.report();
    println!("Across {} slots {totals:?}",package.slots.len());
    for ((owner,_),states) in transitions {
        if states.contains("State(0)") { println!("Observed ordinary item across owned slots {owner:?} {states:?}"); }
    }
}

#[test]
fn optional_local_wardrobe_readback() {
    let Some(input)=std::env::var_os("VICE_TEST_WARDROBE_JSAV") else { return };
    let raw=std::fs::read(input).unwrap();
    for who in [Owner::Jason,Owner::Lucia] {
        let mut save=Save::load(&raw).unwrap();
        let old=Wardrobe::read(&save,who).unwrap();
        if old.owned.contains_key(&npc_clothing::KODAK_PENDANT){continue;}
        grant_npc(&mut save,who,npc_clothing::KODAK_PENDANT).unwrap();
        let reopened=Save::load(&save.bytes()).unwrap();
        let after=Wardrobe::read(&reopened,who).unwrap();
        assert_eq!(after.rows.len(),old.rows.len()+1);
        assert_eq!(after.owned[&npc_clothing::KODAK_PENDANT],0xa94cdcc3);
        assert!(after.active_record==old.active_record);
        eprintln!("{who:?} pendant inventory stored and reopened");
    }
}

#[test]
fn mapped_npc_inventory_round_trip() {
    let original = Save::load(STORY).unwrap();
    for who in [Owner::Jason, Owner::Lucia] {
        let before = Wardrobe::read(&original, who).unwrap();
        let mut verified = 0;
        let mut jewelry_count=0;
        for (id, _) in npc_clothing::inventory_candidates(who) {
            if before.owned.contains_key(&id) {
                continue;
            }
            let mut copy = original.clone();
            grant_npc(&mut copy, who, id).unwrap_or_else(|e| panic!("{who:?} {id:08x} {e}"));
            let mut reopened = Save::load(&copy.bytes()).unwrap();
            let view = Wardrobe::read(&reopened, who).unwrap();
            assert_eq!(view.rows.len(), before.rows.len() + 1);
            assert_eq!(
                view.owned.get(&id).copied(),
                npc_clothing::inventory_slot(who, id)
            );
            assert_eq!(
                reopened.section_bytes(APPEARANCE),
                original.section_bytes(APPEARANCE)
            );
            assert!(view.states.contains_key(&id));
            assert!(grant_npc(&mut reopened, who, id).is_err());
            assert_eq!(reopened.bytes(), copy.bytes());
            if npc_clothing::jewelry().iter().any(|r|r.piece.garment==id){jewelry_count+=1;}
            verified += 1;
        }
        eprintln!("{who:?} verified {verified} NPC wardrobe grants, including {jewelry_count} jewelry IDs");
        assert!(verified >= 820);
        let mut copy = original.clone();
        grant_npc(&mut copy, who, npc_clothing::KODAK_PENDANT).unwrap();
        assert_eq!(
            Wardrobe::read(&copy, who)
                .unwrap()
                .owned
                .get(&npc_clothing::KODAK_PENDANT),
            Some(&0xa94cdcc3)
        );
        assert!(grant_npc(&mut copy, who, 0).is_err());
    }
}
const OLD: Piece = Piece {
    garment: 0x49b92d9f,
    state: 0x44e21c90,
};
const NEW: Piece = Piece {
    garment: 0x03ca8ee1,
    state: 0x44e21c90,
};

// The Python fixture oracle serializes the expected wardrobe data independently.
// These digests cover every byte of the resulting synthetic save.
#[test]
fn adding_one_garment_matches_expected_bytes_and_duplicates_are_atomic() {
    let mut save = Save::load(STORY).unwrap();
    grant_reviewed(&mut save, Owner::Lucia, LUCIA_ITEM).unwrap();
    let expected = "2c76b73d2e7633c9e650f76fda29a6208ad196d8b6a06b3d9f0f163336009a7f";
    assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), expected);
    let before = save.bytes();
    assert!(grant_reviewed(&mut save, Owner::Lucia, LUCIA_ITEM).is_err());
    assert!(grant_reviewed(&mut save, Owner::Jason, LUCIA_ITEM).is_err());
    assert!(grant_reviewed(&mut save, Owner::Lucia, 0).is_err());
    assert_eq!(save.bytes(), before);
}

#[test]
fn first_jason_garment_initializes_empty_inventory_columns() {
    let mut save = Save::load(STORY).unwrap();
    assert!(Wardrobe::read(&save, Owner::Jason).unwrap().rows.is_empty());
    grant_reviewed(&mut save, Owner::Jason, 0x0008a1ae).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(save.bytes())),
        "c0df47492074133e7ab99c46f43bdf452c27505871f934320e8d242341786e9c"
    );
}

#[test]
fn current_look_replacement_matches_expected_bytes_and_protects_saved_templates() {
    let mut save = Save::load(EQUIPPED_STORY).unwrap();
    let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
    let active = &view.active_record.as_ref().unwrap().1;
    assert_eq!(active.pieces[0], OLD);
    assert_eq!(active.pieces.len(), 2);
    let remaining = active.pieces[1];
    let saved = |v: &Wardrobe| {
        v.slots
            .iter()
            .map(|s| (s.key, s.record.clone()))
            .collect::<Vec<_>>()
    };
    let slots_before = saved(&view);
    view.change_worn(&mut save, OLD, NEW).unwrap();
    let next = Wardrobe::read(&Save::load(&save.bytes()).unwrap(), Owner::Lucia).unwrap();
    assert_eq!(next.active, view.active);
    assert_eq!(next.active_record.unwrap().1.pieces, vec![remaining, NEW]);
    assert_eq!(
        saved(&Wardrobe::read(&save, Owner::Lucia).unwrap()),
        slots_before
    );
    let expected = "8cb69657ee4f9d46c15d7e77b2d083b4a1cebed24e6582ccf82708ae27ea09d4";
    assert!(linked(&save,Owner::Lucia,NEW.garment,NEW.state).unwrap());
    assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), expected);
    let after = save.bytes();
    assert!(view.change_worn(&mut save, OLD, NEW).is_err());
    assert_eq!(after, save.bytes());
}

#[test]
fn state_only_updates_both_copies_and_rejects_bad_links() {
    let mut save=Save::load(EQUIPPED_STORY).unwrap();
    let view=Wardrobe::read(&save,Owner::Lucia).unwrap();
    let base=format!("{INV_PLAYERS}/{}/{WARD}/{WEAR_STATE}/$data",view.inventory_index);
    let second=format!("{PLAYERS}/{}/$0x8272bc03/$data",view.player_index);
    let named=format!("{PLAYERS}/{}/{RECORDS}/{}/{KITS}",view.player_index,view.slots[0].index);
    let alternative=0x9dbbfb97u32;
    save.patch_section(APPEARANCE,&[(&named,json!([{(GARMENT):{"$data":"0x49b92d9f"},(STATE):{"$data":"0x9dbbfb97"}}]))]).unwrap();
    let change=Piece{state:alternative,..OLD};
    for (section,key,value) in [(INVENTORY,base.clone(),json!([0,0])),(APPEARANCE,second,json!("0x563e915a"))] {
        let mut bad=save.clone();
        bad.patch_section(section,&[(&key,value)]).unwrap();
        let v=Wardrobe::read(&bad,Owner::Lucia).unwrap();
        let initial=bad.bytes();
        assert!(v.change_worn(&mut bad,OLD,change).is_err());
        assert!(bad.bytes()==initial);
    }
    let v=Wardrobe::read(&save,Owner::Lucia).unwrap();
    v.change_worn(&mut save,OLD,change).unwrap();
    let reopened=Save::load(&save.bytes()).unwrap();
    assert!(linked(&reopened,Owner::Lucia,OLD.garment,alternative).unwrap());
    assert_eq!(reopened.section_json(INVENTORY).unwrap().pointer(&base),Some(&json!([alternative,0,0])));
    let after=Wardrobe::read(&reopened,Owner::Lucia).unwrap();
    assert!(after.rows==v.rows && after.slots[0].record==v.slots[0].record);
}

#[test]
fn disagreeing_inventory_flag_saved_template_and_wrong_state_are_refused() {
    let mut save = Save::load(EQUIPPED_STORY).unwrap();
    let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
    assert!(
        view.change_worn(&mut save, OLD, Piece { state: 0, ..NEW })
            .is_err()
    );
    assert!(
        view.change_worn(
            &mut save,
            OLD,
            Piece {
                garment: 0xae5dbc02,
                ..NEW
            }
        )
        .is_err()
    );
    assert_eq!(save.bytes(), EQUIPPED_STORY);
    let flag_index = view
        .worn_row(OLD.garment, catalogue()[&OLD.garment].slot)
        .unwrap();
    let flag = format!(
        "{INV_PLAYERS}/{}/{WARD}/{EQUIPPED}/{flag_index}",
        view.inventory_index
    );
    save.patch_section(INVENTORY, &[(&flag, json!(false))])
        .unwrap();
    let view = Wardrobe::read(&save, Owner::Lucia).unwrap();
    let before = save.bytes();
    assert!(view.change_worn(&mut save, OLD, NEW).is_err());
    assert_eq!(save.bytes(), before);
    let active = format!("{PLAYERS}/{}/$0x6a7e136d/$data", view.player_index);
    save.patch_section(APPEARANCE, &[(&active, json!("0xe251a9c6"))])
        .unwrap();
    let shared = Wardrobe::read(&save, Owner::Lucia).unwrap();
    let before = save.bytes();
    assert!(shared.change_worn(&mut save, OLD, NEW).is_err());
    assert_eq!(save.bytes(), before);
}

#[test]
fn malformed_and_duplicate_unlock_entries_are_not_grants() {
    let mut save = Save::load(STORY).unwrap();
    assert_eq!(VisibilityIndex::read(&save).unwrap().get(11), Visibility::NoTable);
    for (states, expected) in [
        (json!([0, 7, 8]), Some(Visibility::Unclear)),
        (json!([0, 7]), None),
    ] {
        let table = json!({"$0x7a47cb05":{"$0x6296c122":{
            (IDS):{"$content":"int_array","$data":[11, LUCIA_ITEM, 11]},
            (STATES):{"$content":"char_array","$data":states}
        }}});
        save.replace_section(0x6296c122, serde_json::to_vec(&table).unwrap()).unwrap();
        assert_eq!(VisibilityIndex::read(&save).ok().map(|v| v.get(11)), expected);
        assert!(item_unlock(&save, 11).is_err());
    }
}

#[test]
fn reviewed_item_preserves_zero_and_other_visibility_states() {
    const RESTRICTED: u32 = 0x649a1afe;
    let garment = &catalogue()[&RESTRICTED];
    let (who, other) = if garment.fits(Owner::Lucia) {
        (Owner::Lucia, Owner::Jason)
    } else {
        (Owner::Jason, Owner::Lucia)
    };
    for value in [None, Some(0), Some(14), Some(15)] {
        let mut save = Save::load(STORY).unwrap();
        let section = 0x6296c122;
        if let Some(value) = value {
            let table = json!({"$0x7a47cb05":{"$0x6296c122":{
                (IDS):{"$content":"int_array","$data":[11, RESTRICTED, 22]},
                (STATES):{"$content":"char_array","$data":[7, value, 1]}
            }}});
            save.replace_section(section, serde_json::to_vec(&table).unwrap()).unwrap();
        }
        let before = save.clone();
        assert!(ReviewGrant::plan(&save, other, RESTRICTED).is_err());
        let review = ReviewGrant::plan(&save, who, RESTRICTED).unwrap();
        assert_eq!(save.bytes(), before.bytes());
        review.apply(&mut save).unwrap();
        let reopened = Save::load(&save.bytes()).unwrap();
        assert_eq!(item_unlock(&reopened, RESTRICTED).unwrap().map(|(_, _, value)| value), value);
        assert_eq!(before.section_bytes(section), reopened.section_bytes(section));
        assert_eq!(before.section_bytes(APPEARANCE), reopened.section_bytes(APPEARANCE));
        assert_eq!(inventory_rows(&before, other).unwrap(), inventory_rows(&reopened, other).unwrap());
        assert!(inventory_rows(&reopened, who).unwrap().1.iter().any(|row| {
            row.garment == RESTRICTED && row.slot == garment.slot && !row.equipped
        }));
        assert!(ReviewGrant::plan(&reopened, who, RESTRICTED).is_err());
    }
}

fn local_wardrobe_evidence(
    before: &Save,
    after: &Save,
    owner: Owner,
    item: u32,
    reload: Option<&Save>,
) -> Result<Value, String> {
    fn target(rows: &[WearRow], item: u32) -> Result<Option<Value>, String> {
        let mut found = rows.iter().filter(|row| row.garment == item);
        let first = found.next();
        if found.next().is_some() {
            return Err("The selected garment has duplicate inventory rows.".into());
        }
        Ok(first.map(|row| json!({
            "slot": format!("{:08X}", row.slot),
            "equipped": row.equipped,
        })))
    }
    fn unlock(save: &Save, item: u32) -> Result<Option<u8>, String> {
        // Discard section and path; the output contains no instance identifiers.
        Ok(item_unlock(save, item)?.map(|(_, _, state)| state))
    }
    let other = match owner {
        Owner::Lucia => Owner::Jason,
        Owner::Jason => Owner::Lucia,
    };
    let (_, a) = inventory_rows(before, owner)?;
    let (_, b) = inventory_rows(after, owner)?;
    let first = target(&a, item)?;
    let second = target(&b, item)?;
    let a_unlock = unlock(before, item)?;
    let b_unlock = unlock(after, item)?;
    let unrelated_selected_rows_unchanged = a.iter().filter(|r| r.garment != item)
        .eq(b.iter().filter(|r| r.garment != item));
    let other_wardrobe_unchanged = inventory_rows(before, other)?.1 == inventory_rows(after, other)?.1;
    let persisted = reload.map(|save| -> Result<Value, String> {
        let (_, rows) = inventory_rows(save, owner)?;
        let row = target(&rows, item)?;
        let state = unlock(save, item)?;
        Ok(json!({
            "row": row,
            "unlock_value": state,
            "same_as_after": row == second && state == b_unlock,
        }))
    }).transpose()?;
    Ok(json!({
        "character": owner.name(),
        "item": format!("{item:08X}"),
        "before_row": first,
        "after_row": second,
        "before_unlock_value": a_unlock,
        "after_unlock_value": b_unlock,
        "newly_owned": first.is_none() && second.is_some(),
        "other_selected_wardrobe_rows_unchanged": unrelated_selected_rows_unchanged,
        "other_character_wardrobe_rows_unchanged": other_wardrobe_unchanged,
        "reload": persisted,
        "scope": "Selected item and wardrobe inventory only; source, presentation and whole-save equality are not asserted.",
    }))
}

#[test]
fn wardrobe_pair_reports_synthetic_new_purchase_and_repeat_separately() {
    let before = Save::load(STORY).unwrap();
    let mut after = before.clone();
    grant_reviewed(&mut after, Owner::Lucia, LUCIA_ITEM).unwrap();
    let reload = Save::load(&after.bytes()).unwrap();
    let report = local_wardrobe_evidence(&before, &after, Owner::Lucia, LUCIA_ITEM, Some(&reload)).unwrap();
    assert!(report["before_row"].is_null());
    assert_eq!(report["item"], "068C4C99");
    assert_eq!(report["after_row"]["equipped"], false);
    assert_eq!(report["newly_owned"], true);
    assert_eq!(report["other_selected_wardrobe_rows_unchanged"], true);
    assert_eq!(report["other_character_wardrobe_rows_unchanged"], true);
    assert_eq!(report["reload"]["same_as_after"], true);

    let unchanged = local_wardrobe_evidence(&after, &after, Owner::Lucia, LUCIA_ITEM, None).unwrap();
    assert_eq!(unchanged["newly_owned"], false);
    assert!(unchanged["reload"].is_null());
    let lost = local_wardrobe_evidence(&before, &after, Owner::Lucia, LUCIA_ITEM, Some(&before)).unwrap();
    assert_eq!(lost["newly_owned"], true);
    assert_eq!(lost["reload"]["same_as_after"], false);
}

#[test]
#[ignore = "optional read-only probe for authorized already-readable local copies"]
fn local_wardrobe_pair_probe() {
    use std::{env, fs, io::Read};
    fn open(path: std::ffi::OsString) -> Save {
        let file = fs::File::open(path).expect("Cannot open selected slot.");
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes).expect("Cannot read selected slot.");
        assert!(bytes.len() <= 32 * 1024 * 1024, "Selected slot exceeds the 32 MiB audit limit.");
        Save::load(&bytes).expect("Selected slot is not a supported readable JSAV.")
    }
    let before = open(env::var_os("VICE_WARDROBE_BEFORE").expect("Set VICE_WARDROBE_BEFORE."));
    let after = open(env::var_os("VICE_WARDROBE_AFTER").expect("Set VICE_WARDROBE_AFTER."));
    let owner = match env::var("VICE_WARDROBE_OWNER").as_deref() {
        Ok("lucia") => Owner::Lucia,
        Ok("jason") => Owner::Jason,
        _ => panic!("Use lucia or jason for VICE_WARDROBE_OWNER."),
    };
    let raw = env::var("VICE_WARDROBE_ITEM").expect("Set VICE_WARDROBE_ITEM.");
    assert!(raw.len() == 8 && raw.bytes().all(|b| b.is_ascii_hexdigit()), "Use eight hex digits.");
    let item = u32::from_str_radix(&raw, 16).unwrap();
    let reload = env::var_os("VICE_WARDROBE_RELOAD").map(open);
    let report = local_wardrobe_evidence(&before, &after, owner, item, reload.as_ref())
        .expect("Selected observations did not have a recognizable wardrobe layout.");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[test]
fn npc_inventory_always_preserves_visibility() {
    let id = npc_clothing::KODAK_PENDANT;
    for state in [None, Some(0u8), Some(14), Some(15)] {
        let mut save = Save::load(STORY).unwrap();
        if let Some(value) = state {
            let table = json!({"$0x7a47cb05":{"$0x6296c122":{
                (IDS):{"$content":"int_array","$data":[id,11]},
                (STATES):{"$content":"char_array","$data":[value,0]}
            }}});
            save.replace_section(0x6296c122,serde_json::to_vec(&table).unwrap()).unwrap();
            assert_eq!(item_unlock(&save,id).unwrap().unwrap().2,value);
        }
        let before=save.clone();
        grant_npc(&mut save,Owner::Jason,id).unwrap();
        let mut reopened=Save::load(&save.bytes()).unwrap();
        assert_eq!(Wardrobe::read(&reopened,Owner::Jason).unwrap().owned.get(&id),
            npc_clothing::inventory_slot(Owner::Jason,id).as_ref());
        assert!(before.section_bodies().filter(|(key,_)|*key!=INVENTORY)
            .eq(reopened.section_bodies().filter(|(key,_)|*key!=INVENTORY)));
        let bytes=reopened.bytes();
        assert!(grant_npc(&mut reopened,Owner::Jason,id).is_err());
        assert_eq!(reopened.bytes(),bytes);
    }
}
// Place in wardrobe_clothing_tests.rs. The existing STORY fixture is synthetic.
#[test]
fn supported_npc_inventory_record_preserves_visibility_in_all_four_cases() {
    let item = npc_clothing::KODAK_PENDANT;
    const UNRELATED: u32 = 11;
    const VISIBILITY_SECTION: u32 = 0x6296c122;

    for owner in [Owner::Jason, Owner::Lucia] {
        let slot = npc_clothing::inventory_slot(owner, item).unwrap();
        let other = match owner {
            Owner::Jason => Owner::Lucia,
            Owner::Lucia => Owner::Jason,
        };
        for state in [Some(0_u8), None, Some(14), Some(15)] {
            let mut save = Save::load(STORY).unwrap();
            let mut ids = vec![UNRELATED];
            let mut states = vec![7_u8];
            if let Some(value) = state {
                ids.push(item);
                states.push(value);
            }
            let table = json!({"$0x7a47cb05":{"$0x6296c122":{
                (IDS):{"$content":"int_array","$data":ids},
                (STATES):{"$content":"char_array","$data":states}
            }}});
            save.replace_section(VISIBILITY_SECTION, serde_json::to_vec(&table).unwrap())
                .unwrap();
            let before = save.clone();
            let (_, before_rows) = inventory_rows(&before, owner).unwrap();
            let before_other = inventory_rows(&before, other).unwrap();
            assert_eq!(item_unlock(&before, item).unwrap().map(|(_, _, value)| value), state);

            grant_npc(&mut save, owner, item).unwrap();
            let reopened = Save::load(&save.bytes()).unwrap();
            let (_, after_rows) = inventory_rows(&reopened, owner).unwrap();
            assert!(after_rows.strip_suffix(&[WearRow { garment: item, slot, equipped: false }])
                == Some(before_rows.as_slice()));
            assert!(inventory_rows(&reopened, other).unwrap() == before_other);
            assert_eq!(item_unlock(&reopened, item).unwrap().map(|(_, _, value)| value), state);
            assert!(before.section_bodies().filter(|(id, _)| *id != INVENTORY)
                .eq(reopened.section_bodies().filter(|(id, _)| *id != INVENTORY)));
        }
    }
}
