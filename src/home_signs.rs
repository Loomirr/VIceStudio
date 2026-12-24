//! Small scalable title marks shared by the banner and its style swatches.
use super::*;

pub(super) fn studio_mark(ui: &egui::Ui, origin: Pos2, h: f32, area: Rect, style: Lettering) {
    let p = ui.painter_at(area);
    let at = |x: f32, y: f32| origin + vec2(x * h, y * h);
    let pen = |w: f32, c| Stroke::new((w * h).max(0.6), c);
    let poster = |t: f32| FontId::new(h * t, egui::FontFamily::Name("poster".into()));
    let ink = C::from_rgb(16, 14, 35);
    let warm = C::from_rgb(255, 234, 200);
    let ctr = at(0.50, 0.5);
    let left = egui::Align2::LEFT_CENTER;
    let mid = egui::Align2::CENTER_CENTER;
    match style {
        Lettering::DeepEnd => {
            let tile = Rect::from_min_max(at(0.015,0.035),at(0.97,0.97));
            p.rect_filled(tile, h*0.14, ICE);
            for x in [0.31,0.65] {
                let bend = (0..=16).map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 16. + 1.);
                    at(x-0.088 + a.cos()*0.088,0.25+a.sin()*0.098)
                }).chain([at(x,0.68)]).collect();
                p.add(egui::Shape::line(bend,pen(0.047,ink)));
            }
            for y in [0.335,0.485] {
                p.line_segment([at(0.31,y),at(0.65,y)],pen(0.042,ink));
            }
            for y in [0.66,0.805] {
                let wave = (0..=40).map(|i| {
                    let t=i as f32/40.;
                    at(0.095+0.80*t, y+(std::f32::consts::TAU*2.*t).sin()*0.042)
                }).collect();
                p.add(egui::Shape::line(wave,pen(0.051,ink)));
            }
            let a=p.text(at(1.12,0.435),left,"VIce",poster(0.78),PINK);
            let b=p.text(a.right_center()+vec2(0.125*h,0.),left,"STUDIO",poster(0.78),WHITE);
            for i in 0..2 {
                let start = at(1.14,0.84+0.065*i as f32);
                p.line_segment([start,pos2(b.right()-i as f32*h*0.36,start.y)],pen(0.022,ICE));
            }
        }
        Lettering::LastLap => {
            p.circle_filled(ctr,0.485*h,ink);
            let point=|n:f32,r:f32| ctr+egui::Vec2::angled(2.38+n*0.39)*r*h;
            for i in 0..=12 {
                let c=if i>=9 { PINK } else { ICE };
                let r=if i%2==0 {0.30}else{0.36};
                p.line_segment([point(i as f32,r),point(i as f32,0.435)],pen(0.049,c));
            }
            p.line_segment([ctr,point(8.5,0.41)],pen(0.053,PINK));
            p.circle_filled(ctr,0.065*h,WHITE);
            p.text(at(0.5,0.779),mid,"VI",poster(0.241),WHITE);
            let a=p.text(at(1.1,0.46),left,"VICE",poster(0.81),WHITE);
            let b=p.text(a.right_center()+vec2(0.122*h,0.),left,"STUDIO",poster(0.81),ICE);
            let edge=at(1.12,0.865);
            p.line_segment([edge,pos2(b.right()-0.68*h,edge.y)],pen(0.045,PINK));
            for i in 0..5 {
                let end=pos2(b.right()-(i as f32*0.126+0.045)*h,edge.y);
                p.line_segment([end-vec2(0.02*h,-0.043*h),end+vec2(0.02*h,-0.043*h)],pen(0.068,PINK));
            }
        }
        Lettering::Flyover => {
            // Three folds remain distinct even at the small size in the style picker.
            let fold = |points: [(f32, f32); 3], color| {
                p.add(egui::Shape::convex_polygon(
                    points.map(|(x, y)| at(x, y)).to_vec(), color, Stroke::NONE,
                ));
            };
            fold([(0.02, 0.34), (1.08, 0.06), (0.39, 0.54)], ICE);
            fold([(0.42, 0.57), (1.08, 0.06), (0.43, 0.90)], C::from_rgb(166, 153, 242));
            fold([(0.48, 0.60), (1.12, 0.075), (0.89, 0.92)], PINK);
            fold([(0.43, 0.90), (0.48, 0.65), (0.60, 0.75)], ICE);
            for (x,y,length) in [(0.06,0.77,0.22),(0.21,0.88,0.12)] {
                p.line_segment([at(x,y),at(x+length,y-length*0.69)],pen(0.035,WHITE));
            }
            let a=p.text(at(1.27,0.47),left,"VI",poster(0.85),ICE);
            let b=p.text(a.right_center(),left,"ce",poster(0.85),PINK);
            p.text(b.right_center()+vec2(h*0.14,0.),left,"STUDIO",poster(0.85),WHITE);
        }
        Lettering::Rearview => {
            let mirror = [(0.12,0.19),(1.23,0.19),(1.30,0.25),(1.20,0.77),
                (1.13,0.83),(0.21,0.83),(0.14,0.77),(0.05,0.25)];
            let shape = |offset:f32, edge, fill| egui::Shape::convex_polygon(
                mirror.map(|(x,y)|at(x,y+offset)).to_vec(),fill,pen(0.044,edge));
            p.add(shape(0.055,PINK,ink));
            p.add(shape(0.,ICE,ink));
            p.circle_filled(at(0.815,0.494),0.206*h,PINK);
            for y in [0.463,0.51,0.56] {
                p.line_segment([at(0.58,y),at(1.03,y)],pen(0.017,ink));
            }
            for (x,y,w) in [(0.22,0.49,0.11),(0.35,0.38,0.075),(0.45,0.465,0.09),(0.56,0.535,0.07),(0.96,0.36,0.08),(1.06,0.44,0.09)] {
                p.rect_filled(Rect::from_min_max(at(x,y),at(x+w,0.61)),0.,ICE);
            }
            p.rect_filled(Rect::from_min_max(at(0.56,0.58),at(1.09,0.74)),0.,ink);
            p.line_segment([at(0.225,0.607),at(1.12,0.607)],pen(0.026,ICE));
            for (i,half) in [0.166,0.105,0.057].into_iter().enumerate(){
                let y=0.652+i as f32*0.053;
                p.line_segment([at(0.815-half,y),at(0.815+half,y)],pen(0.023,PINK));
            }
            let a=p.text(at(1.43,0.48),left,"VI",poster(0.84),ICE);
            let b=p.text(a.right_center(),left,"ce",poster(0.84),PINK);
            p.text(b.right_center()+vec2(h*0.15,0.),left,"STUDIO",poster(0.84),WHITE);
        }
        Lettering::SideB => {
            p.circle(ctr, 0.455 * h, ink, pen(0.044, ICE));
            for r in [0.265, 0.33, 0.39] {
                p.circle_stroke(ctr, h * r, pen(0.012, C::from_rgb(71, 100, 136)));
            }
            for offset in [0.5, 0.5 + std::f32::consts::PI] {
                for r in [0.292, 0.359, 0.40] {
                    let arc = (0..=12)
                        .map(|i| ctr + egui::Vec2::angled(offset + i as f32 * 0.048) * (h * r))
                        .collect();
                    p.add(egui::Shape::line(arc, pen(0.019, ICE)));
                }
            }
            p.circle_filled(ctr, h * 0.225, PINK);
            p.text(ctr - vec2(0., h * 0.014), mid, "VI", poster(0.33), ink);
            let arm = vec![at(0.933, 0.126), at(0.933, 0.501), at(0.77, 0.725)];
            p.add(egui::Shape::line(arm.clone(), pen(0.094, ink)));
            p.add(egui::Shape::line(arm, pen(0.046, WHITE)));
            p.circle_filled(at(0.933, 0.126), 0.064 * h, WHITE);
            p.line_segment([at(0.815, 0.664), at(0.738, 0.771)], pen(0.087, PINK));
            let a = p.text(at(1.165, 0.47), left, "VICE", poster(0.86), ICE);
            p.text(
                a.right_center() + vec2(h * 0.117, 0.),
                left,
                "STUDIO",
                poster(0.86),
                PINK,
            );
        }
        Lettering::TakeSix => {
            let frame = Rect::from_min_max(at(0.016, 0.082), at(1.052, 0.918));
            p.rect_filled(frame, h * 0.085, ICE);
            p.rect_filled(
                Rect::from_min_max(at(0.075, 0.242), at(0.993, 0.758)),
                h * 0.04,
                ink,
            );
            for row in [0.16, 0.84] {
                for x in [0.19, 0.534, 0.878] {
                    p.rect_filled(
                        Rect::from_center_size(at(x, row), vec2(0.16, 0.064) * h),
                        h * 0.016,
                        ink,
                    );
                }
            }
            p.text(at(0.52, 0.479), mid, "VI", poster(0.555), PINK);
            let word = p.text(at(1.19, 0.47), left, "VICE STUDIO", poster(0.745), WHITE);
            let bar = Rect::from_min_max(at(1.19, 0.893), pos2(word.right(), at(0., 0.94).y));
            p.add(studio_ui::gradient_box(bar, 1.));
        }
        Lettering::Lucky => {
            let rot = egui::emath::Rot2::from_angle(-0.218);
            let xy = |x, y| ctr + rot * vec2(x, y) * h;
            let face = |dx:f32, dy:f32, c| {
                let pts = [(-1.0_f32, -1.0_f32), (1., -1.), (1., 1.), (-1., 1.)]
                    .into_iter()
                    .map(|(x, y)| xy(x * 0.37 + dx, y * 0.37 + dy))
                    .collect();
                p.add(egui::Shape::convex_polygon(pts, c, pen(0.063, c)));
            };
            face(0.042, 0.056, ICE);
            face(0., 0., PINK);
            for x in [-0.193, 0.193] {
                for y in [-0.226, 0., 0.226] {
                    p.circle_filled(xy(x, y), 0.077 * h, ink);
                }
            }
            for (offset, c) in [(0.038, PINK), (0., warm)] {
                p.text(
                    at(1.145 + offset, 0.45 + offset),
                    left,
                    "VICE STUDIO",
                    poster(0.811),
                    c,
                );
            }
        }
        _ => unreachable!(),
    }
}

