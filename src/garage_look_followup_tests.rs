use super::*;
use crate::session::Source;

fn check_siblings(before: &Source, after: &Source, slot: usize) {
    assert_eq!(before.package.slots.len(), after.package.slots.len());
    for (i, s) in before.package.slots.iter().enumerate() {
        assert_eq!(s.name,after.package.slots[i].name);
        if i != slot {
            assert!(before.package.read_slot(i).unwrap() == after.package.read_slot(i).unwrap());
        }
    }
}

fn single(i: usize, id: u32) -> Look {
    let mut selected = Look::default();
    selected.0[i] = id;
    selected
}

fn start(save: &mut Save, car: &Vehicle, look: Look) {
    if preview(car, look).is_ok() {
        commit(save, car, look).unwrap();
    } else {
        Reconstruction::propose(car, look).unwrap().apply(save, car, look).unwrap();
    }
}

fn options(i: usize) -> Vec<u32> {
    let mut picks = PRESETS.map(|(_, p)| p.0[i]).to_vec();
    if let Some(p) = shop::products().iter().find(|p| p.slot == KEYS[i] &&
        shop_sample(p.id, i+1).unwrap().0.is_direct()) {
        picks.push(p.id);
    }
    if i == 0 { picks.push(shop::indexed_colors()[2][1].id); }
    picks
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn sequential_paint_factory() {
    let mut counts = [0; 5];
    for (title, save, guid) in stock::glass_examples(|model, parts| {
        if matches!(model, x if x==game_hash("transgressor") || x==game_hash("apc")) {return false;}
        let live = parts.iter().copied().filter(|&id| !is_fixed_plate_id(id)).collect::<Vec<_>>();
        paint::fill::look_bases(model, &live, true, true).next().is_some()
    }) {
        let original = snapshot(&save).unwrap();
        let car = original.car(guid).unwrap();
        counts[0] += 1;
        for second in 0..2 {
            if group(&car.words, second+1).is_ok() {continue;}
            let first = 1-second;
            counts[1] += 1;
            for id in options(first) {
                let mut staged = save.clone();
                start(&mut staged, car, single(first, id));
                let mut reopened = Save::load(&staged.bytes()).unwrap();
                let mut mid = snapshot(&reopened).unwrap();
                let prior = mid.car(guid).unwrap();
                let retained = Sample::read(&prior.words,first+1).unwrap();
                assert_eq!(prior.appearance[KEYS[first]], [id]);
                let linked = prior.items.iter().find(|(_,r)|r.item==id).unwrap();
                let look = single(second, PRESETS[0].1.0[second]);
                let repair = Reconstruction::propose(prior,look).unwrap_or_else(|e|panic!("{title} {id:08x} {e}"));
                assert_eq!(repair.linked_paint(prior).unwrap().1.id, id);
                assert_eq!(repair.field, second+1);
                repair.apply(&mut reopened, prior, look).unwrap_or_else(|e|panic!("{title} {id:08x} {e}"));
                let final_state = snapshot(&Save::load(&reopened.bytes()).unwrap()).unwrap();
                let got = final_state.car(guid).unwrap();
                assert_eq!(Sample::read(&got.words,first+1),Some(retained));
                assert_eq!(got.appearance[KEYS[first]], [id]);
                assert_eq!(got.appearance[KEYS[second]], [look.0[second]]);
                assert!(got.items.get(linked.0)==Some(linked.1));
                assert_eq!(got.words,repair.change.words);
                counts[2] += 1;
                counts[3] += usize::from(retained.is_direct());
                let prior = mid.vehicles.iter_mut().find(|v| v.guid == guid).unwrap();
                prior.words.push(0x1234abcd);
                assert!(Reconstruction::propose(prior, look).is_err());
                prior.words.pop();
                let at = group(&prior.words,first+1).unwrap().sites[0];
                let saved = prior.words[at];
                prior.words[at] = 0x2badbeef;
                assert!(Reconstruction::propose(prior, look).is_err());
                prior.words[at] = saved;
                let other = options(first).into_iter().find(|&alt| alt != id &&
                    shop_sample(alt,first+1).unwrap().0 != shop_sample(id,first+1).unwrap().0).unwrap();
                prior.appearance.insert(KEYS[first],vec![other]);
                assert!(Reconstruction::propose(prior,look).is_err());
                prior.items.values_mut().find(|r|r.item == id).unwrap().item = other;
                assert!(Reconstruction::propose(prior,look).is_err());
                counts[4] += 1;
            }
        }
    }
    println!("Sequential paint layouts/orders/writes/compact/negative sets {counts:?}");
    assert_eq!(counts[0..2],[25,28]);
    assert!(counts[2]>=112 && counts[3]>0);
}
