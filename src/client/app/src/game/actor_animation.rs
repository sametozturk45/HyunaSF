//! Which motion an actor plays, and the pose that gives. An actor stands or moves in a loop; an attack, a flinch,
//! an emotion or a death plays once on top of that, and when a one-shot motion is over the loop takes the body back. Every
//! change of motion is blended in from the pose the body had, so nothing snaps (the old client:
//! `CGraphicThingInstance::InterceptOnceMotion` / `PushLoopMotion` with a blend time).
//!
//! The animator decides from [`ActorSignals`] (what the world state knows about the actor) and asks its caller
//! for the clip of the motion it wants ([`MotionRequest`]); it never loads anything itself, so it is tested
//! without packs.

use std::sync::Arc;

use hyunasf_assets::formats::granny::model::{BoneTransform, Skeleton};

use hyunasf_assets::formats::motion::motion_names::MotionName;

use super::world_state::{AttackCue, AttackMotion, EmotionCue};
use crate::animated_model::{AnimationClip, AnimationPlayback, PlaybackMode, blended_local_transforms};

/// Seconds a new motion takes to take the body over from the pose it had (the client blends attacks and loops
/// in over 0.1 seconds).
pub const MOTION_BLEND_SECONDS: f32 = 0.1;

/// What the animator needs to know about its actor this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorSignals {
    pub is_moving: bool,
    /// Playing speed of the moving motion (1 at the normal moving speed).
    pub moving_pace: f32,
    pub is_dead: bool,
    /// The latest attack the actor started.
    pub attack: Option<AttackCue>,
    /// Playing speed of attacks (1 at the normal attack speed).
    pub attack_pace: f32,
    /// Number of hits the actor has taken; a change makes it flinch.
    pub hit_sequence: u32,
    /// The latest emotion the actor started to show.
    pub emotion: Option<EmotionCue>,
}

/// A motion the animator wants to start; its caller answers with the clip (or `None` when the actor has none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionRequest {
    Wait,
    Moving,
    /// An attack and a number that picks one of several variants.
    Attack {
        motion: AttackMotion,
        variant: u32,
    },
    Damage,
    Dead,
    /// The motion of an emotion, by its motion number.
    Emotion {
        motion_name: MotionName,
    },
}

impl MotionRequest {
    fn kind(self) -> MotionKind {
        match self {
            Self::Wait => MotionKind::Wait,
            Self::Moving => MotionKind::Moving,
            Self::Attack { .. } => MotionKind::Attack,
            Self::Damage => MotionKind::Damage,
            Self::Dead => MotionKind::Dead,
            Self::Emotion { .. } => MotionKind::Emotion,
        }
    }
}

/// What the body is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionKind {
    Wait,
    Moving,
    Attack,
    Damage,
    Dead,
    Emotion,
}

impl MotionKind {
    /// Loops repeat until something else happens; the others play once.
    fn playback_mode(self) -> PlaybackMode {
        match self {
            Self::Wait | Self::Moving => PlaybackMode::Looping,
            Self::Attack | Self::Damage | Self::Dead | Self::Emotion => PlaybackMode::Once,
        }
    }
}

/// The pose a new motion is blended in from, and how long the blend has run.
struct BlendSource {
    local_transforms: Vec<BoneTransform>,
    elapsed_seconds: f32,
}

#[derive(Default)]
pub struct ActorAnimator {
    /// `None` until a first motion could be started (the body keeps its bind pose).
    playback: Option<AnimationPlayback>,
    kind: Option<MotionKind>,
    /// The attack and the hit the animator has already reacted to.
    seen_attack_sequence: Option<u32>,
    seen_hit_sequence: u32,
    seen_emotion_sequence: Option<u32>,
    blend_source: Option<BlendSource>,
    /// The pose handed out last, kept to blend the next motion in from.
    current_local_transforms: Vec<BoneTransform>,
}

impl ActorAnimator {
    /// An animator for an actor that was seen with these signals: attacks, hits and emotions that happened before
    /// are not played again (a body is built anew when the actor changes clothes).
    pub fn new(signals: &ActorSignals) -> Self {
        Self { seen_attack_sequence: signals.attack.map(|cue| cue.sequence), seen_hit_sequence: signals.hit_sequence, seen_emotion_sequence: signals.emotion.map(|cue| cue.sequence), ..Self::default() }
    }

    pub fn kind(&self) -> Option<MotionKind> {
        self.kind
    }

    /// A motion that plays once and is not over yet: an attack, a flinch or an emotion.
    fn is_busy(&self) -> bool {
        matches!(self.kind, Some(MotionKind::Attack | MotionKind::Damage | MotionKind::Emotion)) && self.playback.as_ref().is_some_and(|playback| !playback.is_finished())
    }

    /// The actor is in the middle of an emotion.
    pub fn is_showing_emotion(&self) -> bool {
        self.kind == Some(MotionKind::Emotion) && self.is_busy()
    }

