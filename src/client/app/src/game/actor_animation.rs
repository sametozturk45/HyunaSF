//! Which motion an actor plays, and the pose that gives. An actor stands or moves in a loop; an attack, a flinch,
//! an emotion or a death plays once on top of that, and when a one-shot motion is over the loop takes the body back. Every
//! change of motion is blended in while the motion before it goes on, so nothing snaps (the old client:
//! `CActorInstance::InterceptOnceMotion` / `PushLoopMotion` with a blend time). A standing body starts another turn of
//! standing before the last one is over, each time with a variant picked at random.
//!
//! The animator decides from [`ActorSignals`] (what the world state knows about the actor) and asks its caller
//! for the clip of the motion it wants ([`MotionRequest`]); it never loads anything itself, so it is tested
//! without packs.

use std::sync::Arc;

use hyunasf_assets::formats::granny::model::{BoneTransform, Skeleton};

use hyunasf_assets::formats::motion::motion_names::MotionName;

use super::particle_effect::EffectRandom;
use super::world_state::{AttackCue, AttackMotion, EmotionCue};
use crate::animated_model::{AnimationClip, AnimationPlayback, PlaybackMode, blended_local_transforms};
use crate::motion_loop::MotionLoop;

/// Seconds a motion takes to take the body over from the one before it: attacks, hits, deaths, and standing again
/// after one of them ...
const MOTION_BLEND_SECONDS: f32 = 0.1;
/// ... setting off and stopping (`CActorInstance::Move`, `Stop`) ...
const MOVEMENT_BLEND_SECONDS: f32 = 0.15;
/// ... and one turn of standing after another (`CActorInstance::CurrentMotionProcess`). The next turn begins this
/// long before the last one ends.
const WAIT_TURN_BLEND_SECONDS: f32 = 0.5;
/// The rolls that pick a variant.
const VARIANT_ROLL_COUNT: usize = 100;

/// What the animator needs to know about its actor this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ActorSignals {
    pub is_moving: bool,
    /// It walks instead of running when it moves.
    pub walks: bool,
    /// Playing speed of the moving motion (1 at the normal moving speed).
    pub moving_pace: f32,
    pub is_dead: bool,
    /// The latest attack the actor started.
    pub attack: Option<AttackCue>,
    /// Playing speed of attacks (1 at the normal attack speed).
    pub attack_pace: f32,
    /// Number of hits the actor has taken; a change makes it flinch.
    pub hit_sequence: u32,
    /// A hit makes it flinch even on its way: the played character. Everybody else runs on.
    pub flinches_while_moving: bool,
    /// Where the random choice between variants of a motion starts from; the same for a rider and its mount.
    pub variant_seed: u32,
    /// The latest emotion the actor started to show.
    pub emotion: Option<EmotionCue>,
}

/// A motion the animator wants to start; its caller answers with the clip (or `None` when the actor has none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionRequest {
    Wait,
    /// Running.
    Moving,
    /// Moving at a walk.
    Walking,
    /// An attack and a number that picks one of several variants.
    Attack {
        motion: AttackMotion,
        variant: u32,
        /// How often to go through the motion's repeated part; 0 leaves it to the motion.
        pass_count: u8,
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
            Self::Moving | Self::Walking => MotionKind::Moving,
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

/// What a new motion takes the body over from.
enum BlendOrigin {
    /// The motion before it, which goes on at this pace meanwhile.
    Motion { playback: AnimationPlayback, pace: f32 },
    /// A pose half way between two motions: a blend that was interrupted.
    Pose(Vec<BoneTransform>),
}

struct BlendSource {
    origin: BlendOrigin,
    elapsed_seconds: f32,
    duration_seconds: f32,
}

impl BlendSource {
    fn is_over(&self) -> bool {
        self.elapsed_seconds >= self.duration_seconds
    }

    fn advance(&mut self, elapsed_seconds: f32) {
        self.elapsed_seconds += elapsed_seconds.max(0.0);
        if let BlendOrigin::Motion { playback, pace } = &mut self.origin {
            playback.advance(elapsed_seconds * *pace);
        }
    }

    /// The new motion's share of the pose: it comes in slowly and settles slowly (Granny's ease in and out).
    fn share(&self) -> f32 {
        let progress = (self.elapsed_seconds / self.duration_seconds).clamp(0.0, 1.0);
        progress * progress * (3.0 - 2.0 * progress)
    }
}

/// What plays for a [`MotionRequest`].
#[derive(Debug, Clone)]
pub struct RequestedMotion {
    pub clip: Arc<AnimationClip>,
    /// The part of the clip a motion played once goes through several times.
    pub motion_loop: MotionLoop,
}

/// The part of an attack's motion that one update played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackProgress {
    pub request: MotionRequest,
    motion_loop: MotionLoop,
    /// Seconds since the motion began, every pass through its repeated part counted; what happens at the very beginning belongs to the update that starts it.
    from_seconds: f32,
    to_seconds: f32,
}

