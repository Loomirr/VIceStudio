use eframe::egui::{
    self, Color32 as C, FontFamily, FontId, Frame, Margin, Painter, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};

#[path = "console_badge.rs"]
mod console_badge;
#[path = "paint_sample.rs"]
pub(crate) mod paint_sample;
#[path = "studio_motion.rs"]
mod motion;
pub(crate) use motion::*;
#[path = "studio_dialog.rs"]
mod dialogs;
pub(crate) use dialogs::*;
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
    // Raw meshes get no smoothing, so the last point fades out by itself.
    let soft=0.5_f32.min(r.width()*0.25).min(r.height()*0.25);
    let steps=if rad<3. {3} else {10};
    let mut rim=Vec::new();
    for (k,center) in [inside.right_bottom(),inside.left_bottom(),inside.left_top(),inside.right_top()].into_iter().enumerate() {
        for step in 0..=steps {
            let angle=(k as f32+step as f32/steps as f32)*std::f32::consts::FRAC_PI_2;
            let out=vec2(angle.cos(),angle.sin());
            // Square corners still need both edges pushed out.
            let push=if rad<0.5 {vec2(out.x.signum()*f32::from(out.x.abs()>0.01),out.y.signum()*f32::from(out.y.abs()>0.01))} else {out};
            rim.push((center+out*rad,push));
        }
    }
    let shade=|x:f32| dusk(((x-r.left())/r.width().max(1.)).clamp(0.,1.));
    for (at,out) in &rim {mesh.colored_vertex(*at-*out*soft,shade(at.x));}
    let n=rim.len() as u32;
    for i in 2..n {mesh.add_triangle(0,i-1,i);}
    for (at,out) in &rim {mesh.colored_vertex(*at+*out*soft,C::TRANSPARENT);}
    for i in 0..n {
        let j=(i+1)%n;
        mesh.add_triangle(i,j,n+i);
        mesh.add_triangle(j,n+j,n+i);
    }
    Shape::mesh(mesh)
}

/// The character photo used on every stage.
pub(crate) fn character_photo(ctx: &egui::Context, jason: bool) -> Option<egui::TextureHandle> {
    let (name, bytes) = if jason {
        ("Jason", include_bytes!("../assets/art/jason-screenshot.jpg").as_slice())
    } else {
        ("Lucia", include_bytes!("../assets/art/lucia-screenshot.jpg").as_slice())
    };
    crate::catalog::texture(ctx, name, bytes)
}

/// A level as clickable steps. Steps above `limit` are drawn but can't be picked.
pub(crate) fn steps(ui: &mut egui::Ui, label: &str, choice: &mut u32, count: u32, limit: u32) {
    ui.horizontal(|ui| {
        let (name, _) = ui.allocate_exact_size(vec2(86., 26.), Sense::hover());
        ui.painter().text(name.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.5), MUTED);
        ui.spacing_mut().item_spacing.x = 4.;
        let width = ((ui.available_width() - 70.) / count as f32 - 4.).clamp(20., 74.);
        for level in 0..count {
            let open = level <= limit;
            let (r, response) = ui.allocate_exact_size(vec2(width, 26.), if open { Sense::click() } else { Sense::hover() });
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, open, *choice == level, format!("{label} level {}", level + 1)));
            let bar = Rect::from_center_size(r.center(), vec2(r.width(), if response.hovered() && open { 13. } else { 9. }));
            ui.painter().rect_filled(bar, 4.5, if open { EDGE } else { EDGE.gamma_multiply(0.4) });
            let on = if still(ui.ctx()) { f32::from(level <= *choice) } else { ui.ctx().animate_bool_with_time(response.id, level <= *choice, 0.18) };
            if on > 0. {
                let t = level as f32 / (count - 1).max(1) as f32;
                let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
                let color = C::from_rgb(mix(ICE.r(), PINK.r()), mix(ICE.g(), PINK.g()), mix(ICE.b(), PINK.b()));
                ui.painter().rect_filled(bar, 4.5, color.gamma_multiply(on));
            }
            if response.has_focus() {
                ui.painter().rect_stroke(r, 5, Stroke::new(1., WHITE), StrokeKind::Outside);
            }
            if response.clicked() {
                *choice = level;
            }
            if !open {
                response.on_hover_text("The game doesn't save this level for this character.");
            }
        }
        ui.add_space(6.);
        ui.label(RichText::new(format!("{} of {count}", *choice + 1)).font(display(14.)).color(WHITE));
    });
}

