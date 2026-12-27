//! Unit tests of `src/client/app/src/game/screens/task_bar_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, PointerButton};

use super::*;
use crate::game::mouse_controls::MouseActions;
use crate::game::screens::inventory_screen::InventoryScreen;
use crate::game::screens::mouse_buttons_screen::MouseButtonsScreen;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// Every theme of the repository has to behave the same under this screen's logic.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

fn task_bar(theme_name: &str) -> (InterfaceHost, TaskBarScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let task_bar = TaskBarScreen::open(&mut host).unwrap();
    (host, task_bar)
}

fn shown(icon_path: &str) -> Option<ShownQuickSlot> {
    Some(ShownQuickSlot { icon_path: icon_path.to_owned(), count_text: None, tooltip: Vec::new(), is_marked: false, rest_share: 0.0 })
}

/// The cell `cell` of the slot part `id` of the task bar.
fn address(host: &InterfaceHost, task_bar: &TaskBarScreen, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: task_bar.handle, slots: host.desktop.view(task_bar.handle).unwrap().structure().find(id).unwrap(), cell }
}

/// The icon and the rest share of what lies on `cell` of the slot part `id`.
fn lying(host: &InterfaceHost, task_bar: &TaskBarScreen, id: &str, cell: usize) -> Option<(String, f32)> {
    let view = host.desktop.view(task_bar.handle).unwrap();
    view.item_at((view.structure().find(id).unwrap(), cell)).map(|item| (item.icon.clone(), item.rest_share))
}

fn click(host: &mut InterfaceHost, task_bar: &mut TaskBarScreen, button_id: &str) -> Option<TaskBarRequest> {
    let button = host.desktop.view(task_bar.handle).unwrap().structure().find(button_id).unwrap();
    task_bar.handle_event(host, &InterfaceEvent::ButtonClicked { screen: task_bar.handle, button })
}

fn page_number(host: &InterfaceHost, task_bar: &TaskBarScreen) -> (String, Vec<&'static str>) {
    let view = host.desktop.view(task_bar.handle).unwrap();
    (view.text(PAGE_NUMBER_ID).unwrap_or_default().to_owned(), PAGE_CLASSES.into_iter().filter(|class| view.has_class(PAGE_NUMBER_ID, class)).collect())
}

#[test]
fn the_slots_of_a_page_lie_in_two_groups_of_four() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        let mut sheet = QuickSlotSheet::default();
        (sheet[0], sheet[3], sheet[4]) = (shown("potion.tga"), shown("scroll.tga"), Some(ShownQuickSlot { rest_share: 0.5, count_text: Some("m3".into()), ..shown("skill.sub").unwrap() }));
        task_bar.set_sheet(&mut host, sheet);
        host.desktop.layout(SURFACE, &RoughSizes);
        assert_eq!(lying(&host, &task_bar, "quick-slot-1", 0), Some(("potion.tga".into(), 0.0)), "{theme_name}");
        assert_eq!(lying(&host, &task_bar, "quick-slot-1", 3), Some(("scroll.tga".into(), 0.0)), "{theme_name}");
        assert_eq!(lying(&host, &task_bar, "quick-slot-2", 0), Some(("skill.sub".into(), 0.5)), "{theme_name}");
        assert_eq!((lying(&host, &task_bar, "quick-slot-1", 1), lying(&host, &task_bar, "quick-slot-2", 3)), (None, None), "{theme_name}");
    }
}

#[test]
fn what_the_user_does_with_a_slot_names_its_position_on_the_open_page() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        host.desktop.layout(SURFACE, &RoughSizes);
        let (first, sixth) = (address(&host, &task_bar, "quick-slot-1", 0), address(&host, &task_bar, "quick-slot-2", 1));
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemUsed(sixth)), Some(TaskBarRequest::UseQuickSlot { position: 5 }), "{theme_name}");
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemMoved { from: first, to: sixth, count: None }), Some(TaskBarRequest::SwapQuickSlots { first: 0, second: 5 }), "{theme_name}");
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemDroppedOutside { from: sixth, count: None }), Some(TaskBarRequest::ClearQuickSlot { position: 5 }), "{theme_name}");
        // On the third page the same cells are other positions.
        task_bar.select_page(&mut host, 2);
        assert_eq!((task_bar.position_of_slot(0), task_bar.position_of_slot(7), task_bar.position_of_slot(8)), (Some(16), Some(23), None), "{theme_name}");
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemUsed(sixth)), Some(TaskBarRequest::UseQuickSlot { position: 21 }), "{theme_name}");
    }
}

