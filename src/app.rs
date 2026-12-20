use crate::studio_ui::{
    self, AMBER, BG, EDGE, ICE, Icon, MUTED, PANEL, PINK, RAIL, WHITE, display, dollars,
};
use crate::{
    appearance::AppearancePanel,
    armory::{ArmoryPanel, pockets::PocketsPanel},
    catalog,
    character::CharacterPanel,
    completion::CompletionPanel,
    garage::GaragePanel,
    session::{Draft, Source},
    stats::StatsPanel,
    transfer::TransferPanel,
    wardrobe::WardrobePanel,
    world::WorldPanel,
};
use chrono::{Local, TimeZone};
use eframe::egui::{
    self, Align, Color32 as C, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, pos2,
    vec2,
};
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "ui_flow_tests.rs"]
mod ui_flow_tests;

const SCREENSHOT: &[u8] = include_bytes!("../assets/art/vice-city-night.jpg");
const LUCIA: &[u8] = include_bytes!("../assets/art/lucia-screenshot.jpg");
const JASON: &[u8] = include_bytes!("../assets/art/jason-screenshot.jpg");
const BUILD_LABEL: &str = concat!("v", env!("CARGO_PKG_VERSION"));
#[path = "studio_home.rs"]
mod home;
#[path = "motel_intro.rs"]
mod intro;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Overview,
    Character,
    Wardrobe,
    Appearance,
    Pockets,
    Garage,
    Armory,
    Stats,
    World,
    Completion,
    SaveData,
    Catalogue,
    Transfer,
    XboxBackups,
    Settings,
}
impl Page {
    const ALL: [Self; 15] = [
        Self::Overview,
        Self::Character,
        Self::Wardrobe,
        Self::Appearance,
        Self::Garage,
        Self::Armory,
        Self::Pockets,
        Self::Stats,
        Self::World,
        Self::Completion,
        Self::SaveData,
        Self::Catalogue,
        Self::Transfer,
        Self::XboxBackups,
        Self::Settings,
    ];
    const PINNED: [Self; 5] = [
        Self::Overview, Self::Garage, Self::Appearance, Self::Wardrobe, Self::Armory,
    ];
    const GROUPS: [(&'static str, Icon, &'static [Self]); 2] = [
        ("More editors", Icon::Grid, &[
            Self::Character, Self::Pockets, Self::Stats, Self::World, Self::Completion,
        ]),
        ("Save tools", Icon::Folder, &[
            Self::Catalogue, Self::Transfer, Self::XboxBackups, Self::SaveData,
        ]),
    ];
    const HOME: [Self; 4] = [
        Self::Overview, Self::Catalogue, Self::Transfer, Self::XboxBackups,
    ];

    fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Grid,
            Self::Garage => Icon::Car,
            Self::Wardrobe => Icon::Shirt,
            Self::Appearance => Icon::Sparkle,
            Self::Armory => Icon::Target,
            Self::Pockets => Icon::Bag,
            Self::Character => Icon::Person,
            Self::Stats => Icon::Bars,
            Self::World => Icon::Globe,
            Self::Completion => Icon::Checks,
            Self::SaveData => Icon::File,
            Self::Catalogue => Icon::Library,
            Self::Transfer => Icon::Transfer,
            Self::XboxBackups => Icon::Library,
            Self::Settings => Icon::Folder,
        }
    }

    // Search the terms players use, including features nested behind a tab.
    fn guide(self) -> (&'static str, &'static str) {
        match self {
            Self::Overview => ("Choose a portrait to edit cash. Shared funds cover the bank and family savings.", "money wallet buckme stash deposit"),
            Self::Appearance => ("For a face swap, open Character looks and choose Lucia or Jason. Use Presets for Mandy or Kodak. Test on a spare manual slot.", "npc swap looks hairstyle hair color beard barber makeup grooming mandy kodak salon"),
            Self::Wardrobe => ("Pick a character and an outfit slot. Replace a piece or start from a preset, then apply the outfit to your draft.", "npc garments pants jacket shoes costumes clothes armor vest armour duke dook boobie mascot"),
            Self::Garage => ("Choose your car, then Paint & tint, Parts & wheels or Plate & upgrades.", "respray color colour finish paint tint windows wheels rims livery engine transmission upgrades replace tracker glass"),
            Self::Character => ("Choose a character. Training changes ability limits. Profile & relationship controls their relationship and criminal profile.", "honor strength stamina focus cardio skills"),
            Self::Pockets => ("Select Lucia or Jason, adjust the quantities of their supplies, then apply the changes.", "snacks consumables inventory"),
            Self::Armory => ("Pick an owned item. Open Finishes to change one material or color at a time.", "armory loadout ammo materials colors attachments coating metal finish camo"),
            Self::Stats => ("Search by name, filter by owner and select a result. Check its limit before applying a new value.", "search statistics counters totals"),
            Self::World => ("Change the time or health here. Open the map controls to reveal explored regions.", "time clock fog health map armor"),
            Self::Completion => ("Choose a category to see related goals. For the 1010 car post, open Activities and then Missed events.", "stunts 1010 grotti cheats radio phone contacts cards bank robbery robberies hoops gym meditation kenton treasures compendium collectibles fencing collab"),
            Self::Catalogue => ("Browse reference items here. Open the matching editor to make changes to a save.", "photos images hair clothes cars items"),
            Self::Transfer => ("Export the edited ZIP first. The return guide walks you through GarlicTransfer and checks the other slots before upload.", "garlictransfer garlic saves encrypt decrypt upload download ps5 console return"),
            Self::XboxBackups => ("Open Local story conversion to choose a PC port ZIP. Export one slot, edit it and rebuild a separate copy.", "convert conversion asav series restore backup PC port VIctory zip manual recovery"),
            Self::SaveData => ("Pick a section, then expand a field to inspect the original and current values. Only edit values you understand.", "inspector raw advanced fields"),
            Self::Settings => ("Choose a private saves folder. Originals, backups and edited copies stay separate.", "paths folders library directory"),
        }
    }

    fn matches(self, terms: &[String]) -> bool {
        let (tip, aliases) = self.guide();
        let words = format!("{} {} {tip} {aliases}", self.name(), self.description()).to_lowercase();
        terms.iter().all(|word| words.contains(word))
    }

    fn description(self) -> &'static str {
        match self {
            Self::Overview => "Active save, wallets and shared balances",
            Self::Garage => "Parked vehicles, parts, plates and special builds",
            Self::Wardrobe => "Saved outfits, clothing and mission presets",
            Self::Appearance => "NPC looks, hair, cosmetics and tattoos",
            Self::Armory => "Weapons, ammunition, finishes and parts",
            Self::Pockets => "Carried supplies and consumables",
            Self::Character => "Physique, training and bar capacities",
            Self::Stats => "Search story and character statistics",
            Self::World => "Clock, armour, health and map exploration",
            Self::Completion => "Cheats, activities, radio and contacts",
            Self::SaveData => "Browse sections and inspect edited values",
            Self::Catalogue => "Browse vehicles, outfits, weapons and other items",
            Self::Transfer => "Prepare an edited slot for your console",
            Self::Settings => "Manage saves, originals, backups and console returns",
            Self::XboxBackups => "Edit PC saves and prepare Xbox transfers",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Character => "Character",
            Self::Wardrobe => "Wardrobe",
            Self::Appearance => "Appearance",
            Self::Pockets => "Pockets",
            Self::Garage => "Garage",
            Self::Armory => "Weaponsmith",
            Self::Stats => "Stats",
            Self::World => "World",
            Self::Completion => "Completion",
            Self::SaveData => "Save data",
            Self::Catalogue => "Item catalogue",
            Self::Transfer => "PS5 transfer",
            Self::XboxBackups => "PC & Xbox saves",
            Self::Settings => "Settings",
        }
    }
}
#[derive(Clone, Copy)]
enum Example {
    Wallet,
    Character,
    Wardrobe,
    Appearance,
    Pockets,
    Garage,
    Armory,
    Stats,
    World,
    Completion,
    SaveData,
    Set,
}
impl Example {
    fn source(self) -> Result<Source, String> {
        #[cfg(feature = "ui-capture")]
        if matches!(self,Self::Garage) && matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Restore layers"|"Replacement finish" | "Save history")){
            return Source::sample("Firebug sample",&crate::garage::restore_sample());
        }
        #[cfg(feature = "ui-capture")]
        if matches!(self, Self::Garage) && matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Tuned film"|"Fitted look")) {
            return Source::sample("Tuned Dominator", &crate::garage::tuned_film_sample());
        }
        #[cfg(feature = "ui-capture")]
        if matches!(self, Self::Garage) && matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Pane experiment"|"Compact trial"|"Compact look")) {
            return Source::sample("Dominator sample", &crate::garage::compact_trial_sample());
        }
        #[cfg(feature = "ui-capture")]
        if matches!(self, Self::Garage) && std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("RSX shades") {
            return Source::sample("RSX sample", &crate::garage::rsx_mix_sample());
        }
        #[cfg(feature = "ui-capture")]
        if matches!(self, Self::Garage) && std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Profile setup") {
            return Source::sample("Penumbra sample", &crate::garage::profile_sample());
        }
        let (name, bytes): (&str, &[u8]) = match self {
            Self::Wallet => (
                "Wallet sample",
                include_bytes!("../fixtures/studio-wallet.jsav"),
            ),
            Self::Character => (
                "Character sample",
                include_bytes!("../fixtures/character-story.jsav"),
            ),
            Self::Appearance => (
                "Appearance sample",
                include_bytes!("../fixtures/appearance-story.jsav"),
            ),
            Self::Pockets => (
                "Pockets sample",
                include_bytes!("../fixtures/armory-story.jsav"),
            ),
            Self::Wardrobe => (
                "Wardrobe sample",
                include_bytes!("../fixtures/wardrobe-story.jsav"),
            ),
            Self::Garage => (
                "Garage sample",
                include_bytes!("../fixtures/garage-story.jsav"),
            ),
            Self::Armory => (
                "Armory sample",
                include_bytes!("../fixtures/armory-story.jsav"),
            ),
            Self::Stats => (
                "Stats sample",
                include_bytes!("../fixtures/stats-story.jsav"),
            ),
            Self::World => (
                "World sample",
                include_bytes!("../fixtures/world-story.jsav"),
            ),
            Self::Completion => (
                "Completion sample",
                include_bytes!("../fixtures/completion-story.jsav"),
            ),
            Self::SaveData => (
                "Save data sample",
                include_bytes!("../fixtures/world-story.jsav"),
            ),
            Self::Set => (
                "Two-slot outfit sample",
                include_bytes!("../fixtures/two-slot-outfits.zip"),
            ),
        };
        Source::sample(name, bytes)
    }
}
enum Action {
    Open(PathBuf),
    Picked(Box<Source>, usize),
    Shortcut(Box<Source>, usize, Page),
    Sample(Example),
    SelectSlot,
    Close,
}

