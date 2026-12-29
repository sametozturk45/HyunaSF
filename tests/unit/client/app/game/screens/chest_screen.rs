//! Unit tests of `src/client/app/src/game/screens/chest_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::chest::ChestItem;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, TooltipLine};

use super::*;
use crate::game::item_on_item::EffectOnItems;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for the parts to get their places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    /// The classic slider and its handle take their sizes from their pictures. They get the sizes the pictures have in the
    /// packs: were both equally wide, the handle would have no way to go.
    fn picture_size(&self, path: &str) -> Option<[f32; 2]> {
        match path.rsplit('/').next() {
            Some("sliderbar.sub") => Some([175.0, 12.0]),
            Some("sliderbar_cursor.sub") => Some([53.0, 12.0]),
            _ => Some([32.0, 32.0]),
        }
    }
}

const CHEST: u32 = 50_187;
const CHEST_CELL: u16 = 12;
const STACK: u16 = 8;

fn shown_item(cell: u16, vnum: u32, count: u16) -> InventoryItem {
    InventoryItem { cell, vnum, icon_path: format!("icon/{vnum}.tga"), height_cells: 1, count, tooltip: TooltipLine::lines_of("Eşya"), effect_on_items: EffectOnItems::None, is_switched_on: false }
}

/// The window open on a stack of chests that can give something on each of `page_count` pages.
fn chest_in(theme_name: &str, page_count: u8) -> (InterfaceHost, ChestScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let mut screen = ChestScreen::open(&mut host).unwrap();
    assert!(!host.desktop.is_shown(screen.handle));
    screen.look_into(&mut host, ChestLook::new(CHEST_CELL, CHEST, STACK));
    let items: Vec<ChestItem> = (0..page_count).map(|page| ChestItem { page, cell: 3, vnum: 100 + u32::from(page), count: 1 + page }).collect();
    let contents = items.iter().map(|item| shown_item(u16::from(item.page) * 75 + 3, item.vnum, u16::from(item.count))).collect();
    assert!(!screen.take_contents(&mut host, &ChestContents { chest_vnum: CHEST, items }));
    screen.set_items(&mut host, ShownChest { chest: Some(shown_item(CHEST_CELL, CHEST, STACK)), contents });
    (host, screen)
}

fn click(host: &mut InterfaceHost, screen: &mut ChestScreen, button_id: &str) -> Option<ChestOrder> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(button_id).unwrap();
    screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: screen.handle, button })
}

fn slide(host: &mut InterfaceHost, screen: &mut ChestScreen, share: f32) {
    let slider = host.desktop.view(screen.handle).unwrap().structure().find(AMOUNT_SLIDER_ID).unwrap();
    assert_eq!(screen.handle_event(host, &InterfaceEvent::SliderMoved { screen: screen.handle, slider, share }), None);
}

/// Lays the screen out and tells the icon and the number of what lies in `cell` of the part `id`, and how far right the
/// slider's handle stands.
fn shown_at(host: &mut InterfaceHost, screen: &ChestScreen, id: &str, cell: usize) -> (Option<(String, Option<String>)>, f32) {
    host.desktop.layout(InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    let find = |id: &str| view.structure().find(id).unwrap();
    let slider = find(AMOUNT_SLIDER_ID);
    let handle = view.structure().element(slider).children[0];
    (view.item_at((find(id), cell)).map(|item| (item.icon.clone(), item.count_text.clone())), view.rectangle(handle).left - view.rectangle(slider).left)
}

#[test]
fn every_theme_shows_the_chest_and_keeps_it_over_a_change_of_theme() {
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        let (mut host, mut screen) = chest_in(&theme_name, 2);
        slide(&mut host, &mut screen, 0.5);
        assert_eq!(click(&mut host, &mut screen, NEXT_PAGE_BUTTON_ID), None);
        host.reload_theme().unwrap();
        screen.refresh(&mut host);
        // On the second page: the item in the fourth cell of it, with its number.
        let (item, handle_left) = shown_at(&mut host, &screen, CONTENTS_ID, 78);
        assert_eq!(item, Some(("icon/101.tga".to_owned(), Some("2".to_owned()))), "{theme_name}");
        assert!(handle_left > 0.0, "{theme_name}: the slider's handle stands where it was");
        let view = host.desktop.view(screen.handle).unwrap();
        assert_eq!((view.text(OPEN_LABEL_ID), view.first_shown_cell(view.structure().find(CONTENTS_ID).unwrap())), (Some("4 adet aç"), 75), "{theme_name}");
    }
}

