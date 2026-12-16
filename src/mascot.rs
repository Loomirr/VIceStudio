//! Resolve the wearable Jason Mascot independently of menu order or gallery IDs.
use super::{Outfit, Owner, Piece, Preset, costume_picker};

// Three Jason kits share the Mascot caption. Only one contains exactly the
// novelty mask, gloves, animal suit, shoes and belt attachment, in game order.
const KIT: [(u32, u32); 5] = [
    (0xb6f2da7a, 0x44e21c90),
    (0xecd49679, 0x44e21c90),
    (0x6df7e091, 0x44e21c90),
    (0x37d14207, 0x1e2f0834),
    (0x918a3c27, 0x44e21c90),
];

fn matches(owner: Owner, outfit: &Outfit) -> bool {
    owner == Owner::Jason
        && outfit.label == 0x3cb9fd4b
        && outfit.flag == 0
        && outfit.pieces.iter().map(|p| (p.garment, p.state)).eq(KIT)
}

pub(super) fn preset() -> Option<&'static Preset> {
    static MASCOT: std::sync::OnceLock<Option<Preset>> = std::sync::OnceLock::new();
    MASCOT
        .get_or_init(|| {
            let kit = KIT.map(|(garment, state)| Piece { garment, state });
            costume_picker::select(Owner::Jason, &kit, 0x3cb9fd4b, 0)
                .filter(|p| matches(p.owner, &p.outfit))
        })
        .as_ref()
}

pub(crate) fn gallery_id() -> Option<&'static str> {
    super::costume_gallery::mascot_gallery_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_requires_the_full_wearable_kit() {
        let original = &preset().expect("one wearable Mascot").outfit;
        assert!(!matches(Owner::Lucia, original));
        let mut changed = original.clone();
        changed.pieces[3].state = changed.pieces[0].state;
        assert!(!matches(Owner::Jason, &changed));
        let mut short = original.clone();
        short.pieces.pop();
        assert!(!matches(Owner::Jason, &short));
        let mut reordered = original.clone();
        reordered.pieces.swap(1, 2);
        assert!(!matches(Owner::Jason, &reordered));
        let mut panel = super::super::WardrobePanel::default();
        assert!(panel.focus_mascot());
    }
}
