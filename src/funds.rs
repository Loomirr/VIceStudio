//! Shared story accounts, cash containers, and balance mirrors. See CREDITS.md.
use crate::{
    armory,
    save::{Save, game_hash},
    studio_ui,
};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[path = "funds_pending.rs"]
mod pending;

const INV: u32 = 0xd3f59a5e;
const STAT: u32 = 0x0635cbd9;
const LEDGER: u32 = 0x6296c122;
const INVS: &str = "/$0x7a47cb05/$0xd3f59a5e/$0x789bdd41";
const STAT_ROOT: &str = "/$0x7a47cb05/$0x0635cbd9";
const STAT_GROUP: &str = "$0x97232209";
const VALUES: &str = "$0x450ce2f0";
const BOOK: &str = "/$0x24d043f2/$0x6296c122/$0x45a134ec";
const MAIN: &str = "$0xfc8f2620";
const ITEMS: &str = "$0xabb1e011";
const PARENTS: &str = "$0xd558e4da";
const QUANTITIES: &str = "$0xe3fead7a";
const ENTRY: &str = "$0x9d8e7980";
const ENTRY_OWNER: &str = "$0x6d0bd92f";
const ENTRY_AMOUNT: &str = "$0xa662d8be";
const ENTRY_BALANCE: &str = "$0x818f6f6d";
const LAYOUT: &str = "The slot’s money records have an unsupported layout.";

const CHECKING: [(u32, u32, u32); 4] = [
    (0x26457c8e, 0x006854cf, 15_000),
    (0x33894998, 0x81cc2559, 85_000),
    (0x00fc0216, 0x9e5f7b71, 400_000),
    (0xdb44180c, 0x33aff5cf, 1_500_000),
];
const SAVINGS: [(u32, u32, u32); 5] = [
    (0xcfefdcf1, 0x937a1270, 5_000),
    (0xb84a2da6, 0x788d0627, 95_000),
    (0xa61b8949, 0xa4373f43, 400_000),
    (0x6ab81283, 0x8d339a67, 500_000),
    (0x88e64edf, 0x3afc3978, 1_000_000),
];
const STASH_BOXES: [u32; 10] = [
    0x10cbefec, 0x1bc8da6f, 0x48e6d5c4, 0x6785fcb1, 0x809f0363, 0xab3d0d94, 0xf03af3b9, 0xf18f47a8,
    0xf8a15633, 0xfc1a7563,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Checking,
    Savings,
    Stash,
    Pending,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Checking, Self::Savings, Self::Stash, Self::Pending];

    fn name(self) -> &'static str {
        match self {
            Self::Checking => "BuckMe checking",
            Self::Savings => "Family Savings",
            Self::Stash => "Safehouse stash",
            Self::Pending => "Pending BuckMe deposits",
        }
    }

    fn apply_label(self) -> &'static str {
        match self {
            Self::Checking => "Apply checking",
            Self::Savings => "Apply savings",
            Self::Stash => "Apply stash",
            Self::Pending => "Apply pending deposits",
        }
    }

    fn root(self) -> (u32, u32) {
        match self {
            Self::Checking => (game_hash("bank_checking"), game_hash("slotid_banks")),
            Self::Savings => (game_hash("bank_savings"), game_hash("slotid_banks")),
            Self::Stash => (
                game_hash("property_storage"),
                game_hash("slotid_property_storage"),
            ),
            Self::Pending => (0x72151ac3, game_hash("slotid_banks")),
        }
    }
}

fn array(value: &Value) -> Option<&Vec<Value>> {
    value.as_array().or_else(|| value.get("$data")?.as_array())
}

fn word(value: &Value) -> Option<u32> {
    let n = value.as_i64()?;
    (i64::from(i32::MIN)..=i64::from(u32::MAX))
        .contains(&n)
        .then_some(n as u32)
}

struct CashBox {
    guid: u64,
    slot: u32,
    limit: u32,
    row: Option<(usize, u32)>,
}

struct Account {
    kind: Kind,
    inventory: usize,
    owner: usize,
    boxes: Vec<CashBox>,
    amount: u32,
    limit: u32,
    extra: u64,
    pending: u32,
}

