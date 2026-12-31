//! Unit tests of `src/client/app/src/game/screens/wardrobe_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_WARRIOR, WEAPON_BOW, WEAPON_SWORD};
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PointerButton};

use super::*;
use crate::interface_theme::ThemeLibrary;

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

/// Sizes without a renderer.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([16.0, 16.0])
    }
}

/// 1..100 armour (99 is not for warriors), 100..200 sword looks, 200..300 bow looks.
fn tables(vnum: u32) -> Option<CostumeTraits> {
    let slot = match vnum {
        1..100 => LookSlot::Body,
        100..200 => LookSlot::Weapon(WEAPON_SWORD),
        200..300 => LookSlot::Weapon(WEAPON_BOW),
        _ => return None,
    };
    Some(CostumeTraits { slot, name: format!("Kostüm {vnum}"), icon_path: format!("icon/{vnum}.tga"), height_cells: 2, anti_flags: if vnum == 99 { ITEM_ANTIFLAG_WARRIOR } else { 0 } })
}

fn told(host: &mut InterfaceHost, screen: &mut WardrobeScreen, lines: &[&str]) {
    for line in lines {
        screen.apply(host, &WardrobeNotice::parse(line).unwrap(), tables);
    }
}

/// The window open in front of a warrior who holds a sword.
fn wardrobe_in(theme_name: &str) -> (InterfaceHost, WardrobeScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mut screen = WardrobeScreen::open(&mut host).unwrap();
    assert!(!screen.is_shown(&host));
    screen.toggle(&mut host);
    assert_eq!(screen.update(&mut host, WardrobeWearer { race: Some(PlayerRace::WarriorMale), held_weapon: Some(WEAPON_SWORD) }), None);
    told(&mut host, &mut screen, &["WardrobeClear", "WardrobeItems 1 2 99 100 200", "WardrobeLook body=2,sword=100,bow=200", "WardrobePreset 1 body=1 Bir", "WardrobePreset 4 body=2,sword=100,bow=200 Dört"]);
    host.desktop.layout(SURFACE, &RoughSizes);
    (host, screen)
}

/// Presses and releases a mouse button there, and returns what the window makes of it.
fn click_at(host: &mut InterfaceHost, screen: &mut WardrobeScreen, button: PointerButton, position: [f32; 2]) -> Vec<WardrobeRequest> {
    host.desktop.layout(SURFACE, &RoughSizes);
    host.desktop.pointer_moved(Some(position));
    host.desktop.pointer_button_changed(button, true);
    host.desktop.pointer_button_changed(button, false);
    let events = host.desktop.take_events();
    let mut requests: Vec<WardrobeRequest> = events.iter().filter_map(|event| screen.handle_event(host, event)).collect();
    requests.extend(screen.update(host, screen.wearer));
    requests
}

/// The middle of the first thing drawn by a part `wanted` says yes to.
fn middle_of(host: &mut InterfaceHost, screen: &WardrobeScreen, wanted: impl Fn(&hyunasf_ui::ScreenView, ElementId) -> bool) -> [f32; 2] {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    let place = view.paint(&RoughSizes).into_iter().find(|command| wanted(view, command.element)).expect("the part is drawn").rectangle;
    [place.left + place.width / 2.0, place.top + place.height / 2.0]
}

fn click_id(host: &mut InterfaceHost, screen: &mut WardrobeScreen, id: &str) -> Option<WardrobeRequest> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap();
    let event = InterfaceEvent::ButtonClicked { screen: screen.handle, button };
    screen.handle_event(host, &event)
}

fn shown_icon(host: &mut InterfaceHost, screen: &WardrobeScreen, id: &str, cell: usize) -> Option<String> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    view.item_at((view.structure().find(id).unwrap(), cell)).map(|item| item.icon.clone())
}

fn ask(wish: WardrobeWish) -> WardrobeRequest {
    WardrobeRequest::Ask(wish)
}

fn look_address(host: &InterfaceHost, screen: &WardrobeScreen, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: screen.handle, slots: host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap(), cell }
}

#[test]
fn a_click_on_a_look_shows_it_and_a_click_on_a_shown_one_takes_it_off() {
    let (mut host, mut screen) = wardrobe_in("modern");
    let mut use_look = |id: &str, cell: usize| {
        let address = look_address(&host, &screen, id, cell);
        screen.handle_event(&mut host, &InterfaceEvent::ItemUsed(address))
    };
    assert_eq!(use_look(LOOKS_ID, 0), Some(ask(WardrobeWish::Wear { vnum: 1 })));
    assert_eq!(use_look(LOOKS_ID, 1), Some(ask(WardrobeWish::TakeOff { slot: Some(LookSlot::Body) })));
    assert_eq!(use_look(LOOKS_ID, 2), Some(WardrobeRequest::Tell(WRONG_WEARER_TEXT)), "not for warriors");
    assert_eq!(use_look(LOOKS_ID, 3), None, "nothing lies there");
    assert_eq!(use_look("look-weapon", 0), Some(ask(WardrobeWish::TakeOff { slot: Some(LookSlot::Weapon(WEAPON_SWORD)) })));
    assert_eq!(use_look("look-hair", 0), None);
}

