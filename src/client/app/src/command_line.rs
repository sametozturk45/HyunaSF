//! Pieces of the command lines the viewer binaries share.

use anyhow::{Result, bail};

/// Picture size (window or screenshot) when none is given.
pub const DEFAULT_PICTURE_SIZE: (u32, u32) = (1280, 800);
/// Longest side a picture may have.
pub const MAXIMUM_PICTURE_SIDE: u32 = 8192;

/// `<width>x<height>` in pixels.
pub fn parse_size(text: &str) -> Result<(u32, u32)> {
    let parsed = text.split_once(['x', 'X']).and_then(|(width, height)| Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?)));
    match parsed {
        Some((width, height)) if (1..=MAXIMUM_PICTURE_SIDE).contains(&width) && (1..=MAXIMUM_PICTURE_SIDE).contains(&height) => Ok((width, height)),
        _ => bail!("--size <genişlik>x<yükseklik> biçiminde olmalı, kenarlar 1..{MAXIMUM_PICTURE_SIDE} (verilen: {text})"),
    }
}

/// Comma separated finite numbers; `None` when any part is not one.
pub fn parse_number_list(text: &str) -> Option<Vec<f32>> {
    text.split(',').map(|part| part.trim().parse::<f32>().ok().filter(|number| number.is_finite())).collect()
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/command_line.rs"]
mod tests;
