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
/// The won in the purse (original `POINT_CHEQUE`, `ENABLE_CHEQUE_SYSTEM`).
pub const POINT_CHEQUE: usize = 145;
/// The gaya in the purse (original `POINT_GEM`, `__GEM_SYSTEM__`).
pub const POINT_GEM: usize = 182;
/// Potion pools: what is still to be healed; the client draws it as the pale part of the gauge.
pub const POINT_HP_RECOVERY: usize = 35;
pub const POINT_SP_RECOVERY: usize = 36;

/// Points that skill and potion effects add to (original `EPointTypes`).
pub const POINT_NONE: usize = 0;
pub const POINT_HP_REGEN: usize = 32;
pub const POINT_SP_REGEN: usize = 33;
pub const POINT_BOW_DISTANCE: usize = 34;
pub const POINT_POISON_PCT: usize = 37;
/// Chance (percent) that a plain hit stuns.
pub const POINT_STUN_PCT: usize = 38;
/// Chance (percent) that a plain hit slows.
pub const POINT_SLOW_PCT: usize = 39;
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
/// Percent of a plain hit that is stolen, one hit in ten.
pub const POINT_STEAL_HP: usize = 63;
pub const POINT_STEAL_SP: usize = 64;
/// Chance (percent) that a hit burns 50 spell points of another player.
pub const POINT_MANA_BURN_PCT: usize = 65;
pub const POINT_BLOCK: usize = 67;
pub const POINT_DODGE: usize = 68;
// Resistances (percent) against the kinds of weapons, the elements and magic.
pub const POINT_RESIST_SWORD: usize = 69;
pub const POINT_RESIST_TWOHAND: usize = 70;
pub const POINT_RESIST_DAGGER: usize = 71;
pub const POINT_RESIST_BELL: usize = 72;
pub const POINT_RESIST_FAN: usize = 73;
pub const POINT_RESIST_BOW: usize = 74;
pub const POINT_RESIST_FIRE: usize = 75;
pub const POINT_RESIST_ELEC: usize = 76;
pub const POINT_RESIST_MAGIC: usize = 77;
pub const POINT_RESIST_WIND: usize = 78;
pub const POINT_REFLECT_MELEE: usize = 79;
/// Taken off what poison takes from the character (thousandths of its maximum hit points).
pub const POINT_POISON_REDUCE: usize = 81;
pub const POINT_KILL_SP_RECOVER: usize = 82;
/// Kept and shown only: the original adds it up and never asks for it when a monster drops its items.
pub const POINT_ITEM_DROP_BONUS: usize = 85;
pub const POINT_KILL_HP_RECOVERY: usize = 87;
pub const POINT_IMMUNE_STUN: usize = 88;
pub const POINT_IMMUNE_SLOW: usize = 89;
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
/// The mount the character rides, as a mob number; 0 on foot (original `POINT_MOUNT`, see [`crate::mounts`]).
pub const POINT_MOUNT: usize = 109;
/// Percent added to the experience of a kill (original `POINT_MALL_EXPBONUS`).
pub const POINT_MALL_EXPBONUS: usize = 116;
/// Percent bonuses to the maxima (the special elixirs).
pub const POINT_MAX_HP_PCT: usize = 119;
pub const POINT_MAX_SP_PCT: usize = 120;
pub const POINT_SKILL_DAMAGE_BONUS: usize = 121;
pub const POINT_NORMAL_HIT_DAMAGE_BONUS: usize = 122;
/// Percent taken off the skill hits / the plain hits the character takes.
pub const POINT_SKILL_DEFEND_BONUS: usize = 123;
pub const POINT_NORMAL_HIT_DEFEND_BONUS: usize = 124;
/// Percent added to magic hits, and to melee and magic hits alike.
pub const POINT_MAGIC_ATT_BONUS_PER: usize = 131;
pub const POINT_MELEE_MAGIC_ATT_BONUS_PER: usize = 132;
pub const POINT_RESIST_ICE: usize = 133;
pub const POINT_RESIST_EARTH: usize = 134;
pub const POINT_RESIST_DARK: usize = 135;
/// Taken off the critical / penetrating chance of an attacker.
pub const POINT_RESIST_CRITICAL: usize = 136;
pub const POINT_RESIST_PENETRATE: usize = 137;
/// The same as [`POINT_POISON_REDUCE`] for bleeding.
pub const POINT_BLEEDING_REDUCE: usize = 138;
pub const POINT_BLEEDING_PCT: usize = 139;
pub const POINT_RESIST_CLAW: usize = 142;
/// Taken off a victim's resistance against magic.
pub const POINT_RESIST_MAGIC_REDUCTION: usize = 144;
/// Percent taken off every attack on the character.
pub const POINT_RESIST_HUMAN: usize = 147;
// Power (percent) against the monsters of an element.
pub const POINT_ENCHANT_ELECT: usize = 148;
pub const POINT_ENCHANT_FIRE: usize = 149;
pub const POINT_ENCHANT_ICE: usize = 150;
pub const POINT_ENCHANT_WIND: usize = 151;
pub const POINT_ENCHANT_EARTH: usize = 152;
pub const POINT_ENCHANT_DARK: usize = 153;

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
pub const BONUS_ONLY_POINTS: [usize; 15] = [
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
    POINT_HIT_SP_RECOVERY,
    POINT_MANASHIELD,
];

