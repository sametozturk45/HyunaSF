//! Unit tests of `src/client/app/src/game/screens/storage_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::events::ItemProperties;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface};

use super::*;
use crate::game::item_on_item::EffectOnItems;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for the cells to get their places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

/// On the second page, in its third row.
const STORED_CELL: u8 = 57;
/// Another screen's cell stands for the cell of the inventory window with this number.
const BAG_CELL: usize = 12;

fn storage_in(theme_name: &str, kind: StorageKind) -> (InterfaceHost, StorageScreen, ScreenHandle) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let bag = host.open_screen("inventory", &["bag"], ScreenRole::Window).unwrap();
    let mut screen = StorageScreen::open(&mut host, kind).unwrap();
    screen.apply(&mut host, &StorageNotice::Opened { kind, rows: 27 });
    screen.apply(&mut host, &StorageNotice::ItemPlaced { kind, cell: STORED_CELL, vnum: 27001, properties: ItemProperties { count: 5, ..ItemProperties::default() } });
    screen.set_items(&mut host, vec![InventoryItem { cell: u16::from(STORED_CELL), vnum: 27001, icon_path: "icon/potion.tga".to_owned(), height_cells: 1, count: 5, tooltip: Vec::new(), effect_on_items: EffectOnItems::None, is_switched_on: false }]);
    (host, screen, bag)
}

fn address(host: &InterfaceHost, screen: ScreenHandle, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen, slots: host.desktop.view(screen).unwrap().structure().find(id).unwrap(), cell }
}

fn bag_place(cell: usize) -> ItemPlace {
    ItemPlace { window: 1, cell: cell as u16 }
}

fn wish(host: &mut InterfaceHost, screen: &mut StorageScreen, bag: ScreenHandle, event: InterfaceEvent) -> Option<StorageWish> {
    screen.handle_event(host, &event, |_, address| (address.screen == bag).then(|| bag_place(address.cell)))
}

fn click(host: &mut InterfaceHost, screen: &mut StorageScreen, bag: ScreenHandle, id: &str) -> Option<StorageWish> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap();
    let handle = screen.handle;
    wish(host, screen, bag, InterfaceEvent::ButtonClicked { screen: handle, button })
}

fn is_hidden(host: &mut InterfaceHost, screen: &StorageScreen, id: &str) -> bool {
    host.desktop.layout(InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &RoughSizes);
    let view = host.desktop.view(screen.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    rectangle.width == 0.0 || rectangle.height == 0.0
}

#[test]
fn every_theme_shows_the_open_page_and_keeps_it_over_a_change_of_theme() {
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        let (mut host, mut screen, bag) = storage_in(&theme_name, StorageKind::Safebox);
        assert_eq!(click(&mut host, &mut screen, bag, "page-2"), None);
        host.reload_theme().unwrap();
        screen.refresh(&mut host);
        host.desktop.layout(InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &RoughSizes);
        let slots = address(&host, screen.handle, ITEMS_ID, 0).slots;
        let view = host.desktop.view(screen.handle).unwrap();
        assert_eq!(view.first_shown_cell(slots), 45, "{theme_name}");
        assert_eq!(view.item_at((slots, usize::from(STORED_CELL))).unwrap().count_text.as_deref(), Some("5"), "{theme_name}");
        assert!(host.desktop.is_shown(screen.handle), "{theme_name}");
    }
}

#[test]
fn items_go_into_the_safebox_out_of_it_and_around_in_it() {
    let (mut host, mut screen, bag) = storage_in("modern", StorageKind::Safebox);
    let (stored, free) = (address(&host, screen.handle, ITEMS_ID, usize::from(STORED_CELL)), address(&host, screen.handle, ITEMS_ID, 3));
    let carried = address(&host, bag, "bag", BAG_CELL);
    let mut asked = |from, to| wish(&mut host, &mut screen, bag, InterfaceEvent::ItemMoved { from, to, count: None });
    assert_eq!(asked(carried, free), Some(StorageWish::Ask(StorageRequest::PutIn { place: bag_place(BAG_CELL), cell: 3 })));
    assert_eq!(asked(stored, carried), Some(StorageWish::Ask(StorageRequest::TakeOut { kind: StorageKind::Safebox, cell: STORED_CELL, place: bag_place(BAG_CELL) })));
    assert_eq!(asked(stored, free), Some(StorageWish::Ask(StorageRequest::MoveWithin { from: STORED_CELL, to: 3 })));
    assert_eq!(asked(stored, stored), None);
    assert_eq!(asked(free, carried), None, "nothing lies there any more");
    assert_eq!(asked(carried, carried), None, "that is the bag's own business");
}

#[test]
fn the_mall_only_gives() {
    let (mut host, mut screen, bag) = storage_in("modern", StorageKind::Mall);
    let (stored, free) = (address(&host, screen.handle, ITEMS_ID, usize::from(STORED_CELL)), address(&host, screen.handle, ITEMS_ID, 3));
    let carried = address(&host, bag, "bag", BAG_CELL);
    let mut asked = |from, to| wish(&mut host, &mut screen, bag, InterfaceEvent::ItemMoved { from, to, count: None });
    assert_eq!(asked(carried, free), Some(StorageWish::RefuseToStore));
    assert_eq!(asked(stored, free), None);
    assert_eq!(asked(stored, carried), Some(StorageWish::Ask(StorageRequest::TakeOut { kind: StorageKind::Mall, cell: STORED_CELL, place: bag_place(BAG_CELL) })));
    assert!(is_hidden(&mut host, &screen, CHANGE_PASSWORD_BUTTON_ID));
    assert!(host.desktop.view(screen.handle).unwrap().has_class(ROOT_ID, MALL_CLASS));
}

#[test]
fn a_small_storage_has_a_single_page() {
    let (mut host, mut screen, bag) = storage_in("modern", StorageKind::Safebox);
    assert!(!is_hidden(&mut host, &screen, "page-3") && !is_hidden(&mut host, &screen, CHANGE_PASSWORD_BUTTON_ID));
    click(&mut host, &mut screen, bag, "page-3");
    screen.apply(&mut host, &StorageNotice::Opened { kind: StorageKind::Safebox, rows: 9 });
    assert!(is_hidden(&mut host, &screen, "page-2") && is_hidden(&mut host, &screen, "page-3") && !is_hidden(&mut host, &screen, "page-1"));
    assert_eq!((screen.page, screen.storage().unwrap().items().len()), (0, 0), "it opens empty at its first page");
    let beyond = address(&host, screen.handle, ITEMS_ID, 45);
    assert_eq!(screen.cell_at(&host, beyond), None, "a cell of a page it does not have");
}

#[test]
fn the_server_is_told_only_when_the_user_closes_the_window() {
    let (mut host, mut screen, bag) = storage_in("modern", StorageKind::Safebox);
    assert_eq!(click(&mut host, &mut screen, bag, CHANGE_PASSWORD_BUTTON_ID), Some(StorageWish::ChangePassword));
    screen.withdraw(&mut host);
    assert!(!host.desktop.is_shown(screen.handle) && host.desktop.take_events().is_empty());
    screen.apply(&mut host, &StorageNotice::ItemRemoved { kind: StorageKind::Safebox, cell: 0 });
    assert_eq!(screen.storage(), None, "a word about a closed storage opens nothing");
    screen.apply(&mut host, &StorageNotice::Opened { kind: StorageKind::Safebox, rows: 9 });
    let handle = screen.handle;
    assert_eq!(wish(&mut host, &mut screen, bag, InterfaceEvent::ScreenHidden { screen: handle }), Some(StorageWish::Leave));
    assert_eq!(screen.storage(), None);
}
