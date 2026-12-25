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
#[path = "side_menu.rs"]
mod side_menu;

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
            Self::XboxBackups => Icon::Transfer,
            Self::Settings => Icon::Gear,
        }
    }

    // Search the terms players use, including features nested behind a tab.
    fn guide(self) -> (&'static str, &'static str) {
        match self {
            Self::Overview => ("Choose a portrait to edit cash. Shared funds cover the bank and family savings.", "money wallet buckme stash deposit"),
            Self::Appearance => ("For a face swap, open Character looks and choose Lucia or Jason. Use Presets for Mandy or Kodak. Test on a spare manual slot.", "npc swap looks hairstyle hair color beard barber makeup grooming mandy kodak salon"),
            Self::Wardrobe => ("Pick a character and an outfit slot. Replace a piece or start from a preset, then apply the outfit to your draft.", "npc garments pants jacket shoes costumes clothes armor vest armour duke dook boobie mascot"),
            Self::Garage => ("Choose your car, then Paint & tint, Parts & wheels, Performance or Plate & condition.", "repair wash damage dirt fuel stolen impound respray color colour finish paint tint windows wheels rims livery engine transmission upgrades replace tracker glass"),
            Self::Character => ("Choose a character. Training changes ability limits. Profile & relationship controls their relationship and criminal profile.", "honor strength stamina focus cardio skills"),
            Self::Pockets => ("Select Lucia or Jason, adjust the quantities of their supplies, then apply the changes.", "snacks consumables inventory"),
            Self::Armory => ("Pick a weapon, then a part to change its material. Kit finish has metal and camouflage. Nothing is saved until you apply it and export.", "armory loadout ammo materials colors attachments coating metal finish camo"),
            Self::Stats => ("Search by name, filter by owner and select a result. Check its limit before applying a new value.", "search statistics counters totals"),
            Self::World => ("Change the time or health here. Open the map controls to reveal explored regions.", "time clock fog health map armor"),
            Self::Completion => ("Choose a category to see related goals. For the 1010 car post, open Activities and then Missed events.", "stunts 1010 grotti cheats radio phone contacts cards bank robbery robberies hoops gym meditation kenton treasures compendium collectibles fencing collab"),
            Self::Catalogue => ("Browse reference items here. Open the matching editor to make changes to a save.", "photos images hair clothes cars items"),
            Self::Transfer => ("Set up once, download your saves, edit them, then press Send to PS5. VIce backs up, encrypts and sends them through your installed GarlicTransfer.", "garlictransfer garlic saves encrypt decrypt upload download ps5 console return"),
            Self::XboxBackups => ("Download Xbox story saves, edit a slot, prepare a verified copy, then send it back.", "xbox cloud account download upload send convert conversion asav series restore backup PC port VIctory zip"),
            Self::SaveData => ("Pick a section, then expand a field to inspect the original and current values. Only edit values you understand.", "inspector raw advanced fields"),
            Self::Settings => ("Choose a private saves folder. Originals, backups and edited copies stay separate.", "paths folders library directory update version"),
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
            Self::Transfer => "Download, encrypt and send saves to your PS5",
            Self::Settings => "Saves folder, privacy, motion and updates",
            Self::XboxBackups => "Download, edit and send Xbox story saves",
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
            Self::XboxBackups => "Xbox transfer",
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
                include_bytes!("../fixtures/appearance-sample.jsav"),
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
                include_bytes!("../fixtures/armory-sample.jsav"),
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
                include_bytes!("../fixtures/story-sample.jsav"),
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
/// Built-in practice saves, with the icon of the editor each one shows off.
const PRACTICE: [(&str, Example, studio_ui::Icon); 9] = {
    use studio_ui::Icon;
    [
        ("Two-slot outfit set", Example::Set, Icon::Library),
        ("Saved outfits", Example::Wardrobe, Icon::Shirt),
        ("Parked vehicles", Example::Garage, Icon::Car),
        ("Character", Example::Character, Icon::Person),
        ("Weaponsmith", Example::Armory, Icon::Target),
        ("World & health", Example::World, Icon::Globe),
        ("Completion", Example::Completion, Icon::Checks),
        ("Story statistics", Example::Stats, Icon::Bars),
        ("Wallets", Example::Wallet, Icon::Bag),
    ]
};
enum Action {
    Open(PathBuf),
    Picked(Box<Source>, usize),
    Shortcut(Box<Source>, usize, Page),
    Sample(Example),
    SelectSlot,
    /// Close the save and show all of them again.
    Home,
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
    #[cfg(windows)]
    updates: crate::self_update::Updater,
    xbox_backups: crate::xbox_backup_ui::Panel,
    cash: String,
    who: String,
    balances: Vec<(String, i64)>,
    category: String,
    query: String,
    wallet_open: bool,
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
    menu: side_menu::Menu,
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
        studio_ui::load_motion(&cc.egui_ctx);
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
            #[cfg(windows)]
            updates: Default::default(),
            xbox_backups: Default::default(),
            armory: ArmoryPanel::default(),
            cash: String::new(),
            who: "lucia".into(),
            balances: vec![],
            category: "Vehicles".into(),
            query: String::new(),
            wallet_open: false,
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
            menu: Default::default(),
            guide_open: false,
            home: home::Home::default(),
            intro: intro::Intro::new(initial.is_none(), home::saved_steady()),
        };
        #[cfg(feature = "ui-capture")]
        if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(), Ok("Sample library" | "Home Gallery" | "Home Timeline")) {
            let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/smoke/048/decryptedPS5saves/two-slot-outfits.zip");
            app.transfer.use_test_archive(&sample);
        }
        #[cfg(feature = "ui-capture")]
        if std::env::var("VICE_STUDIO_CAPTURE_HANDOFF").as_deref() == Ok("ask") {
            app.transfer.preview_untested();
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
                Some("--sample-character") => app.run_action(Action::Sample(Example::Character)),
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
                Ok(page @ ("Contacts" | "Homes")) => {
                    app.page = Page::Completion;
                    app.completion.find_category(if page == "Homes" { "home" } else { "contact" });
                }
                Ok(page @ ("Garage condition" | "Garage power")) => {
                    app.page = Page::Garage;
                    app.garage.preview_mode(page == "Garage power");
                }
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
                Ok(name @ ("Clothing list" | "NPC outfits" | "Copy pieces")) => {
                    app.page = Page::Wardrobe;
                    app.wardrobe.preview_list(name);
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
            Action::Home => {
                self.source = None;
                self.draft = None;
                self.page = Page::Overview;
                self.transfer.clear_export();
                self.reset_panels();
                self.home.clear_scan();
                self.sync_wallet();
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
    fn reset_panels(&mut self) {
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
    }
    fn use_draft(&mut self, draft: Draft) {
        self.home.clear_scan();
        self.document_view += 1;
        self.transfer.clear_export();
        self.draft = Some(draft);
        self.picking = false;
        self.reset_panels();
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
            return Some("Weaponsmith");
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
    /// The open save, when it came from a PS5 and can be sent back.
    fn ps5_editing(&self) -> Option<crate::transfer::Editing> {
        let (src, d) = self.source.as_ref().zip(self.draft.as_ref())?;
        if src.sample || !src.package.is_zip() {
            return None;
        }
        let s = src.package.slots.get(d.slot)?;
        s.name.starts_with("SARC").then(|| crate::transfer::Editing {
            slot: s.name.clone(),
            mission: s.mission.clone().unwrap_or_else(|| "Story save".into()),
        })
    }

    /// Keep a copy of the edits in the Edited folder and open the PS5 send step.
    fn send_to_ps5(&mut self) {
        if let Some(panel) = self.pending() {
            self.error = Some(format!("Finish the pending edit in {panel} first."));
            return;
        }
        if self.transfer.sending() {
            self.page = Page::Transfer;
            self.error = Some("A send is still running. Let it finish or stop it first.".into());
            return;
        }
        let Some(editing) = self.ps5_editing() else {
            self.error = Some("Open a story slot downloaded from your PS5 to send it back.".into());
            return;
        };
        let Some(dir) = self.transfer.edited_folder() else {
            self.page = Page::Transfer;
            self.error = Some("Choose your saves folder in step 1 first.".into());
            return;
        };
        let (Some(src), Some(d)) = (&self.source, &mut self.draft) else {
            return;
        };
        // Pressing Send again without new edits must not pile up copies.
        let edits: [u8; 32] = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(src.package.source_digest());
            h.update((d.slot as u64).to_le_bytes());
            h.update(d.save.bytes());
            h.finalize().into()
        };
        if let Some(path) = self.transfer.sent_copy(edits) {
            self.transfer.set_export_for_send(path, &editing.slot);
            self.page = Page::Transfer;
            return;
        }
        let path = dir.join(format!(
            "GTA-VI-{}-{}.zip",
            editing.slot,
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ));
        match d.export(src, path.clone()) {
            Ok(()) => {
                d.needs_export = false;
                self.status = "Saved for PS5".into();
                self.transfer.note_sent(edits, &path);
                self.transfer.set_export_for_send(path, &editing.slot);
                self.page = Page::Transfer;
            }
            Err(e) => self.error = Some(e),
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
        let head = studio_ui::Head { glyph: Icon::Search, accent: ICE, title: "Quick actions", line: "Jump to any editor." };
        let modal = studio_ui::dialog(ctx, "studio-command-palette", 540., head, |ui| {
            let field = studio_ui::search_field(ui, &mut self.command_query, "Find a tool, e.g. window tint, NPC swap, 1010…", f32::INFINITY);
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
                studio_ui::empty(ui, Icon::Search, "Nothing found", "Try another word, like paint, outfit or ammo.");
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
            studio_ui::vice_scroll(ui, egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 270.).clamp(115., 430.)), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    for (index, entry) in entries.into_iter().enumerate() {
                        let (title, icon) = entry
                            .map(|p| (p.name(), p.icon()))
                            .unwrap_or(("Open save…", Icon::Folder));
                        let selected = index == self.command_index;
                        let action = studio_ui::command_row(ui, title, entry.map_or("Choose a ZIP or a save slot", Page::description), icon, selected);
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
            ui.add_space(4.);
            studio_ui::key_hints(ui, &[("↑ ↓", "Move"), ("Enter", "Open"), ("Esc", "Close")]);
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
        self.ocean_header_available(ctx) && matches!(self.page, Page::Garage | Page::Wardrobe | Page::Appearance | Page::Character | Page::Pockets | Page::Armory)
    }

    fn view_menu(&mut self, ui: &mut egui::Ui, sidebar: bool) {
        let ctx = ui.ctx().clone();
        ui.menu_button("View", |ui| {
            let mut focus = studio_ui::focus_mode(&ctx);
            if ui.checkbox(&mut focus, "Focus mode").on_hover_text("Hide list photos, decorative backgrounds and NPC portraits for this session. Item details keep their previews.").changed() {
                studio_ui::set_focus_mode(&ctx, focus);
            }
            if ui.button("Quick guide").clicked() {
                self.guide_open = true;
                ui.close_menu();
            }
            if sidebar {
                ui.checkbox(&mut self.icons_only, "Compact icon sidebar");
            }
            ui.label(format!("Interface size   {:.0}%", ctx.zoom_factor() * 100.));
            egui::gui_zoom::zoom_menu_buttons(ui);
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
                    self.view_menu(ui, ctx.screen_rect().width() >= 790.);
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
        #[cfg(windows)]
        if self.ps5_editing().is_some()
            && ui
                .add(studio_ui::primary("Send to PS5"))
                .on_hover_text("Encrypt your edits and get them ready for your PS5.")
                .clicked()
        {
            self.send_to_ps5();
        }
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
            let keep = self.draft.as_ref().unwrap().steps().count() - 1;
            self.step_back(Some(keep));
        }
    }
    /// Undo every listed edit after the first `keep`, or put the original back.
    fn step_back(&mut self, keep: Option<usize>) {
        if let Some(panel) = self.pending() {
            self.error = Some(format!("Finish the pending edit in {panel} before using Undo."));
            return;
        }
        let Some(d) = self.draft.as_mut() else { return };
        let done = match keep {
            Some(keep) => d.back_to(keep),
            None => d.restore_original(),
        };
        if let Err(e) = done {
            self.error = Some(e);
        } else {
            self.reset_panels();
            self.transfer.clear_export();
            self.sync_wallet();
            self.status = "Change undone".into();
        }
    }
    /// A short name for an edit on the open page.
    fn edit_note(&self) -> String {
        let who = |jason: bool| if jason { "Jason" } else { "Lucia" }.to_owned();
        match self.page {
            Page::Garage => self.garage.note().unwrap_or_default(),
            Page::Appearance => who(self.appearance.is_jason()),
            Page::Character => self.character.note(),
            Page::Pockets => who(self.pockets.is_jason()),
            Page::Armory => self.armory.note(),
            Page::Completion => self.completion.note(),
            Page::Overview => "Cash".into(),
            _ => String::new(),
        }
    }
    fn hero(&mut self, ui: &mut egui::Ui) {
        let Some((src, draft)) = self.source.as_ref().zip(self.draft.as_ref()) else { return; };
        let width = ui.available_width();
        let slot=&src.package.slots[draft.slot];
        let title=slot.mission.as_deref().unwrap_or_else(||if src.sample{src.visible_name()}else{crate::privacy::slot(&slot.name)});
        let size=if width>=850.{39.}else{31.};
        let (r,response)=ui.allocate_exact_size(vec2(width,size+32.),Sense::hover());
        let when=slot.timestamp.and_then(|s|Local.timestamp_opt(s,0).single()).map(|d|d.format("%b %d, %Y   ·   %H:%M").to_string()).unwrap_or_default();
        ui.painter().text(r.min,egui::Align2::LEFT_TOP,if src.sample{"PRACTICE SAVE"}else{"STORY SAVE"},display(12.),ICE);
        ui.painter().text(r.right_top(),egui::Align2::RIGHT_TOP,format!("{}    {}",crate::privacy::slot(&slot.name),when),FontId::proportional(14.),WHITE);
        studio_ui::headline(ui,r.min+vec2(0.,18.),title,size,false);
        response.on_hover_text(title);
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

    fn practice_links(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if !self.home.hide_guide {
                if ui.link("Try a practice save").clicked() {
                    self.request(Action::Sample(Example::Set));
                }
                if ui.link("Full guide").clicked() { self.guide_open = true; }
            }
        });
        studio_ui::group(ui, "Practice saves", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, example, _) in PRACTICE {
                    if studio_ui::pill(ui, false, name, "").clicked() { self.request(Action::Sample(example)); }
                }
            });
        });
    }

    fn overview(&mut self, ui: &mut egui::Ui) {
        if self.draft.is_none() {
            let empty = self.transfer.home_archives().is_empty();
            if empty {
                self.home.clear_scan();
            }
            self.home_banner(ui, empty);
            if !empty {
                ui.add_space(8.);
                self.home_library(ui);
                self.practice_links(ui);
            }
            return;
        }
        self.hero(ui);
        ui.add_space(9.);
        if ui.available_width() >= 862. && ui.ctx().screen_rect().height() >= 675. {
            self.overview_stage(ui);
            return;
        }
        let balances = self.balances.clone();
        let mut edit_wallet = None;
        let mut open_looks = None;
        let spacious=ui.available_width()>=862. && ui.ctx().screen_rect().height()>=675.;
        let tall=(ui.ctx().screen_rect().height()-262.).clamp(368.,560.);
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
                                d.changed_as("Overview", "Cash".into());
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
                    draft.changed_as("Overview", "Shared funds".into());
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

impl Studio {
    /// Both characters side by side, their money in place, then the main editors.
    fn overview_stage(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let height = (ctx.screen_rect().height() - 432.).clamp(320., 640.);
        let shared = self.draft.as_ref().is_some_and(|d| self.funds.any(&d.save));
        let gap = 14.;
        let full = ui.available_width();
        let side = if shared { 330. + gap } else { 0. };
        let (row, _) = ui.allocate_exact_size(vec2(full, height), Sense::hover());
        let pair = Rect::from_min_size(row.min, vec2(full - side, height));
        // The panel under the pointer takes a little more room.
        let over = ctx.pointer_hover_pos().filter(|p| pair.contains(*p) && ui.rect_contains_pointer(pair));
        let mark = egui::Id::new("overview-lean");
        let lean = over.map_or_else(|| ctx.data(|d| d.get_temp::<f32>(mark)).unwrap_or(0.56), |p| if p.x < ctx.data(|d| d.get_temp::<f32>(mark.with("cut"))).unwrap_or(pair.center().x) { 0.56 } else { 0.44 });
        ctx.data_mut(|d| d.insert_temp(mark, lean));
        let share = studio_ui::glide(&ctx, mark.with("share"), lean, 0.42);
        let cut = pair.left() + (pair.width() - gap) * share;
        ctx.data_mut(|d| d.insert_temp(mark.with("cut"), cut + gap * 0.5));
        let mut looks = None;
        for (i, name) in ["Lucia", "Jason"].into_iter().enumerate() {
            let r = if i == 0 { Rect::from_min_max(pair.min, pos2(cut, pair.bottom())) } else { Rect::from_min_max(pos2(cut + gap, pair.top()), pair.max) };
            let hot = studio_ui::glow(&ctx, egui::Id::new(("overview-hot", i)), ui.rect_contains_pointer(r));
            ui.painter().rect_filled(r, 16, PANEL);
            let art = studio_ui::page_art(&ctx, &format!("Overview {name}")).or_else(|| studio_ui::character_photo(&ctx, i == 1));
            if let Some(tex) = art.filter(|_| !studio_ui::focus_mode(&ctx)) {
                let uv = studio_ui::cover_uv(r.size(), &tex, pos2(studio_ui::person_at(&ctx, "overview", i == 1), if i == 0 { 0.42 } else { 0.30 }), 1. + 0.035 * hot);
                ui.painter().add(egui::epaint::RectShape::filled(r, 16, C::WHITE).with_texture(tex.id(), uv));
                studio_ui::shade_card(ui.painter(), r.expand(0.4), 16., 0.6, 235);
            }
            let mut area = ui.new_child(egui::UiBuilder::new().id_salt(("overview-panel", i)).max_rect(Rect::from_min_max(pos2(r.left() + 24., r.bottom() - 146.), r.max - vec2(20., 18.))).layout(Layout::top_down(Align::Min)));
            area.set_clip_rect(r.intersect(ui.clip_rect()));
            let ui = &mut area;
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
            studio_ui::script_name(ui.painter(), line.min - vec2(4., 14.), name, 60.);
            let balance = self.balances.iter().find(|(id, _)| id.eq_ignore_ascii_case(name)).cloned();
            match &balance {
                Some((_, cash)) => {
                    let shown = studio_ui::counted(&ctx, egui::Id::new(("cash", i)), *cash as f64);
                    ui.label(RichText::new(dollars(shown.round() as i64)).font(display(27.)).color(WHITE));
                }
                None => {
                    ui.label(RichText::new("No wallet in this save").color(MUTED));
                }
            }
            ui.add_space(5.);
            let editing = self.wallet_open && balance.as_ref().is_some_and(|(id, _)| *id == self.who);
            ui.horizontal(|ui| {
                if editing {
                    self.wallet_field(ui);
                    return;
                }
                if ui.add(studio_ui::primary("Edit looks")).clicked() {
                    looks = Some(i == 1);
                }
                if let Some((id, _)) = balance
                    && ui.button("Edit wallet").clicked()
                {
                    if self.who != id && self.pending() == Some("Wallet") {
                        self.error = Some("Apply or reset the current wallet amount before switching characters.".into());
                    } else {
                        if self.who != id {
                            self.who = id;
                            self.sync_wallet();
                        }
                        self.wallet_open = true;
                    }
                }
            });
        }
        if shared {
            let area = Rect::from_min_max(pos2(row.right() - side + gap, row.top()), row.max);
            ui.painter().rect_filled(area, 16, C::from_rgb(16, 24, 39));
            ui.scope_builder(egui::UiBuilder::new().id_salt("shared-money").max_rect(area.shrink2(vec2(20., 8.))), |ui| {
                studio_ui::vice_scroll(ui, egui::ScrollArea::vertical().id_salt("shared-money-scroll").auto_shrink([false, false]), |ui| {
                    ui.set_width(ui.available_width() - 8.);
                    let Some(draft) = &mut self.draft else { return };
                    match self.funds.show(ui, &mut draft.save) {
                        Some(Ok(true)) => {
                            draft.changed_as("Overview", "Shared funds".into());
                            self.transfer.clear_export();
                            self.status = "Shared balance updated in this draft".into();
                        }
                        Some(Err(error)) => self.error = Some(error),
                        _ => (),
                    }
                });
            });
        }
        if let Some(jason) = looks {
            self.go_to(Page::Appearance);
            if self.page == Page::Appearance {
                self.appearance.open_looks(jason);
            }
        }
        ui.add_space(gap);
        let size = vec2((full - gap * 3.) / 4., 148.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (page, title, line) in [(Page::Garage, "Edit vehicles", "Paint, parts and power"), (Page::Wardrobe, "Edit outfits", "Closet and saved looks"), (Page::Armory, "Edit weapons", "Builds and finishes"), (Page::Completion, "Track progress", "Story, homes and contacts")] {
                let art = studio_ui::page_art(&ctx, page.name()).or_else(|| match page {
                    Page::Garage => catalog::vehicle_texture(&ctx, "16186345"),
                    Page::Armory => catalog::texture(&ctx, "tile-duke", include_bytes!("../assets/art/duke-1922.jpg")),
                    _ => catalog::texture(&ctx, "studio-vice-city-night", SCREENSHOT),
                });
                ui.push_id(page.name(), |ui| {
                    if studio_ui::feature_tile(ui, size, art.as_ref(), title, line, page.icon(), false).clicked() {
                        self.go_to(page);
                    }
                });
            }
        });
    }

    fn wallet_field(&mut self, ui: &mut egui::Ui) {
        let field = ui.add(egui::TextEdit::singleline(&mut self.cash).desired_width(104.).hint_text("Amount"));
        let dirty = self.pending() == Some("Wallet");
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.add_enabled(dirty, studio_ui::primary("Apply amount")).clicked() || enter && dirty)
            && let Some(d) = self.draft.as_mut()
        {
            match self.cash.trim().parse::<i64>().map_err(|_| "Enter a whole-dollar amount.".to_owned()).and_then(|v| d.save.set_cash(&self.who, v)) {
                Ok(()) => {
                    d.changed_as("Overview", "Cash".into());
                    self.transfer.clear_export();
                    self.sync_wallet();
                    self.wallet_open = false;
                    self.status = "Wallet updated in this draft".into();
                }
                Err(e) => self.error = Some(e),
            }
        }
        if ui.button("Cancel").clicked() {
            self.sync_wallet();
            self.wallet_open = false;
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
        }
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.photos_only, "With photos").changed() {
            }
            if matches!(self.category.as_str(), "Clothing" | "Hair" | "Outfits") {
                ui.separator();
                for (owner, label) in [("", "Both"), ("lucia", "Lucia"), ("jason", "Jason")] {
                    if ui
                        .selectable_value(&mut self.gallery_owner, owner, label)
                        .changed()
                    {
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
                        && !r.owners.is_empty()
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
        ui.label(RichText::new(format!("{} items", results.len())).size(12.5).color(MUTED));
        let gap = 13.;
        let full = ui.available_width();
        let cols = ((full + gap) / 262.).floor().clamp(2., 5.) as usize;
        let tile = vec2((full + gap) / cols as f32 - gap, if self.category == "Hair" { 210. } else { 172. });
        // The first picture gets a double tile when there's room and nothing is searched.
        let lead = cols >= 4 && needle.is_empty() && results.len() > 5 && catalog::item_picture(ui.ctx(), results[0].1).is_some_and(|p| !p.1);
        let mut show = |ui: &mut egui::Ui, at: Rect, (idx, item): &(usize, &catalog::Item), big: bool| {
            let owner = match item.owners.as_slice() {
                [owner] => format!("{}  ·  ", titlecase(owner)),
                _ => String::new(),
            };
            let mut cell = ui.new_child(egui::UiBuilder::new().id_salt(("item", *idx)).max_rect(at));
            // Pictures load only once their tile scrolls into view.
            let art = cell.is_rect_visible(at).then(|| catalog::item_picture(cell.ctx(), item)).flatten();
            let whole = art.as_ref().is_some_and(|a| a.1);
            let line = format!("{owner}{}", item.category);
            let shown = if whole { None } else { art.as_ref().map(|a| &a.0) };
            let glyph = match item.group.as_str() {
                "Vehicles" | "Special builds" => Icon::Car,
                "Weapons" => Icon::Target,
                "Hair" => Icon::Person,
                _ => Icon::Shirt,
            };
            let response = studio_ui::feature_tile(&mut cell, at.size(), shown, &item.title, &line, glyph, big);
            if whole && let Some((tex, _)) = &art && !studio_ui::focus_mode(cell.ctx()) {
                let lit = studio_ui::glow(cell.ctx(), response.id.with("lit"), response.hovered() || response.has_focus());
                let room = Rect::from_min_max(at.min + vec2(12., 9.), at.max - vec2(12., 54.)).translate(vec2(0., -4. * lit));
                cell.painter().rect_filled(room, 6, C::from_rgb(24, 33, 50));
                let scale = (room.width() / tex.size_vec2().x).min(room.height() / tex.size_vec2().y) * (1. + 0.06 * lit);
                cell.painter().image(tex.id(), Rect::from_center_size(room.center(), tex.size_vec2() * scale), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), C::WHITE);
            }
            if response.on_hover_text("View details  ›").clicked() {
                self.detail = Some(*idx);
            }
        };
        let mut rest = &results[..];
        if lead {
            let (area, _) = ui.allocate_exact_size(vec2(full, tile.y * 2. + gap), Sense::hover());
            let wide = vec2(tile.x * 2. + gap, area.height());
            show(ui, Rect::from_min_size(area.min, wide), &rest[0], true);
            let beside = (cols - 2) * 2;
            for (n, item) in rest[1..].iter().take(beside).enumerate() {
                let at = area.min + vec2(wide.x + gap + (n % (cols - 2)) as f32 * (tile.x + gap), (n / (cols - 2)) as f32 * (tile.y + gap));
                show(ui, Rect::from_min_size(at, tile), item, false);
            }
            rest = &rest[(1 + beside).min(rest.len())..];
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
        // Only the rows on screen are built, so a list of thousands stays quick.
        let rows = rest.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(full, (rows as f32 * (tile.y + gap) - gap).max(0.)), Sense::hover());
        let view = ui.clip_rect();
        let first = ((view.top() - area.top()) / (tile.y + gap)).floor().max(0.) as usize;
        let last = (((view.bottom() - area.top()) / (tile.y + gap)).ceil().max(0.) as usize).min(rows);
        for row in first..last {
            for (n, item) in rest.iter().skip(row * cols).take(cols).enumerate() {
                let at = area.min + vec2(n as f32 * (tile.x + gap), row as f32 * (tile.y + gap));
                show(ui, Rect::from_min_size(at, tile), item, false);
            }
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
            Self::page_help(ui, page);
        });
    }

    fn page_help(ui: &mut egui::Ui, page: Page) {
        ui.push_id(page.name(), |ui| {
            ui.menu_button("How to", |ui| {
                ui.set_width(260.);
                ui.colored_label(ICE, page.name());
                ui.label(page.guide().0);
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
                Page::Garage => {
                    self.garage.bind_document(self.document_view);
                    self.garage.show_with_slot(
                    ui,
                    &mut draft.save,
                    self.source
                        .as_ref()
                        .map(|s| (&s.package,draft.slot)),
                    )
                },
                Page::Character => self.character.show(ui, &mut draft.save),
                Page::Armory => self.armory.show(ui, &mut draft.save),
                Page::Stats => self.stats.show(ui, &mut draft.save),
                Page::SaveData => self.browser.show(ui, &mut draft.save, &draft.original),
                Page::Completion => self.completion.show(ui, &mut draft.save),
                Page::World => self.world.show(ui, &mut draft.save),
                _ => false,
            };
            if changed {
                let (place, what) = (self.page.name(), self.edit_note());
                if let Some(draft) = self.draft.as_mut() { draft.changed_as(place, what); }
                self.transfer.clear_export();
                self.sync_wallet();
                self.status = "Edited draft · ready to export".into();
            }
        } else {
            Self::page_intro(ui, self.page);
            ui.add_space((ui.available_height() * 0.22 - 40.).clamp(0., 170.));
            studio_ui::empty(ui, self.page.icon(), "Open a save to start", self.page.description());
            // Both buttons, centred as a pair.
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - 214.) * 0.5).max(0.));
                {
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
                }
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
            let (chosen, cancel) = if let Some(src) = choices {
                use crate::import_picker::{badge, when};
                let mut order: Vec<_> = src.package.slots.iter().enumerate().collect();
                order.sort_by_key(|(_, s)| std::cmp::Reverse(s.timestamp));
                let cards: Vec<_> = order.into_iter().map(|(key, slot)| {
                    let (tag, name) = (badge(&src.package.slots, key), crate::privacy::slot(&slot.name).to_string());
                    let title = slot.mission.clone().unwrap_or_else(|| "Mission unknown".into());
                    let full = slot.timestamp.and_then(|v| Local.timestamp_opt(v, 0).single())
                        .map_or_else(|| "Save time unknown".into(), |d| d.format("%Y-%m-%d  %H:%M:%S %Z").to_string());
                    studio_ui::SaveCard {
                        key, tag,
                        when: when(slot.timestamp),
                        more: format!("{tag}\n{full}"),
                        cash: vec![],
                        source: None,
                        sample: src.sample,
                        icon: None,
                        find: format!("{title} {name} {full} {} {tag}", when(slot.timestamp)).to_lowercase(),
                        title, slot: name,
                    }
                }).collect();
                let line = format!("{}  ·  {} saves", src.visible_name(), cards.len());
                let head = studio_ui::Head { glyph: Icon::Folder, accent: ICE, title: "Choose a story slot", line: &line };
                let query = &mut self.slot_query;
                studio_ui::dialog(ctx, "choose-story-slot", 680., head, |ui| {
                    let chosen = studio_ui::save_list(ui, "slots", &cards, query, (ctx.screen_rect().height() - 300.).clamp(95., 470.));
                    let cancel = studio_ui::actions(ui, |ui| ui.button("Cancel").clicked());
                    (chosen, cancel || ui.input(|i| i.key_pressed(egui::Key::Escape)))
                }).inner
            } else {
                (None, true)
            };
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
            let steps: Vec<_> = self.draft.iter().flat_map(|d| d.steps()).map(|(place, what)| if what.is_empty() { place.to_owned() } else { what.to_owned() }).collect();
            let count = self.draft.as_ref().map_or(0, |d| d.count());
            let line = match count { 0 => "Your edits only exist in this window.".to_owned(), 1 => "1 change hasn’t been exported.".into(), n => format!("{n} changes haven’t been exported.") };
            let head = studio_ui::Head { glyph: Icon::File, accent: PINK, title: "Discard unexported changes?", line: &line };
            studio_ui::dialog(ctx, "discard-draft", 440., head, |ui| {
                for what in steps.iter().rev().take(4) {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(14., 18.), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3., PINK);
                        ui.add(egui::Label::new(RichText::new(what).color(WHITE)).truncate());
                    });
                }
                if steps.len() > 4 {
                    ui.weak(format!("and {} more", count - 4));
                }
                studio_ui::actions(ui, |ui| {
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
            let line = format!("{}  /  {}", item.group, item.category);
            let head = studio_ui::Head { glyph: catalog::preview_icon(&item.group), accent: ICE, title: &item.title, line: &line };
            studio_ui::dialog(ctx, "item-detail", 460., head, |ui| {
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
                        ui.label(RichText::new(&item.id).monospace().size(12.).color(MUTED));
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
                        let local = match item.group.as_str() {
                            "Clothing" => catalog::stills::available(&item.id.to_ascii_lowercase()),
                            "Hair" => item.owners.first().is_some_and(|owner|
                                catalog::stills::available(&format!("hair-{owner}-{}", item.id))),
                            _ => false,
                        };
                        let (credit, source) = if local {
                            ("Local render · Rockstar Games", "")
                        } else { catalog::image_reference(item) };
                        if !credit.is_empty() {
                            ui.label(RichText::new(credit).size(11.).color(MUTED));
                        }
                        if !source.is_empty() {
                            ui.hyperlink_to("Image source", source);
                        }
                    },
                );
                studio_ui::actions(ui, |ui| {
                    if item.group == "Outfits"
                        && WardrobePanel::has_preset(&item.id)
                        && self.draft.is_some()
                    {
                        open_wardrobe = primary(ui, "View in Wardrobe");
                    }
                    if item.group == "Hair" && self.draft.is_some() {
                        open_hair = primary(ui, "Preview in Appearance");
                    }
                    close = ui.button("Close").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
                });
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
            let head = studio_ui::Head { glyph: Icon::Sparkle, accent: ICE, title: "Your first edit", line: "Three steps from opening a save to exporting it." };
            let guide = studio_ui::dialog(ctx, "quick-guide", 760., head, |ui| {
                egui::ScrollArea::vertical().max_height((ctx.screen_rect().height()-230.).max(80.)).show(ui, |ui| {
                    Self::quick_guide(ui);
                    ui.add_space(10.);
                    ui.weak("With a save open, PS5 transfer is under Transfer in the side menu. Press Ctrl+K to search every editor.");
                });
                studio_ui::actions(ui, |ui| if primary(ui, "Got it") { self.guide_open = false; });
            });
            if guide.should_close() { self.guide_open = false; }
        }
        if self.credits {
            let head = studio_ui::Head { glyph: Icon::Sparkle, accent: PINK, title: "VIce Studio", line: concat!("Loomirr   /   v", env!("CARGO_PKG_VERSION"), "   /   Private preview") };
            let shown = studio_ui::dialog(ctx, "credits", 500., head, |ui| {
                ui.label("Built from game data, game-written saves and the research credited in CREDITS.md.");
                studio_ui::group(ui, "Artwork", |ui| {
                    ui.label("Logos and Cortez capture by Loomirr. GTA VI imagery © Rockstar Games / Take-Two Interactive.");
                    ui.label("Item previews from GTAFits, GTA Wiki, NiaMeowDB and other credited sources.");
                    ui.label("See assets/IMAGE-CREDITS.md for the photo indexes.");
                });
                studio_ui::group(ui, "Transfer", |ui| {
                    ui.hyperlink_to("GarlicTransfer by earthonion", "https://github.com/earthonion/GarlicTransfer");
                    ui.label("Credits and licenses are included in the app folder.");
                });
                studio_ui::actions(ui, |ui| ui.button("Close").clicked())
            });
            if shown.inner || shown.should_close() {
                self.credits = false;
            }
        }
        if let Some(error) = self.error.clone() {
            let head = studio_ui::Head { glyph: Icon::Wrench, accent: PINK, title: "Couldn’t complete that action", line: "Your save wasn’t changed." };
            studio_ui::dialog(ctx, "studio-error", 460., head, |ui| {
                ui.label(crate::privacy::message(&error));
                if studio_ui::actions(ui, |ui| primary(ui, "OK")) {
                    self.error = None;
                }
            });
        }
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        {
            crate::self_update::opened(ctx);
            // The other version is up. Unexported edits still get the usual question.
            if self.updates.poll(ctx) && !self.transfer.sending() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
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
        if crate::privacy::enabled() {
            egui::TopBottomPanel::bottom("privacy-footer").frame(Frame::NONE.fill(RAIL).inner_margin(Margin::symmetric(12,3))).show(ctx, |ui| {
                ui.colored_label(ICE, RichText::new("Privacy on").size(11.));
            });
        }
        if self.menu_fits(ctx) {
            self.top_strip(ctx);
            self.side_menu(ctx);
        } else {
            self.rail(ctx);
            self.header(ctx);
            self.bottom(ctx);
        }
        if self.pending().is_some() {
            self.transfer.clear_export();
        }
        let arrive=studio_ui::since_change(ctx,egui::Id::new("page-arrive"),(self.page.name(),self.draft.is_some()),0.3);
        let rise=egui::emath::TSTransform::from_translation(vec2(0.,7.*(1.-arrive)));
        if self.ocean_page(ctx){
            egui::CentralPanel::default().frame(Frame::NONE.fill(crate::ocean::NIGHT)).show(ctx,|ui|{
                ui.set_opacity(0.2+0.8*arrive);
                let Some(draft)=self.draft.as_mut() else{return};
                let changed=match self.page{
                    Page::Garage => {
                        self.garage.bind_document(self.document_view);
                        self.garage.ocean(ui, &mut draft.save, &draft.original,
                            self.source.as_ref().map(|source| (&source.package, draft.slot)))
                    },
                    Page::Wardrobe=>self.wardrobe.ocean(ui,&mut draft.save),
                    Page::Armory=>self.armory.ocean(ui,&mut draft.save,|ui|Self::page_help(ui,Page::Armory)),
                    Page::Appearance | Page::Character | Page::Pockets => {
                        let page = self.page;
                        let jason = match page {
                            Page::Appearance => self.appearance.is_jason(),
                            Page::Character => self.character.is_jason(),
                            _ => self.pockets.is_jason(),
                        };
                        let photo = (!studio_ui::focus_mode(ui.ctx())).then(|| studio_ui::page_art(ui.ctx(), page.name())).flatten();
                        let area = ui.max_rect();
                        crate::ocean::scene(ui, area, photo, Some(0.48), "CHARACTER",
                            if jason { "Jason" } else { "Lucia" }, page.name(), page.name(), true, |ui| {
                                Self::page_intro(ui, page);
                                match page {
                                    Page::Appearance => self.appearance.show(ui, &mut draft.save, &draft.original),
                                    Page::Character => self.character.show(ui, &mut draft.save),
                                    _ => self.pockets.show(ui, &mut draft.save),
                                }
                            })
                    }
                    _=>false
                };
                if changed{
                    let (place, what) = (self.page.name(), self.edit_note());
                    if let Some(draft) = self.draft.as_mut() { draft.changed_as(place, what); }
                    self.transfer.clear_export();
                    self.sync_wallet();
                    self.status="Edited draft · ready to export".into();
                }
            });
        }else if self.home_stage_fits(ctx){
            egui::CentralPanel::default().frame(Frame::NONE.fill(BG)).show(ctx,|ui|self.home_stage(ui));
        }else{
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(26, 20)))
            .show(ctx, |ui| {
                let r=ui.max_rect().expand2(vec2(26.,20.));
                let top=r;
                if !studio_ui::focus_mode(ctx) && (self.draft.is_some() || self.page != Page::Overview) && let Some((tex,own))=studio_ui::page_art(ctx,self.page.name()).map(|t|(t,true)).or_else(||catalog::texture(ctx,"studio-vice-city-night",SCREENSHOT).map(|t|(t,false))) {
                    studio_ui::crossfade(ui.painter(),egui::Id::new("page-photo"),Some(&tex),|p,tex|{
                        let uv=studio_ui::cover_uv(top.size(),tex,pos2(0.5,0.45),1.);
                        p.image(tex.id(),top,uv,if own {C::WHITE}else{C::from_rgb(157,142,175)});
                    });
                    let right=match self.page {Page::Completion=>214,_ if own=>84,_=>120};
                    studio_ui::contrast_overlay(ui.painter(),top,if own {249}else{222},right);
                    studio_ui::fade_down(ui.painter(),top,if own {0}else{60},if own {150}else{238});
                }
                crate::studio_ui::vice_scroll(
                    ui,
                    egui::ScrollArea::vertical()
                        .id_salt(("editor-scroll", self.document_view, self.page.name()))
                        .auto_shrink([false, false]),
                    |ui| {
                        let width = if self.page == Page::Overview && self.draft.is_none() && self.transfer.home_archives().is_empty() {
                            ui.available_width()
                        } else { ui.available_width().min(1290.) };
                        ui.vertical_centered(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 0.),
                                Layout::top_down(Align::Min).with_cross_justify(false),
                                |ui| {
                                    ui.set_width(width);
                                    ui.set_opacity(0.1+0.9*arrive);
                                    ui.with_visual_transform(rise,|ui| match self.page {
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
                                            let editing = self.ps5_editing();
                                            if let Some(path) = self.transfer.show(ui, editing.as_ref()) {
                                                self.imports = Some(
                                                    crate::import_picker::Picker::start(vec![path]),
                                                );
                                            }
                                            if self.transfer.take_send_request() {
                                                self.send_to_ps5();
                                            }
                                        }
                                        Page::Settings => {
                                            Self::page_intro(ui, Page::Settings);
                                            studio_ui::group(ui, "Intro & motion", |ui| {
                                                self.intro.settings(ui, self.home.steady());
                                                studio_ui::motion_setting(ui);
                                            });
                                            studio_ui::group(ui, "Privacy", crate::privacy::settings);
                                            studio_ui::group(ui, "Saves folder", |ui| self.transfer.settings(ui));
                                            #[cfg(windows)]
                                            studio_ui::group(ui, "Updates", |ui| {
                                                let wait = if self.transfer.sending() {
                                                    Some("Wait for the current transfer to finish.")
                                                } else {
                                                    self.unsaved().then_some("Export or discard your edits first.")
                                                };
                                                self.updates.show(ui, wait);
                                            });
                                        }
                                        Page::XboxBackups => {
                                            Self::page_intro(ui, Page::XboxBackups);
                                            self.xbox_backups.show(ui);
                                            #[cfg(windows)]
                                            if let Some(source) = self.xbox_backups.desk.open.take() {
                                                self.request(Action::Picked(source, 0));
                                            }
                                        }
                                    });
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
    let settle = std::env::var("VICE_STUDIO_CAPTURE_DELAY").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.);
    if ctx.cumulative_pass_nr() >= 12 && ctx.input(|i| i.time) >= settle {
        let id = egui::Id::new("test-view-captured");
        if !ctx.data(|d| d.get_temp::<bool>(id).unwrap_or_default()) {
            ctx.data_mut(|d| d.insert_temp(id, true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(40));
}
