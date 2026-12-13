//! Pending story-mode deposits pair one inventory quantity with a bank ledger queue.
use super::*;
use sha2::{Digest, Sha256};

const QUEUE: &str = "$0x92a8e532";
const CHECK_HISTORY: &str = "$0x1e1e8a08";
const SAVINGS_HISTORY: &str = "$0xf4a14422";
const UUID: &str = "$0x1d8ea5ae";
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";
const MAX_ENTRIES: usize = 100;
const QUEUE_MISMATCH: &str = "The cash balance and the active deposit queue disagree.";

pub(super) struct Snapshot {
    pub(super) balance: Account,
    checking: u32,
    queue: Queue,
}

struct Queue {
    rows: Vec<Value>,
    owner: u32,
    next_id: u32,
    chunk: u32,
}

impl Queue {
    fn read(book: &Value, chunk: u32, inventory_owner: usize) -> Result<Option<Self>, String> {
        let Some(rows) = book.get(QUEUE) else {
            return Ok(None);
        };
        let rows = rows.as_array().ok_or(LAYOUT)?;
        if rows.len() > MAX_ENTRIES || chunk == 0 {
            return Err(LAYOUT.into());
        }
        let mut ids = BTreeSet::new();
        let mut uuids = BTreeSet::new();
        for row in rows {
            let id = entry_id(row)?;
            let uid = row[UUID]["$data"].as_str().ok_or(LAYOUT)?;
            active_amount(row)?;
            if !placeholder(row) && (!ids.insert(id) || !uuids.insert(uid)) {
                return Err("The pending queue has duplicate transaction identities.".into());
            }
        }
        let mut max_id = ids.last().copied().unwrap_or(0);
        let mut last_owner = None;
        for field in [CHECK_HISTORY, SAVINGS_HISTORY] {
            let Some(history) = book.get(field) else {
                continue;
            };
            for row in history.as_array().ok_or(LAYOUT)? {
                let entry = entry_id(row)?;
                max_id = max_id.max(entry);
                if field == CHECK_HISTORY
                    && let Some(owner @ (0xc0000002 | 0xc0000003)) = word(&row[ENTRY_OWNER])
                    && last_owner.is_none_or(|(previous, _)| entry > previous)
                {
                    last_owner = Some((entry, owner));
                }
            }
        }
        Ok(Some(Self {
            rows: rows.clone(),
            owner: last_owner.map_or(0xc0000002 + inventory_owner as u32, |(_, owner)| owner),
            next_id: max_id.checked_add(1).ok_or(LAYOUT)?,
            chunk,
        }))
    }

    fn amount(&self) -> Result<u32, String> {
        self.rows.iter().try_fold(0u32, |total, row| {
            total
                .checked_add(active_amount(row)?.unwrap_or(0))
                .ok_or(LAYOUT.into())
        })
    }

    fn free_entries(&self) -> usize {
        MAX_ENTRIES - self.rows.iter().filter(|row| !placeholder(row)).count()
    }

    fn limit(&self, total: u32) -> Result<u32, String> {
        let headroom = self.rows.iter().try_fold(0u32, |room, row| {
            let amount = active_amount(row)?;
            Ok::<_, String>(room + amount.map_or(0, |a| self.chunk.saturating_sub(a)))
        })?;
        Ok(total
            .saturating_add(headroom + self.free_entries() as u32 * self.chunk)
            .min(i32::MAX as u32))
    }

