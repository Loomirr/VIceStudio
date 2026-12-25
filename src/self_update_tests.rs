use super::*;
use std::io::Write;

fn listed(tag: &str, early: bool) -> serde_json::Value {
    let name = format!("VIce-Studio-{tag}-Windows-x64.zip");
    serde_json::json!({"tag_name": tag, "draft": false, "prerelease": early, "assets": [{
        "name": name, "size": 9, "digest": format!("sha256:{}", "a".repeat(64)),
        "browser_download_url": format!("https://github.com/Loomirr/VIceStudio/releases/download/{tag}/{name}")}]})
}
fn zip_file(dir: &Path, files: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join("update.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();
    path
}
fn app(dir: &Path) -> Place {
    fs::create_dir_all(dir.join("assets")).unwrap();
    for (name, body) in [("My VIce.exe", "old"), ("README.md", "old"), ("assets/a.tsv", "old"), ("assets/mine.txt", "mine"), ("vice-home.json", "mine")] {
        fs::write(dir.join(name), body).unwrap();
    }
    Place::of(dir.join("My VIce.exe")).unwrap()
}
fn read(place: &Place, name: &str) -> String {
    fs::read_to_string(place.root.join(name)).unwrap_or_default()
}

#[test]
fn self_update_orders_versions() {
    let order = ["0.16.37", "0.17.0-dev", "0.17.0", "0.17.1", "0.18.0", "1.0.0-rc.1", "1.0.0-rc.2", "1.0.0-rc.10", "1.0.0"];
    let read: Vec<_> = order.iter().map(|v| version(v).unwrap()).collect();
    assert!(read.is_sorted_by(|a, b| a < b));
    for bad in ["", "1.0", "1.0.0.0", "1.0.0-", "1.0.0-rc..1", "1.0.0-../x", "v1.0.0"] {
        assert_eq!(version(bad), None, "{bad}");
    }
    assert!(version(CURRENT).is_some());
}

#[test]
fn self_update_offers_test_versions_only_on_a_test_version() {
    let list = serde_json::json!([listed("v0.16.37", false), listed("v1.0.0-rc.1", true), listed("v0.18.0", false), listed("notes", false)]);
    let on = |v| newest(&list, &version(v).unwrap()).unwrap().name;
    assert_eq!(on("0.17.0"), "0.18.0");
    assert_eq!(on("0.17.0-dev"), "1.0.0-rc.1");
    let mut other = listed("v2.0.0", false);
    other["assets"][0]["browser_download_url"] = "https://example.com/VIce-Studio-v2.0.0-Windows-x64.zip".into();
    assert_eq!(release(&other), None);
    let mut other = listed("v2.0.0", false);
    other["draft"] = true.into();
    assert_eq!(newest(&serde_json::json!([other]), &version("0.17.0").unwrap()), None);
}

#[test]
fn self_update_unpacks_program_files_only() {
    let dir = tempfile::tempdir().unwrap();
    for root in ["", "VIce Studio/"] {
        let names = [EXE, "README.md", "assets/a/b.tsv", "vice-home.json", "Artwork/Home.jpg", "other.dll", "../out.txt", "assets/../vice-motion.json"];
        let names: Vec<_> = names.iter().map(|n| format!("{root}{n}")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), b"new".as_slice())).collect();
        let to = dir.path().join("in/new");
        unpack(&zip_file(dir.path(), &files), &to).unwrap();
        let mut found = program_files(&to).unwrap();
        assert_eq!(found.pop().unwrap(), Path::new(EXE));
        found.sort();
        assert_eq!(found, [Path::new("README.md"), Path::new("assets/a/b.tsv")]);
        assert_eq!(fs::read_dir(&to).unwrap().count(), 3);
        assert!(!dir.path().join("in/out.txt").exists() && !dir.path().join("out.txt").exists());
    }
    for files in [&[("README.md", b"x".as_slice())][..], &[(EXE, b"x"), ("two/vice-studio.exe", b"x")]] {
        assert!(unpack(&zip_file(dir.path(), files), &dir.path().join("bad")).is_err());
    }
    fs::write(dir.path().join("no.zip"), "no").unwrap();
    assert!(unpack(&dir.path().join("no.zip"), &dir.path().join("bad")).is_err());
}

