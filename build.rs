use std::{env, fs, path::PathBuf};

fn main() {
    // Optional local metadata. A normal checkout builds without any game files.
    println!("cargo:rerun-if-env-changed=VICE_LOCAL_WARDROBE");
    let table = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("local-wardrobe.tsv");
    if let Some(source) = env::var_os("VICE_LOCAL_WARDROBE") {
        let source = PathBuf::from(source);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, table).expect("local wardrobe index");
    } else {
        fs::write(table, "").unwrap();
    }
    println!("cargo:rerun-if-changed=assets/model-photos.tsv");
    let mut models = String::from("&[\n");
    let mut prev = String::new();
    for l in fs::read_to_string("assets/model-photos.tsv")
        .unwrap()
        .lines()
    {
        let parts: Vec<_> = l.split('\t').collect();
        let [id, filename, url] = parts.as_slice() else {
            panic!("image index")
        };
        assert!(*id > prev.as_str() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
        assert!(*filename == format!("{id}.jpg") || *filename == format!("{id}.png"));
        assert!(url.starts_with("https://gta.wiki/w/File:") && url.contains("GTAVI"));
        prev = id.to_string();
        models.push_str(&format!(r#"("{id}",{url:?},include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/art/models/{filename}")).as_slice()),"#));
    }
    models.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("models.rs"),
        models,
    )
    .unwrap();
    println!("cargo:rerun-if-changed=assets/garment-photos.tsv");
    let mut table = String::from("&[\n");
    let mut prev = String::new();
    for line in fs::read_to_string("assets/garment-photos.tsv")
        .unwrap()
        .lines()
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, owner, slug] = fields.as_slice() else {
            panic!("garment index")
        };
        assert!(id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit()) && *id > prev.as_str());
        prev = id.to_string();
        assert!(matches!(*owner, "lucia" | "jason"));
        assert!(
            slug.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        );
        table.push_str(&format!(r#"("{id}","{owner}","https://gta6fashion.com/items/{slug}",include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/art/garments/{id}.webp")).as_slice()),"#));
    }
    table.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("garments.rs"),
        table,
    )
    .unwrap();
    // Item renders made locally from the game files. The public checkout leaves
    // them out, and those items show their category icon.
    println!("cargo:rerun-if-changed=assets/garment-renders.tsv");
    println!("cargo:rerun-if-changed=assets/art/renders");
    let mut missing = 0;
    let mut renders = String::from("&[\n");
    let mut prev = String::new();
    for line in fs::read_to_string("assets/garment-renders.tsv").unwrap().lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, owner] = fields.as_slice() else {
            panic!("garment render index")
        };
        assert!(id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit()) && *id > prev.as_str());
        prev = id.to_string();
        assert!(matches!(*owner, "lucia" | "jason"));
        if !PathBuf::from(format!("assets/art/renders/{id}.webp")).is_file() {
            missing += 1;
            continue;
        }
        renders.push_str(&format!(r#"("{id}","{owner}",include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/art/renders/{id}.webp")).as_slice()),"#));
    }
    renders.push(']');
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("renders.rs"), renders).unwrap();
    // Menu backgrounds, also left out of the public checkout.
    println!("cargo:rerun-if-changed=assets/art/pages");
    let mut pages = String::from("match file {\n");
    for name in ["appearance", "character", "completion", "garage", "item-catalogue", "overview-jason", "overview-lucia", "pockets",
        "ps5-transfer", "save-data", "stats", "wardrobe", "wardrobe-lucia", "weaponsmith", "world"] {
        if PathBuf::from(format!("assets/art/pages/{name}.webp")).is_file() {
            pages.push_str(&format!(r#""{name}" => Some(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/assets/art/pages/{name}.webp")).as_slice()),"#));
        } else {
            missing += 1;
        }
    }
    pages.push_str("_ => None }");
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pages.rs"), pages).unwrap();
    if missing > 0 {
        println!("cargo:warning={missing} optional pictures are not in this checkout. The app works without them.");
    }
    println!("cargo:rerun-if-changed=assets/salon-photos.tsv");
    let mut photos = String::from("match (id, owner) {\n");
    for line in fs::read_to_string("assets/salon-photos.tsv")
        .unwrap()
        .lines()
    {
        let mut fields = line.split('\t');
        let id = fields.next().unwrap();
        let owner = fields.next().unwrap();
        assert!(id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit()));
        assert!(matches!(owner, "lucia" | "jason"));
        photos.push_str(&format!(
            r#"("{id}", "{owner}") => Some(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/art/salon/{id}.webp")).as_slice()),"#
        ));
    }
    photos.push_str("_ => None }");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("salon.rs"),
        photos,
    )
    .unwrap();
    if env::var("TARGET")
        .unwrap_or_default()
        .ends_with("windows-msvc")
    {
        println!("cargo:rerun-if-changed=assets/studio.rc");
        println!("cargo:rerun-if-changed=assets/art/app-icon.ico");
        let mut tools = env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .map(|p| p.join("rc.exe"))
            .collect::<Vec<_>>();
        if let Some(base) = env::var_os("ProgramFiles(x86)") {
            let kits = PathBuf::from(base).join("Windows Kits/10/bin");
            if let Ok(kits) = fs::read_dir(kits) {
                let mut versions: Vec<_> = kits
                    .flatten()
                    .map(|e| e.path().join("x64/rc.exe"))
                    .collect();
                versions.sort_by(|a, b| b.cmp(a));
                tools.extend(versions);
            }
        }
        if let Some(rc) = tools.into_iter().find(|p| p.is_file()) {
            let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("studio.res");
            let resource = out.with_extension("rc");
            let version = env!("CARGO_PKG_VERSION");
            let numeric = format!("{},{},{},0", env!("CARGO_PKG_VERSION_MAJOR"),
                env!("CARGO_PKG_VERSION_MINOR"), env!("CARGO_PKG_VERSION_PATCH"));
            let flags = if env!("CARGO_PKG_VERSION_PRE").is_empty() { "0x0L" } else { "0x2L" };
            let template = fs::read_to_string("assets/studio.rc").unwrap();
            fs::write(&resource, template.replace("VICE_VERSION_NUM", &numeric)
                .replace("VICE_VERSION_TEXT", &format!("{version:?}"))
                .replace("VICE_VERSION_FLAGS", flags)).unwrap();
            let status = std::process::Command::new(rc)
                .arg("/nologo")
                .arg("/fo")
                .arg(&out)
                .arg(&resource)
                .status()
                .expect("run Windows resource compiler");
            assert!(status.success(), "compile VIce icon resource");
            println!("cargo:rustc-link-arg-bin=vice-studio={}", out.display());
        }
    }
}