pub(crate) fn portrait(ui:&egui::Ui,r:Rect,jason:bool) {
    ui.painter().rect_filled(r,15,PANEL);
    if let Some(tex)=character_photo(ui.ctx(),jason){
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

/// A titled block without a box: title, hairline, contents.
pub(crate) fn group<R>(ui: &mut egui::Ui, title: &str, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(12.);
    ui.label(RichText::new(title).font(display(17.)).color(WHITE));
    let line = ui.cursor().min;
    ui.painter().hline(line.x..=line.x + ui.available_width(), line.y - 2., Stroke::new(1., EDGE));
    ui.add_space(6.);
    let inner = contents(ui);
    ui.add_space(4.);
    inner
}

/// A catalogue photo with its name underneath, for picking from a shelf.
pub(crate) fn photo_tile(ui: &mut egui::Ui, size: Vec2, title: &str, group: &str, id: &str, owner: &str, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
    if !ui.is_rect_visible(r) {
        return response;
    }
    let hot = response.hovered() || response.has_focus();
    if on {
        ui.painter().add(gradient_box(r.expand(2.), 11.));
    }
    ui.painter().rect_filled(r, 9, if hot { ACTIVE } else { C::from_rgb(26, 37, 55) });
    let picture = Rect::from_min_max(r.min + vec2(5., 5.), r.max - vec2(5., 25.));
    let mut art = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(picture).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    art.set_clip_rect(picture.intersect(ui.clip_rect()));
    if focus_mode(ui.ctx()) || !crate::catalog::item_art(&mut art, group, id, owner, picture.size()) {
        let initial: String = title.chars().filter(|c| c.is_alphanumeric()).take(1).collect();
        ui.painter().text(picture.center(), egui::Align2::CENTER_CENTER, initial, display(28.), EDGE);
    }
    let mut text = egui::text::LayoutJob::simple_singleline(title.into(), FontId::proportional(12.5), WHITE);
    text.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 14.);
    let galley = ui.painter().layout_job(text);
    ui.painter().galley(r.left_bottom() + vec2(7., -7. - galley.size().y), galley, WHITE);
    if !on {
        ui.painter().rect_stroke(r, 9, Stroke::new(1., if hot { ICE } else { EDGE }), StrokeKind::Inside);
    }
    response
}

/// A clickable record: name and owner on the left, its value on the right.
pub(crate) fn value_row(ui: &mut egui::Ui, name: &str, detail: &str, value: &str, on: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width().min(860.), 30.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{name}  ·  {detail}  ·  {value}")));
    let hot = response.hovered() || response.has_focus();
    let p = ui.painter_at(r);
    if on || hot {
        p.rect_filled(r, 7, if on { ACTIVE } else { HOVER });
    }
    let width = p.text(r.right_center() - vec2(12., 0.), egui::Align2::RIGHT_CENTER, value, display(14.), WHITE).width();
    let mid = r.left() + r.width() * 0.6;
    p.text(pos2(mid, r.center().y), egui::Align2::LEFT_CENTER, detail, FontId::proportional(13.), MUTED);
    let mut text = egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(14.5), WHITE);
    text.wrap = egui::text::TextWrapping::truncate_at_width((mid - r.left() - 24.).min(r.width() - width - 40.).max(40.));
    let galley = p.layout_job(text);
    p.galley(pos2(r.left() + 12., r.center().y - galley.size().y * 0.5), galley, WHITE);
    p.hline(r.x_range(), r.bottom(), Stroke::new(1., EDGE.gamma_multiply(0.5)));
    response
}

/// One line of a checklist: a dot, a name and where it stands.
pub(crate) fn status_row(ui: &mut egui::Ui, filled: bool, color: C, name: &str, status: &str) {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width().min(640.), 25.), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}, {status}")));
    let p = ui.painter_at(r);
    let dot = r.left_center() + vec2(8., 0.);
    if filled {
        p.circle_filled(dot, 4., color);
    } else {
        p.circle_stroke(dot, 3.5, Stroke::new(1.2, color));
    }
    let width = p.text(r.right_center(), egui::Align2::RIGHT_CENTER, status, FontId::proportional(13.5), color).width();
    let mut text = egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(14.5), WHITE);
    text.wrap = egui::text::TextWrapping::truncate_at_width((r.width() - width - 46.).max(40.));
    let galley = p.layout_job(text);
    p.galley(pos2(r.left() + 24., r.center().y - galley.size().y * 0.5), galley, WHITE);
}

