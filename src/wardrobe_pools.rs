//! Offline texture ID fingerprints. Raw file checks only run in developer tests.
//! Format notes: github.com/paryzius/ttpf-viewer/blob/main/docs/{xbox,shared}.md.
//! The sorted u64 array after the descriptors was matched locally against
//! Albedo and Normal values. No payloads, executable files or paths are persisted.
use super::*;
#[cfg(test)]
use std::io::{Read, Seek, SeekFrom};
#[cfg(test)]
use std::path::{Path, PathBuf};

// Fingerprints only. No names, pixels, binary asset records or paths.
const INDEX: &[u8; 39152 * 16] = include_bytes!("../assets/character-texture-ids.idx");
const STORY: &[u8; 21 * 16] = include_bytes!("../assets/story-texture-ids.idx");

fn fingerprint(id: u64) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let key = Sha256::new()
        .chain_update(b"VIce/texture/v1/")
        .chain_update(id.to_le_bytes())
        .finalize();
    key[..16].try_into().unwrap()
}
pub(super) fn coverage(ids: &BTreeSet<u64>) -> (usize, usize) {
    let mut counts = (0, 0);
    for &id in ids {
        let key = fingerprint(id);
        if INDEX.as_chunks::<16>().0.binary_search(&key).is_ok() {
            counts.0 += 1;
        } else if STORY.as_chunks::<16>().0.binary_search(&key).is_ok() {
            counts.1 += 1;
        }
    }
    counts
}

