use super::*;
#[path = "garage_paint_links_tests.rs"]
mod link_tests;
use crate::session::{Draft, Source};


fn other_parts(words: &[u32], fields: &[usize]) -> Vec<u32> {
    let excluded = fields
        .iter()
        .flat_map(|&field| group(words, field).unwrap().sites)
        .collect::<BTreeSet<_>>();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, &word)| (!excluded.contains(&i)).then_some(word))
        .collect()
}

fn same_group(before: &[u32], after: &[u32], field: usize) {
    let sample = Sample::read(before, field).unwrap();
    let group = group(after, field).unwrap();
    let expected = sample.for_target(after, &group, field).unwrap();
    assert!(group.sites.into_iter().map(|i| after[i]).eq(expected));
}

#[test]
fn every_shop_paint_choice_has_a_complete_recipe() {
    let model = game_hash("italirsx");
    let layered = stock::standard_parts(model).unwrap().to_vec();
    let packed = replace(
        &layered,
        model,
        [
            None,
            Some(Pick::Paint(Sample::Direct(
                shop::find(shop::BODY, 0xa468cf1e).unwrap().model,
            ))),
            Some(Pick::Paint(Sample::Direct(
                shop::named("gloss").unwrap().model,
            ))),
        ],
        true,
    )
    .unwrap();
    let mut counts = [0; 3];
    let mut compact = [0; 2];
    for p in shop::products().iter().filter(|p| SLOTS.contains(&p.slot)) {
        let i = SLOTS.iter().position(|s| *s == p.slot).unwrap();
        counts[i] += 1;
        let (fields, choice) = match p.slot {
            shop::BODY => (&[1][..], Choice::Color(p.id)),
            shop::FINISH => (&[2][..], Choice::Finish(p.id)),
            _ => (&[1, 2][..], Choice::Basic(p.id)),
        };
        for before in [&layered, &packed] {
            let next = plan(before, model, [None; 3], choice)
                .unwrap_or_else(|e| panic!("{} {:08x} {e}", p.name, p.id));
            assert_eq!(next.purchases[i], Some(p.id));
            assert_eq!(
                other_parts(before, fields),
                other_parts(&next.words, fields)
            );
            assert!(
                matches!(plan(&next.words, model, next.purchases, choice), Err(e) if e == FITTED)
            );
            if i < 2 {
                let sample = shop_sample(p.id, i + 1).unwrap().0;
                if std::ptr::eq(before, &layered) {
                    compact[i] += usize::from(sample.is_direct());
                }
                let got = group(&next.words, i + 1).unwrap();
                let expected = sample.for_target(&next.words, &got, i + 1).unwrap();
                assert!(got.sites.into_iter().map(|n| next.words[n]).eq(expected));
            } else {
                let expected = basic_color(p.id).unwrap();
                assert!(
                    group(&next.words, 1)
                        .unwrap()
                        .sites
                        .into_iter()
                        .all(|i| paint::paint_key(next.words[i]) == Some(expected))
                );
                assert!(
                    group(&next.words, 2)
                        .unwrap()
                        .sites
                        .into_iter()
                        .all(|i| paint::paint_key(next.words[i]) == Some("bad_spray_gloss"))
                );
            }
        }
    }
    assert_eq!(counts, [314, 40, 5]);
    assert_eq!(compact, [0, 24]);
    assert_eq!(shop::indexed_colors().iter().flatten().count(), 64);
    assert!(
        shop::indexed_colors()
            .iter()
            .flatten()
            .all(|p| color_stem(p).is_some())
    );
}

