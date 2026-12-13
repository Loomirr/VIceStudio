//! Home uses the same read-only slot scanner as drag and drop.
use super::*;
use crate::import_picker::{Highlight, Picker};
use egui::Pos2;
use std::{fs, io::Read};
#[path="home_import.rs"]
mod home_import;
use home_import::Imports;
#[path="home_signs.rs"]
mod home_signs;
#[path="home_library.rs"]
mod home_library;

#[derive(Clone,Copy,Default,PartialEq)]
enum LibraryView {
    #[default]
    Latest,
    Gallery,
    Timeline,
}

#[derive(Default)]
pub(super) struct Home {
    manual_index: Option<usize>,
    manual_start: usize,
    view: LibraryView,
    filter: String,
    pub(super) prefer_slot_photo: bool,
    pub(super) hide_guide: bool,
    customizing: bool,
    art_tab: u8,
    card_aspect: Option<f32>,
    concept: usize,
    art: Option<Art>,
    mark: std::cell::OnceCell<Option<egui::TextureHandle>>,
    selected: usize,
    scan: Option<(PathBuf, Picker)>,
}

fn shot_guide(ui: &mut egui::Ui, rect: Rect, concept: &mut usize, lettering: &mut Lettering) {
    let p = ui.painter_at(rect);
    let area = |left: f32, top: f32, right: f32, bottom: f32| {
        Rect::from_min_max(
            rect.min + vec2(rect.width() * left, rect.height() * top),
            rect.min + vec2(rect.width() * right, rect.height() * bottom),
        )
    };
    for (bounds, label, color) in [
        (area(0.02, 0.09, 0.51, 0.89), "TITLE", ICE),
        (area(0.59, 0.19, 0.87, 0.74), "SUBJECT", PINK),
    ] {
        p.rect_stroke(bounds, 6, Stroke::new(1.3, color), egui::StrokeKind::Inside);
        let tag = Rect::from_min_size(bounds.left_bottom()-vec2(0.,17.), vec2(60., 17.));
        p.rect_filled(tag, 4, color);
        p.text(tag.center(), egui::Align2::CENTER_CENTER, label, display(11.), BG);
    }
    ui.colored_label(MUTED,"Hide the HUD. Keep the left half dark and the subject in the pink box.");
    let ideas = [
        ("Sundown", "Cut a slanted VI out of a peach sunset. Split the bottom third into pink and blue reflections. Draw just the disc for the sidebar.",
         "At sunset, stand under a dark bridge. Put the last strip of sun between two palms on the right, just above the water. Keep the skyline near the middle.",
         "Shoot the same stretch of water twice. Catch a blue wake for the manual save and a pink sunset reflected in a mirror for the autosave."),
        ("Ocean Drive", "Sketch the stepped corner of a hotel in ice blue. Make the lit windows a pink I and add a single cream star over the roof.",
         "After rain, crouch beside a parked car on a neon hotel strip. Frame the building corner on the right, with the car roof leading toward the entrance.",
         "Take a close shot of the blue room number and a second of the pink key tag against the dashboard."),
        ("Photo finish", "Turn the V into the torn edge of a race ticket. Use a stripe of pink perforations for the I and stamp 06 into the corner.",
         "Park the RSX across the top of a parking ramp at dusk. Shoot from one level down, with the headlights just above the ramp on the right.",
         "Match the angle of a blue wheel rim to a red tail lamp. Fill the right half of each frame."),
        ("Beach patrol", "Draw the V as two planks of a lifeguard tower. Make its pink rescue float the I. Hand-paint the small ce like a beach sign.",
         "At dawn, line up a lifeguard tower with the rising sun. Stand in the shade of the boardwalk and put the stairs on the right.",
         "Pair the tower number in blue shade with a pink reflection on wet sand."),
        ("Fast lane", "Turn the VI into two lanes of a split highway. Use a dashed white centerline and a single pink exit arrow.",
         "Look down from an overpass at dusk. Follow the curve of the road to the right and catch the RSX under one streetlight.",
         "Use a close-up of the blue road sign and a matching shot of the taillights."),
        ("Last check-in", "Trace VI in ice-blue neon. Bend the pink underline into a roadside arrow. For the app icon, cut VI through a coral motel key tag.",
         "Park the RSX below a vacancy sign after rain. Get down to wheel height and let the reflections run toward you.",
         "Shoot the glowing tail lamp for the manual save and the neon sign for the autosave."),
        ("Marina", "Turn two sails into a V. Make the mast the I and slip a pink half sun behind it.",
         "Shoot through the shadow of a bridge at sunrise. Frame the boat on the right as it clears the pier.",
         "Pair a close-up of the bow with an overhead view of the wake."),
        ("Soundcheck", "Draw a VU meter in ice blue. Use one pink needle for the I and hand-letter STUDIO on a cassette label.",
         "Shoot from the back seat at blue hour. Leave the dashboard dark and catch a strip of skyline through the windshield.",
         "Pair the illuminated radio dial with a tight shot of the skyline in the mirror."),
        ("Low tide", "Draw the V as two reflections that break into ripples. Make the I a pink pier piling.",
         "Set the camera just above the water at dusk. Put the lit end of a pier on the right and keep the sky out of frame.",
         "Pair a pink reflection in the wake with a blue close-up of rope around a cleat."),
        ("Pit pass", "Cut the VI out of a blue pit pass. Run a hot pink barcode under the lettering and keep a tear-off corner.",
         "Frame the car through a half-open garage door. Put the front wheel in a stripe of sun and leave the left wall dark.",
         "Shoot a close-up of the caliper for the manual save and the brake lights for the autosave."),
        ("Red eye", "Draw two intersecting jet trails for the V. Add a pink runway light as the I and stamp STUDIO on a boarding stub.",
         "Get low beside the airport fence at sunset. Catch a plane banking into the upper right with a line of runway lights below it.",
         "Pair a silhouette of the tail fin with the runway lights reflected on a hood."),
        ("Channel 06", "Make the V a rooftop aerial over a rounded TV frame. Use a pink tuning needle for the I and trail the cable into the letters ce.",
         "At blue hour, frame a rooftop antenna against the bright strip above the skyline. Put the tower on the right and keep the foreground in shade.",
         "Pair red tower lights with a single blue apartment window."),
        ("Last wash", "Cut two foam streaks through a navy car wash token to make the V. Turn a pink coin slot into the I.",
         "Park just outside the wash at sunset. Stand in the shade and shoot along the wet side of the car, with the windshield on the right.",
         "Pair beads of water on the mirror with the wash sign reflected in the roof."),
        ("Night receipt", "Print VI in black on thermal paper. Stamp ce in pink. Tear the bottom edge at an angle for the sidebar icon.",
         "Shoot through a gas station window at night. Leave the window frame on the left and park the car at the far pump on the right.",
         "Pair a glowing pump number with a rear light reflected in glass."),
        ("Side B", "Draw an ice-blue vinyl record with a pink label. Cut the V out of the grooves and use the tonearm as the I. For the square icon, keep just the record and needle.",
         "Park outside a club at blue hour. Frame the entrance on the right through the car window, with the dark door pillar on the left.",
         "Fill the right side with a blue speaker grille for Manual and the pink ring of a tail lamp for Auto. Keep both circles the same size."),
        ("Take six", "Set VI in a black film frame. Leave six pink and blue sprocket holes along the edges and angle one corner like a strip of negative.",
         "Shoot through a parking deck opening at dusk. Keep the skyline inside the gap on the right. Let the concrete ceiling and pillars frame the shot.",
         "Take two frames from the same spot. Catch the RSX entering from the right, then leaving with a streak of red light."),
        ("Lucky six", "Make a tilted pink die with six dark pips. Connect the two rows into a VI for your small mark. Try a cream wordmark like a vintage hotel sign.",
         "Shoot across a pool after dark. Put a lit diving board or a striped umbrella on the right, leaving the left in deep blue shade.",
         "Match a blue pool tile number with pink light rippling over the same tile. Shoot both from directly above."),
        ("Rearview", "Use a blue rearview mirror as a frame. Draw the V with two reflections on the road and the I with a lit hotel tower. Keep the sunset pink.",
         "From a parked car at dusk, frame the skyline in the passenger mirror on the right. Leave the interior on the left in shadow.",
         "Without moving the camera, catch the blue city lights in the glass. Wait for a passing car to fill it with pink light for the second shot."),
        ("Room service", "Draw a navy hotel key fob with a cutout VI. Thread a pink cord through the top and loop it into ce.",
         "At night, shoot through a breezeway toward a cyan motel pool. Put the lit door and room number in the right third.",
         "Match a blue tile number in the pool with a pink door number under the walkway light."),
        ("Carbon copy", "Draw a cream parking stub with a pink VI punched through both layers. Offset the pale blue duplicate just below the tear.",
         "After rain, frame the RSX under a parking booth light from the passenger side. Leave the dark concrete wall on the left.",
         "Shoot the plate straight on, then capture the same plate upside down in a puddle. Use the reflection for the autosave."),
        ("Flyover", "Fold a paper plane from a Vice City street map. Let the creases form a V and add a single pink flight path for the I. Keep the app icon to three solid folds.",
         "From a garage roof, catch an aircraft just above the palms on the right at dusk. Let a dark overhang cover the left edge.",
         "Frame the same spot twice. Catch blue runway lights for the manual card and the red beacon against the sky for auto."),
        ("Deep end", "Make a V from the bent rails of a chrome pool ladder. Draw the I as a pink tile with a white 6. Add a rippled reflection only on the wide title.",
         "Get down to water level at a motel pool. Put the lit steps on the right and leave the left half in deep blue shade.",
         "Shoot a depth marker through still water and then again as a swimmer passes. Match the framing."),
        ("Last lap", "Turn a tachometer needle and its shadow into a V. Make the redline a pink I and use six chunky blue ticks around the dial.",
         "At night, frame the RSX from low behind the rear wheel. Put the brake light on the right and let the road disappear to the left.",
         "Match a wheel centre in cool shade with a red circular tail lamp. Keep both circles the same size."),
        ("Twin fins", "Draw a blue chrome V like a classic trunk badge. Turn the I into a narrow pink tail lamp. Hand-letter ce like a model name. Keep just VI on the icon.",
         "At dusk, park a classic coupe under a neon sign. Get down to trunk height. Put the rear corner on the right and leave dark asphalt on the left.",
         "Shoot the chrome badge with a blue reflection, then the same corner with the brakes lit. Keep both details in the upper half."),
        ("Collect call", "Loop a blue phone cord into a V. Use a pink handset for the I. Print STUDIO on a cream coin-return label.",
         "Frame a lit phone booth or storefront through a parked car window after dark. Use the door pillar as the dark left edge.",
         "Frame the same window twice. Catch Lucia in cool light and Jason in pink. Keep their eyes just above centre."),
        ("Icebox", "Carve VI into a tilted blue ice cube. Let a single pink drip underline ce. Save the frost texture for the large version.",
         "Stand in the shade of a filling station at noon. Frame a white cooler or glowing drinks machine on the right against a turquoise sky.",
         "Fill one frame with a blue grille and the next with a pink price label. Keep the bottom third clear for the save name."),
        ("Strike six", "Draw the V as two blue matchsticks with a single pink flame over the I. Put the small ce on the paper sleeve.",
         "At dusk, shoot through the open door of a diner. Put the brightest pink sign at the right edge of the window. Leave the booth on the left in shadow.",
         "Shoot the same chrome counter twice. Look for cold blue reflections first, then pink lights from a car outside."),
        ("Split fare", "Fold a turquoise cab receipt into a V and use a hot pink meter digit for the I. Put six little fare ticks under ce.",
         "Through a parked cab window, put the mirror on the right against the evening skyline. Keep the roofline level.",
         "Catch a face in a side mirror at dusk, then a pair of brake lights in the same glass after dark."),
        ("Six knots", "Make the V from two white wake lines on deep blue. Set a pink channel buoy between them as the I. Let ce trail behind like a boat name.",
         "From a low bridge, frame a boat turning away on the right at blue hour. Keep the wake near the centre line and the left bank in shade.",
         "Frame a blue mooring line and a pink life ring against the same dock. Keep the details high so the mission title clears them."),
    ];
    ui.add_space(3.);
    let copy=ui.horizontal_wrapped(|ui|{
        ui.label(RichText::new("Art direction").font(display(18.)).color(WHITE));
        let (sample,label)=match ideas[*concept].0 {
            "Twin fins"=>(Lettering::LastLap,"Last lap"),
            "Collect call"=>(Lettering::Vacancy,"Vacancy"),
            "Icebox"=>(Lettering::DeepEnd,"Deep end"),
            "Flyover"=>(Lettering::Flyover,"Flyover"),
            "Deep end"=>(Lettering::DeepEnd,"Deep end"),
            "Last lap"=>(Lettering::LastLap,"Last lap"),
            "Rearview"=>(Lettering::Rearview,"Rearview"),
            "Room service"=>(Lettering::Vacancy,"Vacancy"),
            "Carbon copy"=>(Lettering::PitPass,"Pit pass"),
            "Side B"=>(Lettering::SideB,"Side B"),
            "Take six"=>(Lettering::TakeSix,"Take six"),
            "Lucky six"=>(Lettering::Lucky,"Lucky six"),
            "Sundown"=>(Lettering::Sundown,"Sundown"),
            "Ocean Drive"=>(Lettering::OceanDrive,"Ocean Drive"),
            "Photo finish"=>(Lettering::PitPass,"Pit pass"),
            "Last check-in"=>(Lettering::Vacancy,"Vacancy"),
            "Marina"=>(Lettering::Marina,"Marina"),
            "Low tide"=>(Lettering::Waterline,"Waterline"),
            "Pit pass"|"Red eye"|"Night receipt"=>(Lettering::PitPass,"Pit pass"),
            "Channel 06"=>(Lettering::Channel,"Channel 06"),
            "Last wash"=>(Lettering::Waterline,"Waterline"),
            "Soundcheck"=>(Lettering::NightShift,"Night shift"),
            _=>(Lettering::BlueHour,"Blue Hour"),
        };
        if *concept >= 23 {
            ui.colored_label(ICE, "Sketch idea");
        } else if *lettering==sample {
            ui.colored_label(ICE,format!("Using {label}"));
        } else if ui.button(format!("Try {label}")).on_hover_text("Preview this title with your current photo").clicked(){
            *lettering=sample;
        }
        ui.button("Copy art brief").clicked()
    }).inner;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing=vec2(4.,4.);
        ui.spacing_mut().interact_size.y=24.;
        ui.spacing_mut().button_padding=vec2(8.,3.);
        for (i, idea) in ideas.iter().enumerate().skip(23).rev() {
            ui.selectable_value(concept, i, idea.0);
        }
    });
    ui.collapsing("More art ideas", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing=vec2(4.,4.);
            ui.spacing_mut().interact_size.y=24.;
            for (i, idea) in ideas.iter().enumerate().take(23).rev() {
                ui.selectable_value(concept,i,idea.0);
            }
        });
    });
    let (name, mark, banner, pair) = ideas[*concept];
    studio_ui::accent_card(ui, PINK, |ui| {
        for (label, text) in [("01   WORDMARK    1600 × 320   PNG", mark), ("02   COVER    3200 × 1200", banner), ("03   SAVE CARDS    1280 × 720", pair)] {
            ui.label(RichText::new(label).monospace().size(12.).color(ICE));
            ui.label(text);
        }
    });
    if copy {
            ui.ctx().copy_text(format!("{name}\nWordmark.png  ·  1600 × 320 transparent\n{mark}\nHome.jpg  ·  3200 × 1200\n{banner}\nManual.jpg and Auto.jpg  ·  1280 × 720\n{pair}\nTurn off the HUD. Keep the left half dark and the subject on the right."));
    }
}