pub(super) fn paint(ui: &egui::Ui, origin: Pos2, h: f32, area: Rect, sunset: bool) {
    let p = ui.painter_at(area);
    let at = |x: f32, y: f32| origin + vec2(x * h, y * h);
    let poster = |size| FontId::new(size, egui::FontFamily::Name("poster".into()));
    let stroke = |width: f32, ink| Stroke::new((width * h).max(0.65), ink);
    if sunset {
        // A slanted VI cut through the horizon. Leave clear gaps between the reflections.
        let sun = at(0.49, 0.50);
        let radius = 0.48 * h;
        let mut disc = egui::Mesh::default();
        for (start, end, lines) in [
            (-1., 0.12, 24),
            (0.19, 0.37, 4),
            (0.45, 0.60, 3),
            (0.69, 0.80, 4),
            (0.89, 0.975, 4),
        ] {
            for i in 0..=lines {
                let y: f32 = start + (end - start) * i as f32 / lines as f32;
                let half = (1. - y * y).max(0.).sqrt();
                let ink = if y < 0. {
                    egui::Color32::from_rgb(255, (150. - y * 86.) as u8, (197. + y * 58.) as u8)
                } else {
                    egui::Color32::from_rgb(
                        (255. - y * 102.) as u8,
                        (150. + y * 71.) as u8,
                        (197. + y * 58.) as u8,
                    )
                };
                let k = disc.vertices.len() as u32;
                for x in [-half, half] {
                    disc.colored_vertex(sun + vec2(x, y) * radius, ink);
                }
                if i > 0 {
                    disc.add_triangle(k - 2, k - 1, k);
                    disc.add_triangle(k - 1, k, k + 1);
                }
            }
        }
        p.add(disc);
        for pts in [
            [(0.19, 0.26), (0.32, 0.26), (0.403, 0.743), (0.29, 0.743)],
            [(0.558, 0.26), (0.70, 0.26), (0.403, 0.743), (0.29, 0.743)],
            [(0.736, 0.26), (0.85, 0.26), (0.717, 0.743), (0.603, 0.743)],
        ] {
            p.add(egui::Shape::convex_polygon(
                pts.map(|(x, y)| at(x, y)).to_vec(),
                BG,
                Stroke::NONE,
            ));
        }
        studio_ui::home_wordmark(ui, at(1.06, 0.045), "VIce Studio", 0.768 * h);
    } else {
        // A stepped hotel facade, from the perspective of the street corner.
        let warm = C::from_rgb(255, 242, 211);
        for (i, (x, y)) in [(0.03, 0.49), (0.16, 0.315), (0.29, 0.14)]
            .into_iter()
            .enumerate()
        {
            let right = 0.97 - x;
            let lift = 0.11 - i as f32 * 0.023;
            p.add(egui::Shape::line(
                vec![
                    at(x, 0.88),
                    at(x, y),
                    at(0.50, y - lift),
                    at(right, y),
                    at(right, 0.88),
                ],
                stroke(0.042, ICE),
            ));
        }
        for i in 0..5 {
            let y = 0.26 + i as f32 * 0.118;
            p.line_segment([at(0.42, y), at(0.55, y)], stroke(0.046, warm));
        }
        for (i, w) in [(0., 0.9), (1., 0.6)] {
            p.line_segment(
                [
                    at(0.49 - w / 2., 0.84 + 0.09 * i),
                    at(0.49 + w / 2., 0.84 + 0.09 * i),
                ],
                stroke(0.043, PINK),
            );
        }
        let label = p.text(
            at(1.14, 0.46),
            egui::Align2::LEFT_CENTER,
            "VICE STUDIO",
            poster(h * 0.795),
            warm,
        );
        let end = (1.14 + label.width() / h).min(4.93);
        for (y, ink) in [(0.854, ICE), (0.929, PINK)] {
            p.line_segment([at(1.14, y), at(end, y)], stroke(0.029, ink));
        }
        let c = at(0.865, 0.19);
        for (x, y) in [(0.108, 0.), (0., 0.145)] {
            let d = vec2(x, y) * h;
            let wing = d.rot90() * 0.14;
            p.add(egui::Shape::convex_polygon(
                vec![c - d, c + wing, c + d, c - wing],
                warm,
                Stroke::NONE,
            ));
        }
    }
}
