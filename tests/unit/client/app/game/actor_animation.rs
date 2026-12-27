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

/// `clip` from its beginning to its end.
fn playing(clip: Arc<AnimationClip>) -> RequestedMotion {
    RequestedMotion { clip, motion_loop: MotionLoop::NONE }
}

/// Every motion at its own height, so a pose tells which motion it came from.
fn every_clip(request: MotionRequest, _variant_roll: u8) -> Option<RequestedMotion> {
    let clip = match request {
        MotionRequest::Wait => clip_at_height("wait", 0.0),
        MotionRequest::Moving => clip_at_height("run", 10.0),
        MotionRequest::Walking => clip_at_height("walk", 5.0),
        MotionRequest::Attack { .. } => clip_at_height("attack", 20.0),
        MotionRequest::Damage => clip_at_height("damage", 30.0),
        MotionRequest::Dead => clip_at_height("dead", 40.0),
        MotionRequest::Emotion { .. } => clip_at_height("emotion", 50.0),
    };
    Some(playing(clip))
}

const STANDING: ActorSignals = ActorSignals { is_moving: false, walks: false, moving_pace: 1.0, is_dead: false, attack: None, attack_pace: 1.0, hit_sequence: 0, flinches_while_moving: false, variant_seed: 0, emotion: None };

fn swing(sequence: u32) -> Option<AttackCue> {
    Some(AttackCue { motion: AttackMotion::Normal, sequence, pass_count: 0 })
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
    animator.update(&moving, MOVEMENT_BLEND_SECONDS / 2.0, every_clip);
    assert_eq!(animator.kind(), Some(MotionKind::Moving));
    assert!((animator.local_transforms(&skeleton).unwrap()[0].position[2] - 5.0).abs() < 1e-3);
    animator.update(&moving, MOVEMENT_BLEND_SECONDS, every_clip);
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
    let mut only_wait = |request: MotionRequest, _: u8| {
        requests.push(request);
        (request == MotionRequest::Wait).then(|| playing(clip_at_height("wait", 0.0)))
    };
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, &mut only_wait);
    animator.update(&ActorSignals { attack: swing(1), ..STANDING }, 0.016, &mut only_wait);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
    let dead = ActorSignals { is_dead: true, attack: swing(1), ..STANDING };
    animator.update(&dead, 0.016, &mut only_wait);
    animator.update(&dead, 0.016, &mut only_wait);
    assert_eq!(animator.kind(), Some(MotionKind::Dead));
    assert_eq!(requests, [MotionRequest::Wait, MotionRequest::Attack { motion: AttackMotion::Normal, variant: 1, pass_count: 0 }, MotionRequest::Dead]);
}

#[test]
fn a_skill_plays_at_its_own_pace_whatever_the_attack_speed() {
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&STANDING, 0.016, every_clip);
    let casting = ActorSignals { attack: Some(AttackCue { motion: AttackMotion::Skill(51), sequence: 1, pass_count: 0 }), attack_pace: 2.0, ..STANDING };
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
    let mut without_emotions = |request: MotionRequest, _: u8| (request == MotionRequest::Wait).then(|| playing(clip_at_height("wait", 0.0)));
    animator.update(&ActorSignals { emotion: emotion(8), ..STANDING }, 0.016, &mut without_emotions);
    assert_eq!(animator.kind(), Some(MotionKind::Wait));
}

#[test]
fn every_moment_of_an_attack_is_passed_exactly_once() {
    let mut animator = ActorAnimator::new(&STANDING);
    let signals = ActorSignals { attack: swing(1), ..STANDING };
    let moments = [0.0, 0.1, 0.25];
    let mut passes = [0; 3];
    for _ in 0..30 {
        animator.update(&signals, 0.05, every_clip);
        if let Some(progress) = animator.attack_progress() {
            moments.iter().zip(&mut passes).for_each(|(moment, count)| *count += progress.times_passed(*moment));
        }
    }
    assert_eq!(passes, [1; 3]);
    assert_eq!(animator.attack_progress(), None, "the attack is over");
}

#[test]
fn a_motion_goes_through_its_repeated_part_and_lets_go_every_time() {
    // The archer's repeated shot: from 0.4 to 0.6 seconds five times, an arrow leaves at 0.5.
    let motion_loop = MotionLoop::new(0.4, 0.6, 5);
    let mut asked_pass_counts = Vec::new();
    let mut animator = ActorAnimator::new(&STANDING);
    let signals = ActorSignals { attack: Some(AttackCue { motion: AttackMotion::Skill(46), sequence: 1, pass_count: 5 }), ..STANDING };
    let mut clip_for = |request: MotionRequest, _: u8| {
        if let MotionRequest::Attack { pass_count, .. } = request {
            asked_pass_counts.push(pass_count);
            return Some(RequestedMotion { motion_loop, ..every_clip(request, 0)? });
        }
        every_clip(request, 0)
    };
    let (mut arrows, mut attacking_frames) = (0, 0);
    for _ in 0..40 {
        animator.update(&signals, 0.05, &mut clip_for);
        arrows += animator.attack_progress().map_or(0, |progress| progress.times_passed(0.5));
        attacking_frames += usize::from(animator.kind() == Some(MotionKind::Attack));
    }
    assert_eq!((arrows, asked_pass_counts), (5, vec![5]));
    // One second and four more passes of a fifth of a second.
    assert!((36..=38).contains(&attacking_frames), "{attacking_frames} frames");
    // A frame longer than a pass loses no arrow.
    let mut animator = ActorAnimator::new(&STANDING);
    animator.update(&signals, 0.05, |request, _| Some(RequestedMotion { motion_loop, ..every_clip(request, 0)? }));
    animator.update(&signals, 0.75, |request, _| Some(RequestedMotion { motion_loop, ..every_clip(request, 0)? }));
    assert_eq!(animator.attack_progress().unwrap().times_passed(0.5), 2);
}

