//! Indices of the point array the client receives in `GC_CHARACTER_POINTS` (original `EPointTypes`, `char.h`).
//!
//! Only the leading, unconditional block of the original enum is listed; the later values sit behind `#ifdef`s
//! and are added together with the feature that needs them.

pub const POINT_LEVEL: usize = 1;
pub const POINT_EXP: usize = 3;
pub const POINT_NEXT_EXP: usize = 4;
pub const POINT_HP: usize = 5;
pub const POINT_MAX_HP: usize = 6;
pub const POINT_SP: usize = 7;
pub const POINT_MAX_SP: usize = 8;
pub const POINT_STAMINA: usize = 9;
pub const POINT_MAX_STAMINA: usize = 10;
pub const POINT_GOLD: usize = 11;
pub const POINT_ST: usize = 12;
pub const POINT_HT: usize = 13;
pub const POINT_DX: usize = 14;
pub const POINT_IQ: usize = 15;
pub const POINT_DEF_GRADE: usize = 16;
pub const POINT_ATT_SPEED: usize = 17;
pub const POINT_ATT_GRADE: usize = 18;
pub const POINT_MOV_SPEED: usize = 19;
pub const POINT_CLIENT_DEF_GRADE: usize = 20;
pub const POINT_CASTING_SPEED: usize = 21;
pub const POINT_MAGIC_ATT_GRADE: usize = 22;
pub const POINT_MAGIC_DEF_GRADE: usize = 23;
pub const POINT_LEVEL_STEP: usize = 25;
pub const POINT_STAT: usize = 26;
pub const POINT_SUB_SKILL: usize = 27;
pub const POINT_SKILL: usize = 28;
pub const POINT_WEAPON_MIN: usize = 29;
pub const POINT_WEAPON_MAX: usize = 30;
pub const POINT_PLAYTIME: usize = 31;
/// Potion pools: what is still to be healed; the client draws it as the pale part of the gauge.
pub const POINT_HP_RECOVERY: usize = 35;
pub const POINT_SP_RECOVERY: usize = 36;

/// Points that skill and potion effects add to (original `EPointTypes`).
pub const POINT_NONE: usize = 0;
pub const POINT_HP_REGEN: usize = 32;
pub const POINT_SP_REGEN: usize = 33;
pub const POINT_BOW_DISTANCE: usize = 34;
pub const POINT_POISON_PCT: usize = 37;
pub const POINT_CRITICAL_PCT: usize = 40;
/// Chance (percent) that a hit ignores the victim's defense.
pub const POINT_PENETRATE_PCT: usize = 41;
// Attack bonuses (percent) against the races of the monsters, and against every monster.
pub const POINT_ATTBONUS_HUMAN: usize = 43;
pub const POINT_ATTBONUS_ANIMAL: usize = 44;
pub const POINT_ATTBONUS_ORC: usize = 45;
pub const POINT_ATTBONUS_MILGYO: usize = 46;
pub const POINT_ATTBONUS_UNDEAD: usize = 47;
pub const POINT_ATTBONUS_DEVIL: usize = 48;
pub const POINT_ATTBONUS_INSECT: usize = 49;
pub const POINT_ATTBONUS_DESERT: usize = 52;
pub const POINT_ATTBONUS_MONSTER: usize = 53;
pub const POINT_BLOCK: usize = 67;
pub const POINT_DODGE: usize = 68;
pub const POINT_RESIST_BOW: usize = 74;
pub const POINT_REFLECT_MELEE: usize = 79;
pub const POINT_KILL_SP_RECOVER: usize = 82;
pub const POINT_KILL_HP_RECOVERY: usize = 87;
pub const POINT_ATT_BONUS: usize = 93;
pub const POINT_DEF_BONUS: usize = 94;
pub const POINT_ATT_GRADE_BONUS: usize = 95;
pub const POINT_DEF_GRADE_BONUS: usize = 96;
pub const POINT_MAGIC_ATT_GRADE_BONUS: usize = 97;
pub const POINT_MAGIC_DEF_GRADE_BONUS: usize = 98;
pub const POINT_RESIST_NORMAL_DAMAGE: usize = 99;
pub const POINT_HIT_HP_RECOVERY: usize = 100;
pub const POINT_HIT_SP_RECOVERY: usize = 101;
pub const POINT_MANASHIELD: usize = 102;
/// Percent bonuses to the maxima (the special elixirs).
pub const POINT_MAX_HP_PCT: usize = 119;
pub const POINT_MAX_SP_PCT: usize = 120;
pub const POINT_SKILL_DAMAGE_BONUS: usize = 121;
pub const POINT_NORMAL_HIT_DAMAGE_BONUS: usize = 122;
/// Percent taken off the skill hits / the plain hits the character takes.
pub const POINT_SKILL_DEFEND_BONUS: usize = 123;
pub const POINT_NORMAL_HIT_DEFEND_BONUS: usize = 124;
pub const POINT_BLEEDING_PCT: usize = 139;

// Points of the apply types this project adds (`hyunasf_protocol::apply_types`; `docs/plans/apply-random.md`). The
// original list ends at 182 (`POINT_GEM`); Owsap's numbers for these (beyond 400) do not fit the 255 points of
// `GC_CHARACTER_POINTS`, so they take the first free numbers after the original list (assumption, 2026-12-21; the
// client reads them at these numbers).
/// Percent added to hits on a metin stone (Owsap `POINT_ATTBONUS_STONE`).
pub const POINT_ATTBONUS_STONE: usize = 183;
/// SungMa will (Owsap `POINT_SUNGMA_*`): kept and shown; the Yohara maps that ask for it come with AR6.
pub const POINT_SUNGMA_STR: usize = 184;
pub const POINT_SUNGMA_HP: usize = 185;
pub const POINT_SUNGMA_MOVE: usize = 186;
pub const POINT_SUNGMA_IMMUNE: usize = 187;
/// Precision (Owsap `POINT_HIT_PCT`): see [`crate::combat::precision_miss_percent`].
pub const POINT_HIT_PCT: usize = 188;

