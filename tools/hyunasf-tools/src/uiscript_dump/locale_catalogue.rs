//! Which locale keys exist, where, and which `uiScriptLocale` names are paths or code (counterpart of
//! `LocaleCatalogue` in `tools/client-ui/dump-uiscript.py`).
//!
//! Mirrors what the client's `root/uiscriptlocale.py` and `root/localeinfo.py` do at import time: load
//! `locale/<xx>/locale_interface.txt` (resp. `locale_game.txt`) plus the `_ex` overlays, compute the path constants
//! from the locale folder, and alias some interface names to `localeInfo` keys.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::json_text::JsonValue;

/// The two locale modules.
pub const LOCALE_MODULES: [&str; 2] = ["uiScriptLocale", "localeInfo"];

/// (pack path template, module whose keys the file provides), in load order.
pub const LOCALE_FILES: [(&str, &str); 7] = [
    ("locale/{locale}/locale_interface.txt", "uiScriptLocale"),
    ("locale/common/locale_interface_ex.txt", "uiScriptLocale"),
    ("locale/{locale}/locale_interface_ex.txt", "uiScriptLocale"),
    ("locale/{locale}/locale_interface_maliml.txt", "uiScriptLocale"),
    ("locale/{locale}/locale_game.txt", "localeInfo"),
    ("locale/common/locale_game_ex.txt", "localeInfo"),
    ("locale/{locale}/locale_game_ex.txt", "localeInfo"),
];

/// Module -> its own Python source in the packs.
pub const MODULE_SOURCES: [(&str, &str); 2] = [("uiScriptLocale", "uiscriptlocale.py"), ("localeInfo", "localeinfo.py")];

/// Where a key comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStatus {
    /// In a locale file.
    Found { file: String },
    /// A `uiScriptLocale` name that is `localeInfo.<alias_of>`, found in `file`.
    Alias { file: String, alias_of: String },
    /// An alias whose target is missing too.
    MissingAlias { alias_of: String },
    /// Set by the module's own code only.
    Code { file: String },
    Missing,
}

impl KeyStatus {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Found { .. } => "found",
            Self::Alias { .. } => "alias",
            Self::MissingAlias { .. } | Self::Missing => "missing",
            Self::Code { .. } => "code",
        }
    }

    pub fn alias_of(&self) -> Option<&str> {
        match self {
            Self::Alias { alias_of, .. } | Self::MissingAlias { alias_of } => Some(alias_of),
            _ => None,
        }
    }

    /// The status fields of a document's `locale_keys` entry (`status`, then `file` / `alias_of`).
    pub fn json_fields(&self) -> Vec<(String, JsonValue)> {
        let mut fields = vec![("status".to_string(), JsonValue::text(self.name()))];
        match self {
            Self::Found { file } | Self::Code { file } => fields.push(("file".to_string(), JsonValue::text(file))),
            Self::Alias { file, alias_of } => {
                fields.push(("file".to_string(), JsonValue::text(file)));
                fields.push(("alias_of".to_string(), JsonValue::text(alias_of)));
            }
            Self::MissingAlias { alias_of } => fields.push(("alias_of".to_string(), JsonValue::text(alias_of))),
            Self::Missing => {}
        }
        fields
    }
}

#[derive(Debug, Default)]
pub struct LocaleCatalogue {
    pub locale_name: String,
    pub locale_path: String,
    /// Module -> key -> first file that defines it.
    key_sources: HashMap<String, HashMap<String, String>>,
    pub loaded_files: Vec<String>,
    pub missing_files: Vec<String>,
    aliases: HashMap<String, String>,
    functions: HashMap<String, HashSet<String>>,
    code_names: HashMap<String, HashSet<String>>,
    pub path_constants: BTreeMap<String, String>,
}

impl LocaleCatalogue {
    pub fn new(locale_name: &str, use_common_locale_folder: bool) -> Self {
        let locale_path = format!("locale/{locale_name}");
        let path_constants = build_path_constants(locale_name, &locale_path, use_common_locale_folder);
        Self { locale_name: locale_name.to_string(), locale_path, path_constants, ..Self::default() }
    }

    /// Registers the keys of one `key<TAB>text` file (bytes; keys are ASCII, read as Latin-1).
    pub fn add_locale_file(&mut self, pack_path: &str, module: &str, content: &[u8]) {
        self.loaded_files.push(pack_path.to_string());
        let sources = self.key_sources.entry(module.to_string()).or_default();
        for line in content.split(|byte| *byte == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let mut tokens = line.split(|byte| *byte == b'\t');
            let key = tokens.next().unwrap_or_default();
            if tokens.next().is_some() && !key.is_empty() {
                let key: String = key.iter().map(|byte| char::from(*byte)).collect();
                sources.entry(key).or_insert_with(|| pack_path.to_string());
            }
        }
    }

