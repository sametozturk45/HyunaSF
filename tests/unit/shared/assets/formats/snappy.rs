//! Unit tests of `src/shared/assets/src/formats/snappy.rs`; compiled into that module as its `tests` child.

use super::test_support::*;
use super::*;

#[test]
fn literals_of_every_length_form_decompress() {
    for size in [1usize, 60, 61, 256, 257, 70_000] {
        let content: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
        assert_eq!(decompress(&literal_stream(&content), size).unwrap(), content, "{size}");
    }
    assert_eq!(decompress(&[0], 0).unwrap(), b"");
}

#[test]
fn copies_of_every_form_decompress() {
    // "abcd", then a short-distance copy (length 4, distance 4), then a two-byte copy (length 2, distance 8),
    // then a four-byte copy (length 3, distance 1: overlapping, repeats the last byte).
    let mut stream = length_prefix(13);
    stream.extend_from_slice(&[3 << 2, b'a', b'b', b'c', b'd']);
    stream.extend_from_slice(&[TAG_COPY_SHORT_DISTANCE, 4]);
    stream.extend_from_slice(&[(1 << 2) | TAG_COPY_TWO_BYTE_DISTANCE, 8, 0]);
    stream.extend_from_slice(&[(2 << 2) | 3, 1, 0, 0, 0]);
    assert_eq!(decompress(&stream, 13).unwrap(), b"abcdabcdabbbb");
}

#[test]
fn short_distance_copy_uses_the_tag_bits_as_high_distance_bits() {
    let content: Vec<u8> = (0..300usize).map(|index| (index % 7) as u8 + b'a').collect();
    let mut stream = literal_stream(&content);
    stream.splice(..2, length_prefix(305));
    // Length 5 (code 1), distance 300 = (1 << 8) | 44.
    stream.extend_from_slice(&[(1 << 5) | (1 << 2) | TAG_COPY_SHORT_DISTANCE, 44]);
    let output = decompress(&stream, 305).unwrap();
    assert_eq!(&output[300..], &content[..5]);
}

#[test]
fn malformed_streams_are_errors() {
    let stream = literal_stream(b"hello");
    assert_eq!(decompress(&stream, 6), Err(SnappyError::SizeMismatch { produced: 5, expected: 6 }));
    assert_eq!(decompress(&stream[..4], 5), Err(SnappyError::InputOverrun));
    assert_eq!(decompress(&[], 5), Err(SnappyError::InputOverrun));
    // Declares 5 bytes but stops after 2.
    assert_eq!(decompress(&[5, 1 << 2, b'a', b'b'], 5), Err(SnappyError::SizeMismatch { produced: 2, expected: 5 }));
    // A literal longer than the declared size.
    assert_eq!(decompress(&[1, 1 << 2, b'a', b'b'], 1), Err(SnappyError::OutputOverrun));
    // A copy before any output, and a copy that overruns the declared size.
    assert_eq!(decompress(&[4, TAG_COPY_SHORT_DISTANCE, 1], 4), Err(SnappyError::LookBehindOverrun));
    assert_eq!(decompress(&[3, 0, b'a', TAG_COPY_SHORT_DISTANCE, 1], 3), Err(SnappyError::OutputOverrun));
    assert_eq!(decompress(&[3, 0, b'a', TAG_COPY_SHORT_DISTANCE, 0], 3), Err(SnappyError::LookBehindOverrun));
}