struct Art {
    imports: Imports,
    crops: std::collections::BTreeMap<String,Framing>,
    photos: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    scenes: Vec<(&'static str, egui::TextureHandle)>,
    current: usize,
    cards: [Option<egui::TextureHandle>; 2],
    originals: [Option<egui::TextureHandle>; 2],
    portraits: Imports,
    logo: Option<egui::TextureHandle>,
    lettering: Lettering,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
enum Lettering {
    Flyover,
    DeepEnd,
    LastLap,
    Rearview,
    SideB,
    TakeSix,
    Lucky,
    Sundown,
    OceanDrive,
    BlueHour,
    PitPass,
    Marina,
    NightShift,
    Vacancy,
    Waterline,
    Channel,
    Custom,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HomeStyle {
    #[serde(default)]
    imports: [Option<String>;2],
    #[serde(default)]
    portraits: [Option<String>;2],
    #[serde(default)]
    crops: std::collections::BTreeMap<String,Framing>,
    title: Lettering,
    backdrop: String,
    #[serde(default)]
    timeline: bool,
    #[serde(default)]
    gallery: bool,
    #[serde(default)]
    prefer_slot_photo: bool,
    #[serde(default)]
    hide_guide: bool,
}

#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
struct Framing {zoom:f32,x:f32,y:f32}
impl Framing {
    fn initial(name:&str)->Self{
        if name=="Motor club"{Self{zoom:1./0.56,x:0.75,y:0.47}}
        else {Self{zoom:1.,x:0.6,y:0.53}}
    }
    fn uv(self,ratio:f32,motor:bool)->Rect{
        let size=vec2(ratio.min(1.),ratio.recip().min(1.))/self.zoom.clamp(1.,3.);
        let pos=if motor{pos2(self.x-size.x,self.y-size.y*0.5)}
            else{pos2((1.-size.x)*self.x,(1.-size.y)*self.y)};
        Rect::from_min_size(pos2(pos.x.clamp(0.,1.-size.x),pos.y.clamp(0.,1.-size.y)),size)
    }
    fn pan(&mut self,ratio:f32,motor:bool,delta:egui::Vec2){
        let r=self.uv(ratio,motor);
        let size=r.size();
        let offset=r.min-delta*size;
        let x=offset.x.clamp(0.,1.-size.x);
        let y=offset.y.clamp(0.,1.-size.y);
        if size.x<1.{self.x=if motor{x+size.x}else{x/(1.-size.x)};}
        if size.y<1.{self.y=if motor{y+size.y*0.5}else{y/(1.-size.y)};}
    }
}

impl HomeStyle {
    fn read(path: &std::path::Path) -> Option<Self> {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 4096 {
            return None;
        }
        serde_json::from_reader(fs::File::open(path).ok()?.take(4097)).ok()
    }
    fn store(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut temp = tempfile::NamedTempFile::new_in(
            path.parent().ok_or(std::io::ErrorKind::InvalidInput)?,
        )?;
        temp.write_all(&serde_json::to_vec(self)?)?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }
}

impl Lettering {
    fn paint(self, ui: &egui::Ui, area: Rect, image: Option<&egui::TextureHandle>) {
        let p = ui.painter_at(area);
        let h = area.height().min(area.width() / if matches!(self,Self::SideB|Self::Rearview|Self::Flyover) {5.4}else{4.95});
        let origin = area.left_center() - vec2(0., h / 2.);
        if self == Self::Custom
            && let Some(tex) = image
        {
            let height = area.height().min(area.width() / tex.aspect_ratio());
            p.image(
                tex.id(),
                Rect::from_min_size(
                    area.left_center() - vec2(0., height / 2.),
                    vec2(height * tex.aspect_ratio(), height),
                ),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
            return;
        }
        let poster = |size| FontId::new(size, egui::FontFamily::Name("poster".into()));
        let anchor = egui::Align2::LEFT_CENTER;
        match self {
            Self::DeepEnd | Self::LastLap | Self::Flyover | Self::Rearview | Self::SideB | Self::TakeSix | Self::Lucky => home_signs::studio_mark(ui,origin,h,area,self),
            Self::Sundown | Self::OceanDrive => home_signs::paint(ui,origin,h,area,self==Self::Sundown),
            Self::Channel => {
                let at=|x:f32,y:f32|origin+vec2(x*h,y*h);
                let wire=Stroke::new((h*0.043).max(0.9),ICE);
                let tv=Rect::from_min_max(at(0.025,0.27),at(1.04,0.94));
                p.add(egui::Shape::line(vec![at(0.2,0.035),at(0.48,0.32),at(0.81,0.035)],wire));
                p.rect(tv,h*0.14,BG,wire,egui::StrokeKind::Inside);
                p.rect_filled(Rect::from_min_max(at(0.11,0.35),at(0.77,0.86)),h*0.075,ICE);
                p.text(at(0.44,0.59),egui::Align2::CENTER_CENTER,"06",poster(h*0.48),BG);
                p.circle_filled(at(0.89,0.465),0.065*h,PINK);
                for y in [0.665,0.75] {
                    p.line_segment([at(0.825,y),at(0.945,y)],Stroke::new((0.023*h).max(0.8),WHITE));
                }
                let title=p.text(at(1.17,0.395),anchor,"VICE STUDIO",poster(0.745*h),WHITE);
                let end=(1.17+title.width()/h.max(0.01)).min(4.89);
                for i in 0..32 {
                    let x=1.19+(end-1.22)*i as f32/31.;
                    let color=if i==22{PINK}else{ICE};
                    let top=if i==22{0.70}else if i%5==0{0.78}else{0.855};
                    p.line_segment([at(x,top),at(x,0.94)],Stroke::new((h*if i==22{0.059}else{0.026}).max(0.75),color));
                }
            }
            Self::Vacancy => {
                // Roadside sign. Draw in title units so the small style tile scales with Home.
                let at = |x: f32, y: f32| origin + vec2(x * h, y * h);
                let cream = C::from_rgb(255, 249, 218);
                let tube = |path: Vec<Pos2>, color: C| {
                    for (weight, opacity) in [(0.12, 0.14), (0.064, 0.35), (0.036, 1.)] {
                        p.add(egui::Shape::line(path.clone(), Stroke::new(
                            (h * weight).max(0.6), color.gamma_multiply(opacity))));
                    }
                };
                tube(vec![at(0.04,0.77),at(0.26,0.13),at(0.73,0.13)],ICE);
                let star=at(0.48,0.35);
                for (i, radius) in [0.28,0.15,0.29,0.15].into_iter().enumerate() {
                    let dir=egui::Vec2::angled(i as f32*std::f32::consts::FRAC_PI_4);
                    for sign in [-1.,1.] {
                        let wing=dir.rot90()*0.045*h;
                        p.add(egui::Shape::convex_polygon(vec![star-wing,star+dir*radius*h*sign,star+wing],cream,Stroke::NONE));
                    }
                }
                p.circle_filled(star,h*0.058,PINK);
                let sign=p.text(at(0.81,0.40),anchor,"VICE STUDIO",poster(h*0.795),cream);
                let end=(0.81+sign.width()/h).min(4.88);
                tube(vec![at(0.28,0.73),at(0.06,0.84),at(0.29,0.965)],PINK);
                tube(vec![at(0.09,0.84),at(end-0.012,0.84),at(end+0.12,0.57)],PINK);
                for i in 0..4 {
                    p.circle_filled(at(0.325+0.105*i as f32,0.695),0.025*h,ICE);
                }
            }
            Self::PitPass => {
                // Type and ticket perforations scale together, including the style picker.
                let at=|x:f32,y:f32|origin+vec2(x*h,y*h);
                let paper=C::from_rgb(181,232,255);
                let ticket=Rect::from_min_max(at(0.,0.03),at(4.78,0.96));
                p.rect_filled(ticket,h*0.075,paper);
                p.text(at(0.12,0.42),anchor,"VICE STUDIO",poster(h*0.74),BG);
                let rail=Rect::from_min_max(at(0.12,0.79),at(3.83,0.88));
                p.rect_filled(rail,0,BG);
                for i in 0..3 {
                    let x=0.13+0.16*i as f32;
                    p.add(egui::Shape::convex_polygon(vec![at(x,0.88),at(x+0.06,0.79),at(x+0.17,0.79),at(x+0.11,0.88)],PINK,Stroke::NONE));
                }
                for i in 0..10{
                    let y=0.07+i as f32*0.09;
                    p.line_segment([at(3.97,y),at(3.97,y+0.045)],Stroke::new((h*0.017).max(1.),BG));
                }
                for y in [0.03,0.96]{p.circle_filled(at(3.97,y),h*0.075,BG);}
                p.rect_filled(Rect::from_min_max(at(4.07,0.10),at(4.69,0.89)),h*0.035,PINK);
                p.text(at(4.38,0.40),egui::Align2::CENTER_CENTER,"06",poster(h*0.52),BG);
                for x in [0.,0.035,0.085,0.14,0.165,0.23,0.285,0.315,0.39,0.44,0.47]{
                    p.line_segment([at(4.14+x,0.67),at(4.14+x,0.82)],Stroke::new((0.018*h).max(0.7),BG));
                }
            }
            Self::Marina => {
                // A two-sail pennant and the wake beneath the lettering.
                let at = |x: f32, y: f32| origin + vec2(x * h, y * h);
                let ivory = C::from_rgb(255, 248, 226);
                p.circle_filled(at(0.68, 0.34), 0.255 * h, PINK);
                for (a, b, c, ink) in [
                    ((0.04, 0.70), (0.60, 0.02), (0.42, 0.70), ICE),
                    ((0.50, 0.70), (0.62, 0.18), (0.91, 0.70), ivory),
                    ((0.01, 0.76), (1.00, 0.76), (0.74, 0.89), PINK),
                ] {
                    p.add(egui::Shape::convex_polygon(
                        vec![at(a.0, a.1), at(b.0, b.1), at(c.0, c.1)],
                        ink,
                        Stroke::NONE,
                    ));
                }
                let title = p.text(
                    at(1.11, 0.385),
                    anchor,
                    "VICE STUDIO",
                    poster(h * 0.78),
                    ivory,
                );
                let length = (title.width() / h).min(3.78);
                for (y, offset, color) in [(0.81, 0., ICE), (0.91, 0.46, PINK)] {
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            at(1.09 + offset, y),
                            at(1.11 + length, y),
                            at(1.07 + offset, y + 0.058),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                }
            }
            Self::NightShift => {
                // An offset, two-ink print with a separate sign for the subtitle.
                let title = area.left_center() + vec2(0., -h * 0.04);
                p.text(
                    title + vec2(h * 0.042, h * 0.043),
                    anchor,
                    "VIce",
                    poster(h * 1.11),
                    PINK,
                );
                let letters = p.text(
                    title,
                    anchor,
                    "VIce",
                    poster(h * 1.11),
                    C::from_rgb(255, 246, 223),
                );
                let sign = Rect::from_min_size(
                    letters.right_center() + vec2(h * 0.2, -h * 0.202),
                    vec2(h * 1.89, h * 0.49),
                );
                p.rect_filled(sign, h * 0.077, BG);
                p.rect_stroke(
                    sign,
                    h * 0.077,
                    Stroke::new((h * 0.026).max(1.), ICE),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    sign.center(),
                    egui::Align2::CENTER_CENTER,
                    "S T U D I O",
                    display(h * 0.29),
                    ICE,
                );
                let c = sign.right_top() - vec2(h * 0.1, h * 0.08);
                for v in [vec2(0., h * 0.18), vec2(h * 0.12, 0.)] {
                    p.line_segment([c - v, c + v], Stroke::new((h * 0.035).max(1.), PINK));
                }
            }
            Self::Waterline => {
                let center = area.left_center() - vec2(0., h * 0.04);
                let seam = center.y + h * 0.08;
                let mut top = area;
                top.max.y = seam;
                let mut bottom = area;
                bottom.min.y = seam + (h * 0.038).max(1.);
                let title =
                    p.with_clip_rect(top)
                        .text(center, anchor, "VICE STUDIO", poster(h), ICE);
                p.with_clip_rect(bottom).text(
                    center + vec2(h * 0.046, 0.),
                    anchor,
                    "VICE STUDIO",
                    poster(h),
                    PINK,
                );
                p.add(studio_ui::gradient_box(
                    Rect::from_min_size(
                        origin + vec2(0., h * 0.925),
                        vec2(title.width() + h * 0.06, h * 0.045),
                    ),
                    1.,
                ));
            }
            _ => studio_ui::home_wordmark(ui, origin - vec2(0., h * 0.07), "VIce Studio", h),
        }
    }
}

impl Home {
    pub(super) fn mark(&self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        self.mark
            .get_or_init(|| {
                let custom = std::env::current_exe()
                    .ok()
                    .and_then(|p| artwork(&p.parent()?.join("Artwork/Monogram.png")));
                custom
                    .and_then(|bytes| catalog::local_art(ctx, "home-monogram", &bytes))
                    .or_else(|| {
                        catalog::texture(
                            ctx,
                            "studio-icon",
                            include_bytes!("../assets/art/app-icon.png"),
                        )
                    })
            })
            .as_ref()
    }
    #[cfg(feature = "ui-capture")]
    pub(super) fn awaiting_slots(&self) -> bool {
        self.scan
            .as_ref()
            .is_some_and(|(_, picker)| picker.is_loading())
    }
    pub(super) fn clear_scan(&mut self) {
        self.manual_start = 0;
        self.manual_index = None;
        self.scan = None;
        self.filter.clear();
    }
}

// Only read a bounded local raster. Missing or malformed art falls back to the bundled design.
fn artwork(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 16 << 20 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take((16 << 20) + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16 << 20 {
        return None;
    }
    let header = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        header.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return None;
    }
    let (w, h) = header.into_dimensions().ok()?;
    (w > 0 && h > 0 && w <= 8192 && h <= 4096 && u64::from(w) * u64::from(h) <= 16_777_216)
        .then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_photo_click_never_opens_a_slot() {
        use egui::{Event, Modifiers, PointerButton, RawInput};
        let ctx = egui::Context::default();
        studio_ui::configure(&ctx);
        let slot = Highlight {
            timestamp: Some(1), latest: true, title: "Test", name: "SARC0002",
            time: "Dec 11, 2026   21:54:03 -05:00", manual: true,
            icon: None, fingerprint: "000000000002", index: 2,
        };
        let draw = |events| {
            let mut action = (false, false);
            let raw = RawInput { events, screen_rect:Some(Rect::from_min_size(Pos2::ZERO, vec2(480.,360.))), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let (page, add) = slot_card(ui, &slot, None, Framing::initial("Manual"), false, true, false, None, Some(300.));
                    action = (page.is_some(), add);
                });
            });
            action
        };
        draw(vec![]);
        for (pos, expected) in [(pos2(425.,30.), (false,true)), (pos2(120.,130.), (true,false))] {
            draw(vec![Event::PointerMoved(pos)]);
            let click = |pressed| Event::PointerButton { pos, button:PointerButton::Primary, pressed, modifiers:Modifiers::default() };
            draw(vec![click(true)]);
            assert_eq!(draw(vec![click(false)]), expected);
        }
    }
    #[test]
    fn home_framing_stays_on_photo(){
        for (name,motor) in [("Motor club",true),("Cover",false)]{
            for ratio in [0.21,0.97,1.,2.29,4.1]{
                for zoom in [0.,1.,1.6,3.,4.]{
                    let mut f=Framing::initial(name);
                    f.zoom=zoom;
                    for d in [-10.,0.,10.]{
                        f.pan(ratio,motor,vec2(d,-d));
                        let r=f.uv(ratio,motor);
                        assert!(r.left()>=0.&&r.top()>=0.&&r.right()<=1.&&r.bottom()<=1.);
                        assert!((r.aspect_ratio()-ratio).abs()<0.0001);
                    }
                }
            }
        }
    }

    #[test]
    fn home_preferences_roundtrip_and_bad_file_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vice-home.json");
        assert!(HomeStyle::read(&path).is_none());
        for title in [
            Lettering::Rearview, Lettering::SideB, Lettering::TakeSix, Lettering::Lucky,
            Lettering::Sundown,
            Lettering::OceanDrive,
            Lettering::BlueHour,
            Lettering::PitPass,
            Lettering::Marina,
            Lettering::NightShift,
            Lettering::Vacancy,
            Lettering::Waterline,
            Lettering::Channel,
            Lettering::Custom,
        ] {
            HomeStyle {
                imports: Default::default(),
                portraits: Default::default(),
                crops:[("Motor club".to_string(),Framing::initial("Motor club"))].into(),
                title,
                backdrop: "Motor club".into(),
                timeline: true,
                gallery: false,
                prefer_slot_photo: true,
                hide_guide: true,
            }
            .store(&path)
            .unwrap();
            let prefs = HomeStyle::read(&path).unwrap();
            assert_eq!(prefs.title, title);
            assert_eq!(prefs.crops["Motor club"].x,0.75);
            assert_eq!(prefs.backdrop, "Motor club");
            assert!(prefs.timeline && prefs.hide_guide && prefs.prefer_slot_photo);
        }
        fs::write(&path, br#"{"title":"BlueHour","backdrop":"After hours"}"#).unwrap();
        let legacy = HomeStyle::read(&path).unwrap();
        assert!(!legacy.timeline && !legacy.hide_guide && !legacy.prefer_slot_photo);
        assert!(legacy.crops.is_empty());
        fs::write(&path, b"broken").unwrap();
        assert!(HomeStyle::read(&path).is_none());
    }
    #[test]
    fn home_art_reload_replaces_image_under_same_name() {
        let ctx = egui::Context::default();
        let a = catalog::local_art(&ctx, "Home.jpg", SCREENSHOT).unwrap();
        let b = catalog::local_art(
            &ctx,
            "Home.jpg",
            include_bytes!("../assets/art/app-icon.png"),
        )
        .unwrap();
        assert_ne!(a.id(), b.id());
        assert_ne!(a.size(), b.size());
    }
    #[test]
    fn timeline_photo_is_separate_bounded_and_never_overwritten() {
        assert!(slot_photo_path("../archive.zip").is_err());
        assert!(
            slot_photo_path("deadbeefabcd")
                .unwrap()
                .ends_with("Artwork/Slots/deadbeefabcd.png")
        );
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("Slots/preview.png");
        fs::write(&input, SCREENSHOT).unwrap();
        let bytes = save_slot_photo(&input, &output).unwrap();
        let ctx=egui::Context::default();
        let mut art=Art::load(&ctx,None);
        let texture=catalog::local_art(&ctx,"deadbeefabcd",&bytes).unwrap();
        art.photos.insert("deadbeefabcd".into(),Some(texture.clone()));
        art.photos.insert("deadbeefabce".into(),None);
        assert_eq!(art.slot_photo(&ctx,"deadbeefabcd").unwrap().id(),texture.id());
        assert!(art.slot_photo(&ctx,"deadbeefabce").is_none());
        assert_eq!(image::image_dimensions(&output).unwrap(), (800, 450));
        assert!(fs::read(&input).unwrap() == SCREENSHOT);
        fs::write(&input, include_bytes!("../assets/art/app-icon.png")).unwrap();
        assert!(save_slot_photo(&input, &output).is_err());
        assert!(fs::read(&output).unwrap() == bytes);
        fs::write(&input, b"bad").unwrap();
        assert!(save_slot_photo(&input, &dir.path().join("absent.png")).is_err());
    }

    #[test]
    fn home_art_allows_local_rasters_and_rejects_wrong_formats_and_oversized_images() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Wordmark.png");
        assert!(artwork(&path).is_none());
        for bytes in [
            SCREENSHOT,
            include_bytes!("../assets/art/app-icon.png").as_slice(),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(artwork(&path).unwrap().len(), bytes.len());
        }
        fs::write(&path, b"not artwork").unwrap();
        assert!(artwork(&path).is_none());
        fs::File::create(&path)
            .unwrap()
            .set_len((16 << 20) + 1)
            .unwrap();
        assert!(artwork(&path).is_none());
    }
}

