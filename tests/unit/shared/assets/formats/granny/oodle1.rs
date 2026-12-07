//! Unit tests of `src/shared/assets/src/formats/granny/oodle1.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn parameter_bit_fields() {
    let first: u32 = 256 | (70_000 << 9);
    let second: u32 = 200 | (1234 << 19);
    let mut block = Vec::new();
    block.extend_from_slice(&first.to_le_bytes());
    block.extend_from_slice(&second.to_le_bytes());
    block.extend_from_slice(&[1, 2, 3, 4]);
    let parameters = Parameters::parse(&block);
    assert_eq!((parameters.decoded_value_max, parameters.backref_value_max, parameters.decoded_count, parameters.highbit_count), (256, 70_000, 200, 1234));
    assert_eq!(parameters.sizes_count, [1, 2, 3, 4]);
}

#[test]
fn empty_and_short_inputs() {
    assert_eq!(decompress(&[], 8, 0, 0).unwrap(), vec![0; 8]);
    assert_eq!(decompress(&[0; 10], 8, 0, 0), Err(Oodle1Error::MissingParameters));
}

#[test]
fn garbage_never_panics() {
    // Whatever the stream holds, the decoder must end with a result of the right size or an error.
    for seed in 0u32..64 {
        let compressed: Vec<u8> = (0..400u32).map(|index| (index.wrapping_mul(2_654_435_761).wrapping_add(seed.wrapping_mul(97)) >> 13) as u8).collect();
        if let Ok(output) = decompress(&compressed, 300, 100, 200) {
            assert_eq!(output.len(), 300);
        }
    }
}
