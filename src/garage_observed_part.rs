use super::*;
use serde::Deserialize;

/// Structural channels backed by an independently corroborated model and product.
const CHANNELS: &[&str] = &[
    "aerial_mounts",
    "bullbars",
    "bumper_f",
    "bumper_r",
    "exhaust",
    "intakes",
    "plate_position",
    "skidplate",
    "skirt_splitter",
    "splitter",
    "towing",
    "truckbed_accessories",
];

#[derive(Deserialize)]
pub(super) struct Product(pub String, pub u32, pub u32);

fn products() -> &'static HashMap<u32, Product> {
    static PRODUCTS: OnceLock<HashMap<u32, Product>> = OnceLock::new();
    PRODUCTS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/observed-structural-parts.json"))
            .expect("corroborated native structural products")
    })
}

pub(super) fn product(word: u32) -> Option<&'static Product> {
    products()
        .get(&word)
        .filter(|row| CHANNELS.contains(&row.0.as_str()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Proposal {
    target: (u64, u64, u32),
    index: usize,
    original: (u32, Option<u64>),
    next: Option<u32>,
}

impl Proposal {
    pub(super) fn new(
        revision: u64,
        guid: u64,
        model: u32,
        index: usize,
        current: &body::Installed,
        next: Option<u32>,
    ) -> Option<Self> {
        let original = current.observed_part()?;
        (!current.locked).then_some(Self {
            target: (revision, guid, model),
            index,
            original,
            next,
        })
    }

    pub(super) fn matches_target(self, revision: u64, guid: u64, model: u32) -> bool {
        self.target == (revision, guid, model)
    }

    pub(super) fn change(self) -> (usize, Option<u32>) {
        (self.index, self.next)
    }

    pub(super) fn review(self, ui: &mut egui::Ui) {
        let (word, leaf) = self.original;
        if let Some(source) = product(word) {
            ui.label(format!(
                "Saved part {word:08X} · shop item {:08X}",
                source.1
            ));
            if source.2 != self.target.2 {
                ui.colored_label(
                    crate::studio_ui::AMBER,
                    "The native catalog identifies this part for a different model.",
                );
            }
        }
        ui.label(if leaf.is_some() {
            "The draft currently contains a matching inventory item."
        } else {
            "The draft contains this part in the vehicle record only."
        });
    }

    pub(super) fn confirm(self, accepted: bool) -> Option<Confirmed> {
        accepted.then_some(Confirmed(self))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Confirmed(Proposal);

impl Confirmed {
    pub(super) fn change(self) -> (usize, Option<u32>) {
        self.0.change()
    }

    pub(super) fn validate(
        self,
        save: &Save,
        inv: &Inventory,
        guid: u64,
        record: &Record,
        def: &body::Definition,
        current: &body::Installed,
        choice: Option<u32>,
    ) -> Result<(), String> {
        let proposal = self.0;
        let model = crate::garage::word(&record.raw, 20).ok_or(LAYOUT)?;
        if !proposal.matches_target(save.revision(), guid, model)
            || current.locked
            || current.observed_part() != Some(proposal.original)
            || choice != proposal.next
            || !body::definitions(model)
                .get(proposal.index)
                .is_some_and(|actual| std::ptr::eq(actual, def))
        {
            return Err(
                "The saved part or receiving vehicle changed. Review the current part again."
                    .into(),
            );
        }
        shared_livery::validate_inventory_scope(save, inv, guid, current.link_guid())
    }
}