impl Art {
    fn load(ctx: &egui::Context, prefs: Option<HomeStyle>) -> Self {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("Artwork")));
        let custom =
            |name: &str| catalog::local_art(ctx, name, &artwork(&dir.as_ref()?.join(name))?);
        let mut scenes = vec![];
        for (title, image) in [
            ("Cover", custom("Home.jpg").or_else(|| custom("Home.png"))),
            (
                "After hours",
                catalog::texture(ctx, "studio-vice-city-night", SCREENSHOT),
            ),
            (
                "Motor club",
                catalog::texture(
                    ctx,
                    "home-emerus",
                    include_bytes!("../assets/art/emerus.jpg"),
                ),
            ),
            (
                "Waterfront",
                custom("Waterfront.jpg").or_else(|| custom("Waterfront.png")),
            ),
            ("Motel", custom("Motel.jpg").or_else(|| custom("Motel.png"))),
        ] {
            if let Some(tex) = image {
                scenes.push((title, tex));
            }
        }
        let imports = Imports::new(prefs.as_ref().map(|s|s.imports.clone()).unwrap_or_default());
        let imported = |index| catalog::local_art(ctx, "home-import", &imports.read(dir.as_ref()?,index)?);
        if let Some(tex)=imported(0){scenes.push(("My shot",tex));}
        let current = prefs
            .as_ref()
            .and_then(|p| scenes.iter().position(|(title, _)| *title == p.backdrop))
            .unwrap_or_default();
        #[cfg(feature = "ui-capture")]
        let current = if matches!(std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref(),Ok("Home Last Lap"|"Home Drive"|"Home Pit"|"Home Gallery"|"Home Take")) {
            scenes
                .iter()
                .position(|(name, _)| *name == "Motor club")
                .unwrap_or(current)
        } else {
            current
        };
        let logo = imported(1).or_else(||custom("Wordmark.png"));
        let lettering = if let Some(pref) = prefs.as_ref()
            && (pref.title != Lettering::Custom || logo.is_some())
        {
            pref.title
        } else if logo.is_some() {
            Lettering::Custom
        } else {
            Lettering::Flyover
        };
        #[cfg(feature = "ui-capture")]
        let lettering = match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            Ok("Home Flyover"|"Home Flyover Guide") => Lettering::Flyover,
            Ok("Home Last Lap") => Lettering::LastLap,
            Ok("Home Deep End") => Lettering::DeepEnd,
            Ok("Home Side B"|"Home Side Guide") => Lettering::SideB,
            Ok("Home Rearview"|"Home Rearview Guide"|"Home Earlier") => Lettering::Rearview,
            Ok("Home Gallery"|"Home Take") => Lettering::TakeSix,
            Ok("Home Lucky") => Lettering::Lucky,
            Ok("Home Pit") => Lettering::PitPass,
            Ok("Home Ocean" | "Home Ocean Guide") => Lettering::OceanDrive,
            Ok("Home Sundown" | "Home Sundown Guide") => Lettering::Sundown,
            Ok("Home Night") => Lettering::NightShift,
            Ok("Home Motel" | "Home Motel Guide") => Lettering::Vacancy,
            Ok("Home Marina") | Ok("Home Timeline") => Lettering::Marina,
            Ok("Home Waterline") => Lettering::Waterline,
            Ok("Home Channel" | "Home Channel Guide") => Lettering::Channel,
            _ => lettering,
        };
        let portraits=Imports::new(prefs.as_ref().map(|s|s.portraits.clone()).unwrap_or_default());
        let originals=[
            custom("Manual.jpg").or_else(||custom("Manual.png")).or_else(||catalog::texture(ctx,"Lucia",LUCIA)),
            custom("Auto.jpg").or_else(||custom("Auto.png")).or_else(||catalog::texture(ctx,"Jason",JASON)),
        ];
        let cards=std::array::from_fn(|i|dir.as_ref()
            .and_then(|p|portraits.read_photo(p,i))
            .and_then(|b|catalog::local_art(ctx,"card-import",&b))
            .or_else(||originals[i].clone()));
        Self {
            imports, portraits, originals, cards,
            crops:prefs.map(|p|p.crops).unwrap_or_default(),
            photos: Default::default(),
            scenes,
            current,
            logo,
            lettering,
        }
    }
}

