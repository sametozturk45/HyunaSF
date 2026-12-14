//! Sizes of the pictures the layout scripts name, read from the client packs and remembered in a cache file.
//!
//! Original counterpart: `picture_size_from_bytes` and `PictureCatalogue` of `generate-classic-theme.py`. The Python
//! tool ran `hyunasf-tools pack extract` once per picture; here the packs are read in process
//! ([`crate::client_pack::PackCollection`]). The cache file keeps the same format (`build/classic-theme-picture-sizes.json`:
//! lower case path -> `[width, height]` or `null` for a picture no pack has), so both tools can share it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

use super::python_values::{non_empty_text_at, objects_at};
use super::rules::{SHARED_RULES, SLIDER_BAR_PICTURE, SLIDER_CURSOR_PICTURE, gauge_picture, pictures_in_rule_line};
use crate::client_pack::PackCollection;

/// Width and height of a picture.
pub type PictureSize = [f64; 2];

/// Width and height of a picture file's content, or `None` when the format is not understood.
///
/// `.sub` files are text (`left` / `top` / `right` / `bottom` of a part of a larger picture); DDS, PNG, JPEG and TGA
/// carry their size in the header.
pub fn picture_size_from_bytes(path: &str, content: &[u8]) -> Option<PictureSize> {
    let lowered = path.to_lowercase();
    if lowered.ends_with(".sub") {
        let mut edges: BTreeMap<String, i64> = BTreeMap::new();
        // latin-1: every byte is one character.
        let text: String = content.iter().map(|&byte| byte as char).collect();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.len() == 2 && ["left", "top", "right", "bottom"].contains(&words[0].to_lowercase().as_str()) {
                edges.insert(words[0].to_lowercase(), words[1].parse().ok()?);
            }
        }
        if edges.len() == 4 {
            return Some([(edges["right"] - edges["left"]) as f64, (edges["bottom"] - edges["top"]) as f64]);
        }
        return None;
    }
    let little_u32 = |offset: usize| u32::from_le_bytes(content[offset..offset + 4].try_into().expect("four bytes"));
    let big_u32 = |offset: usize| u32::from_be_bytes(content[offset..offset + 4].try_into().expect("four bytes"));
    let big_u16 = |offset: usize| u16::from_be_bytes([content[offset], content[offset + 1]]);
    if content.starts_with(b"DDS ") && content.len() >= 20 {
        return Some([little_u32(16) as f64, little_u32(12) as f64]);
    }
    if content.starts_with(b"\x89PNG\r\n\x1a\n") && content.len() >= 24 {
        return Some([big_u32(16) as f64, big_u32(20) as f64]);
    }
    if content.starts_with(b"\xff\xd8") {
        let mut position = 2;
        while position + 9 < content.len() {
            if content[position] != 0xFF {
                return None;
            }
            let marker = content[position + 1];
            let length = big_u16(position + 2) as usize;
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                return Some([big_u16(position + 7) as f64, big_u16(position + 5) as f64]);
            }
            position += 2 + length;
        }
        return None;
    }
    if lowered.ends_with(".tga") && content.len() >= 18 {
        let width = u16::from_le_bytes([content[12], content[13]]);
        let height = u16::from_le_bytes([content[14], content[15]]);
        return Some([width as f64, height as f64]);
    }
    None
}

/// Where picture contents come from (the client packs; tests use a fixed table instead).
pub trait PictureSource {
    /// The content of the picture at `path` (as the scripts write it), or `None` when no pack has it.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// The client packs as a [`PictureSource`].
pub struct PackPictureSource {
    collection: PackCollection,
}

impl PackPictureSource {
    pub fn open(pack_directory: &Path) -> Result<Self> {
        let collection = PackCollection::open(pack_directory).with_context(|| format!("{} altındaki paketler açılamadı", pack_directory.display()))?;
        Ok(Self { collection })
    }
}

impl PictureSource for PackPictureSource {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.collection.find(path).and_then(|located| located.read().ok())
    }
}

