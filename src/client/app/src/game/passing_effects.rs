//! The effects that play once and are gone: what a hit or a potion shows on somebody. This module only knows which
//! effect of the client's own table ([`CLIENT_EFFECTS`]) an occasion shows and where it plays; the scene loads,
//! advances and draws them.
//!
//! In the old client these are `CPythonNetworkStream::RecvSpecialEffect` (`GC_SPECIAL_EFFECT`, attached to the
//! actor) and `CInstanceBase::ProcessDamage` (the word "critical" above the head of who was hit).

use hyunasf_assets::formats::effect::client_effect_table::{CLIENT_EFFECTS, ClientEffect};
use hyunasf_client::events::SpecialEffectKind;
use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_BLOCK, DAMAGE_FLAG_CRITICAL, DAMAGE_FLAG_DODGE};

/// Where a passing effect plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectPlace {
    /// It hangs on the bone the effect table names, and follows the actor.
    OnActor,
    /// It stays where the top of the actor's head was when it began, turned to the camera of that moment.
    AboveHead,
}

/// An effect that is to begin on an actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectRequest {
    pub actor_vid: u32,
    pub place: EffectPlace,
    /// The effect as the client registers it.
    pub client_effect: &'static ClientEffect,
}

impl EffectRequest {
    fn named(actor_vid: u32, place: EffectPlace, index_name: &str) -> Option<Self> {
        let client_effect = CLIENT_EFFECTS.iter().find(|effect| effect.index_name == index_name)?;
        Some(Self { actor_vid, place, client_effect })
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
        Self::named(actor_vid, EffectPlace::OnActor, index_name)
    }

    /// What a hit shows beside its number. A dodged or blocked hit is never a critical one.
    pub fn of_damage(victim_vid: u32, flag: u8) -> Option<Self> {
        let was_avoided = flag & (DAMAGE_FLAG_DODGE | DAMAGE_FLAG_BLOCK) != 0;
        if was_avoided || flag & DAMAGE_FLAG_CRITICAL == 0 {
            return None;
        }
        Self::named(victim_vid, EffectPlace::AboveHead, "EFFECT_DAMAGE_CRITICAL")
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/passing_effects.rs"]
mod tests;