#[test]
fn offline_lookup_is_sorted_disjoint_and_recognizes_the_pendant() {
    let a = INDEX.as_chunks::<16>().0;
    let b = STORY.as_chunks::<16>().0;
    assert!(a.windows(2).all(|p| p[0] < p[1]));
    assert!(b.windows(2).all(|p| p[0] < p[1]));
    assert!(b.iter().all(|k| a.binary_search(k).is_err()));
    assert_eq!(
        coverage(&BTreeSet::from([
            0xcf1a1502ac868d64,
            0xff843d5fee22b98f,
            0,
            u64::MAX
        ])),
        (2, 0)
    );
}
pub(super) const SECTION: u32 = 0xe20d2759;
pub(super) const COIN: u32 = super::npc_wear::SOVEREIGN;
pub(super) const GROUPS: &str = "/$0x24d043f2/$0xe20d2759/$0x45a134ec/$0x49c1a68a";
pub(super) const CATEGORY_ITEMS: &str = "/$0x24d043f2/$0xe20d2759/$0x45a134ec/$0x3614fa8b";
pub(super) const NECKLACE_CATEGORY: u32 = 0xd6f7c02e;
// Observed on player jeans and shorts in the script outfit category table.
pub(super) const BOTTOMS_CATEGORY: u32 = 0xd6d02f82;
pub(super) fn category_items(doc: &Value, owner: Owner) -> Result<Vec<(u32, u32)>, String> {
    let Some(data) = doc.pointer(CATEGORY_ITEMS) else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for row in data.as_array().ok_or("Unexpected outfit categories.")? {
        let get = |key: &str| game_word(&row[key]).ok_or("Invalid outfit category reference.");
        if get("$0x3e226822")? == owner.inventory_key() {
            out.push((get("$0x91e5dfe8")?, get("$0x29162931")?));
        }
    }
    Ok(out)
}
pub(super) fn references(doc: &Value, owner: Owner) -> Result<Vec<(u32, u32)>, String> {
    let rows = doc
        .pointer(GROUPS)
        .and_then(Value::as_array)
        .ok_or("Unexpected accessory layout")?;
    let mut out = Vec::new();
    for row in rows {
        let field = |key: &str| game_word(&row[key]).ok_or("Invalid reference field");
        if field("$0x3e226822")? == owner.inventory_key() {
            out.push((field("$0x91e5dfe8")?, field("$0x063fa3f2")?));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn pool(keys: &[u64]) -> Vec<u8> {
        let mut data = vec![0u8; 512];
        data[..4].copy_from_slice(b"RDS5");
        data[256..260].copy_from_slice(b"ETPF");
        for (offset, value) in [
            (4, 2u32),
            (16, 1),
            (24, 2),
            (260, 0x27a),
            (264, keys.len() as u32),
            (268, keys.len() as u32 * 24),
        ] {
            data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (n, key) in keys.iter().enumerate() {
            let p = 272 + 16 * keys.len() + 8 * n;
            data[p..p + 8].copy_from_slice(&key.to_le_bytes());
        }
        data
    }

    #[test]
    fn requires_valid_offsets_and_exact_ordered_keys() {
        let b = pool(&[1, 0x100000001]);
        assert_eq!(index(Cursor::new(&b)).unwrap(), vec![1, 0x100000001]);
        for n in [0, 16, 24, 260, 511] {
            assert!(index(Cursor::new(&b[..n])).is_err());
        }
        for off in [0, 4, 16, 24, 256, 260, 264, 268] {
            let mut bad = b.clone();
            bad[off..off + 4].fill(255);
            assert!(index(Cursor::new(bad)).is_err(), "{off}");
        }
        assert!(index(Cursor::new(pool(&[10, 9]))).is_err());
        assert!(index(Cursor::new(pool(&[8, 8]))).is_err());
    }

    #[test]
    fn supports_parent_and_root_without_loading_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("game");
        let p = root.join("data/ttdb/peds");
        std::fs::create_dir_all(&p).unwrap();
        assert!(Pools::open(&root).is_err());
        std::fs::write(p.join("a.ttpf"), pool(&[0xcf1a1502ac868d64])).unwrap();
        std::fs::write(p.join("ignore.exe"), b"ignored").unwrap();
        for path in [temp.path(), root.as_path()] {
            let idx = Pools::open(path).unwrap();
            let records = presets(Owner::Jason);
            let maps = &records[&npc_clothing::KODAK_PENDANT].maps;
            assert_eq!(
                (
                    idx.files,
                    idx.total,
                    idx.hits(&maps.color),
                    idx.hits(&maps.normal)
                ),
                (1, 1, 1, 0)
            );
        }
        std::fs::create_dir_all(temp.path().join("second/data/ttdb/peds")).unwrap();
        assert!(Pools::open(temp.path()).is_err());
    }

    #[test]
    fn pendant_check_requires_matching_active_binding() {
        let mut presets = presets(Owner::Jason);
        let reference = presets.remove(&npc_clothing::KODAK_PENDANT).unwrap();
        let mut current = Entry::default();
        current
            .record(&serde_json::from_str(include_str!("../assets/cast-pendant.json")).unwrap());
        assert!(current.check(&reference).is_err());
        current.active = true;
        current.worn_states.push(0x44e21c90);
        assert_eq!(current.check(&reference), Ok(()));
        current.bindings[0].1[1] = None;
        assert!(current.check(&reference).unwrap_err().contains("material"));
        current.bindings = reference.bindings.clone();
        current.bindings.push(current.bindings[0]);
        assert!(current.check(&reference).is_err());
        current.bindings = reference.bindings.clone();
        current.worn_states[0] = 17;
        assert!(current.check(&reference).is_err());
    }

    #[test]
    fn separate_category_items_by_owner_and_table() {
        let doc = json!({"$0x24d043f2":{"$0xe20d2759":{"$0x45a134ec":{"$0x3614fa8b":[
            {"$0x3e226822":Owner::Jason.inventory_key(),"$0x91e5dfe8":NECKLACE_CATEGORY as i32,"$0x29162931":npc_clothing::KODAK_PENDANT as i32},
            {"$0x3e226822":Owner::Lucia.inventory_key(),"$0x91e5dfe8":1,"$0x29162931":2}
        ],"$0x49c1a68a":[]}}}});
        assert!(references(&doc, Owner::Jason).unwrap().is_empty());
        assert_eq!(
            category_items(&doc, Owner::Jason).unwrap(),
            vec![(NECKLACE_CATEGORY, npc_clothing::KODAK_PENDANT)]
        );
        assert_eq!(category_items(&doc, Owner::Lucia).unwrap(), vec![(1, 2)]);
        assert!(category_items(&json!({}), Owner::Lucia).unwrap().is_empty());
    }
    #[test]
    fn verify_script_keys_and_category_labels() {
        for (name, id) in [
            ("ScriptOutfits", SECTION),
            ("ItemCategory", 0x91e5dfe8),
            ("Item", 0x063fa3f2),
            ("InventoryId", 0x3e226822),
            ("ci_category_wardrobe_mask", 0x04d4c7f4),
            ("ci_category_wardrobe_hat", 0x851ebbd3),
            ("ci_category_wardrobe_eyewear", 0x3d13303b),
            ("ci_category_wardrobe_necklace", NECKLACE_CATEGORY),
            ("ci_category_wardrobe_top", 0xe1452659),
            ("stolen_hats", 0x7f201a24),
            ("stolen_glasses", 0x8a5f032a),
        ] {
            assert_eq!(crate::save::game_hash(name), id);
        }
    }

    #[test]
    #[ignore = "local read-only audit with user-provided files"]
    fn local_character_index_crosscheck() {
        let idx = Pools::open(Path::new(&std::env::var_os("VICE_LOCAL_GAME").unwrap())).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let src = std::path::PathBuf::from(std::env::var_os("VICE_VISIBILITY_ARCHIVE").unwrap());
        let bytes = std::fs::read(&src).unwrap();
        let path = folder.path().join("copy.zip");
        std::fs::write(&path, &bytes).unwrap();
        let package = crate::package::Package::open(&path).unwrap();
        let mut all = BTreeSet::new();
        println!("Pools {} entries {}", idx.files, idx.total);
        for who in [Owner::Jason, Owner::Lucia] {
            let refs = presets(who);
            let mut colors = BTreeSet::new();
            let mut normals = BTreeSet::new();
            for e in refs.values() {
                colors.extend(&e.maps.color);
                normals.extend(&e.maps.normal);
            }
            println!(
                "{who:?} presets color {}/{} normal {}/{}",
                idx.hits(&colors),
                colors.len(),
                idx.hits(&normals),
                normals.len()
            );
        }
        for i in 0..package.slots.len() {
            let save = Save::load(&package.read_slot(i).unwrap()).unwrap();
            let before = save.bytes();
            for who in [Owner::Jason, Owner::Lucia] {
                let view = Wardrobe::read(&save, who).unwrap();
                let rows = collect(&save, &view).unwrap();
                for r in rows.values() {
                    all.extend(r.maps.color.iter().copied());
                    all.extend(r.maps.normal.iter().copied());
                }
            }
            assert!(save.bytes() == before);
        }
        println!(
            "Save matches {}/{} across {} slots",
            idx.hits(&all),
            all.len(),
            package.slots.len()
        );
        if let Some(path) = idx.story.as_ref() {
            assert_eq!(idx.ids.len(), INDEX.len() / 16);
            assert_eq!(coverage(&idx.ids), (idx.ids.len(), 0));
            let hits = story_hits(path, idx.unindexed(&all)).unwrap();
            assert_eq!(coverage(&all), (idx.hits(&all), hits.len()));
            assert_eq!(coverage(&hits), (0, hits.len()));
            assert!(
                hits.iter()
                    .all(|id| all.contains(id) && !idx.ids.contains(id))
            );
            println!(
                "Story adds {} references for {} total",
                hits.len(),
                idx.hits(&all) + hits.len()
            );
        }
        assert!(std::fs::read(&src).unwrap() == bytes);
    }
}

#[cfg(test)]
const BAD: &str = "An Xbox texture index is incomplete or unsupported. No files were changed.";
#[cfg(test)]
fn index(mut source: impl Read + Seek) -> Result<Vec<u64>, &'static str> {
    let size = source.seek(SeekFrom::End(0)).map_err(|_| BAD)?;
    source.seek(SeekFrom::Start(0)).map_err(|_| BAD)?;
    let mut b = [0; 24];
    source.read_exact(&mut b).map_err(|_| BAD)?;
    let word = |s: &[u8], i: usize| u32::from_le_bytes(s[i..i + 4].try_into().unwrap()) as u64;
    let count = word(&b, 4);
    let start = (word(&b, 16) & 0x3ff_ffff) * 256;
    if &b[..4] != b"RDS5"
        || !(2..=1_000_000).contains(&count)
        || start < 16 + 8 * count
        || start + 16 > size
    {
        return Err(BAD);
    }
    source
        .seek(SeekFrom::Start(16 + 8 * (count - 1)))
        .map_err(|_| BAD)?;
    source.read_exact(&mut b[..8]).map_err(|_| BAD)?;
    if (word(&b, 0) & 0x3ff_ffff) * 256 != size {
        return Err(BAD);
    }
    source.seek(SeekFrom::Start(start)).map_err(|_| BAD)?;
    source.read_exact(&mut b[..16]).map_err(|_| BAD)?;
    let n = word(&b, 8);
    let table = word(&b, 12);
    if &b[..4] != b"ETPF"
        || word(&b, 4) != 0x27a
        || !(1..=100_000).contains(&n)
        || table < 24 * n
        || start + 16 + table > size
    {
        return Err(BAD);
    }
    source
        .seek(SeekFrom::Start(start + 16 + 16 * n))
        .map_err(|_| BAD)?;
    let mut data = vec![0; (8 * n) as usize];
    source.read_exact(&mut data).map_err(|_| BAD)?;
    let keys: Vec<_> = data
        .chunks_exact(8)
        .map(|x| u64::from_le_bytes(x.try_into().unwrap()))
        .collect();
    if !keys.windows(2).all(|a| a[0] < a[1]) {
        return Err(BAD);
    }
    Ok(keys)
}

#[cfg(test)]
fn locate(path: &Path) -> Result<PathBuf, &'static str> {
    let valid = |dir: &Path| dir.join("data/ttdb/peds").is_dir();
    if valid(path) {
        return Ok(path.into());
    }
    let mut folders = std::fs::read_dir(path)
        .map_err(|_| "Could not read this folder.")?
        .take(256)
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
        .map(|e| e.path())
        .filter(|p| valid(p));
    let one = folders
        .next()
        .ok_or("Select the game folder containing data/ttdb/peds, or its parent.")?;
    if folders.next().is_some() {
        return Err("Multiple games found. Choose one game folder.");
    }
    Ok(one)
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct Pools {
    pub(super) story: Option<PathBuf>,
    // A texture can occur in more than one pool.
    ids: BTreeSet<u64>,
    pub(super) files: usize,
    pub(super) total: usize,
}
#[cfg(test)]
impl Pools {
    pub(super) fn open(dir: &Path) -> Result<Self, &'static str> {
        let root = locate(dir)?;
        let mut pools = Self::default();
        let archive = root.join("pack/story000/story000.rpf");
        if archive
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == STORY_SIZE)
        {
            pools.story = Some(archive);
        }
        for base in ["data/ttdb/peds", "pack/core_restofworld/data/ttdb/peds"] {
            let dir = root.join(base);
            if !dir.exists() {
                continue;
            }
            for entry in std::fs::read_dir(dir).map_err(|_| BAD)? {
                let entry = entry.map_err(|_| BAD)?;
                if !entry.file_type().map_err(|_| BAD)?.is_file()
                    || !entry
                        .path()
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("ttpf"))
                {
                    continue;
                }
                if pools.files >= 64 {
                    return Err(BAD);
                }
                let keys = index(std::fs::File::open(entry.path()).map_err(|_| BAD)?)?;
                pools.total += keys.len();
                if pools.total > 250_000 {
                    return Err(BAD);
                }
                pools.ids.extend(keys);
                pools.files += 1;
            }
        }
        if pools.files == 0 {
            return Err("No character texture pools found.");
        }
        Ok(pools)
    }
    pub(super) fn hits(&self, ids: &BTreeSet<u64>) -> usize {
        ids.iter().filter(|id| self.ids.contains(id)).count()
    }
    pub(super) fn unindexed(&self, ids: &BTreeSet<u64>) -> BTreeSet<u64> {
        ids.difference(&self.ids).copied().collect()
    }
}

