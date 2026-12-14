//! How values are spelled in the theme files: numbers, shares, colors, quoted text, ids.
//!
//! Original counterpart: the "Formatting" section of `generate-classic-theme.py` (`format_number`, `format_share`,
//! `format_packed_color`, `channel_byte`, `color_of`, `quoted`, `dashed_name`, `IdentifierRegistry`). The color
//! conversion follows the client (`D3DXCOLOR::operator DWORD`).

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::python_values::{number_of, python_float_text, python_round};

/// A number without its rounding noise (`tidy_number`): rounded to four decimals.
pub fn tidy_number(value: f64) -> f64 {
    python_round(value, 4)
}

/// A number as the theme files write it: whole numbers without a fraction, others with at most four decimals.
pub fn format_number(value: f64) -> String {
    let tidied = tidy_number(value);
    if tidied.is_finite() && tidied == tidied.trunc() && tidied.abs() < 1e18 {
        format!("{}", tidied as i64)
    } else {
        python_float_text(tidied)
    }
}

/// A share of the parent as a percentage (`0.5` -> `50%`).
pub fn format_share(share: f64) -> String {
    format_number(python_round(share * 100.0, 4)) + "%"
}

/// `0xAARRGGBB` (how the scripts and `grp.GenerateColor` write colors) as `#rrggbb` / `#rrggbbaa`.
pub fn format_packed_color(packed: f64) -> String {
    let packed = (packed as i64) & 0xFFFF_FFFF;
    let (alpha, red_green_blue) = (packed >> 24, packed & 0xFF_FFFF);
    if alpha == 0xFF { format!("#{red_green_blue:06x}") } else { format!("#{red_green_blue:06x}{alpha:02x}") }
}

/// A color channel of 0..1 as a byte, the way the client does it (`D3DXCOLOR::operator DWORD`):
/// `(DWORD)(channel * 255.0f + 0.5f)` in single precision, so 0.3 is 77 and 0.7 is 179.
pub fn channel_byte(channel: f64) -> u8 {
    let scaled = (channel as f32) * 255.0_f32;
    ((scaled + 0.5_f32) as i64).clamp(0, 255) as u8
}

/// Four channels of 0..1 as `#rrggbb` (opaque) or `#rrggbbaa`.
pub fn format_channel_color(red: f64, green: f64, blue: f64, alpha: f64) -> String {
    let [red, green, blue, alpha] = [red, green, blue, alpha].map(channel_byte);
    if alpha == 255 { format!("#{red:02x}{green:02x}{blue:02x}") } else { format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}") }
}

/// The style color of a dumped color (packed integer or `grp.GenerateColor(...)`), or `None`.
pub fn color_of(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(packed) = number_of(value) {
        return Some(format_packed_color(packed));
    }
    if value.get("call").and_then(Value::as_str) == Some("grp.GenerateColor") {
        let arguments = value.get("arguments").and_then(Value::as_array)?;
        let channels: Vec<f64> = arguments.iter().filter_map(number_of).collect();
        if arguments.len() == 4 && channels.len() == 4 {
            return Some(format_channel_color(channels[0], channels[1], channels[2], channels[3]));
        }
    }
    None
}

/// Text in double quotes, with `\` and `"` escaped.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A picture path as a quoted value, with forward slashes.
pub fn picture_value(path: &str) -> String {
    quoted(&path.replace('\\', "/"))
}

static LOWER_THEN_UPPER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([a-z0-9])([A-Z])").expect("valid pattern"));
static UPPER_RUN_THEN_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Z]+)([A-Z][a-z])").expect("valid pattern"));
static NOT_ALPHANUMERIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Za-z0-9]+").expect("valid pattern"));

/// `Inventory_Tab_01` -> `inventory-tab-01`, `TitleBar` -> `title-bar`, `DSSButton` -> `dss-button`.
pub fn dashed_name(name: &str) -> String {
    let text = LOWER_THEN_UPPER.replace_all(name, "$1-$2");
    let text = UPPER_RUN_THEN_WORD.replace_all(&text, "$1-$2");
    let text = NOT_ALPHANUMERIC.replace_all(&text, "-");
    text.trim_matches('-').to_lowercase()
}

/// Whether a text starts with a letter (`str.isalpha` of its first character).
pub fn starts_with_letter(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
}

