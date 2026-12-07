//! The visual system of the application: colours (dark and light), the spacing scale, the bundled typeface and the
//! text sizes. Everything that draws takes its colours from [`Palette`] and its distances from [`spacing`], so the
//! look is defined in this one place.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use eframe::epaint::text::VariationCoords;

/// The spacing scale (logical points). Use these instead of ad hoc numbers.
pub mod spacing {
    pub const TINY: f32 = 4.0;
    pub const SMALL: f32 = 8.0;
    pub const MEDIUM: f32 = 12.0;
    pub const LARGE: f32 = 16.0;
    pub const HUGE: f32 = 24.0;
    pub const GIANT: f32 = 32.0;
}

/// Corner radius of cards and panels.
pub const CARD_RADIUS: u8 = 14;
/// Corner radius of buttons, chips and inputs.
pub const CONTROL_RADIUS: u8 = 9;
/// Width of the outline around the control that has the keyboard focus.
pub const FOCUS_RING_WIDTH: f32 = 2.0;

/// Inter (SIL Open Font License, `assets/fonts/Inter-OFL.txt`), one variable file used at three weights.
const INTER_FONT: &[u8] = include_bytes!("../../assets/fonts/Inter-Variable.ttf");
const FAMILY_REGULAR: &str = "inter-regular";
const FAMILY_MEDIUM: &str = "inter-medium";
const FAMILY_SEMIBOLD: &str = "inter-semibold";
const FAMILY_SYSTEM_FALLBACK: &str = "system-fallback";
/// Fonts with Arabic letters, where common distributions install them; the first that exists is used.
const SYSTEM_FALLBACK_FONTS: [&str; 5] = [
    "/usr/share/fonts/noto/NotoSansArabic-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSansArabic-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// Behind everything.
    pub background: Color32,
    pub sidebar: Color32,
    /// Cards.
    pub surface: Color32,
    /// Inputs, inner wells, resting buttons.
    pub surface_raised: Color32,
    /// A control under the pointer.
    pub surface_hover: Color32,
    /// A control while it is pressed.
    pub surface_pressed: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    /// The single accent colour.
    pub accent: Color32,
    /// The accent as a quiet background tint.
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub shadow: Color32,
    /// The dimmed layer behind a modal window.
    pub backdrop: Color32,
}

impl Palette {
    pub const fn dark() -> Self {
        Self {
            dark: true,
            background: Color32::from_rgb(14, 16, 21),
            sidebar: Color32::from_rgb(18, 20, 27),
            surface: Color32::from_rgb(24, 27, 35),
            surface_raised: Color32::from_rgb(32, 36, 46),
            surface_hover: Color32::from_rgb(44, 49, 63),
            surface_pressed: Color32::from_rgb(54, 59, 96),
            border: Color32::from_rgb(40, 45, 57),
            text: Color32::from_rgb(234, 236, 242),
            text_muted: Color32::from_rgb(156, 164, 180),
            text_faint: Color32::from_rgb(104, 112, 128),
            accent: Color32::from_rgb(124, 131, 255),
            accent_soft: Color32::from_rgb(36, 39, 72),
            on_accent: Color32::from_rgb(255, 255, 255),
            success: Color32::from_rgb(74, 201, 141),
            warning: Color32::from_rgb(240, 180, 76),
            danger: Color32::from_rgb(240, 104, 104),
            shadow: Color32::from_black_alpha(90),
            backdrop: Color32::from_black_alpha(150),
        }
    }

    pub const fn light() -> Self {
        Self {
            dark: false,
            background: Color32::from_rgb(244, 245, 249),
            sidebar: Color32::from_rgb(252, 252, 254),
            surface: Color32::from_rgb(255, 255, 255),
            surface_raised: Color32::from_rgb(238, 240, 246),
            surface_hover: Color32::from_rgb(226, 229, 240),
            surface_pressed: Color32::from_rgb(208, 212, 246),
            border: Color32::from_rgb(224, 227, 235),
            text: Color32::from_rgb(26, 29, 38),
            text_muted: Color32::from_rgb(92, 100, 116),
            text_faint: Color32::from_rgb(140, 148, 162),
            accent: Color32::from_rgb(84, 92, 224),
            accent_soft: Color32::from_rgb(230, 232, 252),
            on_accent: Color32::from_rgb(255, 255, 255),
            success: Color32::from_rgb(28, 150, 96),
            warning: Color32::from_rgb(190, 126, 14),
            danger: Color32::from_rgb(208, 62, 62),
            shadow: Color32::from_black_alpha(26),
            backdrop: Color32::from_black_alpha(90),
        }
    }

    pub const fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    /// The palette matching the style `ui` is drawn with.
    pub fn of(ui: &egui::Ui) -> Self {
        Self::for_mode(ui.visuals().dark_mode)
    }

    /// `color` as a quiet background tint for badges.
    pub fn tint(&self, color: Color32) -> Color32 {
        let blend = |channel: u8, base: u8| ((u16::from(channel) * 22 + u16::from(base) * 78) / 100) as u8;
        Color32::from_rgb(blend(color.r(), self.surface.r()), blend(color.g(), self.surface.g()), blend(color.b(), self.surface.b()))
    }
}

/// Body text.
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Labels and buttons.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

/// Titles and numbers that should stand out.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