pub struct Studio {
    page: Page,
    source: Option<Source>,
    draft: Option<Draft>,
    pending_source: Option<Source>,
    imports: Option<crate::import_picker::Picker>,
    picking: bool,
    slot_query: String,
    confirm: Option<Action>,
    status: String,
    error: Option<String>,
    wardrobe: WardrobePanel,
    appearance: AppearancePanel,
    pockets: PocketsPanel,
    garage: GaragePanel,
    armory: ArmoryPanel,
    character: CharacterPanel,
    stats: StatsPanel,
    world: WorldPanel,
    completion: CompletionPanel,
    browser: crate::save_browser::Browser,
    funds: crate::funds::Panel,
    transfer: TransferPanel,
    xbox_backups: crate::xbox_backup_ui::Panel,
    cash: String,
    who: String,
    balances: Vec<(String, i64)>,
    category: String,
    query: String,
    gallery_page: usize,
    photos_only: bool,
    gallery_owner: &'static str,
    detail: Option<usize>,
    credits: bool,
    allow_close: bool,
    document_view: u64,
    command_open: bool,
    command_focus: bool,
    command_query: String,
    command_index: usize,
    icons_only: bool,
    guide_open: bool,
    home: home::Home,
    intro: intro::Intro,
}
impl Studio {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_with_arg(cc, std::env::args_os().nth(1))
    }
    fn new_with_arg(cc: &eframe::CreationContext<'_>, initial: Option<std::ffi::OsString>) -> Self {
        let ctx = &cc.egui_ctx;
        studio_ui::configure(ctx);
        let mut app = Self {
            page: Page::Overview,
            source: None,
            draft: None,
            pending_source: None,
            imports: None,
            picking: false,
            slot_query: String::new(),
            confirm: None,
            status: "No save open".into(),
            error: None,
            wardrobe: WardrobePanel::default(),
            appearance: AppearancePanel::default(),
            pockets: PocketsPanel::default(),
            garage: GaragePanel::default(),
            character: CharacterPanel::default(),
            stats: StatsPanel::default(),
            world: WorldPanel::default(),
            completion: CompletionPanel::default(),
            browser: Default::default(),
            funds: Default::default(),
            transfer: TransferPanel::default(),
            xbox_backups: Default::default(),
            armory: ArmoryPanel::default(),
            cash: String::new(),
            who: "lucia".into(),
            balances: vec![],
            category: "Vehicles".into(),
            query: String::new(),
            gallery_page: 0,
            photos_only: false,
            gallery_owner: "",
            detail: None,
            credits: false,
            allow_close: false,
            document_view: 0,
            command_open: false,
            command_focus: false,
            command_query: String::new(),
            command_index: 0,
            icons_only: false,
            guide_open: false,
            home: home::Home::default(),
            intro: intro::Intro::new(initial.is_none(), home::saved_steady()),
        };
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() == Ok("Sample library") {
            let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/smoke/048/decryptedPS5saves/two-slot-outfits.zip");
            app.transfer.use_test_archive(&sample);
        }
        if let Some(arg) = initial {
            match arg.to_str() {
                Some("--catalogue") => app.page = Page::Catalogue,
                Some("--sample-appearance") => app.run_action(Action::Sample(Example::Appearance)),
                Some("--sample-wallet") => app.run_action(Action::Sample(Example::Wallet)),
                Some("--sample-wardrobe") => app.run_action(Action::Sample(Example::Wardrobe)),
                Some("--sample-mascot") => {
                    app.run_action(Action::Sample(Example::Wardrobe));
                    app.wardrobe.focus_mascot();
                }
                Some("--sample-armory") => app.run_action(Action::Sample(Example::Armory)),
                Some("--sample-completion") => app.run_action(Action::Sample(Example::Completion)),
                Some("--sample-world") => app.run_action(Action::Sample(Example::World)),
                Some("--sample-stats") => app.run_action(Action::Sample(Example::Stats)),
                Some("--sample-garage") => app.run_action(Action::Sample(Example::Garage)),
                Some("--sample-set") => app.run_action(Action::Sample(Example::Set)),
                _ => app.run_action(Action::Open(arg.into())),
            }
        }
        #[cfg(feature = "ui-capture")]
        if app.draft.is_some() {
            match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
                Ok("Wheel palette" | "Cabin preset" | "Cabin preview" | "Wheel finish" | "Rim studio" | "Rim preview") => app.page = Page::Garage,
                Ok("Film shop" | "Film review" | "Film setup" | "Glass mix" | "RSX shades" | "Mix repair" | "Glass profile" | "Profile setup" | "Pane sources" | "Layer studio") => app.page = Page::Garage,
                Ok("Pane experiment"|"Compact trial"|"Compact look"|"Tuned film") => app.page = Page::Garage,
                Ok("Save history") => {
                    app.page = Page::Garage;
                    if std::env::var("VICE_PREVIEW_GLASS_HISTORY").as_deref()==Ok("original")
                        && let Some(draft)=&mut app.draft
                        && crate::garage::preview_added_film(&mut draft.save).is_ok()
                    { draft.changed(); }
                    if let Some(draft) = &mut app.draft
                        && app.source.as_ref().is_some_and(|s|s.sample && s.name=="Firebug sample")
                    {
                        draft.save=crate::garage::firebug_sample();
                        draft.changed();
                    }
                }
                Ok("Body shop" | "Body review" | "Basic shop" | "Restore paint" | "Paint links" | "Restore layers" | "Replacement finish") => app.page = Page::Garage,
                Ok("Fitted look" | "Paint studio" | "Studio finish" | "Studio glass" | "Studio review" | "Studio repair" | "Paint repair") => app.page = Page::Garage,
                Ok("Factory sets") => app.page = Page::Garage,
                Ok("Garage" | "Stored vehicles") => app.page = Page::Garage,
                Ok(page @ ("Garage parts" | "Garage wheels" | "Garage brakes" | "Garage tires" | "Stitching" | "Caliper finishes" | "Spoiler finishes" | "Bumper finishes" | "Liveries" | "Emerus wraps" | "Headlights" | "Rear tint" | "Door finishes" | "Cabin finishes" | "Roof colors")) => {
                    app.page = Page::Garage;
                    app.garage.preview_parts(page != "Garage parts");
                }
                Ok("Armory" | "Weaponsmith finishes") => {
                    app.page = Page::Armory;
                    if let Some(draft) = &mut app.draft
                        && app.source.as_ref().is_some_and(|source| source.sample)
                    {
                        app.armory.preview_loadout(&mut draft.save);
                    }
                }
                Ok("Completion") => app.page = Page::Completion,
                Ok("Focus") => {
                    app.page = Page::Garage;
                    studio_ui::set_focus_mode(&cc.egui_ctx,true);
                }
                Ok("Settings") => app.page = Page::Settings,
                Ok("Character") => app.page = Page::Character,
                Ok("Pockets") => app.page = Page::Pockets,
                Ok("World") => app.page = Page::World,
                Ok("Save data") => app.page = Page::SaveData,
                Ok("Stats") => app.page = Page::Stats,
                Ok("Overview") => app.page = Page::Overview,
                Ok("Wardrobe" | "Wardrobe catalogue") => app.page = Page::Wardrobe,
                Ok("Wardrobe NPC") => {
                    app.page = Page::Wardrobe;
                    app.wardrobe.preview_npc_closet();
                }
                Ok(name @ ("Streetwear" | "Mall Rats")) => {
                    app.page = Page::Wardrobe;
                    app.wardrobe.preview_streetwear(name == "Mall Rats");
                }
                Ok("PS5 transfer") => app.page = Page::Transfer,
                Ok("Xbox backups") => app.page = Page::XboxBackups,
                Ok("Item catalogue") => app.page = Page::Catalogue,
                Ok("Salon") => {
                    app.page = Page::Catalogue;
                    app.category = "Hair".into();
                    app.photos_only = true;
                }
                Ok("Clothes") => {
                    app.page = Page::Catalogue;
                    app.category = "Clothing".into();
                    app.photos_only = true;
                }
                Ok("Paint" | "New colors" | "Paint channels" | "Rim colors" | "Trim library" | "Trim preview" | "Cabin colors" | "Finishes" | "Matched paint" | "Tint" | "Tint presets" | "Manufacturer" | "Respray colors" | "Respray finish" | "Glass recovery" | "Paint library" | "Garage donors" | "Glass library" | "Glass donors") => app.page = Page::Garage,
                Ok(name @ ("Kodak" | "Mandy")) => {
                    app.page = Page::Appearance;
                    app.appearance.open_preset(name=="Kodak");
                }
                Ok("Looks") => {
                    app.page = Page::Appearance;
                    app.appearance.preview_looks();
                }
                _ => {}
            }
        }
        app
    }
    fn request(&mut self, action: Action) {
        if self.unsaved() {
            self.confirm = Some(action);
        } else {
            self.run_action(action);
        }
    }
    fn run_action(&mut self, action: Action) {
        let destination = match &action {
            Action::Shortcut(_,_,page) => Some(*page),
            _ => None,
        };
        let result = match action {
            Action::Open(path) => Source::open(&path),
            Action::Picked(source, slot) | Action::Shortcut(source,slot,_) => {
                match Draft::load(&source, slot) {
                    Ok(draft) => {
                        self.source = Some(*source);
                        self.use_draft(draft);
                        if let Some(page)=destination { self.go_to(page); }
                    }
                    Err(e) => self.error = Some(e),
                }
                return;
            }
            Action::Sample(which) => which.source(),
            Action::SelectSlot => {
                self.slot_query.clear();
                self.picking = true;
                return;
            }
            Action::Close => return,
        };
        match result {
            Err(e) => self.error = Some(e),
            Ok(src) if src.package.slots.len() > 1 => {
                self.pending_source = Some(src);
                self.slot_query.clear();
                self.picking = true;
            }
            Ok(src) => match Draft::load(&src, 0) {
                Ok(draft) => {
                    self.source = Some(src);
                    self.use_draft(draft);
                }
                Err(e) => self.error = Some(e),
            },
        }
    }
    fn use_draft(&mut self, draft: Draft) {
        self.home.clear_scan();
        self.document_view += 1;
        self.transfer.clear_export();
        self.draft = Some(draft);
        self.picking = false;
        self.armory = ArmoryPanel::default();
        self.wardrobe = WardrobePanel::default();
        self.appearance = AppearancePanel::default();
        self.pockets = PocketsPanel::default();
        self.garage = GaragePanel::default();
        self.character = CharacterPanel::default();
        self.stats = StatsPanel::default();
        self.world = WorldPanel::default();
        self.completion = CompletionPanel::default();
        self.browser = Default::default();
        self.funds = Default::default();
        self.page = match self
            .source
            .as_ref()
            .filter(|s| s.sample)
            .map(|s| s.name.as_str())
        {
            Some("Appearance sample") => Page::Appearance,
            Some("Pockets sample") => Page::Pockets,
            Some("Wardrobe sample") => Page::Wardrobe,
            Some("Garage sample") => Page::Garage,
            Some("Character sample") => Page::Character,
            Some("Armory sample") => Page::Armory,
            Some("Stats sample") => Page::Stats,
            Some("Save data sample") => Page::SaveData,
            Some("Completion sample") => Page::Completion,
            Some("World sample") => Page::World,
            _ => Page::Overview,
        };
        self.sync_wallet();
        self.status = "Original loaded".into();
    }
    fn sync_wallet(&mut self) {
        self.balances = self
            .draft
            .as_ref()
            .map(|d| d.save.wallets())
            .unwrap_or_default();
        let selected = self
            .balances
            .iter()
            .find(|(o, _)| *o == self.who)
            .or_else(|| self.balances.first());
        self.cash = selected.map(|(_, v)| v.to_string()).unwrap_or_default();
        if let Some((o, _)) = selected {
            self.who = o.clone();
        }
    }

    fn pending(&self) -> Option<&'static str> {
        if self.appearance.has_pending() {
            return Some("Appearance");
        }
        if self.pockets.has_pending() {
            return Some("Pockets");
        }
        if self.wardrobe.has_pending() {
            return Some("Wardrobe");
        }
        if self.garage.has_pending() {
            return Some("Garage");
        }
        if self.character.has_pending() {
            return Some("Character");
        }
        if self.armory.has_pending() {
            return Some("Armory");
        }
        if self.stats.has_pending() {
            return Some("Stats");
        }
        if self.browser.has_pending() {
            return Some("Save data");
        }
        if self.world.has_pending() {
            return Some("World");
        }
        if self
            .balances
            .iter()
            .find(|(o, _)| o == &self.who)
            .is_some_and(|(_, v)| self.cash.trim().parse::<i64>() != Ok(*v))
        {
            return Some("Wallet");
        }
        if self.funds.has_pending() {
            return Some("Shared balances");
        }
        None
    }
    fn unsaved(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.needs_export) || self.pending().is_some()
    }
    fn open_dialog(&mut self) {
        if let Some(paths) = self
            .transfer
            .open_dialog()
            .set_title("Select GTA VI story files or decrypted ZIPs")
            .pick_files()
        {
            self.imports = Some(crate::import_picker::Picker::start(paths));
        }
    }
    fn export(&mut self, selected_only: bool) {
        if let Some(panel) = self.pending() {
            self.error = Some(format!(
                "Finish the pending edit in {panel} before exporting."
            ));
            return;
        }
        let (Some(src), Some(d)) = (&self.source, &self.draft) else {
            return;
        };
        let name = if selected_only {
            format!("{}-edited-{}.zip", src.package.slots[d.slot].name,chrono::Local::now().format("%Y%m%d-%H%M%S"))
        } else if src.package.is_zip() {
            format!(
                "{}-edited.zip",
                Path::new(&src.name)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
            )
        } else {
            format!("{}.edited", src.package.slots[d.slot].name)
        };
        if let Some(path) = self
            .transfer
            .edit_dialog()
            .set_title("Export to a new file")
            .set_file_name(&name)
            .save_file()
        {
            self.export_to(selected_only, path);
        }
    }
    fn export_to(&mut self, selected_only: bool, path: PathBuf) {
        if let Some(panel) = self.pending() {
            self.error = Some(format!(
                "Finish the pending edit in {panel} before exporting."
            ));
            return;
        }
        let (Some(src), Some(d)) = (&self.source, &mut self.draft) else {
            return;
        };
        let result = if selected_only {
            src.package
                .export_selected_workspace(d.slot, &d.save.bytes(), &path)
        } else {
            d.export(src, path.clone())
        };
        match result {
            Ok(()) => {
                d.needs_export = false;
                let label = if src.sample {
                    "Synthetic export · local test only"
                } else {
                    "Verified export"
                };
                self.status = label.into();
                if src.sample {
                    self.transfer.clear_export();
                } else {
                    self.transfer.set_export(path);
                    if selected_only && self.transfer.has_return_workspace() {
                        self.page = Page::Transfer;
                    }
                }
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn go_to(&mut self, page: Page) {
        if self.page != page {
            if let Some(panel) = self.pending() {
                self.error = Some(format!(
                    "Apply or discard your pending edit in {panel} before switching pages."
                ));
            } else {
                self.page = page;
            }
        }
    }

    fn rail_row(&mut self, ui: &mut egui::Ui, page: Page) {
        let title = if page == Page::Overview && self.draft.is_none() {
            "Home"
        } else {
            page.name()
        };
        let selected = self.page == page;
        let row = if self.icons_only {
            let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
            if selected || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(r, 9, C::from_rgb(50, 46, 73));
            }
            studio_ui::icon(ui.painter(), r.center(), page.icon(), if selected { studio_ui::SKY } else { MUTED });
            response.on_hover_text(title)
        } else {
            studio_ui::nav_row(ui, title, page.icon(), selected)
        };
        if row.clicked() { self.go_to(page); }
    }

    fn rail(&mut self, ctx: &egui::Context) {
        if ctx.screen_rect().width() < 790. { return; }
        let loaded = self.draft.is_some();
        egui::SidePanel::left("studio-rail")
            .exact_width(if self.icons_only { 76. } else if ctx.screen_rect().width() < 985. { 171. } else { 194. })
            .resizable(false)
            .frame(Frame::NONE.fill(RAIL).inner_margin(Margin::symmetric(13, 15)))
            .show(ctx, |ui| {
                if self.icons_only {
                    if let Some(texture)=self.home.mark(ctx){
                        ui.vertical_centered(|ui|{ui.image((texture.id(),vec2(36.,36.)));});
                    }
                }else{
                    let (logo,_)=ui.allocate_exact_size(vec2(ui.available_width(),42.),Sense::hover());
                    self.wordmark(ui,logo);
                }
                ui.add_space(14.);
                let height = (ui.available_height() - if self.icons_only { 108. } else { 85. }).max(45.);
                studio_ui::vice_scroll(ui, egui::ScrollArea::vertical()
                    .id_salt(("studio-navigation", loaded, self.icons_only))
                    .max_height(height).auto_shrink([false, false]), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    if !loaded {
                        for page in Page::HOME { self.rail_row(ui, page); }
                    } else {
                        let compact = ctx.screen_rect().height() < 750.;
                        ui.spacing_mut().item_spacing.y = if compact { 1. } else { 3. };
                        for page in Page::PINNED { self.rail_row(ui, page); }
                        for (title, _, pages) in Page::GROUPS {
                            ui.add_space(if compact { 4. } else { 9. });
                            if self.icons_only {
                                ui.separator();
                            } else {
                                ui.horizontal(|ui| {
                                    ui.add_space(5.);
                                    ui.label(RichText::new(title.to_uppercase()).size(11.).color(ICE).strong());
                                });
                            }
                            for &page in pages { self.rail_row(ui, page); }
                        }
                    }
                });
                ui.separator();
                self.rail_row(ui, Page::Settings);
                let mut credits = |ui: &mut egui::Ui| {
                    if ui.link("Credits").clicked() { self.credits = true; }
                };
                let version = |ui: &mut egui::Ui| {
                    ui.label(RichText::new(BUILD_LABEL).font(FontId::monospace(11.)).color(ICE))
                        .on_hover_text("VIce Studio by Loomirr");
                };
                if self.icons_only {
                    ui.vertical_centered(|ui| { credits(ui); version(ui); });
                } else {
                    ui.horizontal(|ui| {
                        credits(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), version);
                    });
                }
            });
    }

    fn open_commands(&mut self) {
        self.command_open = true;
        self.command_focus = true;
        self.command_query.clear();
        self.command_index = 0;
    }

    fn open_search_result(&mut self, page: Page) {
        self.go_to(page);
        if self.page != page || self.pending().is_some() || self.draft.is_none() { return; }
        let query = self.command_query.to_lowercase();
        if page == Page::Appearance {
            if query.contains("kodak") || query.contains("mandy") {
                self.appearance.open_preset(query.contains("kodak"));
            } else if query.contains("npc") || query.contains("swap") {
                self.appearance.open_looks(query.contains("jason"));
            }
        } else if page == Page::Completion {
            self.completion.find_category(&query);
        }
    }

    fn command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_open {
            return;
        }
        let mut target = None;
        let mut open_file = false;
        let modal = egui::Modal::new("studio-command-palette".into()).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 58.).clamp(250., 482.));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(24., 24.), Sense::hover());
                studio_ui::icon(ui.painter(), rect.center(), Icon::Search, ICE);
                ui.label(RichText::new("Quick actions").font(display(21.)));
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.command_query)
                    .hint_text("Find a tool, e.g. window tint, NPC swap, 1010…")
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.command_focus) {
                field.request_focus();
            }
            if field.changed() {
                self.command_index = 0;
            }
            let terms: Vec<_> = self
                .command_query
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            let mut entries: Vec<_> = Page::ALL
                .into_iter()
                .filter(|page| page.matches(&terms))
                .map(Some)
                .collect();
            if terms
                .iter()
                .all(|term| "open save zip file import".contains(term.as_str()))
            {
                if terms.is_empty() {
                    entries.push(None);
                } else {
                    entries.insert(0, None);
                }
            }
            if entries.is_empty() {
                ui.weak("No matching editors or actions.");
                return;
            }
            let (up, down, enter) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::Enter),
                )
            });
            self.command_index = self.command_index.min(entries.len() - 1);
            if up {
                self.command_index = self.command_index.saturating_sub(1);
            }
            if down {
                self.command_index = (self.command_index + 1).min(entries.len() - 1);
            }
            egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 160.).clamp(115., 360.))
                .show(ui, |ui| {
                    for (index, entry) in entries.into_iter().enumerate() {
                        let (title, icon) = entry
                            .map(|p| (p.name(), p.icon()))
                            .unwrap_or(("Open save…", Icon::Folder));
                        let selected = index == self.command_index;
                        let action = studio_ui::nav_row(ui, title, icon, selected);
                        if selected && !terms.is_empty() && let Some(page) = entry {
                            ui.label(RichText::new(page.guide().0).color(MUTED).size(13.));
                        }
                        if selected && (up || down) {
                            action.scroll_to_me(None);
                        }
                        if action.clicked() || (selected && enter) {
                            match entry {
                                Some(page) => target = Some(page),
                                None => open_file = true,
                            }
                        }
                    }
                });
            ui.label(
                RichText::new("↑ ↓  Navigate       Enter  Open       Esc  Close")
                    .size(12.)
                    .color(MUTED),
            );
        });
        if modal.should_close() || target.is_some() || open_file {
            self.command_open = false;
        }
        if let Some(page) = target {
            self.open_search_result(page);
        }
        if open_file {
            self.open_dialog();
        }
    }

    fn ocean_header_available(&self, ctx: &egui::Context) -> bool {
        self.draft.is_some()
            && ctx.screen_rect().width() >= 900.
            && ctx.screen_rect().height() >= 540.
    }
    fn ocean_page(&self, ctx: &egui::Context) -> bool {
        self.ocean_header_available(ctx) && matches!(self.page, Page::Garage | Page::Wardrobe)
    }

    fn ocean_header(&mut self, ctx: &egui::Context) {
        use crate::ocean::NIGHT;
        let wide = ctx.screen_rect().width() >= 1160.;
        let gap = (ctx.screen_rect().width() * 0.029).clamp(15., 48.) as i8;
        egui::TopBottomPanel::top("ocean-brand")
            .frame(
                Frame::NONE
                    .fill(NIGHT)
                    .inner_margin(Margin::symmetric(gap, 6)),
            )
            .show(ctx, |ui| {
                ui.set_height(46.);
                ui.horizontal_centered(|ui| {
                    let (logo, home) = ui.allocate_exact_size(
                        vec2(if wide { 156. } else { 122. }, 44.),
                        Sense::click(),
                    );
                    self.wordmark(ui, logo);
                    if home.on_hover_text("Back to overview").clicked() {
                        self.go_to(Page::Overview);
                    }
                    let pages: &[Page] = if wide {
                        &Page::PINNED
                    } else {
                        &[Page::Overview, Page::Garage, Page::Wardrobe]
                    };
                    ui.add_space(
                        (ui.available_width() * 0.5 - if wide { 323. } else { 230. }).max(0.),
                    );
                    ui.spacing_mut().item_spacing.x = if wide { 18. } else { 10. };
                    for &page in pages {
                        let active = self.page == page;
                        let response = ui.add(
                            egui::Button::new(
                                RichText::new(page.name())
                                    .font(display(15.))
                                    .color(if active { studio_ui::SKY } else { MUTED }),
                            )
                            .frame(false),
                        );
                        if active || response.hovered() {
                            ui.painter().add(studio_ui::gradient_box(
                                Rect::from_center_size(
                                    pos2(response.rect.center().x, logo.bottom() + 5.),
                                    vec2(response.rect.width() - 15., if active { 3. } else { 1. }),
                                ),
                                0.,
                            ));
                        }
                        if response.clicked() {
                            self.go_to(page);
                        }
                    }
                    ui.menu_button("More", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(ctx.screen_rect().height() - 100.)
                            .show(ui, |ui| {
                                for page in Page::ALL {
                                    if !pages.contains(&page)
                                        && ui
                                            .selectable_label(self.page == page, page.name())
                                            .clicked()
                                    {
                                        self.go_to(page);
                                        ui.close_menu();
                                    }
                                }
                            });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(icon) = self.home.mark(ctx) {
                            let badge = ui.add(
                                egui::Image::new((icon.id(), vec2(38., 38.))).sense(Sense::click()),
                            );
                            if badge
                                .on_hover_text(format!("Credits · {BUILD_LABEL}"))
                                .clicked()
                            {
                                self.credits = true;
                            }
                        }
                        if ui
                            .button("Search")
                            .on_hover_text("Find tools   Ctrl K")
                            .clicked()
                        {
                            self.open_commands();
                        }
                        ui.menu_button("View", |ui| {
                            let mut focus = studio_ui::focus_mode(ctx);
                            if ui.checkbox(&mut focus, "Focus mode").changed() {
                                studio_ui::set_focus_mode(ctx, focus);
                            }
                            if ui.button("Quick guide").clicked() {
                                self.guide_open = true;
                                ui.close_menu();
                            }
                            if ui.button("Credits").clicked() {
                                self.credits = true;
                                ui.close_menu();
                            }
                            egui::gui_zoom::zoom_menu_buttons(ui);
                            ui.weak(BUILD_LABEL);
                        });
                    });
                });
            });
        egui::TopBottomPanel::top("ocean-save")
            .frame(
                Frame::NONE
                    .fill(NIGHT)
                    .inner_margin(Margin::symmetric(gap, 5)),
            )
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Open save…").clicked() {
                        self.open_dialog();
                    }
                    if self
                        .source
                        .as_ref()
                        .is_some_and(|s| s.package.slots.len() > 1)
                        && ui.button("Choose slot…").clicked()
                    {
                        self.request(Action::SelectSlot);
                    }
                    self.export_buttons(ui);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Some((src, draft)) = self.source.as_ref().zip(self.draft.as_ref()) {
                            let s = &src.package.slots[draft.slot];
                            let text = s.mission.as_deref().unwrap_or(if src.sample {
                                "Practice save"
                            } else {
                                "Story save"
                            });
                            let w = (ui.available_width() * 0.42).min(195.);
                            let (folder, _) =
                                ui.allocate_exact_size(vec2(21., 23.), Sense::hover());
                            studio_ui::icon(
                                ui.painter(),
                                folder.center(),
                                Icon::Folder,
                                studio_ui::SKY,
                            );
                            ui.allocate_ui(vec2(w, 28.), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text).font(display(15.)).color(WHITE),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(text);
                            });
                            self.status_label(ui);
                        }
                    });
                });
            });
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("bar")
            .frame(
                Frame::NONE
                    .fill(BG)
                    .stroke(Stroke::new(1., EDGE))
                    .inner_margin(Margin::symmetric(20, 9)),
            )
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if (self.draft.is_some() || self.page != Page::Overview) && primary(ui, "Open save…") {
                        self.open_dialog();
                    }
                    if self
                        .source
                        .as_ref()
                        .is_some_and(|s| s.package.slots.len() > 1)
                        && ui
                            .button(if ctx.screen_rect().width() < 600. {
                                "Slots…"
                            } else {
                                "Choose slot…"
                            })
                            .clicked()
                    {
                        self.request(Action::SelectSlot);
                    }
                    if ui
                        .button(if ctx.screen_rect().width() >= 940. {
                            "Find tools    Ctrl K"
                        } else {
                            "Search"
                        })
                        .on_hover_text("Quick actions (Ctrl+K)")
                        .clicked()
                    {
                        self.open_commands();
                    }
                    ui.menu_button("View", |ui| {
                        let mut focus = studio_ui::focus_mode(ctx);
                        if ui.checkbox(&mut focus, "Focus mode").on_hover_text("Hide list photos, decorative backgrounds and NPC portraits for this session. Item details keep their previews.").changed() {
                            studio_ui::set_focus_mode(ctx,focus);
                        }
                        if ui.button("Quick guide").clicked() {
                            self.guide_open = true;
                            ui.close_menu();
                        }
                        if ctx.screen_rect().width()>=790. {
                            ui.checkbox(&mut self.icons_only,"Compact icon sidebar");
                        }
                        ui.label(format!("Interface size   {:.0}%", ctx.zoom_factor() * 100.));
                        egui::gui_zoom::zoom_menu_buttons(ui);
                    });
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if ctx.screen_rect().width() < 790. {
                            egui::ComboBox::from_id_salt("compact-nav")
                                .selected_text(self.page.name())
                                .width((ui.available_width() - 22.).clamp(70., 138.))
                                .height((ctx.screen_rect().height() - 110.).clamp(100., 480.))
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for page in Page::ALL {
                                        if ui
                                            .selectable_label(self.page == page, page.name())
                                            .clicked()
                                        {
                                            self.go_to(page);
                                            ui.memory_mut(|memory| memory.close_popup());
                                        }
                                    }
                                    if ui.button("Credits").clicked() {
                                        self.credits = true;
                                        ui.memory_mut(|memory| memory.close_popup());
                                    }
                                    ui.label(RichText::new(BUILD_LABEL).small().color(ICE));
                                })
                                .response
                                .on_hover_text("Choose an editor");
                        } else {
                            let title=self.source.as_ref().zip(self.draft.as_ref()).and_then(|(src,d)|src.package.slots[d.slot].mission.as_deref()).unwrap_or(if self.page == Page::Overview { "Home" } else { self.page.name() });
                            if self.draft.is_none() && self.page == Page::Overview {
                                ui.add_space(6.);
                                ui.label(RichText::new("Home").font(display(18.)).color(WHITE));
                                if ui.available_width() > 200. {
                                    ui.colored_label(MUTED, "/");
                                    if ui.link("Getting started").clicked() { self.guide_open = true; }
                                }
                            } else if ui.available_width()>=270.{
                                ui.add_sized([ui.available_width().min(340.)-144.,30.],egui::Label::new(RichText::new(title).size(14.).strong()).truncate()).on_hover_text(title);
                            }
                        }
                        if ui.available_width() >= 52.
                            && let (Some(src), Some(draft)) = (&self.source, &self.draft)
                        {
                            let slot = &src.package.slots[draft.slot];
                            let summary = slot
                                .timestamp
                                .and_then(|t| Local.timestamp_opt(t, 0).single())
                                .map_or_else(
                                    || crate::privacy::slot(&slot.name).to_owned(),
                                    |time| format!("{}  ·  {}", crate::privacy::slot(&slot.name), time.format("%H:%M")),
                                );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("/   {summary}")).color(MUTED),
                                )
                                .truncate(),
                            )
                            .on_hover_text(summary);
                        }
                    });
                });
            });
    }
    fn bottom(&mut self, ctx: &egui::Context) {
        if self.draft.is_none() {
            return;
        }
        egui::TopBottomPanel::bottom("status")
            .frame(
                Frame::NONE
                    .fill(RAIL)
                    .stroke(Stroke::new(1., EDGE))
                    .inner_margin(Margin::symmetric(19, 8)),
            )
            .show(ctx, |ui| {
                if ui.available_width() < 505. {
                    self.status_label(ui);
                    ui.horizontal_wrapped(|ui| self.export_buttons(ui));
                } else {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.export_buttons(ui);
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                self.status_label(ui)
                            });
                        });
                    });
                }
            });
    }
    fn status_label(&self, ui: &mut egui::Ui) {
        let pending = self.pending();
        let dirty = self.draft.as_ref().is_some_and(|d| d.needs_export);
        let tint = if pending.is_some() {
            AMBER
        } else if dirty {
            PINK
        } else {
            ICE
        };
        let mut status = if let Some(panel) = pending {
            format!("{panel} · Apply or discard to continue")
        } else if dirty {
            "Edited draft · Export to save a copy".into()
        } else {
            self.status.clone()
        };
        if let (Some(src), Some(draft)) = (&self.source, &self.draft) {
            let slot = &src.package.slots[draft.slot];
            status.push_str(&format!("  ·  {}", crate::privacy::slot(&slot.name)));
            if let Some(t) = slot
                .timestamp
                .and_then(|t| Local.timestamp_opt(t, 0).single())
            {
                status.push_str(&format!("  {}", t.format("%H:%M")));
            }
        }
        ui.horizontal(|ui| {
            let rect = ui.allocate_exact_size(vec2(8., 10.), Sense::hover()).0;
            ui.painter().circle_filled(rect.center(), 3.5, tint);
            ui.add(egui::Label::new(RichText::new(&status).size(12.5).color(MUTED)).truncate())
                .on_hover_text(status);
        });
    }
    fn export_buttons(&mut self, ui: &mut egui::Ui) {
        let zipped = self.source.as_ref().is_some_and(|s| s.package.is_zip());
        let is_set = self
            .source
            .as_ref()
            .is_some_and(|s| s.package.slots.len() > 1);
        let (label, hint) = if zipped && self.source.as_ref().is_some_and(|s| !s.sample) {
            ("Export for PS5", "Save just this slot as a new ZIP for PS5 transfer. Nothing is uploaded.")
        } else if zipped {
            ("Export slot", "Save only the selected slot as a new ZIP.")
        } else {
            ("Export copy", "Save an edited copy in a new file.")
        };
        if ui
            .add_enabled(self.draft.is_some(), studio_ui::export_button(label))
            .on_hover_text(hint)
            .clicked()
        {
            self.export(zipped);
        }
        #[cfg(windows)]
        if self.source.as_ref().is_some_and(|s| s.xbox.is_some() && !s.sample)
            && ui.button("Prepare for Xbox…").clicked()
        {
            if let Some(panel) = self.pending() {
                self.error = Some(format!("Finish the pending edit in {panel} first."));
            } else if let (Some(source), Some(draft)) = (&self.source, &mut self.draft)
                && let Some(slot) = source.xbox.as_ref()
                && let Some(parent) = self.transfer.edit_dialog().set_title("Choose where to keep original and edited Xbox backups").pick_folder()
            {
                match self.xbox_backups.desk.prepare(slot, &draft.original, &draft.save.bytes(), &parent) {
                    Ok(()) => {
                        draft.needs_export = false;
                        self.status = "Xbox copies verified · awaiting send".into();
                        self.page = Page::XboxBackups;
                    }
                    Err(err) => self.error = Some(err),
                }
            }
        }
        if zipped
            && ui
                .button(if is_set {
                    "Export full set…"
                } else {
                    "Export ZIP copy…"
                })
                .clicked()
        {
            self.export(false);
        }
        if ui
            .add_enabled(
                self.draft.as_ref().is_some_and(|d| d.can_undo()),
                egui::Button::new("Undo"),
            )
            .clicked()
        {
            if let Some(panel) = self.pending() {
                self.error = Some(format!(
                    "Finish the pending edit in {panel} before using Undo."
                ));
                return;
            }
            let d = self.draft.as_mut().unwrap();
            if let Err(e) = d.undo() {
                self.error = Some(e);
            } else {
                self.armory = ArmoryPanel::default();
                self.transfer.clear_export();
                self.sync_wallet();
                self.wardrobe = WardrobePanel::default();
                self.appearance = AppearancePanel::default();
                self.pockets = PocketsPanel::default();
                self.garage = GaragePanel::default();
                self.character = CharacterPanel::default();
                self.stats = StatsPanel::default();
                self.world = WorldPanel::default();
                self.completion = CompletionPanel::default();
                self.browser = Default::default();
                self.status = "Change undone".into();
            }
        }
    }
    fn hero(&mut self, ui: &mut egui::Ui) {
        let Some((src, draft)) = self.source.as_ref().zip(self.draft.as_ref()) else { return; };
        let width = ui.available_width();
        if !src.sample {
            let slot=&src.package.slots[draft.slot];
            let title=slot.mission.as_deref().unwrap_or(crate::privacy::slot(&slot.name));
            let size=if width>=850.{39.}else{31.};
            let (r,response)=ui.allocate_exact_size(vec2(width,size+32.),Sense::hover());
            let when=slot.timestamp.and_then(|s|Local.timestamp_opt(s,0).single()).map(|d|d.format("%b %d, %Y   ·   %H:%M").to_string()).unwrap_or_default();
            ui.painter().text(r.min,egui::Align2::LEFT_TOP,"STORY MODE   /   SAVE OVERVIEW",FontId::monospace(12.),ICE);
            ui.painter().text(r.right_top(),egui::Align2::RIGHT_TOP,format!("{}    {}",crate::privacy::slot(&slot.name),when),FontId::proportional(14.),WHITE);
            studio_ui::headline(ui,r.min+vec2(0.,18.),title,size,false);
            response.on_hover_text(title);
            return;
        }
        let height = 169.;
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        ui.painter().rect_filled(rect, 11, PANEL);
        let image = Rect::from_min_max(rect.min + vec2(1., 1.), rect.max - vec2(1., 1.));
        if let Some(texture) = catalog::texture(ui.ctx(), "studio-vice-city-night", SCREENSHOT) {
            studio_ui::cover(ui, &texture, image, 0.64, C::WHITE);
            studio_ui::contrast_overlay(ui.painter(), image, 250, 35);
        }
        ui.painter()
            .rect_stroke(rect, 10, Stroke::new(1., EDGE), egui::StrokeKind::Inside);
        let content = Rect::from_min_max(
            rect.min + vec2(23., 22.),
            pos2(
                (rect.left() + width * 0.76)
                    .max(rect.left() + 290.)
                    .min(rect.right() - 15.),
                rect.bottom() - 15.,
            ),
        );
        {
            let ui = &mut ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("overview-hero-content")
                    .max_rect(content)
                    .layout(Layout::top_down(Align::Min)),
            );
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            let slot = &src.package.slots[draft.slot];
            let eyebrow = "SAMPLE SAVE";
            let title = slot.mission.as_deref().unwrap_or_else(|| src.visible_name());
            let meta = slot.timestamp
                .and_then(|t| Local.timestamp_opt(t, 0).single())
                .map_or_else(||crate::privacy::slot(&slot.name).to_owned(), |d|format!("{}  ·  {}",crate::privacy::slot(&slot.name),d.format("%b %d, %Y  ·  %H:%M %Z")));
            ui.label(
                RichText::new(eyebrow)
                    .font(FontId::monospace(11.))
                    .color(ICE),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .font(display(if width > 600. { 39. } else { 31. }))
                        .color(WHITE),
                )
                .truncate(),
            )
            .on_hover_text(title);
            ui.label(RichText::new(meta).color(MUTED).size(14.));
        }
    }

    fn quick_guide(ui: &mut egui::Ui) {
        let steps = [
            ("01", "Choose a slot", "Match the mission and time. In the practice save, pick the earlier slot.", ICE),
            ("02", "Try an outfit", "Open Wardrobe → Jason → Browse presets. Stage Mascot, then apply it.", C::from_rgb(211, 190, 255)),
            ("03", "Export a copy", "Export the edited slot to a new ZIP. Keep the original as your backup.", PINK),
        ];
        let columns = ui.available_width() >= 570.;
        let step = |ui: &mut egui::Ui, i: usize| {
            let (number, title, copy, color) = steps[i];
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                let (r, _) = ui.allocate_exact_size(vec2(31., 29.), Sense::hover());
                ui.painter().rect_filled(r, 7, color.gamma_multiply(0.13));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, number, FontId::monospace(14.), color);
                ui.label(RichText::new(title).font(display(18.)).color(WHITE));
                if ui.available_width()>45. {
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        let (r,_)=ui.allocate_exact_size(vec2(24.,24.),Sense::hover());
                        studio_ui::icon(ui.painter(),r.center(),[Icon::File,Icon::Shirt,Icon::Folder][i],color);
                    });
                }
            });
            ui.add_space(3.);
            ui.add(egui::Label::new(RichText::new(copy).size(14.).color(MUTED)).wrap());
        };
        if columns {
            let dense = ui.available_width()<795.;
            ui.spacing_mut().item_spacing.x = if dense {8.} else {12.};
            ui.columns(3, |cols| {
                for (index, col) in cols.iter_mut().enumerate() {
                    let accent=steps[index].3;
                    let bg=col.painter().add(egui::Shape::Noop);
                    let rect=egui::Frame::new().inner_margin(if dense{10}else{15}).show(col,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(if dense{100.}else if ui.available_width()<320.{88.}else{71.});
                        step(ui,index);
                    }).response.rect;
                    col.painter().set(bg,egui::epaint::RectShape::filled(rect,10,RAIL));
                    col.painter().rect_stroke(rect,10,Stroke::new(1.,EDGE),egui::StrokeKind::Inside);
                    col.painter().hline((rect.left()+16.)..=(rect.left()+47.),rect.top(),Stroke::new(2.,accent));
                }
            });
        } else {
            for i in 0..3 {
                if i > 0 { ui.add_space(7.); }
                step(ui, i);
            }
        }
    }

    fn overview(&mut self, ui: &mut egui::Ui) {
        if self.draft.is_none() {
            let short = ui.ctx().screen_rect().height() < 760.;
            self.home_banner(ui);
            ui.add_space(4.);
            self.home_library(ui);
            ui.add_space(if short { 3. } else { 8. });
            if !self.home.hide_guide {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Your first edit").font(display(16.)).color(ICE));
                    if ui.available_width() > 455. {
                        ui.label("Choose a slot  /  Edit a draft  /  Export a copy");
                    }
                    if ui.button("Try a practice save").clicked() {
                        self.request(Action::Sample(Example::Set));
                    }
                    if ui.link("Full guide").clicked() { self.guide_open = true; }
                });
            }
            ui.add_space(4.);
            ui.collapsing("More sample saves", |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (name, example) in [
                        ("Two-slot outfit set", Example::Set),
                        ("Saved outfits", Example::Wardrobe),
                        ("Parked vehicles", Example::Garage),
                        ("Character", Example::Character),
                        ("Weaponsmith", Example::Armory),
                        ("World & health", Example::World),
                        ("Completion", Example::Completion),
                        ("Story statistics", Example::Stats),
                        ("Wallets", Example::Wallet),
                    ] {
                        if ui.button(name).clicked() { self.request(Action::Sample(example)); }
                    }
                });
            });
            return;
        }
        self.hero(ui);
        ui.add_space(9.);
        let balances = self.balances.clone();
        let mut edit_wallet = None;
        let mut open_looks = None;
        let spacious=ui.available_width()>=862. && ui.ctx().screen_rect().height()>=675.;
        let tall=(ui.ctx().screen_rect().height()-316.).clamp(368.,515.);
        let mut card = |ui: &mut egui::Ui, i: usize| {
            let (name, art, accent) = [("Lucia", LUCIA, PINK), ("Jason", JASON, ICE)][i];
            let balance = balances
                .iter()
                .find(|(id, _)| id.eq_ignore_ascii_case(name));
            let selected = balance.is_some() && self.who.eq_ignore_ascii_case(name);
            let width = ui.available_width();
            if spacious {
                let (r,_)=ui.allocate_exact_size(vec2(width,tall),Sense::hover());
                studio_ui::portrait(ui,r,i==1);
                let offset=(width*0.14).clamp(36.,52.);
                studio_ui::headline(ui,pos2(r.left()+18.,r.bottom()-offset-119.),name,offset,true);
                let mut controls=ui.new_child(egui::UiBuilder::new().id_salt(("character-control",i))
                    .max_rect(Rect::from_min_max(pos2(r.left()+17.,r.bottom()-101.),r.max-vec2(17.,9.)))
                    .layout(Layout::top_down(Align::Min)));
                controls.horizontal(|ui|{
                    ui.label("Cash");
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        let amount=balance.map(|(_,v)|dollars(*v)).unwrap_or_else(||"Unavailable".into());
                        ui.label(RichText::new(amount).font(display(19.)));
                    });
                });
                controls.separator();
                controls.horizontal_wrapped(|ui|{
                    if ui.add(studio_ui::primary("Edit looks")).clicked(){open_looks=Some(i==1);}
                    if let Some((id,_))=balance && ui.button("Edit wallet").clicked(){edit_wallet=Some(id.clone());}
                });
                return;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(width, 143.), Sense::hover());
            let edge = if selected { accent } else { EDGE };
            ui.painter().rect_filled(rect, 10, PANEL);
            let mut portrait = rect.shrink(1.);
            portrait.set_width((width * 0.67).min(338.));
            if let Some(tex) = catalog::texture(ui.ctx(), name, art) {
                studio_ui::cover(ui, &tex, portrait, 0.23, C::WHITE);
                let mut fade = portrait;
                fade.min.x += portrait.width() * 0.47;
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(fade.left_top(), C::TRANSPARENT);
                mesh.colored_vertex(fade.right_top(), PANEL);
                mesh.colored_vertex(fade.right_bottom(), PANEL);
                mesh.colored_vertex(fade.left_bottom(), C::TRANSPARENT);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.painter().add(mesh);
            }
            ui.painter().rect_stroke(rect,10,Stroke::new(1.,edge),egui::StrokeKind::Inside);
            let mut detail = ui.new_child(egui::UiBuilder::new()
                .id_salt(("character-wallet", i))
                .max_rect(rect.shrink2(vec2(17.,14.)))
                .layout(Layout::top_down(Align::Max)));
            detail.set_clip_rect(detail.clip_rect().intersect(rect));
            detail.label(RichText::new(name).font(display(22.)).color(WHITE));
            if let Some((id, amount)) = balance {
                detail.label(RichText::new(dollars(*amount))
                    .font(display(if width < 400. || amount.unsigned_abs() >= 100_000_000 {22.} else {29.}))
                    .color(accent));
                if detail.button(if selected { "Edit selected wallet" } else { "Edit wallet" }).clicked() {
                    edit_wallet = Some(id.clone());
                }
            } else {
                detail.label(RichText::new("Wallet unavailable").color(MUTED));
            }
        };
        if spacious {
            ui.columns(3,|columns|{
                card(&mut columns[0],0);
                card(&mut columns[1],1);
                self.funds.summary(&mut columns[2],&self.draft.as_ref().unwrap().save,tall);
            });
        }else if ui.available_width() >= 600. {
            ui.columns(2, |columns| {
                card(&mut columns[0], 0);
                card(&mut columns[1], 1);
            });
        } else {
            card(ui, 0);
            card(ui, 1);
        }
        if let Some(jason)=open_looks {
            self.go_to(Page::Appearance);
            if self.page==Page::Appearance {self.appearance.open_looks(jason);}
        }
        let selected_by_card = edit_wallet.is_some();
        if let Some(id) = edit_wallet {
            if self.who != id && self.pending() == Some("Wallet") {
                self.error = Some(
                    "Apply or reset the current wallet amount before switching characters.".into(),
                );
            } else if self.who != id {
                self.who = id;
                self.sync_wallet();
            }
        }
        ui.add_space(8.);
        if !balances.is_empty() {
            let accent = if self.who.eq_ignore_ascii_case("Lucia") { PINK } else { ICE };
            studio_ui::accent_card(ui, accent, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}’s wallet", titlecase(&self.who))).font(display(19.)));
                    ui.add_space(10.);
                    ui.label("Cash ($)");
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.cash)
                            .desired_width(110.)
                            .hint_text("Amount"),
                    );
                    if selected_by_card && self.error.is_none() {
                        field.request_focus();
                        field.scroll_to_me(Some(Align::Center));
                    }
                    let dirty = self.pending() == Some("Wallet");
                    if ui
                        .add_enabled(dirty, egui::Button::new("Apply amount"))
                        .clicked()
                    {
                        let d = self.draft.as_mut().unwrap();
                        match self
                            .cash
                            .trim()
                            .parse::<i64>()
                            .map_err(|_| "Enter a whole-dollar amount.".to_owned())
                            .and_then(|v| d.save.set_cash(&self.who, v))
                        {
                            Ok(()) => {
                                d.changed();
                                self.transfer.clear_export();
                                self.sync_wallet();
                                self.status = "Wallet updated in this draft".into();
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                    if ui
                        .add_enabled(dirty, egui::Button::new("Reset field"))
                        .clicked()
                    {
                        self.sync_wallet();
                    }
                });
            });
        } else {
            ui.label(RichText::new("This slot has no supported wallet records.").color(MUTED));
        }
        if let Some(draft) = &mut self.draft {
            match self.funds.show(ui, &mut draft.save) {
                Some(Ok(true)) => {
                    draft.changed();
                    self.transfer.clear_export();
                    self.status = "Shared balance updated in this draft".into();
                }
                Some(Err(error)) => self.error = Some(error),
                _ => (),
            }
        }
        ui.add_space(9.);
        ui.label(RichText::new("Editors").font(display(21.)).color(WHITE));
        let shortcuts = [
            (
                "Edit outfits",
                "Saved looks and clothing",
                Page::Wardrobe,
                PINK,
            ),
            ("Edit vehicles", "Parked cars and builds", Page::Garage, ICE),
            ("Edit weapons", "Weapons and finishes", Page::Armory, PINK),
        ];
        if ui.available_width() >= 735. {
            ui.columns(3, |cols| {
                for (ui, (title, description, page, accent)) in cols.iter_mut().zip(shortcuts) {
                    if studio_ui::tile(ui, title, description, page.icon(), accent) {
                        self.go_to(page);
                    }
                }
            });
        } else {
            for (title, description, page, accent) in shortcuts {
                if studio_ui::tile(ui, title, description, page.icon(), accent) {
                    self.go_to(page);
                }
            }
        }
    }
}