impl AttackProgress {
    /// How often the motion came to this place of its clip in the last update.
    pub fn times_passed(&self, clip_seconds: f32) -> usize {
        self.motion_loop.moments_of(clip_seconds).filter(|moment| self.from_seconds < *moment && *moment <= self.to_seconds).count()
    }
}

pub struct ActorAnimator {
    /// `None` until a first motion could be started (the body keeps its bind pose).
    playback: Option<AnimationPlayback>,
    kind: Option<MotionKind>,
    /// The motion of a moving body is its walk.
    is_at_a_walk: bool,
    /// The attack that plays, and how far into its motion the last [`Self::update`] began and ended (seconds).
    attack_progress: Option<AttackProgress>,
    /// The attack and the hit the animator has already reacted to.
    seen_attack_sequence: Option<u32>,
    seen_hit_sequence: u32,
    seen_emotion_sequence: Option<u32>,
    blend_source: Option<BlendSource>,
    /// Picks the variants of the motions.
    variant_random: EffectRandom,
    /// The pose handed out last, kept in case a blend is interrupted.
    current_local_transforms: Vec<BoneTransform>,
}

impl ActorAnimator {
    /// An animator for an actor that was seen with these signals: attacks, hits and emotions that happened before
    /// are not played again (a body is built anew when the actor changes clothes).
    pub fn new(signals: &ActorSignals) -> Self {
        Self {
            playback: None,
            kind: None,
            is_at_a_walk: false,
            attack_progress: None,
            seen_attack_sequence: signals.attack.map(|cue| cue.sequence),
            seen_hit_sequence: signals.hit_sequence,
            seen_emotion_sequence: signals.emotion.map(|cue| cue.sequence),
            blend_source: None,
            variant_random: EffectRandom::new(u64::from(signals.variant_seed)),
            current_local_transforms: Vec::new(),
        }
    }

    pub fn kind(&self) -> Option<MotionKind> {
        self.kind
    }

    /// The part of an attack's motion the last [`Self::update`] played; `None` while no attack plays.
    pub fn attack_progress(&self) -> Option<AttackProgress> {
        self.attack_progress
    }

    /// The motion that plays once and is not over yet: an attack, a flinch or an emotion.
    fn running_one_shot(&self) -> Option<MotionKind> {
        let is_running = self.playback.as_ref().is_some_and(|playback| !playback.is_finished());
        self.kind.filter(|kind| is_running && matches!(kind, MotionKind::Attack | MotionKind::Damage | MotionKind::Emotion))
    }

    /// The actor is in the middle of an emotion.
    pub fn is_showing_emotion(&self) -> bool {
        self.running_one_shot() == Some(MotionKind::Emotion)
    }

    /// A standing body has come so near the end of its motion that the next turn has to begin. A motion shorter than
    /// two blends goes on for half its length at least.
    fn wait_turn_is_ending(&self) -> bool {
        self.kind == Some(MotionKind::Wait) && self.playback.as_ref().is_some_and(|playback| {
            let duration = playback.clip().duration_seconds();
            duration > 0.0 && playback.elapsed_seconds() >= (duration - WAIT_TURN_BLEND_SECONDS).max(duration * 0.5)
        })
    }

