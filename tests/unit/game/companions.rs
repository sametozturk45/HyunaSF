//! Unit tests of `src/game/src/companions.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_name_of_a_companion_keeps_its_mark_whole_behind_a_short_owner_name() {
    assert_eq!(companion_name("hero").to_text_lossy(), "hero - @NPCNAME@");
}

#[test]
fn the_distance_to_the_owner_decides_how_a_pet_follows() {
    let step = |distance| pet_follow_step((0, 0), (distance, 0), true);
    assert_eq!(step(299), FollowStep::Stay);
    assert_eq!(step(300), FollowStep::Walk { to: (100, 0) });
    assert_eq!(step(899), FollowStep::Walk { to: (699, 0) });
    assert_eq!(step(900), FollowStep::Run { to: (700, 0) });
    assert_eq!(step(4_500), FollowStep::Reappear { at: (4_300, 0) });
    assert!(matches!(pet_follow_step((0, 0), (10, 0), false), FollowStep::Reappear { .. }), "the owner is on another map");
}

/// Somebody who walks at `speed` along the x axis, forwards or backwards.
fn along_x(speed: f32, sign: f32) -> Option<Heading> {
    Some(Heading { direction: (sign, 0.0), speed })
}

#[test]
fn a_mount_goes_to_where_it_meets_its_walking_owner() {
    assert_eq!(meeting_point((0, 0), 900.0, (1_000, 0), None), (1_000, 0), "an owner who stands is where it is");
    // Straight ahead the way is cut to the distance of now, so the direction alone counts.
    assert_eq!(meeting_point((0, 0), 900.0, (1_000, 0), along_x(450.0, 1.0)), (1_000, 0));
    // An owner who comes closer is met on the way: 1000 / (900 + 450) seconds, in which it walks 333.
    assert_eq!(meeting_point((0, 0), 900.0, (1_000, 0), along_x(450.0, -1.0)), (667, 0));
    // An owner who crosses the way is led: 1000 / 900 seconds, 500 to the side, and no farther than 1000 in all.
    let (x, y) = meeting_point((0, 0), 900.0, (0, 1_000), along_x(450.0, 1.0));
    assert!((446..=448).contains(&x) && (893..=895).contains(&y), "{x} {y}");
}

#[test]
fn an_owner_who_is_faster_is_followed_to_where_it_is() {
    assert_eq!(meeting_point((0, 0), 292.0, (500, 0), along_x(450.0, 1.0)), (500, 0));
    // It gains so little that they would meet beyond the edge of the world.
    let slightly_aside = Some(Heading { direction: (0.999, 0.044_7), speed: 450.0 });
    assert_eq!(meeting_point((0, 0), 450.0, (500, 0), slightly_aside), (500, 0));
}

#[test]
fn an_animal_changes_its_side_every_second_from_afar_and_every_ten_seconds_near_by() {
    const KNIGHT: u8 = 2;
    assert!(changes_side(400.0, 150, KNIGHT, None), "it never did");
    assert!(!changes_side(251.0, 150, KNIGHT, Some(1_000)));
    assert!(changes_side(251.0, 150, KNIGHT, Some(1_001)));
    assert!(!changes_side(250.0, 150, KNIGHT, Some(10_000)));
    assert!(changes_side(250.0, 150, KNIGHT, Some(10_001)));
    assert!(changes_side(400.0, 150, 3, None));
    assert!(!changes_side(400.0, 150, MOB_RANK_BOSS as u8, None), "a boss comes straight");
}

/// Two hundred places beside an owner at (0, 0), for a mount that comes from `distance` along the x axis.
fn sides_from(distance: i32) -> Vec<(i32, i32)> {
    let mut random = fastrand::Rng::with_seed(5);
    (0..200).map(|_| place_beside((distance, 0), (0, 0), 200.0, true, &mut random).unwrap()).collect()
}

#[test]
fn a_mount_stops_at_a_side_of_its_owner() {
    let mut random = fastrand::Rng::with_seed(5);
    assert_eq!(place_beside((200, 0), (0, 0), 200.0, true, &mut random), None, "it is that close already");
    assert_eq!(place_beside((600, 0), (0, 0), 200.0, false, &mut random), Some((200, 0)), "straight on its way");
    for distance in [499, 500] {
        assert!(sides_from(distance).iter().all(|side| (197.0..=201.0).contains(&mob_ai::distance((0, 0), *side))));
    }
    // From near by it mostly stays on its side (two throws of 90 degrees), from afar every side is as likely.
    let on_its_side = |distance| sides_from(distance).iter().filter(|side| side.0 > 0).count();
    assert!((130..=170).contains(&on_its_side(499)), "about three of four: {}", on_its_side(499));
    assert!((80..=120).contains(&on_its_side(500)), "about half: {}", on_its_side(500));
}

#[test]
fn a_mount_stops_and_rests_as_long_as_the_original_horse() {
    let mut random = fastrand::Rng::with_seed(3);
    let distances: Vec<f32> = (0..500).map(|_| mount_approach_distance(&mut random)).collect();
    assert!(distances.iter().all(|distance| (150.0..=300.0).contains(distance)));
    let rests: std::collections::BTreeSet<u32> = (0..100).map(|_| rest_after_arrival_ms(&mut random)).collect();
    assert_eq!(rests.into_iter().collect::<Vec<_>>(), [1_000, 2_000, 3_000]);
}

#[test]
fn a_stroll_is_a_few_metres_long_and_a_rest_follows() {
    let mut random = fastrand::Rng::with_seed(3);
    for _ in 0..200 {
        let (destination, pause_ms) = plan_stroll((1_000, 1_000), &mut random);
        assert!((198.0..=401.0).contains(&mob_ai::distance((1_000, 1_000), destination)), "{destination:?}");
        assert!((5_000..=12_000).contains(&pause_ms));
    }
}

#[test]
fn a_mount_without_motion_data_keeps_up_with_its_owner() {
    let known = MobMotion { run_speed: 884.0, walk_speed: 348.0, attack_duration_ms: 0 };
    assert_eq!(CompanionKind::Mount.motion(known), known);
    assert!(CompanionKind::Mount.motion(MobMotion::default()).run_speed > 450.0, "the owner runs at 450");
    assert_eq!(CompanionKind::Pet.motion(MobMotion::default()), MobMotion::default());
}
