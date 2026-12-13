use super::*;

const LIMO_TINT: u32 = 0x499284a2;

fn read(save: &Save) -> Overview {
    let (inventory, cars) = garage(save).unwrap();
    Overview::read(save, &inventory, &cars).unwrap()
}

fn outside_glass(words: &[u32]) -> Vec<u32> {
    let sites = group_sites(words).unwrap();
    words
        .iter()
        .enumerate()
        .filter_map(|(at, &word)| {
            (!sites.contains(&at) && film::direct(&[word]).is_none()).then_some(word)
        })
        .collect()
}

#[test]
fn compact_glass_mix_supports_standard_and_unique_same_model_donors() {
    let rsx = game_hash("italirsx");
    let words = stock::standard_parts(rsx).unwrap();
    let packed = plan_film(words, rsx, &[], LIMO_TINT).unwrap();
    let (base, donor) = expanded_mix_base(&packed, rsx, &[LIMO_TINT]).unwrap();
    assert!(donor.is_none());
    assert_eq!(outside_glass(&packed), outside_glass(words));
    let mut choices = [None; 3];
    choices[1] = Some(Shade::Color("Purple").word(1));
    let mixed = plan_mix(&packed, rsx, &[LIMO_TINT], choices).unwrap();
    assert_eq!(outside_glass(&mixed), outside_glass(&packed));
    let [front, _, third] = pane_words(&base).unwrap();
    assert_eq!(pane_words(&mixed).unwrap(), [front, choices[1], third]);
    assert!(plan_mix(&packed, rsx, &[LIMO_TINT, LIMO_TINT], choices).is_err());
    assert!(plan_mix(&packed, rsx, &[0], choices).is_err());
    assert!(plan_mix(&packed, rsx, &[LIMO_TINT], [None; 3]).is_err());
    let mut conflicting = packed.clone();
    conflicting.push(Shade::Black(5).word(0));
    assert!(plan_mix(&conflicting, rsx, &[], choices).is_err());

    let comet = 3247039025;
    let words = stock::standard_parts(comet).unwrap();
    assert!(manufacturer::factory_film(words, comet).is_err());
    let (base, donor) = expanded_mix_base(words, comet, &[]).unwrap();
    assert!(donor.unwrap().contains("Widebody, black"));
    let expected = [50, 50, 5]
        .into_iter()
        .enumerate()
        .map(|(ch, shade)| Some(Shade::Black(shade).word(ch)))
        .collect::<Vec<_>>();
    assert_eq!(pane_words(&base).unwrap().as_slice(), expected);
    let mixed = plan_mix(words, comet, &[], choices).unwrap();
    assert_eq!(outside_glass(&mixed), outside_glass(words));
    assert_eq!(
        pane_words(&mixed).unwrap(),
        [expected[0], choices[1], expected[2]]
    );
    assert!(plan_mix(words, 3087195462, &[], choices).is_err());
}
