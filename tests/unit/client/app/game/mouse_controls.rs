//! Unit tests of `src/client/app/src/game/mouse_controls.rs`; compiled into that module as its `tests` child.

use super::*;

const PLACE: Vec2 = Vec2::new(300.0, 200.0);
const WOLF: u32 = 7;

fn controls(left: MouseAction, right: MouseAction) -> MouseControls {
    MouseControls::new(MouseActions { left, right })
}

#[test]
fn at_first_the_left_button_walks_and_the_right_one_turns_the_camera() {
    let mut controls = MouseControls::default();
    assert_eq!(controls.button_pressed(WorldButton::Left, PLACE), Some(MouseOrder::Act { position: PLACE, is_automatic: false }));
    assert!(controls.is_order_held() && controls.camera_anchor().is_none());
    assert_eq!(controls.button_released(WorldButton::Left), None);
    assert!(!controls.is_order_held());
    assert_eq!(controls.button_pressed(WorldButton::Right, PLACE), None);
    assert_eq!(controls.camera_anchor(), Some(PLACE));
}

#[test]
fn the_pointer_stays_where_the_turn_began_until_that_button_goes_up() {
    let mut controls = MouseControls::default();
    assert_eq!(controls.mouse_moved(Vec2::new(50.0, 0.0)), None, "no button turns the camera yet");
    controls.button_pressed(WorldButton::Right, PLACE);
    assert_eq!(controls.mouse_moved(Vec2::new(50.0, -20.0)), Some(Vec2::new(50.0, -20.0)));
    controls.button_pressed(WorldButton::Middle, Vec2::ZERO);
    controls.button_released(WorldButton::Middle);
    assert_eq!(controls.camera_anchor(), Some(PLACE), "a second button neither moves nor ends it");
    assert_eq!(controls.button_released(WorldButton::Right), None, "a turn is no click");
    assert_eq!(controls.camera_anchor(), None);
}

#[test]
fn a_camera_button_that_turned_nothing_selects_who_is_there() {
    let mut controls = MouseControls::default();
    controls.button_pressed(WorldButton::Right, PLACE);
    controls.mouse_moved(Vec2::new(2.0, 0.0));
    assert_eq!(controls.button_released(WorldButton::Right), Some(MouseOrder::Select(PLACE)), "a trembling hand still clicks");
    controls.button_pressed(WorldButton::Right, PLACE);
    controls.mouse_moved(Vec2::new(40.0, 0.0));
    controls.mouse_moved(Vec2::new(-40.0, 0.0));
    assert_eq!(controls.button_released(WorldButton::Right), None, "there and back again is a turn");
}

#[test]
fn an_attack_lasts_as_long_as_the_button() {
    let mut controls = MouseControls::default();
    controls.button_pressed(WorldButton::Left, PLACE);
    controls.opponent_was_pressed(WOLF, false);
    assert_eq!(controls.attacked_opponent(|_| true), Some(WOLF));
    controls.button_released(WorldButton::Left);
    assert_eq!(controls.attacked_opponent(|_| true), None);
}

#[test]
fn an_automatic_attack_goes_on_until_the_opponent_falls() {
    let mut controls = controls(MouseAction::AutomaticAttack, MouseAction::Camera);
    assert_eq!(controls.button_pressed(WorldButton::Left, PLACE), Some(MouseOrder::Act { position: PLACE, is_automatic: true }));
    // The button is up again before the world was asked who is there.
    controls.button_released(WorldButton::Left);
    controls.opponent_was_pressed(WOLF, true);
    controls.release_buttons();
    assert_eq!(controls.attacked_opponent(|vid| vid == WOLF), Some(WOLF));
    assert_eq!(controls.attacked_opponent(|_| false), None);
    assert_eq!(controls.attacked_opponent(|_| true), None, "somebody who fell is not attacked again");
}

#[test]
fn another_order_ends_an_automatic_attack() {
    let mut controls = controls(MouseAction::AutomaticAttack, MouseAction::Camera);
    controls.opponent_was_pressed(WOLF, true);
    controls.stop_automatic_attack();
    assert_eq!(controls.attacked_opponent(|_| true), None);
}

#[test]
fn a_button_told_something_else_while_held_still_ends_what_it_began() {
    let mut controls = MouseControls::default();
    controls.button_pressed(WorldButton::Right, PLACE);
    controls.actions.choose(WorldButton::Right, MouseAction::MoveAndAttack);
    controls.button_released(WorldButton::Right);
    assert_eq!(controls.camera_anchor(), None);
}

#[test]
fn a_button_takes_only_the_actions_it_offers() {
    let mut actions = MouseActions::default();
    actions.choose(WorldButton::Right, MouseAction::AutomaticAttack);
    actions.choose(WorldButton::Middle, MouseAction::MoveAndAttack);
    assert_eq!(actions, MouseActions::default());
    actions.choose(WorldButton::Left, MouseAction::Camera);
    assert_eq!(actions.left, MouseAction::Camera);
    for action in MouseAction::OF_LEFT_BUTTON {
        assert_eq!(MouseAction::from_name(action.name()), Some(action));
    }
}
