//! Unit tests of `src/shared/assets/src/formats/compressed_object.rs`; compiled into that module as its `tests` child.

use super::*;

const TEST_KEY: Key = [11, 22, 33, 44];
/// LZO1X stream of the five literals "hello" plus the end marker.
const HELLO_STREAM: [u8; 9] = [22, b'h', b'e', b'l', b'l', b'o', 17, 0, 0];

fn object(encrypted: bool) -> Vec<u8> {
    let mut body = MAGIC.to_vec();
    body.extend_from_slice(&HELLO_STREAM);
    let encrypted_size = if encrypted {
        let size = body.len();
        body.resize(tiny_encryption::padded_size(size), 0);
        tiny_encryption::encrypt_in_place(&mut body, &TEST_KEY);
        body.len()
    } else {
        0
    };
    let mut data = MAGIC.to_vec();
    for value in [encrypted_size, HELLO_STREAM.len(), 5] {
        data.extend_from_slice(&(value as u32).to_le_bytes());
    }
    data.extend_from_slice(&body);
    data
}

#[test]
fn plain_object_is_decompressed() {
    assert_eq!(decode(&object(false), None).unwrap(), b"hello");
}

#[test]
fn encrypted_object_needs_the_right_key() {
    let data = object(true);
    assert_eq!(decode(&data, Some(&TEST_KEY)).unwrap(), b"hello");
    assert_eq!(decode(&data, None), Err(CompressedObjectError::KeyRequired));
    assert_eq!(decode(&data, Some(&[1, 2, 3, 4])), Err(CompressedObjectError::WrongKey));
}

#[test]
fn malformed_objects_are_errors() {
    assert_eq!(decode(b"MCO", None), Err(CompressedObjectError::Truncated));
    assert_eq!(decode(&[0u8; 32], None), Err(CompressedObjectError::NotACompressedObject));
    let mut truncated = object(false);
    truncated.truncate(22);
    assert_eq!(decode(&truncated, None), Err(CompressedObjectError::Truncated));
}
