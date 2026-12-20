#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FactoryEmergency {
    base: ModelBase,
    config: u32,
    sha256: String,
    ordinal_alias: Option<usize>,
    #[serde(default)]
    shared_children: bool,
}

impl FactoryEmergency {
    fn resolve(self, custom: &[super::Special]) -> Result<super::Special, &'static str> {
        use sha2::{Digest, Sha256};

        let base = self.base;
        let spec = game_hash(&format!("{}_police_spec", base.name));
        let (children, offsets, wear_at) = if self.shared_children {
            let mut same_model = custom.iter().filter(|row| row.model == base.model);
            let donor = same_model.next().ok_or("missing custom attachment order")?;
            if same_model.next().is_some()
                || donor.recipe.name != base.name
                || donor.recipe.children.is_empty()
                || donor.recipe.children.len() >= 32
                || !donor.recipe.equipped.is_empty()
            {
                return Err("ambiguous or invalid custom attachment order");
            }
            (
                donor.recipe.children.iter().map(|&(item, _)| item).collect(),
                (1..=donor.recipe.children.len()).collect(),
                None,
            )
        } else {
            (Vec::new(), (1..=5).collect(), Some(0))
        };
        // The render configuration has no display name. Keep the existing
        // editor alias for paint source lookups, using its native model name and index.
        let title = self.ordinal_alias.map(|index| {
            additions().names.get(&base.model)
                .map(|name| format!("Police {name} slicktop (config {index})"))
                .ok_or("missing native model title")
        }).transpose()?;
        let recipe = Recipe::try_from(Plan {
            base,
            kit_title: title.is_none(),
            title,
            item: None,
            listed: Some(base.model),
            preset: None,
            parts: None,
            factory: Some((spec, self.config)),
            prefer_base: false,
            wear_at,
            children,
            offsets,
            equipped: None,
            group: String::new(),
        })?;
        let mut digest = Sha256::new();
        for word in &recipe.parts {
            digest.update(word.to_le_bytes());
        }
        if format!("{:x}", digest.finalize()) != self.sha256 {
            return Err("factory emergency parts changed");
        }
        Ok(super::Special { model: base.model, title: recipe.title.clone(), recipe })
    }
}

pub(super) fn append_factory_emergency(custom: &mut Vec<super::Special>) {
    let sources: Vec<FactoryEmergency> =
        serde_json::from_str(include_str!("../assets/native-emergency-factory.json"))
            .expect("native emergency factory choices");
    let factories: Vec<_> = sources.into_iter()
        .map(|source| source.resolve(custom).expect("valid native emergency factory choice"))
        .collect();
    custom.extend(factories);
}
