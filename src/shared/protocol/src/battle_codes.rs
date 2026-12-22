//! Numbers of the fight both sides of the connection use and the generated constants do not have: the bits of the
//! flag in `GC_DAMAGE_INFO` and the kinds of `GC_CREATE_FLY` (original `DamageFlag` in `char.h`
//! and the `FLY_*` enum in `char.h`).
//!
//! This is a hand-written module next to the generated ones: the generator does not read these headers.

/// A plain hit. Set together with the critical and the penetrating bit, not with a dodge or a block.
pub const DAMAGE_FLAG_NORMAL: u8 = 1 << 0;
pub const DAMAGE_FLAG_POISON: u8 = 1 << 1;
/// The hit was dodged (only shots are); the damage is 0.
pub const DAMAGE_FLAG_DODGE: u8 = 1 << 2;
/// The hit was blocked (only melee hits are); the damage is 0.
pub const DAMAGE_FLAG_BLOCK: u8 = 1 << 3;
/// The hit went through the defense.
pub const DAMAGE_FLAG_PENETRATE: u8 = 1 << 4;
/// The hit did double damage.
pub const DAMAGE_FLAG_CRITICAL: u8 = 1 << 5;

/// A small blue light that flies to the one who gains spell points.
pub const FLY_SP_SMALL: u8 = 4;
/// A small red light that flies to the one who gains hit points.
pub const FLY_HP_SMALL: u8 = 15;
