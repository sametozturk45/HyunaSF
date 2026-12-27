//! The visual system of the application: colours (dark and light), the spacing scale, the bundled typeface and the
//! text sizes. Everything that draws takes its colours from [`Palette`] and its distances from [`spacing`], so the
//! look is defined in this one place.
//!
//! The dark look is the game's modern theme (`src/client/app/themes/modern`): warm black stone, bone coloured text,
//! aged bronze lines, sharp corners. Its colours are read from that theme's own style file, so a change there reaches
//! the ToolKit with the next build. As in the game, red means "chosen", "main action" or "danger" and nothing else;
//! bronze is for ornament and for what is under the pointer. The light look is the same design on parchment.

use std::sync::{Arc, OnceLock};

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

/// The style file of the game's modern theme; the `$name: #rrggbb;` lines at its top are the palette.
const MODERN_STYLE: &str = include_str!("../../../../src/client/app/themes/modern/common.css");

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

/// A vertical colour run, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gradient {
    pub top: Color32,
    pub bottom: Color32,
}

impl Gradient {
    const fn new(top: Color32, bottom: Color32) -> Self {
        Self { top, bottom }
    }
}

/// The three looks of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonColors {
    pub rest: Gradient,
    pub hovered: Gradient,
    pub pressed: Gradient,
    pub border: Color32,
    pub border_hovered: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// Behind everything.
    pub background: Color32,
    /// Cards: the middle of [`Palette::stone`], for places that need one colour.
    pub surface: Color32,
    /// Cards, windows and the navigation bar.
    pub stone: Gradient,
    /// Sunken areas: behind icons, inputs, tracks.
    pub well: Color32,
    pub well_border: Color32,
    /// Resting quiet controls, badges.
    pub surface_raised: Color32,
    /// A control under the pointer.
    pub surface_hover: Color32,
    /// A control while it is pressed.
    pub surface_pressed: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_bright: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    /// Bronze: links, borders under the pointer, the keyboard focus.
    pub accent: Color32,
    /// The quieter bronze of ornaments.
    pub ornament: Color32,
    /// The background of the chosen one of several.
    pub selected: Color32,
    /// The mark of the chosen one: a tab's underline, a chosen card's border.
    pub ember: Color32,
    /// Ordinary buttons.
    pub chip: ButtonColors,
    /// The main action, and the chosen part of a control (check marks, segments, slider tracks).
    pub primary: ButtonColors,
    pub on_primary: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub shadow: Color32,
    /// The dimmed layer behind a modal window.
    pub backdrop: Color32,
}

/// `#rgb`-style colours of the style file: six or eight hexadecimal digits.
fn parse_color(text: &str) -> Option<Color32> {
    let digits = text.trim().strip_prefix('#')?;
    let channel = |position: usize| u8::from_str_radix(digits.get(position..position + 2)?, 16).ok();
    // The transparency of windows over the game world means nothing here.
    matches!(digits.len(), 6 | 8).then(|| Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?)))?
}

