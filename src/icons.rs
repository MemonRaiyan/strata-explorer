use crate::file_types::FileCategory;
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

/// Crisp, distinct accent colors for every file category across Dark and Light themes.
pub fn category_color(cat: FileCategory, dark: bool) -> Color32 {
    if dark {
        match cat {
            FileCategory::Folder => Color32::from_rgb(245, 190, 65),
            FileCategory::Image => Color32::from_rgb(56, 189, 248),      // sky cyan
            FileCategory::Video => Color32::from_rgb(192, 132, 252),     // violet
            FileCategory::Audio => Color32::from_rgb(244, 114, 182),     // rose pink
            FileCategory::Pdf => Color32::from_rgb(248, 113, 113),       // vivid red
            FileCategory::Document => Color32::from_rgb(96, 165, 250),   // royal blue
            FileCategory::Spreadsheet => Color32::from_rgb(52, 211, 153),// emerald
            FileCategory::Presentation => Color32::from_rgb(251, 146, 60),// orange
            FileCategory::Ebook => Color32::from_rgb(250, 204, 21),      // amber
            FileCategory::Archive => Color32::from_rgb(217, 165, 92),    // kraft tan
            FileCategory::DiskImage => Color32::from_rgb(148, 163, 184), // slate
            FileCategory::Code => Color32::from_rgb(45, 212, 191),       // teal
            FileCategory::DataConfig => Color32::from_rgb(129, 140, 248),// indigo
            FileCategory::Program => Color32::from_rgb(163, 230, 53),    // lime
            FileCategory::Font => Color32::from_rgb(232, 121, 249),      // fuchsia
            FileCategory::Model3dCad => Color32::from_rgb(251, 113, 133),// coral
            FileCategory::SystemTemp => Color32::from_rgb(156, 163, 175),// muted gray
            FileCategory::Other => Color32::from_rgb(113, 113, 122),     // neutral zinc
        }
    } else {
        match cat {
            FileCategory::Folder => Color32::from_rgb(202, 138, 4),
            FileCategory::Image => Color32::from_rgb(2, 132, 199),
            FileCategory::Video => Color32::from_rgb(126, 34, 206),
            FileCategory::Audio => Color32::from_rgb(219, 39, 119),
            FileCategory::Pdf => Color32::from_rgb(220, 38, 38),
            FileCategory::Document => Color32::from_rgb(37, 99, 235),
            FileCategory::Spreadsheet => Color32::from_rgb(5, 150, 105),
            FileCategory::Presentation => Color32::from_rgb(234, 88, 12),
            FileCategory::Ebook => Color32::from_rgb(180, 120, 8),
            FileCategory::Archive => Color32::from_rgb(146, 102, 42),
            FileCategory::DiskImage => Color32::from_rgb(71, 85, 105),
            FileCategory::Code => Color32::from_rgb(13, 148, 136),
            FileCategory::DataConfig => Color32::from_rgb(79, 70, 229),
            FileCategory::Program => Color32::from_rgb(101, 163, 13),
            FileCategory::Font => Color32::from_rgb(162, 28, 175),
            FileCategory::Model3dCad => Color32::from_rgb(225, 29, 72),
            FileCategory::SystemTemp => Color32::from_rgb(100, 116, 139),
            FileCategory::Other => Color32::from_rgb(82, 82, 91),
        }
    }
}