/// A bar you drag to set its value, with the number beside it.
pub(crate) fn meter_slider(ui: &mut egui::Ui, id: impl std::hash::Hash, label: &str, value: &mut u8, max: u8) {
    let id = ui.make_persistent_id(id);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 76.).clamp(160., 520.);
        let (r, _) = ui.allocate_exact_size(vec2(width, 30.), Sense::hover());
        let side = (width * 0.26).clamp(86., 130.);
        let track = Rect::from_min_max(pos2(r.left() + side, r.center().y - 4.5), pos2(r.right() - 8., r.center().y + 4.5));
        let response = ui.interact(track.expand2(vec2(8., 10.)), id, Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*value), label));
        if let Some(at) = response.interact_pointer_pos() {
            *value = (egui::remap_clamp(at.x, track.x_range(), 0. ..=1.) * f32::from(max)).round() as u8;
            response.request_focus();
        }
        if response.has_focus() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) { *value = value.saturating_add(1).min(max); }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) { *value = value.saturating_sub(1); }
            });
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        }
        let target = f32::from(*value) / f32::from(max);
        let shown = follow(ui.ctx(), id.with("bar"), target, 0.2, response.dragged());
        let p = ui.painter();
        p.text(r.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.5), MUTED);
        p.rect_filled(track, 4.5, EDGE);
        let end = track.left() + track.width() * shown;
        p.add(gradient_box(Rect::from_min_max(track.min, pos2(end.max(track.left() + 9.), track.bottom())), 4.5));
        let hot = response.hovered() || response.dragged() || response.has_focus();
        let grip = if still(ui.ctx()) { f32::from(hot) } else { ui.ctx().animate_bool_with_time(id.with("grip"), hot, 0.12) };
        p.circle(pos2(end, track.center().y), 6.5 + 2. * grip, WHITE, Stroke::new(2., if response.has_focus() { ICE } else { BG }));
        ui.add(egui::DragValue::new(value).range(0..=max));
    });
}

/// A filter chip with an optional count.
pub(crate) fn pill(ui: &mut egui::Ui, on: bool, label: &str, count: &str) -> egui::Response {
    let mut text = egui::text::LayoutJob::default();
    let format = |color, size| egui::TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
    text.append(label, 0., format(if on { ICE } else { WHITE }, 14.));
    if !count.is_empty() {
        text.append(count, 7., format(MUTED, 12.5));
    }
    ui.add(egui::Button::new(text).selected(on).corner_radius(14).stroke(Stroke::new(1., if on { ICE } else { EDGE })))
}

/// Nothing to show: icon, title and one line about what to do.
pub(crate) fn empty(ui: &mut egui::Ui, glyph: Icon, title: &str, line: &str) {
    ui.add_space(26.);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(58., 58.), Sense::hover());
        ui.painter().rect_filled(r, 15, ICE.gamma_multiply(0.14));
        icon(ui.painter(), r.center(), glyph, ICE);
        ui.add_space(8.);
        ui.label(RichText::new(title).font(display(19.)).color(WHITE));
        ui.label(RichText::new(line).color(MUTED));
    });
    ui.add_space(20.);
}

/// A side list and one content pane. On a narrow window the list wraps on top.
pub(crate) fn side_pages<T: PartialEq + Copy, R>(
    ui: &mut egui::Ui,
    current: &mut T,
    groups: &[(&str, &[(T, &str)])],
    contents: impl FnOnce(&mut egui::Ui, T) -> R,
) -> R {
    if ui.available_width() < 720. {
        ui.horizontal_wrapped(|ui| {
            for (value, label) in groups.iter().flat_map(|g| g.1) {
                if pill(ui, current == value, label, "").clicked() {
                    *current = *value;
                }
            }
        });
        ui.add_space(8.);
        return contents(ui, *current);
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(206.);
            ui.spacing_mut().item_spacing.y = 2.;
            for (n, (title, pages)) in groups.iter().enumerate() {
                if n > 0 {
                    ui.add_space(12.);
                }
                ui.label(RichText::new(*title).size(12.5).color(MUTED));
                for (value, label) in *pages {
                    let on = current == value;
                    let (r, response) = ui.allocate_exact_size(vec2(200., 31.), Sense::click());
                    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label));
                    let lit = if still(ui.ctx()) { f32::from(on || response.hovered()) } else {
                        // Quick in, slower out.
                        let want = on || response.hovered();
                        ui.ctx().animate_bool_with_time(response.id, want, if want { 0.1 } else { 0.22 })
                    };
                    ui.painter().rect_filled(r, 8, if on { ACTIVE } else { HOVER }.gamma_multiply(lit));
                    if on {
                        ui.painter().add(gradient_box(Rect::from_min_size(r.min + vec2(0., 7.), vec2(3., 17.)), 1.5));
                    }
                    if response.has_focus() {
                        ui.painter().rect_stroke(r, 8, Stroke::new(1., ICE), StrokeKind::Inside);
                    }
                    ui.painter().text(r.left_center() + vec2(13., 0.), egui::Align2::LEFT_CENTER, *label, FontId::proportional(14.5), if on { WHITE } else { MUTED });
                    if response.clicked() {
                        *current = *value;
                    }
                }
            }
        });
        ui.add_space(22.);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            contents(ui, *current)
        })
        .inner
    })
    .inner
}