#[test]
fn a_look_picked_up_is_chosen_and_not_carried() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = wardrobe_in(theme_name);
        let looks = middle_of(&mut host, &screen, |view, element| view.id_of(element) == Some(LOOKS_ID) && view.item_at((element, 0)).is_some());
        // The first picture of the part may be the whole grid: the first cell is found from its corner.
        let corner = { let view = host.desktop.view(screen.handle).unwrap(); let part = view.structure().find(LOOKS_ID).unwrap(); view.paint(&RoughSizes).into_iter().find(|command| command.element == part).unwrap().rectangle };
        assert!(looks[0] >= corner.left);
        assert_eq!(click_at(&mut host, &mut screen, PointerButton::Primary, [corner.left + 10.0, corner.top + 10.0]), [ask(WardrobeWish::Wear { vnum: 1 })], "{theme_name}");
        assert!(host.desktop.carried_item().is_none(), "{theme_name}");
    }
}

#[test]
fn the_places_show_the_looks_for_what_is_in_hand() {
    let (mut host, mut screen) = wardrobe_in("classic");
    assert_eq!(shown_icon(&mut host, &screen, "look-body", 0).as_deref(), Some("icon/2.tga"));
    assert_eq!(shown_icon(&mut host, &screen, "look-weapon", 0).as_deref(), Some("icon/100.tga"));
    screen.update(&mut host, WardrobeWearer { held_weapon: Some(WEAPON_BOW), ..screen.wearer });
    assert_eq!(shown_icon(&mut host, &screen, "look-weapon", 0).as_deref(), Some("icon/200.tga"));
}

#[test]
fn a_broken_costume_is_shown_where_it_went() {
    let (mut host, mut screen) = wardrobe_in("modern");
    let armour: String = (3..=40).map(|vnum| format!(" {vnum}")).collect();
    told(&mut host, &mut screen, &[&format!("WardrobeItems{armour}"), "WardrobeAdded 101"]);
    assert_eq!((screen.category, screen.page), (WardrobeCategory::Weapon, 0));
    told(&mut host, &mut screen, &["WardrobeAdded 41"]);
    assert_eq!((screen.category, screen.page), (WardrobeCategory::Body, 1));
    assert_eq!(click_id(&mut host, &mut screen, NEXT_PAGE_BUTTON_ID), None);
    assert_eq!(screen.page, 1, "there is no third page");
    click_id(&mut host, &mut screen, PREVIOUS_PAGE_BUTTON_ID);
    assert_eq!(shown_icon(&mut host, &screen, LOOKS_ID, 0).as_deref(), Some("icon/1.tga"));
    click_id(&mut host, &mut screen, "category-weapon");
    assert_eq!(shown_icon(&mut host, &screen, LOOKS_ID, 0).as_deref(), Some("icon/100.tga"));
}

#[test]
fn the_pointer_is_the_pincers_until_the_breaking_ends() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = wardrobe_in(theme_name);
        host.desktop.pointer_moved(Some([5.0, 5.0]));
        assert!(!host.desktop.draws_pointer());
        assert_eq!(click_id(&mut host, &mut screen, BREAK_BUTTON_ID), Some(WardrobeRequest::ChooseCostume));
        assert!(screen.is_breaking() && host.desktop.draws_pointer(), "{theme_name}");
        assert_eq!(click_id(&mut host, &mut screen, BREAK_BUTTON_ID), None);
        assert!(!screen.is_breaking() && !host.desktop.draws_pointer(), "{theme_name}");
        click_id(&mut host, &mut screen, BREAK_BUTTON_ID);
        screen.toggle(&mut host);
        assert!(!screen.is_breaking() && !host.desktop.draws_pointer(), "{theme_name}: a closed window breaks nothing");
    }
}

