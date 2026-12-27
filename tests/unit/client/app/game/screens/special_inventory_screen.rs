//! Unit tests of `src/client/app/src/game/screens/special_inventory_screen.rs`; compiled into that module as its
//! `tests` child. They also cover what the two item windows do together (`item_cells.rs`).

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, TooltipLine};

use super::*;
use crate::game::item_on_item::EffectOnItems;
use crate::game::screens::inventory_screen::InventoryScreen;
use crate::game::screens::item_cells::{InventoryAction, InventoryRequest};
use crate::game::screens::item_use_question::ItemUseQuestionKind;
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
const THEME_NAMES: [&str; 2] = ["classic", "modern"];
/// The first cell of the stones and of the changers, by the server's numbering.
const FIRST_STONE_CELL: u16 = 360;
const FIRST_CHANGER_CELL: u16 = 900;
/// The first cell of the costumes, behind the worn items' cells.
const FIRST_COSTUME_CELL: u16 = 1170;

/// The special inventory of a theme of the repository, shown.
fn special_inventory(theme_name: &str) -> (InterfaceHost, SpecialInventoryScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let special_inventory = SpecialInventoryScreen::open(&mut host).unwrap();
    special_inventory.toggle(&mut host);
    (host, special_inventory)
}

fn item(cell: u16, name: &str, count: u16) -> InventoryItem {
    InventoryItem { cell, vnum: u32::from(cell) + 1000, icon_path: format!("icon/{name}.tga"), height_cells: 1, count, tooltip: TooltipLine::lines_of(name), effect_on_items: EffectOnItems::None, is_switched_on: false }
}

fn address(host: &InterfaceHost, handle: ScreenHandle, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: handle, slots: host.desktop.view(handle).unwrap().structure().find(id).unwrap(), cell }
}

/// The icon of what lies on `cell` of the open page, and whether it stands out.
fn shown(host: &mut InterfaceHost, special_inventory: &SpecialInventoryScreen, cell: usize) -> Option<(String, bool)> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(special_inventory.handle).unwrap();
    let slots = view.structure().find(BAG_ID).unwrap();
    view.item_at((slots, view.first_shown_cell(slots) + cell)).map(|slot_item| (slot_item.icon.clone(), slot_item.is_marked))
}

fn click(host: &mut InterfaceHost, special_inventory: &mut SpecialInventoryScreen, button_id: &str) {
    let button = host.desktop.view(special_inventory.handle).unwrap().structure().find(button_id).unwrap();
    special_inventory.handle_own_event(host, &InterfaceEvent::ButtonClicked { screen: special_inventory.handle, button });
}

fn is_selected(host: &InterfaceHost, special_inventory: &SpecialInventoryScreen, button_id: &str) -> bool {
    let view = host.desktop.view(special_inventory.handle).unwrap();
    view.is_selected(view.structure().find(button_id).unwrap())
}

#[test]
fn the_categories_are_four_pages_each_one_after_the_other() {
    let first_cells = SpecialInventoryCategory::ALL.map(SpecialInventoryCategory::first_cell);
    assert_eq!(first_cells, [180, 360, 540, 720, 900, FIRST_COSTUME_CELL]);
    assert_eq!(first_cells[5] + PAGE_COUNT as u16 * PAGE_CELL_COUNT, END_CELL, "the last category ends where the carried cells end");
    assert!([180, 1079, 1170, 1349].into_iter().all(SpecialInventoryScreen::shows_cell));
    assert!(![1157, 1169, 1350].into_iter().any(SpecialInventoryScreen::shows_cell), "neither the worn items nor the unused cells before and behind the costumes");
    assert!(!SpecialInventoryScreen::shows_cell(179) && !SpecialInventoryScreen::shows_cell(1080), "the bag's cells and the worn items are the inventory window's");
}