fn primary(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(studio_ui::primary(text)).clicked()
}
fn titlecase(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
impl Studio {
    fn gallery(&mut self, ui: &mut egui::Ui) {
        Self::page_intro(ui, Page::Catalogue);
        ui.horizontal_wrapped(|ui| {
            for group in [
                "Vehicles",
                "Clothing",
                "Outfits",
                "Weapons",
                "Special builds",
                "Hair",
            ] {
                if ui.selectable_label(self.category == group, group).clicked() {
                    self.category = group.into();
                    self.gallery_owner = "";
                    self.photos_only = false;
                    self.gallery_page = 0;
                    self.query.clear();
                }
            }
        });
        if ui
            .add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Search name, category or item ID")
                    .desired_width(295.),
            )
            .changed()
        {
            self.gallery_page = 0;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.photos_only, "With photos").changed() {
                self.gallery_page = 0;
            }
            if matches!(self.category.as_str(), "Clothing" | "Hair" | "Outfits") {
                ui.separator();
                for (owner, label) in [("", "Both"), ("lucia", "Lucia"), ("jason", "Jason")] {
                    if ui
                        .selectable_value(&mut self.gallery_owner, owner, label)
                        .changed()
                    {
                        self.gallery_page = 0;
                    }
                }
            }
        });
        let needle = self.query.trim().to_lowercase();
        let furry = matches!(needle.as_str(), "furry" | "fursuit" | "fur suit");
        let mascot = if furry && self.category == "Outfits" {
            crate::wardrobe::mascot::gallery_id()
        } else {
            None
        };
        let results: Vec<_> = catalog::items()
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                if r.group != self.category
                    || (!self.gallery_owner.is_empty()
                        && !r
                            .owners
                            .iter()
                            .any(|o| o.eq_ignore_ascii_case(self.gallery_owner)))
                    || (self.photos_only && !catalog::has_photo(r))
                {
                    return false;
                }
                let alias = furry && (r.id == "6df7e091" || mascot == Some(r.id.as_str()));
                alias
                    || r.title.to_lowercase().contains(&needle)
                    || r.id.to_lowercase().contains(&needle)
                    || r.category.to_lowercase().contains(&needle)
            })
            .collect();
        let cols = if ui.available_width() >= 760. {
            4
        } else if ui.available_width() >= 530. {
            3
        } else {
            2
        };
        let per_page = cols * 2;
        let pages = results.len().div_ceil(per_page).max(1);
        self.gallery_page = self.gallery_page.min(pages - 1);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} items", results.len()))
                    .size(12.)
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.gallery_page + 1 < pages, egui::Button::new("Next"))
                    .clicked()
                {
                    self.gallery_page += 1;
                }
                ui.label(
                    RichText::new(format!("{} / {pages}", self.gallery_page + 1))
                        .size(12.)
                        .color(MUTED),
                );
                if ui
                    .add_enabled(self.gallery_page > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.gallery_page -= 1;
                }
            });
        });
        let start = self.gallery_page * per_page;
        for row in results[start..results.len().min(start + per_page)].chunks(cols) {
            ui.columns(cols, |columns| {
                for ((idx, item), ui) in row.iter().zip(columns) {
                    Frame::NONE
                        .fill(PANEL)
                        .stroke(Stroke::new(1., EDGE))
                        .corner_radius(7)
                        .inner_margin(9)
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            let art_size =
                                vec2(width, if item.group == "Hair" { 167. } else { 112. });
                            if !studio_ui::focus_mode(ui.ctx()) && !catalog::paint_item(ui, item, art_size) {
                                catalog::glyph_preview(ui, &item.group, art_size);
                            }
                            let label = ui.add(
                                egui::Label::new(RichText::new(&item.title).strong()).truncate(),
                            );
                            label.on_hover_text(&item.title);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(match item.owners.as_slice() {
                                        [owner] if owner == "lucia" => {
                                            format!("Lucia  ·  {}", item.category)
                                        }
                                        [owner] if owner == "jason" => {
                                            format!("Jason  ·  {}", item.category)
                                        }
                                        _ => item.category.clone(),
                                    })
                                    .color(MUTED)
                                    .size(12.),
                                )
                                .truncate(),
                            );
                            if ui.button("View details  ›").clicked() {
                                self.detail = Some(*idx);
                            }
                        });
                }
            });
        }
        if results.is_empty() {
            ui.label("No matches. Try a shorter name or a different category.");
        }
    }

    fn page_intro(ui: &mut egui::Ui, page: Page) {
        let height = if ui.available_width() < 620. || ui.ctx().screen_rect().height()<765. {25.} else {30.};
        ui.horizontal(|ui| {
            let (r,response)=ui.allocate_exact_size(vec2((ui.available_width()-94.).max(1.),height+6.),Sense::hover());
            studio_ui::headline(&ui.new_child(egui::UiBuilder::new().max_rect(r)),r.min,page.name(),height,false);
            response.on_hover_text(page.description());
            ui.push_id(page.name(), |ui| {
                ui.menu_button("How to", |ui| {
                    ui.set_width(260.);
                    ui.colored_label(ICE, page.name());
                    ui.label(page.guide().0);
                });
            });
        });
    }

    fn editor_page(&mut self, ui: &mut egui::Ui) {
        if let Some(draft) = &mut self.draft {
            Self::page_intro(ui, self.page);
            let changed = match self.page {
                Page::Appearance => self.appearance.show(ui, &mut draft.save, &draft.original),
                Page::Pockets => self.pockets.show(ui, &mut draft.save),
                Page::Wardrobe => self.wardrobe.show(ui, &mut draft.save),
                Page::Garage => self.garage.show_with_slot(
                    ui,
                    &mut draft.save,
                    self.source
                        .as_ref()
                        .map(|s| (&s.package,draft.slot)),
                ),
                Page::Character => self.character.show(ui, &mut draft.save),
                Page::Armory => self.armory.show(ui, &mut draft.save),
                Page::Stats => self.stats.show(ui, &mut draft.save),
                Page::SaveData => self.browser.show(ui, &mut draft.save, &draft.original),
                Page::Completion => self.completion.show(ui, &mut draft.save),
                Page::World => self.world.show(ui, &mut draft.save),
                _ => false,
            };
            if changed {
                draft.changed();
                self.transfer.clear_export();
                self.sync_wallet();
                self.status = "Edited draft · ready to export".into();
            }
        } else {
            Self::page_intro(ui, self.page);
            studio_ui::surface(19).show(ui, |ui| {
                ui.label(RichText::new("Open a story slot to start editing.").color(WHITE));
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, "Open save…") {
                        self.open_dialog();
                    }
                    if ui.button("Try sample").clicked() {
                        let example = match self.page {
                            Page::Appearance => Example::Appearance,
                            Page::Pockets => Example::Pockets,
                            Page::Wardrobe => Example::Wardrobe,
                            Page::Garage => Example::Garage,
                            Page::Armory => Example::Armory,
                            Page::Stats => Example::Stats,
                            Page::SaveData => Example::SaveData,
                            Page::Completion => Example::Completion,
                            Page::World => Example::World,
                            _ => Example::Character,
                        };
                        self.request(Action::Sample(example));
                    }
                });
            });
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(picker) = &mut self.imports {
            use crate::import_picker::Choice;
            match picker.show(ctx) {
                Choice::Waiting => {}
                Choice::Cancel => self.imports = None,
                Choice::Open(src, i) => {
                    self.imports = None;
                    self.request(Action::Picked(src, i));
                }
            }
            return;
        }
        if self.picking {
            let choices = self.pending_source.as_ref().or(self.source.as_ref());
            let mut chosen = None;
            let mut cancel = false;
            egui::Modal::new("choose-story-slot".into()).show(ctx, |ui| {
                ui.set_max_width((ctx.screen_rect().width() - 60.).clamp(180., 590.));
                ui.label(RichText::new("Choose a story slot").font(display(23.)));
                if let Some(src) = choices {
                    ui.label(
                        RichText::new(format!(
                            "{}  ·  {} slots{}",
                            src.visible_name(),
                            src.package.slots.len(),
                            if src.sample { "  ·  Synthetic" } else { "" }
                        ))
                        .color(MUTED),
                    );
                    if src.package.slots.len() > 3 {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.slot_query)
                                .hint_text("Find by mission, slot or date…")
                                .desired_width(f32::INFINITY),
                        );
                    }
                    let query = self.slot_query.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 180.).clamp(80., 365.))
                        .show(ui, |ui| {
                            let mut order: Vec<_> = src.package.slots.iter().enumerate().collect();
                            order.sort_by_key(|(_, s)| std::cmp::Reverse(s.timestamp));
                            for (i, slot) in order {
                                let tag = crate::import_picker::badge(&src.package.slots, i);
                                let time = slot
                                    .timestamp
                                    .and_then(|v| Local.timestamp_opt(v, 0).single())
                                    .map(|d| d.format("%Y-%m-%d  %H:%M:%S %Z").to_string())
                                    .unwrap_or_else(|| "Save time unknown".into());
                                if !query.is_empty()
                                    && !format!(
                                        "{} {} {}",
                                        slot.mission.as_deref().unwrap_or(""),
                                        crate::privacy::slot(&slot.name),
                                        time
                                    )
                                    .to_lowercase()
                                    .contains(&query)
                                {
                                    continue;
                                }
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 55.],
                                        egui::Button::new(format!(
                                            "{}   ·   {}\n{}   ·   {}",
                                            slot.mission.as_deref().unwrap_or("Mission unknown"),
                                            time,
                                            crate::privacy::slot(&slot.name),
                                            tag
                                        )),
                                    )
                                    .clicked()
                                {
                                    chosen = Some(i);
                                }
                            }
                        });
                }
                cancel = ui.button("Cancel").clicked()
                    || ctx.input(|i| i.key_pressed(egui::Key::Escape));
            });
            if let Some(index) = chosen {
                if let Some(src) = self.pending_source.as_ref().or(self.source.as_ref()) {
                    match Draft::load(src, index) {
                        Ok(d) => {
                            if let Some(new) = self.pending_source.take() {
                                self.source = Some(new);
                            }
                            self.use_draft(d);
                        }
                        Err(e) => {
                            self.error = Some(e);
                            self.picking = false;
                            self.pending_source = None;
                        }
                    }
                }
            } else if cancel {
                self.picking = false;
                self.pending_source = None;
            }
        }
        if self.confirm.is_some() {
            let mut discard = false;
            let mut keep = false;
            egui::Modal::new("discard-draft".into()).show(ctx, |ui| {
                ui.label(RichText::new("Discard unexported changes?").font(display(22.)));
                ui.horizontal(|ui| {
                    keep = primary(ui, "Keep editing");
                    discard = ui.button("Discard changes").clicked();
                });
            });
            if discard {
                let act = self.confirm.take().unwrap();
                if matches!(act, Action::Close) {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.run_action(act);
                }
            } else if keep {
                self.confirm = None;
            }
        }
        if let Some(idx) = self.detail {
            let item = &catalog::items()[idx];
            let mut close = false;
            let mut open_wardrobe = false;
            let mut open_hair = false;
            egui::Modal::new("item-detail".into()).show(ctx, |ui| {
                let width = (ctx.screen_rect().width() - 56.).clamp(180., 420.);
                ui.set_width(width);
                ui.label(RichText::new(&item.title).font(display(20.)));
                studio_ui::vice_scroll(
                    ui,
                    egui::ScrollArea::vertical()
                        .id_salt(("item-details", idx))
                        .max_height((ctx.screen_rect().height() - 200.).clamp(80., 540.)),
                    |ui| {
                        let preview_width = ui.available_width();
                        if !catalog::paint_item(ui, item, vec2(preview_width, preview_width * 0.5))
                        {
                            ui.label("No indexed image for this item.");
                        }
                        ui.label(
                            RichText::new(format!(
                                "{}  /  {}  /  {}",
                                item.group, item.category, item.id
                            ))
                            .color(MUTED),
                        );
                        if !item.owners.is_empty() {
                            ui.label(format!("Character: {}", item.owners.join(", ")));
                        }
                        if !item.parts.is_empty() {
                            let who = item.owners.first().map(String::as_str).unwrap_or("");
                            for id in &item.parts {
                                ui.horizontal_wrapped(|ui| {
                                    catalog::item_art(ui, "Clothing", id, who, vec2(50., 50.));
                                    ui.label(
                                        catalog::item_name("Clothing", id, who)
                                            .unwrap_or_else(|| id.clone()),
                                    );
                                });
                            }
                        }
                        if matches!(
                            item.group.as_str(),
                            "Vehicles" | "Special builds" | "Clothing" | "Outfits" | "Hair"
                        ) {
                            crate::model_view::show(ui, ("catalog", idx), None);
                        }
                        let (credit, source) = catalog::image_reference(item);
                        if !credit.is_empty() {
                            ui.label(RichText::new(credit).size(11.).color(MUTED));
                        }
                        if !source.is_empty() {
                            ui.hyperlink_to("Image source", source);
                        }
                    },
                );
                if item.group == "Outfits"
                    && WardrobePanel::has_preset(&item.id)
                    && self.draft.is_some()
                {
                    open_wardrobe = primary(ui, "View in Wardrobe");
                }
                if item.group == "Hair" && self.draft.is_some() {
                    open_hair = primary(ui, "Preview in Appearance");
                }
                close =
                    ui.button("Close").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
            });
            if close {
                self.detail = None;
            }
            let item = &catalog::items()[idx];
            if open_wardrobe && self.wardrobe.focus_preset(&item.id) {
                self.page = Page::Wardrobe;
                self.detail = None;
            }
            if open_hair
                && let Some(draft) = self.draft.as_ref()
                && (if item.category == "Salon hairstyle" {
                    self.appearance
                        .preview_salon(&item.owners[0], &item.id, &draft.save)
                } else {
                    self.appearance.preview_style(&item.id, &draft.save)
                })
            {
                self.page = Page::Appearance;
                self.detail = None;
            } else if open_hair {
                self.detail = None;
                self.error = Some(
                    "Finish your current appearance edit before previewing another style.".into(),
                );
            }
        }
        if self.guide_open {
            let guide = egui::Modal::new("quick-guide".into()).show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 68.).clamp(220., 530.));
                egui::ScrollArea::vertical().max_height((ctx.screen_rect().height()-128.).max(80.)).show(ui, |ui| {
                    ui.label(RichText::new("Your first edit").font(display(22.)).color(WHITE));
                    ui.add_space(8.);
                    Self::quick_guide(ui);
                    ui.add_space(10.);
                    ui.weak("With a save open, find PS5 transfer under Save tools. Press Ctrl+K to search all editors.");
                });
                ui.add_space(6.);
                if primary(ui, "Got it") { self.guide_open = false; }
            });
            if guide.should_close() { self.guide_open = false; }
        }
        if self.credits {
            egui::Window::new("Credits").open(&mut self.credits).collapsible(false).show(ctx,|ui|{
                ui.set_max_width(440.);ui.label(RichText::new("VIce Studio by Loomirr").font(display(21.)));
                ui.weak(concat!("Version ", env!("CARGO_PKG_VERSION")));
                ui.label("Unofficial modified version of Save Garage. Maintained by Loomirr independently of NotHGM.");
                ui.hyperlink_to("Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)", "https://github.com/NotHGM/save-garage");
                ui.label("VIce Studio uses independently branded Rust editors and credits Save Garage for save-format research and adapted data.");
                ui.label("GTA VI screenshots © Rockstar Games / Take-Two. Individual sources are listed in Image Credits.");
                ui.hyperlink_to("GarlicTransfer by earthonion","https://github.com/earthonion/GarlicTransfer");
            });
        }
        if let Some(error) = self.error.clone() {
            egui::Modal::new("studio-error".into()).show(ctx, |ui| {
                ui.set_max_width(460.);
                ui.label(RichText::new("Couldn’t complete that action").font(display(20.)));
                ui.label(crate::privacy::message(&error));
                if primary(ui, "OK") {
                    self.error = None;
                }
            });
        }
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Action::Close);
        }
        if self.confirm.is_none() && self.intro.show(ctx) {
            return;
        }
        if !self.picking
            && self.confirm.is_none()
            && self.detail.is_none()
            && self.error.is_none()
            && self.imports.is_none()
        {
            let paths: Vec<_> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            if !paths.is_empty() {
                self.command_open = false;
                self.imports = Some(crate::import_picker::Picker::start(paths));
            } else if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "drop".into()));
                p.rect_filled(ctx.screen_rect(), 0, C::from_black_alpha(205));
                p.rect_stroke(
                    ctx.screen_rect().shrink(18.),
                    10,
                    Stroke::new(2., ICE),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    ctx.screen_rect().center(),
                    egui::Align2::CENTER_CENTER,
                    "Drop to browse GTA VI saves",
                    display(28.),
                    WHITE,
                );
            }
        }
        if !self.picking
            && self.imports.is_none()
            && self.confirm.is_none()
            && self.detail.is_none()
            && self.error.is_none()
            && !self.guide_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K))
        {
            if self.command_open {
                self.command_open = false;
            } else {
                self.open_commands();
            }
        }
        egui::TopBottomPanel::bottom("legal-footer").frame(Frame::NONE.fill(RAIL).inner_margin(Margin::symmetric(12,3))).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(RichText::new("Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)").size(11.), "https://github.com/NotHGM/save-garage");
                ui.weak(RichText::new("Unofficial modified version").size(11.));
                if crate::privacy::enabled() { ui.colored_label(ICE, RichText::new("Privacy on").size(11.)); }
            });
        });
        if self.ocean_header_available(ctx){self.ocean_header(ctx);}else{
            self.rail(ctx);
            self.header(ctx);
            self.bottom(ctx);
        }
        if self.pending().is_some() {
            self.transfer.clear_export();
        }
        if self.ocean_page(ctx){
            egui::CentralPanel::default().frame(Frame::NONE.fill(crate::ocean::NIGHT)).show(ctx,|ui|{
                let Some(draft)=self.draft.as_mut() else{return};
                let changed=match self.page{
                    Page::Garage=>self.garage.ocean(ui,&mut draft.save,&draft.original,self.source.as_ref().map(|s|(&s.package,draft.slot))),
                    Page::Wardrobe=>self.wardrobe.ocean(ui,&mut draft.save),
                    _=>false
                };
                if changed{
                    draft.changed();
                    self.transfer.clear_export();
                    self.sync_wallet();
                    self.status="Edited draft · ready to export".into();
                }
            });
        }else{
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(26, 20)))
            .show(ctx, |ui| {
                let r=ui.max_rect().expand2(vec2(26.,20.));
                let top=Rect::from_min_size(r.min,vec2(r.width(),r.height().min(420.)));
                if !studio_ui::focus_mode(ctx) && (self.draft.is_some() || self.page != Page::Overview) && let Some(tex)=catalog::texture(ctx,"studio-vice-city-night",SCREENSHOT) {
                    studio_ui::cover(ui,&tex,top,0.44,C::from_rgb(157,142,175));
                    studio_ui::contrast_overlay(ui.painter(),top,202,60);
                    studio_ui::fade_down(ui.painter(),top,35,255);
                }
                crate::studio_ui::vice_scroll(
                    ui,
                    egui::ScrollArea::vertical()
                        .id_salt(("editor-scroll", self.document_view, self.page.name()))
                        .auto_shrink([false, false]),
                    |ui| {
                        let width = ui.available_width().min(1290.);
                        ui.vertical_centered(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 0.),
                                Layout::top_down(Align::Min).with_cross_justify(false),
                                |ui| {
                                    ui.set_width(width);
                                    match self.page {
                                        Page::Overview => self.overview(ui),
                                        Page::Wardrobe
                                        | Page::Appearance
                                        | Page::Pockets
                                        | Page::Garage
                                        | Page::Character
                                        | Page::Armory
                                        | Page::Stats
                                        | Page::SaveData
                                        | Page::Completion
                                        | Page::World => self.editor_page(ui),
                                        Page::Catalogue => self.gallery(ui),
                                        Page::Transfer => {
                                            Self::page_intro(ui, Page::Transfer);
                                            if let Some(path) = self.transfer.show(ui) {
                                                self.imports = Some(
                                                    crate::import_picker::Picker::start(vec![path]),
                                                );
                                            }
                                        }
                                        Page::Settings => {
                                            Self::page_intro(ui, Page::Settings);
                                            self.intro.settings(ui, self.home.steady());
                                            crate::privacy::settings(ui);
                                            self.transfer.settings(ui);
                                        }
                                        Page::XboxBackups => {
                                            Self::page_intro(ui, Page::XboxBackups);
                                            self.xbox_backups.show(ui);
                                            #[cfg(windows)]
                                            if let Some(source) = self.xbox_backups.desk.open.take() {
                                                self.request(Action::Picked(source, 0));
                                            }
                                        }
                                    }
                                },
                            );
                        });
                    },
                );
            });
        }
        self.command_palette(ctx);
        self.dialogs(ctx);
        #[cfg(feature = "ui-capture")]
        if self.page != Page::Overview || !self.home.awaiting_slots() || ctx.input(|i| i.time > 9.) {
            capture_test_view(ctx, &mut self.allow_close);
        }
    }
}