impl Art {
    fn backdrop(&self, ui: &egui::Ui, r: Rect) {
        let w = r.width();
        let p = ui.painter_at(r);
        p.rect_filled(r, 12, PANEL);
        if let Some((name, tex)) = self.scenes.get(self.current) {
            let ratio = r.aspect_ratio() / tex.aspect_ratio();
            let motor = *name == "Motor club";
            let uv=self.crops.get(*name).copied().unwrap_or_else(||Framing::initial(name)).uv(ratio,motor);
            p.add(egui::epaint::RectShape::filled(r, 12, C::WHITE).with_texture(tex.id(), uv));
        }
        let mut shade = egui::Mesh::default();
        for (i, (pos, alpha)) in [(0., 249u8), (0.26, 226), (0.52, 83), (0.87, 0)]
            .into_iter()
            .enumerate()
        {
            let x = r.left() + w * pos;
            for y in [r.top(), r.bottom()] {
                shade.colored_vertex(pos2(x, y), C::from_rgba_unmultiplied(12, 11, 24, alpha));
            }
            if i > 0 {
                let k = 2 * i as u32;
                shade.add_triangle(k - 2, k - 1, k);
                shade.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(egui::Shape::mesh(shade));
        p.rect_stroke(r, 12, Stroke::new(1., EDGE), egui::StrokeKind::Inside);
    }
}

impl Studio {
    pub(super) fn home_banner(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let compact = w < 630. || ui.ctx().screen_rect().height() < 760.;
        let h = if compact {
            if ui.ctx().screen_rect().height() < 650. {
                155.
            } else {
                178.
            }
        } else {
            (w * 0.212).clamp(228., 284.)
        };
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let art = self.home.art.get_or_insert_with(|| {
            let prefs = std::env::current_exe()
                .ok()
                .and_then(|p| HomeStyle::read(&p.with_file_name("vice-home.json")));
            if let Some(style) = prefs.as_ref() {
                self.home.view = if style.gallery {LibraryView::Gallery} else if style.timeline {LibraryView::Timeline} else {LibraryView::Latest};
                self.home.prefer_slot_photo = style.prefer_slot_photo;
                self.home.hide_guide = style.hide_guide;
            }
            Art::load(ui.ctx(), prefs)
        });
        if !self.home.customizing && self.home.art_tab != 2 {
            self.home.concept = match art.lettering {
                Lettering::Flyover => 20,
                Lettering::DeepEnd => 21,
                Lettering::LastLap => 22,
                Lettering::SideB => 14, Lettering::TakeSix => 15, Lettering::Lucky => 16, Lettering::Rearview => 17,
                Lettering::Sundown => 0, Lettering::OceanDrive => 1, Lettering::Marina => 6,
                Lettering::Vacancy => 5, Lettering::PitPass => 9, Lettering::Waterline => 8,
                Lettering::Channel => 11, Lettering::NightShift => 7, _=>self.home.concept,
            };
        }
        let p = ui.painter_at(r);
        art.backdrop(ui, r);
        let left = r.left() + if compact { 19. } else { 34. };
        let tight = h < 170.;
        let y = r.center().y
            - if tight {
                69.
            } else if compact {
                79.
            } else {
                103.
            };
        p.add(studio_ui::gradient_box(
            Rect::from_min_size(pos2(left, y + 6.), vec2(36., 3.)),
            1.5,
        ));
        p.text(
            pos2(left + 46., y),
            egui::Align2::LEFT_TOP,
            if w < 472. {
                "STORY SAVE EDITOR"
            } else {
                "GRAND THEFT AUTO VI    /    STORY SAVES"
            },
            FontId::monospace(11.5),
            ICE,
        );
        let text_h: f32 = if tight {
            43.
        } else if compact {
            56.
        } else {
            (w * 0.082).clamp(74.,94.)
        };
        let reserve = if w >= 472. { 150. } else { 58. };
        let title = Rect::from_min_size(
            pos2(left, y + 21.),
            vec2((r.right() - left - reserve).max(1.), text_h),
        );
        art.lettering.paint(ui, title, art.logo.as_ref());
        if art.scenes.len() > 1 && w >= 390. {
            let n = art.scenes.len();
            let full = w >= 600.;
            let pos = r.right_bottom() - vec2(16., 14.);
            let strip = if w >= 780. && w >= n as f32 * 55. + 545. { n as f32 * 55. } else { 0. };
            let area = Rect::from_min_max(
                pos - vec2(
                    if full { 158. + strip } else { 68. },
                    if strip > 0. { 42. } else { 33. },
                ),
                pos,
            );
            p.rect_filled(area, 9, C::from_rgba_unmultiplied(12, 11, 24, 222));
            p.rect_stroke(
                area,
                9,
                Stroke::new(1., C::from_white_alpha(75)),
                egui::StrokeKind::Inside,
            );
            if full {
                p.text(
                    area.center() - vec2(strip * 0.5, 0.),
                    egui::Align2::CENTER_CENTER,
                    art.scenes[art.current].0,
                    display(13.),
                    WHITE,
                );
            }
            if strip > 0. {
                for (index, (name, tex)) in art.scenes.iter().enumerate() {
                    let tile = Rect::from_min_size(
                        area.min + vec2(120. + 55. * index as f32, 6.),
                        vec2(49., 30.),
                    );
                    let button = ui
                        .interact(
                            tile,
                            ui.make_persistent_id(("scene-thumb", index)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(*name);
                    button.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("Preview {name}"),
                        )
                    });
                    let ratio = tile.aspect_ratio() / tex.aspect_ratio();
                    let size = vec2(ratio.min(1.), ratio.recip().min(1.));
                    let uv = if *name == "Motor club" {
                        Rect::from_center_size(pos2(0.47, 0.47), size * 0.56)
                    } else {
                        Rect::from_center_size(pos2(0.5, 0.5), size)
                    };
                    p.add(
                        egui::epaint::RectShape::filled(tile, 5, C::WHITE)
                            .with_texture(tex.id(), uv),
                    );
                    let border = if index == art.current {
                        ICE
                    } else if button.hovered() || button.has_focus() {
                        PINK
                    } else {
                        EDGE
                    };
                    p.rect_stroke(tile, 5, Stroke::new(1.5, border), egui::StrokeKind::Inside);
                    if button.clicked() {
                        art.current = index;
                    }
                }
            }
            for (dir, caption, label) in [(-1, "‹", "Previous backdrop"), (1, "›", "Next backdrop")]
            {
                let x = if dir < 0 {
                    area.left() + 17.
                } else {
                    area.right() - 17.
                };
                let hit = Rect::from_center_size(pos2(x, area.center().y), vec2(32., 32.));
                let resp = ui
                    .interact(hit, ui.make_persistent_id(label), Sense::click())
                    .on_hover_text(label)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                let hot = resp.hovered() || resp.has_focus();
                if hot {
                    p.rect_filled(hit.shrink(2.), 7, PANEL);
                }
                p.text(
                    hit.center() - vec2(0., 2.),
                    egui::Align2::CENTER_CENTER,
                    caption,
                    display(24.),
                    if hot { PINK } else { ICE },
                );
                if resp.clicked() {
                    art.current = (art.current as i32 + dir).rem_euclid(n as i32) as usize;
                }
            }
        }
        {
            let icon_only = w < 472.;
            let width = if icon_only {34.} else {110.};
            let hit = Rect::from_min_size(r.right_top() + vec2(-width-12., 14.), vec2(width, 31.));
            let button = ui
                .interact(hit, ui.make_persistent_id("customize-home"), Sense::click())
                .on_hover_text("Customize Home")
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Customize Home")
            });
            let hot = button.hovered() || button.has_focus();
            p.rect_filled(hit, 9, C::from_rgba_unmultiplied(12, 11, 24, 222));
            p.rect_stroke(
                hit,
                9,
                Stroke::new(1., if hot { ICE } else { C::from_white_alpha(75) }),
                egui::StrokeKind::Inside,
            );
            studio_ui::icon(&p, hit.left_center() + vec2(17., 0.), Icon::Sparkle, PINK);
            if !icon_only {
            p.text(
                hit.center() + vec2(11., 0.),
                egui::Align2::CENTER_CENTER,
                "Customize",
                display(13.),
                if hot { ICE } else { WHITE },
            );
            }
            if button.clicked() {
                self.home.customizing = true;
            }
        }
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("home-banner")
                .max_rect(Rect::from_min_max(
                    pos2(left, y + text_h + 26.),
                    r.right_bottom() - vec2(10., 6.),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        controls.set_clip_rect(ui.clip_rect().intersect(r));
        controls.label(
            RichText::new(if w < 490. {"Drop a decrypted save here."}else{"Drop a decrypted save, ZIP or folder here."})
                .size(if compact {14.}else{15.})
                .color(WHITE),
        );
        controls.add_space(if tight { 0. } else if compact {4.} else {10.});
        controls.horizontal_wrapped(|ui| {
            let wide = !compact && w >= 720.;
            let button = |ui:&mut egui::Ui,label:&str,icon:Icon,main:bool|{
                let size=if wide {vec2(156.,41.)}else if w>=470.{vec2(130.,33.)}else{vec2(103.,32.)};
                let (box_rect,action)=ui.allocate_exact_size(size,Sense::click());
                let hot=action.hovered()||action.has_focus();
                let p=ui.painter();
                if main {p.add(studio_ui::gradient_box(box_rect,9.));}
                else {p.rect_filled(box_rect,9,C::from_rgba_unmultiplied(23,22,41,230));}
                let ink=if main{BG}else{WHITE};
                p.rect_stroke(box_rect,9,Stroke::new(1.,if hot{WHITE}else if main{C::TRANSPARENT}else{C::from_white_alpha(78)}),egui::StrokeKind::Inside);
                let has_icon=size.x>=130.;
                if has_icon{studio_ui::icon(p,box_rect.left_center()+vec2(if wide{23.}else{18.},0.),icon,if main{ink}else{ICE});}
                p.text(box_rect.center()+vec2(if has_icon{12.}else{0.},0.),egui::Align2::CENTER_CENTER,label,display(if wide{15.}else{13.5}),ink);
                action.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,label));
                action.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            };
            if button(ui,"Open save…",Icon::File,true) {
                self.open_dialog();
            }
            if button(ui,"Scan folder…",Icon::Folder,false)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.imports = Some(Picker::start(vec![folder]));
            }
        });
        #[cfg(feature = "ui-capture")]
        if let Ok(page @ ("Home Artwork" | "Home Framing" | "Home Cards" | "Home Motel Guide" | "Home Channel Guide" | "Home Ocean Guide" | "Home Sundown Guide" | "Home Side Guide" | "Home Rearview Guide" | "Home Flyover Guide" | "Home Twin Guide" | "Home Wake Guide")) = std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            self.home.art_tab = match page { "Home Cards"=>1, "Home Artwork"=>0, _=>2 };
            self.home.concept=match page {"Home Wake Guide"=>28,"Home Twin Guide"=>23,"Home Channel Guide"=>11,"Home Motel Guide"=>5,"Home Ocean Guide"=>1,"Home Side Guide"=>14,"Home Rearview Guide"=>17,"Home Flyover Guide"=>20,_=>0};
            self.home.customizing = true;
        }
        if self.home.customizing {
            self.art_dialog(ui.ctx(), r, title);
        }
    }

    fn art_dialog(&mut self, ctx: &egui::Context, banner:Rect, title:Rect) {
        let aspect=banner.aspect_ratio();
        let mut done = false;
        let dialog=egui::Modal::new("home-art-dialog".into()).show(ctx, |ui|{
            ui.set_width((ctx.screen_rect().width()-86.).clamp(285.,575.));
            ui.set_max_height((ctx.screen_rect().height()-68.).clamp(300.,780.));
            ui.horizontal(|ui|{
                ui.label(RichText::new("Customize Home").font(display(23.)).color(WHITE));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{done=primary(ui,"Done");});
            });
            ui.add_space(4.);
            ui.horizontal(|ui|{
                ui.selectable_value(&mut self.home.art_tab, 0, "Style");
                ui.selectable_value(&mut self.home.art_tab, 1, "Save cards");
                ui.selectable_value(&mut self.home.art_tab, 2, "Shot guide");
            });
            egui::ScrollArea::vertical().id_salt(("home-art",self.home.art_tab)).max_height((ui.available_height()-56.).max(150.)).show(ui,|ui|{
                if let Some(art)=&mut self.home.art {
                    if self.home.art_tab==1 {
                        ui.checkbox(&mut self.home.prefer_slot_photo,"Use Timeline photos on Latest");
                        ui.colored_label(MUTED,"Use + Photo on a save card or in Timeline. Your photo stays on this PC and belongs to that exact save. Other slots use the portraits below.");
                        ui.add_space(5.);
                        art.card_controls(ui,self.home.card_aspect);
                        return;
                    }
                    let width=ui.available_width();
                    let (preview,drag)=ui.allocate_exact_size(vec2(width,width/aspect),Sense::drag());
                    let (name,tex)=&art.scenes[art.current];
                    let ratio=aspect/tex.aspect_ratio();
                    if drag.dragged(){
                        let crop=art.crops.entry(name.to_string()).or_insert_with(||Framing::initial(name));
                        crop.pan(ratio,*name=="Motor club",drag.drag_delta()/preview.size());
                    }
                    drag.on_hover_cursor(egui::CursorIcon::Grab);
                    art.backdrop(ui,preview);
                    let area=egui::emath::RectTransform::from_to(banner,preview).transform_rect(title);
                    art.lettering.paint(ui,area,art.logo.as_ref());
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(ICE,"Drag to frame");
                        let mut crop=art.crops.get(*name).copied().unwrap_or_else(||Framing::initial(name));
                        if ui.add(egui::Slider::new(&mut crop.zoom,1.0..=3.0).fixed_decimals(2).suffix("×")).changed(){
                            art.crops.insert(name.to_string(),crop);
                        }
                        if ui.button("Reset crop").clicked(){art.crops.remove(*name);}
                    });
                    if self.home.art_tab==2 {
                        shot_guide(ui,preview,&mut self.home.concept,&mut art.lettering);
                        return;
                    }
                    art.import_controls(ui);
                    ui.horizontal_wrapped(|ui|{
                        ui.label(RichText::new("Title style").font(display(17.)).color(WHITE));
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            ui.checkbox(&mut self.home.hide_guide,"Hide first edit guide");
                        });
                    });
                    let mut styles=vec![(Lettering::SideB,"Side B"),(Lettering::TakeSix,"Take six"),(Lettering::Lucky,"Lucky six"),(Lettering::Sundown,"Sundown"),(Lettering::OceanDrive,"Ocean Drive"),(Lettering::BlueHour,"Blue Hour"),(Lettering::Marina,"Marina"),(Lettering::NightShift,"Night shift"),(Lettering::Waterline,"Waterline")];
                    styles.insert(0,(Lettering::Rearview,"Rearview"));
                    styles.insert(0,(Lettering::LastLap,"Last lap"));
                    styles.insert(0,(Lettering::DeepEnd,"Deep end"));
                    styles.insert(0,(Lettering::Flyover,"Flyover"));
                    styles.push((Lettering::PitPass,"Pit pass"));
                    styles.push((Lettering::Vacancy,"Vacancy"));
                    styles.push((Lettering::Channel,"Channel 06"));
                    if art.logo.is_some(){styles.push((Lettering::Custom,"My wordmark"));}
                    let cols=if ui.available_width()>=535.{5}else if ui.available_width()>=430.{4}else if ui.available_width()>=324.{3}else{2};
                    let width=(ui.available_width()-9.*(cols-1) as f32)/cols as f32;
                    for row in styles.chunks(cols){
                        ui.horizontal(|ui|{
                            for &(style,label) in row{
                                let (tile,button)=ui.allocate_exact_size(vec2(width,50.),Sense::click());
                                button.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,label));
                                let ink=if art.lettering==style {ICE}else if button.hovered()||button.has_focus(){PINK}else{EDGE};
                                let p=ui.painter_at(tile);
                                p.rect(tile,9,BG,Stroke::new(1.5,ink),egui::StrokeKind::Inside);
                                style.paint(ui,Rect::from_min_size(tile.min+vec2(8.,4.),vec2(width-16.,22.)),art.logo.as_ref());
                                p.text(tile.left_bottom()+vec2(9.,-13.),egui::Align2::LEFT_CENTER,label,display(13.),if art.lettering==style {ICE}else{WHITE});
                                if button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){art.lettering=style;}
                            }
                        });
                    }
                    ui.label(RichText::new("Backdrop").font(display(17.)).color(WHITE));
                    let mut selected=art.current;
                    let width=(ui.available_width()-10.)/2.;
                    egui::Grid::new("scene-chooser").num_columns(2).spacing(vec2(10.,10.)).show(ui,|ui|{
                        for (i,(name,tex)) in art.scenes.iter().enumerate(){
                            let (tile,button)=ui.allocate_exact_size(vec2(width,78.),Sense::click());
                            button.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,*name));
                            let p=ui.painter_at(tile);
                            let ratio=tile.aspect_ratio()/tex.aspect_ratio();
                            let size=vec2(ratio.min(1.),ratio.recip().min(1.));
                            let uv=if *name=="Motor club" {
                                Rect::from_center_size(pos2(0.47,0.47),size*0.56)
                            } else {Rect::from_center_size(pos2(0.5,0.5),size)};
                            p.add(egui::epaint::RectShape::filled(tile,9,WHITE).with_texture(tex.id(),uv));
                            let accent=if i==art.current {ICE}else if button.hovered()||button.has_focus(){PINK}else{EDGE};
                            p.rect_stroke(tile,9,Stroke::new(2.,accent),egui::StrokeKind::Inside);
                            let pos=tile.left_bottom()+vec2(9.,-34.);
                            p.rect_filled(Rect::from_min_size(pos,vec2(107.,25.)),5,BG);
                            p.text(pos+vec2(9.,12.),egui::Align2::LEFT_CENTER,*name,display(13.),if i==art.current{ICE}else{WHITE});
                            if button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){selected=i;}
                            if i%2==1{ui.end_row();}
                        }
                    });
                    art.current=selected;
                }
                ui.add_space(7.);
                ui.horizontal_wrapped(|ui|{
                    ui.label(RichText::new("Start on").font(display(15.)).color(WHITE));
                    ui.selectable_value(&mut self.home.view,LibraryView::Latest,"Latest saves");
                    ui.selectable_value(&mut self.home.view,LibraryView::Gallery,"Gallery");
                    ui.selectable_value(&mut self.home.view,LibraryView::Timeline,"Save timeline");
                });
                ui.label(RichText::new("Use your artwork").font(display(18.)).color(WHITE));
                ui.label("Put your files in Artwork and reload. Done keeps this look for the session.");
                studio_ui::surface(12).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    for (files,tip) in [
                        ("Home.jpg","3200 × 1200  ·  Frame the subject on the right"),
                        ("Motel.jpg   /   Waterfront.jpg","Extra backdrops  ·  3200 × 1200"),
                        ("Manual.jpg   /   Auto.jpg","Save card photos  ·  1280 × 720"),
                        ("Wordmark.png","Transparent title  ·  1600 × 320"),
                        ("Monogram.png","Transparent sidebar logo  ·  1024 × 1024"),
                    ]{
                        ui.horizontal_wrapped(|ui|{
                            ui.label(RichText::new(files).monospace().color(ICE));
                            ui.colored_label(MUTED,tip);
                        });
                    }
                });
                ui.label(RichText::new("Photos can also be PNG. Keep each file under 16 MiB.").size(13.).color(MUTED));
                ui.label("For a photo on one save, click its numbered tile in Timeline.");
            });
            ui.add_space(3.);
            ui.horizontal_wrapped(|ui|{
                    if ui.button("Set as default").clicked()
                        && let Some(art)=&self.home.art
                        && let Some((scene,_))=art.scenes.get(art.current) {
                        if let Err(err)=std::env::current_exe().and_then(|exe|{
                            let imports=art.imports.store(&exe.with_file_name("Artwork"))?;
                            let portraits=art.portraits.store(&exe.with_file_name("Artwork"))?;
                            let style=HomeStyle{imports,portraits,crops:art.crops.clone(),title:art.lettering,backdrop:scene.to_string(),timeline:self.home.view==LibraryView::Timeline,gallery:self.home.view==LibraryView::Gallery,prefer_slot_photo:self.home.prefer_slot_photo,hide_guide:self.home.hide_guide};
                            style.store(&exe.with_file_name("vice-home.json"))
                        }){
                            self.error=Some(format!("Couldn’t save Home preferences. {err}"));
                        }
                        done=true;
                    }
                    if ui.button("Open Artwork folder").clicked(){
                        let result=std::env::current_exe().and_then(|p|{
                            let dir=p.with_file_name("Artwork");
                            fs::create_dir_all(&dir)?;
                            std::process::Command::new("explorer.exe").arg(dir).spawn().map(|_|())
                        });
                        if let Err(e)=result{self.error=Some(format!("Couldn’t open Artwork. {e}"));done=true;}
                    }
                    if ui.button("Reload artwork").clicked(){
                        self.home.mark.take();
                        let prefs=std::env::current_exe().ok().and_then(|p|HomeStyle::read(&p.with_file_name("vice-home.json")));
                        self.home.art=Some(Art::load(ctx,prefs));
                        done=true;
                        ctx.request_repaint();
                    }
            });
        });
        if done || dialog.should_close() {
            self.home.customizing = false;
        }
    }

    pub(super) fn home_library(&mut self, ui: &mut egui::Ui) {
        self.home.card_aspect=None;
        let files = self.transfer.home_archives();
        if files.is_empty() {
            self.home.clear_scan();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("PS5 saves").font(display(20.)).color(WHITE));
                if ui.link("Refresh").clicked() {
                    self.transfer.refresh_archives();
                }
                ui.colored_label(MUTED, "No decrypted ZIPs found.");
                if ui.link("Choose folder in Settings").clicked() {
                    self.go_to(Page::Settings);
                }
            });
            return;
        }
        self.home.selected = self.home.selected.min(files.len() - 1);
        let label = |i: usize| if crate::privacy::enabled() {
            format!("Archive {}{}", i+1, if i==0 {" · newest"} else {""})
        } else { crate::privacy::file(&files[i]) };
        if files.len() > 1 {
            egui::ComboBox::from_id_salt("home-archive")
                .width(ui.available_width().min(460.) - 26.)
                .truncate()
                .selected_text(label(self.home.selected))
                .show_ui(ui, |ui| {
                    for i in 0..files.len() {
                        ui.selectable_value(&mut self.home.selected, i, label(i));
                    }
                });
        }
        let path = &files[self.home.selected];
        if self.home.scan.as_ref().is_none_or(|(p, _)| p != path) {
            self.home.manual_start = 0;
            self.home.manual_index = None;
            self.home.filter.clear();
            self.home.scan = Some((path.clone(), Picker::start(vec![path.clone()])));
        }
        let (_, scan) = self.home.scan.as_mut().unwrap();
        #[cfg(feature = "ui-capture")]
        match std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref() {
            Ok("Home Timeline") => self.home.view = LibraryView::Timeline,
            Ok("Home Gallery") => self.home.view = LibraryView::Gallery,
            _ => {}
        }
        let view = self.home.view;
        let gallery = view == LibraryView::Gallery;
        let Some((count, slots)) = scan.highlights(ui.ctx()) else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading slot names and times…");
            });
            return;
        };
        let mut picked = None;
        let mut browse = false;
        let mut refresh = false;
        let separate = ui.available_width() < 620.;
        let mut actions = |ui:&mut egui::Ui| {
            let title = if count == 0 {
                "See scan results".to_owned()
            } else {
                format!("Browse all slots  ·  {count}")
            };
            browse = ui.button(title).clicked();
            ui.add_space(4.);
            refresh = ui.link("Refresh").clicked();
        };
        ui.horizontal(|ui| {
            let wide = ui.available_width() >= 585.;
            if wide {
                ui.label(RichText::new("PS5 library").font(display(22.)).color(WHITE))
                    .on_hover_text(crate::privacy::path(&path));
            }
            if count > 0 {
                ui.selectable_value(&mut self.home.view, LibraryView::Latest, "Latest");
                ui.selectable_value(&mut self.home.view, LibraryView::Gallery, "Gallery");
                ui.selectable_value(&mut self.home.view, LibraryView::Timeline, "Timeline");
            }
            if !separate {ui.with_layout(Layout::right_to_left(Align::Center), &mut actions);}
        });
        if separate {ui.horizontal_wrapped(actions);}
        ui.add_space(2.);
        if count == 0 {
            ui.colored_label(
                AMBER,
                "This ZIP has no readable story slots. Try a decrypted export.",
            );
        }
        let filter = if view != LibraryView::Latest && count > 0 {
            ui.horizontal(|ui| {
                let w=(ui.available_width()-118.).clamp(110.,455.);
                ui.add(egui::TextEdit::singleline(&mut self.home.filter)
                    .id_salt("home-library-search").hint_text("Search mission, slot, date or time…").desired_width(w));
                if !self.home.filter.is_empty() && ui.link("Clear").clicked(){self.home.filter.clear();}
                if gallery && ui.available_width()>295. {
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        ui.colored_label(MUTED,"Use + Photo to give a slot its own cover.");
                    });
                }
            });
            self.home.filter.trim().to_lowercase()
        } else { String::new() };
        let mut visible:Vec<_>=slots.iter().filter(|s| {
            if filter.is_empty(){return true;}
            let kind=if s.manual {"manual"}else{"autosave"};
            let fields=format!("{kind} {} {} {}",s.title,s.name,s.time).to_lowercase();
            filter.split_whitespace().all(|word|fields.contains(word))
        }).collect();
        let mut interval = None;
        let mut preview = None;
        if view == LibraryView::Latest {
            let manuals:Vec<_> = visible.iter().copied().filter(|s| s.name.starts_with("SARC") && s.timestamp.is_some()).collect();
            let mut autos = visible.iter().copied().filter(|s|!s.manual && s.timestamp.is_some());
            let auto = autos.next().filter(|_| autos.next().is_none());
            let latest = manuals.iter().find(|s|s.latest).map(|s|s.index);
            let selection = &mut self.home.manual_index;
            #[cfg(feature = "ui-capture")]
            if std::env::var("VICE_STUDIO_PREVIEW_PAGE").as_deref()==Ok("Home Earlier") {
                *selection=manuals.get(1).map(|slot|slot.index);
            }
            let width=ui.available_width();
            let viewport=ui.ctx().screen_rect().height();
            if manuals.len() >= 2 && width >= 968. && viewport >= 760. && auto.is_some() && selection.or(latest).is_some() {
                let height=(viewport-552.).clamp(272.,312.);
                let (body,_)=ui.allocate_exact_size(vec2(width,height),Sense::hover());
                let list=Rect::from_min_size(body.min,vec2((width*0.258).clamp(286.,355.),height));
                let Some(art) = self.home.art.as_mut() else { return };
                home_library::index(ui,list,&manuals,latest,selection,&mut self.home.manual_start,art);
                preview=Some(Rect::from_min_max(list.right_top()+vec2(12.,0.),body.max));
                self.home.card_aspect=Some(((body.right()-list.right()-24.)/2.-2.)/(height-43.));
            } else if manuals.len() > 1 {
                manual_strip(ui,&manuals,latest,selection,&mut self.home.manual_start);
            }
            let manual = manuals.iter().copied().find(|s| Some(s.index)==selection.or(latest));
            interval = manual.and_then(|m| Some(save_interval(m.timestamp?,auto?.timestamp?)));
            visible = manual.into_iter().chain(auto).collect();
        }
        let slots = visible;
        if count>0 && slots.is_empty(){
            ui.colored_label(MUTED,if filter.is_empty(){"Open Browse all slots to check the save times."}else{"No saves match this search."});
        }
        let prefer_slot_photo = gallery || self.home.prefer_slot_photo;
        let Some(art) = self.home.art.as_mut() else {return};
        if art.photos.len() > 32 { art.photos.clear(); }
        let mut photo_target = None;
        let mut render = |ui: &mut egui::Ui, slot: &Highlight<'_>| {
            let index = usize::from(!slot.manual);
            let fallback_crop = art.card_crop(index);
            let local = art.slot_photo(ui.ctx(),slot.fingerprint);
            let shot = local.as_ref().filter(|_|prefer_slot_photo);
            let crop = if shot.is_some() { Framing {zoom:1.,x:0.5,y:0.5} } else { fallback_crop };
            let portrait = shot.or(art.cards[index].as_ref());
            let (open, add_photo) = slot_card(ui, slot, portrait, crop, shot.is_some(),local.is_none(),gallery,interval.as_deref(),preview.map(|r|r.height()));
            if add_photo {
                photo_target = Some(slot.fingerprint.to_owned());
            } else if let Some(destination) = open {
                picked = Some((slot.index, destination));
            }
        };
        if view==LibraryView::Timeline {
            for slot in &slots {
                let photo = art.slot_photo(ui.ctx(),slot.fingerprint);
                let (open, add_photo) = timeline_row(ui, slot, photo.as_ref());
                if open {
                    picked = Some((slot.index, Page::Overview));
                }
                if add_photo {
                    photo_target = Some(slot.fingerprint.to_owned());
                }
            }
        } else if gallery {
            let columns = (ui.available_width()/340.).floor().clamp(1., 4.) as usize;
            for row in slots.chunks(columns) {
                ui.columns(columns,|cols|{
                    for (col,slot) in cols.iter_mut().zip(row){render(col,slot);}
                });
            }
        } else if let Some(area)=preview {
            let mut cards=ui.new_child(egui::UiBuilder::new().id_salt("home-previews").max_rect(area).layout(Layout::top_down(Align::Min)));
            cards.spacing_mut().item_spacing.x=12.;
            cards.columns(2, |cols| {
                for (col,slot) in cols.iter_mut().zip(&slots){render(col,slot);}
            });
        } else if slots.len() == 2 && ui.available_width() >= 540. {
            ui.columns(2, |cols| {
                for (col, slot) in cols.iter_mut().zip(&slots) {
                    render(col, slot);
                }
            });
        } else {
            for slot in &slots {
                render(ui, slot);
            }
        }
        if let Some(key) = photo_target {
            if let Some(input) = rfd::FileDialog::new()
                .add_filter("Screenshot", &["jpg", "jpeg", "png"])
                .pick_file()
            {
                match slot_photo_path(&key).and_then(|dest|save_slot_photo(&input,&dest)) {
                    Ok(bytes) => {
                        let photo=catalog::local_art(ui.ctx(), &key, &bytes);
                        art.photos.insert(key,photo);
                        if view == LibraryView::Latest {
                            self.home.prefer_slot_photo = true;
                        }
                    }
                    Err(e) => self.error=Some(format!("Couldn’t add that photo. {e}")),
                }
            }
        } else if refresh {
            self.transfer.refresh_archives();
            self.home.selected = 0;
            self.home.clear_scan();
        } else if browse {
            self.imports = self.home.scan.take().map(|(_, scan)| scan);
        } else if let Some((index, destination)) = picked {
            let source = self
                .home
                .scan
                .take()
                .and_then(|(_, mut scan)| scan.take_highlight(index));
            if let Some(src) = source {
                self.request(Action::Shortcut(src, index, destination));
            }
        }
    }
}

