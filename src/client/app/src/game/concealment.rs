//! Who hides from whom: the camouflage of a ninja, the protection after standing up again and the invisibility of a
//! game master. Pure: an actor and the one looking at it in, how much of it is seen out.
//!
//! The old client's `CInstanceBase::__Assassin_SetEunhyeongAffect`, the hiding in `SetAffectFlagContainer`
//! (`__ENABLE_STEALTH_FIX__`), `CanRenderActor`, `CanPickInstance` and `__MainCanSeeHiddenThing`.

use super::world_state::{Actor, ActorKind, affect_bit};

/// How long an actor takes to hide, and to be seen again.
pub const BLEND_SECONDS: f32 = 1.0;
/// How solid somebody hidden is to itself and to game masters.
pub const HALF_SEEN_OPACITY: f32 = 0.5;

/// Whose eyes an actor is seen with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Onlooker {
    /// The actor is the played character itself.
    pub is_oneself: bool,
    /// The played character is a game master, who sees what is hidden.
    pub is_game_master: bool,
}

/// How much of an actor its onlooker sees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Concealment {
    /// How solid the body becomes within [`BLEND_SECONDS`].
    pub opacity: f32,
    /// Whether the body is drawn at all; an invisible one is gone at once, without a blend.
    pub is_drawn: bool,
    /// The effects of its conditions and the glow of its weapon would give it away.
    pub hides_lasting_effects: bool,
    /// It has no name above its head and the pointer goes through it.
    pub hides_name: bool,
}

impl Concealment {
    /// An actor that does not hide.
    pub const NONE: Self = Self { opacity: 1.0, is_drawn: true, hides_lasting_effects: false, hides_name: false };

    /// What `onlooker` sees of `actor`. A wedding dress is never see-through.
    pub fn of(actor: &Actor, wears_wedding_dress: bool, onlooker: Onlooker) -> Self {
        let is_invisible = actor.has_affect(affect_bit::INVISIBLE);
        let is_camouflaged = actor.has_affect(affect_bit::CAMOUFLAGE) || actor.has_affect(affect_bit::REVIVE_PROTECTION);
        if actor.kind == ActorKind::Stone || !(is_invisible || is_camouflaged) {
            return Self::NONE;
        }
        let opacity = if onlooker.is_game_master {
            // An invisible one is half seen whatever it wears.
            if is_invisible || !wears_wedding_dress { HALF_SEEN_OPACITY } else { 1.0 }
        } else if !is_camouflaged || wears_wedding_dress {
            1.0
        } else if onlooker.is_oneself {
            HALF_SEEN_OPACITY
        } else {
            0.0
        };
        let is_hidden = !onlooker.is_game_master;
        Self { opacity, is_drawn: !(is_invisible && is_hidden), hides_lasting_effects: is_hidden, hides_name: is_hidden && actor.kind == ActorKind::Player }
    }

    /// Whether nothing of the body is to be seen in the end. What happens on it (the effects of its motions) is not
    /// shown either; somebody half seen keeps those.
    pub fn is_unseen(&self) -> bool {
        !self.is_drawn || self.opacity <= 0.0
    }
}

/// The opacity of a body on its way to what its [`Concealment`] asks for (`CActorInstance::BlendAlphaValue`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConcealmentBlend {
    opacity: f32,
    target: f32,
    change_per_second: f32,
}

impl ConcealmentBlend {
    /// A body that is as solid as `target` already: whoever comes into sight hidden is not seen for a moment first.
    pub fn settled(target: f32) -> Self {
        Self { opacity: target, target, change_per_second: 0.0 }
    }

    /// `elapsed_seconds` later, with the body asked to become as solid as `target`.
    pub fn advance(&mut self, target: f32, elapsed_seconds: f32) {
        if target != self.target {
            self.target = target;
            self.change_per_second = (target - self.opacity) / BLEND_SECONDS;
        }
        let change = self.change_per_second * elapsed_seconds;
        let is_there = change.abs() >= (self.target - self.opacity).abs();
        self.opacity = if is_there { self.target } else { self.opacity + change };
    }

    /// 0: not to be seen, 1: solid.
    pub fn opacity(&self) -> f32 {
        self.opacity
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/concealment.rs"]
mod tests;
