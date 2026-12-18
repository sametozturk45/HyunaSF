//! Unit tests of `src/client/app/src/game/screens/target_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([152.0, 17.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// Every theme of the repository has to behave the same under this screen's logic.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

fn target_board(theme_name: &str) -> (InterfaceHost, TargetScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let target_board = TargetScreen::open(&mut host).unwrap();
    (host, target_board)
}

fn rank_texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    texts.add_file(b"TARGET_LEVEL_PAWN\t1.Seviye\nTARGET_LEVEL_BOSS\tPatron\n", CodePage::Windows1254);
    texts
}

fn wild_dog(health: Option<TargetHealth>) -> Option<ShownTarget> {
    Some(ShownTarget { title: "Lv.1 (1.Seviye) Yabani Köpek".to_owned(), health, can_allow_emotion: false })
}

/// The width of the part `id`, after a layout.
fn width_of(host: &mut InterfaceHost, target_board: &TargetScreen, id: &str) -> f32 {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(target_board.handle).unwrap();
    view.rectangle(view.structure().find(id).unwrap()).width
}

#[test]
fn a_monster_is_titled_by_its_level_its_rank_and_its_name() {
    let texts = rank_texts();
    assert_eq!(monster_title("Yabani Köpek", Some(MonsterStanding { level: 1, rank: 0 }), &texts), "Lv.1 (1.Seviye) Yabani Köpek");
    assert_eq!(monster_title("Ork Reisi", Some(MonsterStanding { level: 50, rank: 4 }), &texts), "Lv.50 (Patron) Ork Reisi");
    // A rank without a text (here: no text for it in the table, and a rank the client does not know) is left out.
    assert_eq!(monster_title("Kurt", Some(MonsterStanding { level: 7, rank: 2 }), &texts), "Lv.7 Kurt");
    assert_eq!(monster_title("Kurt", Some(MonsterStanding { level: 7, rank: 9 }), &texts), "Lv.7 Kurt");
    // A monster the client's table does not list has only its name.
    assert_eq!(monster_title("ırk 9999", None, &texts), "ırk 9999");
    assert_eq!(player_title("Cabbar", 12), "Lv.12 Cabbar");
}

#[test]
fn the_health_is_written_as_a_share_and_in_hit_points() {
    let health = TargetHealth { percent: 31, hit_points: 1250, maximum_hit_points: 4000 };
    assert_eq!((health_share(health), health_amount_text(health)), (0.31, "HP: 1.250/4.000".to_owned()));
    // A percent beyond the whole stays a full gauge.
    assert_eq!(health_share(TargetHealth { percent: 180, ..health }), 1.0);
}

#[test]
fn the_board_is_there_only_while_somebody_is_selected() {
    for theme_name in THEME_NAMES {
        let (mut host, mut target_board) = target_board(theme_name);
        assert!(!target_board.is_shown(&host), "{theme_name}");
        target_board.set_target(&mut host, wild_dog(None));
        assert!(target_board.is_shown(&host), "{theme_name}");
        assert_eq!(host.desktop.view(target_board.handle).unwrap().text(NAME_ID), Some("Lv.1 (1.Seviye) Yabani Köpek"), "{theme_name}");
        target_board.set_target(&mut host, None);
        assert!(!target_board.is_shown(&host), "{theme_name}");
    }
}

#[test]
fn the_gauge_comes_with_the_health_and_is_as_full_as_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut target_board) = target_board(theme_name);
        target_board.set_target(&mut host, wild_dog(None));
        assert!(!host.desktop.view(target_board.handle).unwrap().has_class(BOARD_ID, WITH_HEALTH_CLASS), "{theme_name}");
        assert_eq!(width_of(&mut host, &target_board, HEALTH_BOARD_ID), 0.0, "{theme_name}: the gauge is hidden until the health is known");

        target_board.set_target(&mut host, wild_dog(Some(TargetHealth { percent: 100, hit_points: 120, maximum_hit_points: 120 })));
        let full_width = width_of(&mut host, &target_board, HEALTH_GAUGE_ID);
        assert!(full_width > 0.0, "{theme_name}");
        target_board.set_target(&mut host, wild_dog(Some(TargetHealth { percent: 50, hit_points: 60, maximum_hit_points: 120 })));
        assert_eq!(width_of(&mut host, &target_board, HEALTH_GAUGE_ID), (full_width * 0.5).round(), "{theme_name}");
        let view = host.desktop.view(target_board.handle).unwrap();
        assert!(view.has_class(BOARD_ID, WITH_HEALTH_CLASS), "{theme_name}");
        assert_eq!((view.text(HEALTH_PERCENT_ID), view.text(HEALTH_AMOUNT_ID)), (Some("50%"), Some("HP: 60/120")), "{theme_name}");
    }
}

#[test]
fn the_close_button_lets_go_of_the_target() {
    for theme_name in THEME_NAMES {
        let (mut host, mut target_board) = target_board(theme_name);
        target_board.set_target(&mut host, wild_dog(None));
        let view = host.desktop.view(target_board.handle).unwrap();
        let (close_button, name) = (view.structure().find(CLOSE_BUTTON_ID).unwrap(), view.structure().find(NAME_ID).unwrap());
        let handle = target_board.handle;
        assert_eq!(target_board.handle_event(&mut host, &InterfaceEvent::ButtonClicked { screen: handle, button: close_button }), Some(TargetRequest::ClearTarget), "{theme_name}");
        assert_eq!(target_board.handle_event(&mut host, &InterfaceEvent::ButtonClicked { screen: handle, button: name }), None, "{theme_name}");
    }
}

#[test]
fn a_selected_player_can_be_allowed_to_show_emotions_for_two() {
    for theme_name in THEME_NAMES {
        let (mut host, mut target_board) = target_board(theme_name);
        // A monster has no such button to click.
        target_board.set_target(&mut host, wild_dog(None));
        assert_eq!(width_of(&mut host, &target_board, EMOTION_ALLOW_BUTTON_ID), 0.0, "{theme_name}");
        target_board.set_target(&mut host, Some(ShownTarget { title: player_title("Cabbar", 12), health: None, can_allow_emotion: true }));
        assert!(width_of(&mut host, &target_board, EMOTION_ALLOW_BUTTON_ID) > 0.0, "{theme_name}");
        let button = host.desktop.view(target_board.handle).unwrap().structure().find(EMOTION_ALLOW_BUTTON_ID).unwrap();
        let handle = target_board.handle;
        assert_eq!(target_board.handle_event(&mut host, &InterfaceEvent::ButtonClicked { screen: handle, button }), Some(TargetRequest::AllowEmotion), "{theme_name}");
    }
}

#[test]
fn a_new_theme_is_told_who_is_selected() {
    let (mut host, mut target_board) = target_board("classic");
    target_board.set_target(&mut host, wild_dog(Some(TargetHealth { percent: 40, hit_points: 48, maximum_hit_points: 120 })));
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    target_board.refresh(&mut host);
    let view = host.desktop.view(target_board.handle).unwrap();
    assert_eq!((view.text(NAME_ID), view.text(HEALTH_PERCENT_ID)), (Some("Lv.1 (1.Seviye) Yabani Köpek"), Some("40%")));
    assert!(target_board.is_shown(&host));
}
