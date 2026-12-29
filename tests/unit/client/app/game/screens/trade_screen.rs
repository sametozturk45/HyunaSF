//! Unit tests of `src/client/app/src/game/screens/trade_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::events::ItemProperties;
use hyunasf_client::trade::TradeNotice;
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

const POTION: u32 = 27001;
const POTION_CELL: u8 = 7;
/// Another screen's cell stands for the cell of the inventory window with this number.
const BAG_CELL: usize = 12;

fn place(cell: u16) -> ItemPlace {
    ItemPlace { window: 1, cell }
}

/// A trade in which each side has laid down a potion.
fn trading_in(theme_name: &str) -> (InterfaceHost, TradeScreen, ScreenHandle) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let bag = host.open_screen("inventory", &["bag"], ScreenRole::Window).unwrap();
    let mut screen = TradeScreen::open(&mut host).unwrap();
    assert!(!screen.is_shown(&host));
    screen.begin(&mut host, Trade::with(5), "Cabbar (12) ile ticaret".to_owned());
    screen.change(&mut host, |trade| {
        for is_own in [true, false] {
            trade.apply(&TradeNotice::ItemLaid { is_own, cell: POTION_CELL, vnum: POTION, properties: ItemProperties { count: 5, ..ItemProperties::default() }, place: is_own.then(|| place(3)) }, |_| 1);
        }
    });
    let potion = InventoryItem { cell: u16::from(POTION_CELL), vnum: POTION, icon_path: "icon/potion.tga".to_owned(), height_cells: 1, count: 5, tooltip: TooltipLine::lines_of("İksir"), effect_on_items: EffectOnItems::None, is_switched_on: false };
    screen.set_items(&mut host, vec![potion.clone()], vec![potion]);
    (host, screen, bag)
}

fn address(host: &InterfaceHost, screen: ScreenHandle, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen, slots: host.desktop.view(screen).unwrap().structure().find(id).unwrap(), cell }
}

/// What the trade makes of `event`; every cell of the bag's screen is one of the inventory window.
fn action(host: &mut InterfaceHost, screen: &mut TradeScreen, bag: ScreenHandle, event: InterfaceEvent) -> Option<TradeAction> {
    screen.handle_event(host, &event, |_, address| (address.screen == bag).then(|| place(address.cell as u16)))
}

fn click(host: &mut InterfaceHost, screen: &mut TradeScreen, bag: ScreenHandle, button_id: &str) -> Option<TradeAction> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(button_id).unwrap();
    let handle = screen.handle;
    action(host, screen, bag, InterfaceEvent::ButtonClicked { screen: handle, button })
}

#[test]
fn every_theme_shows_both_offers_and_keeps_them_over_a_change_of_theme() {
    for theme_name in ThemeLibrary::discover().unwrap().theme_names() {
        let (mut host, mut screen, _) = trading_in(&theme_name);
        screen.change(&mut host, |trade| {
            trade.apply(&TradeNotice::MoneyLaid { is_own: true, currency: Currency::Gold, amount: 1_250_000 }, |_| 1);
            trade.apply(&TradeNotice::MoneyLaid { is_own: false, currency: Currency::Gem, amount: 3 }, |_| 1);
            trade.apply(&TradeNotice::AcceptanceChanged { is_own: true, has_accepted: true }, |_| 1);
        });
        host.reload_theme().unwrap();
        screen.refresh(&mut host);
        host.desktop.layout(InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &RoughSizes);
        let view = host.desktop.view(screen.handle).unwrap();
        for id in ["own-items", "partner-items"] {
            let shown = view.item_at((view.structure().find(id).unwrap(), usize::from(POTION_CELL))).unwrap();
            assert_eq!((shown.icon.as_str(), shown.count_text.as_deref()), ("icon/potion.tga", Some("5")), "{theme_name}, {id}");
        }
        assert_eq!(["own-gold", "own-gem", "partner-gold", "partner-gem"].map(|id| view.text(id).unwrap()), ["1.250.000", "0", "0", "3"], "{theme_name}");
        let part = |id: &str| view.structure().find(id).unwrap();
        assert_eq!((view.is_selected(part("own-accept-light")), view.is_selected(part("partner-accept-light")), view.is_disabled(part("accept-button"))), (true, false, true), "{theme_name}");
        assert!(screen.is_shown(&host), "{theme_name}");
    }
}

