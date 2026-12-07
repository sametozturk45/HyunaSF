//! Unit tests of `src/shared/proto/src/names.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn skips_the_header_and_nameless_rows_and_keeps_raw_bytes() {
    let map = NameMap::parse("item_names.txt", b"VNUM\tLOCALE_NAME\r\n1\tYang\r\n2\r\n3\tS\xE9ra\r\n1\tYang2\r\n");
    assert_eq!(map.len(), 2);
    assert_eq!(map.get(1), Some(&b"Yang2"[..]), "the later row wins");
    assert_eq!(map.get(3), Some(&b"S\xE9ra"[..]));
    assert_eq!(map.get(2), None);
}