#[test]
fn the_button_orders_the_chosen_number_and_closes_the_window() {
    let (mut host, mut screen) = chest_in("modern", 1);
    slide(&mut host, &mut screen, 1.0);
    assert_eq!(click(&mut host, &mut screen, OPEN_BUTTON_ID), Some(ChestOrder { cell: CHEST_CELL, count: STACK }));
    assert!(!host.desktop.is_shown(screen.handle) && screen.look().is_none());
    // Looked into anew it begins with one chest.
    screen.look_into(&mut host, ChestLook::new(CHEST_CELL, CHEST, STACK));
    assert_eq!(shown_at(&mut host, &screen, CONTENTS_ID, 3), (None, 0.0), "nothing of the last look is left");
    assert_eq!(click(&mut host, &mut screen, OPEN_BUTTON_ID), Some(ChestOrder { cell: CHEST_CELL, count: 1 }));
}

#[test]
fn the_page_buttons_are_there_only_for_several_pages() {
    for (page_count, is_shown) in [(1, false), (2, true)] {
        let (mut host, screen) = chest_in("modern", page_count);
        shown_at(&mut host, &screen, CONTENTS_ID, 0);
        let view = host.desktop.view(screen.handle).unwrap();
        for id in [PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID, PAGE_NUMBER_BOX_ID] {
            assert_eq!(view.rectangle(view.structure().find(id).unwrap()).width > 0.0, is_shown, "{id} with {page_count} pages");
        }
        assert_eq!(view.has_class(SCREEN_NAME, SEVERAL_PAGES_CLASS), is_shown);
    }
}

#[test]
fn a_chest_nobody_knows_the_contents_of_closes_the_window() {
    let (mut host, mut screen) = chest_in("modern", 1);
    screen.look_into(&mut host, ChestLook::new(CHEST_CELL, CHEST, STACK));
    assert!(!screen.take_contents(&mut host, &ChestContents { chest_vnum: CHEST + 1, items: vec![] }), "an answer about another chest");
    assert!(host.desktop.is_shown(screen.handle));
    assert!(screen.take_contents(&mut host, &ChestContents { chest_vnum: CHEST, items: vec![] }));
    assert!(!host.desktop.is_shown(screen.handle));
    assert!(!screen.take_contents(&mut host, &ChestContents { chest_vnum: CHEST, items: vec![] }), "a late answer finds no look");
}

#[test]
fn the_window_follows_the_stack_and_closes_when_the_chest_is_gone() {
    let (mut host, mut screen) = chest_in("modern", 1);
    slide(&mut host, &mut screen, 1.0);
    screen.cell_holds(&mut host, Some((CHEST, 5)));
    assert_eq!(host.desktop.view(screen.handle).unwrap().text(OPEN_LABEL_ID), Some("5 adet aç"));
    screen.cell_holds(&mut host, Some((CHEST + 1, 5)));
    assert!(!host.desktop.is_shown(screen.handle), "another item lies there");
    screen.look_into(&mut host, ChestLook::new(CHEST_CELL, CHEST, STACK));
    screen.cell_holds(&mut host, None);
    assert!(!host.desktop.is_shown(screen.handle), "nothing lies there");
}

#[test]
fn the_escape_key_ends_the_look() {
    let (mut host, mut screen) = chest_in("modern", 1);
    assert!(host.desktop.escape_pressed());
    for event in host.desktop.take_events() {
        assert_eq!(screen.handle_event(&mut host, &event), None);
    }
    assert!(screen.look().is_none());
}
