use crate::classifier::SafetyTag;
use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_selected: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub system: Color32,
    pub muted_tag: Color32,
}

impl Palette {
    /// Clean, restrained, formal enterprise palette for Light and Dark modes.
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg_canvas: Color32::from_rgb(18, 20, 26),
                bg_panel: Color32::from_rgb(24, 27, 34),
                bg_elevated: Color32::from_rgb(31, 35, 44),
                bg_hover: Color32::from_rgb(40, 46, 58),
                bg_selected: Color32::from_rgba_unmultiplied(59, 130, 246, 52),
                border: Color32::from_rgb(48, 54, 68),
                text_primary: Color32::from_rgb(235, 239, 246),
                text_secondary: Color32::from_rgb(182, 191, 206),
                text_muted: Color32::from_rgb(122, 133, 152),
                accent: Color32::from_rgb(77, 148, 245),
                accent_soft: Color32::from_rgba_unmultiplied(77, 148, 245, 36),
                warn: Color32::from_rgb(234, 179, 8),
                danger: Color32::from_rgb(239, 83, 80),
                ok: Color32::from_rgb(52, 199, 135),
                system: Color32::from_rgb(167, 139, 250),
                muted_tag: Color32::from_rgb(132, 142, 158),
            }
        } else {
            Self {
                dark: false,
                bg_canvas: Color32::from_rgb(246, 247, 249),
                bg_panel: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(241, 243, 246),
                bg_hover: Color32::from_rgb(229, 233, 239),
                bg_selected: Color32::from_rgba_unmultiplied(29, 78, 216, 28),
                border: Color32::from_rgb(212, 217, 226),
                text_primary: Color32::from_rgb(20, 25, 35),
                text_secondary: Color32::from_rgb(63, 72, 87),
                text_muted: Color32::from_rgb(108, 118, 134),
                accent: Color32::from_rgb(29, 78, 216),
                accent_soft: Color32::from_rgba_unmultiplied(29, 78, 216, 24),
                warn: Color32::from_rgb(180, 100, 0),
                danger: Color32::from_rgb(198, 40, 40),
                ok: Color32::from_rgb(15, 135, 86),
                system: Color32::from_rgb(109, 40, 217),
                muted_tag: Color32::from_rgb(100, 110, 125),
            }
        }
    }

    pub fn safety_color(&self, tag: SafetyTag) -> Color32 {
        match tag {
            SafetyTag::Risky => self.danger,
            SafetyTag::System => self.system,
            SafetyTag::Important => self.ok,
            SafetyTag::Standard => self.text_muted,
            SafetyTag::NonImportant => self.muted_tag,
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) -> Palette {
    let p = Palette::for_mode(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_canvas;
    visuals.window_fill = p.bg_panel;
    visuals.faint_bg_color = p.bg_elevated;
    visuals.extreme_bg_color = p.bg_elevated;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.bg_fill = p.bg_panel;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.bg_elevated;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.5);
    ctx.set_style(style);

    p
}
