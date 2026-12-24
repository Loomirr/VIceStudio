use super::*;
use crate::draft_composer::compose;
use range_choice::{Piece, Selection, Stored};

#[derive(Deserialize)]
struct Comparison { cases: Vec<Case> }

#[derive(Deserialize)]
struct Case { #[serde(default)] key: String, packed_selection: Selection, writer_metadata: Metadata }

#[derive(Deserialize)]
struct Metadata {
    title: String,
    item: u32,
    preset: u32,
    group: String,
    children: Vec<(u32, u32)>,
    review_children: Vec<u32>,
}

impl Case {
    fn draft(self) -> (Selection, Draft) {
        let selected = self.packed_selection;
        let metadata = self.writer_metadata;
        let group = match metadata.group.as_str() {
            "" => Group::Unassigned,
            "Stock models" => Group::Stock,
            "Special vehicles" => Group::Special,
            "Police and emergency" => Group::PoliceAndEmergency,
            "Mission and standout builds" => Group::MissionAndStandout,
            _ => panic!("Unexpected test comparison group"),
        };
        let template = Draft { menu_revision: selected.menu_sha256, model: selected.model,
            configuration: selected.configuration, source_fingerprint: selected.source_sha256,
            remove: vec![], moves: vec![], insert: vec![], review_parts: vec![],
            children: metadata.children, review_children: metadata.review_children,
            title: Some(metadata.title), item: Some(metadata.item), preset: Some(metadata.preset), group };
        (selected, template)
    }
}

fn cases() -> Vec<Case> {
    let file = std::env::var_os("RANGE_WITNESSES").expect("set test-only packed witness path");
    let raw = std::fs::read(file).expect("read unpacked test-only witnesses");
    serde_json::from_slice::<Comparison>(&raw).unwrap().cases
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn all_fifty_six_lower_to_byte_order_equivalent_editor_recipes() {
    let (menu, native) = draft_bridge::backing().unwrap();
    let mut totals = [0usize; 6];
    for case in cases() {
        let (selection, draft) = case.draft();
        let (lowered, words) = selection.lower(menu, native, &draft).unwrap();
        let actual = compose(menu, native, &lowered).unwrap();
        let expected = super::super::Build::ExpandedStock(draft.model).recipe();
        assert_eq!(words, expected.parts, "{}", expected.title);
        assert_eq!((actual.model, actual.name, actual.title, actual.item, actual.preset),
                   (draft.model, expected.name.clone(), expected.title.clone(), expected.item, expected.preset));
        assert_eq!(actual.parts, expected.parts);
        assert_eq!(actual.children.iter().map(|row| (row.item, row.mount)).collect::<Vec<_>>(), expected.children);
        assert!(actual.children.iter().enumerate().all(|(index, row)| row.quantity == 1
            && u64::from(row.offset) == expected.child_offset(index) && row.equipped == expected.equipped.contains(&index)));
        totals[0] += 1;
        totals[1] += lowered.remove.len();
        totals[2] += lowered.moves.len();
        totals[3] += lowered.insert.len();
        totals[4] += lowered.review_parts.len();
        totals[5] += actual.children.len();
    }
    assert_eq!(totals, [56, 2515, 808, 3104, 1634, 248]);
    println!("56 exact packed writer projections, 1,634 part reviews, 248 ordered fitted items");
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn saved_packed_choices_reopen_as_fresh_unprepared_drafts() {
    let (menu, native) = draft_bridge::backing().unwrap();
    let (selection, _) = cases().into_iter().find(|row| !row.packed_selection.reviews.is_empty()).unwrap().draft();
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("own-packed-configuration.json");
    let title = "My packed setup".to_owned();
    let file = Stored::new(title.clone(), selection.clone());
    file.write(&path).unwrap();
    let contents = std::fs::read_to_string(&path).unwrap();
    assert!(!contents.contains("document") && !contents.contains("equipped") && !contents.contains("children"));
    assert_eq!(Stored::read(&path).unwrap(), file);
    let mut picker = Picker::default();
    picker.import_packed(menu, native, &path).unwrap();
    assert_eq!(picker.title, title);
    assert!(picker.use_ranges && picker.import_review && picker.prepared.is_none());
    let choice = picker.resolved_draft(menu, native).unwrap();
    assert!(choice.children.is_empty() && !choice.review_parts.is_empty());
    assert_eq!(picker.ranges.selection.as_ref(), Some(&selection));
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn stale_range_duplicate_word_and_unreviewed_choice_are_rejected() {
    let (menu, native) = draft_bridge::backing().unwrap();
    let (selection, metadata) = cases().into_iter().find(|row| !row.packed_selection.reviews.is_empty()).unwrap().draft();
    let mut stale = selection.clone();
    let range = stale.pieces.iter_mut().find_map(|piece| match piece { Piece::Range(range) => Some(range), _ => None }).unwrap();
    range.source_sha256[0] ^= 1;
    assert!(stale.lower(menu, native, &metadata).unwrap_err().contains("donor range changed"));
    let mut repeated = selection.clone();
    repeated.pieces.push(repeated.pieces[0].clone());
    assert!(repeated.lower(menu, native, &metadata).unwrap_err().contains("repeated"));
    let mut unreviewed = selection.clone();
    unreviewed.reviews.clear();
    assert!(unreviewed.lower(menu, native, &metadata).unwrap_err().contains("each exact"));
    let mut outdated = selection;
    outdated.menu_sha256[0] ^= 1;
    assert!(outdated.lower(menu, native, &metadata).unwrap_err().contains("different native catalogue revision"));
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn file_projection_matches_source() {
    let directory=tempfile::tempdir().unwrap();
    let path=directory.path().join("config.json");
    let mut n=0;
    for case in cases() {
        let (selection, draft)=case.draft();
        Stored::new("Sample".to_owned(),selection).write(&path).unwrap();
        let expected=super::super::Build::ExpandedStock(draft.model).recipe();
        assert_eq!(super::packed_source(&path,draft.model).unwrap(),expected.parts);
        assert!(super::packed_source(&path,draft.model ^ 1).is_err());
        n+=1;
    }
    assert_eq!(n,56);
    std::fs::write(&path,b"{}").unwrap();
    assert!(super::packed_source(&path,0).is_err());
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn custom_variants_match_after_packed_import_and_explicit_fitment() {
    let (menu, native) = draft_bridge::backing().unwrap();
    let bytes = std::fs::read(std::env::var_os("VARIANT_WITNESSES").unwrap()).unwrap();
    let rows = serde_json::from_slice::<Comparison>(&bytes).unwrap().cases;
    let scratch = tempfile::tempdir().unwrap();
    let mut indices = BTreeSet::new();
    let mut totals = [0usize; 3];
    for case in rows {
        let index = case.key.strip_prefix("specials/").unwrap().parse::<usize>().unwrap();
        assert!(indices.insert(index));
        let (selection, draft) = case.draft();
        let expected = super::super::Build::ExpandedSpecial(index).recipe();
        let path = scratch.path().join(format!("{index}.json"));
        Stored::new(expected.title.clone(), selection).write(&path).unwrap();
        let mut picker = Picker::default();
        picker.import_packed(menu, native, &path).unwrap();
        assert!(picker.prepared.is_none());
        let target = picker.draft.as_mut().unwrap();
        assert!(target.children.is_empty());
        target.children.clone_from(&draft.children);
        target.review_children.clone_from(&draft.review_children);
        target.item = draft.item;
        target.preset = draft.preset;
        target.group = draft.group;
        let lowered = picker.resolved_draft(menu, native).unwrap();
        let actual = compose(menu, native, &lowered).unwrap();
        assert_eq!((actual.model, actual.name, actual.title, actual.item, actual.preset),
                   (draft.model, expected.name.clone(), expected.title.clone(), expected.item, expected.preset));
        assert_eq!(actual.parts, expected.parts);
        assert_eq!(actual.children.iter().map(|row| (row.item, row.mount)).collect::<Vec<_>>(), expected.children);
        assert!(actual.children.iter().enumerate().all(|(index, row)| row.quantity == 1
            && u64::from(row.offset) == expected.child_offset(index) && row.equipped == expected.equipped.contains(&index)));

        totals[0]+=1;
        totals[1]+=lowered.review_parts.len();
        totals[2]+=lowered.review_children.len();
    }
    assert_eq!(totals,[56,708,41]);
}

#[cfg_attr(not(feature = "private-comparison-tests"), ignore = "requires external comparison data")]
#[test]
fn all_custom_controls_can_be_chosen_from_an_empty_picker() {
    let (menu, native) = draft_bridge::backing().unwrap();
    let bytes = std::fs::read(std::env::var_os("VARIANT_WITNESSES").unwrap()).unwrap();
    let extra = serde_json::from_slice::<Comparison>(&bytes).unwrap().cases;
    let mut totals = [0usize; 3];
    for case in cases().into_iter().chain(extra) {
        let (selection, metadata) = case.draft();
        let mut picker = Picker::default();
        picker.set_configuration(selection.model, selection.configuration, menu, native);
        let options = menu.models.iter().find(|row| row.model == selection.model).unwrap();
        assert!(native.models[&selection.model].item_choices.contains(&metadata.item.unwrap()));
        let preset = metadata.preset.unwrap();
        assert!(preset == 0 || options.configurations.iter().any(|x| x.1 == preset));
        let draft = picker.draft.as_mut().unwrap();
        draft.item = metadata.item;
        draft.preset = metadata.preset;
        draft.group = metadata.group;
        draft.title = metadata.title.clone();
        let mut arranged = Selection::original(menu, native, draft).unwrap();
        arranged.pieces.clear();
        for piece in &selection.pieces {
            match piece {
                Piece::Range(r) => {
                    let row = range_choice::configuration(menu,native,selection.model,r.configuration).unwrap();
                    assert!(r.length > 0 && (r.start + r.length) as usize <= row.ordered_words.len());
                    assert_eq!(r.source_sha256, row.fingerprint);
                }
                Piece::Part(part) => {
                    assert!((part.part as usize) < menu.typed_parts.len());
                    if !picker.part_scope.contains(&part.part) && !arranged.reviews.contains(&part.part) {
                        arranged.reviews.push(part.part);
                    }
                }
            }
            arranged.pieces.push(piece.clone());
        }
        for &(id, offset) in &metadata.children {
            assert!(offset > 0 && (id as usize) < native.child_mounts.len());
            draft.children.push((id, offset));
            if !picker.child_scope.contains(&id) { draft.review_children.push(id); }
        }
        picker.title = metadata.title.clone().unwrap_or_default();
        totals[0]+=1;
        totals[1]+=arranged.reviews.len();
        totals[2]+=draft.review_children.len();
        picker.ranges.choose(arranged);
        picker.use_ranges = true;
        let resolved = picker.resolved_draft(menu, native).unwrap();
        let actual = compose(menu,native,&resolved).unwrap();
        let expected = compose(menu,native,&selection.lower(menu,native,&metadata).unwrap().0).unwrap();
        assert_eq!(actual,expected);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vehicle.vice.json");
        picker.save_vehicle(menu, native, &path).unwrap();
        assert!(picker.save_vehicle(menu, native, &path).is_err());
        let mut reopened = Picker::default();
        reopened.load_vehicle(menu, native, &path).unwrap();
        assert!(reopened.import_review && reopened.prepared.is_none());
        let live = reopened.resolved_draft(menu,native).unwrap();
        assert_eq!(compose(menu,native,&live).unwrap(), expected);
        let mut broken:serde_json::Value=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        broken["choices"]["model"]=serde_json::json!(0);
        std::fs::write(&path,serde_json::to_vec(&broken).unwrap()).unwrap();
        assert!(reopened.load_vehicle(menu,native,&path).is_err());
        assert_eq!(compose(menu,native,&reopened.resolved_draft(menu,native).unwrap()).unwrap(),expected);
    }
    assert_eq!(totals,[112,2342,49]);
}
