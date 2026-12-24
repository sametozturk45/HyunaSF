//! Unit tests of `src/client/app/src/game/scripted_input.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_script_is_read_step_by_step() {
    let steps = parse_input_script("move:10,20; shift-click:1447,745;type:5 ;key:enter; right-click:3,4;click:1,2;").unwrap();
    assert_eq!(
        steps,
        [
            InputStep::Move(Vec2::new(10.0, 20.0)),
            InputStep::Click { position: Vec2::new(1447.0, 745.0), button: MouseButton::Left, with_shift: true },
            InputStep::Type("5".to_owned()),
            InputStep::Key(KeyCode::Enter),
            InputStep::Click { position: Vec2::new(3.0, 4.0), button: MouseButton::Right, with_shift: false },
            InputStep::Click { position: Vec2::new(1.0, 2.0), button: MouseButton::Left, with_shift: false },
        ]
    );
    assert!(parse_input_script("").unwrap().is_empty());
}

#[test]
fn mistakes_in_a_script_are_refused() {
    for script in ["click", "click:1", "click:a,b", "jump:1,2", "key:f13"] {
        assert!(parse_input_script(script).is_err(), "{script}");
    }
}

#[test]
fn keys_can_be_held_down_and_let_go() {
    let steps = parse_input_script("press:space;press:d;release:d").unwrap();
    assert_eq!(steps, [InputStep::Hold { key: KeyCode::Space, pressed: true }, InputStep::Hold { key: KeyCode::KeyD, pressed: true }, InputStep::Hold { key: KeyCode::KeyD, pressed: false }]);
    assert!(parse_input_script("press:f13").is_err());
}

#[test]
fn a_wait_lets_time_pass_between_two_steps() {
    let steps = parse_input_script("key:f1;wait:1.5;key:f1").unwrap();
    assert_eq!(steps, [InputStep::Key(KeyCode::F1), InputStep::Wait(1.5), InputStep::Key(KeyCode::F1)]);
    assert_eq!(steps.iter().map(InputStep::wait_seconds).collect::<Vec<_>>(), [0.0, 1.5, 0.0], "only a wait takes time of its own");
    for script in ["wait:", "wait:soon", "wait:-1", "wait:inf"] {
        assert!(parse_input_script(script).is_err(), "{script}");
    }
}

#[test]
fn the_keys_of_the_windows_can_be_named() {
    let steps = parse_input_script("key:c;key:i;key:k;key:m;key:o").unwrap();
    assert_eq!(steps, [InputStep::Key(KeyCode::KeyC), InputStep::Key(KeyCode::KeyI), InputStep::Key(KeyCode::KeyK), InputStep::Key(KeyCode::KeyM), InputStep::Key(KeyCode::KeyO)]);
    // `J` opened the special inventory before `K` did (2026-12-18); it is no key of a window any more.
    assert!(parse_input_script("key:j").is_err());
}

#[test]
fn talking_to_somebody_and_answering_a_quest_are_steps() {
    let steps = parse_input_script("talk:9006;answer:2;answer:button;answer:close").unwrap();
    assert_eq!(steps, [InputStep::Talk(9006), InputStep::Answer(DialogueAnswer::Choice(1)), InputStep::Answer(DialogueAnswer::Button), InputStep::Answer(DialogueAnswer::Close)]);
    // The entries of a choice are counted from one, as the player sees them.
    for script in ["talk:old woman", "answer:0", "answer:yes", "answer:-1"] {
        assert!(parse_input_script(script).is_err(), "{script}");
    }
}

#[test]
fn a_key_can_be_pressed_with_control_held() {
    let steps = parse_input_script("press:control;key:g;release:control").unwrap();
    assert_eq!(steps, [InputStep::Hold { key: KeyCode::ControlLeft, pressed: true }, InputStep::Key(KeyCode::KeyG), InputStep::Hold { key: KeyCode::ControlLeft, pressed: false }]);
}

#[test]
fn a_mouse_button_can_be_held_while_the_mouse_moves() {
    let steps = parse_input_script("press-button:right;drag:120,-30;release-button:right;click-actor:101").unwrap();
    assert_eq!(steps, [InputStep::HoldButton { button: MouseButton::Right, pressed: true }, InputStep::Drag(Vec2::new(120.0, -30.0)), InputStep::HoldButton { button: MouseButton::Right, pressed: false }, InputStep::ClickActor(101)]);
    for script in ["press-button:side", "drag:left", "click-actor:wolf"] {
        assert!(parse_input_script(script).is_err(), "{script}");
    }
}
