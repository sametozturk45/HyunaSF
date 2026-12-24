//! The effects that play once and are gone: what a hit or a potion shows on somebody, or the puff a pet appears in. This
//! module only knows which effect an occasion shows (one of the client's own table, [`CLIENT_EFFECTS`], or a file the
//! server names) and where it plays; the scene loads, advances and draws them.
//!
//! In the old client these are `CPythonNetworkStream::RecvSpecialEffect` (`GC_SPECIAL_EFFECT`, attached to the
//! actor), `RecvSpecificEffect` (`GC_SPECIFIC_EFFECT`) and `CInstanceBase::ProcessDamage` (the word "critical" above the head of who was hit).

use std::sync::Arc;

use hyunasf_assets::formats::effect::client_effect_table::CLIENT_EFFECTS;
use hyunasf_assets::formats::eter_pack_index::normalize_pack_path;
use hyunasf_client::events::SpecialEffectKind;
use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_BLOCK, DAMAGE_FLAG_CRITICAL, DAMAGE_FLAG_DODGE};

/// Where a passing effect plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectPlace {
    /// It hangs on this bone, or on the actor's own place when the name is empty, and follows the actor.
    OnActor { bone_name: &'static str },
    /// It stays where the top of the actor's head was when it began, turned to the camera of that moment.
    AboveHead,
}

/// An effect that is to begin on an actor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRequest {
    pub actor_vid: u32,
    pub place: EffectPlace,
    /// What the effect is called in the automated checks: its name in the client's table, or its file.
    pub name: Arc<str>,
    pub effect_file: Arc<str>,
}

impl EffectRequest {
    /// The effect the client's table has under `index_name`, on the bone it names there unless `place` says otherwise.
    fn named(actor_vid: u32, place: Option<EffectPlace>, index_name: &str) -> Option<Self> {
        let client_effect = CLIENT_EFFECTS.iter().find(|effect| effect.index_name == index_name)?;
        let place = place.unwrap_or(EffectPlace::OnActor { bone_name: client_effect.attach_bone });
        Some(Self { actor_vid, place, name: client_effect.index_name.into(), effect_file: client_effect.effect_file.into() })
    }

    /// What `GC_SPECIFIC_EFFECT` shows on the actor it names: the effect in this file, at the actor's feet
    /// (`EFFECT_TEMP` is registered without a bone). `None` when the packet names no file.
    pub fn of_effect_file(actor_vid: u32, effect_file: &str) -> Option<Self> {
        let effect_file: Arc<str> = normalize_pack_path(effect_file).into();
        (!effect_file.is_empty()).then(|| Self { actor_vid, place: EffectPlace::OnActor { bone_name: "" }, name: Arc::clone(&effect_file), effect_file })
    }

    /// What `GC_SPECIAL_EFFECT` shows on the actor it names.
    pub fn of_special_effect(actor_vid: u32, kind: SpecialEffectKind) -> Option<Self> {
        let index_name = match kind {
            SpecialEffectKind::HitPointsUp => "EFFECT_HPUP_RED",
            SpecialEffectKind::SpellPointsUp => "EFFECT_SPUP_BLUE",
            SpecialEffectKind::SpeedUp => "EFFECT_SPEEDUP_GREEN",
            SpecialEffectKind::DexterityUp => "EFFECT_DXUP_PURPLE",
            SpecialEffectKind::CriticalHit => "EFFECT_CRITICAL",
            SpecialEffectKind::PenetratingHit => "EFFECT_PENETRATE",
            SpecialEffectKind::AutomaticHitPointsUp => "EFFECT_AUTO_HPUP",
            SpecialEffectKind::AutomaticSpellPointsUp => "EFFECT_AUTO_SPUP",
        };
        Self::named(actor_vid, None, index_name)
    }

    /// What a hit shows beside its number. A dodged or blocked hit is never a critical one.
    pub fn of_damage(victim_vid: u32, flag: u8) -> Option<Self> {
        let was_avoided = flag & (DAMAGE_FLAG_DODGE | DAMAGE_FLAG_BLOCK) != 0;
        if was_avoided || flag & DAMAGE_FLAG_CRITICAL == 0 {
            return None;
        }
        Self::named(victim_vid, Some(EffectPlace::AboveHead), "EFFECT_DAMAGE_CRITICAL")
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/passing_effects.rs"]
mod tests;