    fn edit(mut self, source: &[u8], old: u32, target: u32) -> Result<Vec<Value>, String> {
        self.rows.retain(|row| !placeholder(row));
        if target < old {
            let mut reduce = old - target;
            for i in (0..self.rows.len()).rev() {
                if reduce == 0 {
                    break;
                }
                let Some(amount) = active_amount(&self.rows[i])? else {
                    continue;
                };
                if reduce >= amount {
                    reduce -= amount;
                    self.rows.remove(i);
                } else {
                    self.rows[i][ENTRY_AMOUNT] = json!(amount - reduce);
                    reduce = 0;
                }
            }
            if reduce != 0 {
                return Err(QUEUE_MISMATCH.into());
            }
        } else {
            let mut add = target - old;
            let mut short = add.saturating_sub(self.free_entries() as u32 * self.chunk);
            for row in self.rows.iter_mut().rev() {
                if short == 0 {
                    break;
                }
                let Some(amount) = active_amount(row)? else {
                    continue;
                };
                let fill = short.min(self.chunk.saturating_sub(amount));
                if fill != 0 {
                    row[ENTRY_AMOUNT] = json!(amount + fill);
                }
                short -= fill;
                add -= fill;
            }
            while add > 0 && self.rows.len() < MAX_ENTRIES {
                let delta = self.chunk.min(add);
                let entry = self.next_id;
                self.next_id = self.next_id.checked_add(1).ok_or(LAYOUT)?;
                let uid = new_uuid(source, entry, self.owner, delta);
                if self
                    .rows
                    .iter()
                    .any(|row| row[UUID]["$data"].as_str() == Some(uid.as_str()))
                {
                    return Err("Could not allocate a unique deposit identity.".into());
                }
                self.rows
                    .push(transaction(entry, self.owner, delta, -1, &uid));
                add -= delta;
            }
            if add != 0 {
                return Err("The saved pending queue has reached its capacity.".into());
            }
        }
        if self.rows.is_empty() {
            self.rows.push(transaction(0, 0, 0, 0, ZERO_UUID));
        }
        Ok(self.rows)
    }
}

fn entry_id(row: &Value) -> Result<u32, String> {
    row[ENTRY]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .ok_or_else(|| LAYOUT.into())
}

fn active_amount(row: &Value) -> Result<Option<u32>, String> {
    let balance = row[ENTRY_BALANCE].as_i64().ok_or(LAYOUT)?;
    let amount = row[ENTRY_AMOUNT].as_i64().ok_or(LAYOUT)?;
    if balance != -1 {
        return Ok(None);
    }
    if !(1..=i64::from(i32::MAX)).contains(&amount)
        || entry_id(row)? == 0
        || !matches!(word(&row[ENTRY_OWNER]), Some(0xc0000002 | 0xc0000003))
    {
        return Err(LAYOUT.into());
    }
    Ok(Some(amount as u32))
}

fn placeholder(row: &Value) -> bool {
    static EMPTY: std::sync::LazyLock<Value> =
        std::sync::LazyLock::new(|| transaction(0, 0, 0, 0, ZERO_UUID));
    row == &*EMPTY
}

fn transaction(entry: u32, owner: u32, amount: u32, balance: i32, uid: &str) -> Value {
    json!({
        (ENTRY): entry,
        (ENTRY_OWNER): owner,
        "$0xf0e40798": {"$data": "0x00000000"},
        "$0x37f7ebed": {"$data": "0x00000000"},
        "$0xd876c338": {"$data": "0x00000000"},
        "$0xcfcdc72c": 0,
        "$0x706a1287": 0,
        (ENTRY_AMOUNT): amount,
        (ENTRY_BALANCE): balance,
        (UUID): {"$data": uid},
    })
}