    /// How long the motion of `request` takes to take the body over.
    fn blend_seconds(&self, request: MotionRequest) -> f32 {
        match (self.kind, request) {
            (_, MotionRequest::Moving | MotionRequest::Walking) | (Some(MotionKind::Moving), MotionRequest::Wait) => MOVEMENT_BLEND_SECONDS,
            (Some(MotionKind::Wait), MotionRequest::Wait) => WAIT_TURN_BLEND_SECONDS,
            _ => MOTION_BLEND_SECONDS,
        }
    }

    /// The motion to start now, if the one playing should not simply go on. In order: the dead lie down and stay
    /// down; a new attack starts at once; a hit makes a body flinch unless it is in the middle of a swing or somebody
    /// else's body on its way; a new
    /// emotion starts unless a swing is playing (it is lost then); a running one-shot motion finishes, except
    /// that an emotion gives way to walking; otherwise the body stands, walks or runs. `may_play` says which kinds of
    /// one-shot motions the body may begin and go on with now.
    fn choose(&mut self, signals: &ActorSignals, may_play: impl Fn(MotionKind) -> bool) -> Option<MotionRequest> {
        let new_attack = signals.attack.filter(|cue| Some(cue.sequence) != self.seen_attack_sequence);
        let was_hit = std::mem::replace(&mut self.seen_hit_sequence, signals.hit_sequence) != signals.hit_sequence;
        let new_emotion = signals.emotion.filter(|cue| Some(cue.sequence) != self.seen_emotion_sequence);
        self.seen_attack_sequence = signals.attack.map(|cue| cue.sequence);
        self.seen_emotion_sequence = signals.emotion.map(|cue| cue.sequence);
        if signals.is_dead {
            return (self.kind != Some(MotionKind::Dead)).then_some(MotionRequest::Dead);
        }
        if let Some(cue) = new_attack.filter(|_| may_play(MotionKind::Attack)) {
            return Some(MotionRequest::Attack { motion: cue.motion, variant: cue.sequence, pass_count: cue.pass_count });
        }
        let running_one_shot = self.running_one_shot().filter(|kind| may_play(*kind));
        let is_swinging = running_one_shot == Some(MotionKind::Attack);
        if was_hit && may_play(MotionKind::Damage) && !is_swinging && (!signals.is_moving || signals.flinches_while_moving) {
            return Some(MotionRequest::Damage);
        }
        if let Some(cue) = new_emotion.filter(|_| !is_swinging && may_play(MotionKind::Emotion)) {
            return Some(MotionRequest::Emotion { motion_name: cue.motion_name });
        }
        if running_one_shot.is_some_and(|kind| kind != MotionKind::Emotion || !signals.is_moving) {
            return None;
        }
        let base = match (signals.is_moving, signals.walks) {
            (false, _) => MotionRequest::Wait,
            (true, false) => MotionRequest::Moving,
            (true, true) => MotionRequest::Walking,
        };
        // A body on its way changes between its walk and its run at once (`CActorInstance::SetWalkMode`, `SetRunMode`).
        let changes_gait = signals.is_moving && self.is_at_a_walk != signals.walks;
        (self.kind != Some(base.kind()) || changes_gait || self.wait_turn_is_ending()).then_some(base)
    }

    /// Advances the actor's motion by `elapsed_seconds`, starting another one when the signals ask for it.
    /// `clip_for` hands out the clip of a motion, by a number `0..100` that picks one of several variants; without one an attack or a flinch is skipped, and a body that
    /// should stand, move or lie dead keeps the pose it has.
    pub fn update(&mut self, signals: &ActorSignals, elapsed_seconds: f32, clip_for: impl FnMut(MotionRequest, u8) -> Option<RequestedMotion>) {
        self.update_allowed(signals, elapsed_seconds, |_| true, clip_for);
    }