#[cfg(feature = "ui-capture")]
fn capture_test_view(ctx: &egui::Context, allow_close: &mut bool) {
    let Some(path) = std::env::var_os("VICE_STUDIO_SCREENSHOT") else {
        return;
    };
    let frame = ctx.input(|input| {
        input.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(frame) = frame {
        // Capture a top-aligned viewport at native resolution without reflowing the UI.
        let height = std::env::var("VICE_STUDIO_CAPTURE_HEIGHT")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&h| h > 0 && h <= frame.height())
            .unwrap_or(frame.height());
        let rgba: Vec<u8> = frame.pixels[..frame.width() * height]
            .iter()
            .flat_map(|pixel| pixel.to_srgba_unmultiplied())
            .collect();
        image::save_buffer(
            path,
            &rgba,
            frame.width() as u32,
            height as u32,
            image::ColorType::Rgba8,
        )
        .expect("write UI test screenshot");
        // Only the automated capture build stages previews that should close unattended.
        *allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        return;
    }
    if ctx.cumulative_pass_nr() >= 12 {
        let id = egui::Id::new("test-view-captured");
        if !ctx.data(|d| d.get_temp::<bool>(id).unwrap_or_default()) {
            ctx.data_mut(|d| d.insert_temp(id, true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(40));
}
