use eframe::egui::{
    self, Color32 as C, FontFamily, FontId, Frame, Margin, Painter, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};

#[path = "console_badge.rs"]
mod console_badge;
pub(crate) use console_badge::Console;

pub(crate) const BG: C = C::from_rgb(14, 15, 23);
pub(crate) const RAIL: C = C::from_rgb(19, 20, 30);
pub(crate) const PANEL: C = C::from_rgb(27, 28, 41);
pub(crate) const EDGE: C = C::from_rgb(55, 57, 74);
pub(crate) const MUTED: C = C::from_rgb(193, 189, 209);
pub(crate) const WHITE: C = C::from_rgb(239, 245, 251);
pub(crate) const PINK: C = C::from_rgb(255, 152, 205);
pub(crate) const ICE: C = C::from_rgb(180, 227, 255);
pub(crate) const SKY: C = C::from_rgb(134, 222, 255);
pub(crate) const AMBER: C = C::from_rgb(242, 191, 118);

pub(crate) fn dollars(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut result = String::from(if amount < 0 { "-$" } else { "$" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            result.push(',');
        }
        result.push(digit);
    }
    result
}
pub(crate) const ACTIVE: C = C::from_rgb(35, 56, 72);
pub(crate) const HOVER: C = C::from_rgb(42, 44, 61);

pub(crate) fn configure(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut headings = fonts.families[&FontFamily::Proportional].clone();
    let mut poster = vec![];
    if let Some(windir) = std::env::var_os("WINDIR") {
        let root = std::path::Path::new(&windir).join("Fonts");
        for (name, file) in [
            ("studio-ui", "segoeui.ttf"),
            ("studio-display", "segoeuib.ttf"),
            ("studio-semibold", "seguisb.ttf"),
            ("studio-poster", "impact.ttf"),
        ] {
            if let Ok(data) = std::fs::read(root.join(file)) {
                fonts
                    .font_data
                    .insert(name.into(), egui::FontData::from_owned(data).into());
                if name == "studio-poster" {
                    poster.push(name.to_owned());
                } else if name == "studio-ui" {
                    fonts
                        .families
                        .get_mut(&FontFamily::Proportional)
                        .unwrap()
                        .insert(0, name.into());
                } else {
                    headings.insert(0, name.into());
                }
            }
        }
    }
    let mut ocean = headings.clone();
    let local = std::env::var_os("VICE_TITLE_FONT").map(std::path::PathBuf::from);
    let system = std::env::var_os("WINDIR").map(|dir|std::path::Path::new(&dir).join("Fonts/RAGE.TTF"));
    for path in local.into_iter().chain(system) {
        if let Ok(data) = std::fs::read(path)
            && data.len() < 4_000_000
            && (data.starts_with(&[0,1,0,0]) || data.starts_with(b"OTTO"))
        {
            fonts.font_data.insert("ocean-title".into(),egui::FontData::from_owned(data).into());
            ocean.insert(0,"ocean-title".into());
            break;
        }
    }
    fonts.families.insert(FontFamily::Name("ocean".into()),ocean);
    poster.extend(headings.iter().cloned());
    fonts.families.insert(FontFamily::Name("poster".into()), poster);
    fonts
        .families
        .insert(FontFamily::Name("display".into()), headings);
    ctx.set_fonts(fonts);
    let mut style = egui::Style::default();
    let visuals = &mut style.visuals;
    visuals.panel_fill = BG;
    visuals.window_fill = RAIL;
    visuals.window_stroke = Stroke::new(1., EDGE);
    visuals.window_corner_radius = 12.into();
    visuals.menu_corner_radius = 9.into();
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 22,
        spread: 1,
        color: C::from_black_alpha(160),
    };
    visuals.faint_bg_color = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.selection.bg_fill = ACTIVE;
    visuals.selection.stroke = Stroke::new(1., SKY);
    visuals.hyperlink_color = ICE;
    visuals.warn_fg_color = AMBER;
    visuals.error_fg_color = PINK;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., EDGE);
    visuals.widgets.noninteractive.fg_stroke.color = WHITE;
    for (widget, fill, border, content) in [
        (&mut visuals.widgets.inactive, PANEL, EDGE, WHITE),
        (
            &mut visuals.widgets.hovered,
            HOVER,
            C::from_rgb(140, 147, 185),
            WHITE,
        ),
        (&mut visuals.widgets.active, ACTIVE, SKY, WHITE),
        (&mut visuals.widgets.open, HOVER, ICE, WHITE),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1., border);
        widget.fg_stroke = Stroke::new(1.25, content);
        widget.corner_radius = 7.into();
        widget.expansion = 0.;
    }
    style.spacing.item_spacing = vec2(9., 9.);
    style.spacing.button_padding = vec2(12., 7.);
    style.spacing.interact_size.y = 31.;
    style.spacing.indent = 19.;
    style.spacing.combo_width = 172.;
    style.spacing.slider_width = 145.;
    style.spacing.window_margin = Margin::same(16);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 11.;
    style.spacing.scroll.bar_inner_margin = 5.;
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(13.));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, display(20.));
    ctx.set_style(style);
}

