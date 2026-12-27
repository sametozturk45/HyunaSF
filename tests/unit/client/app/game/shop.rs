//! Unit tests of `src/client/app/src/game/shop.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_client::events::ItemProperties;

use super::*;

fn texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    texts.add_file("CHEQUE_SYSTEM_SELL_PRICE\t[Fiyat]\nCHEQUE_SYSTEM_YANG\t%s Yang\nCHEQUE_SYSTEM_WON\t%s Won\nTOOLTIP_ANTI_SELL\tOlmaz\n".as_bytes(), CodePage::for_language_code("tr"));
    texts
}

fn written(lines: &[TooltipLine]) -> Vec<(&str, Option<&str>)> {
    lines.iter().map(|line| (line.text.as_str(), line.class)).collect()
}

#[test]
fn a_shopkeeper_pays_a_fifth_of_the_whole_stack() {
    let potion = ClientItemDetails { sell_price: 30, ..ClientItemDetails::default() };
    assert_eq!((sale_price(&potion, 1), sale_price(&potion, 200)), (Some(6), Some(1200)));
    // Several of these go for one yang.
    let arrow = ClientItemDetails { sell_price: 2, flags: ITEM_FLAG_COUNT_PER_1GOLD, ..ClientItemDetails::default() };
    assert_eq!(sale_price(&arrow, 100), Some(10));
    assert_eq!(sale_price(&ClientItemDetails { sell_price: 0, ..arrow }, 100), Some(20), "a price of zero divides nothing");
    assert_eq!(sale_price(&ClientItemDetails { anti_flags: ITEM_ANTIFLAG_SELL, ..potion }, 1), None);
    assert_eq!(sale_price(&ClientItemDetails { sell_price: u32::MAX, ..potion }, 200), Some(i64::from(u32::MAX) * 200 / 5));
}

#[test]
fn prices_stand_under_the_goods_and_over_the_items_of_the_bag() {
    let mut offer = ShopOffer { cell: 0, vnum: 1, price: 1_250_000, cheque: 0, properties: ItemProperties::default() };
    assert_eq!(written(&offer_price_lines(&offer, &texts())), [("", None), ("[Fiyat]", Some("condition")), ("1.250.000 Yang", Some("condition"))]);
    offer.cheque = 3;
    assert_eq!(written(&offer_price_lines(&offer, &texts()))[2], ("3 Won", Some("condition")));
    assert_eq!(written(&sale_price_lines(Some(6), &texts())), [("[Fiyat]", Some("condition")), ("6 Yang", Some("condition")), ("", None)]);
    assert_eq!(written(&sale_price_lines(None, &texts()))[1], ("Olmaz", Some("disabled")));
}

#[test]
fn a_visit_ends_ten_metres_from_where_it_began() {
    let opened_at = Vec2::new(5000.0, 5000.0);
    assert!(!has_walked_away(opened_at, Vec2::new(6000.0, 4000.0)), "the range holds along each axis");
    assert!(has_walked_away(opened_at, Vec2::new(6001.0, 5000.0)));
    assert!(has_walked_away(opened_at, Vec2::new(5000.0, 3999.0)));
}
