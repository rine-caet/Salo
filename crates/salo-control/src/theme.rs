use eframe::egui::{self, Color32, Margin, Pos2, Rect, Rounding, Stroke, Vec2};
use qrcode::{EcLevel, QrCode};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Oasis Sandstone",
            Self::Dark => "Oasis Dusk",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_canvas: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_card_alt: Color32,
    pub bg_input: Color32,
    pub border_subtle: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub hover_bg: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub rose: Color32,
    pub purple: Color32,
    pub danger_fill: Color32,
    pub danger_border: Color32,
    pub toast_ok_fill: Color32,
    pub toast_err_fill: Color32,
    pub busy_fill: Color32,
}

pub const OASIS_SANDSTONE: Palette = Palette {
    is_dark: false,
    bg_canvas: Color32::from_rgb(232, 224, 216),     // #E8E0D8
    bg_sidebar: Color32::from_rgb(223, 214, 204),    // #DFD6CC
    bg_card: Color32::from_rgb(245, 241, 236),       // #F5F1EC
    bg_card_alt: Color32::from_rgb(229, 219, 208),   // #E5DBD0
    bg_input: Color32::from_rgb(239, 233, 226),      // #EFE9E2
    border_subtle: Color32::from_rgb(194, 182, 169), // #C2B6A9
    text_primary: Color32::from_rgb(47, 34, 28),     // #2F221C
    text_muted: Color32::from_rgb(107, 91, 81),      // #6B5B51
    accent: Color32::from_rgb(125, 43, 43),          // #7D2B2B
    accent_soft: Color32::from_rgb(235, 218, 212),
    hover_bg: Color32::from_rgb(218, 206, 194),
    green: Color32::from_rgb(48, 108, 76),           // #306C4C
    amber: Color32::from_rgb(171, 88, 7),            // #AB5807
    rose: Color32::from_rgb(179, 64, 64),            // #B34040
    purple: Color32::from_rgb(107, 76, 110),         // #6B4C6E
    danger_fill: Color32::from_rgb(245, 227, 224),
    danger_border: Color32::from_rgb(179, 64, 64),
    toast_ok_fill: Color32::from_rgb(226, 239, 231),
    toast_err_fill: Color32::from_rgb(245, 227, 224),
    busy_fill: Color32::from_rgb(239, 227, 218),
};

pub const OASIS_DUSK: Palette = Palette {
    is_dark: true,
    bg_canvas: Color32::from_rgb(28, 24, 22),        // #1C1816
    bg_sidebar: Color32::from_rgb(23, 19, 17),       // #171311
    bg_card: Color32::from_rgb(38, 32, 29),          // #26201D
    bg_card_alt: Color32::from_rgb(49, 41, 37),      // #312925
    bg_input: Color32::from_rgb(32, 27, 24),         // #201B18
    border_subtle: Color32::from_rgb(77, 66, 59),    // #4D423B
    text_primary: Color32::from_rgb(239, 231, 222),  // #EFE7DE
    text_muted: Color32::from_rgb(182, 166, 153),    // #B6A699
    accent: Color32::from_rgb(201, 101, 90),         // #C9655A
    accent_soft: Color32::from_rgb(58, 37, 34),
    hover_bg: Color32::from_rgb(64, 52, 46),
    green: Color32::from_rgb(91, 168, 130),          // #5BA882
    amber: Color32::from_rgb(223, 146, 69),          // #DF9245
    rose: Color32::from_rgb(224, 122, 114),          // #E07A72
    purple: Color32::from_rgb(184, 142, 184),        // #B88EB8
    danger_fill: Color32::from_rgb(56, 30, 28),
    danger_border: Color32::from_rgb(154, 65, 59),
    toast_ok_fill: Color32::from_rgb(29, 50, 40),
    toast_err_fill: Color32::from_rgb(58, 31, 30),
    busy_fill: Color32::from_rgb(46, 36, 30),
};

pub fn palette_for(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Light => OASIS_SANDSTONE,
        ThemeMode::Dark => OASIS_DUSK,
    }
}

fn theme_config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("salo-control").join("theme"))
}

pub fn load_saved_theme() -> ThemeMode {
    let Some(path) = theme_config_path() else {
        return ThemeMode::Light;
    };
    match fs::read_to_string(path).ok().as_deref().map(str::trim) {
        Some("dark") => ThemeMode::Dark,
        _ => ThemeMode::Light,
    }
}