#[test]
fn an_item_lies_on_its_page_of_its_category() {
    for theme_name in THEME_NAMES {
        let (mut host, mut special_inventory) = special_inventory(theme_name);
        // A book on the first page, a stone on the first and one on the third page of the stones, and an item of
        // the bag, which is none of this window's.
        special_inventory.set_items(&mut host, &[item(7, "potion", 5), item(182, "book", 1), item(FIRST_STONE_CELL + 4, "stone", 1), item(FIRST_STONE_CELL + 2 * 45 + 9, "far-stone", 1)]);
        assert_eq!((special_inventory.open_page(), shown(&mut host, &special_inventory, 2), shown(&mut host, &special_inventory, 7)), ((SpecialInventoryCategory::Books, 0), Some(("icon/book.tga".to_owned(), false)), None), "{theme_name}");
        assert!(is_selected(&host, &special_inventory, "category-books") && is_selected(&host, &special_inventory, "page-1"), "{theme_name}");
        click(&mut host, &mut special_inventory, "category-stones");
        assert_eq!((shown(&mut host, &special_inventory, 4).map(|(icon, _)| icon), shown(&mut host, &special_inventory, 2)), (Some("icon/stone.tga".to_owned()), None), "{theme_name}");
        click(&mut host, &mut special_inventory, "page-3");
        assert_eq!((special_inventory.open_page(), shown(&mut host, &special_inventory, 9).map(|(icon, _)| icon)), ((SpecialInventoryCategory::Stones, 2), Some("icon/far-stone.tga".to_owned())), "{theme_name}");
        assert!(is_selected(&host, &special_inventory, "category-stones") && !is_selected(&host, &special_inventory, "category-books") && is_selected(&host, &special_inventory, "page-3") && !is_selected(&host, &special_inventory, "page-1"), "{theme_name}");
        // Every category remembers the page it was left at.
        click(&mut host, &mut special_inventory, "category-books");
        assert_eq!((special_inventory.open_page(), is_selected(&host, &special_inventory, "page-1")), ((SpecialInventoryCategory::Books, 0), true), "{theme_name}");
        click(&mut host, &mut special_inventory, "category-stones");
        assert_eq!(special_inventory.open_page(), (SpecialInventoryCategory::Stones, 2), "{theme_name}");
        // The look read anew shows the same page.
        host.reload_theme().unwrap();
        special_inventory.refresh(&mut host);
        assert_eq!(shown(&mut host, &special_inventory, 9).map(|(icon, _)| icon), Some("icon/far-stone.tga".to_owned()), "{theme_name}");
    }
}

