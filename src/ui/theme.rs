//! Paleta de color y estilo visual de Discarium (modo claro y modo oscuro).

use eframe::egui::{self, Color32, Context, CornerRadius, FontId, Stroke, TextStyle, Visuals};

/// Colores de la interfaz para un modo concreto.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub card: Color32,
    pub card_stroke: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub err: Color32,
    pub err_soft: Color32,
    pub input_bg: Color32,
    pub chip_bg: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Palette {
            dark: false,
            bg: Color32::from_rgb(0xF2, 0xF5, 0xFA),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card_stroke: Color32::from_rgb(0xDF, 0xE6, 0xF0),
            text: Color32::from_rgb(0x14, 0x1E, 0x2E),
            text_weak: Color32::from_rgb(0x5D, 0x6B, 0x7F),
            accent: Color32::from_rgb(0x25, 0x63, 0xEB),
            accent_soft: Color32::from_rgb(0xE3, 0xEC, 0xFD),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            ok: Color32::from_rgb(0x14, 0x7D, 0x4F),
            ok_soft: Color32::from_rgb(0xDD, 0xF5, 0xE9),
            warn: Color32::from_rgb(0x9A, 0x5B, 0x00),
            warn_soft: Color32::from_rgb(0xFD, 0xF0, 0xD5),
            err: Color32::from_rgb(0xB3, 0x2D, 0x2D),
            err_soft: Color32::from_rgb(0xFB, 0xE1, 0xE1),
            input_bg: Color32::from_rgb(0xF7, 0xF9, 0xFC),
            chip_bg: Color32::from_rgb(0xEC, 0xF1, 0xF8),
        }
    }

    pub fn dark() -> Self {
        Palette {
            dark: true,
            bg: Color32::from_rgb(0x0E, 0x13, 0x1A),
            card: Color32::from_rgb(0x17, 0x1E, 0x28),
            card_stroke: Color32::from_rgb(0x28, 0x34, 0x45),
            text: Color32::from_rgb(0xE8, 0xED, 0xF4),
            text_weak: Color32::from_rgb(0x96, 0xA5, 0xB8),
            accent: Color32::from_rgb(0x5B, 0x9D, 0xFF),
            accent_soft: Color32::from_rgb(0x1D, 0x2C, 0x46),
            on_accent: Color32::from_rgb(0x08, 0x12, 0x22),
            ok: Color32::from_rgb(0x4A, 0xDC, 0x9C),
            ok_soft: Color32::from_rgb(0x14, 0x33, 0x28),
            warn: Color32::from_rgb(0xF2, 0xBC, 0x5C),
            warn_soft: Color32::from_rgb(0x3A, 0x2D, 0x14),
            err: Color32::from_rgb(0xFF, 0x7B, 0x7B),
            err_soft: Color32::from_rgb(0x3B, 0x1C, 0x1E),
            input_bg: Color32::from_rgb(0x1C, 0x25, 0x31),
            chip_bg: Color32::from_rgb(0x22, 0x2D, 0x3B),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }
}

/// Aplica la paleta y la tipografía a un contexto egui.
pub fn apply(ctx: &Context, p: &Palette) {
    // Fuerza el modo claro u oscuro y aplica la misma paleta a ambos temas,
    // para que los menús y ventanas emergentes (diálogos, combos) coincidan.
    let theme = if p.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(if p.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0, p.card_stroke);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.extreme_bg_color = p.input_bg;
    visuals.faint_bg_color = if p.dark {
        Color32::from_rgb(0x1A, 0x22, 0x2F)
    } else {
        Color32::from_rgb(0xEE, 0xF3, 0xF9)
    };
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.30);
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.card_stroke);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.inactive.bg_fill = p.input_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.card_stroke);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.hovered.bg_fill = p.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    ctx.set_visuals_of(theme, visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.interact_size.y = 34.0;
        style.spacing.scroll.bar_width = 10.0;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.5));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(24.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.0));
    });
}
