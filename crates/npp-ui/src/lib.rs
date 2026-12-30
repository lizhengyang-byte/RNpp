//! npp-ui — modern self-drawn UI foundation: design tokens, themes, metrics.
//!
//! Implements the approved GUI decision (#4, route B): Fluent 2 style design tokens for a
//! custom-drawn Win32-hosted UI. Rendering backend (Direct2D/DirectWrite/DirectComposition)
//! and the widget toolkit land in the Windows implementation phase; this crate owns the
//! single source of truth for tokens so every widget renders the same visual language.

/// 0xRRGGBBAA sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const fn rgb(hex: u32) -> Self {
        Color((hex << 8) | 0xFF)
    }

    pub const fn rgba(hex: u32, alpha: u8) -> Self {
        Color((hex << 8) | alpha as u32)
    }

    pub fn r(self) -> u8 {
        (self.0 >> 24) as u8
    }

    pub fn g(self) -> u8 {
        (self.0 >> 16) as u8
    }

    pub fn b(self) -> u8 {
        (self.0 >> 8) as u8
    }

    pub fn a(self) -> u8 {
        self.0 as u8
    }

    pub fn with_alpha(self, alpha: u8) -> Self {
        Color((self.0 & 0xFFFF_FF00) | alpha as u32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

impl ThemeMode {
    /// 跟随系统：Windows 11 `AppsUseLightTheme`（0=暗色）。
    pub fn resolve(self, system_prefers_dark: bool) -> ResolvedTheme {
        match self {
            ThemeMode::Light => ResolvedTheme::Light,
            ThemeMode::Dark => ResolvedTheme::Dark,
            ThemeMode::System => {
                if system_prefers_dark {
                    ResolvedTheme::Dark
                } else {
                    ResolvedTheme::Light
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window / Mica fallback background.
    pub background: Color,
    /// Card / panel surface.
    pub surface: Color,
    /// Elevated control (tab active, input).
    pub surface_elevated: Color,
    /// Subtle control fill.
    pub surface_subtle: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_disabled: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    /// Editor colors.
    pub editor_background: Color,
    pub editor_text: Color,
    pub editor_selection: Color,
    pub editor_line_highlight: Color,
    pub editor_gutter_text: Color,
    pub danger: Color,
    /// Mica/Acrylic backdrop tint.
    pub backdrop_tint: Color,
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        background: Color::rgba(0xF3F3F3, 0xD9), // Mica-like window base
        surface: Color::rgb(0xFBFBFB),
        surface_elevated: Color::rgb(0xFFFFFF),
        surface_subtle: Color::rgb(0xF0F0F0),
        border: Color::rgb(0xE5E5E5),
        border_strong: Color::rgb(0xCCCCCC),
        text_primary: Color::rgb(0x1A1A1A),
        text_secondary: Color::rgb(0x5D5D5D),
        text_disabled: Color::rgb(0x9E9E9E),
        accent: Color::rgb(0x005FB8),
        accent_hover: Color::rgb(0x1A6FC4),
        on_accent: Color::rgb(0xFFFFFF),
        editor_background: Color::rgb(0xFFFFFF),
        editor_text: Color::rgb(0x1E1E1E),
        editor_selection: Color::rgba(0x005FB8, 0x33),
        editor_line_highlight: Color::rgba(0x000000, 0x08),
        editor_gutter_text: Color::rgb(0x8A8A8A),
        danger: Color::rgb(0xC42B1C),
        backdrop_tint: Color::rgba(0xFFFFFF, 0x80),
    };

    pub const DARK: Palette = Palette {
        background: Color::rgba(0x202020, 0xE6),
        surface: Color::rgb(0x272727),
        surface_elevated: Color::rgb(0x2E2E2E),
        surface_subtle: Color::rgb(0x1F1F1F),
        border: Color::rgb(0x3A3A3A),
        border_strong: Color::rgb(0x555555),
        text_primary: Color::rgb(0xF5F5F5),
        text_secondary: Color::rgb(0xB4B4B4),
        text_disabled: Color::rgb(0x7A7A7A),
        accent: Color::rgb(0x60CDFF),
        accent_hover: Color::rgb(0x7AD7FF),
        on_accent: Color::rgb(0x000000),
        editor_background: Color::rgb(0x1E1E1E),
        editor_text: Color::rgb(0xD4D4D4),
        editor_selection: Color::rgba(0x60CDFF, 0x40),
        editor_line_highlight: Color::rgba(0xFFFFFF, 0x0C),
        editor_gutter_text: Color::rgb(0x8C8C8C),
        danger: Color::rgb(0xFF6B63),
        backdrop_tint: Color::rgba(0x202020, 0xA0),
    };

    pub fn for_theme(t: ResolvedTheme) -> &'static Palette {
        match t {
            ResolvedTheme::Light => &Self::LIGHT,
            ResolvedTheme::Dark => &Self::DARK,
        }
    }
}

/// 4px spacing grid (Fluent 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spacing {
    pub xs: u16,
    pub sm: u16,
    pub md: u16,
    pub lg: u16,
    pub xl: u16,
    pub xxl: u16,
}

pub const SPACING: Spacing = Spacing {
    xs: 4,
    sm: 8,
    md: 12,
    lg: 16,
    xl: 20,
    xxl: 24,
};

/// Corner radii — modern rounded language (8px controls, 12px windows/cards).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Radii {
    pub control: u16,
    pub panel: u16,
    pub window: u16,
    pub pill: u16,
}

pub const RADII: Radii = Radii {
    control: 8,
    panel: 10,
    window: 12,
    pill: 999,
};

/// Typography — Segoe UI Variable family with size/line-height in px @100% DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextToken {
    pub family: &'static str,
    pub size: u16,
    pub line_height: u16,
    pub weight: u16,
}

pub const TEXT_CAPTION: TextToken = TextToken {
    family: "Segoe UI Variable Small",
    size: 12,
    line_height: 16,
    weight: 400,
};
pub const TEXT_BODY: TextToken = TextToken {
    family: "Segoe UI Variable Text",
    size: 14,
    line_height: 20,
    weight: 400,
};
pub const TEXT_BODY_STRONG: TextToken = TextToken {
    family: "Segoe UI Variable Text",
    size: 14,
    line_height: 20,
    weight: 600,
};
pub const TEXT_SUBTITLE: TextToken = TextToken {
    family: "Segoe UI Variable Display",
    size: 20,
    line_height: 26,
    weight: 600,
};
pub const TEXT_TITLE: TextToken = TextToken {
    family: "Segoe UI Variable Display",
    size: 28,
    line_height: 36,
    weight: 600,
};

/// Editor default font tokens (style configurator can override via stylers.xml).
pub const EDITOR_FONT: &str = "Cascadia Mono";
pub const EDITOR_FONT_FALLBACK: &str = "Consolas";
pub const EDITOR_FONT_SIZE: u16 = 11; // pt, matches Notepad++ default

/// Motion tokens — short, ease-out; UI honors "reduce motion".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Motion {
    pub fast_ms: u16,
    pub normal_ms: u16,
    pub slow_ms: u16,
    pub easing: &'static str,
}

