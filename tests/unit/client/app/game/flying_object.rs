//! Unit tests of `src/client/app/src/game/flying_object.rs`; compiled into that module as its `tests` child.

use super::*;

/// The plain arrow (`arrow_01.msf`).
const ARROW: &str = "InitialVelocity 4000.0\nRange 2500.0\nBombRange 20.0\nHomingFlag 1\nHomingStartTime 0.0\nHomingMaxAngle 180.0\nGroup AttachData\n{\nType 1\nFlyType 1\nAttachFile \"arrow_01.mse\"\nTailFlag 1\nTailColor 1726079457d\nTailLength 0.18\nTailSize 1.0\nTailShapeRect 0\n}\n";
const FRAME: f32 = 1.0 / 60.0;

fn script(text: &str) -> Arc<FlyData> {
    Arc::new(FlyData::parse(text.as_bytes(), "").unwrap())
}

fn arrow_to(aim: FlightAim) -> FlyingObject {
    FlyingObject::launch(script(ARROW), Vec3::ZERO, aim, [0.0; 2])
}

/// Flies until the object is gone; how it ended and after how many frames.
fn fly(object: &mut FlyingObject, mut aim_at: impl FnMut(usize) -> FlightAim) -> (FlightProgress, usize) {
    (0..1000).map(|frame| (object.advance(FRAME, aim_at(frame), |_| Some(0.0)), frame + 1)).find(|(progress, _)| matches!(progress, FlightProgress::Burst | FlightProgress::Spent)).expect("it never ended")
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!(actual.distance(expected) < 0.01, "{actual} is not {expected}");
}

#[test]
fn an_arrow_points_and_flies_to_its_target_and_bursts_there() {
    let target = Vec3::new(1000.0, 1000.0, 50.0);
    let mut arrow = arrow_to(FlightAim::Body(target));
    // The model points along -Y; it is turned the way it flies.
    assert_close(arrow.attachment_matrix(0).transform_vector3(Vec3::NEG_Y), target.normalize());
    let (progress, frames) = fly(&mut arrow, |_| FlightAim::Body(target));
    assert_eq!(progress, FlightProgress::Burst);
    // 1415 cm at 4000 cm/s, less the 20 cm the burst reaches (`BombRange`).
    assert_eq!(frames, 21);
}

#[test]
fn an_arrow_follows_a_target_that_walks_away() {
    let target_at = |frame: usize| FlightAim::Body(Vec3::new(1000.0, frame as f32 * 10.0, 0.0));
    assert_eq!(fly(&mut arrow_to(target_at(0)), target_at).0, FlightProgress::Burst);
    // Once the target is gone the arrow keeps its way instead of turning.
    let place_at = |frame: usize| FlightAim::Place(Vec3::new(1000.0, frame as f32 * 10.0, 0.0));
    assert_eq!(fly(&mut arrow_to(place_at(0)), place_at).0, FlightProgress::Spent);
}

#[test]
fn an_arrow_is_spent_at_the_end_of_its_range() {
    let target = FlightAim::Body(Vec3::X * 3000.0);
    let mut arrow = arrow_to(target);
    assert_eq!(fly(&mut arrow, |_| target).0, FlightProgress::Spent);
    assert!(arrow.position().x < 2600.0);
}

#[test]
fn a_slow_frame_does_not_carry_the_arrow_past_its_target() {
    let target = FlightAim::Body(Vec3::X * 500.0);
    assert_eq!(arrow_to(target).advance(1.0, target, |_| None), FlightProgress::Burst);
}

#[test]
fn a_limited_homing_turns_only_so_far_in_a_step() {
    let data = script("InitialVelocity 100.0\nRange 100000.0\nHomingFlag 1\nHomingMaxAngle 5.0\n");
    let mut object = FlyingObject::launch(data, Vec3::ZERO, FlightAim::Place(Vec3::X * 1000.0), [0.0; 2]);
    object.advance(FRAME, FlightAim::Body(Vec3::Y * 1000.0), |_| None);
    let turned_degrees = object.velocity.angle_between(Vec3::X).to_degrees();
    assert!((turned_degrees - 10.0).abs() < 0.1, "{turned_degrees}");
}