pub(crate) fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

fn dusk(t: f32) -> C {
    let t = t.clamp(0., 1.);
    let blend = |a: u8, b: u8| (a as f32 + (b as f32-a as f32)*t).round() as u8;
    C::from_rgb(blend(SKY.r(),PINK.r()),blend(SKY.g(),PINK.g()),blend(SKY.b(),PINK.b()))
}

// Editor labels retain the spelling and case of mission names and models.
// Measure in the real font to avoid stretching letters to fit a narrow card.
pub(crate) fn headline(ui:&egui::Ui,pos:Pos2,text:&str,size:f32,gradient:bool) {
    let available = (ui.clip_rect().right().min(ui.max_rect().right()) - pos.x - 8.).max(1.);
    let layout = |size| ui.painter().layout_no_wrap(text.to_owned(), display(size), WHITE);
    let mut galley = layout(size);
    if galley.size().x > available {
        let smaller = (size * available / galley.size().x).floor().max(15.);
        galley = layout(smaller);
        if galley.size().x > available {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), display(smaller), WHITE);
            job.wrap = egui::text::TextWrapping::truncate_at_width(available);
            galley = ui.painter().layout_job(job);
        }
    }
    if gradient {
        let width = galley.size().x.max(1.);
        for row in &mut std::sync::Arc::make_mut(&mut galley).rows {
            for v in &mut row.visuals.mesh.vertices {
                v.color = dusk(v.pos.x / width);
            }
        }
    }
    ui.painter().galley(pos, galley, WHITE);
}

pub(crate) fn home_wordmark(ui:&egui::Ui,pos:Pos2,text:&str,size:f32) {
    let mut job=egui::text::LayoutJob::default();
    job.append(&text.to_uppercase(),0.,egui::TextFormat{
        font_id:FontId::new(size,FontFamily::Name("poster".into())),
        color:WHITE,italics:true,..Default::default()
    });
    let mut galley=ui.painter().layout_job(job);
    let available=(ui.clip_rect().right()-pos.x-10.).max(1.);
    let width=galley.size().x.max(1.);
    let scale=(available/width).min(1.);
    for row in &mut std::sync::Arc::make_mut(&mut galley).rows {
        for v in &mut row.visuals.mesh.vertices {
            v.color=dusk(v.pos.x/width);
            v.pos.x*=scale;
        }
    }
    ui.painter().galley(pos,galley,WHITE);
}

pub(crate) fn fade_down(p:&Painter,r:Rect,top:u8,bottom:u8){
    let mut mesh=egui::Mesh::default();
    for (point,opacity) in [(r.left_top(),top),(r.right_top(),top),(r.right_bottom(),bottom),(r.left_bottom(),bottom)] {
        mesh.colored_vertex(point,C::from_rgba_unmultiplied(12,11,24,opacity));
    }
    mesh.add_triangle(0,1,2); mesh.add_triangle(0,2,3);
    p.add(mesh);
}

pub(crate) fn gradient_box(r:Rect,radius:f32)->Shape {
    let mut mesh=egui::Mesh::default();
    let rad=radius.min(r.width()*0.5).min(r.height()*0.5).max(0.);
    let inside=r.shrink(rad);
    for (k,center) in [inside.right_bottom(),inside.left_bottom(),inside.left_top(),inside.right_top()].into_iter().enumerate() {
        for step in 0..=6 {
            let angle=(k as f32+step as f32/6.)*std::f32::consts::FRAC_PI_2;
            let v=center+vec2(angle.cos(),angle.sin())*rad;
            mesh.colored_vertex(v,dusk((v.x-r.left())/r.width().max(1.)));
        }
    }
    for n in 2..mesh.vertices.len() as u32 {mesh.add_triangle(0,n-1,n);}
    Shape::mesh(mesh)
}