/// Text sizes of the hierarchy.
pub mod text_size {
    pub const PAGE_TITLE: f32 = 28.0;
    pub const SECTION_TITLE: f32 = 18.0;
    pub const BODY: f32 = 15.0;
    pub const SMALL: f32 = 13.0;
    pub const TINY: f32 = 11.5;
    pub const STAT: f32 = 30.0;
}

/// Registers the bundled typeface (once, at start).
pub fn install_fonts(ctx: &egui::Context) {
    let mut definitions = FontDefinitions::default();
    let fallbacks = definitions.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, weight) in [(FAMILY_REGULAR, 410.0), (FAMILY_MEDIUM, 520.0), (FAMILY_SEMIBOLD, 640.0)] {
        let mut data = FontData::from_static(INTER_FONT);
        data.tweak.coords = VariationCoords::new([(*b"wght", weight)]);
        definitions.font_data.insert(name.to_string(), Arc::new(data));
        let family = if name == FAMILY_REGULAR { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        let mut fonts = vec![name.to_string()];
        fonts.extend(fallbacks.iter().cloned());
        definitions.families.insert(family, fonts);
    }
    // Scripts the bundled fonts lack (Arabic names in the translations tab): a system font as the last fallback.
    if let Some(bytes) = SYSTEM_FALLBACK_FONTS.iter().find_map(|path| std::fs::read(path).ok()) {
        definitions.font_data.insert(FAMILY_SYSTEM_FALLBACK.to_string(), Arc::new(FontData::from_owned(bytes)));
        for fonts in definitions.families.values_mut() {
            fonts.push(FAMILY_SYSTEM_FALLBACK.to_string());
        }
    }
    ctx.set_fonts(definitions);
}

/// Applies the palette and the spacing scale to both egui themes and selects the wanted one.
pub fn apply(ctx: &egui::Context, dark: bool) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let palette = Palette::for_mode(theme == egui::Theme::Dark);
        let mut style = (*ctx.style_of(theme)).clone();
        style.text_styles = [
            (TextStyle::Heading, semibold(text_size::PAGE_TITLE)),
            (TextStyle::Body, regular(text_size::BODY)),
            (TextStyle::Button, medium(text_size::BODY)),
            (TextStyle::Small, regular(text_size::SMALL)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(spacing::SMALL, spacing::SMALL);
        style.spacing.button_padding = egui::vec2(14.0, 8.0);
        style.spacing.interact_size.y = 34.0;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.spacing.window_margin = egui::Margin::same(spacing::LARGE as i8);
        style.spacing.menu_margin = egui::Margin::same(spacing::SMALL as i8);

        let visuals = &mut style.visuals;
        visuals.dark_mode = palette.dark;
        visuals.panel_fill = palette.background;
        visuals.window_fill = palette.surface;
        visuals.window_stroke = Stroke::new(1.0, palette.border);
        visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
        visuals.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
        visuals.extreme_bg_color = palette.surface_raised;
        visuals.faint_bg_color = palette.surface_raised;
        visuals.code_bg_color = palette.surface_raised;
        visuals.hyperlink_color = palette.accent;
        visuals.warn_fg_color = palette.warning;
        visuals.error_fg_color = palette.danger;
        visuals.selection.bg_fill = palette.accent_soft;
        // egui draws the keyboard focus outline of its own widgets with this stroke.
        visuals.selection.stroke = Stroke::new(FOCUS_RING_WIDTH, palette.accent);
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        visuals.override_text_color = None;
        visuals.weak_text_color = Some(palette.text_muted);
        let control_radius = CornerRadius::same(CONTROL_RADIUS);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = palette.surface;
        widgets.noninteractive.weak_bg_fill = palette.surface;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
        widgets.noninteractive.corner_radius = control_radius;
        widgets.inactive.bg_fill = palette.surface_raised;
        widgets.inactive.weak_bg_fill = palette.surface_raised;
        widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
        widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
        widgets.inactive.corner_radius = control_radius;
        widgets.hovered.bg_fill = palette.surface_hover;
        widgets.hovered.weak_bg_fill = palette.surface_hover;
        widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
        widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
        widgets.hovered.corner_radius = control_radius;
        widgets.hovered.expansion = 0.0;
        widgets.active.bg_fill = palette.surface_pressed;
        widgets.active.weak_bg_fill = palette.surface_pressed;
        widgets.active.bg_stroke = Stroke::new(1.5, palette.accent);
        widgets.active.fg_stroke = Stroke::new(1.0, palette.text);
        widgets.active.corner_radius = control_radius;
        widgets.active.expansion = 0.0;
        widgets.open.bg_fill = palette.surface_raised;
        widgets.open.weak_bg_fill = palette.surface_raised;
        widgets.open.bg_stroke = Stroke::new(1.0, palette.accent);
        widgets.open.corner_radius = control_radius;
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_differ_and_tints_stay_close_to_the_surface() {
        let (dark, light) = (Palette::dark(), Palette::light());
        assert!(dark.dark && !light.dark);
        assert_ne!(dark.background, light.background);
        let tint = dark.tint(dark.danger);
        assert!(tint.r() > dark.surface.r() && tint.r() < dark.danger.r());
    }

    #[test]
    fn the_bundled_font_is_a_truetype_file() {
        assert_eq!(&INTER_FONT[..4], [0, 1, 0, 0]);
    }
}