    /// [`Self::update`] for the animal under `rider`, whose own update comes first. The animal joins in the attacks
    /// and flinches of its rider only as long as the rider is at them (`CActorInstance::__SetMotion` gives it every
    /// motion the rider starts, whether its last one is over or not): its own attack often lasts longer, up to six
    /// seconds, and would have it glide along while the rider is already on the way. An animal on its way runs
    /// whatever its rider does. The old client stops it for the rider's flinch instead; here a hit stops nobody.
    pub fn update_under_rider(&mut self, rider: &Self, signals: &ActorSignals, elapsed_seconds: f32, clip_for: impl FnMut(MotionRequest, u8) -> Option<RequestedMotion>) {
        let joined = rider.running_one_shot().filter(|_| !signals.is_moving);
        self.update_allowed(signals, elapsed_seconds, |kind| joined == Some(kind), clip_for);
    }

    fn update_allowed(&mut self, signals: &ActorSignals, elapsed_seconds: f32, may_play: impl Fn(MotionKind) -> bool, mut clip_for: impl FnMut(MotionRequest, u8) -> Option<RequestedMotion>) {
        if let Some(blend_source) = &mut self.blend_source {
            blend_source.advance(elapsed_seconds);
        }
        let started = self.choose(signals, may_play).is_some_and(|request| {
            let kind = request.kind();
            let variant_roll = self.variant_random.index(VARIANT_ROLL_COUNT) as u8;
            match clip_for(request, variant_roll) {
                Some(RequestedMotion { clip, motion_loop }) => {
                    // Swings follow the attack speed; a skill's motion always plays at its own pace
                    // (`NEW_UseSkill` starts it with the speed ratio 1).
                    let speed = match request {
                        MotionRequest::Attack { motion: AttackMotion::Skill(_), .. } => 1.0,
                        MotionRequest::Attack { .. } => signals.attack_pace,
                        _ => 1.0,
                    };
                    let duration_seconds = self.blend_seconds(request);
                    let previous = self.playback.replace(AnimationPlayback::new(clip, kind.playback_mode()).with_speed(speed).with_loop(motion_loop));
                    let is_interrupted = self.blend_source.take().is_some_and(|blend_source| !blend_source.is_over()) && !self.current_local_transforms.is_empty();
                    let pace = if self.kind == Some(MotionKind::Moving) { signals.moving_pace } else { 1.0 };
                    let origin = if is_interrupted { Some(BlendOrigin::Pose(self.current_local_transforms.clone())) } else { previous.map(|playback| BlendOrigin::Motion { playback, pace }) };
                    self.blend_source = origin.map(|origin| BlendSource { origin, elapsed_seconds: 0.0, duration_seconds });
                    self.kind = Some(kind);
                    self.is_at_a_walk = request == MotionRequest::Walking;
                    self.attack_progress = (kind == MotionKind::Attack).then_some(AttackProgress { request, motion_loop, from_seconds: f32::NEG_INFINITY, to_seconds: 0.0 });
                    true
                }
                // A one-shot motion the actor does not have is not played: what runs goes on.
                None if matches!(kind, MotionKind::Attack | MotionKind::Damage | MotionKind::Emotion) => false,
                // Remembered as the state anyway, so the missing clip is not asked for every frame.
                None => {
                    self.kind = Some(kind);
                    self.is_at_a_walk = request == MotionRequest::Walking;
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
            if let Some(progress) = &mut self.attack_progress {
                (progress.from_seconds, progress.to_seconds) = (progress.to_seconds, playback.played_seconds());
            }
        }
    }

    /// The pose of the motion at its current time, blended in from the previous motion while the blend lasts.
    /// `None` while no motion plays.
    pub fn local_transforms(&mut self, skeleton: &Skeleton) -> Option<&[BoneTransform]> {
        let sampled = self.playback.as_ref()?.sample(skeleton);
        self.blend_source.take_if(|blend_source| blend_source.is_over());
        self.current_local_transforms = match &self.blend_source {
            Some(blend_source) => match &blend_source.origin {
                BlendOrigin::Motion { playback, .. } => blended_local_transforms(&playback.sample(skeleton), &sampled, blend_source.share()),
                BlendOrigin::Pose(local_transforms) => blended_local_transforms(local_transforms, &sampled, blend_source.share()),
            },
            None => sampled,
        };
        Some(&self.current_local_transforms)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/actor_animation.rs"]
mod tests;