fn read_account(node: &Value, kind: Kind, inventory: usize) -> Result<Option<Account>, String> {
    if kind == Kind::Pending {
        return Ok(None);
    }
    let owner = match word(&node["$0x3e226822"]) {
        Some(0xc0000002) => 0,
        Some(0xc0000003) => 1,
        _ => return Ok(None),
    };
    let rows = armory::inventory_rows(node, 0)?;
    let (account, slot) = kind.root();
    let mut roots = rows.iter().filter(|r| r.item == account && r.slot == slot);
    let Some(root) = roots.next() else {
        return Ok(None);
    };
    if roots.next().is_some()
        || root.quantity != 1
        || rows
            .iter()
            .map(|row| row.guid)
            .collect::<BTreeSet<_>>()
            .len()
            != rows.len()
    {
        return Err(LAYOUT.into());
    }
    let registry = array(&node[ITEMS]).ok_or(LAYOUT)?;
    let entries = registry
        .iter()
        .map(Value::as_u64)
        .collect::<Option<BTreeSet<_>>>()
        .ok_or(LAYOUT)?;
    let registered = |row: usize| entries.contains(&(((row as u64) << 4) | 1));
    if !registered(root.index) || entries.len() != registry.len() {
        return Err(LAYOUT.into());
    }
    let box_slot = game_hash("slotid_currency_cash_container");
    let cash = game_hash("currency_cash");
    let mut boxes = Vec::new();
    let mut extra = 0u64;
    let mut box_ids = BTreeSet::new();
    for child in rows
        .iter()
        .filter(|r| r.parent == root.guid && r.slot == box_slot)
    {
        if !registered(child.index) || child.quantity != 1 || !box_ids.insert(child.item) {
            return Err(LAYOUT.into());
        }
        let rule = match kind {
            Kind::Checking => box_rule(&CHECKING, child.item),
            Kind::Savings => box_rule(&SAVINGS, child.item),
            Kind::Stash => STASH_BOXES
                .contains(&child.item)
                .then(|| (0, game_hash("slotid_currency_cash_20000"), 20_000)),
            Kind::Pending => None,
        };
        let mut cash_rows = rows
            .iter()
            .filter(|r| r.parent == child.guid && r.item == cash);
        let Some((mut order, slot, limit)) = rule else {
            extra = cash_rows
                .try_fold(extra, |s, r| s.checked_add(r.quantity))
                .ok_or(LAYOUT)?;
            continue;
        };
        let row = cash_rows
            .next()
            .map(|r| {
                if r.slot != slot || !registered(r.index) || r.quantity > u64::from(limit) {
                    return Err(LAYOUT);
                }
                Ok((r.index, r.quantity as u32))
            })
            .transpose()?;
        for r in cash_rows {
            extra = extra.checked_add(r.quantity).ok_or(LAYOUT)?;
        }
        if kind == Kind::Stash {
            order = match (row.is_some(), child.item) {
                (true, _) => 0,
                (false, 0xf03af3b9) => 1,
                _ => 2,
            };
        }
        boxes.push((
            order,
            CashBox {
                guid: child.guid,
                slot,
                limit,
                row,
            },
        ));
    }
    if boxes.is_empty() {
        return Ok(None);
    }
    boxes.sort_by_key(|(order, _)| *order);
    let boxes: Vec<_> = boxes.into_iter().map(|(_, b)| b).collect();
    let pending = if kind == Kind::Checking {
        rows.iter()
            .filter(|root| root.item == 0x72151ac3 && root.slot == slot)
            .flat_map(|root| {
                rows.iter().filter(move |r| {
                    r.parent == root.guid
                        && r.item == cash
                        && r.slot == game_hash("slotid_currency")
                        && registered(r.index)
                })
            })
            .try_fold(0u32, |s, r| {
                u32::try_from(r.quantity)
                    .ok()
                    .and_then(|n| s.checked_add(n))
            })
            .ok_or(LAYOUT)?
    } else {
        0
    };
    Ok(Some(Account {
        kind,
        inventory,
        owner,
        amount: boxes.iter().filter_map(|b| b.row.map(|(_, n)| n)).sum(),
        limit: boxes.iter().map(|b| b.limit).sum(),
        boxes,
        extra,
        pending,
    }))
}

