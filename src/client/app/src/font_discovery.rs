//! Choosing the interface font. The old client asks GDI for the face its locale names, "Tahoma" for every Latin
//! code page including Turkish 1254 (`EterLib/Util.cpp`, `GetFontFaceFromCodePage`; interface scripts use
//! "Tahoma:12"). The client folder ships no font file, so a Tahoma installed on the system is used when there is
//! one (Wine carries a metric compatible one), and common sans-serif fonts otherwise.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use hyunasf_render::FontFace;

/// Environment variable that names a `.ttf` / `.otf` file to use instead of the candidates.
pub const FONT_FILE_VARIABLE: &str = "HYUNASF_FONT";

/// Font files tried in order; the first one that exists and can draw Turkish text is used.
pub const FONT_CANDIDATES: [&str; 8] = ["/usr/share/fonts/TTF/tahoma.ttf", "/usr/share/fonts/truetype/msttcorefonts/tahoma.ttf", "/usr/share/wine/fonts/tahoma.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"];

/// The letters Turkish adds to ASCII; a usable interface font has all of them.
pub const TURKISH_LETTERS: &str = "ğüşıöçĞÜŞİÖÇ";

/// A loaded font and the file it came from.
pub struct DiscoveredFont {
    pub face: FontFace,
    pub path: PathBuf,
}

pub fn supports_turkish(face: &FontFace) -> bool {
    TURKISH_LETTERS.chars().all(|letter| face.has_glyph(letter))
}

fn load_font_file(path: &Path) -> Result<FontFace> {
    let bytes = std::fs::read(path).with_context(|| format!("yazı tipi dosyası okunamadı: {}", path.display()))?;
    FontFace::from_bytes(&bytes).with_context(|| format!("yazı tipi dosyası: {}", path.display()))
}

/// The interface font: the file named by `HYUNASF_FONT`, otherwise the first usable candidate.
pub fn discover_interface_font() -> Result<DiscoveredFont> {
    if let Some(configured) = std::env::var_os(FONT_FILE_VARIABLE).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(configured);
        return Ok(DiscoveredFont { face: load_font_file(&path)?, path });
    }
    for candidate in FONT_CANDIDATES.map(Path::new) {
        if let Ok(face) = load_font_file(candidate)
            && supports_turkish(&face)
        {
            return Ok(DiscoveredFont { face, path: candidate.to_path_buf() });
        }
    }
    bail!("Türkçe harfleri olan bir yazı tipi bulunamadı; {FONT_FILE_VARIABLE} ortam değişkeniyle bir .ttf dosyası gösterin")
}