#[test]
fn a_preset_is_put_on_deleted_and_marked_while_its_looks_are_shown() {
    for theme_name in THEME_NAMES {
        let (mut host, mut screen) = wardrobe_in(theme_name);
        let title = |view: &hyunasf_ui::ScreenView, element: ElementId, row: usize| view.list_row_of(element) == Some((PRESETS_ID, row)) && view.is_inside_class(element, PRESET_TITLE_CLASS);
        let delete = |view: &hyunasf_ui::ScreenView, element: ElementId, row: usize| view.list_row_of(element) == Some((PRESETS_ID, row)) && view.is_inside_class(element, DELETE_CLASS);
        let position = middle_of(&mut host, &screen, |view, element| title(view, element, 1));
        assert_eq!(click_at(&mut host, &mut screen, PointerButton::Primary, position), [ask(WardrobeWish::WearPreset { number: 4 })], "{theme_name}");
        let position = middle_of(&mut host, &screen, |view, element| delete(view, element, 0));
        assert_eq!(click_at(&mut host, &mut screen, PointerButton::Primary, position), [ask(WardrobeWish::DeletePreset { number: 1 })], "{theme_name}");
        let view = host.desktop.view(screen.handle).unwrap();
        let is_marked = |row: usize| view.paint(&RoughSizes).iter().any(|command| title(view, command.element, row) && view.is_inside_class(command.element, SHOWN_CLASS));
        assert_eq!((is_marked(0), is_marked(1)), (false, true), "{theme_name}");
    }
}

/// As many as the server keeps (`MAXIMUM_PRESET_COUNT` there).
#[test]
fn the_last_of_twenty_presets_is_reached_with_the_wheel_in_every_theme() {
    for theme_name in ["classic", "modern", "neo", "obsidian"] {
        let (mut host, mut screen) = wardrobe_in(theme_name);
        let presets: Vec<String> = (1..=20).map(|number| format!("WardrobePreset {number} body=1 Şablon {number}")).collect();
        told(&mut host, &mut screen, &presets.iter().map(String::as_str).collect::<Vec<_>>());
        let title = |view: &hyunasf_ui::ScreenView, element: ElementId, row: usize| view.list_row_of(element) == Some((PRESETS_ID, row)) && view.is_inside_class(element, PRESET_TITLE_CLASS);
        let first = middle_of(&mut host, &screen, |view, element| title(view, element, 0));
        let handle_place = |host: &mut InterfaceHost| middle_of(host, &screen, |view, element| view.id_of(element) == Some(PRESET_SCROLL_BAR.handle));
        let handle_at_first = handle_place(&mut host);
        host.desktop.pointer_moved(Some(first));
        for _ in 0..40 {
            assert!(host.desktop.scrolled(-1.0), "{theme_name}: the list takes the wheel");
            host.desktop.layout(SURFACE, &RoughSizes);
        }
        assert!(handle_place(&mut host)[1] > handle_at_first[1] + 10.0, "{theme_name}: the handle goes down with the list");
        let last = middle_of(&mut host, &screen, |view, element| title(view, element, 19));
        assert_eq!(click_at(&mut host, &mut screen, PointerButton::Primary, last), [ask(WardrobeWish::WearPreset { number: 20 })], "{theme_name}");
        // A preset that is forgotten does not send the list back to its beginning.
        told(&mut host, &mut screen, &["WardrobePresetRemoved 20"]);
        host.desktop.layout(SURFACE, &RoughSizes);
        assert!(host.desktop.view(screen.handle).unwrap().list_scroll(PRESETS_ID).offset > 0.0, "{theme_name}");
    }
}

#[test]
fn a_preset_is_saved_under_the_typed_name_which_survives_a_change_of_theme() {
    let (mut host, mut screen) = wardrobe_in("classic");
    assert_eq!(click_id(&mut host, &mut screen, SAVE_PRESET_BUTTON_ID), Some(WardrobeRequest::Tell(NAMELESS_PRESET_TEXT)));
    host.desktop.focus_input(screen.handle, PRESET_NAME_ID);
    assert!(host.desktop.text_typed("Kara  Gece"));
    // What the server says meanwhile does not write over it.
    told(&mut host, &mut screen, &["WardrobeAdded 3"]);
    screen.update(&mut host, screen.wearer);
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    screen.refresh(&mut host);
    assert_eq!(click_id(&mut host, &mut screen, SAVE_PRESET_BUTTON_ID), Some(ask(WardrobeWish::SavePreset { name: "Kara Gece".to_owned() })));
    assert_eq!(host.desktop.view(screen.handle).unwrap().text(PRESET_NAME_ID), Some(""));
    assert_eq!(shown_icon(&mut host, &screen, LOOKS_ID, 2).as_deref(), Some("icon/3.tga"));
}

#[test]
fn everything_is_taken_off_at_once_and_a_character_that_left_leaves_nothing() {
    let (mut host, mut screen) = wardrobe_in("modern");
    assert_eq!(click_id(&mut host, &mut screen, TAKE_ALL_OFF_BUTTON_ID), Some(ask(WardrobeWish::TakeOff { slot: None })));
    told(&mut host, &mut screen, &["WardrobeLook -"]);
    assert_eq!(click_id(&mut host, &mut screen, TAKE_ALL_OFF_BUTTON_ID), None);
    screen.withdraw(&mut host);
    assert!(!screen.is_shown(&host) && !screen.wardrobe().is_known());
    assert_eq!(shown_icon(&mut host, &screen, LOOKS_ID, 0), None);
}