/// The colour `$name` of the modern theme. A name the theme no longer has shows as magenta; a test makes sure that every
/// used one is there.
fn modern_color(name: &str) -> Color32 {
    MODERN_STYLE.lines().find_map(|line| parse_color(line.strip_prefix('$')?.strip_prefix(name)?.strip_prefix(':')?.trim_end_matches(';'))).unwrap_or(Color32::from_rgb(255, 0, 255))
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// `.primary` of the modern theme's `common.css`.
const PRIMARY: ButtonColors = ButtonColors {
    rest: Gradient::new(rgb(0x86171a), rgb(0x4a0b0e)),
    hovered: Gradient::new(rgb(0xa82022), rgb(0x640f12)),
    pressed: Gradient::new(rgb(0x3c090b), rgb(0x6e1215)),
    border: rgb(0xb0493c),
    border_hovered: rgb(0xee8a68),
};

impl Palette {
    pub fn dark() -> Self {
        static DARK: OnceLock<Palette> = OnceLock::new();
        *DARK.get_or_init(|| {
            let line = modern_color("line");
            Self {
                dark: true,
                background: rgb(0x090706),
                surface: rgb(0x15110f),
                stone: Gradient::new(modern_color("stone-top"), modern_color("stone-bottom")),
                well: rgb(0x080606),
                well_border: rgb(0x2a221d),
                // `.chip` of common.css.
                surface_raised: rgb(0x2a231f),
                surface_hover: rgb(0x3a2f28),
                surface_pressed: rgb(0x1c1613),
                border: line,
                text: modern_color("bone"),
                text_bright: modern_color("bone-bright"),
                text_muted: modern_color("muted"),
                text_faint: rgb(0x7d7163),
                accent: modern_color("bronze-bright"),
                ornament: modern_color("bronze"),
                selected: rgb(0x43100f),
                ember: modern_color("ember"),
                chip: ButtonColors {
                    rest: Gradient::new(rgb(0x2a231f), rgb(0x161210)),
                    hovered: Gradient::new(rgb(0x3a2f28), rgb(0x1e1815)),
                    pressed: Gradient::new(rgb(0x0f0c0b), rgb(0x1c1613)),
                    border: line,
                    border_hovered: modern_color("bronze"),
                },
                primary: PRIMARY,
                on_primary: rgb(0xfbe9dc),
                // The bonus, special title and penalty colours of the game's item tooltip.
                success: rgb(0x9ccf8e),
                warning: rgb(0xf0b45c),
                danger: rgb(0xef7362),
                shadow: Color32::from_black_alpha(140),
                backdrop: Color32::from_black_alpha(170),
            }
        })
    }

    /// The same design on parchment (the game has no light theme).
    pub fn light() -> Self {
        Self {
            dark: false,
            background: rgb(0xcfc1a7),
            surface: rgb(0xeae0cc),
            stone: Gradient::new(rgb(0xf2ead9), rgb(0xe2d6be)),
            well: rgb(0xd9ccb2),
            well_border: rgb(0xc0ae8d),
            surface_raised: rgb(0xe0d3ba),
            surface_hover: rgb(0xd3c3a3),
            surface_pressed: rgb(0xc4b18c),
            border: rgb(0xb5a07a),
            text: rgb(0x33261b),
            text_bright: rgb(0x1b120b),
            text_muted: rgb(0x655340),
            text_faint: rgb(0x806d57),
            accent: rgb(0x7d5719),
            ornament: rgb(0x967544),
            selected: rgb(0xe3b9a8),
            ember: rgb(0xb3281c),
            chip: ButtonColors {
                rest: Gradient::new(rgb(0xf4ecdc), rgb(0xdfd2b8)),
                hovered: Gradient::new(rgb(0xfbf5e8), rgb(0xe6d9bf)),
                pressed: Gradient::new(rgb(0xcfbf9f), rgb(0xdccdaf)),
                border: rgb(0xb5a07a),
                border_hovered: rgb(0x7d5719),
            },
            primary: PRIMARY,
            on_primary: rgb(0xfbe9dc),
            success: rgb(0x39702b),
            warning: rgb(0x8f5a08),
            danger: rgb(0xa8261b),
            shadow: Color32::from_black_alpha(50),
            backdrop: Color32::from_black_alpha(120),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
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
        // The handle takes the bronze of the hovered controls' borders, not the text colour.
        style.spacing.scroll.foreground_color = false;
        style.spacing.window_margin = egui::Margin::same(spacing::LARGE as i8);
        style.spacing.menu_margin = egui::Margin::same(spacing::SMALL as i8);

        let visuals = &mut style.visuals;
        visuals.dark_mode = palette.dark;
        visuals.panel_fill = palette.background;
        visuals.window_fill = palette.surface;
        visuals.window_stroke = Stroke::new(1.0, palette.border);
        visuals.window_corner_radius = CornerRadius::ZERO;
        visuals.menu_corner_radius = CornerRadius::ZERO;
        visuals.extreme_bg_color = palette.well;
        visuals.faint_bg_color = palette.surface_raised;
        visuals.code_bg_color = palette.well;
        visuals.hyperlink_color = palette.accent;
        visuals.warn_fg_color = palette.warning;
        visuals.error_fg_color = palette.danger;
        visuals.selection.bg_fill = palette.selected;
        // egui draws the keyboard focus outline of its own widgets with this stroke.
        visuals.selection.stroke = Stroke::new(FOCUS_RING_WIDTH, palette.accent);
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        visuals.override_text_color = None;
        visuals.weak_text_color = Some(palette.text_muted);
        let control_radius = CornerRadius::ZERO;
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
        widgets.hovered.bg_stroke = Stroke::new(1.0, palette.ornament);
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
    fn the_dark_palette_is_the_modern_themes() {
        for name in ["stone-top", "stone-bottom", "line", "bronze", "bronze-bright", "bone", "bone-bright", "muted", "ember"] {
            assert_ne!(modern_color(name), rgb(0xff00ff), "${name} is gone from the theme");
        }
        assert_eq!(modern_color("nothing"), rgb(0xff00ff));
        // The colours that are not variables there: the buttons' rules.
        for rule in ["background: #2a231f #161210", "background: #3a2f28 #1e1815", "background: #0f0c0b #1c1613", "background: #86171a #4a0b0e; border-color: #b0493c", "background: #a82022 #640f12; border-color: #ee8a68", "background: #3c090b #6e1215"] {
            assert!(MODERN_STYLE.contains(rule), "the theme changed: {rule}");
        }
    }

    #[test]
    fn colours_are_read_with_and_without_alpha() {
        assert_eq!(parse_color(" #1b1614fa"), Some(rgb(0x1b1614)));
        assert_eq!(parse_color("#d9cfbf"), Some(rgb(0xd9cfbf)));
        assert_eq!((parse_color("d9cfbf"), parse_color("#d9c"), parse_color("#zzzzzz")), (None, None, None));
    }

    /// Relative luminance contrast (WCAG).
    fn contrast(one: Color32, other: Color32) -> f32 {
        let luminance = |color: Color32| {
            let channel = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
        };
        let (light, dark) = (luminance(one).max(luminance(other)), luminance(one).min(luminance(other)));
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        for palette in [Palette::dark(), Palette::light()] {
            for ground in [palette.stone.top, palette.stone.bottom, palette.well, palette.surface_raised] {
                assert!(contrast(palette.text, ground) >= 7.0);
                assert!(contrast(palette.text_muted, ground) >= 4.5, "muted on {ground:?}");
                assert!(contrast(palette.text_faint, ground) >= 3.0, "faint on {ground:?}");
                for color in [palette.accent, palette.success, palette.warning, palette.danger] {
                    assert!(contrast(color, ground) >= 3.5, "{color:?} on {ground:?}");
                }
            }
            assert!(contrast(palette.text_bright, palette.selected) >= 4.5);
            assert!(contrast(palette.on_primary, palette.primary.rest.top) >= 4.5);
        }
    }

    #[test]
    fn the_bundled_font_is_a_truetype_file() {
        assert_eq!(&INTER_FONT[..4], [0, 1, 0, 0]);
    }
}