/// The point a name of the skill table (`szPointOn`) stands for (original `kPointOnTypes`). `None` for an unknown
/// name; `NONE` and the empty name are [`POINT_NONE`].
pub fn point_by_skill_name(name: &str) -> Option<usize> {
    Some(match name.to_ascii_uppercase().as_str() {
        "" | "NONE" => POINT_NONE,
        "MAX_HP" => POINT_MAX_HP,
        "MAX_SP" => POINT_MAX_SP,
        "HP_REGEN" => POINT_HP_REGEN,
        "SP_REGEN" => POINT_SP_REGEN,
        "BLOCK" => POINT_BLOCK,
        "HP" => POINT_HP,
        "SP" => POINT_SP,
        "ATT_GRADE" => POINT_ATT_GRADE_BONUS,
        "DEF_GRADE" => POINT_DEF_GRADE_BONUS,
        "MAGIC_ATT_GRADE" => POINT_MAGIC_ATT_GRADE_BONUS,
        "MAGIC_DEF_GRADE" => POINT_MAGIC_DEF_GRADE_BONUS,
        "BOW_DISTANCE" => POINT_BOW_DISTANCE,
        "MOV_SPEED" => POINT_MOV_SPEED,
        "ATT_SPEED" => POINT_ATT_SPEED,
        "POISON_PCT" => POINT_POISON_PCT,
        "RESIST_RANGE" => POINT_RESIST_BOW,
        "CASTING_SPEED" => POINT_CASTING_SPEED,
        "REFLECT_MELEE" => POINT_REFLECT_MELEE,
        "ATT_BONUS" => POINT_ATT_BONUS,
        "DEF_BONUS" => POINT_DEF_BONUS,
        "RESIST_NORMAL" => POINT_RESIST_NORMAL_DAMAGE,
        "DODGE" => POINT_DODGE,
        "KILL_HP_RECOVER" => POINT_KILL_HP_RECOVERY,
        "KILL_SP_RECOVER" => POINT_KILL_SP_RECOVER,
        "HIT_HP_RECOVER" => POINT_HIT_HP_RECOVERY,
        "HIT_SP_RECOVER" => POINT_HIT_SP_RECOVERY,
        "CRITICAL" => POINT_CRITICAL_PCT,
        "MANASHIELD" => POINT_MANASHIELD,
        "SKILL_DAMAGE_BONUS" => POINT_SKILL_DAMAGE_BONUS,
        "NORMAL_HIT_DAMAGE_BONUS" => POINT_NORMAL_HIT_DAMAGE_BONUS,
        "BLEEDING_PCT" => POINT_BLEEDING_PCT,
        _ => return None,
    })
}

/// Points a buff only adds to: the client shows the sum as it is (resistances, chances, recoveries). The ones
/// that change the fight on the server are used by the damage formulas; the others are shown only.
pub const BONUS_ONLY_POINTS: [usize; 14] = [
    POINT_HP_REGEN,
    POINT_SP_REGEN,
    POINT_POISON_PCT,
    POINT_CRITICAL_PCT,
    POINT_BLOCK,
    POINT_DODGE,
    POINT_REFLECT_MELEE,
    POINT_KILL_SP_RECOVER,
    POINT_KILL_HP_RECOVERY,
    POINT_ATT_BONUS,
    POINT_DEF_BONUS,
    POINT_RESIST_NORMAL_DAMAGE,
    POINT_HIT_HP_RECOVERY,
    POINT_MANASHIELD,
];

/// Points of the fight only worn items add to (the attack bonuses and what stands against hits). They are used
/// by the damage formulas and shown by the client as they are.
pub const ITEM_FIGHT_POINTS: [usize; 15] = [
    POINT_PENETRATE_PCT,
    POINT_ATTBONUS_HUMAN,
    POINT_ATTBONUS_ANIMAL,
    POINT_ATTBONUS_ORC,
    POINT_ATTBONUS_MILGYO,
    POINT_ATTBONUS_UNDEAD,
    POINT_ATTBONUS_DEVIL,
    POINT_ATTBONUS_INSECT,
    POINT_ATTBONUS_DESERT,
    POINT_ATTBONUS_MONSTER,
    POINT_SKILL_DAMAGE_BONUS,
    POINT_NORMAL_HIT_DAMAGE_BONUS,
    POINT_SKILL_DEFEND_BONUS,
    POINT_NORMAL_HIT_DEFEND_BONUS,
    POINT_ATTBONUS_STONE,
];

/// Points only worn items add to and that do nothing on the server yet: the SungMa will and the precision wait for
/// the Yohara maps that ask for them (AR6 of `docs/plans/apply-random.md`). Kept and shown as they are.
pub const ITEM_HELD_POINTS: [usize; 5] = [POINT_SUNGMA_STR, POINT_SUNGMA_HP, POINT_SUNGMA_MOVE, POINT_SUNGMA_IMMUNE, POINT_HIT_PCT];

#[cfg(test)]
#[path = "../../../tests/unit/game/point_types.rs"]
mod tests;
