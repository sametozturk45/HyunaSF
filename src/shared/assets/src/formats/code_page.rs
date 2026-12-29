//! Decoding the client's localised text to `String`, and encoding what the player typed for the server. The client stores the text of every language in that language's
//! single byte Windows code page (the binary proto tables and the `locale/<language>/*.txt` files alike); nothing in
//! the packs is UTF-8, but [`TextEncoding::detect`] still recognises it so a re-encoded file keeps working.
//!
//! Code page per language code, checked against the real tables (the names of every language read as real words and
//! no table uses a byte its code page leaves undefined):
//!
//! | code page    | languages                                   |
//! |--------------|---------------------------------------------|
//! | windows-1250 | `cz`, `hu`, `pl`, `ro`                      |
//! | windows-1251 | `ru`                                        |
//! | windows-1252 | `br`, `de`, `dk`, `en`, `es`, `fr`, `it`, `nl`, `pt` (and unknown codes) |
//! | windows-1253 | `gr`                                        |
//! | windows-1254 | `tr`                                        |
//! | windows-1256 | `ae`                                        |

use encoding_rs::Encoding;

/// A single byte Windows code page the client uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodePage {
    /// Central European (Czech, Hungarian, Polish, Romanian).
    Windows1250,
    /// Cyrillic (Russian).
    Windows1251,
    /// Western European.
    Windows1252,
    /// Greek.
    Windows1253,
    /// Turkish.
    Windows1254,
    /// Arabic.
    Windows1256,
}

impl CodePage {
    pub const ALL: [Self; 6] = [Self::Windows1250, Self::Windows1251, Self::Windows1252, Self::Windows1253, Self::Windows1254, Self::Windows1256];

    /// The code page of a client language (`tr`, `en`, ...; case insensitive). Unknown codes get windows-1252.
    pub fn for_language_code(language_code: &str) -> Self {
        match language_code.to_ascii_lowercase().as_str() {
            "cz" | "hu" | "pl" | "ro" => Self::Windows1250,
            "ru" => Self::Windows1251,
            "gr" => Self::Windows1253,
            "tr" => Self::Windows1254,
            "ae" => Self::Windows1256,
            _ => Self::Windows1252,
        }
    }

    /// The code page's usual name (`windows-1254`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows1250 => "windows-1250",
            Self::Windows1251 => "windows-1251",
            Self::Windows1252 => "windows-1252",
            Self::Windows1253 => "windows-1253",
            Self::Windows1254 => "windows-1254",
            Self::Windows1256 => "windows-1256",
        }
    }

    fn encoding(self) -> &'static Encoding {
        match self {
            Self::Windows1250 => encoding_rs::WINDOWS_1250,
            Self::Windows1251 => encoding_rs::WINDOWS_1251,
            Self::Windows1252 => encoding_rs::WINDOWS_1252,
            Self::Windows1253 => encoding_rs::WINDOWS_1253,
            Self::Windows1254 => encoding_rs::WINDOWS_1254,
            Self::Windows1256 => encoding_rs::WINDOWS_1256,
        }
    }

    /// Decodes `bytes`; a byte the code page leaves undefined becomes U+FFFD or a C1 control character (as browsers
    /// do), never an error.
    pub fn decode(self, bytes: &[u8]) -> String {
        self.encoding().decode_without_bom_handling(bytes).0.into_owned()
    }

    /// Encodes `text`, the other way round of [`Self::decode`]; a character the code page does not have becomes `?`.
    pub fn encode(self, text: &str) -> Vec<u8> {
        let mut encoder = self.encoding().new_encoder();
        // Every character is one byte in these code pages, a replaced one too.
        let mut bytes = Vec::with_capacity(text.len());
        let mut rest = text;
        while !rest.is_empty() {
            bytes.reserve(rest.len());
            let (result, read_length) = encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, true);
            rest = &rest[read_length..];
            if let encoding_rs::EncoderResult::Unmappable(_) = result {
                bytes.push(b'?');
            }
        }
        bytes
    }
}

/// How a piece of localised text is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    Utf8,
    CodePage(CodePage),
}

/// The UTF-8 byte order mark some editors put at the start of a file.
const UTF8_BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

impl TextEncoding {
    /// Decides between UTF-8 and `code_page` from samples of the text (the lines of a file, the names of a table).
    ///
    /// Only samples with bytes above ASCII tell the two apart. Real code page text is practically never valid UTF-8
    /// (that needs every accented letter to be followed by the right kind of symbol byte), so the text is UTF-8 when
    /// most of those samples are valid UTF-8. "Most" rather than "all" because a fixed size name field can cut a
    /// multi byte character in half.
    pub fn detect<'sample>(samples: impl IntoIterator<Item = &'sample [u8]>, code_page: CodePage) -> Self {
        let mut non_ascii_samples = 0usize;
        let mut valid_utf8_samples = 0usize;
        for (position, sample) in samples.into_iter().enumerate() {
            if position == 0 && sample.starts_with(UTF8_BYTE_ORDER_MARK) {
                return Self::Utf8;
            }
            if !sample.is_ascii() {
                non_ascii_samples += 1;
                valid_utf8_samples += usize::from(std::str::from_utf8(sample).is_ok());
            }
        }
        // More than three quarters.
        if non_ascii_samples > 0 && valid_utf8_samples * 4 > non_ascii_samples * 3 { Self::Utf8 } else { Self::CodePage(code_page) }
    }

    /// [`TextEncoding::detect`] with the lines of a text file as samples.
    pub fn detect_in_lines(file_content: &[u8], code_page: CodePage) -> Self {
        Self::detect(file_content.split(|&byte| byte == b'\n'), code_page)
    }

    /// The encoding's usual name (`utf-8`, `windows-1254`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::CodePage(code_page) => code_page.label(),
        }
    }

    /// Decodes `bytes` (without a leading byte order mark); invalid sequences become U+FFFD.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes.strip_prefix(UTF8_BYTE_ORDER_MARK).unwrap_or(bytes)).into_owned(),
            Self::CodePage(code_page) => code_page.decode(bytes),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/code_page.rs"]
mod tests;
