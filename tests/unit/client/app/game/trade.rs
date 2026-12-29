//! Unit tests of `src/client/app/src/game/trade.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;

use super::*;

const SWORD: u32 = 19;
const POTION: u32 = 27001;

/// A sword is two cells high, everything else one.
fn height_of(vnum: u32) -> u8 {
    if vnum == SWORD { 2 } else { 1 }
}

fn place(cell: u16) -> ItemPlace {
    ItemPlace { window: 1, cell }
}

fn laid(is_own: bool, cell: u8, vnum: u32, bag_cell: u16) -> TradeNotice {
    TradeNotice::ItemLaid { is_own, cell, vnum, properties: ItemProperties { count: 1, ..ItemProperties::default() }, place: is_own.then(|| place(bag_cell)) }
}

fn trade_after(notices: &[TradeNotice]) -> Trade {
    let mut trade = Trade::with(7);
    for notice in notices {
        trade.apply(notice, height_of);
    }
    trade
}

fn offered(bag_cell: u16, height: u8) -> OfferedItem {
    OfferedItem { place: place(bag_cell), height, is_worn: false, may_be_given: true, is_part_of_stack: false }
}

#[test]
fn the_table_shows_what_the_server_says_on_the_side_it_says() {
    let mut trade = trade_after(&[laid(true, 1, SWORD, 6), laid(false, 0, POTION, 0), TradeNotice::MoneyLaid { is_own: false, currency: Currency::Cheque, amount: 3 }, TradeNotice::AcceptanceChanged { is_own: true, has_accepted: true }]);
    assert_eq!(trade.own.items.iter().map(|item| (item.cell, item.vnum, item.height)).collect::<Vec<_>>(), [(1, SWORD, 2)]);
    assert_eq!(trade.partner.items.iter().map(|item| (item.cell, item.vnum, item.height)).collect::<Vec<_>>(), [(0, POTION, 1)]);
    assert_eq!([Currency::Gold, Currency::Cheque, Currency::Gem].map(|currency| (trade.own.money(currency), trade.partner.money(currency))), [(0, 0), (0, 3), (0, 0)]);
    assert_eq!((trade.own.has_accepted, trade.partner.has_accepted), (true, false));
    assert_eq!(trade.offered_places().collect::<Vec<_>>(), [place(6)], "only the own items are held back in the bag");
    trade.apply(&TradeNotice::AcceptanceChanged { is_own: true, has_accepted: false }, height_of);
    trade.apply(&TradeNotice::ItemTakenBack { is_own: true, cell: 1 }, height_of);
    assert_eq!((trade.own.clone(), trade.partner.items.len()), (Offer::default(), 1));
}

#[test]
fn an_item_needs_free_cells_all_the_way_down() {
    // The sword covers the cells 1 and 5.
    let trade = trade_after(&[laid(true, 1, SWORD, 6), laid(false, 2, SWORD, 0)]);
    let fits = |cell: u8, height: u8| trade.check_item(offered(9, height), cell);
    assert_eq!([fits(0, 3), fits(2, 1), fits(9, 1), fits(11, 1)], [Ok(()); 4], "the other side's table is another one");
    for (cell, height) in [(1, 1), (5, 1), (4, 3), (8, 2), (12, 1), (255, 3)] {
        assert_eq!(fits(cell, height), Err(LayingRefusal::NoRoom), "cell {cell}, {height} high");
    }
}

#[test]
fn what_the_server_would_refuse_silently_has_a_reason() {
    let trade = trade_after(&[laid(true, 0, POTION, 6)]);
    let item = offered(9, 1);
    assert_eq!(trade.check_item(OfferedItem { is_worn: true, ..item }, 1), Err(LayingRefusal::Worn));
    assert_eq!(trade.check_item(OfferedItem { may_be_given: false, ..item }, 1), Err(LayingRefusal::NotToBeGiven));
    assert_eq!(trade.check_item(OfferedItem { is_part_of_stack: true, ..item }, 1), Err(LayingRefusal::PartOfStack));
    assert_eq!(trade.check_item(offered(6, 1), 1), Err(LayingRefusal::AlreadyOnTable));
    let mut texts = InterfaceTexts::default();
    texts.add_file(b"EXCHANGE_CANNOT_GIVE\tolmaz\n", CodePage::Windows1254);
    assert_eq!(LayingRefusal::NotToBeGiven.text(&texts), "olmaz");
    assert_eq!((too_little_text(Currency::Gold, &texts), currency_name(Currency::Gem, &texts)), ("Yeterli Yang'a sahip değilsin.", "Gaya"));
}

#[test]
fn each_currency_is_laid_down_once() {
    let trade = trade_after(&[TradeNotice::MoneyLaid { is_own: true, currency: Currency::Gold, amount: 5 }, TradeNotice::MoneyLaid { is_own: false, currency: Currency::Gem, amount: 5 }]);
    assert_eq!([Currency::Gold, Currency::Cheque, Currency::Gem].map(|currency| trade.check_money(currency)), [Err(LayingRefusal::MoneyAlreadyLaid), Ok(()), Ok(())]);
}

#[test]
fn the_table_is_fixed_once_the_other_one_has_accepted_but_not_by_the_own_acceptance() {
    let notices = |is_own| [laid(true, 1, SWORD, 6), TradeNotice::AcceptanceChanged { is_own, has_accepted: true }];
    let (accepted_by_oneself, accepted_by_the_partner) = (trade_after(&notices(true)), trade_after(&notices(false)));
    assert_eq!(accepted_by_oneself.check_item(offered(9, 1), 0), Ok(()));
    assert_eq!(accepted_by_oneself.check_taking_back(5), Some(Ok(1)), "any cell the item covers names it");
    assert_eq!(accepted_by_oneself.check_taking_back(0), None);
    assert_eq!(accepted_by_the_partner.check_item(offered(9, 1), 0), Err(LayingRefusal::PartnerAccepted));
    assert_eq!(accepted_by_the_partner.check_money(Currency::Gold), Err(LayingRefusal::PartnerAccepted));
    assert_eq!(accepted_by_the_partner.check_taking_back(1), Some(Err(LayingRefusal::PartnerAccepted)));
}

#[test]
fn players_trade_from_near() {
    assert!(is_within_reach(Vec2::new(100.0, 0.0), Vec2::new(1099.0, 0.0)));
    assert!(!is_within_reach(Vec2::new(100.0, 0.0), Vec2::new(900.0, 700.0)));
}