#[test]
fn a_piercing_object_bursts_and_flies_on() {
    let data = script("InitialVelocity 1000.0\nRange 2000.0\nPierceCount 1\n");
    let target = FlightAim::Body(Vec3::X * 100.0);
    let mut object = FlyingObject::launch(data, Vec3::ZERO, target, [0.0; 2]);
    assert_eq!(object.advance(0.2, target, |_| None), FlightProgress::Pierced);
    assert_eq!(fly(&mut object, |_| target).0, FlightProgress::Spent);
}

#[test]
fn only_an_object_that_minds_the_ground_bursts_on_it() {
    let aim = FlightAim::Place(Vec3::new(1000.0, 0.0, -500.0));
    let flight_of = |text: &str| FlyingObject::launch(script(text), Vec3::Z * 100.0, aim, [0.0; 2]).advance(0.5, aim, |_| Some(0.0));
    assert_eq!(flight_of("InitialVelocity 1000.0\nRange 5000.0\nHitOnBackground 1\n"), FlightProgress::Burst);
    assert_eq!(flight_of("InitialVelocity 1000.0\nRange 5000.0\n"), FlightProgress::Flying);
}

#[test]
fn the_trail_is_as_long_as_its_time_and_runs_out_to_a_point() {
    let target = FlightAim::Body(Vec3::X * 2400.0);
    let mut arrow = arrow_to(target);
    (0..30).for_each(|_| _ = arrow.advance(FRAME, target, |_| None));
    let (tail, stretches) = arrow.trails().next().unwrap();
    assert_eq!(tail.color, 1_726_079_457);
    assert_eq!(stretches[0].newer, arrow.position());
    let length = stretches[0].newer.distance(stretches.last().unwrap().older);
    // 0.18 s at 4000 cm/s, to a frame.
    assert!((640.0..=720.1).contains(&length), "{length}");
    assert!((stretches[0].newer_size - 1.0).abs() < 1e-4 && stretches.last().unwrap().older_size < 0.12);
}

#[test]
fn a_trail_stretch_faces_the_camera() {
    let stretch = TrailStretch { newer: Vec3::X * 10.0, older: Vec3::ZERO, newer_size: 1.0, older_size: 0.5 };
    let (eye, view) = (Vec3::new(5.0, -100.0, 0.0), Vec3::Y);
    let corners = trail_triangles(&stretch, eye, view);
    assert_eq!(corners.len(), 12);
    assert!(corners.iter().all(|corner| corner.y.abs() < 1e-3), "the band lies across the view");
    let area: f32 = corners.as_chunks::<3>().0.iter().map(|[first, second, third]| (second - first).cross(third - first).length() / 2.0).sum();
    assert!(area > 10.0, "{area}");
    assert!(trail_triangles(&TrailStretch { older: stretch.newer, ..stretch }, eye, view).is_empty());
}

#[test]
fn attachments_circle_the_line_of_flight_by_their_kind() {
    let attachment = |fly_type: i32| {
        let data = script(&format!("InitialVelocity 100.0\nRange 1000.0\nGroup AttachData\n{{\nType 1\nFlyType {fly_type}\nRoll 0.0\nDistance 30.0\nPeriod 1.0\nAmplitude 8.0\n}}\n"));
        data.attachments[0].clone()
    };
    assert_eq!(attachment_offset(&attachment(1), 0.25), Vec3::ZERO);
    assert_close(attachment_offset(&attachment(2), 0.25), Vec3::NEG_Z * 30.0);
    assert_close(attachment_offset(&attachment(3), 0.25), Vec3::NEG_Z * 8.0);
    assert_close(attachment_offset(&attachment(4), 1.0), Vec3::NEG_Z * 8.0 / std::f32::consts::E);
}
