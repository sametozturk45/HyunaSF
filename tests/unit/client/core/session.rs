//! Unit tests of `src/client/core/src/session.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_shop_request_carries_the_cell_behind_its_kind() {
    assert_eq!(shop_packet(SHOP_SUBHEADER_CG_BUY, &[BOUGHT_COUNT, 7]), [50, 1, 0, 1, 7]);
    assert_eq!(shop_packet(SHOP_SUBHEADER_CG_END, &[]), [50, 0, 0]);
}

#[test]
fn a_refining_request_names_every_cell_of_the_window() {
    let mut cells = [None; DRAGON_SOUL_REFINE_CELL_COUNT];
    cells[1] = Some(ItemPlace { window: 5, cell: 0x0102 });
    let bytes = dragon_soul_refine_packet(DragonSoulRefinement::Strength.sub_type(), cells);
    assert_eq!(bytes.len(), 47, "header, kind of request and 15 places of 3 bytes");
    assert_eq!(bytes[..8], [205, 4, 1, 0xff, 0xff, 5, 0x02, 0x01], "an empty cell is no cell of the inventory");
    assert_eq!([DragonSoulRefinement::Grade, DragonSoulRefinement::Step].map(DragonSoulRefinement::sub_type), [2, 3]);
    let close = dragon_soul_refine_packet(DS_SUB_HEADER_CLOSE as u8, [None; DRAGON_SOUL_REFINE_CELL_COUNT]);
    assert_eq!((close.len(), close[1]), (47, 1));
    assert!(close[2..].chunks(3).all(|place| place == [1, 0xff, 0xff]));
}

#[test]
fn a_whisper_names_its_addressee_and_ends_with_a_nul_byte() {
    let packet = whisper_packet("Cabbar", b"ho\xFE").unwrap();
    assert_eq!((packet.len(), packet[0]), (28 + 4, 19));
    assert_eq!(packet[1..3], [32, 0], "the length counts the fixed part, the text and its end");
    assert_eq!(packet[3..10], *b"Cabbar\0");
    assert_eq!(packet[28..], *b"ho\xFE\0");
    assert!(whisper_packet("Cabbar", &[b'a'; 70_000]).is_err());
}