pub(crate) fn portrait(ui:&egui::Ui,r:Rect,jason:bool) {
    let (name,bytes)=if jason {("Jason",include_bytes!("../assets/art/jason-screenshot.jpg").as_slice())}else{("Lucia",include_bytes!("../assets/art/lucia-screenshot.jpg").as_slice())};
    ui.painter().rect_filled(r,15,PANEL);
    if let Some(tex)=crate::catalog::texture(ui.ctx(),name,bytes){
        let ratio=r.aspect_ratio()/tex.aspect_ratio();
        let w=ratio.min(1.);let h=ratio.recip().min(1.);
        let min=pos2((1.-w)*if jason{0.36}else{0.5}, (1.-h)*0.25);
        let uv=Rect::from_min_size(min,vec2(w,h));
        ui.painter().add(egui::epaint::RectShape::filled(r,15,C::WHITE).with_texture(tex.id(),uv));
    }
    fade_down(ui.painter(),Rect::from_min_max(pos2(r.left(),r.top()+r.height()*0.35),r.max),0,249);
    ui.painter().rect_stroke(r,15,Stroke::new(1.,EDGE),StrokeKind::Inside);
}

pub(crate) fn vice_scroll<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    // Keep egui's scrollbar hitboxes and keyboard/wheel behavior. A separate
    // fill identifies the native handle so only its paint gets the gradient.
    const HANDLE: C = C::from_rgb(231, 117, 197);
    let layer = ui.layer_id();
    let ctx = ui.ctx().clone();
    let start = ctx.graphics_mut(|layers| layers.entry(layer).next_idx().0);
    let style = ui.style().clone();
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = HANDLE;
    widgets.hovered.bg_fill = HANDLE;
    widgets.active.bg_fill = HANDLE;
    widgets.noninteractive.bg_fill = HANDLE;
    let result = area.show(ui, |child| {
        child.set_style(style.clone());
        contents(child)
    });
    ui.set_style(style);
    ctx.graphics_mut(|layers| {
        let list = layers.entry(layer);
        for index in start..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(index), |shape| {
                if let Shape::Rect(rect) = &shape.shape
                    && rect.fill == HANDLE
                {
                    shape.shape = vice_gradient(rect.rect, true);
                }
            });
        }
    });
    result
}

fn vice_gradient(rect: Rect, vertical: bool) -> Shape {
    let mut mesh = egui::Mesh::default();
    for (pos, tint) in [
        (rect.left_top(), PINK),
        (rect.right_top(), if vertical { PINK } else { SKY }),
        (rect.right_bottom(), SKY),
        (rect.left_bottom(), if vertical { SKY } else { PINK }),
    ] {
        mesh.colored_vertex(pos, tint);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

pub(crate) fn surface(padding: i8) -> Frame {
    Frame::NONE
        .fill(PANEL)
        .stroke(Stroke::new(1., EDGE))
        .inner_margin(Margin::same(padding))
        .corner_radius(11)
}

pub(crate) fn accent_card<R>(
    ui: &mut egui::Ui,
    accent: C,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let card = surface(13).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        contents(ui)
    });
    let rect = card.response.rect;
    let stripe = Rect::from_min_size(
        rect.left_top() + vec2(0., 11.),
        vec2(3., (rect.height() - 22.).max(0.)),
    );
    if accent == PINK {
        ui.painter().add(vice_gradient(stripe, true));
    } else {
        ui.painter().rect_filled(stripe, 1.5, accent);
    }
    card.inner
}

