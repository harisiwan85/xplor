use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(r, g, b, a)
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub chrome: Color32,
    pub chrome_top: Color32,
    pub sidebar: Color32,
    pub content: Color32,
    pub field: Color32,
    pub field_hover: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub separator: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_subtle: Color32,
    pub text_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub hover: Color32,
    pub hover_strong: Color32,
    pub selected: Color32,
    pub selected_inactive: Color32,
    pub selected_text: Color32,
    pub tab_active: Color32,
    pub tab_hover: Color32,
    pub menu_bg: Color32,
    pub menu_hover: Color32,
    pub menu_border: Color32,
    pub shadow: Color32,
    pub danger: Color32,
    pub danger_hover: Color32,
    pub danger_text: Color32,
    pub close_hover: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub card_border: Color32,
    pub overlay_dim: Color32,
    pub drive_bar_bg: Color32,
    pub drive_bar_fill: Color32,
    pub drive_bar_low: Color32,
    pub selection_border: Color32,
    pub scrollbar: Color32,
    pub scrollbar_hover: Color32,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            chrome: rgb(243, 243, 243),
            chrome_top: rgb(238, 243, 250),
            sidebar: rgb(247, 247, 247),
            content: rgb(255, 255, 255),
            field: rgb(255, 255, 255),
            field_hover: rgb(252, 252, 252),
            border: rgb(224, 224, 224),
            border_strong: rgb(200, 200, 200),
            separator: rgb(232, 232, 232),
            text: rgb(26, 26, 26),
            text_muted: rgb(92, 92, 92),
            text_subtle: rgb(128, 128, 128),
            text_disabled: rgb(170, 170, 170),
            accent: rgb(0, 103, 192),
            accent_hover: rgb(0, 90, 158),
            accent_soft: rgb(229, 243, 255),
            accent_text: rgb(255, 255, 255),
            hover: rgb(234, 234, 234),
            hover_strong: rgb(222, 222, 222),
            selected: rgb(229, 243, 255),
            selected_inactive: rgb(236, 236, 236),
            selected_text: rgb(20, 20, 20),
            tab_active: rgb(255, 255, 255),
            tab_hover: rgb(233, 233, 233),
            menu_bg: rgb(252, 252, 252),
            menu_hover: rgb(240, 240, 240),
            menu_border: rgb(218, 218, 218),
            shadow: rgba(0, 0, 0, 46),
            danger: rgb(196, 43, 28),
            danger_hover: rgb(170, 30, 18),
            danger_text: rgb(255, 255, 255),
            close_hover: rgb(196, 43, 28),
            card: rgb(255, 255, 255),
            card_hover: rgb(249, 249, 249),
            card_border: rgb(229, 229, 229),
            overlay_dim: rgba(0, 0, 0, 90),
            drive_bar_bg: rgb(225, 225, 225),
            drive_bar_fill: rgb(38, 160, 218),
            drive_bar_low: rgb(196, 43, 28),
            selection_border: rgb(160, 205, 240),
            scrollbar: rgb(190, 190, 190),
            scrollbar_hover: rgb(130, 130, 130),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            chrome: rgb(32, 32, 32),
            chrome_top: rgb(28, 32, 40),
            sidebar: rgb(32, 32, 32),
            content: rgb(32, 32, 32),
            field: rgb(45, 45, 45),
            field_hover: rgb(50, 50, 50),
            border: rgb(58, 58, 58),
            border_strong: rgb(80, 80, 80),
            separator: rgb(48, 48, 48),
            text: rgb(255, 255, 255),
            text_muted: rgb(198, 198, 198),
            text_subtle: rgb(154, 154, 154),
            text_disabled: rgb(105, 105, 105),
            accent: rgb(96, 205, 255),
            accent_hover: rgb(76, 194, 255),
            accent_soft: rgb(31, 52, 68),
            accent_text: rgb(0, 0, 0),
            hover: rgb(45, 45, 45),
            hover_strong: rgb(58, 58, 58),
            selected: rgb(45, 61, 78),
            selected_inactive: rgb(45, 45, 45),
            selected_text: rgb(255, 255, 255),
            tab_active: rgb(43, 43, 43),
            tab_hover: rgb(40, 40, 40),
            menu_bg: rgb(44, 44, 44),
            menu_hover: rgb(62, 62, 62),
            menu_border: rgb(70, 70, 70),
            shadow: rgba(0, 0, 0, 110),
            danger: rgb(255, 107, 107),
            danger_hover: rgb(255, 130, 130),
            danger_text: rgb(20, 20, 20),
            close_hover: rgb(196, 43, 28),
            card: rgb(41, 41, 41),
            card_hover: rgb(48, 48, 48),
            card_border: rgb(58, 58, 58),
            overlay_dim: rgba(0, 0, 0, 130),
            drive_bar_bg: rgb(64, 64, 64),
            drive_bar_fill: rgb(76, 194, 255),
            drive_bar_low: rgb(255, 107, 107),
            selection_border: rgb(58, 98, 128),
            scrollbar: rgb(95, 95, 95),
            scrollbar_hover: rgb(140, 140, 140),
        }
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        Self::for_mode_custom(mode, None, None)
    }

    pub fn for_mode_custom(mode: ThemeMode, accent: Option<[u8; 3]>, tint: Option<[u8; 3]>) -> Self {
        let mut t = match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        };
        if let Some(c) = tint {
            let tint_c = rgb(c[0], c[1], c[2]);
            let f = if t.dark { 0.10 } else { 0.07 };
            t.chrome = mix(t.chrome, tint_c, f);
            t.chrome_top = mix(t.chrome_top, tint_c, f);
            t.sidebar = mix(t.sidebar, tint_c, f);
            t.content = mix(t.content, tint_c, f);
            t.field = mix(t.field, tint_c, f * 0.7);
            t.field_hover = mix(t.field_hover, tint_c, f * 0.7);
            t.card = mix(t.card, tint_c, f);
            t.card_hover = mix(t.card_hover, tint_c, f);
            t.menu_bg = mix(t.menu_bg, tint_c, f);
            t.tab_active = mix(t.tab_active, tint_c, f);
            t.tab_hover = mix(t.tab_hover, tint_c, f);
            t.border = mix(t.border, tint_c, f * 0.5);
            t.separator = mix(t.separator, tint_c, f * 0.5);
        }
        if let Some(c) = accent {
            let a = rgb(c[0], c[1], c[2]);
            let lum = (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0;
            t.accent = a;
            t.accent_text = if lum > 0.62 { rgb(0, 0, 0) } else { rgb(255, 255, 255) };
            t.accent_hover = if t.dark { mix(a, rgb(255, 255, 255), 0.14) } else { mix(a, rgb(0, 0, 0), 0.14) };
            t.accent_soft = if t.dark { mix(a, t.content, 0.78) } else { mix(a, t.content, 0.86) };
            t.selected = t.accent_soft;
            t.selection_border = mix(a, t.content, 0.45);
            t.drive_bar_fill = a;
        }
        t
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.options_mut(|o| {
            o.line_scroll_speed = 100.0;
        });
        let mut visuals = if self.dark { Visuals::dark() } else { Visuals::light() };
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.chrome;
        visuals.window_fill = self.menu_bg;
        visuals.extreme_bg_color = self.field;
        visuals.faint_bg_color = self.hover;
        visuals.code_bg_color = self.field;
        visuals.window_stroke = Stroke::new(1.0, self.menu_border);
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.hyperlink_color = self.accent;
        visuals.widgets.noninteractive.bg_fill = self.chrome;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.separator);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.inactive.bg_fill = self.field;
        visuals.widgets.inactive.weak_bg_fill = self.field;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.hovered.bg_fill = self.hover;
        visuals.widgets.hovered.weak_bg_fill = self.hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.border_strong);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.active.bg_fill = self.hover_strong;
        visuals.widgets.active.weak_bg_fill = self.hover_strong;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text);
        visuals.widgets.open.bg_fill = self.hover;
        visuals.widgets.open.weak_bg_fill = self.hover;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, self.border_strong);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0, self.text);
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.interact_size = egui::vec2(32.0, 28.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.handle_min_length = 28.0;
        style.spacing.scroll.floating_allocated_width = 2.0;
        style.visuals.text_cursor.stroke = Stroke::new(1.5, self.accent);
        ctx.set_style(style);
    }
}
