//! Game master levels (original `gm_new_get_level`, `EGMLevels`).

use hyunasf_protocol::generated::constants::{GM_GOD, GM_HIGH_WIZARD, GM_IMPLEMENTOR, GM_LOW_WIZARD, GM_PLAYER, GM_WIZARD};
use hyunasf_protocol::generated::tables::AdminInfo;

/// How much a character may do as game master. Ordered: a higher level may use everything a lower one may.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct GmLevel(pub u8);

impl GmLevel {
    pub const PLAYER: Self = Self(GM_PLAYER as u8);
    pub const LOW_WIZARD: Self = Self(GM_LOW_WIZARD as u8);
    #[allow(dead_code)] // the levels between are used by commands that are not ported yet
    pub const WIZARD: Self = Self(GM_WIZARD as u8);
    #[allow(dead_code)]
    pub const HIGH_WIZARD: Self = Self(GM_HIGH_WIZARD as u8);
    pub const GOD: Self = Self(GM_GOD as u8);
    pub const IMPLEMENTOR: Self = Self(GM_IMPLEMENTOR as u8);

    /// Original `IsGM`: anybody above a plain player.
    pub fn is_game_master(self) -> bool {
        self > Self::PLAYER
    }

    /// The level the game masters table grants this character: the entry is found by the character's name and
    /// only counts when it belongs to the account the character is played from (the original checked the
    /// contact address instead only when its host check was on, which is off here).
    pub fn of_character(admins: &[AdminInfo], character_name: &str, account_login: &str) -> Self {
        admins
            .iter()
            .find(|admin| admin.name.to_text_lossy() == character_name)
            .filter(|admin| admin.account.to_text_lossy() == account_login)
            .map_or(Self::PLAYER, |admin| Self(u8::try_from(admin.authority).unwrap_or(0).min(GM_IMPLEMENTOR as u8)))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/gm.rs"]
mod tests;
