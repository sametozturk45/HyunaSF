//! The skill the played character is busy with: walking up to a target that is too far, then the skill's motion
//! and the moments at which it takes effect (`CPythonPlayer::__ReserveUseSkill` / `__ReserveProcess_ClickActor`,
//! `CInstanceBase::NEW_UseSkill`).
//!
//! Pure state: positions and the clock come in, decisions go out ([`SkillStep`]); the scene turns them into steps,
//! motions and packets. Whether a skill may be used at all is decided before ([`super::skill_use`]).

use glam::Vec2;

/// A skill whose target is too far: the character walks up to it and uses the skill when it is near enough.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReservedSkill {
    pub vnum: u32,
    pub target_vid: u32,
    /// How near the target has to be, in centimetres from middle to middle.
    pub range: f32,
}

/// A skill that begins now.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillCast {
    pub vnum: u32,
    /// Seconds the skill's motion lasts; 0 for a skill without a motion.
    pub duration_seconds: f32,
    /// Seconds into the motion at which the skill takes effect on those it reaches, in order.
    pub effect_times_seconds: Vec<f32>,
    /// The character can walk while the motion plays.
    pub allows_moving: bool,
}

/// The target of the reserved skill as the world has it now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReservedTarget {
    pub position: Vec2,
    /// It can still be the skill's target (in sight, and alive unless the skill is for corpses).
    pub is_valid: bool,
}

/// What the skill use looks like this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillSituation {
    pub position: Vec2,
    /// The target of the reserved skill; `None` when it is gone or nothing is reserved.
    pub reserved_target: Option<ReservedTarget>,
    /// The player gave another order (a step somewhere else): a reserved skill is given up.
    pub has_other_order: bool,
    /// The character is alive.
    pub can_act: bool,
}

/// What the skill use asks of the rest of the game this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkillStep {
    /// Walk here (toward the target of the reserved skill).
    pub walk_to: Option<Vec2>,
    /// The target of the reserved skill is near enough now: use the skill.
    pub ready_to_use: Option<u32>,
    /// A skill's motion is playing.
    pub is_casting: bool,
    /// The character stays where it is.
    pub holds_character: bool,
    /// How many of the cast's effect moments passed this frame.
    pub effect_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct RunningCast {
    cast: SkillCast,
    /// Seconds of the motion played so far.
    motion_seconds: f32,
    effects_passed: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerSkill {
    reserved: Option<ReservedSkill>,
    running: Option<RunningCast>,
}

impl PlayerSkill {
    /// Remembers a skill to use once its target is near enough; a skill reserved before is forgotten.
    pub fn reserve(&mut self, reserved: ReservedSkill) {
        self.reserved = Some(reserved);
    }

    pub fn reserved(&self) -> Option<ReservedSkill> {
        self.reserved
    }

    /// The reserved skill is given up (the player ordered something else, or the skill can not be used after all).
    pub fn cancel_reserved(&mut self) {
        self.reserved = None;
    }

    /// Starts `cast`; whatever was reserved is done with.
    pub fn begin(&mut self, cast: SkillCast) {
        self.reserved = None;
        self.running = Some(RunningCast { cast, motion_seconds: 0.0, effects_passed: 0 });
    }

    /// A skill's motion is playing (`IsUsingSkill`): no other skill starts meanwhile.
    pub fn is_casting(&self) -> bool {
        self.running.is_some()
    }

    /// The skill that is playing keeps the character where it stands.
    pub fn holds_character(&self) -> bool {
        self.running.as_ref().is_some_and(|running| !running.cast.allows_moving)
    }

    /// The vnum of the skill whose motion is playing.
    pub fn cast_vnum(&self) -> Option<u32> {
        self.running.as_ref().map(|running| running.cast.vnum)
    }

    /// Advances the skill use by `elapsed_seconds`.
    pub fn advance(&mut self, elapsed_seconds: f32, situation: &SkillSituation) -> SkillStep {
        if !situation.can_act {
            *self = Self::default();
            return SkillStep::default();
        }
        let mut step = SkillStep::default();
        if let Some(running) = &mut self.running {
            running.motion_seconds += elapsed_seconds.max(0.0);
            let passed = running.cast.effect_times_seconds.iter().filter(|time| **time <= running.motion_seconds).count();
            step.effect_count = passed.saturating_sub(running.effects_passed);
            running.effects_passed = passed;
            if running.motion_seconds >= running.cast.duration_seconds {
                self.running = None;
            } else {
                step.is_casting = true;
                step.holds_character = !running.cast.allows_moving;
            }
            return step;
        }
        let Some(reserved) = self.reserved else { return step };
        let target = situation.reserved_target.filter(|target| target.is_valid && !situation.has_other_order);
        match target {
            None => self.reserved = None,
            Some(target) if situation.position.distance(target.position) < reserved.range => step.ready_to_use = Some(reserved.vnum),
            Some(target) => step.walk_to = Some(target.position),
        }
        step
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/player_skill.rs"]
mod tests;