fn motion_file() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().map(|p| p.with_file_name("vice-motion.json"))
}
/// Carry a saved "Reduce motion" choice into the running app.
pub(crate) fn load_motion(ctx: &egui::Context) {
    let reduced = motion_file().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(false);
    if reduced {
        ctx.all_styles_mut(|s| s.animation_time = 0.);
    }
}
pub(crate) fn motion_setting(ui: &mut egui::Ui) {
    let mut reduced = ui.style().animation_time <= 0.;
    if switch(ui, &mut reduced, "Reduce motion", "Everything changes at once instead of gliding.").changed() {
        let time = if reduced { 0. } else { egui::Style::default().animation_time };
        ui.ctx().all_styles_mut(|s| s.animation_time = time);
        if let Some(path) = motion_file() {
            // A failed write only means the choice lasts until the app closes.
            let _ = std::fs::write(path, if reduced { "true" } else { "false" });
        }
    }
}

/// Whether names from parts of the story this save hasn't reached may show. Off
/// every time the app starts.
pub(crate) fn spoilers(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::new("vice-spoilers")).unwrap_or(false))
}
pub(crate) fn spoiler_switch(ui: &mut egui::Ui) {
    let mut on = spoilers(ui.ctx());
    if ui.checkbox(&mut on, "Show story spoilers").on_hover_text("Names of missions this save hasn't reached yet.").changed() {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("vice-spoilers"), on));
    }
}

/// True when movement is off: focus mode, or animations disabled in the style.
pub(crate) fn still(ctx: &egui::Context) -> bool {
    focus_mode(ctx) || ctx.style().animation_time <= 0.
}

/// cubic-bezier(0.16, 1, 0.3, 1): fast start, long settle.
pub(crate) fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let axis = |a: f32, b: f32, u: f32| 3. * a * u * (1. - u).powi(2) + 3. * b * u * u * (1. - u) + u.powi(3);
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..14 {
        let mid = (lo + hi) * 0.5;
        if axis(0.16, 0.3, mid) < t { lo = mid } else { hi = mid }
    }
    axis(1., 1., (lo + hi) * 0.5)
}

/// A value that eases to its target: cubic-bezier(0.77, 0, 0.175, 1), for things
/// already on screen. Redirecting it starts again from where it is.
pub(crate) fn glide(ctx: &egui::Context, id: egui::Id, target: f32, seconds: f32) -> f32 {
    if still(ctx) {
        ctx.data_mut(|d| d.insert_temp(id, (target, target, f64::MIN)));
        return target;
    }
    let now = ctx.input(|i| i.time);
    let (from, to, start) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(id)).unwrap_or((target, target, f64::MIN));
    let at = |from: f32, to: f32, start: f64| {
        let t = (((now - start) / f64::from(seconds)) as f32).clamp(0., 1.);
        // Close fit of the curve: slow, fast, slow.
        let t = if t < 0.5 { 8. * t.powi(4) } else { 1. - (-2. * t + 2.).powi(4) / 2. };
        from + (to - from) * t
    };
    let value = at(from, to, start);
    let (from, to, start) = if to == target { (from, to, start) } else { (value, target, now) };
    ctx.data_mut(|d| d.insert_temp(id, (from, to, start)));
    if now - start < f64::from(seconds) {
        ctx.request_repaint();
    }
    at(from, to, start)
}

/// The same, for something that can be dragged: while held it sits right on the target,
/// and it stays there when let go.
pub(crate) fn follow(ctx: &egui::Context, id: egui::Id, target: f32, seconds: f32, held: bool) -> f32 {
    if held {
        ctx.data_mut(|d| d.insert_temp(id, (target, target, f64::MIN)));
        return target;
    }
    glide(ctx, id, target, seconds)
}