/// Sizes of the pictures the scripts name: path (lower case, forward slashes) -> size, or `None` for a picture no
/// pack has.
#[derive(Debug, Default, Clone)]
pub struct PictureCatalogue {
    sizes: BTreeMap<String, Option<PictureSize>>,
    cache_path: Option<PathBuf>,
}

impl PictureCatalogue {
    /// A catalogue that knows `known_sizes` and nothing else (tests).
    pub fn with_known_sizes(known_sizes: impl IntoIterator<Item = (String, PictureSize)>) -> Self {
        Self { sizes: known_sizes.into_iter().map(|(path, size)| (Self::key(&path), Some(size))).collect(), cache_path: None }
    }

    /// A catalogue that starts with what `cache_path` remembers (a missing or unreadable cache is empty) and writes
    /// newly read sizes back to it.
    pub fn with_cache(cache_path: PathBuf) -> Self {
        let mut sizes = BTreeMap::new();
        if let Ok(text) = std::fs::read_to_string(&cache_path)
            && let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(&text)
        {
            for (path, size) in entries {
                let size = size.as_array().filter(|pair| pair.len() == 2).and_then(|pair| Some([pair[0].as_f64()?, pair[1].as_f64()?]));
                sizes.insert(path, size);
            }
        }
        Self { sizes, cache_path: Some(cache_path) }
    }

    /// The catalogue key of a path: forward slashes, lower case.
    pub fn key(path: &str) -> String {
        path.replace('\\', "/").to_lowercase()
    }

    /// The size of `path`, or `None` when unknown or not in any pack.
    pub fn size(&self, path: &str) -> Option<PictureSize> {
        self.sizes.get(&Self::key(path)).copied().flatten()
    }

    /// Reads the sizes of every path not known yet from `source` and updates the cache file.
    pub fn load(&mut self, paths: &BTreeSet<String>, source: &dyn PictureSource) -> Result<()> {
        let missing: BTreeSet<String> = paths.iter().map(|path| Self::key(path)).filter(|key| !self.sizes.contains_key(key)).collect();
        if missing.is_empty() {
            return Ok(());
        }
        for path in missing {
            let size = source.read(&path).and_then(|content| picture_size_from_bytes(&path, &content));
            self.sizes.insert(path, size);
        }
        if let Some(cache_path) = &self.cache_path {
            if let Some(parent) = cache_path.parent() {
                std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
            }
            std::fs::write(cache_path, cache_text(&self.sizes)).with_context(|| format!("{} yazılamadı", cache_path.display()))?;
        }
        Ok(())
    }
}

/// The cache file's text, as Python's `json.dump(sizes, indent=0, sort_keys=True)` writes it.
fn cache_text(sizes: &BTreeMap<String, Option<PictureSize>>) -> String {
    let entries: Vec<String> = sizes
        .iter()
        .map(|(path, size)| {
            let value = match size {
                Some([width, height]) => format!("[\n{},\n{}\n]", *width as i64, *height as i64),
                None => "null".to_string(),
            };
            format!("{}: {value}", serde_json::to_string(path).unwrap_or_default())
        })
        .collect();
    format!("{{\n{}\n}}", entries.join(",\n"))
}

/// Keys whose value is a picture path.
const PICTURE_KEYS: [&str; 5] = ["image", "default_image", "over_image", "down_image", "disable_image"];

/// Adds every picture path a dumped part (and its children) names to `found`.
pub fn pictures_named_in(node: &Value, found: &mut BTreeSet<String>) {
    for key in PICTURE_KEYS {
        if let Some(path) = non_empty_text_at(node, key) {
            found.insert(path.to_string());
        }
    }
    for path in node.get("images").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        found.insert(path.to_string());
    }
    if node.get("type").and_then(Value::as_str) == Some("gauge")
        && let Some(color) = node.get("color").and_then(Value::as_str)
    {
        found.insert(gauge_picture(color));
    }
    for child in objects_at(node, "children") {
        pictures_named_in(child, found);
    }
}

