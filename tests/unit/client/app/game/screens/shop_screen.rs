//! Unit tests of `src/client/app/src/game/screens/shop_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::events::ItemProperties;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface, TooltipLine};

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

const POTION_CELL: u8 = 7;
/// Another screen's cell stands for the cell of the inventory window with this number.
const BAG_CELL: usize = 12;

fn shop_in(theme_name: &str) -> (InterfaceHost, ShopScreen, ScreenHandle) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let bag = host.open_screen("inventory", &["bag"], ScreenRole::Window).unwrap();
    let mut shop = ShopScreen::open(&mut host).unwrap();
    shop.visit(&mut host, vec![ShopOffer { cell: POTION_CELL, vnum: 27001, price: 50, cheque: 0, properties: ItemProperties { count: 5, ..ItemProperties::default() } }]);
    shop.set_items(&mut host, vec![InventoryItem { cell: u16::from(POTION_CELL), vnum: 27001, icon_path: "icon/potion.tga".to_owned(), height_cells: 1, count: 5, tooltip: TooltipLine::lines_of("İksir"), effect_on_items: EffectOnItems::None, is_switched_on: false }]);
    (host, shop, bag)
}

fn address(host: &InterfaceHost, screen: ScreenHandle, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen, slots: host.desktop.view(screen).unwrap().structure().find(id).unwrap(), cell }
}

/// What the shop makes of `event`; every cell of the bag's screen is one of the inventory window.
fn request(host: &mut InterfaceHost, shop: &mut ShopScreen, bag: ScreenHandle, event: InterfaceEvent) -> Option<ShopRequest> {
    shop.handle_event(host, &event, |_, address| (address.screen == bag).then_some(address.cell as u16))
}

fn click(host: &mut InterfaceHost, shop: &mut ShopScreen, bag: ScreenHandle, button_id: &str) -> Option<ShopRequest> {
    let button = host.desktop.view(shop.handle).unwrap().structure().find(button_id).unwrap();
    let screen = shop.handle;
    request(host, shop, bag, InterfaceEvent::ButtonClicked { screen, button })
}

#[test]
fn every_theme_shows_the_goods_and_keeps_them_over_a_change_of_theme() {
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        let (mut host, mut shop, bag) = shop_in(&theme_name);
        click(&mut host, &mut shop, bag, SELL_BUTTON_ID);
        host.reload_theme().unwrap();
        shop.refresh(&mut host);
        host.desktop.layout(InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &RoughSizes);
        let slots = address(&host, shop.handle, ITEMS_ID, 0).slots;
        let view = host.desktop.view(shop.handle).unwrap();
        let shown = view.item_at((slots, usize::from(POTION_CELL))).unwrap();
        assert_eq!((shown.icon.as_str(), shown.count_text.as_deref()), ("icon/potion.tga", Some("5")), "{theme_name}");
        assert_eq!((shop.mode(), shop.is_shown(&host)), (Some(TradeMode::Sell), true), "{theme_name}");
    }
}

#[test]
fn a_secondary_click_buys_and_carrying_asks_first() {
    let (mut host, mut shop, bag) = shop_in("modern");
    let (offered, empty) = (address(&host, shop.handle, ITEMS_ID, usize::from(POTION_CELL)), address(&host, shop.handle, ITEMS_ID, 0));
    let carried = address(&host, bag, "bag", BAG_CELL);
    assert_eq!(request(&mut host, &mut shop, bag, InterfaceEvent::ItemUsed(offered)), Some(ShopRequest::Buy { cell: POTION_CELL }));
    assert_eq!(request(&mut host, &mut shop, bag, InterfaceEvent::ItemUsed(carried)), None, "an item of the bag is used as always");
    let moved = |from, to, count| InterfaceEvent::ItemMoved { from, to, count };
    assert_eq!(request(&mut host, &mut shop, bag, moved(offered, carried, None)), Some(ShopRequest::AskToBuy { cell: POTION_CELL }));
    assert_eq!(request(&mut host, &mut shop, bag, moved(offered, empty, None)), None);
    assert_eq!(request(&mut host, &mut shop, bag, moved(carried, empty, None)), Some(ShopRequest::AskToSell { cell: BAG_CELL as u16, count: None }));
    assert_eq!(request(&mut host, &mut shop, bag, moved(carried, offered, Some(3))), Some(ShopRequest::AskToSell { cell: BAG_CELL as u16, count: Some(3) }), "onto something that lies there is the same");
    assert_eq!(request(&mut host, &mut shop, bag, moved(carried, carried, None)), None);
    assert_eq!(request(&mut host, &mut shop, bag, InterfaceEvent::ItemDroppedOutside { from: offered, count: None }), None);
}

#[test]
fn a_button_turns_a_click_into_a_deal_until_it_is_clicked_again() {
    let (mut host, mut shop, bag) = shop_in("modern");
    let of = |address: CellAddress, count: Option<u32>| CarriedItem { from: address, icon: String::new(), count };
    let offered = of(address(&host, shop.handle, ITEMS_ID, usize::from(POTION_CELL)), None);
    let (own, part) = (address(&host, bag, "bag", BAG_CELL), Some(4));
    assert_eq!(shop.request_of_picked(&offered, None), None, "with no button down an item is only carried");
    assert_eq!(click(&mut host, &mut shop, bag, BUY_BUTTON_ID), Some(ShopRequest::Hint(TradeMode::Buy)));
    assert_eq!(shop.request_of_picked(&offered, None), Some(ShopRequest::AskToBuy { cell: POTION_CELL }));
    assert_eq!(shop.request_of_picked(&of(own, None), Some(12)), Some(ShopRequest::Hint(TradeMode::Buy)), "the bag is not what this mode is about");
    assert_eq!(click(&mut host, &mut shop, bag, SELL_BUTTON_ID), Some(ShopRequest::Hint(TradeMode::Sell)), "one mode ends the other");
    assert_eq!(shop.request_of_picked(&of(own, part), Some(12)), Some(ShopRequest::AskToSell { cell: 12, count: Some(4) }));
    assert_eq!(shop.request_of_picked(&offered, None), Some(ShopRequest::Hint(TradeMode::Sell)));
    assert_eq!(shop.request_of_picked(&of(own, None), None), None, "something of a third window is carried on");
    assert_eq!(click(&mut host, &mut shop, bag, SELL_BUTTON_ID), None);
    assert_eq!(shop.mode(), None);
}

#[test]
fn closing_the_window_is_told_and_putting_it_away_is_not() {
    let (mut host, mut shop, bag) = shop_in("modern");
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    let requests: Vec<ShopRequest> = events.into_iter().filter_map(|event| request(&mut host, &mut shop, bag, event)).collect();
    assert_eq!((requests, shop.offers().len()), (vec![ShopRequest::Leave], 0));
    let (mut host, mut shop, _) = shop_in("modern");
    shop.withdraw(&mut host);
    assert!(!shop.is_shown(&host) && host.desktop.take_events().is_empty());
}
