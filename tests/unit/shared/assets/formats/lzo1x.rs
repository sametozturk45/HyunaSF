//! Unit tests of `src/shared/assets/src/formats/lzo1x.rs`; compiled into that module as its `tests` child.

use super::*;

/// End of stream marker: match instruction 17 with distance 0.
const END_MARKER: [u8; 3] = [17, 0, 0];

fn stream(parts: &[&[u8]]) -> Vec<u8> {
    parts.iter().flat_map(|part| part.iter().copied()).chain(END_MARKER).collect()
}

#[test]
fn literal_only_stream() {
    // First byte 17 + 5: five literals.
    assert_eq!(decompress(&stream(&[&[22], b"hello"]), 5).unwrap(), b"hello");
}

#[test]
fn literal_run_then_overlapping_match() {
    // 4 literals "abcd" (first byte 21), then an M2 match: length 6 (code (6-1)<<5), distance 4 -> ((4-1)&7)<<2, high 0.
    let instruction = (5 << 5) | (3 << 2);
    assert_eq!(decompress(&stream(&[&[21], b"abcd", &[instruction, 0]]), 10).unwrap(), b"abcdabcdab");
}

#[test]
fn long_literal_run_with_extended_length() {
    let literals: Vec<u8> = (0..300u32).map(|value| (value % 251) as u8).collect();
    // Instruction 0, then extended length: 300 - 3 - 15 = 282 = 255 + 27 -> one zero byte, then 27.
    assert_eq!(decompress(&stream(&[&[0, 0, 27], &literals]), 300).unwrap(), literals);
}

#[test]
fn match_with_trailing_literals() {
    // "abcd", M2 match length 3 distance 4 with 2 trailing literals "xy".
    let instruction = (2 << 5) | (3 << 2) | 2;
    assert_eq!(decompress(&stream(&[&[21], b"abcd", &[instruction, 0], b"xy"]), 9).unwrap(), b"abcdabcxy");
}

#[test]
fn damaged_streams_are_errors() {
    assert_eq!(decompress(&[22, b'a'], 5), Err(Lzo1xError::InputOverrun));
    assert_eq!(decompress(&stream(&[&[22], b"hello"]), 4), Err(Lzo1xError::OutputOverrun));
    assert_eq!(decompress(&stream(&[&[22], b"hello"]), 6), Err(Lzo1xError::SizeMismatch { produced: 5, expected: 6 }));
    let instruction = (5 << 5) | (7 << 2);
    assert_eq!(decompress(&stream(&[&[21], b"abcd", &[instruction, 0]]), 10), Err(Lzo1xError::LookBehindOverrun));
}