fn box_rule(rules: &[(u32, u32, u32)], item: u32) -> Option<(usize, u32, u32)> {
    rules
        .iter()
        .enumerate()
        .find(|(_, row)| row.0 == item)
        .map(|(order, &(_, slot, limit))| (order, slot, limit))
}

fn account(inv: &Value, kind: Kind) -> Result<Option<Account>, String> {
    let nodes = inv.pointer(INVS).and_then(Value::as_array).ok_or(LAYOUT)?;
    let mut found = None;
    for (i, node) in nodes.iter().enumerate() {
        if let Some(next) = read_account(node, kind, i)? {
            if found.is_some() {
                return Err(format!("Several {} accounts match this slot.", kind.name()));
            }
            found = Some(next);
        }
    }
    Ok(found)
}

type Patches = Vec<(String, Value)>;

fn inventory_patches(mut inv: Value, account: &Account, amount: u32) -> Result<Patches, String> {
    let owner_path = format!("{INVS}/{}", account.inventory);
    let original = inv.pointer(&owner_path).ok_or(LAYOUT)?.clone();
    let mut left = amount;
    for b in &account.boxes {
        let value = left.min(b.limit);
        left -= value;
        if let Some((row, _)) = b.row {
            let qty = &mut inv.pointer_mut(&owner_path).ok_or(LAYOUT)?[MAIN][QUANTITIES];
            let entries = if qty.is_array() {
                qty
            } else {
                &mut qty["$data"]
            };
            *entries
                .as_array_mut()
                .and_then(|a| a.get_mut(row))
                .ok_or(LAYOUT)? = json!(value);
        } else if value > 0 {
            let guid = armory::next_inventory_guid(&inv, account.owner)?;
            let node = inv.pointer_mut(&owner_path).ok_or(LAYOUT)?;
            armory::add_inventory_child(
                node,
                guid,
                b.guid,
                game_hash("currency_cash"),
                b.slot,
                value,
                false,
            )?;
        }
    }
    let updated = inv.pointer(&owner_path).ok_or(LAYOUT)?;
    let mut edits = Vec::new();
    for (key, value) in updated[MAIN].as_object().ok_or(LAYOUT)? {
        if *value != original[MAIN][key] {
            edits.push((format!("{owner_path}/{MAIN}/{key}"), value.clone()));
        }
    }
    for key in [ITEMS, PARENTS] {
        if updated[key] != original[key] {
            edits.push((format!("{owner_path}/{key}"), updated[key].clone()));
        }
    }
    Ok(edits)
}

fn stats_patches(
    save: &Save,
    a: &Account,
    target: u32,
    basis: Option<i64>,
) -> Result<Patches, String> {
    let stats = save.section_json(STAT)?;
    let root = stats.pointer(STAT_ROOT).ok_or(LAYOUT)?;
    let group = &root[STAT_GROUP];
    let values = array(&group[VALUES]).ok_or(LAYOUT)?;
    let ids = array(&group["$0x92f37a48"]).ok_or(LAYOUT)?;
    let owners = array(&group["$0x46be9d78"]).ok_or(LAYOUT)?;
    if values.len() != ids.len() || owners.len() != ids.len() {
        return Err(LAYOUT.into());
    }
    let names = array(&root["$0x50983a95"])
        .map(Vec::as_slice)
        .unwrap_or_default();
    let base = |name: &str, fallback: usize| {
        names
            .iter()
            .position(|v| word(v) == Some(game_hash(name)))
            .or_else(|| (fallback >= names.len()).then_some(fallback))
            .map(|n| n as u64)
    };
    let key = match a.kind {
        Kind::Checking | Kind::Pending => base("moneyownednowbank", 262),
        Kind::Savings => base("moneyownednowsavings", 275),
        Kind::Stash => base("moneyownednowstash", 266),
    };
    let combined = base("moneyownednow", 274);
    let delta = i64::from(target) - i64::from(a.amount);
    let old = i64::from(a.amount);
    let share = if group[VALUES].is_array() {
        ""
    } else {
        "/$data"
    };
    let path = |i| format!("{STAT_ROOT}/{STAT_GROUP}/{VALUES}{share}/{i}");
    let mut edits = Vec::new();
    let mut mirrored = BTreeMap::new();
    for (i, id) in ids.iter().enumerate() {
        let owner = owners[i].as_u64().ok_or(LAYOUT)?;
        if key.is_none() || id.as_u64() != key || !matches!(owner, 1 | 2) {
            continue;
        }
        let value = values[i].as_i64().ok_or(LAYOUT)?;
        let same = basis.map_or(
            value == old || (a.kind == Kind::Checking && value == old + i64::from(a.pending)),
            |expected| value == expected,
        );
        if same {
            if mirrored.insert(owner, value).is_some() {
                return Err(LAYOUT.into());
            }
            edits.push((path(i), json!(value.checked_add(delta).ok_or(LAYOUT)?)));
        }
    }
    if a.kind != Kind::Savings && combined.is_some() {
        for (i, _) in ids
            .iter()
            .enumerate()
            .filter(|(_, id)| id.as_u64() == combined)
        {
            let owner = owners[i].as_u64().ok_or(LAYOUT)?;
            if let Some(&basis) = mirrored.get(&owner) {
                let value = values[i].as_i64().ok_or(LAYOUT)?;
                if value >= basis {
                    edits.push((path(i), json!(value.checked_add(delta).ok_or(LAYOUT)?)));
                }
            }
        }
    }
    Ok(edits)
}