/// One choice of a few, with a pill that glides to it.
pub(crate) fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, current: &mut T, options: &[(T, &str)]) {
    let id = ui.make_persistent_id(id);
    let texts: Vec<_> = options.iter().map(|(_, label)| ui.painter().layout_no_wrap((*label).into(), display(13.5), WHITE)).collect();
    let widths: Vec<f32> = texts.iter().map(|t| t.size().x + 26.).collect();
    let (bar, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6., 32.), Sense::hover());
    ui.painter().rect(bar, 16, C::from_black_alpha(120), Stroke::new(1., EDGE), StrokeKind::Inside);
    let left = |n: usize| bar.left() + 3. + widths[..n].iter().sum::<f32>();
    if let Some(on) = options.iter().position(|(v, _)| v == current) {
        let x = glide(ui.ctx(), id.with("x"), left(on) - bar.left(), 0.24);
        let w = glide(ui.ctx(), id.with("w"), widths[on], 0.24);
        let pill = Rect::from_min_size(pos2(bar.left() + x, bar.top() + 3.), vec2(w, bar.height() - 6.));
        ui.painter().rect(pill, 13, ACTIVE, Stroke::new(1., ICE.gamma_multiply(0.7)), StrokeKind::Inside);
    }
    for (n, ((value, label), text)) in options.iter().zip(texts).enumerate() {
        let r = Rect::from_min_size(pos2(left(n), bar.top() + 3.), vec2(widths[n], bar.height() - 6.));
        let response = ui.interact(r, id.with(n), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = value == current;
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *label));
        let color = if on { ICE } else if response.hovered() { WHITE } else { MUTED };
        ui.painter().galley_with_override_text_color(r.center() - text.size() * 0.5, text, color);
        if response.has_focus() {
            ui.painter().rect_stroke(r, 13, Stroke::new(1., WHITE), StrokeKind::Inside);
        }
        if response.clicked() {
            *current = *value;
        }
    }
}

/// 0 to 1 over `seconds` since `id` was first drawn, eased.
pub(crate) fn entrance(ctx: &egui::Context, id: egui::Id, seconds: f32) -> f32 {
    if still(ctx) {
        return 1.;
    }
    let now = ctx.input(|i| i.time);
    let start = ctx.data_mut(|d| *d.get_temp_mut_or(id, now));
    let t = ((now - start) as f32 / seconds).min(1.);
    if t < 1. {
        ctx.request_repaint();
    }
    ease_out(t)
}

/// A labelled bar on a faint track. It fills when it first appears and glides to
/// a new value.
pub(crate) fn meter(ui: &mut egui::Ui, id: impl std::hash::Hash, label: &str, share: f32, value: &str) -> egui::Response {
    let id = ui.make_persistent_id(id);
    let width = ui.available_width().min(520.);
    let (r, response) = ui.allocate_exact_size(vec2(width, 25.), egui::Sense::hover());
    let target = share.clamp(0., 1.);
    let shown = if still(ui.ctx()) { target } else { ui.ctx().animate_value_with_time(id, target, 0.35) } * entrance(ui.ctx(), id.with("in"), 0.7);
    let p = ui.painter_at(r);
    let side = (width * 0.34).clamp(96., 170.);
    p.text(r.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(14.), MUTED);
    p.text(r.right_center(), egui::Align2::RIGHT_CENTER, value, display(14.), WHITE);
    let track = Rect::from_min_max(pos2(r.left() + side, r.center().y - 3.5), pos2(r.right() - 52., r.center().y + 3.5));
    p.rect_filled(track, 3.5, EDGE);
    if shown > 0.005 {
        let fill = Rect::from_min_size(track.min, vec2((track.width() * shown).max(7.), 7.));
        p.add(gradient_box(fill, 3.5));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, true, format!("{label} {value}")));
    response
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
            // A press dips the button slightly and springs back.
            let down = ui.ctx().animate_bool_with_time(response.id.with("press"), response.is_pointer_button_down_on(), 0.12);
            let dip = if still(ui.ctx()) { 0. } else { down };
            ui.painter().set(pos,gradient_box(response.rect.shrink2(response.rect.size() * 0.015 * dip),8.));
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
    Home,
    Gear,
    Wrench,
    Tick,
    Lock,
    Hat,
    Trousers,
    Boot,
    Gem,
    Cloud,
    Screen,
    Pad,
}