/// A one second clip in which the bone "Root" rises towards `end` at `end - start` a second and is back at `start` for the
/// next round, as every motion that loops is.
fn rising_clip(name: &str, start: f32, end: f32) -> Arc<AnimationClip> {
    let mut clip = Arc::into_inner(clip_at_height(name, start)).unwrap();
    let position = &mut clip.animation.track_groups[0].transform_tracks[0].position;
    position.knots = vec![0.0, 0.5, 1.0];
    position.controls = vec![0.0, 0.0, start, 0.0, 0.0, (start + end) / 2.0, 0.0, 0.0, start];
    Arc::new(clip)
}

#[test]
fn the_motion_before_goes_on_while_the_new_one_comes_in_slowly_and_settles_slowly() {
    let (skeleton, mut animator) = (skeleton(), ActorAnimator::new(&STANDING));
    let clip_for = |request: MotionRequest, _: u8| Some(playing(if request == MotionRequest::Wait { rising_clip("wait", 0.0, 100.0) } else { clip_at_height("run", 0.0) }));
    animator.update(&STANDING, 0.016, clip_for);
    animator.update(&STANDING, 0.2, clip_for);
    let moving = ActorSignals { is_moving: true, ..STANDING };
    animator.update(&moving, 0.016, clip_for);
    // A quarter of the way: the standing motion has risen on, and still holds 1 - (3/16 - 2/64) of the body.
    let quarter = MOVEMENT_BLEND_SECONDS * 0.25;
    animator.update(&moving, quarter, clip_for);
    let expected = (0.2 + quarter) * 100.0 * (1.0 - 0.15625);
    let height = animator.local_transforms(&skeleton).unwrap()[0].position[2];
    assert!((height - expected).abs() < 0.01, "{height}, not {expected}");
}

#[test]
fn an_interrupted_blend_goes_on_from_the_pose_it_had() {
    let (skeleton, mut animator) = (skeleton(), ActorAnimator::new(&STANDING));
    animator.update(&STANDING, 0.016, every_clip);
    let moving = ActorSignals { is_moving: true, ..STANDING };
    animator.update(&moving, 0.016, every_clip);
    animator.update(&moving, MOVEMENT_BLEND_SECONDS / 2.0, every_clip);
    let before = animator.local_transforms(&skeleton).unwrap()[0].position[2];
    animator.update(&STANDING, 0.0, every_clip);
    let after = animator.local_transforms(&skeleton).unwrap()[0].position[2];
    assert!((before - 5.0).abs() < 1e-3 && (after - before).abs() < 1e-3, "{before} became {after}");
}

#[test]
fn a_standing_body_begins_another_turn_before_the_last_one_ends() {
    let mut turns = Vec::new();
    let mut animator = ActorAnimator::new(&STANDING);
    for frame in 0..40 {
        animator.update(&STANDING, 0.1, |request, variant_roll| {
            turns.push((frame, variant_roll));
            every_clip(request, variant_roll)
        });
    }
    // One second clips, each with half a second for the next to come in.
    let starts: Vec<i32> = turns.iter().map(|(frame, _)| *frame).collect();
    assert!((6..=8).contains(&starts.len()) && starts.windows(2).all(|pair| (5..=6).contains(&(pair[1] - pair[0]))), "{starts:?}");
    assert!(turns.iter().any(|(_, roll)| *roll != turns[0].1) && turns.iter().all(|(_, roll)| *roll < 100), "{turns:?}");
}

#[test]
fn somebody_else_hit_on_its_way_runs_on_and_the_played_character_flinches() {
    let moving = ActorSignals { is_moving: true, ..STANDING };
    for (flinches_while_moving, expected) in [(false, MotionKind::Moving), (true, MotionKind::Damage)] {
        let mut animator = ActorAnimator::new(&moving);
        animator.update(&moving, 0.016, every_clip);
        animator.update(&ActorSignals { hit_sequence: 1, flinches_while_moving, ..moving }, 0.016, every_clip);
        assert_eq!(animator.kind(), Some(expected));
    }
}

