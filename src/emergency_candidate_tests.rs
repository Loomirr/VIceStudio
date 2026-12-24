use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn emergency_candidate_native_picks_match_archives_and_detached_reference_is_read_only() {
    let native = specials();
    let archived = legacy_specials();
    assert_eq!((native.len(), archived.len()), (2, 6));
    assert_eq!(
        selectable_builds().into_iter().filter(|entry| entry.group() == "Police and emergency").count(),
        2
    );
    let tempesta = game_hash("tempesta");
    let detached = "Valiant Tempesta";
    let actual = glass_sources().filter(|(model, title, _)| *model == tempesta && *title == detached).collect::<Vec<_>>();
    let old = archived.iter().find(|entry| entry.title == detached).unwrap();
    assert_eq!(actual, vec![(tempesta, detached, old.recipe.parts.as_slice())]);
    assert!(!ordinary_livery_sources().any(|(model, title, _, item, _)| model == tempesta && title == detached && item == Some(0x36167500)));
    let open = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let parking = choices(&open, &Inventory::parse(&open).unwrap()).unwrap().spaces[0];
    for (index, ready) in native.iter().enumerate() {
        let legacy = archived.iter().position(|row| row.title == ready.title).unwrap();
        let mut expected = open.clone();
        let mut actual = open.clone();
        let old = create_build(&mut expected, parking, Build::LegacySpecial(legacy), "NEW 008").unwrap();
        let new = create_build(&mut actual, parking, Build::Special(index), "NEW 008").unwrap();
        assert_eq!(old, new);
        assert_eq!(actual.bytes(), expected.bytes(), "{}", ready.title);
        println!("Native emergency ready build: {}", ready.title);
    }
}

#[test]
fn emergency_candidate_manual_cannot_cross_model_target_or_skip_current_slot() {
    let mut save = Save::load(include_bytes!("../fixtures/garage-full.jsav")).unwrap();
    let (inventory, cars) = garage(&save).unwrap();
    let selected = &cars[0];
    let target = replacement::target(&save, &inventory, selected).unwrap();
    let before = save.bytes();
    let revision = save.revision();
    let draft = manual_special::archived_recipe(Build::Special(0));
    assert!(replacement::replace_with_manual(&mut save, None, revision, selected, &draft, "NEW 008", false).is_err());
    assert!(replacement::replace_with_manual(&mut save, Some(target.space), revision+1, selected, &draft, "NEW 008", false).is_err());
    let mut wrong_identity = manual_special::archived_recipe(Build::Special(0));
    wrong_identity.model = game_hash("tempesta");
    assert_ne!(wrong_identity.model, draft.model);
    assert!(replacement::replace_with_manual(&mut save, Some(target.space), revision, selected, &wrong_identity, "NEW 008", true).is_err());
    assert_eq!(save.bytes(), before);
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn emergency_candidate_reports_exact_clean_install_appearance_coverage() {
    let apparent = glass_sources().collect::<Vec<_>>();
    for historic in legacy_specials() {
        let model_sources: Vec<_> = apparent.iter().filter(|row| row.0 == historic.model).collect();
        let name = model_sources.iter().any(|row| row.1 == historic.title);
        let exact = model_sources.iter().any(|row| row.2 == historic.recipe.parts);
        let missing_words = historic.recipe.parts.iter()
            .filter(|word| !model_sources.iter().any(|row| row.2.contains(word))).count();
        println!("Emergency appearance {}: named={name}, exact_words={exact}, absent_model_words={missing_words}", historic.title);
    }
}
