//! Bridge existing catalog cards to independently authored wardrobe designs.
//!
//! Catalog data is used only to identify a visible article by its exact owner,
//! ordered garment IDs, and displayed caption. Eligibility and default states
//! come from `costume_picker`; no legacy preset table or gallery ID is used.
use super::{Owner, Preset};

fn owner(item: &crate::catalog::Item) -> Option<Owner> {
    match item.owners.as_slice() {
        [name] if name.eq_ignore_ascii_case("jason") => Some(Owner::Jason),
        [name] if name.eq_ignore_ascii_case("lucia") => Some(Owner::Lucia),
        _ => None,
    }
}

fn garment_ids(item: &crate::catalog::Item) -> Option<Vec<u32>> {
    if item.parts.is_empty() {
        return None;
    }
    item.parts
        .iter()
        .map(|id| {
            let id = id.strip_prefix("0x").unwrap_or(id);
            (id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| u32::from_str_radix(id, 16).ok())
                .flatten()
        })
        .collect()
}

fn caption(item: &crate::catalog::Item) -> &str {
    item.title
        .split_once(" · ")
        .map_or(item.title.as_str(), |(title, _)| title)
}

// A display title can refer to multiple game keys. Keep every eligible
// key on the same native profile and let the wearer choose before staging.
pub(super) fn options(id: &str) -> Option<Vec<Preset>> {
    let item = crate::catalog::with_id(id)
        .iter()
        .find(|item| item.group == "Outfits")?;
    let who = owner(item)?;
    let garments = garment_ids(item)?;
    let matches = super::costume_picker::matches_gallery(who, &garments, caption(item));
    let first = matches.first()?.0.id;
    if matches.iter().any(|(p, _)| p.id != first) {
        return None;
    }
    Some(matches.into_iter().map(|(preset, _)| preset).collect())
}

// Representative for the thumbnail and tests. Navigation uses options().
pub(super) fn resolve(id: &str) -> Option<Preset> {
    options(id)?.into_iter().next()
}

/// Return the catalog row for the full Jason Mascot kit. Partial kits share its name.
/// This avoids pinning the article's mutable catalog ID in code.
pub(super) fn mascot_gallery_id() -> Option<&'static str> {
    static MASCOT: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *MASCOT.get_or_init(find_mascot)
}

fn find_mascot() -> Option<&'static str> {
    let mut found = crate::catalog::items().iter().filter(|item| {
        item.group == "Outfits"
            && owner(item) == Some(Owner::Jason)
            && caption(item).eq_ignore_ascii_case("Mascot")
            && resolve(&item.id).is_some_and(|preset| {
                super::mascot::preset().is_some_and(|full| full.outfit == preset.outfit)
            })
    });
    let id = found.next()?.id.as_str();
    found.next().is_none().then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_links_only_uniquely_matched_native_costumes() {
        let outfits: Vec<_> = crate::catalog::items()
            .iter()
            .filter(|item| item.group == "Outfits")
            .collect();
        let linked = outfits
            .iter()
            .filter(|item| resolve(&item.id).is_some())
            .count();
        assert_eq!((outfits.len(), linked), (2650, 2623));
    }

    #[test]
    fn mascot_shortcut_is_resolved_from_native_article_match() {
        let id = mascot_gallery_id().expect("unique Jason Mascot article");
        let preset = resolve(id).unwrap();
        assert_eq!(preset.owner, Owner::Jason);
        assert!(preset.name.eq_ignore_ascii_case("Mascot"));
    }
}
