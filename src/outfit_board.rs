use super::*;
use crate::studio_ui::{self as skin, ICE, Icon, MUTED, SKY, WHITE};
use egui::{Align2, Color32 as C, FontId, Rect, pos2, vec2};

pub(super) fn backdrop(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let key = egui::Id::new(("closet-backdrop", name));
    if let Some(tex) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return Some(tex);
    }
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(480, 480)
        .blur(4.)
        .to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    let handle = ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, handle.clone()));
    Some(handle)
}

impl WardrobePanel {
    pub(super) fn outfit_board(&mut self, ui: &mut egui::Ui) {
        let Some(Ok(view)) = &self.cached else { return };
        let (pieces, title) = if self.view == 0 {
            let Some(d) = &self.draft else { return };
            (&d.edit.pieces, outfit_name(d.edit.label))
        } else if let Some((_, worn)) = &view.active_record {
            (&worn.pieces, "Current look".into())
        } else {
            return;
        };
        let area = ui.max_rect();
        let p = ui.painter_at(area);
        p.text(
            area.min,
            Align2::LEFT_TOP,
            format!(
                "{}   /   {} {}",
                self.who.name().to_uppercase(),
                pieces.len(),
                if pieces.len() == 1 { "piece" } else { "pieces" }
            ),
            FontId::proportional(14.),
            SKY,
        );
        let heading = p.layout(
            title,
            FontId::new(39., egui::FontFamily::Name("ocean".into())),
            WHITE,
            area.width(),
        );
        let y = area.top() + 22. + heading.size().y;
        p.galley(area.min + vec2(0., 22.), heading, WHITE);
        let space = Rect::from_min_max(pos2(area.left(), y + 10.), area.max);
        if space.height() < 90. {
            return;
        }
        let building = self.view == 0;
        let ctx = ui.ctx().clone();
        let cols = if space.width() >= 400. { 3 } else { 2 };
        let rows = KINDS.len().div_ceil(cols);
        let gap = 9.;
        let size = vec2((space.width() + gap) / cols as f32 - gap, ((space.height() + gap) / rows as f32 - gap).min(196.));
        let key = ui.id().with(("slots", self.who.name(), self.view, self.draft.as_ref().map(|d| d.key)));
        let flight: Option<Flight> = ctx.data(|d| d.get_temp(flight_id()));
        let now = ctx.input(|i| i.time);
        let mut only = None;
        for (n, (name, kinds, glyph)) in KINDS.iter().enumerate() {
            let r = Rect::from_min_size(space.min + vec2((n % cols) as f32 * (size.x + gap), (n / cols) as f32 * (size.y + gap)), size);
            let worn: Vec<u32> = pieces.iter().map(|p| p.garment).filter(|id| {
                let kind = garment_category(*id, self.who);
                if kinds.is_empty() { !KINDS.iter().any(|k| k.1.contains(&&*kind)) } else { kinds.contains(&&*kind) }
            }).collect();
            let response = ui.interact(r, key.with(n), if building { egui::Sense::click() } else { egui::Sense::hover() });
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, building, format!("{name}, {} worn", worn.len())));
            let lit = skin::glow(&ctx, response.id, building && (response.hovered() || response.has_focus()));
            let come = skin::entrance(&ctx, key.with(("in", n)), 0.3 + 0.06 * n as f32);
            let mut p = ui.painter_at(r.expand(12.).intersect(area.expand(8.)));
            p.multiply_opacity(come);
            // The slot lights up when something lands in it.
            let landing = flight.filter(|f| worn.contains(&f.id));
            let age = landing.map_or(9., |f| (now - f.start) as f32);
            let flash = if skin::still(&ctx) { 0. } else { (1. - (age - FLY) / 0.7).clamp(0., 1.) * f32::from(age >= FLY) };
            if flash > 0. {
                skin::haze(&p, r.center(), r.size() * 0.72, SKY.gamma_multiply(0.34 * flash));
                ctx.request_repaint();
            }
            let shown = worn.iter().filter(|id| landing.is_none_or(|f| f.id != **id || age >= FLY || skin::still(&ctx))).count();
            if shown == 0 {
                p.rect_filled(r, 13, C::from_rgb(12, 18, 31).lerp_to_gamma(skin::HOVER, 0.5 * lit));
                dashes(&p, r, 13., egui::Stroke::new(1.3, C::from_rgb(58, 75, 105).lerp_to_gamma(ICE, lit)));
                skin::icon_sized(&p, r.center() + vec2(0., 3.), *glyph, C::from_rgb(98, 118, 152).lerp_to_gamma(ICE, lit), 2.);
            } else {
                p.rect(r, 13, C::from_rgb(24, 34, 53).lerp_to_gamma(skin::ACTIVE, 0.6 * lit), egui::Stroke::new(1.2 + flash, C::from_rgb(45, 60, 86).lerp_to_gamma(SKY, lit.max(flash))), egui::StrokeKind::Inside);
            }
            p.text(r.min + vec2(12., 9.), Align2::LEFT_TOP, *name, FontId::proportional(13.), MUTED);
            let photo = Rect::from_min_max(r.min + vec2(10., 24.), r.max - vec2(10., 26.));
            let across = worn.len().min(3);
            for (i, id) in worn.iter().take(3).enumerate() {
                let spot = Rect::from_min_size(pos2(photo.left() + photo.width() * i as f32 / across as f32, photo.top()), vec2(photo.width() / across as f32, photo.height()));
                let (tex, shape) = catalog::garment_row(&ctx, *id, self.who.name());
                if let Some(f) = landing.filter(|f| f.id == *id && age < FLY && !skin::still(&ctx)) {
                    if let Some(tex) = &tex {
                        let t = (age / FLY).clamp(0., 1.);
                        let t = if t < 0.5 { 8. * t.powi(4) } else { 1. - (-2. * t + 2.).powi(4) / 2. };
                        let at = Rect::from_min_max(f.from.min.lerp(spot.min, t), f.from.max.lerp(spot.max, t));
                        let top = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, flight_id()));
                        top.image(tex.id(), fit(tex, at), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), C::WHITE);
                    }
                    ctx.request_repaint();
                    continue;
                }
                match &tex {
                    Some(tex) => { p.image(tex.id(), fit(tex, spot), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), C::WHITE); }
                    None => skin::icon_sized(&p, spot.center(), *glyph, ICE.gamma_multiply(0.6), 1.6),
                }
                let hidden = building && self.draft.as_ref().is_some_and(|d| d.hidden.contains_key(id));
                let note = if hidden { "Print hidden" } else if matches!(*id, 0x5de8bb60 | 0xde83cfed) { "Model only" } else if shape { "Shape only" } else { "" };
                if !note.is_empty() {
                    p.text(r.right_top() + vec2(-11., 9.), Align2::RIGHT_TOP, note, FontId::proportional(11.5), SKY);
                }
            }
            if shown > 0 {
                let title = garment_name(worn[0], self.who);
                let title = if worn.len() > 1 { format!("{title}  +{}", worn.len() - 1) } else { title.to_string() };
                let mut job = egui::text::LayoutJob::simple_singleline(title, skin::display(13.), WHITE);
                job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 22.);
                let text = p.layout_job(job);
                p.galley(pos2(r.left() + 12., r.bottom() - 8. - text.size().y), text, WHITE);
            }
            let names: Vec<String> = worn.iter().map(|id| garment_name(*id, self.who).to_string()).collect();
            let hint = if names.is_empty() { format!("Show {} in the closet", name.to_lowercase()) } else { names.join("\n") };
            let response = if building || !names.is_empty() { response.on_hover_text(hint) } else { response };
            if response.clicked() {
                only = Some(kinds.first().copied());
            }
        }
        if let Some(category) = only {
            self.builder.show_only(category);
        }
    }
}