/// Draw a crisp vector category icon inside `rect` — zero font/emoji fallback issues on Windows!
pub fn paint_category_icon(painter: &Painter, rect: Rect, cat: FileCategory, dark: bool) {
    let color = category_color(cat, dark);
    let r = rect.shrink(1.0);
    let c = r.center();
    let w = r.width();
    let h = r.height();

    if cat == FileCategory::Folder {
        let tab = Rect::from_min_size(
            Pos2::new(r.left(), r.top() + h * 0.14),
            Vec2::new(w * 0.44, h * 0.22),
        );
        let body = Rect::from_min_max(
            Pos2::new(r.left(), r.top() + h * 0.26),
            Pos2::new(r.right(), r.bottom() - h * 0.10),
        );
        let dark_gold = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 205);
        painter.rect_filled(tab, 2.0, dark_gold);
        painter.rect_filled(body, 2.5, color);
        let highlight = Rect::from_min_size(
            Pos2::new(body.left() + 1.0, body.top() + 1.0),
            Vec2::new(body.width() - 2.0, (body.height() * 0.24).max(2.0)),
        );
        painter.rect_filled(highlight, 1.5, Color32::from_white_alpha(45));
        return;
    }

    // Crisp rounded badge container for file icons
    let bg_alpha = if dark { 42 } else { 30 };
    let border_alpha = if dark { 140 } else { 150 };
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), bg_alpha);
    let border = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), border_alpha);
    let stroke = Stroke::new((w * 0.08).clamp(1.0, 2.0), color);

    let rounding = (w * 0.22).clamp(2.5, 6.0);
    painter.rect_filled(r, rounding, bg);
    painter.rect_stroke(r, rounding, Stroke::new(1.0_f32, border), eframe::egui::StrokeKind::Inside);

    match cat {
        FileCategory::Image => {
            // Mountain + sun
            let sun = Pos2::new(c.x - w * 0.17, c.y - h * 0.17);
            painter.circle_filled(sun, w * 0.10, color);
            let p1 = Pos2::new(r.left() + w * 0.18, r.bottom() - h * 0.22);
            let p2 = Pos2::new(c.x + w * 0.04, c.y - h * 0.05);
            let p3 = Pos2::new(r.right() - w * 0.16, r.bottom() - h * 0.22);
            painter.add(eframe::egui::Shape::convex_polygon(vec![p1, p2, p3], color, Stroke::NONE));
        }
        FileCategory::Video => {
            // Play triangle
            let p1 = Pos2::new(c.x - w * 0.14, c.y - h * 0.22);
            let p2 = Pos2::new(c.x + w * 0.22, c.y);
            let p3 = Pos2::new(c.x - w * 0.14, c.y + h * 0.22);
            painter.add(eframe::egui::Shape::convex_polygon(vec![p1, p2, p3], color, Stroke::NONE));
        }
        FileCategory::Audio => {
            // 3 equalizer bars
            for (dx, frac) in [(-0.20, 0.34), (0.0, 0.56), (0.20, 0.42)] {
                let bh = h * frac;
                let bx = c.x + w * dx;
                let bar = Rect::from_center_size(Pos2::new(bx, c.y), Vec2::new((w * 0.11).max(1.8), bh));
                painter.rect_filled(bar, 1.0, color);
            }
        }
        FileCategory::Pdf => {
            painter.text(
                c,
                eframe::egui::Align2::CENTER_CENTER,
                "P",
                FontId::proportional((h * 0.58).max(9.0)),
                color,
            );
        }
        FileCategory::Document => {
            for (dy, wf) in [(-0.18, 0.50), (0.0, 0.50), (0.18, 0.32)] {
                let y = c.y + h * dy;
                let x0 = r.left() + w * 0.24;
                painter.line_segment([Pos2::new(x0, y), Pos2::new(x0 + w * wf, y)], stroke);
            }
        }
        FileCategory::Spreadsheet => {
            let g = r.shrink2(Vec2::new(w * 0.22, h * 0.24));
            painter.rect_stroke(g, 1.0_f32, stroke, eframe::egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(g.left(), g.center().y), Pos2::new(g.right(), g.center().y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(g.center().x, g.top()), Pos2::new(g.center().x, g.bottom())],
                stroke,
            );
        }
        FileCategory::Presentation => {
            let screen = Rect::from_center_size(
                Pos2::new(c.x, c.y - h * 0.06),
                Vec2::new(w * 0.58, h * 0.38),
            );
            painter.rect_filled(screen, 1.0, color);
            painter.line_segment(
                [Pos2::new(c.x, screen.bottom()), Pos2::new(c.x, r.bottom() - h * 0.16)],
                stroke,
            );
        }
        FileCategory::Archive => {
            // Zipper line across box
            painter.line_segment(
                [Pos2::new(c.x, r.top() + h * 0.18), Pos2::new(c.x, r.bottom() - h * 0.18)],
                stroke,
            );
            for dy in [-0.20, 0.0, 0.20] {
                let tick = Rect::from_center_size(
                    Pos2::new(c.x, c.y + h * dy),
                    Vec2::new(w * 0.26, (h * 0.09).max(1.5)),
                );
                painter.rect_filled(tick, 0.5, color);
            }
        }
        FileCategory::DiskImage => {
            painter.circle_stroke(c, w * 0.27, stroke);
            painter.circle_filled(c, w * 0.09, color);
        }
        FileCategory::Code => {
            painter.text(
                c,
                eframe::egui::Align2::CENTER_CENTER,
                "<>",
                FontId::monospace((h * 0.44).max(7.5)),
                color,
            );
        }
        FileCategory::DataConfig => {
            painter.text(
                c,
                eframe::egui::Align2::CENTER_CENTER,
                "{}",
                FontId::monospace((h * 0.46).max(7.5)),
                color,
            );
        }
        FileCategory::Program => {
            // 2x2 app grid
            let sz = Vec2::new(w * 0.20, h * 0.20);
            for dx in [-0.14, 0.14] {
                for dy in [-0.14, 0.14] {
                    painter.rect_filled(
                        Rect::from_center_size(Pos2::new(c.x + w * dx, c.y + h * dy), sz),
                        1.0,
                        color,
                    );
                }
            }
        }
        FileCategory::Font => {
            painter.text(
                c,
                eframe::egui::Align2::CENTER_CENTER,
                "A",
                FontId::proportional((h * 0.56).max(9.0)),
                color,
            );
        }
        FileCategory::Ebook => {
            let book = Rect::from_center_size(c, Vec2::new(w * 0.48, h * 0.56));
            painter.rect_stroke(book, 1.0, stroke, eframe::egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(book.left() + book.width() * 0.28, book.top()), Pos2::new(book.left() + book.width() * 0.28, book.bottom())],
                stroke,
            );
        }
        FileCategory::Model3dCad => {
            let d = w * 0.26;
            let top = Pos2::new(c.x, c.y - d);
            let right = Pos2::new(c.x + d, c.y);
            let bottom = Pos2::new(c.x, c.y + d);
            let left = Pos2::new(c.x - d, c.y);
            painter.line_segment([top, right], stroke);
            painter.line_segment([right, bottom], stroke);
            painter.line_segment([bottom, left], stroke);
            painter.line_segment([left, top], stroke);
            painter.circle_filled(c, w * 0.06, color);
        }
        FileCategory::SystemTemp => {
            painter.circle_stroke(c, w * 0.20, Stroke::new((w * 0.10).clamp(1.2, 2.2), color));
            painter.circle_filled(c, w * 0.07, color);
        }
        FileCategory::Other | FileCategory::Folder => {
            painter.circle_filled(c, w * 0.14, color);
        }
    }
}