fn ledger_patches(save: &Save, account: &Account, target: u32) -> Result<Patches, String> {
    let section = save.section_json(LEDGER)?;
    let list = match account.kind {
        Kind::Checking => "$0x1e1e8a08",
        Kind::Savings => "$0xf4a14422",
        Kind::Stash | Kind::Pending => return Ok(Vec::new()),
    };
    let key = format!("{BOOK}/{list}");
    let Some(rows) = section.pointer(&key) else {
        return Ok(Vec::new());
    };
    let rows = rows.as_array().ok_or(LAYOUT)?;
    let latest = if account.kind == Kind::Checking {
        rows.iter()
            .enumerate()
            .filter(|(_, row)| matches!(word(&row[ENTRY_OWNER]), Some(0xc0000002 | 0xc0000003)))
            .max_by_key(|(_, row)| row[ENTRY].as_i64())
    } else {
        rows.iter().enumerate().next_back()
    };
    let Some((i, last)) = latest else {
        return Ok(Vec::new());
    };
    let entry = last[ENTRY].as_i64().ok_or(LAYOUT)?;
    if rows
        .iter()
        .filter(|r| r[ENTRY].as_i64() == Some(entry))
        .count()
        != 1
    {
        return Err("The newest transaction has an ambiguous entry ID.".into());
    }
    let old = last[ENTRY_BALANCE].as_i64().ok_or(LAYOUT)?;
    let delta = last[ENTRY_AMOUNT].as_i64().ok_or(LAYOUT)?;
    let native = i64::from(account.amount);
    let pending_in_balance = account.pending != 0 && old == native + i64::from(account.pending);
    let balance = if account.extra != 0 || pending_in_balance {
        // Retain any part of the running balance tied to cash outside these boxes.
        old.checked_sub(native)
            .and_then(|n| n.checked_add(i64::from(target)))
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or(LAYOUT)?
    } else {
        target
    };
    let amount = delta
        .checked_sub(old)
        .and_then(|n| n.checked_add(i64::from(balance)))
        .and_then(|n| i32::try_from(n).ok())
        .ok_or(LAYOUT)?;
    Ok(vec![
        (format!("{key}/{i}/{ENTRY_BALANCE}"), json!(balance)),
        (format!("{key}/{i}/{ENTRY_AMOUNT}"), json!(amount)),
    ])
}

fn apply(save: &mut Save, kind: Kind, old: u32, target: u32) -> Result<bool, String> {
    let inv = save.section_json(INV)?;
    if kind == Kind::Pending {
        return pending::apply(save, inv, old, target);
    }
    let before = account(&inv, kind)?.ok_or(LAYOUT)?;
    if before.amount != old {
        return Err("This balance changed. Review the current amount.".into());
    }
    if target > before.limit {
        return Err(format!(
            "Enter an amount from $0 to {}.",
            studio_ui::dollars(before.limit.into())
        ));
    }
    if target == old {
        return Ok(false);
    }
    let inventory = inventory_patches(inv, &before, target)?;
    let stats = stats_patches(save, &before, target, None)?;
    let ledger = ledger_patches(save, &before, target)?;
    let mut staged = save.clone();
    staged.patch_sections(BTreeMap::from([
        (INV, inventory),
        (STAT, stats),
        (LEDGER, ledger),
    ]))?;
    let after = account(&staged.section_json(INV)?, kind)?.ok_or(LAYOUT)?;
    if after.amount != target
        || after.extra != before.extra
        || after.pending != before.pending
        || after.limit != before.limit
    {
        return Err("The edited balance failed read-back verification.".into());
    }
    *save = staged;
    Ok(true)
}

