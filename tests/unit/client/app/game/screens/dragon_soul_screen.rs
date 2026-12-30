//! Unit tests of `src/client/app/src/game/screens/dragon_soul_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, SlotItem};

use super::*;
use crate::game::dragon_soul::DragonStone;
use crate::game::item_on_item::EffectOnItems;
use crate::game::screens::alchemy_items::AlchemyItem;
use crate::game::screens::item_cells::InventoryItem;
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

fn screen() -> (InterfaceHost, DragonSoulScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let screen = DragonSoulScreen::open(&mut host).unwrap();
    screen.show(&mut host);
    (host, screen)
}

fn item(place: ItemPlace, vnum: u32, role: AlchemyRole) -> AlchemyItem {
    AlchemyItem { place, role, shown: InventoryItem { cell: place.cell, vnum, icon_path: format!("icon/{vnum}.tga"), height_cells: 1, count: 1, tooltip: Vec::new(), effect_on_items: EffectOnItems::None, is_switched_on: false } }
}

fn stone(place: ItemPlace, vnum: u32, has_time_left: bool) -> AlchemyItem {
    item(place, vnum, AlchemyRole::Stone { stone: DragonStone::from_vnum(vnum).unwrap(), has_time_left })
}

fn address(host: &InterfaceHost, screen: &DragonSoulScreen, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: screen.handle, slots: host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap(), cell }
}

/// What lies in `cell` of the part `id`, counted from the first cell the part shows.
fn shown(host: &mut InterfaceHost, screen: &DragonSoulScreen, id: &str, cell: usize) -> Option<SlotItem> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    let slots = view.structure().find(id).unwrap();
    view.item_at((slots, view.first_shown_cell(slots) + cell)).cloned()
}

fn click(host: &mut InterfaceHost, screen: &mut DragonSoulScreen, id: &str, items: &AlchemyItems) -> Option<DragonSoulRequest> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap();
    screen.handle_own_event(host, &InterfaceEvent::ButtonClicked { screen: screen.handle, button }, items)
}

fn is_selected(host: &InterfaceHost, screen: &DragonSoulScreen, id: &str) -> bool {
    let view = host.desktop.view(screen.handle).unwrap();
    view.is_selected(view.structure().find(id).unwrap())
}

/// The first cell of the box of the second kind's third grade.
const RUBY_BOX: u16 = 192 + 64;

#[test]
fn a_stone_lies_in_the_box_of_its_kind_and_grade_and_the_boxes_are_turned_by_two_rows_of_buttons() {
    let (mut host, mut screen) = screen();
    let items = AlchemyItems::new(vec![stone(stone_inventory_place(3), 110_000, true), stone(stone_inventory_place(RUBY_BOX + 1), 122_000, false)]);
    screen.set_items(&mut host, &items);
    assert_eq!(shown(&mut host, &screen, BAG_ID, 3).map(|item| (item.icon, item.is_dimmed)), Some(("icon/110000.tga".to_owned(), false)));
    assert_eq!(click(&mut host, &mut screen, "kind-2", &items), None);
    assert_eq!(click(&mut host, &mut screen, "grade-3", &items), None);
    assert_eq!(shown(&mut host, &screen, BAG_ID, 1).map(|item| (item.icon, item.is_dimmed)), Some(("icon/122000.tga".to_owned(), true)), "a stone without time left is held back");
    assert!(is_selected(&host, &screen, "kind-2") && is_selected(&host, &screen, "grade-3") && !is_selected(&host, &screen, "kind-1") && !is_selected(&host, &screen, "grade-1"));
    assert_eq!(host.desktop.view(screen.handle).unwrap().text(KIND_TITLE_ID), Some("DRAGONSOUL_TAP_TITLE_2"));
    let (grade, places) = screen.open_box();
    assert_eq!((grade, places.map(|place| place.cell).collect::<Vec<_>>()), (2, (RUBY_BOX..RUBY_BOX + 32).collect()));
    // The look read anew shows the same.
    host.reload_theme().unwrap();
    screen.refresh(&mut host);
    assert!(shown(&mut host, &screen, BAG_ID, 1).is_some() && is_selected(&host, &screen, "kind-2"));
}

