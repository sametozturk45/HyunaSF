//! Mouse and keyboard input written as text, for runs without a window (`--input`): what a user would do with
//! the interface, step by step, through the same doors the window's events come in by.
//!
//! Steps are separated by `;`:
//!
//! | Step | Meaning |
//! |---|---|
//! | `move:x,y` | the pointer goes to this pixel |
//! | `click:x,y` `right-click:x,y` | a press and a release there |
//! | `press-button:left` `release-button:right` | that mouse button (`left` `right` `middle`) goes down, or up, where the pointer is, and stays so |
//! | `drag:right,down` | the mouse itself moves this many pixels while a button turns the camera (the pointer stays) |
//! | `click-actor:race` | a click of the left button on the nearest actor of that race in view |
//! | `shift-click:x,y` | a click with the Shift key held (asks for a part of a stack) |
//! | `type:text` | the keyboard produces these characters |
//! | `key:enter` `key:escape` `key:backspace` `key:up` `key:down` | that key goes down and up (up and down bring back sent chat lines) |
//! | `key:left` `key:right` `key:home` `key:end` `key:delete` | that key goes down and up (they move the caret of an input, or remove the letter after it) |
//! | `key:tab` | the next input of the same window gets the keyboard |
//! | `key:1` ... `key:4` `key:f1` ... `key:f4` | the key of a quick slot goes down and up |
//! | `key:i` `key:k` `key:o` `key:u` `key:m` `key:c` | the key of the inventory, the special inventory, the dragon stones, the wardrobe, the area map, the character window goes down and up |
//! | `talk:race` | the character goes to talk to the nearest NPC of that race (a click on it) |
//! | `answer:n` `answer:button` `answer:close` | the open page of a quest's talk is answered: a click on the entry `n` of its choice (counted from 1), on its button, or the window is closed |
//! | `wait:seconds` | nothing is done for that long (the server's answer to the step before has time to arrive) |
//! | `press:w` `release:w` | that key goes down, or up, and stays so (`w` `a` `s` `d` `q` `e` `space` `shift` `control` and the keys above): `press:control;key:g;release:control` mounts and dismounts |

use anyhow::{Context, Result, bail};
use glam::Vec2;
use hyunasf_render::GpuContext;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use super::game_client::GameClient;
use super::quest_dialogue::DialogueAnswer;

/// The keys a `key:` step can name.
const NAMED_KEYS: [(&str, KeyCode); 35] = [
    ("c", KeyCode::KeyC),
    ("m", KeyCode::KeyM),
    ("i", KeyCode::KeyI),
    ("k", KeyCode::KeyK),
    ("o", KeyCode::KeyO),
    ("u", KeyCode::KeyU),
    ("enter", KeyCode::Enter),
    ("tab", KeyCode::Tab),
    ("escape", KeyCode::Escape),
    ("backspace", KeyCode::Backspace),
    ("up", KeyCode::ArrowUp),
    ("down", KeyCode::ArrowDown),
    ("left", KeyCode::ArrowLeft),
    ("right", KeyCode::ArrowRight),
    ("home", KeyCode::Home),
    ("end", KeyCode::End),
    ("delete", KeyCode::Delete),
    ("w", KeyCode::KeyW),
    ("a", KeyCode::KeyA),
    ("s", KeyCode::KeyS),
    ("d", KeyCode::KeyD),
    ("q", KeyCode::KeyQ),
    ("e", KeyCode::KeyE),
    ("space", KeyCode::Space),
    ("shift", KeyCode::ShiftLeft),
    ("control", KeyCode::ControlLeft),
    ("g", KeyCode::KeyG),
    ("1", KeyCode::Digit1),
    ("2", KeyCode::Digit2),
    ("3", KeyCode::Digit3),
    ("4", KeyCode::Digit4),
    ("f1", KeyCode::F1),
    ("f2", KeyCode::F2),
    ("f3", KeyCode::F3),
    ("f4", KeyCode::F4),
];

/// One thing the user does.
#[derive(Debug, Clone, PartialEq)]
pub enum InputStep {
    Move(Vec2),
    Click { position: Vec2, button: MouseButton, with_shift: bool },
    /// The mouse button goes down where the pointer is and stays down, or comes up.
    HoldButton { button: MouseButton, pressed: bool },
    /// The mouse itself moves by this many pixels, as it does while the pointer is held in place.
    Drag(Vec2),
    /// A left click on the nearest actor of this race that is in view.
    ClickActor(u32),
    Type(String),
    Key(KeyCode),
    /// The key goes down and stays down, or comes up.
    Hold { key: KeyCode, pressed: bool },
    /// The user clicks the nearest NPC of this race to talk to it.
    Talk(u32),
    /// The user answers the open page of a quest's talk.
    Answer(DialogueAnswer),
    /// The user waits this many seconds before the next step.
    Wait(f32),
}