#[test]
fn a_body_on_its_way_changes_between_its_walk_and_its_run() {
    let (skeleton, mut animator) = (skeleton(), ActorAnimator::new(&STANDING));
    let running = ActorSignals { is_moving: true, ..STANDING };
    let walking = ActorSignals { walks: true, ..running };
    let mut settle = |signals: &ActorSignals| {
        animator.update(signals, 0.016, every_clip);
        animator.update(signals, MOVEMENT_BLEND_SECONDS * 2.0, every_clip);
        animator.local_transforms(&skeleton).unwrap()[0].position[2]
    };
    assert_eq!(settle(&running), 10.0);
    assert_eq!(settle(&walking), 5.0, "it walks although it was running");
    assert_eq!(settle(&running), 10.0);
    // Who stands goes on standing, whichever way it would move.
    assert_eq!(settle(&ActorSignals { walks: true, ..STANDING }), 0.0);
    assert_eq!(settle(&walking), 5.0);
}

#[test]
fn a_walk_goes_on_through_a_hit_the_body_has_no_motion_for() {
    let mut animator = ActorAnimator::new(&STANDING);
    let walking = ActorSignals { is_moving: true, walks: true, flinches_while_moving: true, ..STANDING };
    let mut requests = Vec::new();
    for hit_sequence in [0, 0, 1, 1] {
        animator.update(&ActorSignals { hit_sequence, ..walking }, 0.016, |request, variant_roll| {
            requests.push(request);
            every_clip(request, variant_roll).filter(|_| request != MotionRequest::Damage)
        });
    }
    assert_eq!(requests, [MotionRequest::Walking, MotionRequest::Damage]);
}

/// [`every_clip`] three times as long: the motions of an animal whose attacks and flinches last three seconds.
fn slow_clip(request: MotionRequest, _variant_roll: u8) -> Option<RequestedMotion> {
    let mut motion = every_clip(request, 0)?;
    Arc::make_mut(&mut motion.clip).animation.duration = 3.0;
    Some(motion)
}

/// Lets a rider and the animal under it live `elapsed_seconds` longer.
fn ride(rider: &mut ActorAnimator, mount: &mut ActorAnimator, signals: &ActorSignals, elapsed_seconds: f32) {
    rider.update(signals, elapsed_seconds, every_clip);
    mount.update_under_rider(rider, signals, elapsed_seconds, slow_clip);
}

#[test]
fn a_mount_runs_as_soon_as_its_rider_does_however_long_its_own_attack_is() {
    let (mut rider, mut mount) = (ActorAnimator::new(&STANDING), ActorAnimator::new(&STANDING));
    let running = ActorSignals { is_moving: true, ..STANDING };
    ride(&mut rider, &mut mount, &running, 0.016);
    assert_eq!(mount.kind(), Some(MotionKind::Moving));
    // The animal swings along as long as its rider swings ...
    let swinging = ActorSignals { attack: swing(1), ..STANDING };
    for _ in 0..9 {
        ride(&mut rider, &mut mount, &swinging, 0.1);
        assert_eq!((rider.kind(), mount.kind()), (Some(MotionKind::Attack), Some(MotionKind::Attack)));
    }
    // ... and is off with it, two seconds before its own attack would be over.
    ride(&mut rider, &mut mount, &swinging, 0.2);
    ride(&mut rider, &mut mount, &ActorSignals { is_moving: true, ..swinging }, 0.016);
    assert_eq!((rider.kind(), mount.kind()), (Some(MotionKind::Moving), Some(MotionKind::Moving)));
}

#[test]
fn a_mount_that_is_on_its_way_runs_even_while_its_rider_still_swings_or_flinches() {
    let (mut rider, mut mount) = (ActorAnimator::new(&STANDING), ActorAnimator::new(&STANDING));
    let swinging = ActorSignals { attack: swing(1), ..STANDING };
    ride(&mut rider, &mut mount, &swinging, 0.016);
    let running = ActorSignals { is_moving: true, flinches_while_moving: true, ..swinging };
    ride(&mut rider, &mut mount, &running, 0.1);
    assert_eq!((rider.kind(), mount.kind()), (Some(MotionKind::Attack), Some(MotionKind::Moving)));
    ride(&mut rider, &mut mount, &running, 1.0);
    ride(&mut rider, &mut mount, &running, 0.016);
    ride(&mut rider, &mut mount, &ActorSignals { hit_sequence: 1, ..running }, 0.016);
    assert_eq!((rider.kind(), mount.kind()), (Some(MotionKind::Damage), Some(MotionKind::Moving)));
}

#[test]
fn a_standing_mount_is_done_when_its_rider_is() {
    let (mut rider, mut mount) = (ActorAnimator::new(&STANDING), ActorAnimator::new(&STANDING));
    let hit = ActorSignals { hit_sequence: 1, ..STANDING };
    ride(&mut rider, &mut mount, &hit, 0.016);
    assert_eq!(mount.kind(), Some(MotionKind::Damage));
    ride(&mut rider, &mut mount, &hit, 1.0);
    ride(&mut rider, &mut mount, &hit, 0.016);
    assert_eq!((rider.kind(), mount.kind()), (Some(MotionKind::Wait), Some(MotionKind::Wait)));
}