/// Points of the fight only worn items add to (the attack bonuses and what stands against hits). They are used
/// by the damage formulas and shown by the client as they are.
pub const ITEM_FIGHT_POINTS: [usize; 47] = [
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
    POINT_STUN_PCT,
    POINT_SLOW_PCT,
    POINT_BLEEDING_PCT,
    POINT_STEAL_HP,
    POINT_STEAL_SP,
    POINT_RESIST_SWORD,
    POINT_RESIST_TWOHAND,
    POINT_RESIST_DAGGER,
    POINT_RESIST_BELL,
    POINT_RESIST_FAN,
    POINT_RESIST_BOW,
    POINT_RESIST_FIRE,
    POINT_RESIST_ELEC,
    POINT_RESIST_MAGIC,
    POINT_RESIST_WIND,
    POINT_RESIST_ICE,
    POINT_RESIST_EARTH,
    POINT_RESIST_DARK,
    POINT_RESIST_CRITICAL,
    POINT_RESIST_PENETRATE,
    POINT_RESIST_CLAW,
    POINT_RESIST_MAGIC_REDUCTION,
    POINT_RESIST_HUMAN,
    POINT_MAGIC_ATT_BONUS_PER,
    POINT_MELEE_MAGIC_ATT_BONUS_PER,
    POINT_ENCHANT_ELECT,
    POINT_ENCHANT_FIRE,
    POINT_ENCHANT_ICE,
    POINT_ENCHANT_WIND,
    POINT_ENCHANT_EARTH,
    POINT_ENCHANT_DARK,
    POINT_IMMUNE_STUN,
];

/// Points only worn items add to and that do nothing on the server: the SungMa will and the precision wait for the
/// Yohara maps that ask for them (AR6 of `docs/plans/apply-random.md`), burning mana for fights between players
/// (monsters have none), what helps against poison, bleeding and slowness for something that gives them to a player, and the drop bonus does nothing in the original either. Kept and shown as they are.
pub const ITEM_HELD_POINTS: [usize; 10] = [POINT_POISON_REDUCE, POINT_BLEEDING_REDUCE, POINT_IMMUNE_SLOW, POINT_MANA_BURN_PCT, POINT_ITEM_DROP_BONUS, POINT_SUNGMA_STR, POINT_SUNGMA_HP, POINT_SUNGMA_MOVE, POINT_SUNGMA_IMMUNE, POINT_HIT_PCT];

/// The percent bonuses to the maxima. Shown as they are; what they are worth is part of `POINT_MAX_HP` / `POINT_MAX_SP`.
pub const MAXIMUM_PERCENT_POINTS: [usize; 2] = [POINT_MAX_HP_PCT, POINT_MAX_SP_PCT];

/// Points of the mounts: which one is ridden and the experience many of them add. Shown as they are.
pub const MOUNT_POINTS: [usize; 2] = [POINT_MOUNT, POINT_MALL_EXPBONUS];

#[cfg(test)]
#[path = "../../../tests/unit/game/point_types.rs"]
mod tests;