#[test]
fn stones_in_the_refining_window_are_held_back_and_new_ones_stand_out_until_looked_at() {
    let (mut host, mut screen) = screen();
    let place = stone_inventory_place(3);
    screen.set_items(&mut host, &AlchemyItems::new(vec![stone(place, 110_000, true)]));
    screen.set_held_back_places(&mut host, HashSet::from([place]));
    assert!(shown(&mut host, &screen, BAG_ID, 3).unwrap().is_dimmed);
    screen.set_held_back_places(&mut host, HashSet::new());
    screen.mark_new_item(&mut host, 3);
    let marked = shown(&mut host, &screen, BAG_ID, 3).unwrap();
    assert!(!marked.is_dimmed && marked.is_marked);
    let hovered = address(&host, &screen, BAG_ID, 3);
    screen.pointer_is_on_item(&mut host, Some(hovered));
    assert!(!shown(&mut host, &screen, BAG_ID, 3).unwrap().is_marked);
}

#[test]
fn a_deck_works_only_with_a_stone_that_has_time_left_and_as_long_as_the_server_says() {
    let (mut host, mut screen) = screen();
    let expired = AlchemyItems::new(vec![stone(worn_stone_place(0, 0), 110_000, false), stone(worn_stone_place(1, 1), 120_000, true)]);
    assert_eq!(click(&mut host, &mut screen, ACTIVATE_BUTTON_ID, &expired), None, "the stone of the other deck does not count");
    assert_eq!(click(&mut host, &mut screen, "deck-2", &expired), None);
    let activate = click(&mut host, &mut screen, ACTIVATE_BUTTON_ID, &expired);
    assert_eq!(activate, Some(DragonSoulRequest::ActivateDeck { deck: 1 }));
    assert_eq!(activate.unwrap().chat_line().as_deref(), Some("/dragon_soul activate 1"));
    assert!(!is_selected(&host, &screen, ACTIVATE_BUTTON_ID), "asking is not enough");
    // The server puts a deck to work: it is the one that is shown.
    screen.set_active_deck(&mut host, Some(0));
    assert!(is_selected(&host, &screen, ACTIVATE_BUTTON_ID) && is_selected(&host, &screen, "deck-1"));
    assert_eq!(click(&mut host, &mut screen, "deck-1", &expired), None, "it is open already");
    assert_eq!(click(&mut host, &mut screen, ACTIVATE_BUTTON_ID, &expired), Some(DragonSoulRequest::DeactivateDeck));
    assert_eq!(click(&mut host, &mut screen, "deck-2", &expired), Some(DragonSoulRequest::DeactivateDeck), "the working deck rests before the other one is opened");
    assert!(is_selected(&host, &screen, "deck-2"));
    screen.set_active_deck(&mut host, None);
    assert!(!is_selected(&host, &screen, ACTIVATE_BUTTON_ID) && is_selected(&host, &screen, "deck-2"));
    assert_eq!(DragonSoulRequest::DeactivateDeck.chat_line().as_deref(), Some("/dragon_soul deactivate"));
}

