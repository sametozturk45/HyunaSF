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
