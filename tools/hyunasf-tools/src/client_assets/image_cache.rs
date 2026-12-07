//! Disk cache of decoded images (`build/cache/<owner>/images/`), so a gallery does not decrypt, decompress and decode
//! the same icon on every start. A cached file is keyed by the pack, the path inside it and the checksum of the stored
//! bytes, so replacing a pack invalidates its entries naturally.
//!
//! File layout: magic `HSFIMG1\0`, `u32` width, `u32` height (little endian), then `width * height * 4` RGBA bytes.

use std::path::{Path, PathBuf};

use super::decoded_image::DecodedImage;

const MAGIC: &[u8; 8] = b"HSFIMG1\0";
const HEADER_SIZE: usize = 16;

/// Serializes `image` into the cache file layout.
pub fn encode_cache_file(image: &DecodedImage) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_SIZE + image.rgba.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&image.width.to_le_bytes());
    bytes.extend_from_slice(&image.height.to_le_bytes());
    bytes.extend_from_slice(&image.rgba);
    bytes
}

/// The reverse of [`encode_cache_file`]; `None` for anything that is not a complete cache file.
pub fn decode_cache_file(bytes: &[u8]) -> Option<DecodedImage> {
    let header = bytes.get(..HEADER_SIZE)?;
    if &header[..8] != MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(header[8..12].try_into().ok()?);
    let height = u32::from_le_bytes(header[12..16].try_into().ok()?);
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    let rgba = &bytes[HEADER_SIZE..];
    (rgba.len() == expected).then(|| DecodedImage { width, height, rgba: rgba.to_vec() })
}

/// File name of a cache entry: readable, unique per (pack, path, content, variant).
pub fn cache_file_name(pack_name: &str, path_in_pack: &str, data_checksum: u32, variant: &str) -> String {
    let safe = |text: &str| text.chars().map(|character| if character.is_ascii_alphanumeric() || character == '.' || character == '-' { character } else { '_' }).collect::<String>();
    let variant = if variant.is_empty() { String::new() } else { format!(".{}", safe(variant)) };
    format!("{}__{}.{data_checksum:08x}{variant}.rgba", safe(pack_name), safe(path_in_pack))
}

#[derive(Debug, Clone)]
pub struct ImageCache {
    directory: PathBuf,
}

impl ImageCache {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self { directory: directory.into() }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The cached image stored under `file_name`, if any.
    pub fn load(&self, file_name: &str) -> Option<DecodedImage> {
        decode_cache_file(&std::fs::read(self.directory.join(file_name)).ok()?)
    }

    /// Stores `image`; failures are ignored (the cache is only an optimization). The file is written under a
    /// temporary name and renamed so a reader never sees half a file.
    pub fn store(&self, file_name: &str, image: &DecodedImage) {
        if std::fs::create_dir_all(&self.directory).is_err() {
            return;
        }
        let temporary = self.directory.join(format!("{file_name}.{}.partial", std::process::id()));
        if std::fs::write(&temporary, encode_cache_file(image)).is_ok() && std::fs::rename(&temporary, self.directory.join(file_name)).is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_files_round_trip() {
        let image = DecodedImage { width: 2, height: 1, rgba: vec![1, 2, 3, 4, 5, 6, 7, 8] };
        let bytes = encode_cache_file(&image);
        assert_eq!(decode_cache_file(&bytes), Some(image.clone()));
        assert_eq!(decode_cache_file(&bytes[..bytes.len() - 1]), None);
        assert_eq!(decode_cache_file(b"something else entirely"), None);

        let cache = ImageCache::new(std::env::temp_dir().join(format!("hyunasf-image-cache-test-{}", std::process::id())));
        assert_eq!(cache.load("a.rgba"), None);
        cache.store("a.rgba", &image);
        assert_eq!(cache.load("a.rgba"), Some(image));
        std::fs::remove_dir_all(cache.directory()).unwrap();
    }

    #[test]
    fn file_names_are_safe_and_distinct() {
        let name = cache_file_name("icon", "d:/ymir work/a b.tga", 0xAB, "");
        assert_eq!(name, "icon__d__ymir_work_a_b.tga.000000ab.rgba");
        assert_ne!(name, cache_file_name("icon", "d:/ymir work/a b.tga", 0xAC, ""));
        assert_eq!(cache_file_name("icon", "a.tga", 1, "thumb 96"), "icon__a.tga.00000001.thumb_96.rgba");
    }
}
