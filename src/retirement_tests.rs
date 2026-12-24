use super::*;

#[cfg(feature = "private-comparison-tests")]
#[test]
fn legacy_expanded_rows_are_absent_from_live_pickers_and_native_references_remain() {
    assert_eq!(expanded().models.len() + expanded().specials.len(), 444);
    assert!(selectable_builds().iter().all(|entry| !matches!(entry, Build::ExpandedStock(_) | Build::ExpandedSpecial(_))));
    let (_, native) = draft_bridge::backing().unwrap();
    let matching = native_appearance::configurations().collect::<Vec<_>>();
    assert!(matching.len() > 3000);
    for (model, _, parts) in &matching {
        assert!(native.models.contains_key(model));
        assert!(!parts.is_empty());
        assert!(parts.iter().all(|part| !native.fixed_plates.contains(part)));
    }
    let tempesta = game_hash("tempesta");
    let valiant = native.configurations[&(tempesta, game_hash("tempesta_police_spec"), 0x1f500350)].ordered_words.as_slice();
    assert_eq!(glass_sources().filter(|(model, title, _)| *model == tempesta && *title == "Valiant Tempesta").count(), 1);
    assert!(matching.iter().any(|(model, title, parts)| *model == tempesta && *title == "Valiant Tempesta" && *parts == valiant));
    let standard = native_appearance::standard(tempesta).unwrap();
    assert!(native.configurations.iter().any(|(&(model, _, _), row)| model == tempesta && standard == row.ordered_words));
    assert!(native_appearance::special_reference(tempesta, valiant).is_some());
}

#[test]
fn native_livery_sources_require_one_exact_fitted_item_binding() {
    let tempesta = game_hash("tempesta");
    let (_, native) = draft_bridge::backing().unwrap();
    let verified = native_appearance::liveries().filter(|(model, _, _, item)| *model == tempesta && item.is_some())
        .collect::<Vec<_>>();
    assert!(!verified.is_empty());
    let mount = game_hash("slotid_vmod_tempesta_base_livery");
    for (_, _, _, choice) in verified {
        assert!(native_appearance::has_mount(tempesta, choice.unwrap(), mount));
    }
    // Old retained fitted items do not become native evidence merely by sharing Tempesta's mount.
    assert!(!native_appearance::has_mount(tempesta, 0x36167500, mount));
    assert!(native.models.contains_key(&tempesta));
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn measure_exact_legacy_appearance_reference_coverage() {
    let sources = glass_sources().collect::<Vec<_>>();
    let old = expanded();
    let mut ordered_parts = 0;
    let mut exact_names = 0;
    let mut exact_references = 0;
    let mut livery_child_matches = 0;
    let mut old_livery_children = 0;
    let mut same_base = 0;
    let livery = livery_sources().collect::<Vec<_>>();
    for (model, title, recipe) in old.models.iter().map(|(model, row)| (*model, row.title.as_str(), row))
        .chain(old.specials.iter().map(|row| (row.model, row.title.as_str(), &row.recipe)))
    {
        ordered_parts += usize::from(sources.iter().any(|&(m, _, words)| m == model && words == recipe.parts));
        exact_names += usize::from(sources.iter().any(|&(m, name, _)| m == model && name == title));
        exact_references += usize::from(sources.iter().any(|&(m, name, words)| m == model && name == title && words == recipe.parts));
        let expected_mount = game_hash(&format!("slotid_vmod_{}_base_livery", recipe.name));
        if let Some(&(item, _)) = recipe.children.iter().find(|&&(_, mount)| mount == expected_mount) {
            old_livery_children += 1;
            livery_child_matches += usize::from(livery.iter().any(|&(m, name, words, child)|
                m == model && name == title && words == recipe.parts && child == Some(item)));
        }
    }
    for (&model, recipe) in &old.models {
        same_base += usize::from(standard_parts(model).is_some_and(|words| words == recipe.parts));
    }
    assert!(exact_references <= exact_names && exact_references <= ordered_parts);
    println!("Appearance reference comparison: {ordered_parts}/444 ordered parts, {exact_names}/444 titles, \
        {exact_references}/444 exact model/title/parts; {livery_child_matches}/{old_livery_children} exact livery references; \
        {same_base}/{} exact standard base vectors", old.models.len());
}