impl InputStep {
    fn parse(step: &str) -> Result<Self> {
        let (action, argument) = step.split_once(':').with_context(|| format!("adım `eylem:değer` biçiminde olmalı: {step}"))?;
        let position = || -> Result<Vec2> {
            let parts: Vec<f32> = argument.split(',').map(|part| part.trim().parse()).collect::<Result<_, _>>().with_context(|| format!("{action} iki sayı bekliyor (x,y): {argument}"))?;
            let [x, y] = parts[..] else { bail!("{action} iki sayı bekliyor (x,y): {argument}") };
            Ok(Vec2::new(x, y))
        };
        let named_key = || NAMED_KEYS.iter().find(|(name, _)| *name == argument.trim()).map(|(_, key)| *key).with_context(|| format!("bilinmeyen tuş: {argument}"));
        let named_button = || match argument.trim() {
            "left" => Ok(MouseButton::Left),
            "right" => Ok(MouseButton::Right),
            "middle" => Ok(MouseButton::Middle),
            other => bail!("bilinmeyen fare düğmesi: {other}"),
        };
        Ok(match action.trim() {
            "move" => Self::Move(position()?),
            "click" => Self::Click { position: position()?, button: MouseButton::Left, with_shift: false },
            "right-click" => Self::Click { position: position()?, button: MouseButton::Right, with_shift: false },
            "shift-click" => Self::Click { position: position()?, button: MouseButton::Left, with_shift: true },
            "press-button" => Self::HoldButton { button: named_button()?, pressed: true },
            "release-button" => Self::HoldButton { button: named_button()?, pressed: false },
            "drag" => Self::Drag(position()?),
            "click-actor" => Self::ClickActor(argument.trim().parse().with_context(|| format!("click-actor bir ırk numarası bekliyor: {argument}"))?),
            "type" => Self::Type(argument.to_owned()),
            "key" => Self::Key(named_key()?),
            "press" => Self::Hold { key: named_key()?, pressed: true },
            "release" => Self::Hold { key: named_key()?, pressed: false },
            "talk" => Self::Talk(argument.trim().parse().with_context(|| format!("talk bir ırk numarası bekliyor: {argument}"))?),
            "answer" => Self::Answer(match argument.trim() {
                "button" => DialogueAnswer::Button,
                "close" => DialogueAnswer::Close,
                entry => DialogueAnswer::Choice(entry.parse::<usize>().ok().and_then(|entry| entry.checked_sub(1)).with_context(|| format!("answer bir seçenek numarası (1'den), `button` ya da `close` bekliyor: {argument}"))?),
            }),
            "wait" => Self::Wait(argument.trim().parse::<f32>().ok().filter(|seconds| seconds.is_finite() && *seconds >= 0.0).with_context(|| format!("wait bir saniye sayısı bekliyor: {argument}"))?),
            other => bail!("bilinmeyen girdi adımı: {other}"),
        })
    }

    /// Does the step to `client`. A click needs the pointer to be where it is already (a frame drawn since the
    /// screens last changed), as in a window.
    pub fn apply(&self, client: &mut GameClient, context: &GpuContext) {
        match self {
            Self::Move(position) => client.pointer_moved(Some(*position)),
            Self::Click { position, button, with_shift } => {
                client.pointer_moved(Some(*position));
                if *with_shift {
                    client.key_changed(KeyCode::ShiftLeft, true);
                }
                client.mouse_button_changed(*button, true);
                client.mouse_button_changed(*button, false);
                if *with_shift {
                    client.key_changed(KeyCode::ShiftLeft, false);
                }
            }
            Self::HoldButton { button, pressed } => client.mouse_button_changed(*button, *pressed),
            Self::Drag(distance) => client.mouse_moved(*distance),
            Self::ClickActor(race) => match client.scene().nearest_actor_in_view(context, *race) {
                Some(position) => Self::Click { position, button: MouseButton::Left, with_shift: false }.apply(client, context),
                None => println!("girdi: görüşte {race} ırkından varlık yok"),
            },
            Self::Type(text) => client.text_typed(text),
            Self::Key(key) => {
                client.key_changed(*key, true);
                client.key_changed(*key, false);
            }
            Self::Hold { key, pressed } => client.key_changed(*key, *pressed),
            Self::Talk(race) => {
                client.talk_to_nearest(*race);
            }
            Self::Answer(answer) => client.answer_quest_talk(*answer),
            // Waiting is the caller's part: it keeps the game running for [`Self::wait_seconds`].
            Self::Wait(_) => {}
        }
    }

    /// How long the game has to run after this step before the next one is done.
    pub fn wait_seconds(&self) -> f32 {
        if let Self::Wait(seconds) = self { *seconds } else { 0.0 }
    }
}

/// Reads the steps of an input script.
pub fn parse_input_script(script: &str) -> Result<Vec<InputStep>> {
    script.split(';').map(str::trim).filter(|step| !step.is_empty()).map(InputStep::parse).collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/scripted_input.rs"]
mod tests;