/// The parts of an outfit, the clothing groups in each, and an outline for an empty one.
const KINDS: [(&str, &[&str], Icon); 6] = [
    ("Top", &["Tops"], Icon::Shirt),
    ("Bottoms", &["Bottoms"], Icon::Trousers),
    ("Shoes", &["Shoes"], Icon::Boot),
    ("Hats", &["Hats"], Icon::Hat),
    ("Jewelry", &["Jewellery"], Icon::Gem),
    ("Extras", &[], Icon::Bag),
];

const FLY: f32 = 0.5;

/// A garment on its way from the closet to the outfit.
#[derive(Clone, Copy)]
struct Flight {
    id: u32,
    from: Rect,
    start: f64,
}
fn flight_id() -> egui::Id {
    egui::Id::new("garment-flight")
}
pub(super) fn send(ctx: &egui::Context, id: u32, from: Rect) {
    let start = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(flight_id(), Flight { id, from: from.shrink(8.), start }));
}

fn fit(tex: &egui::TextureHandle, area: Rect) -> Rect {
    let size = tex.size_vec2();
    Rect::from_center_size(area.center(), size * (area.width() / size.x).min(area.height() / size.y))
}

fn dashes(p: &egui::Painter, r: Rect, radius: f32, stroke: egui::Stroke) {
    let inside = r.shrink(radius);
    let mut points = Vec::new();
    for (k, c) in [inside.right_bottom(), inside.left_bottom(), inside.left_top(), inside.right_top()].into_iter().enumerate() {
        for i in 0..=6 {
            points.push(c + egui::Vec2::angled((k as f32 + i as f32 / 6.) * std::f32::consts::FRAC_PI_2) * (radius - 0.7));
        }
    }
    points.push(points[0]);
    p.extend(egui::Shape::dashed_line(&points, stroke, 6., 5.));
}