#[test]
fn an_item_is_laid_down_by_carrying_it_onto_the_own_side() {
    let (mut host, mut screen, bag) = trading_in("modern");
    let (own, partner, carried) = (address(&host, screen.handle, "own-items", 2), address(&host, screen.handle, "partner-items", 2), address(&host, bag, "bag", BAG_CELL));
    let moved = |from, to, count| InterfaceEvent::ItemMoved { from, to, count };
    let laid = |is_part_of_stack| Some(TradeAction::LayItem { place: place(BAG_CELL as u16), cell: 2, is_part_of_stack });
    assert_eq!(action(&mut host, &mut screen, bag, moved(carried, own, None)), laid(false));
    assert_eq!(action(&mut host, &mut screen, bag, moved(carried, own, Some(2))), laid(true));
    assert_eq!(action(&mut host, &mut screen, bag, moved(carried, partner, None)), None);
    assert_eq!(action(&mut host, &mut screen, bag, moved(carried, carried, None)), None);
    assert_eq!(action(&mut host, &mut screen, bag, InterfaceEvent::ItemUsed(carried)), None, "an item of the bag is used as always");
}

#[test]
fn an_own_item_is_taken_back_with_either_button_and_the_partners_stays() {
    let (mut host, mut screen, bag) = trading_in("modern");
    let cell = usize::from(POTION_CELL);
    let (own, partner, carried) = (address(&host, screen.handle, "own-items", cell), address(&host, screen.handle, "partner-items", cell), address(&host, bag, "bag", BAG_CELL));
    let taken_back = Some(TradeAction::TakeItemBack { cell: POTION_CELL });
    for event in [InterfaceEvent::ItemUsed(own), InterfaceEvent::ItemMoved { from: own, to: carried, count: None }, InterfaceEvent::ItemDroppedOutside { from: own, count: None }] {
        assert_eq!(action(&mut host, &mut screen, bag, event), taken_back);
    }
    assert_eq!(action(&mut host, &mut screen, bag, InterfaceEvent::ItemUsed(partner)), None);
    assert_eq!(action(&mut host, &mut screen, bag, InterfaceEvent::ItemMoved { from: partner, to: own, count: None }), None);
    assert_eq!([own, partner, carried].map(|from| screen.picked_from_table(&host, from)), [Some(taken_back), Some(None), None]);
}

#[test]
fn the_buttons_ask_for_money_and_accept_and_closing_leaves() {
    let (mut host, mut screen, bag) = trading_in("modern");
    let asked = ["own-gold-button", "own-cheque-button", "own-gem-button"].map(|id| click(&mut host, &mut screen, bag, id));
    assert_eq!(asked, [Currency::Gold, Currency::Cheque, Currency::Gem].map(|currency| Some(TradeAction::AskForMoney(currency))));
    assert_eq!(click(&mut host, &mut screen, bag, "accept-button"), Some(TradeAction::Accept));
    let hidden = InterfaceEvent::ScreenHidden { screen: screen.handle };
    assert_eq!(action(&mut host, &mut screen, bag, hidden.clone()), Some(TradeAction::Leave));
    assert!(screen.trade().is_none() && !screen.is_shown(&host));
    assert_eq!(action(&mut host, &mut screen, bag, hidden), None, "a trade is left once");
}

#[test]
fn a_new_trade_begins_with_an_empty_table() {
    let (mut host, mut screen, _) = trading_in("modern");
    screen.withdraw(&mut host);
    assert!(!screen.is_shown(&host));
    screen.begin(&mut host, Trade::with(6), String::new());
    let view = host.desktop.view(screen.handle).unwrap();
    assert!(view.item_at((view.structure().find("partner-items").unwrap(), usize::from(POTION_CELL))).is_none());
    assert_eq!(screen.trade(), Some(&Trade::with(6)));
}