#[test]
fn something_carried_from_another_screen_is_what_the_slot_is_to_point_at() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        let inventory = InventoryScreen::open(&mut host).unwrap();
        inventory.toggle(&mut host);
        host.desktop.layout(SURFACE, &RoughSizes);
        let inventory_handle = host.desktop.shown_screens().map(|(handle, _)| handle).find(|handle| *handle != task_bar.handle).unwrap();
        let bag_cell = CellAddress { screen: inventory_handle, slots: host.desktop.view(inventory_handle).unwrap().structure().find("bag").unwrap(), cell: 12 };
        let slot = address(&host, &task_bar, "quick-slot-1", 2);
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemMoved { from: bag_cell, to: slot, count: None }), Some(TaskBarRequest::FillQuickSlot { position: 2, from: bag_cell }), "{theme_name}");
        assert_eq!(inventory.cell_at(&host, bag_cell), Some(12), "{theme_name}: the inventory says which of its cells that is");
        // What goes from the bar to another screen, or happens between cells of another screen, is not the bar's.
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemMoved { from: slot, to: bag_cell, count: None }), None, "{theme_name}");
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemUsed(bag_cell)), None, "{theme_name}");
        assert_eq!(task_bar.handle_event(&mut host, &InterfaceEvent::ItemDroppedOutside { from: bag_cell, count: None }), None, "{theme_name}");
        assert_eq!(inventory.cell_at(&host, slot), None, "{theme_name}");
    }
}

#[test]
fn the_page_buttons_go_around_and_the_page_number_follows() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        let mut sheet = QuickSlotSheet::default();
        sheet[0] = shown("potion.tga");
        task_bar.set_sheet(&mut host, sheet);
        assert_eq!((task_bar.page(), page_number(&host, &task_bar)), (0, ("1".to_owned(), vec!["page-1"])), "{theme_name}");
        assert_eq!(click(&mut host, &mut task_bar, "quick-page-down-button"), None, "{theme_name}");
        assert_eq!((task_bar.page(), page_number(&host, &task_bar)), (1, ("2".to_owned(), vec!["page-2"])), "{theme_name}");
        host.desktop.layout(SURFACE, &RoughSizes);
        assert_eq!(lying(&host, &task_bar, "quick-slot-1", 0), None, "{theme_name}: the page before's contents are gone until the new ones are told");
        click(&mut host, &mut task_bar, "quick-page-up-button");
        click(&mut host, &mut task_bar, "quick-page-up-button");
        assert_eq!((task_bar.page(), page_number(&host, &task_bar)), (3, ("4".to_owned(), vec!["page-4"])), "{theme_name}");
        task_bar.select_page(&mut host, 4);
        assert_eq!(task_bar.page(), 3, "{theme_name}: no such page");
    }
}

#[test]
fn the_window_buttons_ask_for_their_windows() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        assert_eq!(click(&mut host, &mut task_bar, "character-button"), Some(TaskBarRequest::ToggleCharacter), "{theme_name}");
        assert_eq!(click(&mut host, &mut task_bar, "inventory-button"), Some(TaskBarRequest::ToggleInventory), "{theme_name}");
    }
}

#[test]
fn the_state_survives_a_change_of_theme() {
    let (mut host, mut task_bar) = task_bar("classic");
    let mut sheet = QuickSlotSheet::default();
    sheet[5] = shown("skill.sub");
    task_bar.select_page(&mut host, 1);
    task_bar.set_sheet(&mut host, sheet);
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    task_bar.refresh(&mut host);
    host.desktop.layout(SURFACE, &RoughSizes);
    assert_eq!((lying(&host, &task_bar, "quick-slot-2", 1), page_number(&host, &task_bar)), (Some(("skill.sub".into(), 0.0)), ("2".to_owned(), vec!["page-2"])));
}

/// How much of the surface the part `id` covers (width times height). What a gauge shrinks along is the theme's
/// choice, so a gauge is measured by its area and not by one of its sides.
fn size_of(host: &mut InterfaceHost, task_bar: &TaskBarScreen, id: &str) -> f32 {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(task_bar.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    rectangle.width * rectangle.height
}

#[test]
fn the_gauges_are_as_full_as_the_characters_points() {
    assert_eq!(TaskBarGauges::of_points(385, 770, 300, 300), TaskBarGauges { hit_points_share: 0.5, spell_points_share: 1.0, experience_shares: [0.0; 4] });
    // More than the maximum is full, less than nothing is empty, and without a maximum there is nothing to fill.
    assert_eq!(TaskBarGauges::of_points(900, 770, -5, 300), TaskBarGauges { hit_points_share: 1.0, spell_points_share: 0.0, experience_shares: [0.0; 4] });
    assert_eq!(TaskBarGauges::of_points(10, 0, 10, -1), TaskBarGauges { hit_points_share: 0.0, spell_points_share: 0.0, experience_shares: [0.0; 4] });
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        let (full_hit_points, full_spell_points) = (size_of(&mut host, &task_bar, "hp-gauge"), size_of(&mut host, &task_bar, "sp-gauge"));
        assert!(full_hit_points > 0.0 && full_spell_points > 0.0, "{theme_name}");
        task_bar.set_gauges(&mut host, TaskBarGauges { hit_points_share: 0.5, spell_points_share: 0.0, ..TaskBarGauges::default() });
        // The classic bars empty towards the left, the modern orbs towards the bottom; a side is rounded to whole pixels.
        let half_hit_points = size_of(&mut host, &task_bar, "hp-gauge");
        assert!(half_hit_points > full_hit_points * 0.45 && half_hit_points < full_hit_points * 0.55, "{theme_name}: {half_hit_points} of {full_hit_points}");
        assert_eq!(size_of(&mut host, &task_bar, "sp-gauge"), 0.0, "{theme_name}");
    }
}

