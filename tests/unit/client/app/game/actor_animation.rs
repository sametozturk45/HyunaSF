//! Unit tests of `src/client/app/src/game/actor_animation.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::granny::animation::{Animation, Curve, CurveFormat, TrackGroup, TransformTrack};
use hyunasf_assets::formats::granny::model::Bone;

use super::*;

/// A one second clip that holds the bone "Root" at `height` on the z axis.
fn clip_at_height(name: &str, height: f32) -> Arc<AnimationClip> {
    let track = TransformTrack {
        name: "Root".into(),
        position: Curve { format: CurveFormat::DaK32fC32f, degree: 1, dimension: 3, knots: vec![0.0, 1.0], controls: vec![0.0, 0.0, height, 0.0, 0.0, height] },
        orientation: Curve::identity(CurveFormat::DaIdentity, 4),
        scale_shear: Curve::identity(CurveFormat::DaIdentity, 9),
    };
    Arc::new(AnimationClip {
        pack_path: name.into(),
        animation: Animation { name: name.into(), duration: 1.0, track_groups: vec![TrackGroup { name: "group".into(), transform_tracks: vec![track], ..TrackGroup::default() }], ..Animation::default() },
    })
}

fn skeleton() -> Skeleton {
    Skeleton { name: "test".into(), bones: vec![Bone::new("Root", None, BoneTransform::IDENTITY)], ..Skeleton::default() }.with_inverse_bind_from_rest()
}

/// Every motion at its own height, so a pose tells which motion it came from.
fn every_clip(request: MotionRequest) -> Option<Arc<AnimationClip>> {
    Some(match request {
        MotionRequest::Wait => clip_at_height("wait", 0.0),
        MotionRequest::Moving => clip_at_height("run", 10.0),
        MotionRequest::Attack { .. } => clip_at_height("attack", 20.0),
        MotionRequest::Damage => clip_at_height("damage", 30.0),
        MotionRequest::Dead => clip_at_height("dead", 40.0),
        MotionRequest::Emotion { .. } => clip_at_height("emotion", 50.0),
    })
}

const STANDING: ActorSignals = ActorSignals { is_moving: false, moving_pace: 1.0, is_dead: false, attack: None, attack_pace: 1.0, hit_sequence: 0, emotion: None };

fn swing(sequence: u32) -> Option<AttackCue> {
    Some(AttackCue { motion: AttackMotion::Normal, sequence })
}

#[test]
fn a_body_stands_moves_and_blends_between_the_two() {
    let (skeleton, mut animator) = (skeleton(), ActorAnimator::new(&STANDING));
    animator.update(&STANDING, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    assert_eq!(animator.local_transforms(&skeleton).unwrap()[0].position[2], 0.0);
    // Starting to move: half way through the blend the pose is half way between the two motions.
    let moving = ActorSignals { is_moving: true, ..STANDING };
    animator.update(&moving, 0.016, every_clip);
    animator.update(&moving, MOTION_BLEND_SECONDS / 2.0, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Moving));
    assert!((animator.local_transforms(&skeleton).unwrap()[0].position[2] - 5.0).abs() < 1e-3);
    animator.update(&moving, MOTION_BLEND_SECONDS, every_clip);
    assert_eq!(animator.local_transforms(&skeleton).unwrap()[0].position[2], 10.0);
}

