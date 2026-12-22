//! What the mouse buttons do in the world, as the old client has it (`PythonPlayerInputMouse.cpp`,
//! `NEW_SetMouseState`): the player chooses for the left and for the right button whether it walks and attacks,
//! attacks until the opponent falls, or turns the camera. The middle button always turns the camera.
//!
//! While a button turns the camera the pointer stays where the button went down (`CCamera::Drag`); a button that goes up
//! again without having turned anything was a click, which only selects who is under the pointer.
//!
//! Pure state: buttons, pointer positions and distances come in; what they mean goes out. The window hides and holds the
//! real pointer for as long as [`MouseControls::camera_anchor`] names a place.
//!
//! Not here: using the chosen skill with a click (`MBF_SKILL`), and attacking on the spot with a Control key held.

use glam::Vec2;

/// How far the mouse may move, in pixels, before a button that turns the camera is no click any more
/// (`CCamera::EndDrag`: the way times the resistance 0.3 stays below 1).
const LONGEST_CLICK_WAY: f32 = 1.0 / 0.3;

/// A mouse button that means something in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldButton {
    Left,
    Right,
    Middle,
}

/// What a mouse button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    /// Walks where the pointer is, and attacks the opponent under it for as long as the button is held (`MBF_SMART`).
    MoveAndAttack,
    /// The same, but an attack goes on without the button until the opponent falls (`MBF_AUTO`).
    AutomaticAttack,
    /// Turns the camera (`MBF_CAMERA`).
    Camera,
}

impl MouseAction {
    /// What the left button and the right one can be told to do, in the order the choices are shown
    /// (`mousebuttonwindow.py`, `rightmousebuttonwindow.py`).
    pub const OF_LEFT_BUTTON: [Self; 3] = [Self::MoveAndAttack, Self::AutomaticAttack, Self::Camera];
    pub const OF_RIGHT_BUTTON: [Self; 2] = [Self::MoveAndAttack, Self::Camera];

    /// The action's name in the settings file and in the classes of theme files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::MoveAndAttack => "move-and-attack",
            Self::AutomaticAttack => "automatic-attack",
            Self::Camera => "camera",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::OF_LEFT_BUTTON.into_iter().find(|action| action.name() == name)
    }
}

/// What the player chose for the two buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseActions {
    pub left: MouseAction,
    pub right: MouseAction,
}

impl Default for MouseActions {
    /// `uitaskbar.py`, `__LoadMouseSettings` without a settings file.
    fn default() -> Self {
        Self { left: MouseAction::MoveAndAttack, right: MouseAction::Camera }
    }
}

impl MouseActions {
    /// Gives `button` another action. An action the button does not offer, and the middle button, change nothing.
    pub fn choose(&mut self, button: WorldButton, action: MouseAction) {
        match button {
            WorldButton::Left => self.left = action,
            WorldButton::Right if MouseAction::OF_RIGHT_BUTTON.contains(&action) => self.right = action,
            WorldButton::Right | WorldButton::Middle => {}
        }
    }

    fn of(&self, button: WorldButton) -> MouseAction {
        match button {
            WorldButton::Left => self.left,
            WorldButton::Right => self.right,
            WorldButton::Middle => MouseAction::Camera,
        }
    }
}

/// What a button that went down or up means for the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MouseOrder {
    /// Go to, attack, pick up or talk to what is at this place of the screen. An automatic attack goes on without the
    /// button: the button may be up again before anybody looks up who is there.
    Act { position: Vec2, is_automatic: bool },
    /// Only select who is at this place of the screen.
    Select(Vec2),
}

/// A button is held that turns the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CameraTurn {
    button: WorldButton,
    /// Where the pointer stays.
    anchor: Vec2,
    way: f32,
}

/// A button is held that walks and attacks.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldOrder {
    button: WorldButton,
    /// Whom the button went down on.
    opponent: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MouseControls {
    pub actions: MouseActions,
    camera_turn: Option<CameraTurn>,
    held_order: Option<HeldOrder>,
    /// Whom the character attacks until one of them falls (`m_dwAutoAttackTargetVID`).
    automatic_opponent: Option<u32>,
}

impl MouseControls {
    pub fn new(actions: MouseActions) -> Self {
        Self { actions, ..Self::default() }
    }

    /// `button` went down over the world with the pointer at `position`.
    pub fn button_pressed(&mut self, button: WorldButton, position: Vec2) -> Option<MouseOrder> {
        match self.actions.of(button) {
            MouseAction::Camera => {
                // A second button does not move the place the first one holds the pointer at.
                self.camera_turn.get_or_insert(CameraTurn { button, anchor: position, way: 0.0 });
                None
            }
            action => {
                self.held_order = Some(HeldOrder { button, opponent: None });
                Some(MouseOrder::Act { position, is_automatic: action == MouseAction::AutomaticAttack })
            }
        }
    }

    /// `button` went up. It ends what it began, whatever it was told to do meanwhile.
    pub fn button_released(&mut self, button: WorldButton) -> Option<MouseOrder> {
        self.held_order = self.held_order.filter(|order| order.button != button);
        let turn = self.camera_turn.take_if(|turn| turn.button == button)?;
        (turn.way < LONGEST_CLICK_WAY).then_some(MouseOrder::Select(turn.anchor))
    }

    /// The mouse moved by `distance` pixels. Returns the distance the camera is to turn by; `None` while no button turns
    /// it.
    pub fn mouse_moved(&mut self, distance: Vec2) -> Option<Vec2> {
        let turn = self.camera_turn.as_mut()?;
        turn.way += distance.length();
        Some(distance)
    }

    /// Where the pointer has to stay; `None` while it is free.
    pub fn camera_anchor(&self) -> Option<Vec2> {
        self.camera_turn.map(|turn| turn.anchor)
    }

    /// Whether a button is held that walks the character to the pointer.
    pub fn is_order_held(&self) -> bool {
        self.held_order.is_some()
    }

    /// The last press fell on an opponent: the character keeps attacking it while the button is held, and an automatic
    /// attack until it falls.
    pub fn opponent_was_pressed(&mut self, vid: u32, is_automatic: bool) {
        self.automatic_opponent = is_automatic.then_some(vid);
        if let Some(order) = &mut self.held_order {
            order.opponent = Some(vid);
        }
    }

    /// Attacks `vid` until it falls, without any button (scripted runs).
    pub fn attack_until_it_falls(&mut self, vid: u32) {
        self.automatic_opponent = Some(vid);
    }

    /// The player wants something else: the attack that goes on by itself is over.
    pub fn stop_automatic_attack(&mut self) {
        self.automatic_opponent = None;
    }

    /// Whom the character is to attack right now. Opponents that `is_opponent` does not know any more are forgotten.
    pub fn attacked_opponent(&mut self, is_opponent: impl Fn(u32) -> bool) -> Option<u32> {
        self.automatic_opponent = self.automatic_opponent.filter(|vid| is_opponent(*vid));
        if let Some(order) = &mut self.held_order {
            order.opponent = order.opponent.filter(|vid| is_opponent(*vid));
        }
        self.held_order.and_then(|order| order.opponent).or(self.automatic_opponent)
    }

    /// Every button counts as up (the window lost the keyboard and the mouse); an attack that goes on by itself does.
    pub fn release_buttons(&mut self) {
        self.camera_turn = None;
        self.held_order = None;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/mouse_controls.rs"]
mod tests;