    /// The motion to start now, if the one playing should not simply go on. In order: the dead lie down and stay
    /// down; a new attack starts at once; a hit makes a body flinch unless it is in the middle of a swing; a new
    /// emotion starts unless a swing is playing (it is lost then); a running one-shot motion finishes, except
    /// that an emotion gives way to walking; otherwise the body stands or moves.
    fn choose(&mut self, signals: &ActorSignals) -> Option<MotionRequest> {
        let new_attack = signals.attack.filter(|cue| Some(cue.sequence) != self.seen_attack_sequence);
        let was_hit = std::mem::replace(&mut self.seen_hit_sequence, signals.hit_sequence) != signals.hit_sequence;
        let new_emotion = signals.emotion.filter(|cue| Some(cue.sequence) != self.seen_emotion_sequence);
        self.seen_attack_sequence = signals.attack.map(|cue| cue.sequence);
        self.seen_emotion_sequence = signals.emotion.map(|cue| cue.sequence);
        if signals.is_dead {
            return (self.kind != Some(MotionKind::Dead)).then_some(MotionRequest::Dead);
        }
        if let Some(cue) = new_attack {
            return Some(MotionRequest::Attack { motion: cue.motion, variant: cue.sequence });
        }
        let is_busy = self.is_busy();
        let is_swinging = is_busy && self.kind == Some(MotionKind::Attack);
        if was_hit && !is_swinging {
            return Some(MotionRequest::Damage);
        }
        if let Some(cue) = new_emotion.filter(|_| !is_swinging) {
            return Some(MotionRequest::Emotion { motion_name: cue.motion_name });
        }
        if is_busy && !(self.kind == Some(MotionKind::Emotion) && signals.is_moving) {
            return None;
        }
        let base = if signals.is_moving { MotionRequest::Moving } else { MotionRequest::Wait };
        (self.kind != Some(base.kind())).then_some(base)
    }

    /// Advances the actor's motion by `elapsed_seconds`, starting another one when the signals ask for it.
    /// `clip_for` hands out the clip of a motion; without one an attack or a flinch is skipped, and a body that
    /// should stand, move or lie dead keeps the pose it has.
    pub fn update(&mut self, signals: &ActorSignals, elapsed_seconds: f32, mut clip_for: impl FnMut(MotionRequest) -> Option<Arc<AnimationClip>>) {
        if let Some(blend_source) = &mut self.blend_source {
            blend_source.elapsed_seconds += elapsed_seconds.max(0.0);
        }
        let started = self.choose(signals).is_some_and(|request| {
            let kind = request.kind();
            match clip_for(request) {
                Some(clip) => {
                    // Swings follow the attack speed; a skill's motion always plays at its own pace
                    // (`NEW_UseSkill` starts it with the speed ratio 1).
                    let speed = match request {
                        MotionRequest::Attack { motion: AttackMotion::Skill(_), .. } => 1.0,
                        MotionRequest::Attack { .. } => signals.attack_pace,
                        _ => 1.0,
                    };
                    self.playback = Some(AnimationPlayback::new(clip, kind.playback_mode()).with_speed(speed));
                    self.blend_source = (!self.current_local_transforms.is_empty()).then(|| BlendSource { local_transforms: self.current_local_transforms.clone(), elapsed_seconds: 0.0 });
                    self.kind = Some(kind);
                    true
                }
                // A one-shot motion the actor does not have is not played: what runs goes on.
                None if matches!(kind, MotionKind::Attack | MotionKind::Damage | MotionKind::Emotion) => false,
                // Remembered as the state anyway, so the missing clip is not asked for every frame.
                None => {
                    self.kind = Some(kind);
                    false
                }
            }
        });
        if started || self.kind == Some(MotionKind::Dead) && self.playback.as_ref().is_some_and(|playback| playback.mode() == PlaybackMode::Looping) {
            // A fresh motion starts at its beginning; a dead body without a death motion freezes where it is.
            return;
        }
        if let Some(playback) = &mut self.playback {
            let pace = if self.kind == Some(MotionKind::Moving) { signals.moving_pace } else { 1.0 };
            playback.advance(elapsed_seconds * pace);
        }
    }

    /// The pose of the motion at its current time, blended in from the previous motion while the blend lasts.
    /// `None` while no motion plays.
    pub fn local_transforms(&mut self, skeleton: &Skeleton) -> Option<&[BoneTransform]> {
        let sampled = self.playback.as_ref()?.sample(skeleton);
        self.current_local_transforms = match self.blend_source.take_if(|blend_source| blend_source.elapsed_seconds >= MOTION_BLEND_SECONDS) {
            // The blend is over.
            Some(_) => sampled,
            None => match &self.blend_source {
                Some(blend_source) => blended_local_transforms(&blend_source.local_transforms, &sampled, blend_source.elapsed_seconds / MOTION_BLEND_SECONDS),
                None => sampled,
            },
        };
        Some(&self.current_local_transforms)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/actor_animation.rs"]
mod tests;
