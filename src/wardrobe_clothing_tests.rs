use super::*;
use sha2::{Digest, Sha256};

const STORY: &[u8] = include_bytes!("../fixtures/wardrobe-story.jsav");
const EQUIPPED_STORY: &[u8] = include_bytes!("../fixtures/wardrobe-equipped-story.jsav");
const LUCIA_ITEM: u32 = 0x068c4c99;
const OLD: Piece = Piece {
    garment: 0x49b92d9f,
    state: 0x44e21c90,
};
const NEW: Piece = Piece {
    garment: 0x03ca8ee1,
    state: 0x44e21c90,
};

// Independent oracle: Save Garage 1.52.0 items.apply/equip.apply on the synthetic story,
// then money.repad. These digests cover every byte of the resulting save.
#[test]
fn adding_one_garment_matches_reference_and_duplicates_are_atomic() {
    let mut save = Save::load(STORY).unwrap();
    grant(&mut save, Owner::Lucia, LUCIA_ITEM).unwrap();
    let expected = "883a6edcbb9b834a0048534fa8089454324173c190e67c8472f1d85eb126b748";
    assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), expected);
    let before = save.bytes();
    assert!(grant(&mut save, Owner::Lucia, LUCIA_ITEM).is_err());
    assert!(grant(&mut save, Owner::Jason, LUCIA_ITEM).is_err());
    assert!(grant(&mut save, Owner::Lucia, 0).is_err());
    assert_eq!(save.bytes(), before);
}

#[test]
fn first_jason_garment_initializes_empty_inventory_columns() {
    let mut save = Save::load(STORY).unwrap();
    assert!(Wardrobe::read(&save, Owner::Jason).unwrap().rows.is_empty());
    grant(&mut save, Owner::Jason, 0x0008a1ae).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(save.bytes())),
        "c72680f7d5f3c2f38a55cfd02126f9280a9379e9808731baf35c12b05b5213ff"
    );
}

#[test]
fn current_look_replacement_matches_reference_and_protects_saved_templates() {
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
    let expected = "8491a57f4796ad3f7aa838599692b086b2fda6a5a13ebe4cd7e3115831f93150";
    assert_eq!(format!("{:x}", Sha256::digest(save.bytes())), expected);
    let after = save.bytes();
    assert!(view.change_worn(&mut save, OLD, NEW).is_err());
    assert_eq!(after, save.bytes());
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
fn granting_clothing_changes_only_its_zero_unlock_state() {
    // The synthetic story lacks unlock rows. Insert a typed table in a spare test section.
    let mut save = Save::load(STORY).unwrap();
    let section = 0x6296c122;
    let table = json!({"$0x7a47cb05":{"$0x6296c122":{
        (IDS):{"$content":"int_array","$data":[11,LUCIA_ITEM,22]},
        (STATES):{"$content":"char_array","$data":[7,0,1]}
    }}});
    save.replace_section(section, serde_json::to_vec(&table).unwrap())
        .unwrap();
    grant(&mut save, Owner::Lucia, LUCIA_ITEM).unwrap();
    let updated = save.section_json(section).unwrap();
    assert_eq!(
        updated["$0x7a47cb05"]["$0x6296c122"][STATES]["$data"],
        json!([7, 15, 1])
    );
    assert_eq!(
        updated["$0x7a47cb05"]["$0x6296c122"][IDS],
        table["$0x7a47cb05"]["$0x6296c122"][IDS]
    );
}