impl Art {
    // Share one texture between Timeline, the cropped card and its uncropped hover preview.
    fn slot_photo(&mut self, ctx: &egui::Context, fingerprint: &str) -> Option<egui::TextureHandle> {
        if let Some(cached) = self.photos.get(fingerprint) { return cached.clone(); }
        let shot = slot_photo_path(fingerprint).ok().and_then(|path| artwork(&path))
            .and_then(|bytes| catalog::local_art(ctx, fingerprint, &bytes));
        self.photos.insert(fingerprint.to_owned(), shot.clone());
        shot
    }
}

fn slot_photo_path(fingerprint: &str) -> std::io::Result<PathBuf> {
    if fingerprint.len() != 12 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(std::env::current_exe()?
        .with_file_name("Artwork")
        .join("Slots")
        .join(format!("{fingerprint}.png")))
}

fn save_slot_photo(input: &std::path::Path, dest: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::{Cursor, Error, ErrorKind, Write};
    let source = artwork(input)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, "Choose a PNG or JPEG under 16 MiB."))?;
    let photo = image::load_from_memory(&source).map_err(Error::other)?;
    let mut bytes = Cursor::new(Vec::new());
    photo
        .resize_to_fill(800, 450, image::imageops::FilterType::Triangle)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(Error::other)?;
    let dir = dest.parent().ok_or(ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes.get_ref())?;
    temp.persist_noclobber(dest).map_err(|e| e.error)?;
    Ok(bytes.into_inner())
}

