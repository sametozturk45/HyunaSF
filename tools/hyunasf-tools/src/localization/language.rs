//! The languages the client ships (`locale/<code>/` in the packs).

use std::fmt;
use std::str::FromStr;

use serde::{Serialize, Serializer};

use crate::formats::code_page::CodePage;

/// One client language. The discriminant is the language's position in [`LanguageCode::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LanguageCode {
    Tr,
    En,
    De,
    Fr,
    Es,
    It,
    Pt,
    Br,
    Nl,
    Dk,
    Pl,
    Cz,
    Hu,
    Ro,
    Ru,
    Gr,
    Ae,
}

impl LanguageCode {
    /// Every language: Turkish and English first (the ones this project works in), then the Western European
    /// languages, the Central European ones, and the languages with their own script.
    pub const ALL: [Self; 17] = [
        Self::Tr,
        Self::En,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::It,
        Self::Pt,
        Self::Br,
        Self::Nl,
        Self::Dk,
        Self::Pl,
        Self::Cz,
        Self::Hu,
        Self::Ro,
        Self::Ru,
        Self::Gr,
        Self::Ae,
    ];

    /// The language every other one falls back to.
    pub const FALLBACK: Self = Self::En;

    /// Position in [`LanguageCode::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The client's two letter code, which is also the directory name under `locale/`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::It => "it",
            Self::Pt => "pt",
            Self::Br => "br",
            Self::Nl => "nl",
            Self::Dk => "dk",
            Self::Pl => "pl",
            Self::Cz => "cz",
            Self::Hu => "hu",
            Self::Ro => "ro",
            Self::Ru => "ru",
            Self::Gr => "gr",
            Self::Ae => "ae",
        }
    }

    /// Parses a code (case insensitive, surrounding spaces ignored).
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        Self::ALL.into_iter().find(|language| language.code().eq_ignore_ascii_case(code))
    }

    /// The language's name in Turkish (for the user interface).
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Tr => "Türkçe",
            Self::En => "İngilizce",
            Self::De => "Almanca",
            Self::Fr => "Fransızca",
            Self::Es => "İspanyolca",
            Self::It => "İtalyanca",
            Self::Pt => "Portekizce",
            Self::Br => "Portekizce (Brezilya)",
            Self::Nl => "Felemenkçe",
            Self::Dk => "Danca",
            Self::Pl => "Lehçe",
            Self::Cz => "Çekçe",
            Self::Hu => "Macarca",
            Self::Ro => "Rumence",
            Self::Ru => "Rusça",
            Self::Gr => "Yunanca",
            Self::Ae => "Arapça",
        }
    }

    /// The language's name in the language itself.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Tr => "Türkçe",
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::It => "Italiano",
            Self::Pt => "Português",
            Self::Br => "Português (Brasil)",
            Self::Nl => "Nederlands",
            Self::Dk => "Dansk",
            Self::Pl => "Polski",
            Self::Cz => "Čeština",
            Self::Hu => "Magyar",
            Self::Ro => "Română",
            Self::Ru => "Русский",
            Self::Gr => "Ελληνικά",
            Self::Ae => "العربية",
        }
    }

    /// The code page the client stores this language's text in.
    pub fn code_page(self) -> CodePage {
        CodePage::for_language_code(self.code())
    }
}

impl fmt::Display for LanguageCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

/// The error of parsing an unknown language code; it carries the rejected text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLanguageCode(pub String);

impl fmt::Display for UnknownLanguageCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known: Vec<&str> = LanguageCode::ALL.iter().map(|language| language.code()).collect();
        write!(formatter, "bilinmeyen dil kodu '{}' (beklenen: {})", self.0, known.join(", "))
    }
}

impl std::error::Error for UnknownLanguageCode {}

impl FromStr for LanguageCode {
    type Err = UnknownLanguageCode;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        Self::from_code(code).ok_or_else(|| UnknownLanguageCode(code.to_string()))
    }
}

/// A language is written as its code (`"tr"`).
impl Serialize for LanguageCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_language_once_in_index_order() {
        for (position, language) in LanguageCode::ALL.into_iter().enumerate() {
            assert_eq!(language.index(), position);
        }
        assert_eq!(&LanguageCode::ALL[..2], [LanguageCode::Tr, LanguageCode::En]);
        let mut codes: Vec<&str> = LanguageCode::ALL.iter().map(|language| language.code()).collect();
        codes.sort_unstable();
        assert_eq!(codes, ["ae", "br", "cz", "de", "dk", "en", "es", "fr", "gr", "hu", "it", "nl", "pl", "pt", "ro", "ru", "tr"]);
    }

    #[test]
    fn codes_round_trip() {
        for language in LanguageCode::ALL {
            assert_eq!(LanguageCode::from_code(language.code()), Some(language));
            assert_eq!(language.code().parse::<LanguageCode>(), Ok(language));
            assert_eq!(language.to_string(), language.code());
        }
        assert_eq!(LanguageCode::from_code(" TR "), Some(LanguageCode::Tr));
        assert_eq!(LanguageCode::from_code("xx"), None);
        assert!("xx".parse::<LanguageCode>().unwrap_err().to_string().contains("'xx'"));
    }

    #[test]
    fn names_are_present_and_code_pages_follow_the_language() {
        for language in LanguageCode::ALL {
            assert!(!language.display_name().is_empty() && !language.native_name().is_empty());
        }
        assert_eq!((LanguageCode::Tr.display_name(), LanguageCode::En.display_name(), LanguageCode::De.display_name()), ("Türkçe", "İngilizce", "Almanca"));
        assert_eq!((LanguageCode::De.native_name(), LanguageCode::Ru.native_name()), ("Deutsch", "Русский"));
        assert_eq!((LanguageCode::Tr.code_page(), LanguageCode::Ru.code_page(), LanguageCode::Br.code_page()), (CodePage::Windows1254, CodePage::Windows1251, CodePage::Windows1252));
    }

    #[test]
    fn a_language_serializes_as_its_code() {
        assert_eq!(serde_json::to_string(&LanguageCode::Tr).unwrap(), "\"tr\"");
    }
}