/// Hands out the ids of one screen.
///
/// * A named part gets its dashed name; a name that does not start with a letter gets the prefix `part-`.
/// * A part without a usable name (`NONAME`, empty) gets `<parent id>-<kind>`.
/// * An id already taken in the file gets `-2`, `-3` ... in document order.
#[derive(Debug, Default)]
pub struct IdentifierRegistry {
    pub taken: HashSet<String>,
    /// (original name, id it got) of the names that were already taken.
    pub renamed: Vec<(String, String)>,
    /// Ids given to parts without a name.
    pub unnamed: Vec<String>,
}

impl IdentifierRegistry {
    /// Dashed names that mean "no name".
    pub const UNNAMED: [&'static str; 2] = ["", "noname"];

    pub fn is_unnamed(dashed: &str) -> bool {
        Self::UNNAMED.contains(&dashed)
    }

    /// `base`, or `base-2`, `base-3` ... whichever is free first; the result is taken.
    pub fn unique(&mut self, base: &str) -> String {
        let mut candidate = base.to_string();
        let mut counter = 1;
        while self.taken.contains(&candidate) {
            counter += 1;
            candidate = format!("{base}-{counter}");
        }
        self.taken.insert(candidate.clone());
        candidate
    }

    /// The id of a part named `name` (`None` or a non-string name counts as unnamed).
    pub fn for_part(&mut self, name: Option<&Value>, parent_identifier: Option<&str>, kind: &str) -> String {
        let original = name.and_then(Value::as_str);
        let mut base = original.map(dashed_name).unwrap_or_default();
        if Self::is_unnamed(&base) {
            let identifier = self.unique(&format!("{}-{kind}", parent_identifier.unwrap_or("screen")));
            self.unnamed.push(identifier.clone());
            return identifier;
        }
        if !starts_with_letter(&base) {
            base = format!("part-{base}");
        }
        let identifier = self.unique(&base);
        if identifier != base {
            self.renamed.push((original.unwrap_or_default().to_string(), identifier.clone()));
        }
        identifier
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_and_shares() {
        assert_eq!(format_number(3.0), "3");
        assert_eq!(format_number(-0.00001), "0");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(1.0 / 3.0), "0.3333");
        assert_eq!(format_share(0.5), "50%");
        assert_eq!(format_share(1.0 / 3.0), "33.3333%");
    }

    #[test]
    fn colors_follow_the_client() {
        assert_eq!(format_packed_color(4294967295.0), "#ffffff");
        assert_eq!(format_packed_color(2147483648.0), "#00000080");
        assert_eq!(channel_byte(0.3), 77);
        assert_eq!(channel_byte(0.7), 179);
        assert_eq!(format_channel_color(0.3, 0.3, 0.3, 1.0), "#4d4d4d");
        assert_eq!(format_channel_color(0.0, 0.0, 0.0, 0.5), "#00000080");
        assert_eq!(color_of(Some(&json!({"call": "grp.GenerateColor", "arguments": [1, 1, 1, 1]}))).as_deref(), Some("#ffffff"));
        assert_eq!(color_of(Some(&json!("red"))), None);
    }

    #[test]
    fn dashed_names() {
        assert_eq!(dashed_name("Inventory_Tab_01"), "inventory-tab-01");
        assert_eq!(dashed_name("TitleBar"), "title-bar");
        assert_eq!(dashed_name("DSSButton"), "dss-button");
        assert_eq!(dashed_name("__x__"), "x");
    }

    #[test]
    fn identifiers_are_unique_and_named_after_the_part() {
        let mut registry = IdentifierRegistry::default();
        assert_eq!(registry.for_part(Some(&json!("Board")), None, "panel"), "board");
        assert_eq!(registry.for_part(Some(&json!("Board")), None, "panel"), "board-2");
        assert_eq!(registry.for_part(Some(&json!("NONAME")), Some("board"), "text"), "board-text");
        assert_eq!(registry.for_part(None, Some("board"), "text"), "board-text-2");
        assert_eq!(registry.for_part(Some(&json!("1st")), None, "panel"), "part-1st");
        assert_eq!(registry.renamed, vec![("Board".to_string(), "board-2".to_string())]);
        assert_eq!(registry.unnamed, vec!["board-text".to_string(), "board-text-2".to_string()]);
    }
}
