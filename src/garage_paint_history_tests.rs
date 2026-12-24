use super::*;

fn inspect(save: &Save) -> Overview {
    let (inv, cars) = garage(save).unwrap();
    Overview::read(save, &inv, &cars).unwrap()
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn paint_history_restart_and_stale_reference() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("reference.jsav");
    let data = crate::garage::restore_sample();
    std::fs::write(&path, &data).unwrap();
    let mut browser = Browser {
        external: Some(Source::open(&path).unwrap()),
        ..Default::default()
    };
    browser.scan_next(None);
    let from = browser
        .rows
        .iter()
        .find(|r| r.source.model == game_hash("dominator"))
        .unwrap()
        .source;
    let request = Request {
        from,
        scope: Scope::Both,
    };
    browser.verify(None, request).unwrap();
    let mut save = Save::load(&data).unwrap();
    let ov = inspect(&save);
    let start = ov.car(from.guid).unwrap();
    apply(&mut save, start, Choice::Pair(0x4bde6f53, 0x9429d3bd)).unwrap();
    let current = inspect(&save);
    let car = current.car(from.guid).unwrap();
    let old = purchases(car).unwrap();
    for scope in [Scope::Color, Scope::Finish, Scope::Both] {
        let req = Request { from, scope };
        let mut draft = save.clone();
        apply(&mut draft, car, Choice::History(req)).unwrap();
        let ov = inspect(&draft);
        let end = ov.car(from.guid).unwrap();
        for i in 0..2 {
            let expected = if scope.includes(i) { start } else { car };
            assert_eq!(purchases(end).unwrap()[i], purchases(expected).unwrap()[i]);
            assert!(same_roles(
                Sample::read(&end.words, i + 1).unwrap(),
                Sample::read(&expected.words, i + 1).unwrap(),
                i + 1
            ));
        }
    }
    let mut req = Request {
        from,
        scope: Scope::Finish,
    };
    req.from.paid[1] = Some(0x10222876);
    assert!(req.observed());
    assert!(browser.verify(None, req).is_err());
    assert!(plan(&car.words, from.model, old, req).is_ok());
    assert!(plan(&car.words, game_hash("italirsx"), old, req).is_err());
    req.from.paid[1] = Some(0x9429d3bd);
    assert!(plan(&car.words, from.model, old, req).is_err());
    req.from.paid[1] = Some(0xdeadbeef);
    assert!(plan(&car.words, from.model, old, req).is_err());
    req.from = from;
    req.from.paid[2] = Some(GRAY);
    assert!(plan(&car.words, from.model, old, req).is_err());
    req.scope = Scope::Both;
    assert!(plan(&car.words, from.model, old, req).is_err());
    std::fs::write(&path, save.bytes()).unwrap();
    assert!(browser.verify(None, request).is_err());
}