/// Compact export action for both the save header and the narrow status bar.
pub(crate) fn export_button(label: &'static str) -> impl egui::Widget {
    move |ui: &mut egui::Ui| {
        let text = ui.painter().layout_no_wrap(label.into(), display(14.), BG);
        let size = vec2(text.size().x + 46., ui.spacing().interact_size.y.max(31.));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
        if ui.is_rect_visible(rect) {
            let fill = if response.is_pointer_button_down_on() {
                SKY
            } else if response.hovered() {
                C::from_rgb(209, 241, 255)
            } else {
                ICE
            };
            let painter = ui.painter();
            painter.rect_filled(rect, 7, fill);
            if response.has_focus() {
                painter.rect_stroke(rect.expand(2.), 9, Stroke::new(1.5, PINK), StrokeKind::Outside);
            }
            let center = pos2(rect.left() + 19., rect.center().y);
            let ink = Stroke::new(1.6, BG);
            let pt = |x, y| center + vec2(x, y);
            painter.add(Shape::line(vec![pt(-4., -2.), pt(0., -6.), pt(4., -2.)], ink));
            painter.line_segment([pt(0., -6.), pt(0., 2.)], ink);
            painter.add(Shape::line(vec![pt(-6., 1.), pt(-6., 5.), pt(6., 5.), pt(6., 1.)], ink));
            let origin = pos2(rect.left() + 33., rect.center().y - text.size().y * 0.5);
            painter.galley(origin, text, BG);
        }
        response
    }
}

pub(crate) fn primary(text: &str) -> impl egui::Widget + use<> {
    let label = RichText::new(text).strong().color(BG);
    move |ui:&mut egui::Ui| {
        let pos = ui.painter().add(Shape::Noop);
        let response=ui.add(egui::Button::new(label).fill(C::TRANSPARENT).stroke(Stroke::NONE).corner_radius(8));
        if ui.is_rect_visible(response.rect) {
            ui.painter().set(pos,gradient_box(response.rect,8.));
            if response.hovered() || response.has_focus() {
                ui.painter().rect_stroke(response.rect,8,Stroke::new(1.,WHITE),StrokeKind::Inside);
            }
        }
        response
    }
}

pub(crate) fn tabs<T: PartialEq + Copy, const N: usize>(
    ui: &mut egui::Ui,
    current: &mut T,
    options: [(T, &str); N],
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (value, label) in options {
            let selected = *current == value;
            let button =
                egui::Button::new(RichText::new(label).color(if selected { ICE } else { MUTED }))
                    .selected(selected)
                    .corner_radius(7);
            if ui.add(button).clicked() {
                *current = value;
            }
        }
    });
}

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Grid,
    Person,
    Shirt,
    Sparkle,
    Bag,
    Car,
    Target,
    Bars,
    Globe,
    Checks,
    File,
    Library,
    Transfer,
    Search,
    Folder,
}