#[test]
fn the_experience_fills_four_gauges_one_after_the_other() {
    assert_eq!(experience_shares(0, 1000), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(experience_shares(125, 1000), [0.5, 0.0, 0.0, 0.0]);
    assert_eq!(experience_shares(250, 1000), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(experience_shares(700, 1000), [1.0, 1.0, 0.8, 0.0]);
    // More than the level takes is the whole way, less than nothing is none of it.
    assert_eq!((experience_shares(1000, 1000), experience_shares(5000, 1000), experience_shares(-3, 1000)), ([1.0; 4], [1.0; 4], [0.0; 4]));
    // A quarter is the whole divided by four without the remainder, as in the old client: of 10 it is 2.
    assert_eq!(experience_shares(5, 10), [1.0, 1.0, 0.5, 0.0]);
    // A level that takes less than four points (or nothing) has no quarters to fill.
    assert_eq!((experience_shares(2, 3), experience_shares(10, 0), experience_shares(10, -5)), ([0.0; 4], [0.0; 4], [0.0; 4]));
    assert_eq!(TaskBarGauges::of_points(1, 2, 1, 2).with_experience(700, 1000).experience_shares, [1.0, 1.0, 0.8, 0.0]);
}

#[test]
fn the_experience_gauges_are_as_full_as_the_way_to_the_next_level() {
    for theme_name in THEME_NAMES {
        let (mut host, mut task_bar) = task_bar(theme_name);
        // The classic marks fill from below, the modern bar from the left.
        task_bar.set_gauges(&mut host, TaskBarGauges { experience_shares: [1.0; 4], ..TaskBarGauges::default() });
        let full_size = size_of(&mut host, &task_bar, "exp-gauge-02");
        assert!(full_size > 0.0, "{theme_name}");
        task_bar.set_gauges(&mut host, TaskBarGauges { experience_shares: [1.0, 0.5, 0.0, 0.0], ..TaskBarGauges::default() });
        assert_eq!(size_of(&mut host, &task_bar, "exp-gauge-01"), full_size, "{theme_name}");
        let half_size = size_of(&mut host, &task_bar, "exp-gauge-02");
        assert!(half_size > full_size * 0.4 && half_size < full_size * 0.6, "{theme_name}: {half_size} of {full_size}");
        assert_eq!((size_of(&mut host, &task_bar, "exp-gauge-03"), size_of(&mut host, &task_bar, "exp-gauge-04")), (0.0, 0.0), "{theme_name}");
    }
}

#[test]
fn the_window_buttons_are_reached_by_the_pointer_in_every_theme() {
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        for (viewport_size, scale) in [([1280.0, 800.0], 1.0), ([1601.0, 1080.0], 1.0), ([1920.0, 1080.0], 1.5)] {
            let (mut host, mut task_bar) = task_bar(&theme_name);
            // The mouse buttons are a screen of their own beside the bar: neither may take the other's clicks.
            let mouse_buttons = MouseButtonsScreen::open(&mut host, MouseActions::default()).unwrap();
            mouse_buttons.refresh(&mut host);
            host.desktop.layout(InterfaceSurface { viewport_size, scale }, &RoughSizes);
            for (button_id, request) in [("character-button", TaskBarRequest::ToggleCharacter), ("inventory-button", TaskBarRequest::ToggleInventory)] {
                let view = host.desktop.view(task_bar.handle).unwrap();
                let button = view.structure().find(button_id).unwrap();
                let rectangle = view.rectangle(button);
                // A theme may leave the buttons unseen (`neo` does: the keys open the windows), but not these two.
                if rectangle.width == 0.0 {
                    assert!(!THEME_NAMES.contains(&theme_name.as_str()), "{theme_name}: {button_id} is not shown");
                    continue;
                }
                let middle = [rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5];
                assert_eq!(view.hit_test(middle).map(|hit| hit.element), Some(button), "{theme_name}: {button_id} at {middle:?} of {viewport_size:?}, scale {scale}");
                host.desktop.pointer_moved(Some(middle));
                host.desktop.pointer_button_changed(PointerButton::Primary, true);
                host.desktop.pointer_button_changed(PointerButton::Primary, false);
                let requests: Vec<_> = host.desktop.take_events().iter().filter_map(|event| task_bar.handle_event(&mut host, event)).collect();
                assert_eq!(requests, [request], "{theme_name}: {button_id}, {viewport_size:?}, scale {scale}");
            }
        }
    }
}