// Observed reference region in the 1.0.2.1 Xbox story archive. Some ID
// arrays are unaligned. A hit is a reference only, never proof of a payload.
#[cfg(test)]
const STORY_SIZE: u64 = 20_022_508_672;
#[cfg(test)]
const STORY_ERROR: &str = "Story archive unavailable or changed. Select the game folder again.";
#[cfg(test)]
pub(super) fn story_hits(
    path: &Path,
    wanted: BTreeSet<u64>,
) -> Result<BTreeSet<u64>, &'static str> {
    let mut f = std::fs::File::open(path).map_err(|_| STORY_ERROR)?;
    let mut header = [0u8; 16];
    f.read_exact(&mut header).map_err(|_| STORY_ERROR)?;
    if f.metadata().map_err(|_| STORY_ERROR)?.len() != STORY_SIZE
        || header
            != [
                0x39, 0x46, 0x50, 0x52, 0x20, 0xa1, 0, 0, 0x50, 0x83, 0, 0, 0x80, 0x7c, 0, 0,
            ]
    {
        return Err(STORY_ERROR);
    }
    f.seek(SeekFrom::Start(16_100_000_000))
        .map_err(|_| STORY_ERROR)?;
    find_story_ids(f.take(512 * 1024 * 1024), wanted, 2 * 1024 * 1024).map_err(|_| STORY_ERROR)
}

