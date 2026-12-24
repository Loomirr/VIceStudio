use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct ModelEvidence {
    model: u32,
}

#[derive(Deserialize)]
struct Product {
    item: u32,
    name: Option<String>,
    models: Vec<ModelEvidence>,
}

#[derive(Deserialize)]
struct Catalog {
    names: BTreeMap<u32, String>,
    products: BTreeMap<u32, Product>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/native-preview-graph.json"))
            .expect("native livery product graph")
    })
}

pub(super) fn item(word: u32) -> Option<u32> {
    catalog().products.get(&word).map(|product| product.item)
}

fn source_valid(product: &Product, donor: Option<u32>) -> bool {
    match donor {
        Some(model) => product.models.iter().any(|edge| edge.model == model),
        None => product.models.is_empty(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Proposal {
    target: (u64, u64, u32),
    slot: usize,
    word: u32,
    item: u32,
    donor: Option<u32>,
}

impl Proposal {
    fn new(
        revision: u64,
        guid: u64,
        model: u32,
        slot: usize,
        word: u32,
        donor: Option<u32>,
    ) -> Option<Self> {
        let product = catalog()
            .products
            .get(&word)
            .filter(|product| source_valid(product, donor))?;
        Some(Self {
            target: (revision, guid, model),
            slot,
            word,
            item: product.item,
            donor,
        })
    }

    pub(super) fn change(self) -> (usize, Option<u32>) {
        (self.slot, Some(self.word))
    }

    pub(super) fn matches_target(self, revision: u64, guid: u64, model: u32) -> bool {
        self.target == (revision, guid, model)
    }

    pub(super) fn review(self, ui: &mut egui::Ui) {
        ui.label(format!(
            "Receiving vehicle · {}",
            model_label(self.target.2)
        ));
        if let Some(name) = catalog()
            .products
            .get(&self.word)
            .and_then(|p| p.name.as_deref())
        {
            ui.strong(name);
        }
        ui.label(format!("Design {:08X} · item {:08X}", self.word, self.item));
        ui.label(format!(
            "Source · {}",
            self.donor
                .map(model_label)
                .unwrap_or_else(|| "Shop catalog".into())
        ));
        ui.colored_label(
            crate::studio_ui::AMBER,
            "This design may look different or stay hidden on this car.",
        );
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
        guid: u64,
        model: u32,
        inv: &Inventory,
        def: &body::Definition,
        current: &body::Installed,
    ) -> Result<Authorized, String> {
        let request = self.0;
        let valid = request.target == (save.revision(), guid, model)
            && def.wraps()
            && body::definitions(model)
                .get(request.slot)
                .is_some_and(|actual| std::ptr::eq(actual, def))
            && !def.options.contains(&request.word)
            && catalog()
                .products
                .get(&request.word)
                .is_some_and(|p| p.item == request.item && source_valid(p, request.donor));
        if !valid || current.locked {
            return Err(
                "The confirmed livery or receiving vehicle changed. Review the current choice."
                    .into(),
            );
        }
        validate_inventory_scope(save, inv, guid, current.link_guid())?;
        Ok(Authorized(request.word, request.item))
    }
}

pub(super) fn validate_inventory_scope(
    save: &Save,
    inv: &Inventory,
    guid: u64,
    child: Option<u64>,
) -> Result<(), String> {
    const ERR: &str = "The receiving vehicle or linked part has ambiguous inventory ownership.";
    let document = save.section_json(INV)?;
    let owners = document
        .pointer(INVENTORIES)
        .and_then(Value::as_array)
        .ok_or(ERR)?;
    let primary = owners.first().ok_or(ERR)?;
    if let Some(child) = child {
        let leaf = inv
            .rows
            .get(&child)
            .filter(|row| row.parent == guid && row.list == 0 && !inv.parent_ids.contains(&child))
            .ok_or(ERR)?;
        if array(&primary[LISTS[0]], QTY)?
            .get(leaf.pos)
            .and_then(Value::as_u64)
            != Some(1)
        {
            return Err(ERR.into());
        }
    }
    let ambiguous = |key| key == guid || child == Some(key);
    for sibling in owners.iter().skip(1) {
        for list in LISTS {
            if let Some(cols) = sibling.get(list)
                && array(cols, GUID)?
                    .iter()
                    .filter_map(super::guid)
                    .any(ambiguous)
            {
                return Err(ERR.into());
            }
        }
        if sibling.get(PARENTS).is_some()
            && array(sibling, PARENTS)?
                .iter()
                .filter_map(super::guid)
                .any(ambiguous)
        {
            return Err(ERR.into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) struct Authorized(u32, u32);

impl Authorized {
    pub(super) fn permits(self, word: u32) -> bool {
        self.0 == word && item(word) == Some(self.1)
    }
}

fn model_label(model: u32) -> String {
    catalog()
        .names
        .get(&model)
        .cloned()
        .unwrap_or_else(|| format!("Model {model:08X}"))
}

#[derive(Default)]
pub(super) struct Picker {
    target: Option<(u64, u64, u32, usize)>,
    query: String,
    selected: Option<u32>,
}

impl Picker {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        revision: u64,
        guid: u64,
        model: u32,
        slot: usize,
        definition: &body::Definition,
    ) -> Option<Proposal> {
        let target = (revision, guid, model, slot);
        if self.target != Some(target) {
            *self = Self {
                target: Some(target),
                ..Self::default()
            };
        }
        ui.collapsing("Shared catalog · experimental", |ui| {
            ui.weak("Pick a design from another car or the shop catalog.");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Find a design, donor or ID…"),
                )
                .changed()
            {
                self.selected = None;
            }
            let query = self.query.trim().to_lowercase();
            let rows: Vec<_> = catalog()
                .products
                .iter()
                .filter_map(|(&word, product)| {
                    if definition.options.contains(&word) {
                        return None;
                    }
                    let display_title = definition.option_label(Some(word));
                    let title = product.name.as_deref().map_or_else(
                        || display_title.clone(),
                        |name| format!("{name} · {word:08X}"),
                    );
                    (title.to_lowercase().contains(&query)
                        || display_title.to_lowercase().contains(&query)
                        || format!("{:08x}", product.item).contains(&query)
                        || definition
                            .aliases(word)
                            .iter()
                            .any(|alias| alias.to_lowercase().contains(&query))
                        || product
                            .models
                            .iter()
                            .any(|edge| model_label(edge.model).to_lowercase().contains(&query)))
                    .then_some((word, title))
                })
                .collect();
            let height = ui.text_style_height(&egui::TextStyle::Body);
            egui::ScrollArea::vertical()
                .id_salt("donor-products")
                .max_height(160.0)
                .show_rows(ui, height, rows.len(), |ui, range| {
                    for (word, title) in &rows[range] {
                        ui.selectable_value(&mut self.selected, Some(*word), title);
                    }
                });
            let word = self.selected?;
            let product = catalog().products.get(&word)?;
            if product.models.is_empty() && ui.button("Review design").clicked() {
                return Proposal::new(revision, guid, model, slot, word, None);
            }
            for edge in &product.models {
                if ui
                    .button(format!("Review donor · {}", model_label(edge.model)))
                    .clicked()
                {
                    return Proposal::new(revision, guid, model, slot, word, Some(edge.model));
                }
            }
            None
        })
        .body_returned
        .flatten()
    }
}

#[cfg(test)]
#[path = "garage_shared_livery_tests.rs"]
mod tests;

pub(super) fn factory_product(model: u32, word: u32, item: u32) -> bool {
    catalog().products.get(&word).is_some_and(|product| product.item == item
        && product.models.iter().any(|edge| edge.model == model))
}