pub fn save_theme(mode: ThemeMode) {
    let Some(path) = theme_config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let val = match mode {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    };
    let _ = fs::write(path, val);
}

pub fn apply_salo_theme(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_fill = p.bg_card;
    visuals.panel_fill = p.bg_canvas;
    visuals.faint_bg_color = p.bg_card_alt;
    visuals.extreme_bg_color = p.bg_input;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = p.bg_card_alt;
    visuals.widgets.inactive.weak_bg_fill = p.bg_card_alt;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = p.hover_bg;
    visuals.widgets.hovered.weak_bg_fill = p.hover_bg;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    ctx.set_style(style);
}

pub fn card_frame(p: &Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(16.0))
}

pub fn danger_card_frame(p: &Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.danger_fill)
        .stroke(Stroke::new(1.0_f32, p.danger_border))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(16.0))
}

pub fn status_pill(ui: &mut egui::Ui, text: &str, color: Color32, is_dark: bool) {
    let alpha = if is_dark { 36 } else { 26 };
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, color))
        .rounding(Rounding::same(255.0))
        .inner_margin(Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).strong().size(12.0));
        });
}

pub fn metric_bar(ui: &mut egui::Ui, fraction: f32, color: Color32, p: &Palette) {
    let frac = fraction.clamp(0.0, 1.0);
    let desired = Vec2::new(ui.available_width(), 8.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(4.0), p.bg_card_alt);
    if frac > 0.0 {
        let mut fill_rect = rect;
        fill_rect.set_width((rect.width() * frac).max(6.0));
        painter.rect_filled(fill_rect, Rounding::same(4.0), color);
    }
}

pub fn sparkline(ui: &mut egui::Ui, history: &VecDeque<f32>, color: Color32, p: &Palette) {
    let desired = Vec2::new(ui.available_width(), 38.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(6.0), p.bg_input);
    if history.len() < 2 {
        return;
    }

    let count = history.len();
    let pad = 4.0;
    let inner = rect.shrink(pad);
    let points: Vec<Pos2> = history
        .iter()
        .enumerate()
        .map(|(idx, &val)| {
            let x = inner.left() + (idx as f32 / (count - 1) as f32) * inner.width();
            let norm = (val / 100.0).clamp(0.0, 1.0);
            let y = inner.bottom() - norm * inner.height();
            Pos2::new(x, y)
        })
        .collect();

    for seg in points.windows(2) {
        painter.line_segment([seg[0], seg[1]], Stroke::new(2.0_f32, color));
    }
}

pub fn draw_qr_code(ui: &mut egui::Ui, text: &str, size_px: f32, p: &Palette) {
    let Ok(code) = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M) else {
        ui.label(egui::RichText::new("Could not encode QR URL").color(p.rose));
        return;
    };

    let width = code.width();
    let quiet = 2_usize;
    let total_modules = width + quiet * 2;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size_px), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        Rounding::same(8.0),
        OASIS_SANDSTONE.bg_card,
    );

    let cell = rect.width() / total_modules as f32;
    let colors = code.to_colors();
    let dark_ink = OASIS_SANDSTONE.text_primary;
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == qrcode::Color::Dark {
                let min = Pos2::new(
                    rect.left() + (x + quiet) as f32 * cell,
                    rect.top() + (y + quiet) as f32 * cell,
                );
                let max = Pos2::new(min.x + cell.ceil(), min.y + cell.ceil());
                painter.rect_filled(Rect::from_min_max(min, max), Rounding::ZERO, dark_ink);
            }
        }
    }
}

pub fn generate_window_icon() -> egui::IconData {
    let size = 32_u32;
    let mut rgba = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let border = x < 2 || y < 2 || x >= size - 2 || y >= size - 2;
            let bar1 = (8..=13).contains(&y) && (7..=24).contains(&x);
            let bar2 = (18..=23).contains(&y) && (7..=24).contains(&x);
            let (r, g, b) = if border {
                (125, 43, 43) // #7D2B2B
            } else if bar1 {
                (48, 108, 76) // #306C4C
            } else if bar2 {
                (125, 43, 43) // #7D2B2B
            } else {
                (232, 224, 216) // #E8E0D8
            };
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}
