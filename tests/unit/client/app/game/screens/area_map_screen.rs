//! Unit tests of `src/client/app/src/game/screens/area_map_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, LayoutRectangle, PaintContent};

use super::*;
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
const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 2.0 };
/// The picture of the third empire's first village.
const VILLAGE_PICTURE_SIZE: [f32; 2] = [171.0, 214.0];

fn area_map(theme_name: &str) -> (InterfaceHost, AreaMapScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let area_map = AreaMapScreen::open(&mut host).unwrap();
    (host, area_map)
}

/// An open area map of a map whose picture is [`VILLAGE_PICTURE_SIZE`].
fn open_area_map(theme_name: &str) -> (InterfaceHost, AreaMapScreen) {
    let (mut host, mut area_map) = area_map(theme_name);
    area_map.set_picture_size(&mut host, Some(VILLAGE_PICTURE_SIZE));
    area_map.toggle(&mut host);
    (host, area_map)
}

/// Where the picture's part and the screen's outermost part lie, after a layout.
fn picture_and_window(host: &mut InterfaceHost, area_map: &AreaMapScreen) -> (LayoutRectangle, LayoutRectangle) {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(area_map.handle).unwrap();
    (view.rectangle(view.structure().find(PICTURE_ID).unwrap()), view.rectangle(view.structure().find(SCREEN_NAME).unwrap()))
}

#[test]
fn the_window_stays_hidden_on_a_map_without_a_picture() {
    for theme_name in THEME_NAMES {
        let (mut host, mut area_map) = area_map(theme_name);
        assert!(!area_map.is_shown(&host), "{theme_name}: starts hidden");
        area_map.toggle(&mut host);
        assert!(!area_map.is_shown(&host), "{theme_name}: nothing to show");
        area_map.set_picture_size(&mut host, Some(VILLAGE_PICTURE_SIZE));
        area_map.toggle(&mut host);
        assert!(area_map.is_shown(&host), "{theme_name}");
        area_map.toggle(&mut host);
        assert!(!area_map.is_shown(&host), "{theme_name}");
        // Going to a map without a picture puts the open window away.
        area_map.toggle(&mut host);
        area_map.set_picture_size(&mut host, None);
        assert!(!area_map.is_shown(&host), "{theme_name}");
    }
}

#[test]
fn the_window_is_as_large_as_the_picture_needs() {
    for theme_name in THEME_NAMES {
        let (mut host, mut area_map) = open_area_map(theme_name);
        let (picture, window) = picture_and_window(&mut host, &area_map);
        assert_eq!((picture.width, picture.height), (342.0, 428.0), "{theme_name}: the picture's size at scale 2");
        assert!(window.left <= picture.left && window.top < picture.top && window.left + window.width >= picture.left + picture.width && window.top + window.height >= picture.top + picture.height, "{theme_name}: {window:?} holds {picture:?}");
        assert!(window.left >= 0.0 && window.left + window.width <= SURFACE.viewport_size[0], "{theme_name}: {window:?} is on the surface");
        // Another map, another picture: the window follows.
        area_map.set_picture_size(&mut host, Some([256.0, 256.0]));
        let (larger_picture, larger_window) = picture_and_window(&mut host, &area_map);
        assert_eq!((larger_picture.width, larger_picture.height), (512.0, 512.0), "{theme_name}");
        assert_eq!(larger_window.width - window.width, 170.0, "{theme_name}: the window grew by as much as the picture");
    }
}

/// The classic window is the old client's board: the picture 7 from its left and 30 from its top, the board 15
/// wider and 38 higher than the picture (`AtlasWindow.Show`).
#[test]
fn the_classic_board_keeps_the_old_margins_around_the_picture() {
    let (mut host, area_map) = open_area_map("classic");
    let (picture, window) = picture_and_window(&mut host, &area_map);
    assert_eq!((picture.left - window.left, picture.top - window.top), (14.0, 60.0));
    assert_eq!((window.width, window.height), ((171.0 + 15.0) * 2.0, (214.0 + 38.0) * 2.0));
}

#[test]
fn the_pointer_is_told_in_the_pixels_of_the_picture_and_names_a_place_beside_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut area_map) = open_area_map(theme_name);
        let (picture, _) = picture_and_window(&mut host, &area_map);
        assert_eq!(area_map.pointer_on_picture(&host), None, "{theme_name}: no pointer yet");
        host.desktop.pointer_moved(Some([picture.left + 100.0, picture.top + 60.0]));
        assert_eq!(area_map.pointer_on_picture(&host), Some([50.0, 30.0]), "{theme_name}");
        area_map.set_pointed_place_text(&mut host, "Demirci(444, 623)".to_owned());
        host.desktop.layout(SURFACE, &RoughSizes);
        let overlay_texts: Vec<String> = host.desktop.paint_overlay(&RoughSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect();
        assert_eq!(overlay_texts, ["Demirci(444, 623)"], "{theme_name}");
        // Off the picture nothing is pointed at.
        host.desktop.pointer_moved(Some([2.0, 790.0]));
        assert_eq!(area_map.pointer_on_picture(&host), None, "{theme_name}");
    }
}

#[test]
fn a_new_theme_is_told_the_picture_size_again() {
    let (mut host, area_map) = open_area_map("classic");
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    area_map.refresh(&mut host);
    let (picture, _) = picture_and_window(&mut host, &area_map);
    assert_eq!((picture.width, picture.height), (342.0, 428.0));
}
