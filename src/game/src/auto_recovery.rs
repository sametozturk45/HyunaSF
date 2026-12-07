//! The sun and moon elixirs (original `ITEM_AUTO_HP_RECOVERY_*` / `ITEM_AUTO_SP_RECOVERY_*`, `CHARACTER::
//! AutoRecoveryItemProcess`): an elixir is switched on by using it and then fills the hit points (sun) or the
//! spell points (moon) of the character by itself, out of its own store, whenever they are low. When the store is
//! empty the elixir is gone.
//!
//! This module holds the pure rules; the character applies them (effect list, item sockets, recovery pools).

/// The kind of effect an active elixir shows in the effect list (original `AFFECT_AUTO_HP_RECOVERY` / `_SP_`).
pub const AFFECT_AUTO_HP_RECOVERY: u32 = 534;
pub const AFFECT_AUTO_SP_RECOVERY: u32 = 535;
/// A duration that never runs out (original `INFINITE_AFFECT_DURATION`).
pub const INFINITE_AFFECT_DURATION: i32 = 0x1FFF_FFFF;
/// What the elixir keeps in its sockets (original: 0 = switched on, 1 = amount used, 2 = whole amount).
pub const SOCKET_ACTIVE: usize = 0;
pub const SOCKET_USED: usize = 1;
pub const SOCKET_FULL: usize = 2;
/// The value the effect carries (original `AddAffect(type, bonus, 4, ...)`): the percent a special elixir adds to the
/// maximum.
pub const SPECIAL_BONUS_PERCENT: i32 = 4;

/// Which pool an elixir fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoRecoveryKind {
    HitPoints,
    SpellPoints,
}

impl AutoRecoveryKind {
    pub const ALL: [AutoRecoveryKind; 2] = [AutoRecoveryKind::HitPoints, AutoRecoveryKind::SpellPoints];

    /// The kind of the effect in the effect list.
    pub fn affect_kind(self) -> u32 {
        match self {
            Self::HitPoints => AFFECT_AUTO_HP_RECOVERY,
            Self::SpellPoints => AFFECT_AUTO_SP_RECOVERY,
        }
    }
}

/// What an item is when it is an elixir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoRecoveryItem {
    pub kind: AutoRecoveryKind,
    /// The "E" elixirs also raise the maximum by a few percent while they are on.
    pub special: bool,
}

/// The elixir an item vnum stands for. The first numbers are the ones of the original server; the 3903x / 3904x
/// ones are the older small / medium / large elixirs of this item table, which the original left unusable.
pub fn auto_recovery_item(vnum: u32) -> Option<AutoRecoveryItem> {
    use AutoRecoveryKind::{HitPoints, SpellPoints};
    let (kind, special) = match vnum {
        72726 => (HitPoints, true),
        72723..=72725 | 76021 | 76022 | 79012 | 39037..=39039 => (HitPoints, false),
        72730 => (SpellPoints, true),
        72727..=72729 | 76004 | 76005 | 79013 | 39040..=39042 => (SpellPoints, false),
        _ => return None,
    };
    Some(AutoRecoveryItem { kind, special })
}

/// What one refill takes out of an elixir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refill {
    /// Points that go to the recovery pool.
    pub amount: i64,
    /// What the elixir has used in total after this.
    pub used_after: i32,
    /// Nothing is left: the elixir is gone.
    pub used_up: bool,
}

/// How much the elixir gives when `missing` points are wanted (original `AutoRecoveryItemProcess`): all of it when
/// the store holds more, otherwise what is left, and the elixir is used up.
pub fn refill(used: i32, full: i32, missing: i64) -> Option<Refill> {
    if missing <= 0 {
        return None;
    }
    let available = i64::from(full) - i64::from(used);
    if available > missing {
        Some(Refill { amount: missing, used_after: (i64::from(used) + missing) as i32, used_up: false })
    } else {
        Some(Refill { amount: available.max(0), used_after: full, used_up: true })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/auto_recovery.rs"]
mod tests;
