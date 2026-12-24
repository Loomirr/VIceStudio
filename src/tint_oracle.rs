//! A private exact-input comparator for existing appearance writers.
use super::*;
use sha2::{Digest, Sha256};

pub(in crate::garage::equipment) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn root() -> std::path::PathBuf {
    std::env::var_os("GLASS_ORACLE").map(std::path::PathBuf::from).unwrap()
}

pub(in crate::garage::equipment) fn record(save: &Save, guid: u64) -> Value {
    let expanded = mixer::snapshot(save).unwrap();
    let car = expanded.car(guid).unwrap();
    json!({"slot":digest(&save.bytes()),"inventory":save.section_bytes(INV).map(digest),
        "record":digest(car.raw.as_ref().unwrap()),"words":car.words,
        "tint":car.appearance[shop::TINT],"paint":car.appearance[shop::BODY],"finish":car.appearance[shop::FINISH]})
}

pub(in crate::garage::equipment) fn capture(kind: &str, number: usize, name: &str, save: &Save, guid: u64, cases: Vec<Value>) -> Value {
    let path = format!("{kind}-{number:03}.jsav");
    let input = save.bytes();
    std::fs::write(root().join(&path), &input).unwrap();
    let snapshot = mixer::snapshot(save).unwrap();
    let car = snapshot.car(guid).unwrap();
    json!({"name":name,"path":path,"guid":guid,"model":car.model.unwrap(),"serial":car.serial,
        "key":car.key,"input_hash":digest(&input),"record_hash":digest(car.raw.as_ref().unwrap()),"cases":cases})
}

pub(in crate::garage::equipment) fn write(name: &str, rows: &[Value]) {
    std::fs::write(root().join(format!("{name}.json")), serde_json::to_vec_pretty(rows).unwrap()).unwrap();
}

pub(in crate::garage::equipment) fn read(name: &str) -> Vec<Value> {
    serde_json::from_slice(&std::fs::read(root().join(format!("{name}.json"))).unwrap()).unwrap()
}

pub(in crate::garage::equipment) fn load(case: &Value) -> (Save, u64) {
    let name = case["path"].as_str().unwrap();
    assert!(!name.contains(['\\', '/', ':']));
    let input = std::fs::read(root().join(name)).unwrap();
    assert_eq!(digest(&input), case["input_hash"].as_str().unwrap());
    let save = Save::load(&input).unwrap();
    let guid = case["guid"].as_u64().unwrap();
    let snapshot = mixer::snapshot(&save).unwrap();
    let car = snapshot.car(guid).unwrap();
    assert_eq!(json!(car.model.unwrap()), case["model"]);
    assert_eq!(json!(car.serial), case["serial"]);
    assert_eq!(json!(car.key), case["key"]);
    assert_eq!(digest(car.raw.as_ref().unwrap()), case["record_hash"].as_str().unwrap());
    (save, guid)
}

pub(in crate::garage::equipment) fn same_effect(ours: &Value, before: &Value) -> bool {
    ["record","words","tint","paint","finish"].into_iter().all(|field| ours[field] == before[field])
}
