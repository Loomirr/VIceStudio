//! Shared, record-only finishes. A model index alone never enables insertion.
//! The original word must identify the same surface in the actual save.
use super::*;
const INDEX: &str = include_str!("../assets/garage-surfaces.tsv");

fn label(token: &str) -> String {
    if let Some(n) = token.strip_prefix("paint") {
        return format!("Body paint {n}");
    }
    if let Some(k) = token.strip_prefix("metal_gold_") {
        return format!("{} Gold", k.to_uppercase());
    }
    match token {
        "metal_chrome_satin" => "Satin Chrome".into(),
        "metal_aluminium" => "Aluminum".into(),
        "metal_stainless" => "Stainless Steel".into(),
        "metal_steel" => "Plain Steel".into(),
        "carbon_matte" => "Matte Carbon".into(),
        "carbon_glossy" => "Gloss Carbon".into(),
        _ => token
            .trim_start_matches("metal_")
            .split('_')
            .map(|v| format!("{}{}", v[..1].to_uppercase(), &v[1..]))
            .collect::<Vec<_>>()
            .join(" "),
    }
}
pub(super) fn extend_catalogue(data: &mut Catalogue) {
    let parse = |s: &str| u32::from_str_radix(s, 16).expect("bundled surface index");
    for line in INDEX.lines() {
        let mut fields = line.split('\t');
        let suffix = fields.next().unwrap();
        assert_eq!(game_hash(suffix), parse(fields.next().unwrap()));
        let mut title = fields
            .next()
            .unwrap()
            .replace("Reservior", "Reservoir")
            .replace("Axel", "Axle");
        if title.ends_with(['1', '2', '3'])
            && !title.as_bytes()[title.len() - 2].is_ascii_whitespace()
        {
            title.insert(title.len() - 1, ' ');
        }
        let kind = data.slots.len();
        data.slots.push((suffix.into(), title));
        let mut ids = Vec::new();
        for token in fields.next().unwrap().split_ascii_whitespace() {
            let name = format!("cmn_{suffix}_{token}");
            let word = game_hash(&name);
            assert!(data.loose.insert(word, kind).is_none());
            assert!(!data.items.contains_key(&word));
            data.names.insert(word, label(token));
            data.technical_names.insert(word, name);
            ids.push(word);
        }
        data.finishes.insert(kind, ids);
        data.packed_surfaces.insert(kind);
        for model in fields.next().unwrap().split_ascii_whitespace().map(parse) {
            if let Some(defs) = data.models.get_mut(&model) {
                defs.push(Definition {
                    kind,
                    livery: None,
                    options: vec![],
                    stock: vec![],
                    nullable: false,
                });
            }
        }
    }
}
impl Definition {
    pub(in crate::garage) fn packed_surface(&self) -> bool {
        catalogue().packed_surfaces.contains(&self.kind)
    }
}