pub(crate) fn icon(painter: &Painter, center: Pos2, name: Icon, color: C) {
    icon_sized(painter, center, name, color, 1.);
}
pub(crate) fn icon_sized(painter: &Painter, center: Pos2, name: Icon, color: C, k: f32) {
    let px = |x: f32, y: f32| center + vec2(x, y) * k;
    let stroke = Stroke::new(1.4 * k.sqrt(), color);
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
            painter.circle_stroke(px(0., -4.), 3.3 * k, stroke);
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
                painter.circle_filled(px(x, 2.), 0.8 * k, color);
            }
        }
        Icon::Target => {
            painter.circle_stroke(center, 7. * k, stroke);
            painter.circle_stroke(center, 3. * k, stroke);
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
            painter.circle_stroke(center, 7.5 * k, stroke);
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
            painter.circle_stroke(px(-1.5, -1.5), 5. * k, stroke);
            line(px(2., 2.), px(7., 7.));
        }
        Icon::Home => {
            path(&[(-8., 0.), (0., -7.5), (8., 0.)]);
            path(&[(-5.5, -1.5), (-5.5, 7.), (5.5, 7.), (5.5, -1.5)]);
        }
        Icon::Gear => {
            painter.circle_stroke(center, 5. * k, stroke);
            painter.circle_stroke(center, 1.8 * k, stroke);
            for n in 0..8 {
                let d = Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4);
                line(px(d.x * 5.2, d.y * 5.2), px(d.x * 7.8, d.y * 7.8));
            }
        }
        Icon::Wrench => path(&[(-7., 5.), (0., -2.), (-0.5, -5.), (2.5, -8.), (3., -4.5), (4.5, -3.), (8., -2.5), (5., 0.5), (2., 0.), (-5., 7.), (-7., 5.)]),
        Icon::Tick => path(&[(-5., 0.5), (-1.5, 4.), (5.5, -4.)]),
        Icon::Lock => {
            outline(-6., -1., 6., 8., 2);
            path(&[(-3.5, -1.), (-3.5, -5.), (-2., -7.5), (2., -7.5), (3.5, -5.), (3.5, -1.)]);
        }
        Icon::Hat => {
            path(&[(-9., 5.), (-4.5, 3.), (-4., -4.), (-1.5, -6.5), (1.5, -6.5), (4., -4.), (4.5, 3.), (9., 5.)]);
            path(&[(-9., 5.), (-4., 7.), (4., 7.), (9., 5.)]);
        }
        Icon::Trousers => path(&[(-5., -8.), (5., -8.), (6., 8.), (2., 8.), (0., -1.), (-2., 8.), (-6., 8.), (-5., -8.)]),
        Icon::Boot => path(&[(-4., -8.), (2., -8.), (2., 1.), (7., 3.), (8., 7.), (-4., 7.), (-4., -8.)]),
        Icon::Gem => {
            path(&[(-5., -6.), (5., -6.), (8., -1.), (0., 8.), (-8., -1.), (-5., -6.)]);
            path(&[(-8., -1.), (8., -1.)]);
        }
        Icon::Cloud => path(&[(-5., 6.), (-8., 3.5), (-7.5, 0.), (-5., -1.5), (-3.5, -5.), (0.5, -6.5), (4., -4.), (5., -1.), (8., 0.5), (8., 4.5), (5., 6.), (-5., 6.)]),
        Icon::Screen => {
            outline(-8., -7., 8., 4., 2);
            line(px(0., 4.), px(0., 7.5));
            line(px(-4., 7.5), px(4., 7.5));
        }
        Icon::Pad => {
            path(&[(-5., -5.), (5., -5.), (7.5, -2.), (8.5, 4.), (6.5, 6.), (3.5, 2.), (-3.5, 2.), (-6.5, 6.), (-8.5, 4.), (-7.5, -2.), (-5., -5.)]);
            line(px(-5., -1.5), px(-2., -1.5));
            line(px(-3.5, -3.), px(-3.5, 0.));
            painter.circle_filled(px(3., -2.6), 0.9 * k, color);
            painter.circle_filled(px(5., -0.8), 0.9 * k, color);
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
    let (rect, _) = plate(ui, rect.shrink2(vec2(2., 2.)), &response, selected, 11.);
    let painter = ui.painter_at(rect);
    let inset = if focus_mode(ui.ctx()) {
        12.
    } else if let Some(photo) = photo {
        let tile = Rect::from_min_size(rect.left_top() + vec2(5., 5.), vec2(54., rect.height() - 10.));
        if photo.size()[0] == photo.size()[1] {
            painter.rect_filled(tile, 8, C::from_rgb(31, 42, 64));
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
