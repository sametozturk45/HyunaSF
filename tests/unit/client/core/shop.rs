//! Unit tests of `src/client/core/src/shop.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::common_packets::ShopItem;
use hyunasf_protocol::generated::headers::game_to_client as header;

use super::*;

fn packet(subheader: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = Shop { header: header::SHOP, size: (Shop::WIRE_SIZE + body.len()) as u16, subheader: subheader as u8 }.to_wire_bytes();
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn an_opened_shop_names_its_goods_by_their_cells() {
    let mut start = ShopStart { owner_vid: 77, ..ShopStart::default() };
    start.items[0] = ShopItem { vnum: 27001, price: 150, count: 5, ..ShopItem::default() };
    start.items[39] = ShopItem { vnum: 19, price: 3_000_000_000, cheque: 2, count: 1, sockets: [1, 0, 0, 0, 0, 0], ..ShopItem::default() };
    let Some(ShopNotice::Opened { shopkeeper_vid, offers }) = ShopNotice::decode(&packet(SHOP_SUBHEADER_GC_START, &start.to_wire_bytes())).unwrap() else { panic!("the shop opens") };
    assert_eq!(shopkeeper_vid, 77);
    assert_eq!(offers.iter().map(|offer| (offer.cell, offer.vnum, offer.price, offer.cheque, offer.properties.count, offer.properties.sockets[0])).collect::<Vec<_>>(), [(0, 27001, 150, 0, 5, 0), (39, 19, 3_000_000_000, 2, 1, 1)]);
}

#[test]
fn the_answers_of_a_shop_have_no_body() {
    let notice = |subheader: u32| ShopNotice::decode(&packet(subheader, &[])).unwrap();
    assert_eq!(notice(1), Some(ShopNotice::Closed));
    assert_eq!(notice(4), Some(ShopNotice::Bought));
    let refusals = [(5, ShopRefusal::NotEnoughMoney), (6, ShopRefusal::SoldOut), (7, ShopRefusal::InventoryFull), (8, ShopRefusal::InvalidPlace), (9, ShopRefusal::SoldOut), (11, ShopRefusal::NotEnoughYang)];
    for (subheader, refusal) in refusals {
        assert_eq!(notice(subheader), Some(ShopNotice::Refused(refusal)), "{subheader}");
    }
    assert_eq!(notice(10), None, "a shop with tabs is not known");
}

#[test]
fn a_cut_shop_is_an_error() {
    let bytes = packet(SHOP_SUBHEADER_GC_START, &ShopStart::default().to_wire_bytes());
    assert!(ShopNotice::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(ShopNotice::decode(&bytes[..2]).is_err());
}
