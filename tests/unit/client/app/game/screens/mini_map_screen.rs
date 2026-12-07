//! Unit tests of `src/client/app/src/game/screens/mini_map_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, PaintContent};

use super::*;
use crate::game::mini_map::{MAXIMUM_SCALE, MINIMUM_SCALE};
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([20.0, 20.0])
    }
}

/// Every theme of the repository has to behave the same under this screen's logic.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

fn surface(scale: f32) -> InterfaceSurface {
    InterfaceSurface { viewport_size: [1280.0, 800.0], scale }
}

fn mini_map(theme_name: &str) -> (InterfaceHost, MiniMapScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mini_map = MiniMapScreen::open(&mut host).unwrap();
    (host, mini_map)
}

fn click(host: &mut InterfaceHost, mini_map: &mut MiniMapScreen, button_id: &str) {
    let button = host.desktop.view(mini_map.handle).unwrap().structure().find(button_id).unwrap();
    let handle = mini_map.handle;
    mini_map.handle_event(host, &InterfaceEvent::ButtonClicked { screen: handle, button });
}

#[test]
fn the_scale_buttons_double_and_halve_the_scale() {
    for theme_name in THEME_NAMES {
        let (mut host, mut mini_map) = mini_map(theme_name);
        assert_eq!(mini_map.scale(), STARTING_SCALE, "{theme_name}");
        click(&mut host, &mut mini_map, ENLARGE_BUTTON_ID);
        click(&mut host, &mut mini_map, ENLARGE_BUTTON_ID);
        assert_eq!(mini_map.scale(), MAXIMUM_SCALE, "{theme_name}");
        for _ in 0..5 {
            click(&mut host, &mut mini_map, REDUCE_BUTTON_ID);
        }
        assert_eq!(mini_map.scale(), MINIMUM_SCALE, "{theme_name}");
    }
}

#[test]
fn the_map_is_put_away_and_brought_back() {
    for theme_name in THEME_NAMES {
        let (mut host, mut mini_map) = mini_map(theme_name);
        host.desktop.layout(surface(1.0), &RoughSizes);
        assert!(mini_map.is_open() && mini_map.map_window_size(&host, surface(1.0)).is_some(), "{theme_name}");
        click(&mut host, &mut mini_map, HIDE_BUTTON_ID);
        host.desktop.layout(surface(1.0), &RoughSizes);
        assert!(!mini_map.is_open(), "{theme_name}");
        assert_eq!(mini_map.map_window_size(&host, surface(1.0)), None, "{theme_name}: nothing is drawn into a map that is put away");
        click(&mut host, &mut mini_map, SHOW_BUTTON_ID);
        assert!(mini_map.is_open(), "{theme_name}");
    }
}

#[test]
fn the_map_window_is_told_in_its_own_units_whatever_the_interface_scale() {
    for theme_name in THEME_NAMES {
        let (mut host, mini_map) = mini_map(theme_name);
        host.desktop.layout(surface(1.0), &RoughSizes);
        let size = mini_map.map_window_size(&host, surface(1.0)).unwrap();
        host.desktop.layout(surface(2.0), &RoughSizes);
        assert_eq!(mini_map.map_window_size(&host, surface(2.0)), Some(size), "{theme_name}");
        // The old client's map window: 128 units a side.
        assert_eq!(size, [128.0, 128.0], "{theme_name}");
    }
}

#[test]
fn every_theme_marks_a_round_part_for_the_map() {
    for theme_name in THEME_NAMES {
        let (mut host, mini_map) = mini_map(theme_name);
        host.desktop.layout(surface(1.0), &RoughSizes);
        let view = host.desktop.view(mini_map.handle).unwrap();
        let map_picture = view.structure().find(MAP_PICTURE_ID).unwrap();
        let embedded: Vec<(String, f32)> = view.paint(&RoughSizes).into_iter().filter(|command| command.element == map_picture).filter_map(|command| if let PaintContent::Embedded { name, corner_radius } = command.content { Some((name, corner_radius)) } else { None }).collect();
        // Half the side as the radius: a circle.
        assert_eq!(embedded, [(MAP_CONTENT_NAME.to_owned(), 64.0)], "{theme_name}");
    }
}

#[test]
fn the_lines_under_the_map_follow_the_character() {
    for theme_name in THEME_NAMES {
        let (mut host, mut mini_map) = mini_map(theme_name);
        mini_map.set_texts(&mut host, "(536, 240)".to_owned(), "FPS: 184".to_owned());
        let view = host.desktop.view(mini_map.handle).unwrap();
        assert_eq!((view.text(POSITION_TEXT_ID), view.text(FRAME_RATE_TEXT_ID)), (Some("(536, 240)"), Some("FPS: 184")), "{theme_name}");
    }
}

#[test]
fn the_area_map_button_asks_for_the_area_map_and_changes_nothing_here() {
    for theme_name in THEME_NAMES {
        let (mut host, mut mini_map) = mini_map(theme_name);
        let button = host.desktop.view(mini_map.handle).unwrap().structure().find(AREA_MAP_BUTTON_ID).unwrap();
        let handle = mini_map.handle;
        assert_eq!(mini_map.handle_event(&mut host, &InterfaceEvent::ButtonClicked { screen: handle, button }), Some(MiniMapRequest::ToggleAreaMap), "{theme_name}");
        assert!(mini_map.is_open() && mini_map.scale() == STARTING_SCALE, "{theme_name}");
    }
}