struct Form {
    balance: Account,
    input: String,
}

#[derive(Default)]
pub(crate) struct Panel {
    revision: u64,
    forms: Vec<Form>,
    problems: Vec<String>,
}

impl Panel {
    pub(crate) fn has_pending(&self) -> bool {
        self.forms
            .iter()
            .any(|form| form.input.trim().parse::<u32>() != Ok(form.balance.amount))
    }

    fn refresh(&mut self, save: &Save) {
        if self.revision != save.revision() {
            self.revision = save.revision();
            let mut prior = std::mem::take(&mut self.forms);
            self.problems.clear();
            if let Ok(data) = save.section_json(INV) {
                for kind in Kind::ALL {
                    let account = if kind == Kind::Pending {
                        pending::read(save, &data).map(|read| read.map(|snapshot| snapshot.balance))
                    } else {
                        account(&data, kind)
                    };
                    match account {
                        Ok(Some(balance)) => {
                            let input = prior
                                .iter_mut()
                                .find(|f| {
                                    f.balance.kind == kind && f.balance.amount == balance.amount
                                })
                                .map(|f| std::mem::take(&mut f.input))
                                .unwrap_or_else(|| balance.amount.to_string());
                            self.forms.push(Form { balance, input });
                        }
                        Ok(None) => (),
                        Err(error) => self.problems.push(format!("{} · {error}", kind.name())),
                    }
                }
            }
        }
    }

    /// Whether this save has any shared money to show.
    pub(crate) fn any(&mut self, save: &Save) -> bool {
        self.refresh(save);
        !self.forms.is_empty() || !self.problems.is_empty()
    }