fn timeline_row(
    ui: &mut egui::Ui,
    slot: &Highlight<'_>,
    photo: Option<&egui::TextureHandle>,
) -> (bool, bool) {
    let accent = if slot.manual { ICE } else { PINK };
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 66.), Sense::hover());
    let id = ui.make_persistent_id(("timeline-entry", slot.index, slot.fingerprint));
    let can_add = photo.is_none() && width >= 485.;
    let click_rect = if can_add {
        Rect::from_min_max(row.min + vec2(128., 0.), row.max)
    } else {
        row
    };
    let response = ui.interact(click_rect, id, Sense::click());
    let mut add_photo = false;
    let title = slot.title.strip_prefix("(Autosave) ").unwrap_or(slot.title);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("{title} {} {}", slot.name, slot.time),
        )
    });
    if ui.is_rect_visible(row) {
        let hot = response.hovered() || response.has_focus();
        let p = ui.painter_at(row);
        let point = row.left_center() + vec2(8., 0.);
        p.vline(point.x, row.y_range().expand(5.), Stroke::new(1., EDGE));
        p.circle_filled(point, 7., BG);
        p.circle_stroke(point, 5., Stroke::new(1., accent));
        p.circle_filled(point, 2.5, accent);
        let base = Rect::from_min_max(row.min + vec2(24., 0.), row.max);
        p.rect(
            base,
            10,
            if hot { PANEL } else { RAIL },
            Stroke::new(1., if hot { accent } else { EDGE }),
            egui::StrokeKind::Inside,
        );
        let kind = if !slot.manual {
            "AUTOSAVE"
        } else if slot.name.starts_with("SARC") {
            "MANUAL"
        } else {
            "STORY"
        };
        let mut x = base.left() + 15.;
        if width >= 485. {
            let thumb = Rect::from_min_size(base.min + vec2(8., 8.), vec2(89., 50.));
            if let Some(tex) = photo {
                p.add(
                    egui::epaint::RectShape::filled(thumb, 6, C::WHITE)
                        .with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))),
                );
            } else {
                let button = ui
                    .interact(thumb, id.with("photo"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(
                        "Add a screenshot for this save. VIce keeps a small copy in Artwork/Slots.",
                    );
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Add photo to {}", slot.name),
                    )
                });
                let over = button.hovered() || button.has_focus();
                let tint = if slot.manual {
                    C::from_rgb(24, 43, 65)
                } else {
                    C::from_rgb(60, 30, 58)
                };
                p.rect(
                    thumb,
                    6,
                    tint,
                    Stroke::new(1., if over { accent } else { EDGE }),
                    egui::StrokeKind::Inside,
                );
                let number = slot
                    .name
                    .strip_prefix("SARC")
                    .and_then(|s| s.parse::<u32>().ok())
                    .map(|i| format!("{i:02}"))
                    .unwrap_or_else(|| if slot.manual { "—" } else { "A" }.into());
                if over {
                    p.text(
                        thumb.center(),
                        egui::Align2::CENTER_CENTER,
                        "+ Photo",
                        display(15.),
                        accent,
                    );
                } else {
                    p.text(
                        thumb.center() - vec2(7., 1.),
                        egui::Align2::CENTER_CENTER,
                        number,
                        display(28.),
                        accent,
                    );
                    p.text(
                        thumb.right_top() + vec2(-11., 11.),
                        egui::Align2::CENTER_CENTER,
                        "+",
                        display(14.),
                        accent,
                    );
                }
                add_photo = button.clicked();
            }
            x = thumb.right() + 14.;
        }
        let (date, clock) = slot.time.split_once("   ").unwrap_or(("", slot.time));
        let right = base.right() - if width >= 485. { 46. } else { 12. };
        let y = base.center().y;
        let label = p.with_clip_rect(Rect::from_min_max(
            pos2(x, row.top()),
            pos2((right - 109.).max(x), row.bottom()),
        ));
        label.text(
            pos2(x, y - 12.),
            egui::Align2::LEFT_CENTER,
            format!("{kind}   /   {}", slot.name),
            FontId::monospace(11.5),
            accent,
        );
        label.text(
            pos2(x, y + 10.),
            egui::Align2::LEFT_CENTER,
            title,
            display(if width > 650. { 18. } else { 15. }),
            WHITE,
        );
        p.text(
            pos2(right, y - 10.),
            egui::Align2::RIGHT_CENTER,
            clock
                .split_whitespace()
                .next()
                .filter(|_| !date.is_empty())
                .unwrap_or("Undated"),
            display(16.),
            accent,
        );
        p.text(
            pos2(right, y + 11.),
            egui::Align2::RIGHT_CENTER,
            date,
            FontId::proportional(13.),
            MUTED,
        );
        if width >= 485. {
            p.text(
                base.right_center() - vec2(21., 2.),
                egui::Align2::CENTER_CENTER,
                "›",
                display(22.),
                if hot { accent } else { MUTED },
            );
        }
    }
    let open = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{}\n{}  ·  {}", slot.title, slot.name, slot.time))
        .clicked();
    (open, add_photo)
}

