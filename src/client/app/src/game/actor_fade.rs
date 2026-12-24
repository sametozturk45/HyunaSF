//! How an actor comes into sight and leaves it: it grows solid where it appears and fades away where it was. Pure:
//! time in, opacity out.
//!
//! The old client's `CInstanceBase::Create` (`SetAlphaValue(0)`, `BlendAlphaValue(1, 0.5)`; worked out by
//! `CActorInstance::__BlendAlpha_Update`) and `CPythonCharacterManager::DeleteInstanceByFade`
//! (`CInstanceBase::DeleteBlendOut`, `UpdateDeleting`). Mounting and dismounting create the rider anew there, so the
//! rider and its animal appear together; a change of clothes or weapon does not (`CInstanceBase::ChangeArmor`).

/// How long an actor takes to become solid.
pub const APPEARING_SECONDS: f32 = 0.5;
/// How much of its opacity an actor that leaves loses in a second.
pub const LEAVING_OPACITY_PER_SECOND: f32 = 1.5;

/// Where an actor is between unseen and solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActorFade {
    Appearing { opacity: f32 },
    Solid,
    Leaving { opacity: f32 },
}

impl ActorFade {
    /// An actor that just came into sight: nothing of it is seen yet.
    pub fn appearing() -> Self {
        Self::Appearing { opacity: 0.0 }
    }

    /// An actor that just went away. It starts out solid, even if it was still appearing (`DeleteBlendOut`).
    pub fn leaving() -> Self {
        Self::Leaving { opacity: 1.0 }
    }

    /// `elapsed_seconds` later.
    pub fn advance(&mut self, elapsed_seconds: f32) {
        *self = match *self {
            Self::Appearing { opacity } => {
                let opacity = opacity + elapsed_seconds / APPEARING_SECONDS;
                if opacity < 1.0 { Self::Appearing { opacity } } else { Self::Solid }
            }
            Self::Solid => Self::Solid,
            Self::Leaving { opacity } => Self::Leaving { opacity: (opacity - elapsed_seconds * LEAVING_OPACITY_PER_SECOND).max(0.0) },
        };
    }

    /// 0: not to be seen, 1: solid.
    pub fn opacity(&self) -> f32 {
        match *self {
            Self::Appearing { opacity } | Self::Leaving { opacity } => opacity,
            Self::Solid => 1.0,
        }
    }

    /// Whether nothing is left of an actor that went away.
    pub fn is_gone(&self) -> bool {
        matches!(self, Self::Leaving { opacity } if *opacity <= 0.0)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/actor_fade.rs"]
mod tests;