#[cfg(test)]
fn find_story_ids(
    mut source: impl Read,
    mut wanted: BTreeSet<u64>,
    chunk: usize,
) -> std::io::Result<BTreeSet<u64>> {
    let mut hits = BTreeSet::new();
    let mut prefix = vec![false; 65536];
    for &id in &wanted {
        prefix[id as u16 as usize] = true;
    }
    let mut buf = vec![0u8; chunk + 7];
    let mut keep = 0;
    while !wanted.is_empty() {
        let n = source.read(&mut buf[keep..keep + chunk])?;
        if n == 0 {
            break;
        }
        let end = keep + n;
        for w in buf[..end].windows(8) {
            let id = u64::from_le_bytes(w.try_into().unwrap());
            if prefix[id as u16 as usize] && wanted.remove(&id) {
                hits.insert(id);
            }
        }
        keep = end.min(7);
        buf.copy_within(end - keep..end, 0);
    }
    Ok(hits)
}

#[test]
fn story_uses_full_unaligned_ids_across_short_reads() {
    let a = 0xabcdef123456ac17u64;
    let b = 0x234def123456ac17u64;
    let bytes = [
        &[1u8, 2, 3][..],
        &a.to_le_bytes(),
        &a.to_le_bytes(),
        &b.to_le_bytes(),
        &[42],
    ]
    .concat();
    for chunk in 1..24 {
        let found =
            find_story_ids(&bytes[..], BTreeSet::from([a, b, b ^ 0x100000000]), chunk).unwrap();
        assert_eq!(found, BTreeSet::from([a, b]));
    }
}