fn paint_portrait(p:&egui::Painter,frame:Rect,tex:&egui::TextureHandle,crop:Framing,base:C){
        let ratio = frame.aspect_ratio() / tex.aspect_ratio();
        let uv = crop.uv(ratio,false);
        p.add(egui::epaint::RectShape::filled(frame, 10, C::WHITE).with_texture(tex.id(), uv));
        let mut wash = egui::Mesh::default();
        let narrow = frame.width() < 224.;
        for (i, (fraction, opacity)) in [(0., 1.), (0.29, 0.87), (0.66, if narrow {0.58} else {0.16}), (1., 0.04)]
            .into_iter()
            .enumerate()
        {
            let x = frame.left() + fraction * frame.width();
            for y in [frame.top(), frame.bottom()] {
                wash.colored_vertex(pos2(x, y), base.gamma_multiply(opacity));
            }
            if i != 0 {
                let k = i as u32 * 2;
                wash.add_triangle(k - 2, k - 1, k);
                wash.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(wash);
}

fn save_interval(manual: i64, auto: i64) -> String {
    let delta = manual.abs_diff(auto);
    let elapsed = match delta {
        0 => return "Same time as the manual save".into(),
        1..60 => format!("{delta}s"),
        60..3600 => format!("{}m {}s",delta/60,delta%60),
        3600..86400 => format!("{}h {}m",delta/3600,delta/60%60),
        _ => format!("{}d {}h",delta/86400,delta/3600%24),
    };
    let direction = if auto > manual {"after"} else {"before"};
    format!("{elapsed} {direction} manual save")
}

fn manual_strip(
    ui: &mut egui::Ui,
    manuals: &[&Highlight<'_>],
    latest: Option<usize>,
    selection: &mut Option<usize>,
    start: &mut usize,
) {
    let w = ui.available_width();
    let tall = ui.ctx().screen_rect().height() >= 610. && w >= 430.;
    let short = ui.ctx().screen_rect().height() < 760.;
    let gap = 7.;
    let side = if tall { 0. } else if w >= 660. { 108. } else { 61. };
    let min_tile = if tall { 151. } else { 95. };
    let overflow = (w - side + gap) < manuals.len() as f32 * (min_tile + gap);
    let arrows = if overflow { 74. } else { 0. };
    let room = (w - side - arrows).max(1.);
    let visible = (((room + gap) / (min_tile + gap)).floor() as usize).clamp(1, manuals.len());
    *start = (*start).min(manuals.len() - visible);
    let tile_width = ((room + gap) / visible as f32 - gap).min(if tall { 330. } else { 117. });
    let (row, _) = ui.allocate_exact_size(vec2(w, if !tall {32.} else if short {51.} else {63.}), Sense::hover());
    let p = ui.painter_at(row);
    if !tall {
        p.text(row.left_center(), egui::Align2::LEFT_CENTER, if w < 660. {"Manual"} else {"Manual saves"}, display(15.), MUTED);
    }
    if overflow {
        for (next, title, icon) in [(false, "Newer manual saves", "‹"), (true, "Older manual saves", "›")] {
            let center = row.right_center() - vec2(if next { 15. } else { 50. }, 0.);
            let hit = Rect::from_center_size(center, vec2(30., 30.));
            let enabled = if next { *start + visible < manuals.len() } else { *start > 0 };
            let button = ui.interact(hit, ui.make_persistent_id(title), if enabled { Sense::click() } else { Sense::hover() })
                .on_hover_text(title);
            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, title));
            let hot = enabled && (button.hovered() || button.has_focus());
            p.rect_filled(hit, 7, if hot { PANEL } else { RAIL });
            p.text(center - vec2(0., 2.), egui::Align2::CENTER_CENTER, icon, display(23.), if enabled { ICE } else { EDGE });
            if enabled && button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *start = if next { (*start + visible).min(manuals.len() - visible) } else { start.saturating_sub(visible) };
            }
        }
    }
    for (i, slot) in manuals.iter().skip(*start).take(visible).enumerate() {
        let left = row.left() + side + i as f32 * (tile_width + gap);
        let tile = Rect::from_min_size(pos2(left,row.top()), vec2(tile_width,row.height()));
        let selected = Some(slot.index) == (*selection).or(latest);
        let code = slot.name.strip_prefix("SARC").and_then(|s| s.parse::<u32>().ok())
            .map(|n|format!("{n:02}")).unwrap_or_else(||slot.name.to_owned());
        let (date, stamp) = slot.time.split_once("   ").unwrap_or(("", ""));
        let clock = stamp.get(..5).unwrap_or("—");
        let label = format!("{code}  ·  {clock}");
        let button = ui.interact(tile, ui.make_persistent_id(("manual",slot.fingerprint,slot.index)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{}\n{}  ·  {}", slot.title, slot.name, slot.time));
        button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Preview {} · {} · {}", slot.name,slot.title,slot.time)));
        let hot = button.hovered() || button.has_focus();
        let border = if selected { ICE } else if hot { PINK } else { EDGE };
        p.rect(tile, 9, if selected {C::from_rgb(30,48,68)} else if hot {PANEL} else {RAIL}, Stroke::new(1., border), egui::StrokeKind::Inside);
        let painter = ui.painter_at(tile.shrink2(vec2(5.,1.)));
        let ink = if selected { ICE } else if hot { WHITE } else { MUTED };
        if tall {
            let inset = if tile.width() < 178. { 8. } else { 13. };
            let dy = if short { 13. } else { 17. };
            let origin = tile.min + vec2(inset, dy);
            painter.text(origin, egui::Align2::LEFT_CENTER, label, FontId::monospace(12.), ink);
            painter.text(tile.right_top()+vec2(-inset,dy), egui::Align2::RIGHT_CENTER, date.split(',').next().unwrap_or(date), FontId::proportional(12.), ink);
            let mut job = egui::text::LayoutJob::simple_singleline(slot.title.to_owned(), display(if tile.width()<185. {13.}else{15.}), WHITE);
            job.wrap.max_width = tile_width-2.*inset;
            job.wrap.max_rows = 1;
            painter.galley(tile.min + vec2(inset,if short {25.}else{32.}), painter.layout_job(job), WHITE);
        } else {
            painter.text(tile.center(), egui::Align2::CENTER_CENTER, label, FontId::monospace(12.), ink);
        }
        if button.clicked() { *selection = Some(slot.index); }
    }
    if tall && !short { ui.add_space(4.); }
}

fn slot_card(
    ui: &mut egui::Ui,
    slot: &Highlight<'_>,
    portrait: Option<&egui::TextureHandle>,
    crop: Framing,
    has_photo: bool,
    missing_photo: bool,
    gallery: bool,
    interval: Option<&str>,
    preview: Option<f32>,
) -> (Option<Page>,bool) {
    let color = if slot.manual { ICE } else { PINK };
    let viewport = ui.ctx().screen_rect().height();
    let height = if let Some(full)=preview {full-41.} else if gallery { 117. } else if viewport < 570. {
        91.
    } else if viewport < 760. {
        104.
    } else {
        173.
    };
    let strip = if viewport < 570. && !gallery { 0. } else { 41. };
    let (card, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), height + strip), Sense::hover());
    let rect = Rect::from_min_size(card.min, vec2(card.width(), height));
    let id = ui.make_persistent_id(("home-shortcut", slot.index, slot.fingerprint));
    let p = ui.painter_at(card);
    let can_add = gallery && !has_photo && rect.width() >= 292.;
    let photo_corner = preview.is_some() && missing_photo && rect.width() >= 315.;
    let photo_width=if can_add {78.}else{0.};
    let open_rect = Rect::from_min_max(rect.min,rect.max-vec2(photo_width,0.));
    let active = ui.rect_contains_pointer(open_rect) || ui.memory(|m| m.has_focus(id));
    let base = match (slot.manual, active) {
        (true, true) => C::from_rgb(36, 55, 82),
        (true, false) => C::from_rgb(22, 34, 55),
        (false, true) => C::from_rgb(68, 40, 69),
        (false, false) => C::from_rgb(45, 26, 49),
    };
    p.rect(
        card,
        11,
        base,
        Stroke::new(1., if active { color } else { EDGE }),
        egui::StrokeKind::Inside,
    );
    let image_width = if (rect.width() > 295. || (!gallery && rect.width() >= 258.)) && portrait.is_some() {
        (rect.width() * if gallery {0.48}else{0.67}).min(455.)
    } else {
        0.
    };
    if image_width > 0.
        && let Some(tex) = portrait
    {
        let frame = Rect::from_min_max(
            pos2(rect.right() - image_width, rect.top() + 1.),
            rect.max - vec2(1., 1.),
        );
        if preview.is_some(){
            home_library::cover(&p,rect.shrink(1.),tex,crop,base);
        }else{
            paint_portrait(&p,frame,tex,crop,base);
        }
        if can_add {
            p.rect_filled(frame,10,base.gamma_multiply(0.65));
        }
    }
    if preview.is_none(){p.rect_filled(
        Rect::from_min_size(rect.left_center() - vec2(0., 21.), vec2(3., 42.)),
        2,
        color,
    );}
    let margin = if preview.is_some(){16.}else if can_add {
        photo_width + 7.
    } else if image_width > 0. && rect.width() > 295. {
        image_width * 0.46
    } else {
        36.
    };
    let mut labels = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("home-slot", slot.index))
            .max_rect(Rect::from_min_max(
                rect.min + vec2(19., if preview.is_some(){9.}else{(height - if height>120.{120.}else{80.}) / 2.}),
                rect.max - vec2(margin, 5.),
            ))
            .layout(Layout::top_down(Align::Min)),
    );
    labels.set_clip_rect(rect.intersect(ui.clip_rect()));
    let tag = format!(
        "{}   /   {}",
        if gallery && slot.manual {
            if slot.name.starts_with("SARC") {"MANUAL"} else {"STORY"}
        } else if slot.latest {
            "LATEST MANUAL"
        } else if slot.manual {
            "SELECTED MANUAL"
        } else {
            "AUTOSAVE"
        },
        slot.name
    );
    labels.spacing_mut().item_spacing.y = if height < 100. { 4. } else if height>120. {10.}else { 7. };
    egui::Frame::new().fill(if preview.is_some(){C::from_rgba_unmultiplied(12,11,24,234)}else{base.lerp_to_gamma(color,0.09)}).corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7,if height>120.{4}else{2})).show(&mut labels, |ui|{
            if photo_corner { ui.set_max_width((ui.available_width()-78.).max(1.)); }
            ui.add(egui::Label::new(RichText::new(tag).color(color).monospace().size(11.5)).truncate().sense(Sense::hover()));
        });
    if preview.is_some(){
        labels.add_space((rect.bottom()-110.-labels.cursor().top()).max(0.));
        labels.spacing_mut().item_spacing.y=6.;
    }
    labels.add(
        egui::Label::new(
            RichText::new(slot.title.strip_prefix("(Autosave) ").unwrap_or(slot.title))
                .font(display(if preview.is_some(){(rect.width()*0.057).clamp(19.,25.)}else if rect.width() < 440. { 17. } else if rect.width() >= 555. {24.}else{ 21. }))
                .color(WHITE),
        )
        .truncate()
        .sense(Sense::hover()),
    );
    if let Some((date, stamp)) = slot.time.split_once("   ")
        && let Some((clock, _zone)) = stamp.split_once(' ')
    {
        labels.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 18.;
            ui.label(RichText::new(clock).font(display(if height>120.{21.}else{14.})).color(color));
            ui.label(RichText::new(date).size(13.).color(MUTED));
        });
    } else {
        labels.add(egui::Label::new(RichText::new(slot.time).size(12.5).color(MUTED)).truncate());
    }
    if height > 120. {
        let detail = if slot.manual {
            "Open manual save  ›"
        } else { interval.unwrap_or("Automatic checkpoint") };
        labels.add(egui::Label::new(RichText::new(detail).color(if slot.manual {ICE}else{MUTED}).size(14.)).truncate().sense(Sense::hover()));
    }
    let mut add_photo = false;
    if can_add {
        let tile=Rect::from_min_max(pos2(open_rect.right(),rect.top()),rect.max);
        let photo=ui.interact(tile,id.with("photo"),Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Attach a screenshot to this save in VIce. The original ZIP stays unchanged.");
        photo.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,format!("Add photo to {}",slot.name)));
        let over=photo.hovered()||photo.has_focus();
        let number=slot.name.strip_prefix("SARC").and_then(|s|s.parse::<u32>().ok())
            .map(|i|format!("{i:02}")).unwrap_or_else(||if slot.manual {"—"}else{"A"}.into());
        let center=tile.center()-vec2(3.,0.);
        p.text(center-vec2(0.,15.),egui::Align2::CENTER_CENTER,number,display(39.),if over{WHITE}else{color});
        let label=Rect::from_center_size(center+vec2(0.,25.),vec2(62.,23.));
        p.rect_filled(label,6,if over{color}else{BG});
        p.text(label.center(),egui::Align2::CENTER_CENTER,"+ Photo",display(12.),if over{BG}else{color});
        add_photo=photo.clicked();
    } else if !photo_corner && (active || image_width == 0.) {
        let center = if preview.is_some(){rect.right_top()+vec2(-29.,28.)}else{rect.right_center() - vec2(23., 0.)};
        p.circle_filled(center, 14., BG);
        p.text(
            center - vec2(0., 2.),
            egui::Align2::CENTER_CENTER,
            "›",
            display(22.),
            color,
        );
    }
    let response = ui.interact(open_rect, id, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("{} {}", slot.title, slot.name),
        )
    });
    let mut destination = response
        .on_hover_ui(|ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = slot.icon.and_then(|bytes| {
                    catalog::texture(ui.ctx(), &format!("slot-icon-{}", slot.fingerprint), bytes)
                }) {
                    ui.image((tex.id(), vec2(64., 64.)));
                }
                ui.vertical(|ui| {
                    ui.strong(slot.title);
                    ui.label(format!("{}  ·  {}", slot.name, slot.time));
                    if has_photo {
                        ui.weak("Timeline photo");
                    } else {
                        ui.weak("Card artwork is decorative.");
                    }
                });
            });
            if has_photo && let Some(tex) = portrait {
                let width=(ui.ctx().screen_rect().width()*0.7).min(320.);
                ui.image((tex.id(),vec2(width,width*9./16.)));
            }
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        .then_some(Page::Overview);
    // Register after the parent so the small photo target owns the click.
    if photo_corner {
        let hit = Rect::from_min_size(rect.right_top() + vec2(-85., 9.), vec2(73., 28.));
        let add = ui.interact(hit, id.with("photo"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("Choose a local screenshot for {}. The save stays unchanged.", slot.name));
        add.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button,true,format!("Add photo to {}",slot.name)));
        let hot = add.hovered() || add.has_focus();
        p.rect_filled(hit, 7, if hot {color} else {C::from_rgba_unmultiplied(12,11,24,222)});
        p.rect_stroke(hit, 7, Stroke::new(1.,if hot {color} else {C::from_white_alpha(64)}),egui::StrokeKind::Inside);
        p.text(hit.center(),egui::Align2::CENTER_CENTER,"+ Photo",display(13.),if hot {BG} else {WHITE});
        if add.clicked() {
            add_photo = true;
            destination = None;
        }
    }
    if strip > 0. {
        let y = rect.bottom();
        p.rect_filled(
            Rect::from_min_max(pos2(card.left() + 1., y), card.max - vec2(1., 1.)),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 10,
            },
            RAIL,
        );
        p.hline(card.x_range().shrink(1.), y, Stroke::new(1., EDGE));
        let pages = [Page::Garage, Page::Wardrobe, Page::Appearance];
        let width = (card.width() - 12.) / pages.len() as f32;
        for (n, page) in pages.into_iter().enumerate() {
            let x = card.left() + 6. + width * n as f32;
            let hit = Rect::from_min_size(pos2(x + 1., y + 4.), vec2(width - 2., strip - 8.));
            let label = page.name();
            let button = ui
                .interact(hit, id.with(label), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Open {} in {label}", slot.name));
            button.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("{label} · {}", slot.name),
                )
            });
            let hot = button.hovered() || button.has_focus();
            if hot {
                p.rect_filled(hit, 7, color.gamma_multiply(0.13));
            }
            let text = p.layout_no_wrap(
                label.to_string(),
                FontId::proportional(if width < 105. { 12. } else { 13.5 }),
                if hot { WHITE } else { MUTED },
            );
            let icons = hit.width() >= 104.;
            let center = hit.center() + vec2(if icons { 13. } else { 0. }, 0.);
            if icons {
                studio_ui::icon(
                    &p,
                    center - vec2(text.size().x / 2. + 16., 0.),
                    page.icon(),
                    color,
                );
            }
            p.galley(center - text.size() * 0.5, text, WHITE);
            if button.clicked() {
                destination = Some(page);
            }
        }
    }
    (destination,add_photo)
}