#[test]
fn basic_override_reveals_purchased_or_factory_layers() {
    let model = game_hash("italirsx");
    let original = stock::standard_parts(model).unwrap();
    let red = shop::named("torero_red").unwrap().id;
    let gloss = shop::named("gloss").unwrap().id;
    let color = plan(original, model, [None; 3], Choice::Color(red)).unwrap();
    let finish = plan(&color.words, model, color.purchases, Choice::Finish(gloss)).unwrap();
    let gray = plan(&finish.words, model, finish.purchases, Choice::Basic(GRAY)).unwrap();
    assert_eq!(gray.purchases, [Some(red), Some(gloss), Some(GRAY)]);
    let restored = plan(&gray.words, model, gray.purchases, Choice::Reveal).unwrap();
    assert_eq!(restored.purchases, finish.purchases);
    same_group(&finish.words, &restored.words, 1);
    same_group(&finish.words, &restored.words, 2);
    let finish_only = plan(&gray.words, model, gray.purchases, Choice::Finish(gloss)).unwrap();
    assert_eq!(finish_only.purchases, finish.purchases);
    assert_eq!(finish_only.words, restored.words);
    let gray = plan(&color.words, model, color.purchases, Choice::Basic(GRAY)).unwrap();
    let restored = plan(&gray.words, model, gray.purchases, Choice::Reveal).unwrap();
    assert_eq!(restored.purchases, [Some(red), None, None]);
    same_group(original, &restored.words, 2);
    let factory = plan(&gray.words, model, gray.purchases, Choice::Factory).unwrap();
    assert_eq!(factory.purchases, [None; 3]);
    same_group(original, &factory.words, 1);
    same_group(original, &factory.words, 2);
    assert_eq!(
        other_parts(original, &[1, 2]),
        other_parts(&factory.words, &[1, 2])
    );
    assert!(plan(original, model, [None; 3], Choice::Color(0)).is_err());
    assert!(plan(&[], model, [None; 3], Choice::Basic(GRAY)).is_err());
}

#[test]
fn body_shop_commits_purchases_with_words_and_undo_restores_the_save() {
    let mut fixture = Save::load(include_bytes!("../fixtures/garage-story.jsav")).unwrap();
    let (_, cars) = garage(&fixture).unwrap();
    let (car, words) = cars
        .iter()
        .filter_map(|car| Some((car, stock::standard_parts(car.model)?)))
        .find(|(_, words)| (1..=2).all(|i| Sample::read(words, i).is_some()))
        .expect("fixture model with factory paint");
    let guid = car.guid;
    let plate = car.record.plate();
    let mut record = car.record.clone();
    record.set_words(words).unwrap();
    record.write(&mut fixture).unwrap();
    let source = Source::sample("body-shop", &fixture.bytes()).unwrap();
    let mut draft = Draft::load(&source, 0).unwrap();
    let baseline = draft.save.bytes();
    let red = shop::named("torero_red").unwrap().id;
    let chrome = shop::named("metal_chrome").unwrap().id;
    let steps = [
        (Choice::Color(red), [Some(red), None, None]),
        (Choice::Finish(chrome), [Some(red), Some(chrome), None]),
        (Choice::Basic(GRAY), [Some(red), Some(chrome), Some(GRAY)]),
        (Choice::Reveal, [Some(red), Some(chrome), None]),
        (Choice::Factory, [None; 3]),
    ];
    let mut undo = vec![];
    for (choice, expected) in steps {
        let unchanged = draft.save.bytes();
        let (inv, cars) = garage(&draft.save).unwrap();
        let overview = Overview::read(&draft.save, &inv, &cars).unwrap();
        let before = overview.car(guid).unwrap();
        apply(&mut draft.save, before, choice).unwrap();
        let bytes = draft.save.bytes();
        assert!(apply(&mut draft.save, before, choice).is_err());
        assert_eq!(draft.save.bytes(), bytes);
        let reopened = Save::load(&bytes).unwrap();
        let (inv, cars) = garage(&reopened).unwrap();
        let after = Overview::read(&reopened, &inv, &cars).unwrap();
        let updated = after.car(guid).unwrap();
        assert_eq!(purchases(updated).unwrap(), expected);
        assert_eq!(
            other_parts(&updated.words, &[1, 2]),
            other_parts(words, &[1, 2])
        );
        assert_eq!(updated.appearance_record(&cars).unwrap().plate(), plate);
        for other in overview.vehicles.iter().filter(|v| v.guid != guid) {
            assert!(same_vehicle(other, after.car(other.guid).unwrap()));
        }
        assert!(
            fixture
                .section_bodies()
                .filter(|(id, _)| *id != VEH && *id != INV)
                .all(|(id, bytes)| reopened.section_bytes(id) == Some(bytes))
        );
        draft.changed();
        undo.push(unchanged);
    }
    while let Some(expected) = undo.pop() {
        draft.undo().unwrap();
        assert!(draft.save.bytes() == expected);
    }
    assert!(draft.save.bytes() == baseline);
}
