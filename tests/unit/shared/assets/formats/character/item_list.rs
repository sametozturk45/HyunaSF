//! Unit tests of `src/shared/assets/src/formats/character/item_list.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn lines_with_three_or_four_fields_are_read() {
    let table = ItemAssetTable::parse(b"1\tETC\ticon/item/money.tga\td:/ymir work/item/etc/money.gr2\r\n2\tETC\ticon/item/dummy.tga\r\n\r\nbroken line\r\n3\tETC\r\n2\tETC\ticon/item/other.tga\r\n");
    assert_eq!(table.len(), 2);
    assert_eq!(table.get(1).unwrap().model_path.as_deref(), Some("d:/ymir work/item/etc/money.gr2"));
    assert_eq!(table.get(2).unwrap().icon_path, "icon/item/other.tga");
    assert_eq!(table.get(2).unwrap().model_path, None);
    assert_eq!(table.rejected_lines, [4, 5]);
    assert!(table.get(3).is_none());
}
