//! Interpolação entre temas (cross-fade quando o tema do sistema muda).
use super::{BaseColors, Theme};
use crate::color::Color;

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

fn num(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl BaseColors {
    /// Cada cor-base misturada de `self` (t = 0) até `other` (t = 1).
    pub fn lerp(&self, other: &BaseColors, t: f32) -> BaseColors {
        let t = t.clamp(0.0, 1.0);
        BaseColors {
            red: mix(self.red, other.red, t),
            red_light: mix(self.red_light, other.red_light, t),
            green: mix(self.green, other.green, t),
            green_light: mix(self.green_light, other.green_light, t),
            blue: mix(self.blue, other.blue, t),
            blue_light: mix(self.blue_light, other.blue_light, t),
            yellow: mix(self.yellow, other.yellow, t),
            yellow_light: mix(self.yellow_light, other.yellow_light, t),
            magenta: mix(self.magenta, other.magenta, t),
            magenta_light: mix(self.magenta_light, other.magenta_light, t),
            cyan: mix(self.cyan, other.cyan, t),
            cyan_light: mix(self.cyan_light, other.cyan_light, t),
        }
    }
}

impl Theme {
    /// Tema intermediário: cada token de cor e os raios vão de `self` (t = 0) até `other`
    /// (t = 1), componente a componente em RGBA linear do token. `dark`, espaçamento e
    /// tipografia não interpolam: viram os de `other` a partir da metade (`t >= 0.5`).
    /// `t` fora de 0..=1 é limitado; `lerp(o, 1.0) == *o` e `lerp(o, 0.0) == *self`.
    pub fn lerp(&self, other: &Theme, t: f32) -> Theme {
        let t = t.clamp(0.0, 1.0);
        // Pontas exatas (o float de `a + (b - a) * 1` pode errar o último bit).
        if t <= 0.0 {
            return self.clone();
        }
        if t >= 1.0 {
            return other.clone();
        }
        let c = |a: Color, b: Color| mix(a, b, t);
        let late = t >= 0.5;
        Theme {
            dark: if late { other.dark } else { self.dark },
            background: c(self.background, other.background),
            foreground: c(self.foreground, other.foreground),
            card: c(self.card, other.card),
            card_foreground: c(self.card_foreground, other.card_foreground),
            popover: c(self.popover, other.popover),
            popover_foreground: c(self.popover_foreground, other.popover_foreground),
            primary: c(self.primary, other.primary),
            primary_foreground: c(self.primary_foreground, other.primary_foreground),
            secondary: c(self.secondary, other.secondary),
            secondary_foreground: c(self.secondary_foreground, other.secondary_foreground),
            muted: c(self.muted, other.muted),
            muted_foreground: c(self.muted_foreground, other.muted_foreground),
            accent: c(self.accent, other.accent),
            accent_foreground: c(self.accent_foreground, other.accent_foreground),
            destructive: c(self.destructive, other.destructive),
            destructive_foreground: c(self.destructive_foreground, other.destructive_foreground),
            border: c(self.border, other.border),
            input: c(self.input, other.input),
            ring: c(self.ring, other.ring),
            primary_hover: c(self.primary_hover, other.primary_hover),
            primary_active: c(self.primary_active, other.primary_active),
            group_box: c(self.group_box, other.group_box),
            list_hover: c(self.list_hover, other.list_hover),
            list_active: c(self.list_active, other.list_active),
            list_active_border: c(self.list_active_border, other.list_active_border),
            success: c(self.success, other.success),
            success_foreground: c(self.success_foreground, other.success_foreground),
            warning: c(self.warning, other.warning),
            warning_foreground: c(self.warning_foreground, other.warning_foreground),
            info: c(self.info, other.info),
            info_foreground: c(self.info_foreground, other.info_foreground),
            link: c(self.link, other.link),
            selection: c(self.selection, other.selection),
            overlay: c(self.overlay, other.overlay),
            sidebar: c(self.sidebar, other.sidebar),
            sidebar_foreground: c(self.sidebar_foreground, other.sidebar_foreground),
            sidebar_border: c(self.sidebar_border, other.sidebar_border),
            title_bar: c(self.title_bar, other.title_bar),
            title_bar_border: c(self.title_bar_border, other.title_bar_border),
            secondary_hover: c(self.secondary_hover, other.secondary_hover),
            sidebar_accent: c(self.sidebar_accent, other.sidebar_accent),
            sidebar_accent_foreground: c(self.sidebar_accent_foreground, other.sidebar_accent_foreground),
            skeleton: c(self.skeleton, other.skeleton),
            switch: c(self.switch, other.switch),
            scrollbar_thumb: c(self.scrollbar_thumb, other.scrollbar_thumb),
            base: self.base.lerp(&other.base, t),
            radius: num(self.radius, other.radius, t),
            radius_lg: num(self.radius_lg, other.radius_lg, t),
            spacing: if late { other.spacing } else { self.spacing },
            typography: if late { other.typography } else { self.typography },
        }
    }
}
