//! Converts legacy C++ identifiers (Hungarian notation, `S`/`T` struct prefixes,
//! direction suffixes like `GC`) into descriptive Rust names.

use regex::Regex;
use std::sync::LazyLock;

/// Hungarian type prefixes seen in the legacy headers (`dwVnum`, `szName`, `aiApplyOn`, ...).
/// Longer prefixes first so `dw` wins over `d`, `sz` over `s`, and so on.
static HUNGARIAN_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:asz|adw|ai|ab|aw|al|af|as|dw|sz|str|by|ll|b|w|l|i|f|n|p|a|c|u|d|s|k)([A-Z0-9_].*)$").unwrap()
});

static LOWER_TO_UPPER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([a-z])([A-Z])").unwrap());
static ACRONYM_BOUNDARY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Z]+)([A-Z][a-z])").unwrap());

const RUST_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct", "super",
    "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn",
];

/// `HPPercent` -> `hp_percent`, `IsOpen` -> `is_open`, `my_name` stays.
pub fn to_snake_case(identifier: &str) -> String {
    let separated = ACRONYM_BOUNDARY.replace_all(identifier, "${1}_${2}");
    let separated = LOWER_TO_UPPER.replace_all(&separated, "${1}_${2}");
    separated.to_lowercase()
}

/// `PlayerTable` -> itself; `packet_add_char` -> `PacketAddChar`.
pub fn to_pascal_case(identifier: &str) -> String {
    identifier
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Derives the Rust field name. Falls back to the plain snake_case C name when
/// stripping the prefix would leave nothing sensible.
pub fn derive_field_name(c_name: &str) -> String {
    let without_member_prefix = c_name.strip_prefix("m_").unwrap_or(c_name);
    let stripped = HUNGARIAN_PREFIX
        .captures(without_member_prefix)
        .map(|captures| captures[1].to_string())
        .unwrap_or_else(|| without_member_prefix.to_string());
    let snake = to_snake_case(stripped.trim_start_matches('_'));
    sanitize_identifier(&snake)
}

/// `type` is by far the most common clash; it becomes `kind`. Other keywords get a suffix.
pub fn sanitize_identifier(identifier: &str) -> String {
    if identifier == "type" {
        return "kind".to_string();
    }
    if RUST_KEYWORDS.contains(&identifier) {
        return format!("{identifier}_value");
    }
    if identifier.chars().next().is_some_and(|first| first.is_ascii_digit()) {
        return format!("field_{identifier}");
    }
    identifier.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ModuleKind {
    Tables,
    GameToDb,
    DbToGame,
    ClientToGame,
    GameToClient,
    GameToGame,
    CommonPackets,
}

impl ModuleKind {
    pub const ALL: [ModuleKind; 7] = [
        Self::Tables,
        Self::GameToDb,
        Self::DbToGame,
        Self::ClientToGame,
        Self::GameToClient,
        Self::GameToGame,
        Self::CommonPackets,
    ];

    pub fn module_name(self) -> &'static str {
        match self {
            Self::Tables => "tables",
            Self::GameToDb => "game_to_db",
            Self::DbToGame => "db_to_game",
            Self::ClientToGame => "client_to_game",
            Self::GameToClient => "game_to_client",
            Self::GameToGame => "game_to_game",
            Self::CommonPackets => "common_packets",
        }
    }

    pub fn from_direction_code(code: &str) -> Option<Self> {
        match code {
            "GD" => Some(Self::GameToDb),
            "DG" => Some(Self::DbToGame),
            "CG" => Some(Self::ClientToGame),
            "GC" => Some(Self::GameToClient),
            "GG" => Some(Self::GameToGame),
            _ => None,
        }
    }
}

static DIRECTIONAL_PACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Packet(GD|DG|CG|GC|GG)(.+)$").unwrap());

/// Maps a C++ struct tag to `(module, Rust type name)`.
///
/// * `SPacketGCCharacterAdd` -> `(GameToClient, CharacterAdd)`
/// * `SPlayerTable`          -> `(Tables, PlayerTable)`
/// * `packet_add_char`       -> `(CommonPackets, AddChar)`
pub fn derive_type_placement(tag_name: &str) -> (ModuleKind, String) {
    let is_legacy_lowercase = tag_name.starts_with("packet_");
    let without_struct_prefix = if is_legacy_lowercase {
        tag_name.to_string()
    } else {
        strip_struct_prefix(tag_name)
    };

    if let Some(captures) = DIRECTIONAL_PACKET.captures(&without_struct_prefix) {
        let module = ModuleKind::from_direction_code(&captures[1]).expect("regex only matches known codes");
        return (module, to_pascal_case(&captures[2]));
    }
    if is_legacy_lowercase {
        return (ModuleKind::CommonPackets, to_pascal_case(&tag_name["packet_".len()..]));
    }
    if let Some(rest) = without_struct_prefix.strip_prefix("Packet")
        && !rest.is_empty()
    {
        return (ModuleKind::CommonPackets, to_pascal_case(rest));
    }
    (ModuleKind::Tables, to_pascal_case(&without_struct_prefix))
}

/// Removes the leading `S`/`T` marker (`SPlayerTable`) but not real words (`Skill...`).
fn strip_struct_prefix(tag_name: &str) -> String {
    let mut characters = tag_name.chars();
    match (characters.next(), characters.next()) {
        (Some('S' | 'T'), Some(second)) if second.is_ascii_uppercase() => tag_name[1..].to_string(),
        _ => tag_name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_hungarian_prefixes() {
        assert_eq!(derive_field_name("dwVnum"), "vnum");
        assert_eq!(derive_field_name("szName"), "name");
        assert_eq!(derive_field_name("aiApplyOn"), "apply_on");
        assert_eq!(derive_field_name("bHeader"), "header");
        assert_eq!(derive_field_name("wHPPercent"), "hp_percent");
        assert_eq!(derive_field_name("lMapIndex"), "map_index");
        assert_eq!(derive_field_name("m_pStream"), "stream");
        assert_eq!(derive_field_name("kMaterials"), "materials");
        // digits stay attached to the acronym they belong to
        assert_eq!(derive_field_name("wP2PPort"), "p2p_port");
    }

    #[test]
    fn keeps_names_without_prefix() {
        assert_eq!(derive_field_name("x"), "x");
        assert_eq!(derive_field_name("count"), "count");
        // lower-case second letter means it is a real word, not a Hungarian prefix
        assert_eq!(derive_field_name("bonus"), "bonus");
        assert_eq!(derive_field_name("price"), "price");
    }

    #[test]
    fn handles_keywords() {
        assert_eq!(derive_field_name("bType"), "kind");
        assert_eq!(derive_field_name("type"), "kind");
        assert_eq!(derive_field_name("dwMove"), "move_value");
    }

    #[test]
    fn places_types_by_direction() {
        assert_eq!(derive_type_placement("SPacketGCCharacterAdd"), (ModuleKind::GameToClient, "CharacterAdd".into()));
        assert_eq!(derive_type_placement("SPacketGDLogin"), (ModuleKind::GameToDb, "Login".into()));
        assert_eq!(derive_type_placement("SPlayerTable"), (ModuleKind::Tables, "PlayerTable".into()));
        assert_eq!(derive_type_placement("packet_add_char"), (ModuleKind::CommonPackets, "AddChar".into()));
        assert_eq!(derive_type_placement("SkillTable"), (ModuleKind::Tables, "SkillTable".into()));
    }
}
