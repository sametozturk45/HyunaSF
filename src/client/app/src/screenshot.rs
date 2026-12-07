//! Writing a frame captured from an offscreen target to disk.

use std::path::Path;

use anyhow::{Context, Result};
use hyunasf_render::CapturedImage;

/// Writes `image` as a PNG file, creating the folder when needed.
pub fn write_png(image: &CapturedImage, path: &Path) -> Result<()> {
    if let Some(folder) = path.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).with_context(|| format!("klasör oluşturulamadı: {}", folder.display()))?;
    }
    image::save_buffer_with_format(path, &image.rgba, image.width, image.height, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).with_context(|| format!("PNG yazılamadı: {}", path.display()))
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/screenshot.rs"]
mod tests;