pub(crate) fn icon(painter: &Painter, center: Pos2, name: Icon, color: C) {
    let px = |x: f32, y: f32| center + vec2(x, y);
    let stroke = Stroke::new(1.4, color);
    let outline = |l, t, r, b, round| {
        painter.rect_stroke(
            Rect::from_min_max(px(l, t), px(r, b)),
            round,
            stroke,
            StrokeKind::Inside,
        );
    };
    let line = |a, b| {
        painter.line_segment([a, b], stroke);
    };
    let path = |coords: &[(f32, f32)]| {
        painter.add(Shape::line(
            coords.iter().map(|&(x, y)| px(x, y)).collect(),
            stroke,
        ));
    };
    match name {
        Icon::Grid => {
            for x in [-7.5, 1.5] {
                for y in [-7.5, 1.5] {
                    outline(x, y, x + 6., y + 6., 1);
                }
            }
        }
        Icon::Person => {
            painter.circle_stroke(px(0., -4.), 3.3, stroke);
            path(&[
                (-7., 7.),
                (-6., 3.),
                (-3., 1.),
                (3., 1.),
                (6., 3.),
                (7., 7.),
            ]);
        }
        Icon::Shirt => path(&[
            (-3., -7.),
            (-8., -4.),
            (-6., 0.),
            (-4., -1.),
            (-4., 7.),
            (4., 7.),
            (4., -1.),
            (6., 0.),
            (8., -4.),
            (3., -7.),
            (1.6, -5.),
            (-1.6, -5.),
            (-3., -7.),
        ]),
        Icon::Sparkle => path(&[
            (0., -8.),
            (2., -2.),
            (8., 0.),
            (2., 2.),
            (0., 8.),
            (-2., 2.),
            (-8., 0.),
            (-2., -2.),
            (0., -8.),
        ]),
        Icon::Bag => {
            outline(-7., -3., 7., 7., 2);
            path(&[(-3., -3.), (-3., -7.), (3., -7.), (3., -3.)]);
        }
        Icon::Car => {
            outline(-8., -1., 8., 5., 2);
            path(&[(-6., -1.), (-4., -6.), (4., -6.), (6., -1.)]);
            for x in [-5., 5.] {
                line(px(x, 5.), px(x, 7.));
                painter.circle_filled(px(x, 2.), 0.8, color);
            }
        }
        Icon::Target => {
            painter.circle_stroke(center, 7., stroke);
            painter.circle_stroke(center, 3., stroke);
            for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                line(px(x * 5., y * 5.), px(x * 9., y * 9.));
            }
        }
        Icon::Bars => {
            path(&[(-7., -7.), (-7., 7.), (7., 7.)]);
            for (x, y) in [(-3., 0.), (1., -4.), (5., -7.)] {
                line(px(x, 4.), px(x, y));
            }
        }
        Icon::Globe => {
            painter.circle_stroke(center, 7.5, stroke);
            line(px(-7., 0.), px(7., 0.));
            path(&[
                (0., -7.),
                (-3., -4.),
                (-3., 4.),
                (0., 7.),
                (3., 4.),
                (3., -4.),
                (0., -7.),
            ]);
        }
        Icon::Checks => {
            for y in [-5., 3.] {
                path(&[(-7., y), (-5., y + 2.), (-2., y - 2.)]);
                line(px(1., y), px(7., y));
            }
        }
        Icon::File => {
            path(&[
                (-6., -8.),
                (2., -8.),
                (6., -4.),
                (6., 8.),
                (-6., 8.),
                (-6., -8.),
            ]);
            path(&[(2., -8.), (2., -4.), (6., -4.)]);
            for y in [0., 4.] {
                line(px(-3., y), px(3., y));
            }
        }
        Icon::Library => {
            outline(-7., -7., -3., 7., 1);
            outline(-2., -7., 2., 7., 1);
            line(px(4., -6.), px(8., 7.));
        }
        Icon::Transfer => {
            path(&[(-7., -3.), (7., -3.), (3., -7.)]);
            path(&[(7., 3.), (-7., 3.), (-3., 7.)]);
        }
        Icon::Search => {
            painter.circle_stroke(px(-1.5, -1.5), 5., stroke);
            line(px(2., 2.), px(7., 7.));
        }
        Icon::Folder => path(&[
            (-8., -5.),
            (-2., -5.),
            (0., -2.),
            (8., -2.),
            (8., 6.),
            (-8., 6.),
            (-8., -5.),
        ]),
    }
}

pub(crate) fn nav_row(
    ui: &mut egui::Ui,
    title: &str,
    glyph: Icon,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), if ui.ctx().screen_rect().height()<750. {29.} else {34.}), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
    });
    if selected || response.hovered() || response.has_focus() {
        let fill = if selected {
            ACTIVE
        } else if response.hovered() {
            HOVER
        } else {
            C::from_rgb(19, 31, 42)
        };
        let border = if response.has_focus() {
            ICE
        } else if selected {
            C::from_rgb(44, 83, 88)
        } else {
            C::from_rgb(55, 73, 90)
        };
        ui.painter().rect(
            rect,
            7,
            fill,
            Stroke::new(1., border),
            StrokeKind::Inside,
        );
    }
    let ink = if selected { ICE } else { MUTED };
    if selected {
        let marker = Rect::from_center_size(
            rect.left_center() + vec2(2., 0.),
            vec2(3., rect.height() - 10.),
        );
        ui.painter().add(vice_gradient(marker, true));
    }
    icon(ui.painter(), rect.left_center() + vec2(17., 0.), glyph, ink);
    row_text(
        ui,
        rect,
        34.,
        9.,
        rect.center().y,
        title,
        if selected {
            display(14.)
        } else {
            FontId::proportional(14.)
        },
        if selected { SKY } else { MUTED },
    );
    response
}

fn row_text(
    ui: &egui::Ui,
    rect: Rect,
    inset: f32,
    trailing: f32,
    center_y: f32,
    text: &str,
    font: FontId,
    color: C,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = (rect.width() - inset - trailing).max(1.);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    ui.painter_at(rect).galley(
        pos2(rect.left() + inset, center_y - galley.size().y * 0.5),
        galley,
        color,
    );
}