    pub(crate) fn summary(&mut self,ui:&mut egui::Ui,save:&Save,height:f32) {
        self.refresh(save);
        studio_ui::surface(20).show(ui,|ui|{
            ui.set_min_size(egui::vec2(ui.available_width(),height-42.));
            ui.heading("Shared funds");
            if self.forms.is_empty(){ui.weak("No supported shared balances in this slot.");}
            for form in &self.forms {
                let a=&form.balance;
                if matches!(a.kind,Kind::Checking|Kind::Savings){
                    ui.add_space((height*0.065-13.).max(0.));
                    ui.label(egui::RichText::new(a.kind.name()).color(studio_ui::MUTED));
                    ui.label(egui::RichText::new(studio_ui::dollars(a.amount.into())).font(studio_ui::display((ui.available_width()*0.11).clamp(22.,34.))));
                    let (bar,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),6.),egui::Sense::hover());
                    ui.painter().rect_filled(bar,3,studio_ui::EDGE);
                    let mut used=bar;
                    used.set_width(bar.width()*(a.amount as f32/a.limit.max(1) as f32).min(1.));
                    if used.width()>0. {ui.painter().add(studio_ui::gradient_box(used,3.));}
                    ui.weak(format!("{} limit",studio_ui::dollars(a.limit.into())));
                }else{
                    ui.separator();
                    ui.horizontal_wrapped(|ui|{
                        ui.label(if a.kind==Kind::Pending{"Pending deposit"}else{"Safehouse stash"});
                        ui.colored_label(studio_ui::ICE,studio_ui::dollars(a.amount.into()));
                    });
                }
            }
        });
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        save: &mut Save,
    ) -> Option<Result<bool, String>> {
        self.refresh(save);
        if self.forms.is_empty() && self.problems.is_empty() {
            return None;
        }
        let mut result = None;
        let pending_form = self.forms.iter().any(|f| f.balance.kind == Kind::Pending);
        studio_ui::group(ui, "Shared money", |ui| {
            let mut show_form = |ui: &mut egui::Ui, form: &mut Form| {
                let a = &form.balance;
                ui.horizontal_wrapped(|ui| {
                    ui.strong(a.kind.name());
                    ui.colored_label(studio_ui::ICE, studio_ui::dollars(a.amount.into()));
                    ui.weak(format!("of {}", studio_ui::dollars(a.limit.into())));
                });
                let fill = a.amount as f32 / a.limit.max(1) as f32;
                let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.), egui::Sense::hover());
                ui.painter().rect_filled(bar, 2, studio_ui::EDGE);
                let mut used = bar;
                used.set_width(bar.width() * fill.min(1.));
                if used.width()>0. {ui.painter().add(studio_ui::gradient_box(used,2.));}
                if a.pending != 0 && !pending_form {
                    ui.weak(format!(
                        "Pending payments {}",
                        studio_ui::dollars(a.pending.into())
                    ));
                }
                if a.kind == Kind::Pending {
                    ui.weak("The game clears deposits when checking has room. Console behavior is unverified for these edits.");
                }
                if a.extra != 0 {
                    ui.weak(format!("Extra cash outside this balance · ${}", a.extra));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.input)
                            .desired_width(110.)
                            .char_limit(12),
                    );
                    let dirty = form.input.trim().parse::<u32>() != Ok(a.amount);
                    if ui
                        .add_enabled(dirty, egui::Button::new(a.kind.apply_label()))
                        .clicked()
                    {
                        result = Some(
                            form.input
                                .trim()
                                .parse::<u32>()
                                .map_err(|_| "Enter a whole-dollar amount.".to_owned())
                                .and_then(|target| apply(save, a.kind, a.amount, target)),
                        );
                    }
                    if ui
                        .add_enabled(dirty, egui::Button::new("Reset field"))
                        .clicked()
                    {
                        form.input = a.amount.to_string();
                    }
                });
            };
            if ui.available_width() >= 880. {
                for row in self.forms.chunks_mut(2) {
                    ui.columns(2, |cols| {
                        for (col, form) in cols.iter_mut().zip(row) {
                            show_form(col, form);
                        }
                    });
                }
            } else {
                for form in &mut self.forms {
                    show_form(ui, form);
                }
            }
            for problem in &self.problems {
                ui.weak(problem);
            }
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn ambiguous_shared_checking_leaves_the_slot_intact() {
        let mut save = Save::load(include_bytes!("../fixtures/studio-wallet.jsav")).unwrap();
        let data = save.section_json(INV).unwrap();
        let mut inventories = data.pointer(INVS).unwrap().clone();
        // Construct two distinct, independently valid checking accounts.
        let (root, slot) = Kind::Checking.root();
        for (i, node) in inventories.as_array_mut().unwrap().iter_mut().enumerate() {
            let main = &mut node[MAIN];
            main["$0xbe8e255c"]["$data"] = json!([root, CHECKING[0].0]);
            main["$0x12ae4287"]["$data"] = json!([slot, game_hash("slotid_currency_cash_container")]);
            main[QUANTITIES] = json!([1, 1]);
            assert!(read_account(node, Kind::Checking, i).unwrap().is_some());
        }
        save.patch_section(INV, &[(INVS, inventories)]).unwrap();
        let original = save.bytes();
        assert!(account(&save.section_json(INV).unwrap(), Kind::Checking).is_err());
        assert!(apply(&mut save, Kind::Checking, 15_000, 100).is_err());
        assert_eq!(save.bytes(), original);
    }

    pub(super) fn current_stats(save: &Save, name: &str) -> BTreeMap<u64, u64> {
        let data = save.section_json(STAT).unwrap();
        let root = data.pointer(STAT_ROOT).unwrap();
        let expected = array(&root["$0x50983a95"])
            .unwrap()
            .iter()
            .position(|v| word(v) == Some(game_hash(name)))
            .unwrap();
        let group = &root[STAT_GROUP];
        let ids = array(&group["$0x92f37a48"]).unwrap();
        let owners = array(&group["$0x46be9d78"]).unwrap();
        let values = array(&group[VALUES]).unwrap();
        ids.iter()
            .zip(owners)
            .zip(values)
            .filter(|((id, _), _)| id.as_u64() == Some(expected as u64))
            .map(|((_, owner), value)| (owner.as_u64().unwrap(), value.as_u64().unwrap()))
            .collect()
    }

}
