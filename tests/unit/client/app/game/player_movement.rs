//! Unit tests of `src/client/app/src/game/player_movement.rs`; compiled into that module as its `tests` child.

use super::*;

const SPEED: f32 = 450.0;

fn open_ground(_: Vec2) -> bool {
    true
}

#[test]
fn players_run_four_and_a_half_metres_a_second() {
    assert!((run_speed(100.0) - 450.0).abs() < 1e-3);
    assert!((run_speed(200.0) - 900.0).abs() < 1e-3);
}

#[test]
fn held_keys_move_the_character_and_report_start_progress_and_stop() {
    let mut movement = PlayerMovement::new(Vec2::new(1000.0, 1000.0), 0.0);
    let east = MovementIntent { direction: Vec2::X, new_destination: None };
    // The first step is reported at once.
    assert_eq!(movement.advance(0.1, east, SPEED, 0.1, open_ground), Some(MovementReport::Walking { x: 1045, y: 1000, rotation: 18 }));
    // The next one only after the report interval.
    assert_eq!(movement.advance(0.1, east, SPEED, 0.2, open_ground), None);
    assert!(matches!(movement.advance(0.1, east, SPEED, 0.35, open_ground), Some(MovementReport::Walking { x: 1135, .. })));
    assert!(movement.is_moving());
    // Releasing the keys stops and reports once.
    assert_eq!(movement.advance(0.1, MovementIntent::default(), SPEED, 0.4, open_ground), Some(MovementReport::Stopped { x: 1135, y: 1000, rotation: 18 }));
    assert_eq!(movement.advance(0.1, MovementIntent::default(), SPEED, 0.5, open_ground), None);
}

#[test]
fn a_clicked_destination_is_walked_to_and_not_overshot() {
    let mut movement = PlayerMovement::new(Vec2::ZERO, 0.0);
    let click = MovementIntent { direction: Vec2::ZERO, new_destination: Some(Vec2::new(0.0, 100.0)) };
    assert!(movement.advance(0.1, click, SPEED, 0.0, open_ground).is_some());
    assert_eq!(movement.position, Vec2::new(0.0, 45.0));
    movement.advance(1.0, MovementIntent::default(), SPEED, 1.0, open_ground);
    assert_eq!(movement.position, Vec2::new(0.0, 100.0));
    assert!(matches!(movement.advance(0.1, MovementIntent::default(), SPEED, 1.1, open_ground), Some(MovementReport::Stopped { x: 0, y: 100, rotation: 0 })));
    assert!(movement.destination().is_none());
}

#[test]
fn keys_cancel_a_clicked_destination() {
    let mut movement = PlayerMovement::new(Vec2::ZERO, 0.0);
    movement.advance(0.1, MovementIntent { direction: Vec2::ZERO, new_destination: Some(Vec2::new(0.0, 5000.0)) }, SPEED, 0.0, open_ground);
    movement.advance(0.1, MovementIntent { direction: Vec2::X, new_destination: None }, SPEED, 0.1, open_ground);
    assert!(movement.destination().is_none());
    assert_eq!(movement.facing_degrees, 90.0);
}

#[test]
fn blocked_ground_is_slid_along_or_stops_the_character() {
    // A wall east of x = 100.
    let wall = |position: Vec2| position.x < 100.0;
    let mut movement = PlayerMovement::new(Vec2::new(90.0, 0.0), 0.0);
    let north_east = MovementIntent { direction: Vec2::new(1.0, 1.0), new_destination: None };
    movement.advance(0.1, north_east, SPEED, 0.0, wall);
    // The x part of the step is refused, the y part is walked.
    assert_eq!(movement.position.x, 90.0);
    assert!(movement.position.y > 30.0);
    // Straight into the wall: no step, and the walk ends.
    let east = MovementIntent { direction: Vec2::X, new_destination: None };
    assert!(matches!(movement.advance(0.1, east, SPEED, 0.5, wall), Some(MovementReport::Stopped { .. })));
    assert!(!movement.is_moving());
}

#[test]
fn a_carried_character_moves_without_a_report_unless_the_place_is_refused() {
    let mut movement = PlayerMovement::new(Vec2::ZERO, 0.0);
    assert!(movement.carry(Vec2::new(0.0, 40.0), open_ground));
    assert_eq!(movement.position, Vec2::new(0.0, 40.0));
    assert!(!movement.is_moving(), "being carried is not walking");
    assert!(!movement.carry(Vec2::new(0.0, 40.0), |_| false));
    assert_eq!(movement.position, Vec2::new(0.0, 40.0));
}

#[test]
fn a_character_led_by_something_else_stops_is_placed_and_reports_where_it_stands() {
    let mut movement = PlayerMovement::new(Vec2::new(1000.0, 1000.0), 0.0);
    // Standing still there is nothing to tell; a walking character reports that it stopped, once.
    assert_eq!(movement.stop(0.0), None);
    movement.advance(0.1, MovementIntent { direction: Vec2::ZERO, new_destination: Some(Vec2::new(2000.0, 1000.0)) }, SPEED, 0.1, open_ground);
    assert_eq!(movement.stop(0.2), Some(MovementReport::Stopped { x: 1045, y: 1000, rotation: 18 }));
    assert_eq!((movement.is_moving(), movement.destination(), movement.stop(0.3)), (false, None, None));
    // Placed elsewhere it stands there, says nothing by itself and reports the place when asked.
    movement.place(Vec2::new(1500.0, 1200.0), 180.0);
    assert_eq!((movement.position, movement.is_moving()), (Vec2::new(1500.0, 1200.0), false));
    assert_eq!(movement.advance(0.1, MovementIntent::default(), SPEED, 0.4, open_ground), None);
    assert_eq!(movement.standing_report(0.5), MovementReport::Stopped { x: 1500, y: 1200, rotation: 36 });
}

#[test]
fn a_rider_is_as_fast_as_the_run_of_its_mount() {
    assert_eq!(riding_speed(884.0, 100.0), 884.0);
    assert_eq!(riding_speed(884.0, 150.0), 1326.0);
}
