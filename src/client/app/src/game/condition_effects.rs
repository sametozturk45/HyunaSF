//! The effects that show what condition somebody is in, for as long as it lasts: the aura of a skill that is switched
//! on (the enchanted blade, the strong body...) and the mark of a game master. This module only knows which effects
//! belong to which conditions; the scene loads, advances and draws them.
//!
//! In the old client this is `CInstanceBase::__SetAffect`, which attaches the effect `EFFECT_AFFECT + bit`. The files
//! and the bones they hang on are the client's own ([`CLIENT_EFFECTS`]), found by the name the client gives the effect.

use hyunasf_assets::formats::effect::client_effect_table::{CLIENT_EFFECTS, ClientEffect};

use super::world_state::affect_bit;

/// When a condition shows its effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShownWhen {
    Always,
    /// Only on somebody who is on the way (`CInstanceBase::StartWalking`, `EndWalking`).
    Moving,
    /// With a two-handed weapon in the hands ...
    HoldingTwoHanded,
    /// ... and with anything else (`__Warrior_SetGeomgyeongAffect`).
    NotHoldingTwoHanded,
}

/// The effect of a condition: the condition's bit number ([`affect_bit`]), the effect's name in the client's effect
/// table, and when it is shown.
struct ConditionEffect(u32, &'static str, ShownWhen);

/// The conditions that show an effect. The bit numbers are `CInstanceBase::AFFECT_*`; those that belong to a skill are
/// listed with it in [`super::skill_book`]. The conditions of the helper (buffi) are left out: the server has none. So
/// is the harm somebody suffers (poison, fire, slowness, stun, bleeding), which waits for a decision of the user.
const CONDITION_EFFECTS: [ConditionEffect; 20] = [
    ConditionEffect(affect_bit::GAME_MASTER, "EFFECT_AFFECT + AFFECT_YMIR", ShownWhen::Always),
    // The aura of the sword wraps the weapon: it has a shape for swords and one for the long weapons.
    ConditionEffect(15, "EFFECT_WEAPON + 1", ShownWhen::NotHoldingTwoHanded),
    ConditionEffect(15, "EFFECT_WEAPON + 2", ShownWhen::HoldingTwoHanded),
    ConditionEffect(16, "EFFECT_AFFECT + AFFECT_CHEONGEUN", ShownWhen::Always),
    ConditionEffect(17, "EFFECT_AFFECT + AFFECT_GYEONGGONG", ShownWhen::Moving),
    ConditionEffect(18, "EFFECT_AFFECT + AFFECT_EUNHYEONG", ShownWhen::Always),
    ConditionEffect(19, "EFFECT_AFFECT + AFFECT_GWIGEOM", ShownWhen::Always),
    ConditionEffect(20, "EFFECT_AFFECT + AFFECT_GONGPO", ShownWhen::Always),
    ConditionEffect(21, "EFFECT_AFFECT + AFFECT_JUMAGAP", ShownWhen::Always),
    ConditionEffect(22, "EFFECT_AFFECT + AFFECT_HOSIN", ShownWhen::Always),
    ConditionEffect(23, "EFFECT_AFFECT + AFFECT_BOHO", ShownWhen::Always),
    ConditionEffect(24, "EFFECT_AFFECT + AFFECT_KWAESOK", ShownWhen::Moving),
    ConditionEffect(25, "EFFECT_AFFECT + AFFECT_HEUKSIN", ShownWhen::Always),
    ConditionEffect(26, "EFFECT_AFFECT + AFFECT_MUYEONG", ShownWhen::Always),
    ConditionEffect(29, "EFFECT_AFFECT + AFFECT_GICHEON", ShownWhen::Always),
    ConditionEffect(30, "EFFECT_AFFECT + AFFECT_JEUNGRYEOK", ShownWhen::Always),
    ConditionEffect(32, "EFFECT_AFFECT + AFFECT_PABEOP", ShownWhen::Always),
    ConditionEffect(33, "EFFECT_AFFECT + AFFECT_FALLEN_CHEONGEUN", ShownWhen::Always),
    ConditionEffect(47, "EFFECT_AFFECT + AFFECT_RED_POSSESSION", ShownWhen::Always),
    ConditionEffect(48, "EFFECT_AFFECT + AFFECT_BLUE_POSSESSION", ShownWhen::Always),
];

/// The effects to show on somebody. `has_affect` says whether the one with a bit number is on it.
pub fn effects_of_conditions(has_affect: impl Fn(u32) -> bool, is_moving: bool, holds_two_handed: bool) -> impl Iterator<Item = &'static ClientEffect> {
    CONDITION_EFFECTS
        .iter()
        .filter(move |ConditionEffect(affect_bit, _, shown_when)| {
            has_affect(*affect_bit)
                && match shown_when {
                    ShownWhen::Always => true,
                    ShownWhen::Moving => is_moving,
                    ShownWhen::HoldingTwoHanded => holds_two_handed,
                    ShownWhen::NotHoldingTwoHanded => !holds_two_handed,
                }
        })
        .filter_map(|ConditionEffect(_, name, _)| CLIENT_EFFECTS.iter().find(|effect| effect.index_name == *name))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/condition_effects.rs"]
mod tests;
