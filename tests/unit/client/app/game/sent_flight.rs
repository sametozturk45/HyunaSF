//! Unit tests of `src/client/app/src/game/sent_flight.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::battle_codes::{FLY_HP_SMALL, FLY_SP_SMALL};

use super::*;

const FEET: Vec3 = Vec3::new(100.0, 200.0, 50.0);

#[test]
fn the_numbers_of_the_server_name_the_objects_of_the_client() {
    let fly_file_of = |kind: u8| SentFlight::of_kind(kind).map(|flight| flight.fly_file.rsplit('/').next().unwrap());
    assert_eq!(fly_file_of(FLY_HP_SMALL), Some("ga_piece_red_smallest.msf"));
    assert_eq!(fly_file_of(FLY_SP_SMALL), Some("ga_piece_blue_warrior_small.msf"));
    assert_eq!([0, 18, 255].map(fly_file_of), [None; 3]);
    assert!((1..=17).all(|kind| SentFlight::of_kind(kind).is_some()));
}

#[test]
fn a_light_starts_at_the_feet_and_flies_to_somebody() {
    let light = SentFlight::of_kind(FLY_HP_SMALL).unwrap();
    assert_eq!((light.start(FEET), light.place_in_the_sky(FEET, Vec3::X, [0.5; 3])), (FEET, None));
    // The automatic shot of the sura (`FLY_SKILL_MUYEONG`) comes from higher up.
    assert_eq!(SentFlight::of_kind(16).unwrap().start(FEET), FEET + Vec3::Z * 100.0);
}

#[test]
fn a_firework_rises_in_front_of_its_actor() {
    // `FLY_FIREWORK1`.
    let firework = SentFlight::of_kind(7).unwrap();
    assert_eq!(firework.start(FEET), FEET + Vec3::Z * 200.0);
    let place = |chances: [f32; 3]| firework.place_in_the_sky(FEET, Vec3::X, chances).unwrap() - FEET;
    assert!(place([0.0, 0.0, 0.5]).distance(Vec3::new(2000.0, 0.0, 1000.0)) < 0.1);
    assert!(place([1.0, 1.0, 0.5]).distance(Vec3::new(5000.0, 0.0, 2500.0)) < 0.1);
    for side in [0.0, 1.0] {
        let turned = place([0.0, 0.0, side]).truncate().angle_to(glam::Vec2::X).to_degrees().abs();
        assert!((turned - 30.0).abs() < 0.01, "{turned}");
    }
}