#[test]
fn what_is_done_with_a_stone_is_asked_told_or_moved() {
    let (mut host, mut screen) = screen();
    let (diamond, expired, worn, tool, free) = (stone_inventory_place(0), stone_inventory_place(1), worn_stone_place(0, 1), ItemPlace { window: INVENTORY as u8, cell: 7 }, stone_inventory_place(9));
    let items = AlchemyItems::new(vec![stone(diamond, 110_000, true), stone(expired, 110_010, false), stone(worn, 120_000, true), item(tool, 100_100, AlchemyRole::StoneTool)]);
    screen.set_items(&mut host, &items);
    host.desktop.layout(SURFACE, &RoughSizes);
    let bag = |place: ItemPlace| address(&host, &screen, BAG_ID, usize::from(place.cell));
    let slot = |id: &str| address(&host, &screen, id, 0);
    // An address of another window: the inventory's, as far as the test is concerned.
    let elsewhere = CellAddress { cell: 999, ..slot("stone-1") };
    let request = |event: InterfaceEvent, is_refining: bool| screen.request_of(&host, &event, &items, |_| Some(tool), is_refining);
    let used = |address: CellAddress, is_refining: bool| request(InterfaceEvent::ItemUsed(address), is_refining);
    let moved = |from: CellAddress, to: CellAddress| request(InterfaceEvent::ItemMoved { from, to, count: None }, false);
    assert_eq!(used(bag(diamond), false), Some(DragonSoulRequest::AskToWear { from: diamond, to: worn_stone_place(0, 0) }));
    assert_eq!(used(bag(expired), false), Some(DragonSoulRequest::Tell { text_key: EXPIRED_KEY }));
    assert_eq!(used(bag(expired), true), Some(DragonSoulRequest::Refine { place: expired }), "the refining window takes any stone");
    assert_eq!(used(slot("stone-2"), true), Some(DragonSoulRequest::AskToTakeOff { from: worn, to: ANY_FREE_CELL }));
    assert_eq!(moved(bag(diamond), slot("stone-1")), Some(DragonSoulRequest::AskToWear { from: diamond, to: worn_stone_place(0, 0) }));
    assert_eq!(moved(bag(diamond), slot("stone-3")), Some(DragonSoulRequest::Tell { text_key: WRONG_SLOT_KEY }));
    assert_eq!(moved(bag(expired), slot("stone-1")), Some(DragonSoulRequest::Tell { text_key: EXPIRED_KEY }));
    assert_eq!(moved(bag(diamond), slot("stone-2")), None, "a stone lies there already");
    assert_eq!(moved(bag(diamond), bag(free)), Some(DragonSoulRequest::MoveItem { from: diamond, to: free }));
    assert_eq!(moved(bag(diamond), bag(expired)), None);
    assert_eq!(moved(slot("stone-2"), bag(free)), Some(DragonSoulRequest::AskToTakeOff { from: worn, to: free }));
    assert_eq!(request(InterfaceEvent::ItemDroppedOutside { from: bag(diamond), count: None }, false), Some(DragonSoulRequest::AskToDrop { cell: 0 }));
    assert_eq!(request(InterfaceEvent::ItemDroppedOutside { from: slot("stone-2"), count: None }, false), Some(DragonSoulRequest::RefuseWornDrop));
    // A tool of the inventory works on stones, worn or not, and on nothing else.
    let mut other_host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let _first = DragonSoulScreen::open(&mut other_host).unwrap();
    let from_inventory = CellAddress { screen: DragonSoulScreen::open(&mut other_host).unwrap().handle, ..elsewhere };
    assert_eq!(moved(from_inventory, bag(expired)), Some(DragonSoulRequest::UseItemOnItem { from: tool, to: expired }));
    assert_eq!(moved(from_inventory, slot("stone-2")), Some(DragonSoulRequest::UseItemOnItem { from: tool, to: worn }));
    assert_eq!(moved(from_inventory, bag(free)), None);
}

#[test]
fn all_six_stones_of_a_deck_are_shown_in_every_theme() {
    let library = ThemeLibrary::discover().unwrap();
    // A stone of every kind, worn in the first deck; the second deck has one.
    let vnum_of_kind = |kind: usize| 110_000 + 10_000 * kind as u32;
    let mut worn: Vec<AlchemyItem> = (0..KIND_COUNT).map(|kind| stone(worn_stone_place(0, kind), vnum_of_kind(kind), true)).collect();
    assert_eq!(worn.iter().map(|stone| stone.place.cell).collect::<Vec<_>>(), (1112..=1117).collect::<Vec<_>>());
    worn.push(stone(worn_stone_place(1, 0), 111_000, true));
    let items = AlchemyItems::new(worn);
    for theme_name in library.theme_names() {
        let mut host = InterfaceHost::new(library.theme_directory(&theme_name), InterfaceTexts::default());
        let mut screen = DragonSoulScreen::open(&mut host).unwrap();
        screen.show(&mut host);
        screen.set_items(&mut host, &items);
        let icons = |host: &mut InterfaceHost, screen: &DragonSoulScreen| WORN_STONE_IDS.map(|id| shown(host, screen, id, 0).map(|item| item.icon));
        assert_eq!(icons(&mut host, &screen), std::array::from_fn(|kind| Some(format!("icon/{}.tga", vnum_of_kind(kind)))), "{theme_name}");
        click(&mut host, &mut screen, "deck-2", &items);
        assert_eq!(icons(&mut host, &screen), [Some("icon/111000.tga".to_owned()), None, None, None, None, None], "{theme_name}");
    }
}
