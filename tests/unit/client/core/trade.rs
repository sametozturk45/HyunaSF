//! Unit tests of `src/client/core/src/trade.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, PlayerItemAttribute};

use super::*;

fn notice(packet: Exchange) -> Option<TradeNotice> {
    TradeNotice::decode(&Exchange { header: game_to_client::EXCHANGE, ..packet }.to_wire_bytes()).unwrap()
}

fn told(sub_header: u8, is_me: u8, arg1: i64) -> Option<TradeNotice> {
    notice(Exchange { sub_header, is_me, arg1, ..Exchange::default() })
}

#[test]
fn a_laid_item_names_its_cell_on_the_table_and_the_own_one_its_place_in_the_bag() {
    let mut packet = Exchange { sub_header: 1, is_me: 1, arg1: 27001, arg2: ItemPos { window_type: 0, cell: 9 }, arg3: 200, arg4: ItemPos { window_type: 1, cell: 300 }, look: 7, ..Exchange::default() };
    packet.sockets[2] = 5;
    packet.attr[0] = PlayerItemAttribute { kind: 3, value: 12 };
    let Some(TradeNotice::ItemLaid { is_own, cell, vnum, properties, place }) = notice(packet.clone()) else { panic!("an item is laid down") };
    assert_eq!((is_own, cell, vnum, place), (true, 9, 27001, Some(ItemPlace { window: 1, cell: 300 })));
    assert_eq!((properties.count, properties.sockets[2], properties.attributes[0].kind, properties.attributes[0].value, properties.look), (200, 5, 3, 12, 7));
    let Some(TradeNotice::ItemLaid { is_own, place, .. }) = notice(Exchange { is_me: 0, ..packet.clone() }) else { panic!("an item is laid down") };
    assert_eq!((is_own, place), (false, None));
    assert_eq!(notice(Exchange { arg2: ItemPos { window_type: 0, cell: 256 }, ..packet }), None, "no table has such a cell");
}

#[test]
fn every_other_notice_says_whose_side_it_is_about() {
    assert_eq!(told(0, 0, 77), Some(TradeNotice::Opened { partner_vid: 77 }));
    assert_eq!(told(0, 0, -1), None);
    assert_eq!(told(2, 1, 4), Some(TradeNotice::ItemTakenBack { is_own: true, cell: 4 }));
    for (sub_header, currency) in [(3, Currency::Gold), (8, Currency::Cheque), (10, Currency::Gem)] {
        assert_eq!(told(sub_header, 0, 1_999_999_999), Some(TradeNotice::MoneyLaid { is_own: false, currency, amount: 1_999_999_999 }));
    }
    assert_eq!(told(4, 1, 1), Some(TradeNotice::AcceptanceChanged { is_own: true, has_accepted: true }));
    assert_eq!(told(4, 0, 0), Some(TradeNotice::AcceptanceChanged { is_own: false, has_accepted: false }));
    assert_eq!((told(5, 0, 0), told(6, 0, 0)), (Some(TradeNotice::Closed), Some(TradeNotice::PartnerIsBusy)));
    assert_eq!([7, 9, 11].map(|sub_header| told(sub_header, 0, 0)), [Currency::Gold, Currency::Cheque, Currency::Gem].map(|currency| Some(TradeNotice::TooLittle(currency))));
    assert_eq!(told(12, 0, 0), None);
    let bytes = Exchange::default().to_wire_bytes();
    assert!(TradeNotice::decode(&bytes[..bytes.len() - 1]).is_err(), "a cut packet is an error");
}

#[test]
fn a_request_puts_its_value_where_the_server_reads_it() {
    let bytes = |request: TradeRequest| request.to_wire_bytes();
    assert_eq!(bytes(TradeRequest::Start { vid: 0x0102_0304 }), [27, 0, 4, 3, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    let laid = bytes(TradeRequest::LayItem { place: ItemPlace { window: 1, cell: 0x0102 }, cell: 7 });
    assert_eq!((laid.len(), laid[1], laid[10]), (14, 1, 7));
    assert_eq!(laid[11..], [1, 2, 1]);
    assert_eq!(bytes(TradeRequest::TakeItemBack { cell: 5 })[1..3], [2, 5]);
    let of = |currency| bytes(TradeRequest::LayMoney { currency, amount: 300 })[1..4].to_vec();
    assert_eq!([of(Currency::Gold), of(Currency::Cheque), of(Currency::Gem)], [vec![3, 44, 1], vec![6, 44, 1], vec![7, 44, 1]]);
    assert_eq!([bytes(TradeRequest::Accept)[1], bytes(TradeRequest::Cancel)[1]], [4, 5]);
}
