//! The values a style declaration can hold.

/// One value of a declaration. A declaration holds one or more (`padding: 4 8`).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A plain number: pixels at interface scale 1 for lengths, a count or a factor elsewhere.
    Number(f32),
    /// A share of the parent, written `50%`; stored as 0.5.
    Percent(f32),
    /// A bare word (`absolute`, `center`, `auto`).
    Keyword(String),
    /// A quoted text: a picture path, a font name.
    Text(String),
    /// RGBA, each 0..1, written `#rgb`, `#rrggbb` or `#rrggbbaa`.
    Color([f32; 4]),
}

impl Value {
    pub fn as_number(&self) -> Option<f32> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_keyword(&self) -> Option<&str> {
        match self {
            Self::Keyword(keyword) => Some(keyword),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<[f32; 4]> {
        match self {
            Self::Color(color) => Some(*color),
            _ => None,
        }
    }

    /// Reads the digits of a color written after `#`: 3, 6 or 8 hexadecimal digits.
    pub(crate) fn color_from_hexadecimal(digits: &str) -> Option<Self> {
        let nibbles: Vec<u8> = digits.chars().map(|digit| digit.to_digit(16).map(|value| value as u8)).collect::<Option<_>>()?;
        let bytes: Vec<u8> = match nibbles.len() {
            3 => nibbles.iter().map(|nibble| nibble * 17).collect(),
            6 | 8 => nibbles.chunks(2).map(|pair| pair[0] * 16 + pair[1]).collect(),
            _ => return None,
        };
        let channel = |index: usize| bytes.get(index).map_or(1.0, |byte| f32::from(*byte) / 255.0);
        Some(Self::Color([channel(0), channel(1), channel(2), channel(3)]))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/value.rs"]
mod tests;