#[derive(Default)]
pub(super) struct Maps {
    pub(super) color: BTreeSet<u64>,
    pub(super) normal: BTreeSet<u64>,
}
impl Maps {
    pub(super) fn count(&self) -> usize {
        self.color.len() + self.normal.len()
    }
    fn add(&mut self, row: &Value) {
        for state in row["$0xebacf18c"].as_array().into_iter().flatten() {
            let asset = &state["$0xe7cb9e1b"];
            for (key, ids) in [
                ("$0xead733fc", &mut self.color),
                ("$0xd689b17f", &mut self.normal),
            ] {
                if let Some(token) = asset[key]["$data"]
                    .as_str()
                    .and_then(|v| v.strip_prefix("0x"))
                    && token.len() == 16
                    && let Ok(id) = u64::from_str_radix(token, 16)
                    && !matches!(id, 0 | u64::MAX)
                {
                    ids.insert(id);
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Entry {
    pub(super) worn_states: Vec<u32>,
    pub(super) equipment_warning: Option<String>,
    bindings: Vec<(u32, [Option<u64>; 4])>,
    pub(super) maps: Maps,
    pub(super) cached: bool,
    pub(super) groups: BTreeSet<u32>,
    pub(super) categories: BTreeSet<u32>,
    pub(super) owned: bool,
    pub(super) active: bool,
    pub(super) outfits: Vec<usize>,
}
impl Entry {
    fn record(&mut self, row: &Value) {
        self.maps.add(row);
        for state in row["$0xebacf18c"].as_array().into_iter().flatten() {
            let Ok(id) = hash(&state[STATE]["$data"]) else {
                continue;
            };
            let asset = &state["$0xe7cb9e1b"];
            let fields = ["$0x41acf8eb", "$0x9d1000d8", "$0xead733fc", "$0xd689b17f"].map(|key| {
                let token = asset[key]["$data"].as_str()?.strip_prefix("0x")?;
                if token.len() != 16 {
                    return None;
                }
                u64::from_str_radix(token, 16)
                    .ok()
                    .filter(|n| !matches!(*n, 0 | u64::MAX))
            });
            self.bindings.push((id, fields));
        }
    }
    pub(super) fn check(&self, preset: &Entry) -> Result<(), String> {
        let [state] = self.worn_states.as_slice() else {
            return Err(if self.active {
                "Multiple worn states."
            } else {
                "Not in the current outfit."
            }
            .into());
        };
        let unique = |e: &Entry| {
            let mut matching = e.bindings.iter().filter(|(k, _)| k == state);
            let first = matching.next()?.1;
            matching.next().is_none().then_some(first)
        };
        let wanted = unique(preset).ok_or("No unique preset for this worn state.")?;
        let found = unique(self).ok_or("Missing or repeated appearance for this worn state.")?;
        let mut diff = Vec::new();
        for (i, name) in ["model", "material", "color", "surface detail"]
            .iter()
            .enumerate()
        {
            if wanted[i].is_none() || wanted[i] != found[i] {
                diff.push(*name)
            }
        }
        if diff.is_empty() {
            Ok(())
        } else {
            Err(format!("Different or missing IDs · {}", diff.join(", ")))
        }
    }
}
pub(super) fn collect(save: &Save, v: &Wardrobe) -> Result<BTreeMap<u32, Entry>, String> {
    let mut entries = BTreeMap::<u32, Entry>::new();
    let doc = save.section_json(APPEARANCE)?;
    let cache = doc
        .pointer(PLAYERS)
        .and_then(|a| a[v.player_index]["$0xcabbe057"].as_array())
        .ok_or("No appearance cache in this save.")?;
    for row in cache {
        let id = hash(&row[GARMENT]["$data"])?;
        if id == 0 {
            continue;
        }
        let entry = entries.entry(id).or_default();
        entry.cached = true;
        entry.record(row);
    }
    if save.section_bytes(SECTION).is_some() {
        let script = save.section_json(SECTION)?;
        for (group, id) in references(&script, v.owner)? {
            if id != 0 {
                entries.entry(id).or_default().groups.insert(group);
            }
        }
        for (group, id) in category_items(&script, v.owner)? {
            if id != 0 {
                entries.entry(id).or_default().categories.insert(group);
            }
        }
    }
    for slot in &v.slots {
        for p in &slot.record.pieces {
            if npc_clothing::details(v.owner, p.garment).is_some()
                || entries.contains_key(&p.garment)
            {
                entries
                    .entry(p.garment)
                    .or_default()
                    .outfits
                    .push(slot.number);
            }
        }
    }
    if let Some((_, look)) = &v.active_record {
        for p in &look.pieces {
            if npc_clothing::details(v.owner, p.garment).is_some()
                || entries.contains_key(&p.garment)
            {
                let e = entries.entry(p.garment).or_default();
                e.active = true;
                e.worn_states.push(p.state);
            }
        }
    }
    let inventory = save.section_json(INVENTORY)?;
    let states = inventory
        .pointer(&format!(
            "{INV_PLAYERS}/{}/$0x9098d12e/$0x9dac6294/$data",
            v.inventory_index
        ))
        .and_then(Value::as_array)
        .filter(|x| x.len() == v.rows.len());
    for (id, e) in &mut entries {
        e.owned = v.owned.contains_key(id);
        if let [state] = e.worn_states.as_slice()
            && let Some(slot) = v.owned_wearable(*id).or_else(|| clothing::wearable(v.owner, *id))
        {
            let mut active = v
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.slot == slot && r.equipped);
            e.equipment_warning = match active.next() {
                None => Some("Outfit only · nothing equipped in this inventory slot.".into()),
                Some(_) if active.next().is_some() => {
                    Some("Multiple items equipped in this inventory slot.".into())
                }
                Some((_, r)) if r.garment != *id => Some(format!(
                    "Outfit conflict · inventory equips {:08X} instead.",
                    r.garment
                )),
                Some((i, _)) => match states.and_then(|s| game_word(&s[i])) {
                    None => Some("Inventory wear state unavailable.".into()),
                    Some(k) if k != *state => {
                        Some("Inventory and outfit use different wear states.".into())
                    }
                    _ => None,
                },
            };
        }
    }
    Ok(entries)
}

pub(super) fn presets(who: Owner) -> BTreeMap<u32, Entry> {
    let mut entries = BTreeMap::<u32, Entry>::new();
    let mut add = |row: &Value| {
        if let Ok(id) = hash(&row[GARMENT]["$data"])
            && id != 0
        {
            entries.entry(id).or_default().record(row);
        }
    };
    match who {
        Owner::Jason => {
            add(&serde_json::from_str(include_str!("../assets/cast-pendant.json")).unwrap())
        }
        Owner::Lucia => {
            let v: Value =
                serde_json::from_str(include_str!("../assets/native-lucia-looks.json")).unwrap();
            for row in v["render"].as_array().unwrap() {
                add(row);
            }
        }
    }
    entries.retain(|_, e| e.maps.count() > 0);
    entries
}