pub const MOTION: Motion = Motion {
    fast_ms: 120,
    normal_ms: 200,
    slow_ms: 300,
    easing: "cubic-bezier(0.1, 0.9, 0.2, 1)",
};

/// Layout metrics at 100% DPI (multiply by scale factor for DPI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub titlebar_height: u16,
    pub tabbar_height: u16,
    pub tab_height: u16,
    pub tab_max_width: u16,
    pub toolbar_height: u16,
    pub statusbar_height: u16,
    pub menu_item_height: u16,
    pub button_height: u16,
    pub hit_target_min: u16,
}

pub const METRICS: Metrics = Metrics {
    titlebar_height: 40,
    tabbar_height: 36,
    tab_height: 30,
    tab_max_width: 200,
    toolbar_height: 36,
    statusbar_height: 26,
    menu_item_height: 32,
    button_height: 32,
    hit_target_min: 32,
};

/// 一个主题包：调色板 + 模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub mode: ResolvedTheme,
    pub palette: Palette,
    pub reduce_motion: bool,
}

impl Theme {
    pub fn new(mode: ResolvedTheme, reduce_motion: bool) -> Self {
        Self {
            mode,
            palette: *Palette::for_theme(mode),
            reduce_motion,
        }
    }

    pub fn resolved_from(
        preference: ThemeMode,
        system_prefers_dark: bool,
        reduce_motion: bool,
    ) -> Self {
        Self::new(preference.resolve(system_prefers_dark), reduce_motion)
    }

