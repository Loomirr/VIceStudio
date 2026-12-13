//! Wide Home browser. Selecting a row only changes the preview.
use super::*;

pub(super) fn index(
    ui: &mut egui::Ui,
    bounds: Rect,
    manuals: &[&Highlight<'_>],
    latest: Option<usize>,
    selection: &mut Option<usize>,
    start: &mut usize,
    art: &mut Art,
) {
    let p = ui.painter_at(bounds);
    let id = ui.make_persistent_id("home-manual-list");
    let rows = 5.min(manuals.len());
    *start = (*start).min(manuals.len() - rows);
    p.rect(
        bounds,
        12,
        RAIL,
        Stroke::new(1., EDGE),
        egui::StrokeKind::Inside,
    );
    let bar = Rect::from_min_size(bounds.min, vec2(bounds.width(), 40.));
    p.text(
        bar.left_center() + vec2(15., 0.),
        egui::Align2::LEFT_CENTER,
        format!("Manual saves   ·   {}", manuals.len()),
        display(15.),
        WHITE,
    );
    if *start != 0 || (selection.is_some() && *selection != latest && latest.is_some()) {
        let reset = Rect::from_center_size(bar.right_center() - vec2(41., 0.), vec2(72., 30.));
        let button = ui
            .interact(reset, id.with("reset"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Return to the latest manual save");
        button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Newest"));
        p.text(
            reset.center(),
            egui::Align2::CENTER_CENTER,
            "Newest",
            display(13.),
            if button.hovered() { WHITE } else { ICE },
        );
        if button.clicked() {
            *selection = None;
            *start = 0;
        }
    }
    if rows < manuals.len() {
        for (next, title, icon) in [
            (false, "Newer manual saves", "‹"),
            (true, "Older manual saves", "›"),
        ] {
            let hit = Rect::from_center_size(
                bar.right_center() - vec2(if next { 93. } else { 121. }, 0.),
                vec2(26., 28.),
            );
            let enabled = if next {
                *start + rows < manuals.len()
            } else {
                *start > 0
            };
            let button = ui
                .interact(
                    hit,
                    id.with(title),
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                )
                .on_hover_text(title);
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, title)
            });
            p.text(
                hit.center() - vec2(0., 2.),
                egui::Align2::CENTER_CENTER,
                icon,
                display(23.),
                if !enabled {
                    EDGE
                } else if button.hovered() {
                    WHITE
                } else {
                    ICE
                },
            );
            if enabled
                && button
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                *start = if next {
                    (*start + rows).min(manuals.len() - rows)
                } else {
                    start.saturating_sub(rows)
                };
            }
        }
    }
    let h = (bounds.height() - bar.height() - 6.) / rows as f32;
    for (i, slot) in manuals.iter().skip(*start).take(rows).enumerate() {
        let rect = Rect::from_min_size(
            pos2(bounds.left() + 6., bar.bottom() + i as f32 * h),
            vec2(bounds.width() - 12., h - 2.),
        );
        let button = ui
            .interact(
                rect,
                id.with((slot.index, slot.fingerprint)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "Preview {}\n{}  ·  {}",
                slot.title, slot.name, slot.time
            ));
        button.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("Preview {} · {} · {}", slot.name, slot.title, slot.time),
            )
        });
        if button.clicked() {
            *selection = Some(slot.index);
        }
        let chosen = (*selection).or(latest) == Some(slot.index);
        let hot = button.hovered() || button.has_focus();
        let ink = if chosen {
            ICE
        } else if hot {
            PINK
        } else {
            MUTED
        };
        if chosen || hot {
            p.rect_filled(
                rect,
                7,
                if chosen {
                    C::from_rgb(30, 48, 68)
                } else {
                    PANEL
                },
            );
            p.rect_filled(
                Rect::from_center_size(rect.left_center() + vec2(1.5, 0.), vec2(3., 22.)),
                2,
                ink,
            );
        }
        let code = slot
            .name
            .strip_prefix("SARC")
            .and_then(|s| s.parse::<u32>().ok())
            .map(|n| format!("{n:02}"))
            .unwrap_or_else(|| slot.name.to_owned());
        let (date, stamp) = slot.time.split_once("   ").unwrap_or(("", ""));
        let clock = stamp.get(..5).unwrap_or("—");
        let size = (rect.height() - 8.).clamp(30., 40.);
        let tile = Rect::from_center_size(rect.left_center() + vec2(10. + size / 2., 0.), vec2(size, size));
        // PS5 icon0 can repeat across every slot. Use the exact save's local photo only.
        let photo = art.slot_photo(ui.ctx(), slot.fingerprint);
        if let Some(photo) = &photo {
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(1. / photo.aspect_ratio(), 1.));
            p.add(egui::epaint::RectShape::filled(tile, 7, C::WHITE).with_texture(photo.id(), uv));
        } else {
            let fill = if chosen { ICE } else if hot { PINK } else { PANEL };
            p.rect_filled(tile, 7, fill);
            p.text(tile.center(), egui::Align2::CENTER_CENTER, &code, display(17.), if chosen || hot { BG } else { MUTED });
        }
        let origin = tile.right_center() + vec2(10., 0.);
        let mut job =
            egui::text::LayoutJob::simple_singleline(slot.title.to_owned(), display(14.5), WHITE);
        job.wrap.max_rows = 1;
        job.wrap.max_width = rect.right() - origin.x - 10.;
        p.galley(origin - vec2(0., 18.), p.layout_job(job), WHITE);
        p.text(
            origin + vec2(0., 10.),
            egui::Align2::LEFT_CENTER,
            if photo.is_some() { format!("{code}  ·  {clock}") } else { clock.to_owned() },
            FontId::monospace(12.),
            ink,
        );
        p.text(
            rect.right_center() + vec2(-12., 10.),
            egui::Align2::RIGHT_CENTER,
            date,
            FontId::proportional(12.),
            ink,
        );
    }
}

// Keep the face clear above the title and make text readable over bright custom shots.
pub(super) fn cover(
    p: &egui::Painter,
    rect: Rect,
    tex: &egui::TextureHandle,
    crop: Framing,
    base: C,
) {
    let uv = crop.uv(rect.aspect_ratio() / tex.aspect_ratio(), false);
    let corners = egui::CornerRadius {
        nw: 10,
        ne: 10,
        sw: 0,
        se: 0,
    };
    p.add(egui::epaint::RectShape::filled(rect, corners, C::WHITE).with_texture(tex.id(), uv));
    let mut mesh = egui::Mesh::default();
    for (i, (fraction, alpha)) in [
        (0.0, 0.0),
        (0.29, 0.0),
        (0.58, 0.81),
        (0.85, 0.96),
        (1., 1.),
    ]
    .into_iter()
    .enumerate()
    {
        for x in [rect.left(), rect.right()] {
            mesh.colored_vertex(
                pos2(x, rect.top() + fraction * rect.height()),
                base.gamma_multiply(alpha),
            );
        }
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(mesh);
}