/// The pictures the shared rules name.
pub fn shared_rule_pictures() -> BTreeSet<String> {
    let mut found: BTreeSet<String> = [SLIDER_BAR_PICTURE.to_string(), SLIDER_CURSOR_PICTURE.to_string()].into();
    for rule in SHARED_RULES.iter() {
        for line in &rule.lines {
            found.extend(pictures_in_rule_line(line).map(str::to_string));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sizes_from_picture_headers() {
        assert_eq!(picture_size_from_bytes("a.sub", b"title subImage\nleft 10\ntop 20\nright 42\nbottom 52\n"), Some([32.0, 32.0]));
        assert_eq!(picture_size_from_bytes("a.sub", b"left 10\n"), None);
        let mut targa = vec![0u8; 18];
        targa[12..14].copy_from_slice(&256u16.to_le_bytes());
        targa[14..16].copy_from_slice(&37u16.to_le_bytes());
        assert_eq!(picture_size_from_bytes("a.TGA", &targa), Some([256.0, 37.0]));
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
        png.extend_from_slice(&100u32.to_be_bytes());
        png.extend_from_slice(&50u32.to_be_bytes());
        assert_eq!(picture_size_from_bytes("a.png", &png), Some([100.0, 50.0]));
        let mut dds = b"DDS ".to_vec();
        dds.extend_from_slice(&[0; 8]);
        dds.extend_from_slice(&64u32.to_le_bytes());
        dds.extend_from_slice(&128u32.to_le_bytes());
        assert_eq!(picture_size_from_bytes("a.dds", &dds), Some([128.0, 64.0]));
        // JPEG: SOI, an APP0 segment, then SOF0 with height 30 and width 40.
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x1E, 0x00, 0x28, 0x03, 0, 0, 0];
        assert_eq!(picture_size_from_bytes("a.jpg", &jpeg), Some([40.0, 30.0]));
    }

    #[test]
    fn catalogue_keys_ignore_case_and_slashes() {
        let catalogue = PictureCatalogue::with_known_sizes([("D:\\Ymir Work\\A.tga".to_string(), [1.0, 2.0])]);
        assert_eq!(catalogue.size("d:/ymir work/a.TGA"), Some([1.0, 2.0]));
        assert_eq!(catalogue.size("b.tga"), None);
    }

    struct FixedSource;
    impl PictureSource for FixedSource {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            (path == "a.sub").then(|| b"left 0\ntop 0\nright 4\nbottom 2\n".to_vec())
        }
    }

    #[test]
    fn loading_reads_missing_sizes_and_remembers_absent_pictures() {
        let mut catalogue = PictureCatalogue::default();
        catalogue.load(&["A.sub".to_string(), "b.sub".to_string()].into(), &FixedSource).unwrap();
        assert_eq!(catalogue.size("a.sub"), Some([4.0, 2.0]));
        assert_eq!(catalogue.size("b.sub"), None);
        assert!(catalogue.sizes.contains_key("b.sub"));
    }

    #[test]
    fn cache_text_matches_python_json_dump() {
        let sizes: BTreeMap<String, Option<PictureSize>> = [("a".to_string(), Some([1.0, 2.0])), ("b".to_string(), None)].into();
        assert_eq!(cache_text(&sizes), "{\n\"a\": [\n1,\n2\n],\n\"b\": null\n}");
    }

    #[test]
    fn named_pictures_include_children_frames_and_gauges() {
        let window = json!({"image": "a.tga", "children": [{"type": "gauge", "color": "red"}, {"images": ["f1.sub", 3], "default_image": ""}]});
        let mut found = BTreeSet::new();
        pictures_named_in(&window, &mut found);
        assert_eq!(found, ["a.tga", "d:/ymir work/ui/pattern/gauge_red.tga", "f1.sub"].map(String::from).into());
    }
}