#[test]
fn an_attack_plays_once_and_gives_the_body_back() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    let attacking = ActorSignals { attack: swing(1), attack_pace: 2.0, ..STANDING };
    animator.update(&attacking, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
    // The same cue is one attack, however long it stays; at double pace the one second swing lasts half.
    animator.update(&attacking, 0.3, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
    animator.update(&attacking, 0.3, every_clip);
    animator.update(&attacking, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    // The next cue swings again.
    animator.update(&ActorSignals { attack: swing(2), ..STANDING }, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
}

#[test]
fn a_hit_makes_a_body_flinch_unless_it_is_swinging() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    animator.update(&ActorSignals { hit_sequence: 1, ..STANDING }, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Damage));
    // A swing interrupts the flinch, and a hit taken during the swing does not interrupt the swing.
    let swinging = ActorSignals { hit_sequence: 1, attack: swing(1), ..STANDING };
    animator.update(&swinging, 0.016, every_clip);
    animator.update(&ActorSignals { hit_sequence: 2, ..swinging }, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
}

#[test]
fn the_dead_lie_down_until_they_live_again() {
    let (skeleton, mut animator) = (skeleton(), ActorAnimator::new(&STANDING));
    let dead = ActorSignals { is_dead: true, hit_sequence: 3, attack: swing(1), ..STANDING };
    animator.update(&dead, 0.016, every_clip);
    animator.update(&dead, 5.0, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Dead));
    assert_eq!(animator.local_transforms(&skeleton).unwrap()[0].position[2], 40.0);
    // Revived: back on its feet, without replaying what happened before it died.
    animator.update(&ActorSignals { is_dead: false, ..dead }, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}

#[test]
fn what_happened_before_the_body_was_built_is_not_replayed() {
    let seen = ActorSignals { attack: swing(4), hit_sequence: 2, ..STANDING };
    let mut animator = ActorAnimator::new(&seen);
    animator.update(&seen, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}

#[test]
fn missing_one_shot_motions_are_skipped_and_missing_loops_asked_for_once() {
    let mut requests = Vec::new();
    let mut only_wait = |request: MotionRequest| {
        requests.push(request);
        (request == MotionRequest::Wait).then(|| clip_at_height("wait", 0.0))
    };
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, &mut only_wait);
    animator.update(&ActorSignals { attack: swing(1), ..STANDING }, 0.016, &mut only_wait);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    let dead = ActorSignals { is_dead: true, attack: swing(1), ..STANDING };
    animator.update(&dead, 0.016, &mut only_wait);
    animator.update(&dead, 0.016, &mut only_wait);
    assert_eq!(animator.kind(), Some(MotionKind::Dead));
    assert_eq!(requests, [MotionRequest::Wait, MotionRequest::Attack { motion: AttackMotion::Normal, variant: 1 }, MotionRequest::Dead]);
}

#[test]
fn a_skill_plays_at_its_own_pace_whatever_the_attack_speed() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    let casting = ActorSignals { attack: Some(AttackCue { motion: AttackMotion::Skill(51), sequence: 1 }), attack_pace: 2.0, ..STANDING };
    animator.update(&casting, 0.016, every_clip);
    // A swing at this attack speed would be over after half a second; the one second skill motion is not.
    animator.update(&casting, 0.6, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
    animator.update(&casting, 0.5, every_clip);
    animator.update(&casting, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}

fn emotion(sequence: u32) -> Option<EmotionCue> {
    Some(EmotionCue { motion_name: 306, sequence })
}

#[test]
fn an_emotion_plays_once_and_the_body_stands_again() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    let clapping = ActorSignals { emotion: emotion(1), ..STANDING };
    animator.update(&clapping, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Emotion));
    assert!(animator.is_showing_emotion());
    // The same cue is not played again once the motion is over.
    animator.update(&clapping, 1.1, every_clip);
    animator.update(&clapping, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    assert!(!animator.is_showing_emotion());
    // A new one starts while the last still plays.
    animator.update(&ActorSignals { emotion: emotion(2), ..STANDING }, 0.016, every_clip);
    animator.update(&ActorSignals { emotion: emotion(3), ..STANDING }, 0.5, every_clip);
    animator.update(&ActorSignals { emotion: emotion(3), ..STANDING }, 0.6, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Emotion), "the third emotion began when the second was half over");
}

#[test]
fn an_emotion_gives_way_to_walking_fighting_and_dying() {
    let clapping = ActorSignals { emotion: emotion(1), ..STANDING };
    let started = || {
        let mut animator = ActorAnimator::new(&STANDING);
        animator.update(&STANDING, 0.016, every_clip);
        animator.update(&clapping, 0.016, every_clip);
        animator
    };
    let mut walking = started();
    walking.update(&ActorSignals { is_moving: true, ..clapping }, 0.016, every_clip);
    assert_eq!(walking.kind(), Some(MotionKind::Moving));
    let mut fighting = started();
    fighting.update(&ActorSignals { attack: swing(1), ..clapping }, 0.016, every_clip);
    assert_eq!(fighting.kind(), Some(MotionKind::Attack));
    let mut hit = started();
    hit.update(&ActorSignals { hit_sequence: 1, ..clapping }, 0.016, every_clip);
    assert_eq!(hit.kind(), Some(MotionKind::Damage));
    let mut dying = started();
    dying.update(&ActorSignals { is_dead: true, ..clapping }, 0.016, every_clip);
    assert_eq!(dying.kind(), Some(MotionKind::Dead));
}

#[test]
fn an_emotion_that_comes_in_the_middle_of_a_swing_is_lost() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    let swinging = ActorSignals { attack: swing(1), ..STANDING };
    animator.update(&swinging, 0.016, every_clip);
    let both = ActorSignals { emotion: emotion(1), ..swinging };
    animator.update(&both, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Attack));
    animator.update(&both, 1.1, every_clip);
    animator.update(&both, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}

#[test]
fn an_emotion_seen_before_the_body_was_built_is_not_replayed_and_one_without_a_motion_is_skipped() {
    let seen = ActorSignals { emotion: emotion(7), ..STANDING };
    let mut animator = ActorAnimator::new(&seen);
    animator.update(&seen, 0.016, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    let mut without_emotions = |request: MotionRequest| (request == MotionRequest::Wait).then(|| clip_at_height("wait", 0.0));
    animator.update(&ActorSignals { emotion: emotion(8), ..STANDING }, 0.016, &mut without_emotions);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}
