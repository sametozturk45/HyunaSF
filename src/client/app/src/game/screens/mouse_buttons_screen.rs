//! The two buttons at the bottom that show and choose what the left and the right mouse button do.
//!
//! In the old client they are parts of the task bar, and the choices are two small windows of their own (`uitaskbar.py`:
//! `ToggleLeftMouseButtonModeWindow`, `SelectMouseButtonEvent`; `mousebuttonwindow.py`, `rightmousebuttonwindow.py`).
//! Here all of it is one screen, so that a theme whose task bar has no place for them shows them too. A click on a button
//! opens its choices and a second one closes them; choosing closes them as well. The old client's choice "use a skill"
//! for the right button is missing: the client has no chosen skill yet.

use anyhow::Result;
use hyunasf_ui::{InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::mouse_controls::{MouseAction, MouseActions, WorldButton};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "mouse-buttons";

/// The parts that belong to one mouse button.
struct ButtonParts {
    button: WorldButton,
    /// The button that shows the action (it carries the action's name as its class) and opens the choices.
    button_id: &'static str,
    /// The tooltip that names the action; a theme may leave it out.
    tooltip_id: &'static str,
    /// The part around the choices.
    choices_id: &'static str,
    /// The button of each choice.
    choices: &'static [(&'static str, MouseAction)],
}

const LEFT_PARTS: ButtonParts = ButtonParts {
    button: WorldButton::Left,
    button_id: "left-mouse-button",
    tooltip_id: "left-mouse-tooltip",
    choices_id: "left-choices",
    choices: &[("left-move-and-attack", MouseAction::MoveAndAttack), ("left-automatic-attack", MouseAction::AutomaticAttack), ("left-camera", MouseAction::Camera)],
};
const RIGHT_PARTS: ButtonParts = ButtonParts {
    button: WorldButton::Right,
    button_id: "right-mouse-button",
    tooltip_id: "right-mouse-tooltip",
    choices_id: "right-choices",
    choices: &[("right-move-and-attack", MouseAction::MoveAndAttack), ("right-camera", MouseAction::Camera)],
};
const PARTS: [&ButtonParts; 2] = [&LEFT_PARTS, &RIGHT_PARTS];

/// The text that names an action (`uitaskbar.py`, `EVENT_NAME` texts).
const fn name_key(action: MouseAction) -> &'static str {
    match action {
        MouseAction::MoveAndAttack => "TASKBAR_ATTACK",
        MouseAction::AutomaticAttack => "TASKBAR_AUTO",
        MouseAction::Camera => "TASKBAR_CAMERA",
    }
}

/// The player chose what a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseActionChoice {
    pub button: WorldButton,
    pub action: MouseAction,
}

pub struct MouseButtonsScreen {
    handle: ScreenHandle,
    actions: MouseActions,
    /// The button whose choices are open.
    open_choices: Option<WorldButton>,
}

impl MouseButtonsScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: PARTS.into_iter().flat_map(|parts| [parts.button_id, parts.choices_id].into_iter().chain(parts.choices.iter().map(|(id, _)| *id))).collect() }
    }

    /// Reads the screen from the theme in use. It is a fixture: always there, and the Escape key does not close it.
    pub fn open(host: &mut InterfaceHost, actions: MouseActions) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, actions, open_choices: None };
        screen.refresh(host);
        Ok(screen)
    }

    /// Shows what the buttons do now.
    pub fn set_actions(&mut self, host: &mut InterfaceHost, actions: MouseActions) {
        if self.actions != actions {
            self.actions = actions;
            self.refresh(host);
        }
    }

    /// Acts on a click on one of the screen's buttons; events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<MouseActionChoice> {
        let InterfaceEvent::ButtonClicked { screen, button: clicked } = event else { return None };
        if *screen != self.handle {
            return None;
        }
        let clicked_id = host.desktop.view(self.handle).and_then(|view| view.id_of(*clicked))?;
        let toggled = PARTS.into_iter().find(|parts| parts.button_id == clicked_id).map(|parts| parts.button);
        let chosen = PARTS.into_iter().find_map(|parts| parts.choices.iter().find(|(id, _)| *id == clicked_id).map(|(_, action)| MouseActionChoice { button: parts.button, action: *action }));
        self.open_choices = toggled.filter(|button| self.open_choices != Some(*button));
        self.refresh(host);
        chosen
    }

    /// The screen in one line, for runs without a window.
    pub fn summary(&self) -> String {
        format!("sol {} · sağ {} · seçenekler {}", self.actions.left.name(), self.actions.right.name(), match self.open_choices {
            Some(WorldButton::Left) => "sol açık",
            Some(_) => "sağ açık",
            None => "kapalı",
        })
    }
}

impl ThemedScreen for MouseButtonsScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        for (parts, action) in [(&LEFT_PARTS, self.actions.left), (&RIGHT_PARTS, self.actions.right)] {
            let action_name = host.texts().get(name_key(action)).unwrap_or(name_key(action)).to_owned();
            let Some(view) = host.desktop.view_mut(self.handle) else { return };
            for (choice_id, choice) in parts.choices {
                view.set_class(parts.button_id, choice.name(), *choice == action);
                view.set_selected(choice_id, *choice == action);
            }
            view.set_text(parts.tooltip_id, action_name);
            view.set_hidden(parts.choices_id, self.open_choices != Some(parts.button));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/mouse_buttons_screen.rs"]
mod tests;
