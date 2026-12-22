//! Unit tests of `src/client/app/src/game/screens/mouse_buttons_screen.rs`; compiled into that module as its `tests`
//! child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PointerButton};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes without a renderer; the pictures of the buttons are 32 pixels wide.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

/// The themes with this screen, and one that borrows it.
const THEME_NAMES: [&str; 3] = ["classic", "modern", "obsidian"];

fn opened(theme_name: &str) -> (InterfaceHost, MouseButtonsScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let screen = MouseButtonsScreen::open(&mut host, MouseActions::default()).unwrap();
    (host, screen)
}

/// Clicks the middle of the part `id` and returns what the logic makes of it.
fn click(host: &mut InterfaceHost, screen: &mut MouseButtonsScreen, id: &str) -> Vec<MouseActionChoice> {
    host.desktop.layout(InterfaceSurface { viewport_size: [1600.0, 900.0], scale: 1.0 }, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    host.desktop.pointer_moved(Some([rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5]));
    host.desktop.pointer_button_changed(PointerButton::Primary, true);
    host.desktop.pointer_button_changed(PointerButton::Primary, false);
    host.desktop.take_events().iter().filter_map(|event| screen.handle_event(host, event)).collect()
}

fn has_class(host: &InterfaceHost, screen: &MouseButtonsScreen, id: &str, action: MouseAction) -> bool {
    host.desktop.view(screen.handle).unwrap().has_class(id, action.name())
}

#[test]
fn a_choice_is_opened_made_and_shown_in_every_theme() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = opened(theme_name);
        assert!(has_class(&host, &screen, "right-mouse-button", MouseAction::Camera), "{theme_name}");
        assert!(click(&mut host, &mut screen, "left-automatic-attack").is_empty(), "{theme_name}: closed choices cannot be clicked");
        assert!(click(&mut host, &mut screen, "left-mouse-button").is_empty());
        assert_eq!(screen.open_choices, Some(WorldButton::Left), "{theme_name}");
        let choice = MouseActionChoice { button: WorldButton::Left, action: MouseAction::AutomaticAttack };
        assert_eq!(click(&mut host, &mut screen, "left-automatic-attack"), [choice], "{theme_name}");
        assert_eq!(screen.open_choices, None, "{theme_name}: choosing closes the choices");
        screen.set_actions(&mut host, MouseActions { left: choice.action, ..MouseActions::default() });
        assert!(has_class(&host, &screen, "left-mouse-button", MouseAction::AutomaticAttack) && !has_class(&host, &screen, "left-mouse-button", MouseAction::MoveAndAttack), "{theme_name}");
    }
}

#[test]
fn a_second_click_closes_the_choices_and_only_one_side_is_open() {
    let (mut host, mut screen) = opened("classic");
    click(&mut host, &mut screen, "right-mouse-button");
    assert_eq!(screen.open_choices, Some(WorldButton::Right));
    click(&mut host, &mut screen, "left-mouse-button");
    assert_eq!(screen.open_choices, Some(WorldButton::Left));
    click(&mut host, &mut screen, "left-mouse-button");
    assert_eq!(screen.open_choices, None);
}

#[test]
fn the_ground_beside_the_buttons_stays_the_worlds() {
    for theme_name in THEME_NAMES {
        let (mut host, screen) = opened(theme_name);
        host.desktop.layout(InterfaceSurface { viewport_size: [1600.0, 900.0], scale: 1.0 }, &RoughSizes);
        host.desktop.pointer_moved(Some([800.0, 450.0]));
        assert!(!host.desktop.holds_pointer(), "{theme_name}");
        assert!(host.desktop.is_shown(screen.handle));
    }
}

#[test]
fn every_action_a_button_offers_has_a_choice() {
    let offered = |parts: &ButtonParts| parts.choices.iter().map(|(_, action)| *action).collect::<Vec<_>>();
    assert_eq!(offered(&LEFT_PARTS), MouseAction::OF_LEFT_BUTTON);
    assert_eq!(offered(&RIGHT_PARTS), MouseAction::OF_RIGHT_BUTTON);
}