    /// Finds the aliases, functions and code-defined names of a locale module's own source.
    pub fn add_module_source(&mut self, module: &str, source_text: &str) {
        static FUNCTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[ \t]*def[ \t]+(\w+)").expect("valid pattern"));
        static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[ \t]*(\w+)[ \t]*=[^=]").expect("valid pattern"));
        static ALIAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(\w+)[ \t]*=[ \t]*localeInfo\.(\w+)[ \t]*$").expect("valid pattern"));
        let functions = self.functions.entry(module.to_string()).or_default();
        functions.extend(FUNCTION.captures_iter(source_text).map(|captures| captures[1].to_string()));
        let code_names = self.code_names.entry(module.to_string()).or_default();
        code_names.extend(ASSIGNMENT.captures_iter(source_text).map(|captures| captures[1].to_string()));
        if module == "uiScriptLocale" {
            for captures in ALIAS.captures_iter(source_text) {
                self.aliases.insert(captures[1].to_string(), captures[2].to_string());
            }
        }
    }

    pub fn path_constant(&self, module: &str, attribute: &str) -> Option<&str> {
        if module == "uiScriptLocale" { self.path_constants.get(attribute).map(String::as_str) } else { None }
    }

    fn key_source(&self, module: &str, key: &str) -> Option<&String> {
        self.key_sources.get(module).and_then(|sources| sources.get(key))
    }

    pub fn is_function(&self, module: &str, attribute: &str) -> bool {
        self.functions.get(module).is_some_and(|functions| functions.contains(attribute)) && self.key_source(module, attribute).is_none()
    }

    pub fn key_status(&self, module: &str, key: &str) -> KeyStatus {
        if let Some(source) = self.key_source(module, key) {
            return KeyStatus::Found { file: source.clone() };
        }
        if module == "uiScriptLocale"
            && let Some(target) = self.aliases.get(key)
        {
            let alias_of = format!("localeInfo.{target}");
            return match self.key_source("localeInfo", target) {
                Some(file) => KeyStatus::Alias { file: file.clone(), alias_of },
                None => KeyStatus::MissingAlias { alias_of },
            };
        }
        if self.code_names.get(module).is_some_and(|names| names.contains(key)) {
            let file = MODULE_SOURCES.iter().find(|(name, _)| *name == module).map_or("", |(_, file)| file);
            return KeyStatus::Code { file: file.to_string() };
        }
        KeyStatus::Missing
    }
}

/// The strings `uiscriptlocale.py` builds from `app.GetLocalePath()`.
fn build_path_constants(locale_name: &str, base: &str, use_common_locale_folder: bool) -> BTreeMap<String, String> {
    let shared_folder = use_common_locale_folder && locale_name != "ae";
    let mut constants = BTreeMap::new();
    let mut add = |name: &str, value: String| {
        constants.insert(name.to_string(), value);
    };
    add("LOCALE_UISCRIPT_PATH", if shared_folder { "locale/common/ui/".to_string() } else { format!("{base}/ui/") });
    add("GUILD_PATH", if shared_folder { "locale/common/ui/guild/".to_string() } else { format!("{base}/ui/guild/") });
    add("LOGIN_PATH", format!("{base}/ui/login/"));
    add("EMPIRE_PATH", format!("{base}/ui/empire/"));
    add("SELECT_PATH", format!("{base}/ui/select/"));
    add("WINDOWS_PATH", format!("{base}/ui/windows/"));
    add("MAPNAME_PATH", format!("{base}/ui/mapname/"));
    add("LOCALE_INTERFACE_FILE_NAME", format!("{base}/locale_interface.txt"));
    add("name", base.to_string());
    for job in ["warrior", "assassin", "sura", "shaman", "wolfman"] {
        add(&format!("JOBDESC_{}_PATH", job.to_uppercase()), format!("{base}/jobdesc_{job}.txt"));
    }
    for empire in ["a", "b", "c"] {
        add(&format!("EMPIREDESC_{}", empire.to_uppercase()), format!("{base}/empiredesc_{empire}.txt"));
    }
    constants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_status() {
        let mut catalogue = LocaleCatalogue::new("tr", false);
        catalogue.add_locale_file("locale/tr/locale_interface.txt", "uiScriptLocale", b"ACCEPT\tTamam\r\nBAD LINE\r\n");
        catalogue.add_locale_file("locale/tr/locale_game.txt", "localeInfo", b"WIKI_SHOP\tD\xfckkan\r\n");
        catalogue.add_module_source("uiScriptLocale", "OPTION_SHADOW = \"SHADOW\"\nWIKI_SHOP = localeInfo.WIKI_SHOP\n");
        catalogue.add_module_source("localeInfo", "def NumberToMoneyString(number):\n\treturn str(number)\n");
        assert_eq!(catalogue.key_status("uiScriptLocale", "ACCEPT").name(), "found");
        assert_eq!(catalogue.key_status("uiScriptLocale", "WIKI_SHOP"), KeyStatus::Alias { file: "locale/tr/locale_game.txt".to_string(), alias_of: "localeInfo.WIKI_SHOP".to_string() });
        assert_eq!(catalogue.key_status("uiScriptLocale", "OPTION_SHADOW").name(), "code");
        assert_eq!(catalogue.key_status("uiScriptLocale", "NOPE").name(), "missing");
        assert!(catalogue.is_function("localeInfo", "NumberToMoneyString"));
        assert_eq!(catalogue.path_constants["LOCALE_UISCRIPT_PATH"], "locale/tr/ui/");
        assert_eq!(LocaleCatalogue::new("tr", true).path_constants["LOCALE_UISCRIPT_PATH"], "locale/common/ui/");
    }
}