#[test]
fn items_are_carried_between_the_bag_and_the_special_inventory() {
    for theme_name in THEME_NAMES {
        let (mut host, mut special_inventory) = special_inventory(theme_name);
        let mut inventory = InventoryScreen::open(&mut host).unwrap();
        inventory.toggle(&mut host);
        click(&mut host, &mut special_inventory, "category-changers");
        click(&mut host, &mut special_inventory, "page-2");
        let page_start = FIRST_CHANGER_CELL + 45;
        let items = [item(3, "sword", 1), item(page_start + 6, "changer", 8), InventoryItem { effect_on_items: EffectOnItems::SetsStone, ..item(page_start + 7, "stone", 1) }];
        inventory.set_items(&mut host, &items);
        special_inventory.set_items(&mut host, &items);
        host.desktop.layout(SURFACE, &RoughSizes);
        let (bag_item, bag_empty) = (address(&host, inventory.handle(), "bag", 3), address(&host, inventory.handle(), "bag", 20));
        // The window's cells keep their numbers whatever page is open; they count from the first book cell.
        let special = |cell: u16| address(&host, special_inventory.handle, BAG_ID, usize::from(cell - FIRST_CELL));
        let (changer, stone, special_empty) = (special(page_start + 6), special(page_start + 7), special(page_start + 44));
        let windows = ItemWindows::of_screens(Some(&inventory), Some(&special_inventory));
        let act = |event: InterfaceEvent| windows.request_of(&host, &event);
        let asked = |action: InventoryAction| Some(InventoryRequest::Act(action));
        // Inside the window, out of it into the bag, and from the bag into it.
        assert_eq!(act(InterfaceEvent::ItemMoved { from: changer, to: special_empty, count: None }), asked(InventoryAction::MoveItem { from: page_start + 6, to: page_start + 44, count: 0 }), "{theme_name}");
        assert_eq!(act(InterfaceEvent::ItemMoved { from: changer, to: bag_empty, count: Some(3) }), asked(InventoryAction::MoveItem { from: page_start + 6, to: 20, count: 3 }), "{theme_name}");
        assert_eq!(act(InterfaceEvent::ItemMoved { from: bag_item, to: special_empty, count: None }), asked(InventoryAction::MoveItem { from: 3, to: page_start + 44, count: 0 }), "{theme_name}");
        // A stone of this window put down on a sword of the bag is set into it, once the user agrees.
        assert_eq!(act(InterfaceEvent::ItemMoved { from: stone, to: bag_item, count: None }), Some(InventoryRequest::ConfirmUseOnItem { from: page_start + 7, to: 3, question: ItemUseQuestionKind::SetStone }), "{theme_name}");
        assert_eq!(act(InterfaceEvent::ItemUsed(changer)), asked(InventoryAction::UseItem { cell: page_start + 6 }), "{theme_name}");
        assert_eq!(act(InterfaceEvent::ItemSplitRequested(changer)), Some(InventoryRequest::AskStackPart { address: changer, cell: page_start + 6 }), "{theme_name}");
        assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: stone, count: None }), Some(InventoryRequest::ConfirmDrop { cell: page_start + 7, count: None }), "{theme_name}");
        // Without the special inventory its cells mean nothing.
        assert_eq!(ItemWindows::of_screens(Some(&inventory), None).request_of(&host, &InterfaceEvent::ItemUsed(changer)), None, "{theme_name}");
    }
}

/// Whether the theme in use has the part `id`.
fn has_part(host: &InterfaceHost, special_inventory: &SpecialInventoryScreen, id: &str) -> bool {
    host.desktop.view(special_inventory.handle).unwrap().structure().find(id).is_some()
}

#[test]
fn a_costume_of_the_costume_page_is_carried_and_not_worn() {
    let (mut host, mut special_inventory) = special_inventory("modern");
    let mut inventory = InventoryScreen::open(&mut host).unwrap();
    inventory.toggle(&mut host);
    click(&mut host, &mut special_inventory, "category-costumes");
    click(&mut host, &mut special_inventory, "page-2");
    assert_eq!(special_inventory.open_page(), (SpecialInventoryCategory::Costumes, 1));
    let page_start = FIRST_COSTUME_CELL + 45;
    // Worn (the costume's place on the body), on the costume page, and a stack in the last cell of all.
    let worn_cell = 1080 + hyunasf_protocol::generated::constants::WEAR_COSTUME_BODY as u16;
    let items = [item(worn_cell, "worn-costume", 1), item(page_start + 3, "costume", 1), item(1349, "last", 4)];
    inventory.set_items(&mut host, &items);
    special_inventory.set_items(&mut host, &items);
    assert_eq!(shown(&mut host, &special_inventory, 3).map(|(icon, _)| icon), Some("icon/costume.tga".to_owned()));
    let part_and_cell = |cell: u16| address(&host, special_inventory.handle, BAG_ID, usize::from(cell - FIRST_CELL));
    let (costume, empty, last) = (part_and_cell(page_start + 3), part_and_cell(page_start + 20), part_and_cell(1349));
    let (worn, bag_empty) = (address(&host, inventory.handle(), "costume-body", 0), address(&host, inventory.handle(), "bag", 20));
    let windows = ItemWindows::of_screens(Some(&inventory), Some(&special_inventory));
    let act = |event: InterfaceEvent| windows.request_of(&host, &event);
    let asked = |action: InventoryAction| Some(InventoryRequest::Act(action));
    assert_eq!(act(InterfaceEvent::ItemUsed(costume)), asked(InventoryAction::UseItem { cell: page_start + 3 }), "a secondary click wears it");
    assert_eq!(act(InterfaceEvent::ItemMoved { from: costume, to: worn, count: None }), asked(InventoryAction::UseItem { cell: page_start + 3 }), "and so does putting it down on the worn one's slot");
    assert_eq!(act(InterfaceEvent::ItemMoved { from: costume, to: empty, count: None }), asked(InventoryAction::MoveItem { from: page_start + 3, to: page_start + 20, count: 0 }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: costume, to: bag_empty, count: None }), asked(InventoryAction::MoveItem { from: page_start + 3, to: 20, count: 0 }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: worn, to: empty, count: None }), asked(InventoryAction::MoveItem { from: worn_cell, to: page_start + 20, count: 0 }), "a worn one is taken off onto the page");
    assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: costume, count: None }), Some(InventoryRequest::ConfirmDrop { cell: page_start + 3, count: None }));
    assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: worn, count: None }), Some(InventoryRequest::RefuseWornDrop));
    assert_eq!(act(InterfaceEvent::ItemSplitRequested(last)), Some(InventoryRequest::AskStackPart { address: last, cell: 1349 }));
}