#[test]
fn self_update_swaps_keeps_settings_and_undoes() {
    let dir = tempfile::tempdir().unwrap();
    let place = app(dir.path());
    let zip = zip_file(dir.path(),
        &[(EXE, b"new"), ("README.md", b"new"), ("assets/a.tsv", b"new"), ("assets/b.tsv", b"new"), ("vice-home.json", b"new")]);
    let state = |p: &Place| ["My VIce.exe", "README.md", "assets/a.tsv", "assets/b.tsv", "assets/mine.txt", "vice-home.json"].map(|n| read(p, n));

    unpack(&zip, &place.new()).unwrap();
    let moves = swap(&place, "0.17.0").unwrap();
    assert_eq!(state(&place), ["new", "new", "new", "new", "mine", "mine"]);
    assert_eq!(place.previous_version().as_deref(), Some("0.17.0"));
    moves.undo().unwrap();
    assert_eq!(state(&place), ["old", "old", "old", "", "mine", "mine"]);

    // A file that can't be replaced: everything goes back.
    use std::os::windows::fs::OpenOptionsExt;
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&place.exe).unwrap();
    assert!(swap(&place, "0.17.0").is_err());
    assert_eq!(state(&place), ["old", "old", "old", "", "mine", "mine"]);
    drop(held);
    swap(&place, "0.17.0").unwrap();
    assert_eq!(state(&place)[0], "new");

    // Nothing unpacked: nothing moves.
    clear(&place.new()).unwrap();
    assert!(swap(&place, "0.17.0").is_err());
    assert_eq!(state(&place)[0], "new");
}

#[test]
fn self_update_refuses_a_version_that_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let place = app(dir.path());
    fs::create_dir_all(place.new()).unwrap();
    fs::write(place.new().join(EXE), "not a program").unwrap();
    assert!(switch(&place, "0.17.0", "0.18.0", Duration::from_secs(5)).is_err());
    assert_eq!(read(&place, "My VIce.exe"), "old");
}

/// Two real builds: VICE_UPDATE_OLD and VICE_UPDATE_NEW are EXEs, their versions come after a |.
/// VICE_UPDATE_BROKEN answers --version like the new one, then never opens a window.
#[test]
#[ignore]
fn self_update_replaces_a_running_build_and_goes_back() {
    let get = |k| {
        let v = std::env::var(k).unwrap();
        let (path, name) = v.split_once('|').unwrap();
        (PathBuf::from(path), name.to_owned())
    };
    let (old, was) = get("VICE_UPDATE_OLD");
    let (new, name) = get("VICE_UPDATE_NEW");
    let (broken, broken_name) = get("VICE_UPDATE_BROKEN");
    let dir = tempfile::tempdir().unwrap();
    let place = app(dir.path());
    fs::copy(&old, &place.exe).unwrap();
    let stage = |exe: &Path| {
        let zip = zip_file(dir.path(), &[(EXE, &fs::read(exe).unwrap()), ("README.md", b"new")]);
        unpack(&zip, &place.new()).unwrap();
    };
    let limit = Duration::from_secs(60);
    let same = |a: &Path, b: &Path| fs::read(a).unwrap() == fs::read(b).unwrap();
    let mut first = Command::new(&place.exe).current_dir(&place.root).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(3));

    stage(&broken);
    let e = switch(&place, &was, &broken_name, limit).err().unwrap();
    assert!(e.contains("put"), "{e}");
    assert!(same(&place.exe, &old) && read(&place, "README.md") == "old" && place.previous_version().is_none());

    stage(&new);
    let mut second = switch(&place, &was, &name, limit).unwrap();
    assert!(same(&place.exe, &new) && read(&place, "README.md") == "new" && read(&place, "vice-home.json") == "mine");
    assert_eq!(place.previous_version().as_deref(), Some(was.as_str()));
    assert!(second.try_wait().unwrap().is_none() && !place.new().exists());

    // The first window still runs the kept version, so another update has to wait.
    stage(&new);
    assert!(swap(&place, &name).err().unwrap().contains("other VIce windows"));
    assert!(same(&place.exe, &new));
    assert_eq!(place.previous_version().as_deref(), Some(was.as_str()));
    first.kill().unwrap();
    first.wait().unwrap();

    let mut third = go_back(&place, &name, &was, limit).unwrap();
    assert!(same(&place.exe, &old) && read(&place, "README.md") == "old");
    assert_eq!(place.previous_version().as_deref(), Some(name.as_str()));
    for child in [&mut second, &mut third] {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Asks the real GitHub. Downloads nothing.
#[test]
#[ignore]
fn self_update_reads_the_live_releases() {
    let list = github::api(&format!("/repos/{REPO}/releases?per_page=20")).unwrap();
    let r = newest(&list, &version("0.1.0").unwrap()).unwrap();
    assert!(r.version >= version("0.16.37").unwrap(), "{r:?}");
}
