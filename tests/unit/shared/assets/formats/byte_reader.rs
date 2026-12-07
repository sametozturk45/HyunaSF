//! Unit tests of `src/shared/assets/src/formats/byte_reader.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn reads_little_endian_values_and_stops_at_the_end() {
    let data = [1, 0, 0, 0, 0, 0, 0x80, 0x3f, b'a', b'b', 0, b'z', 7];
    let mut reader = ByteReader::new(&data, "test");
    assert_eq!(reader.peek_unsigned_32(), Some(1));
    assert_eq!(reader.unsigned_32().unwrap(), 1);
    assert_eq!(reader.real().unwrap(), 1.0);
    assert_eq!(reader.fixed_text(4).unwrap(), "ab");
    assert_eq!(reader.byte().unwrap(), 7);
    assert!(reader.is_at_end());
    let error = reader.unsigned_32().unwrap_err();
    assert!(error.to_string().contains("konum 13"), "{error}");
    assert_eq!(reader.peek_unsigned_32(), None);
}