#[test]
fn the_collect_button_asks_the_server_to_move_the_special_items() {
    let (mut host, mut special_inventory) = special_inventory("modern");
    let button = host.desktop.view(special_inventory.handle).unwrap().structure().find(COLLECT_BUTTON_ID).unwrap();
    let screen = special_inventory.handle;
    assert_eq!(special_inventory.handle_own_event(&mut host, &InterfaceEvent::ButtonClicked { screen, button }), Some(InventoryRequest::CollectSpecialItems));
    assert_eq!(COLLECT_COMMAND, "/collect_special_items");
    assert_eq!(special_inventory.open_page(), (SpecialInventoryCategory::Books, 0), "it turns no page");
}

#[test]
fn a_theme_may_leave_out_the_parts_that_came_later() {
    let required = SpecialInventoryScreen::contract().required_ids;
    assert!(required.contains(&"category-changers") && !required.contains(&"category-costumes") && !required.contains(&COLLECT_BUTTON_ID));
    // Whatever the theme has, the old categories work; and the costumes stay open when the theme changes to one without their button.
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        let (mut host, mut special_inventory) = special_inventory("modern");
        click(&mut host, &mut special_inventory, "category-costumes");
        special_inventory.set_items(&mut host, &[item(FIRST_COSTUME_CELL + 1, "costume", 1), item(182, "book", 1)]);
        host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory(&theme_name)).unwrap();
        special_inventory.refresh(&mut host);
        assert_eq!(shown(&mut host, &special_inventory, 1).map(|(icon, _)| icon), Some("icon/costume.tga".to_owned()), "{theme_name}");
        assert!(!has_part(&host, &special_inventory, "category-costumes") || is_selected(&host, &special_inventory, "category-costumes"), "{theme_name}");
        click(&mut host, &mut special_inventory, "category-books");
        assert_eq!(shown(&mut host, &special_inventory, 2).map(|(icon, _)| icon), Some("icon/book.tga".to_owned()), "{theme_name}");
    }
}

#[test]
fn a_new_item_stands_out_until_the_pointer_was_on_it() {
    let (mut host, mut special_inventory) = special_inventory("classic");
    // A new item of the bag is not this window's to mark.
    special_inventory.mark_new_item(&mut host, 183);
    special_inventory.mark_new_item(&mut host, 4);
    special_inventory.set_items(&mut host, &[item(183, "book", 1), item(184, "old-book", 1)]);
    assert_eq!((shown(&mut host, &special_inventory, 3), shown(&mut host, &special_inventory, 4)), (Some(("icon/book.tga".to_owned(), true)), Some(("icon/old-book.tga".to_owned(), false))));
    let book = address(&host, special_inventory.handle, BAG_ID, 3);
    special_inventory.pointer_is_on_item(&mut host, Some(book));
    assert_eq!(shown(&mut host, &special_inventory, 3), Some(("icon/book.tga".to_owned(), false)));
}