pub(crate) fn record_row(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    glyph: Icon,
    selected: bool,
) -> egui::Response {
    record_row_with_photo(ui, title, detail, glyph, selected, None)
}

pub(crate) fn focus_mode(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::new("vice-focus")).unwrap_or(false))
}

pub(crate) fn set_focus_mode(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("vice-focus"), on));
}

pub(crate) fn record_row_with_photo(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    glyph: Icon,
    selected: bool,
    photo: Option<&egui::TextureHandle>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
    });
    let active = response.hovered() || response.has_focus();
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        7,
        if selected {
            ACTIVE
        } else if active {
            HOVER
        } else {
            RAIL
        },
        Stroke::new(
            1.,
            if selected || response.has_focus() {
                ICE
            } else {
                EDGE
            },
        ),
        StrokeKind::Inside,
    );
    let inset = if focus_mode(ui.ctx()) {
        12.
    } else if let Some(photo) = photo {
        let tile = Rect::from_min_size(rect.left_top() + vec2(6., 6.), vec2(54., 40.));
        if photo.size()[0] == photo.size()[1] {
            painter.rect_filled(tile, 4, BG);
            painter.image(
                photo.id(),
                Rect::from_center_size(tile.center(), Vec2::splat(tile.height())),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                C::WHITE,
            );
        } else {
            cover(ui, photo, tile, 0.6, C::WHITE);
        }
        68.
    } else {
        icon(
            &painter,
            rect.left_center() + vec2(18., 0.),
            glyph,
            if selected { ICE } else { MUTED },
        );
        36.
    };
    row_text(
        ui,
        rect,
        inset,
        9.,
        rect.top() + 16.,
        title,
        egui::TextStyle::Button.resolve(ui.style()),
        WHITE,
    );
    row_text(
        ui,
        rect,
        inset,
        9.,
        rect.top() + 35.,
        detail,
        FontId::proportional(12.),
        MUTED,
    );
    response.on_hover_text(format!("{title}\n{detail}"))
}

pub(crate) fn tile(ui: &mut egui::Ui, title: &str, detail: &str, glyph: Icon, accent: C) -> bool {
    let (r, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 82.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    let active = response.hovered() || response.has_focus();
    let p = ui.painter().with_clip_rect(r);
    p.rect(
        r,
        10,
        if active { HOVER } else { PANEL },
        Stroke::new(1., if active { accent } else { EDGE }),
        StrokeKind::Inside,
    );
    let chip = Rect::from_min_size(r.min + vec2(13., 14.), vec2(30., 30.));
    p.rect_filled(chip, 6, BG);
    icon(&p, chip.center(), glyph, accent);
    row_text(ui, r, 54., 29., r.top() + 25., title, display(16.), WHITE);
    row_text(
        ui,
        r,
        54.,
        12.,
        r.top() + 50.,
        detail,
        FontId::proportional(12.5),
        MUTED,
    );
    p.text(
        r.right_top() + vec2(-13., 16.),
        egui::Align2::RIGHT_TOP,
        "›",
        FontId::proportional(17.),
        accent,
    );
    response.on_hover_text(detail).clicked()
}

pub(crate) fn cover(ui: &egui::Ui, texture: &egui::TextureHandle, rect: Rect, focus: f32, tint: C) {
    let ratio = rect.aspect_ratio() / texture.aspect_ratio();
    let (min, max) = if ratio >= 1. {
        let height = ratio.recip();
        let y = (1. - height) * focus;
        (pos2(0., y), pos2(1., y + height))
    } else {
        let x = (1. - ratio) * 0.5;
        (pos2(x, 0.), pos2(x + ratio, 1.))
    };
    let mut mesh = egui::Mesh::with_texture(texture.id());
    mesh.add_rect_with_uv(rect, Rect::from_min_max(min, max), tint);
    ui.painter().add(mesh);
}

pub(crate) fn contrast_overlay(painter: &Painter, rect: Rect, left_alpha: u8, right_alpha: u8) {
    let mut mesh = egui::Mesh::default();
    for (pos, alpha) in [
        (rect.left_top(), left_alpha),
        (rect.right_top(), right_alpha),
        (rect.right_bottom(), right_alpha),
        (rect.left_bottom(), left_alpha),
    ] {
        mesh.colored_vertex(pos, C::from_rgba_unmultiplied(8, 12, 18, alpha));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}
