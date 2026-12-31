//! The keys and mouse buttons the game answers to while it is played, in words, for the wiki window
//! ([`super::screens::wiki_screen`]).
//!
//! The list only describes; what a key does is decided in `game_client`. Whoever changes a key there changes it here.

/// One thing the player can do and what does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub keys: &'static str,
    /// What happens, starting with a small letter; the wiki window shows it [`capitalized`].
    pub action: &'static str,
}

const fn shortcut(keys: &'static str, action: &'static str) -> Shortcut {
    Shortcut { keys, action }
}

/// The shortcuts in the order they are shown.
pub const SHORTCUTS: [Shortcut; 16] = [
    shortcut("W/A/S/D ya da sol tık", "yürü"),
    shortcut("canavara sol tık (basılı tut) ya da Boşluk", "saldır"),
    shortcut("eşyaya sol tık ya da Z", "yerden al"),
    shortcut("Esc", "hedefi bırak"),
    shortcut("sağ / orta tuş sürükle", "kamera"),
    shortcut("tekerlek", "yakınlaş"),
    shortcut("I", "envanter"),
    shortcut("K", "özel envanter"),
    shortcut("O", "ejderha taşları (Ctrl + O: etkinleştir)"),
    shortcut("U", "gardırop"),
    shortcut("C", "karakter"),
    shortcut("M", "harita"),
    shortcut("1-4 / F1-F4", "hızlı erişim"),
    shortcut("F6", "tema"),
    shortcut("Ctrl + / - / 0", "arayüz ölçeği"),
    shortcut("Enter", "sohbet"),
];

/// `text` with a capital first letter, as Turkish writes it (`i` becomes `İ`).
pub fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some('i') => format!("İ{}", characters.as_str()),
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/shortcuts.rs"]
mod tests;
