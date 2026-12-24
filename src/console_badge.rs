//! Positive evidence only. Keep the platform tied to an actual in-game result.
//! File checks, compatibility guesses and third-party reports have no checkmark.
use super::{C, ICE, Sense, Stroke, StrokeKind, egui, pos2, vec2};

#[derive(Clone, Copy)]
pub(crate) enum Console {
    PlayStation,
    // Reserved for the first confirmed Xbox result.
    #[allow(dead_code)]
    Xbox,
}

impl Console {
    fn style(self) -> (&'static str, &'static str, C, C) {
        match self {
            Self::PlayStation => ("PS", "PS5", ICE, C::from_rgb(27, 52, 83)),
            Self::Xbox => (
                "Xbox",
                "Xbox",
                C::from_rgb(161, 242, 183),
                C::from_rgb(23, 61, 45),
            ),
        }
    }

    /// Small tick for the corner of a tile.
    pub(crate) fn tick(self, p: &egui::Painter, center: egui::Pos2) {
        let (_, _, ink, bg) = self.style();
        p.circle(center, 7.5, bg, Stroke::new(1., ink.gamma_multiply(0.6)));
        let line = Stroke::new(1.6, ink);
        let corner = center + vec2(-0.8, 2.6);
        p.line_segment([center - vec2(3.4, 0.), corner], line);
        p.line_segment([corner, center + vec2(3.4, -2.6)], line);
    }

    pub(crate) fn confirmed(self, ui: &mut egui::Ui, detail: &str) {
        let (mark, platform, ink, bg) = self.style();
        let name = format!("{platform} · Confirmed in game\n{detail}");
        let text =
            ui.painter()
                .layout_no_wrap(mark.to_owned(), egui::FontId::proportional(12.), ink);
        let (rect, response) =
            ui.allocate_exact_size(vec2(text.size().x + 29., 20.), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &name));
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            p.rect(
                rect,
                6,
                bg,
                Stroke::new(1., ink.gamma_multiply(0.4)),
                StrokeKind::Inside,
            );
            p.galley(
                pos2(rect.left() + 7., rect.center().y - text.size().y / 2.),
                text,
                ink,
            );
            let center = rect.right_center() - vec2(11., 0.);
            let line = Stroke::new(1.8, ink);
            let corner = center + vec2(-1., 3.);
            p.line_segment([center - vec2(4., 0.), corner], line);
            p.line_segment([corner, center + vec2(4., -3.)], line);
        }
        response.on_hover_text(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmation_badges_are_compact_and_platform_specific() {
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let start = ui.cursor().min.x;
                    Console::PlayStation.confirmed(ui, "Practice");
                    Console::Xbox.confirmed(ui, "Practice");
                    assert!(ui.cursor().min.x - start < 132.);
                });
            });
        });
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["PS", "Xbox"]);
    }
}
