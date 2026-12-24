//! The rules of shooting with a bow: how near the archer has to be and what keeps an arrow on the string
//! (`CPythonPlayer::__CanShot`, `__HasEnoughArrow`, `CInstanceBase::__GetBowRange`).
//!
//! Pure: what the character wears and where it stands comes in, the answer goes out. Walking up to the target and the
//! moment the arrow leaves the string are part of the fight ([`super::player_combat`]).

use super::player_combat::Opponent;

/// How far an archer aims, in centimetres to the rim of the target's body (`__GetBowRange`: 2500 - 100). The bow's
/// reach bonus is added as it is, one centimetre a point.
pub const BOW_RANGE: f32 = 2400.0;
/// How far the server lets an arrow fly, in centimetres to the middle of the target, and what a point of the bow's
/// reach bonus adds to that (`Archer::reaches` in `src/game/src/combat.rs`).
const SERVER_BOW_REACH: f32 = 2500.0;
const SERVER_BOW_REACH_PER_POINT: f32 = 100.0;

/// Why no arrow is shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotRefusal {
    /// Neither arrows nor a quiver are worn.
    NoArrows,
    /// The archer stands where nobody may fight.
    InSafeZone,
    /// The target stands where nobody may fight.
    TargetInSafeZone,
    /// The attack key is held and nobody is selected.
    NeedsTarget,
}

impl ShotRefusal {
    /// The interface text that tells the player (`SHOT_ERROR_TAIL_DICT` and `USE_SKILL_ERROR_TAIL_DICT` of
    /// `localeinfo.py`).
    pub fn text_key(self) -> &'static str {
        match self {
            Self::NoArrows => "CANNOT_SHOOT_EMPTY_ARROW",
            Self::InSafeZone => "CANNOT_SHOOT_SELF_IN_SAFE",
            Self::TargetInSafeZone => "CANNOT_SHOOT_DEST_IN_SAFE",
            Self::NeedsTarget => "CANNOT_SKILL_NEED_TARGET",
        }
    }
}

/// The played character as an archer: it holds a bow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcherSituation {
    /// The reach bonus of what it wears (`POINT_BOW_DISTANCE`).
    pub reach_bonus: i64,
    /// Arrows or a quiver are in their place.
    pub has_arrows: bool,
    pub is_in_safe_zone: bool,
    /// The one the character has selected, as long as it lives. The attack key shoots at it.
    pub selected: Option<Opponent>,
}

impl ArcherSituation {
    /// How near the middle of a target with this body has to be. A wide body is aimed at from further away, but
    /// never from where the server would drop the arrow.
    pub fn engage_distance(&self, body_radius: f32) -> f32 {
        let reach_bonus = self.reach_bonus as f32;
        (BOW_RANGE + reach_bonus + body_radius).min(SERVER_BOW_REACH + reach_bonus * SERVER_BOW_REACH_PER_POINT)
    }

    /// Whether an arrow can be shot at `target` at all, from near enough (`__CanShot`, in its order).
    pub fn check_shot(&self, target: &Opponent) -> Result<(), ShotRefusal> {
        if !self.has_arrows {
            Err(ShotRefusal::NoArrows)
        } else if self.is_in_safe_zone {
            Err(ShotRefusal::InSafeZone)
        } else if target.is_in_safe_zone {
            Err(ShotRefusal::TargetInSafeZone)
        } else {
            Ok(())
        }
    }
}

/// How long the same refusal is not told again, in seconds: a held button asks for a shot every frame.
const REFUSAL_REPEAT_SECONDS: f64 = 3.0;

/// Tells the player why no arrow flies, but not over and over.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RefusalTeller {
    /// The last refusal told and when, in seconds of the game clock.
    last_told: Option<(ShotRefusal, f64)>,
}

impl RefusalTeller {
    /// Whether `refusal`, which happened at `now`, is to be told.
    pub fn is_worth_telling(&mut self, refusal: ShotRefusal, now: f64) -> bool {
        let is_repetition = self.last_told.is_some_and(|(told, told_at)| told == refusal && now - told_at < REFUSAL_REPEAT_SECONDS);
        if !is_repetition {
            self.last_told = Some((refusal, now));
        }
        !is_repetition
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/archery.rs"]
mod tests;