fn new_uuid(source: &[u8], entry: u32, owner: u32, amount: u32) -> String {
    let mut digest = Sha256::new();
    digest.update(b"VIce Studio pending deposit identity\0");
    digest.update(source);
    for value in [entry, owner, amount] {
        digest.update(value.to_le_bytes());
    }
    let mut bytes = digest.finalize();
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes[..16]
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub(super) fn read(save: &Save, inv: &Value) -> Result<Option<Snapshot>, String> {
    let Some(checking) = account(inv, Kind::Checking)? else {
        return Ok(None);
    };
    let node = inv
        .pointer(&format!("{INVS}/{}", checking.inventory))
        .ok_or(LAYOUT)?;
    let rows = armory::inventory_rows(node, 0)?;
    let (item, slot) = Kind::Pending.root();
    let mut roots = rows.iter().filter(|r| r.item == item && r.slot == slot);
    let Some(root) = roots.next() else {
        return Ok(None);
    };
    let registry = array(&node[ITEMS]).ok_or(LAYOUT)?;
    let registered = |index| {
        registry
            .iter()
            .any(|token| token.as_u64() == Some((index as u64) << 4 | 1))
    };
    if roots.next().is_some()
        || root.quantity != 1
        || !registered(root.index)
        || !rows.iter().any(|parent| {
            parent.guid == root.parent
                && parent.item == game_hash("sp_player")
                && registered(parent.index)
        })
    {
        return Err(LAYOUT.into());
    }
    let cash_slot = game_hash("slotid_currency");
    let cash = game_hash("currency_cash");
    let mut amounts = rows
        .iter()
        .filter(|r| r.parent == root.guid && r.item == cash);
    let row = amounts
        .next()
        .map(|row| {
            if row.slot != cash_slot || !registered(row.index) || row.quantity > i32::MAX as u64 {
                return Err(LAYOUT);
            }
            Ok((row.index, row.quantity as u32))
        })
        .transpose()?;
    if amounts.any(|r| r.quantity > 0 || r.slot != cash_slot || !registered(r.index)) {
        return Err(LAYOUT.into());
    }
    let ledger = save.section_json(LEDGER)?;
    let Some(book) = ledger.pointer(BOOK) else {
        return Ok(None);
    };
    let Some(queue) = Queue::read(book, checking.limit / 2, checking.owner)? else {
        return Ok(None);
    };
    let amount = row.map_or(0, |(_, amount)| amount);
    if queue.amount()? != amount {
        return Err(QUEUE_MISMATCH.into());
    }
    let limit = queue.limit(amount)?;
    Ok(Some(Snapshot {
        checking: checking.amount,
        queue,
        balance: Account {
            kind: Kind::Pending,
            inventory: checking.inventory,
            owner: checking.owner,
            boxes: vec![CashBox {
                guid: root.guid,
                slot: cash_slot,
                limit,
                row,
            }],
            amount,
            limit,
            extra: 0,
            pending: 0,
        },
    }))
}

pub(super) fn apply(save: &mut Save, inv: Value, old: u32, target: u32) -> Result<bool, String> {
    let snapshot = read(save, &inv)?.ok_or("This slot has no editable pending queue.")?;
    let balance = snapshot.balance;
    if balance.amount != old {
        return Err("Pending deposits changed. Review the current amount.".into());
    }
    if target > balance.limit {
        return Err(format!(
            "Enter an amount from $0 to {}.",
            studio_ui::dollars(balance.limit.into())
        ));
    }
    if target == old {
        return Ok(false);
    }
    let inventory = inventory_patches(inv, &balance, target)?;
    let stats = stats_patches(
        save,
        &balance,
        target,
        Some(i64::from(snapshot.checking) + i64::from(old)),
    )?;
    let rows = snapshot
        .queue
        .edit(save.section_bytes(LEDGER).ok_or(LAYOUT)?, old, target)?;
    let mut staged = save.clone();
    staged.patch_sections(BTreeMap::from([
        (INV, inventory),
        (STAT, stats),
        (LEDGER, vec![(format!("{BOOK}/{QUEUE}"), json!(rows))]),
    ]))?;
    if read(&staged, &staged.section_json(INV)?)?
        .is_none_or(|after| after.balance.amount != target || after.checking != snapshot.checking)
    {
        return Err("Pending deposits failed read-back verification.".into());
    }
    *save = staged;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_changes_only_active_rows_and_reuses_capacity_without_dropping_history() {
        let mut rows = Vec::new();
        for i in 1..MAX_ENTRIES as u32 {
            rows.push(transaction(i, 0xc0000002, 100, 1, &format!("retained-{i}")));
        }
        rows.push(transaction(MAX_ENTRIES as u32, 0xc0000003, 60, -1, "live"));
        let book = json!({(QUEUE): rows});
        let read = |book: &Value| Queue::read(book, 100, 0).unwrap().unwrap();
        assert_eq!(read(&book).limit(60).unwrap(), 100);
        let grown = read(&book).edit(b"fixture", 60, 90).unwrap();
        assert_eq!(grown.len(), MAX_ENTRIES);
        assert_eq!(grown[..MAX_ENTRIES - 1], rows[..MAX_ENTRIES - 1]);
        let mut original_live = rows.last().unwrap().clone();
        original_live[ENTRY_AMOUNT] = json!(90);
        assert_eq!(grown.last().unwrap(), &original_live);
        assert_eq!(
            read(&book).edit(b"fixture", 60, 0).unwrap(),
            rows[..MAX_ENTRIES - 1]
        );
        let empty = json!({(QUEUE): [transaction(0, 0, 0, 0, ZERO_UUID)]});
        let seeded = read(&empty).edit(b"fixture", 0, 170).unwrap();
        assert_eq!(seeded.len(), 2);
        assert_eq!(active_amount(&seeded[0]).unwrap(), Some(100));
        assert_eq!(active_amount(&seeded[1]).unwrap(), Some(70));
        assert_ne!(seeded[0][UUID], seeded[1][UUID]);
    }


}
