#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod appearance;
mod armory;
mod cards;
mod catalog;
mod character;
mod checklist;
mod collectibles;
mod compendium;
mod completion;
mod completion_progress;
mod contacts;
mod crash_note;
mod discovery_compendium;
mod fencing;
mod fitness;
mod funds;
mod garage;
#[cfg(windows)]
mod github_release;
mod hoops;
mod import_picker;
mod kenton;
mod map_reveal;
mod model_view;
mod ocean;
mod package;
mod paint_palette;
#[cfg(windows)]
#[path = "pc_port.rs"]
mod pc_port;
mod phone_customization;
mod privacy;
mod respray_catalog;
mod return_check;
mod robberies;
mod save;
mod seen_in_game;
mod save_browser;
#[cfg(test)]
mod rehearsal_tests;
#[cfg(windows)]
mod self_update;
mod session;
mod stats;
mod story_tracker;
mod studio_ui;
mod stunts;
mod tattoos;
mod transfer;
mod upload_inventory;
mod upload_zip;
mod vehicle_compendium;
mod wardrobe;
mod world;
mod xbox_asav;
mod xbox_backup;
#[cfg(windows)]
mod xbox_cloud;
#[cfg(windows)]
mod xbox_cloud_bridge;
#[cfg(windows)]
mod xbox_link;
#[cfg(windows)]
mod xbox_upload;
mod xbox_backup_ui;
#[cfg(windows)]
mod xbox_conversion;

fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--mascot-copy")) {
        match wardrobe::mascot_export::run(args.collect()) {
            Ok(summary) => println!("{summary}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(self_update::VERSION_ARG)) {
        println!("{}", self_update::version_line());
        return Ok(());
    }
    crash_note::install();
    let icon = image::load_from_memory(include_bytes!("../assets/art/app-icon.png"))
        .expect("bundled window icon")
        .into_rgba8();
    let (width, height) = icon.dimensions();
    let width_hint = 1280.;
    #[cfg(feature = "ui-capture")]
    let width_hint = std::env::var("VICE_STUDIO_PREVIEW_WIDTH")
        .ok()
        .and_then(|width| width.parse::<f32>().ok())
        .map_or(width_hint, |width| width.clamp(640., 1600.));
    let height_hint = 820.;
    #[cfg(feature = "ui-capture")]
    let height_hint = std::env::var("VICE_STUDIO_PREVIEW_HEIGHT")
        .ok()
        .and_then(|height| height.parse::<f32>().ok())
        .map_or(height_hint, |height| height.clamp(500., 1200.));
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("VIce Studio")
        .with_icon(eframe::egui::IconData {
            rgba: icon.into_raw(),
            width,
            height,
        })
        .with_inner_size([width_hint, height_hint])
        .with_min_inner_size([640.0, 500.0]);
    #[cfg(feature = "ui-capture")]
    let viewport = if std::env::var_os("VICE_STUDIO_SCREENSHOT").is_some() || std::env::var_os("VICE_INTRO_FRAMES")
        .is_some_and(|p| std::path::Path::new(&p).is_dir())
    {
        viewport
            .with_position([-12000., -12000.])
            .with_active(false)
    } else {
        viewport
    };
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "VIce Studio",
        options,
        Box::new(|cc| Ok(Box::new(app::Studio::new(cc)))),
    )
    .inspect_err(|e| crash_note::window_failed(&e.to_string()))
}

#[path = "draft_composer.rs"]
mod draft_composer;
