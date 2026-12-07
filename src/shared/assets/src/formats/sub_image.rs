//! Sub image descriptions (`*.sub`): a rectangle of another image file, used for icons that share a sheet.
//! Corresponds to `EterLib/GrpSubImage.cpp` (`CGraphicSubImage::OnLoad`).
//!
//! ```text
//! title subImage
//! version 2.0
//! image "45019.dds"
//! left 0
//! top 0
//! right 96
//! bottom 96
//! ```
//! Version 2.0 image names are relative to the `.sub` file's folder; every other version's are relative to the
//! client's interface folder ([`VERSION_ONE_SEARCH_PATH`]).

use super::latin1::decode_latin1;

/// Folder the image names of version 1.0 files are relative to (`CGraphicSubImage::m_SearchPath`, set once at
/// start by the client).
pub const VERSION_ONE_SEARCH_PATH: &str = "d:/ymir work/ui/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubImage {
    /// Full pack path of the image the rectangle is cut from.
    pub image_path: String,
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl SubImage {
    /// Parses a description stored at `own_path` (needed to resolve relative image names).
    pub fn parse(bytes: &[u8], own_path: &str) -> Option<Self> {
        let text = decode_latin1(bytes);
        let (mut image, mut version) = (None, String::new());
        let mut edges = [None::<u32>; 4];
        for line in text.lines() {
            let mut words = line.trim().splitn(2, char::is_whitespace);
            let (Some(key), Some(value)) = (words.next(), words.next()) else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            match key.to_ascii_lowercase().as_str() {
                "version" => version = value.to_string(),
                "image" => image = Some(value.replace('\\', "/")),
                "left" => edges[0] = value.parse().ok(),
                "top" => edges[1] = value.parse().ok(),
                "right" => edges[2] = value.parse().ok(),
                "bottom" => edges[3] = value.parse().ok(),
                _ => {}
            }
        }
        let image = image?;
        let image_path = if image.contains(':') {
            // A full path; the client's files never have one here, but nothing else could be meant.
            image
        } else if version != "2.0" {
            format!("{VERSION_ONE_SEARCH_PATH}{image}")
        } else {
            let folder = own_path.replace('\\', "/");
            match folder.rfind('/') {
                Some(separator) => format!("{}/{image}", &folder[..separator]),
                None => image,
            }
        };
        Some(Self { image_path, left: edges[0]?, top: edges[1]?, right: edges[2]?, bottom: edges[3]? })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/sub_image.rs"]
mod tests;