    /// 动效时长：用户开启“减少动效”时归零。
    pub fn motion_ms(&self, token: Motion) -> u16 {
        if self.reduce_motion {
            0
        } else {
            token.normal_ms
        }
    }

    /// DPI 缩放（96 = 100%）。
    pub fn scale(&self, px_100: u16, dpi: u32) -> u32 {
        ((px_100 as u32) * dpi + 48) / 96
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f64 {
        fn ch(v: u8) -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn theme_mode_resolution() {
        assert_eq!(ThemeMode::Light.resolve(true), ResolvedTheme::Light);
        assert_eq!(ThemeMode::Dark.resolve(false), ResolvedTheme::Dark);
        assert_eq!(ThemeMode::System.resolve(true), ResolvedTheme::Dark);
        assert_eq!(ThemeMode::System.resolve(false), ResolvedTheme::Light);
    }

    #[test]
    fn text_contrast_meets_wcag_aa() {
        for p in [&Palette::LIGHT, &Palette::DARK] {
            assert!(
                contrast(p.text_primary, p.surface) >= 7.0,
                "primary text AAA"
            );
            assert!(
                contrast(p.text_secondary, p.surface) >= 4.5,
                "secondary text AA"
            );
            assert!(
                contrast(p.editor_text, p.editor_background) >= 7.0,
                "editor AAA"
            );
            assert!(contrast(p.on_accent, p.accent) >= 3.0, "accent button text");
        }
    }

    #[test]
    fn alpha_and_channels() {
        let c = Color::rgba(0x112233, 0x80);
        assert_eq!((c.r(), c.g(), c.b(), c.a()), (0x11, 0x22, 0x33, 0x80));
        assert_eq!(c.with_alpha(0xFF), Color::rgb(0x112233));
    }

    #[test]
    fn dpi_scaling() {
        let t = Theme::new(ResolvedTheme::Light, false);
        assert_eq!(t.scale(40, 96), 40);
        assert_eq!(t.scale(40, 144), 60);
        assert_eq!(t.scale(40, 192), 80);
        assert_eq!(t.scale(13, 120), 16);
    }

    #[test]
    fn reduced_motion_disables_animation() {
        let normal = Theme::new(ResolvedTheme::Light, false);
        let reduced = Theme::new(ResolvedTheme::Light, true);
        assert_eq!(normal.motion_ms(MOTION), 200);
        assert_eq!(
            normal.motion_ms(Motion {
                fast_ms: 120,
                normal_ms: 120,
                slow_ms: 0,
                easing: ""
            }),
            120
        );
        assert_eq!(reduced.motion_ms(MOTION), 0);
    }

    #[test]
    fn tokens_are_sane() {
        assert_eq!(SPACING.md % 4, 0);
        assert!(RADII.control < RADII.window);
        assert!(METRICS.hit_target_min >= 32);
        assert_eq!(TEXT_TITLE.family, "Segoe UI Variable Display");
    }
}
