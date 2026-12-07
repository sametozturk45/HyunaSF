//! Unit tests of `src/shared/assets/src/formats/granny/bitknit.rs`; compiled into that module as its `tests` child.

use super::*;

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

#[test]
fn stored_quantum_is_copied() {
    let mut data = words(&[BITKNIT2_MAGIC, 0]);
    data.extend_from_slice(b"granny!!");
    assert_eq!(decompress(&data, 8).unwrap(), b"granny!!");
    assert_eq!(decompress(&data, 0).unwrap(), b"");
    // More output requested than stored: the stream runs out.
    assert_eq!(decompress(&data, 9), Err(BitKnitError::UnexpectedEnd));
}

/// The compressed fix-up table of section 0 of `item/weapon/07000.gr2` (52 records of 12 bytes, 288 bytes
/// coded): a real coded quantum with literals, copies and recent offset hits.
const WEAPON_FIXUP_STREAM_HEX: [&str; 5] = ["b1752f0511c0c77e840003ad707efd03ba021082e0035523dc8bc6feb5fcdc02ef01caae0a02e1830efc9582ef818b0f2a84da7e957c6b003b821c7e6c005cfd", "55fe4465f9fcf0238a05e38bb6a53e0cc2855e8216ca2e006385fb009eacf9893e7dad64d4070a801efe109781913801a77e3982abfeec05b9fc1a7cc7018400", "fec963f0fe082d7c8a01fe803d400802e6820acb0487577d24fed062ea834301c128c600e0831508affe82b19b83be81577e74a303fd397ee7a5f390d6fa1c00", "fdfdfa96b98ea684b48d8b7d881343025b822efaee17690a9a8fb111affe0e834f04f880a6fe81807eb2620a0e7f2846ad490b301b8686bc22e5cafca0fea101", "017ec4fdad9675317d08080381fa178af4febc025d7d561f6c02ff8ddf03f37e"];

fn hex_bytes(lines: &[&str]) -> Vec<u8> {
    let text: String = lines.concat();
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
}

#[test]
fn coded_quantum_of_a_real_fixup_table() {
    let compressed = hex_bytes(&WEAPON_FIXUP_STREAM_HEX);
    assert_eq!(compressed.len(), 288);
    let expanded = decompress(&compressed, 52 * 12).unwrap();
    // Every record is (offset in section 0, target section, target offset): offsets grow, the file has 8
    // sections, targets lie inside the expanded image (33720 bytes in total).
    let records: Vec<[u32; 3]> = expanded.as_chunks::<12>().0.iter().map(|record| std::array::from_fn(|field| u32::from_le_bytes(record[field * 4..field * 4 + 4].try_into().unwrap()))).collect();
    assert!(records.windows(2).all(|pair| pair[0][0] < pair[1][0]));
    assert!(records.iter().all(|record| record[0] % 4 == 0 && record[0] < 4376 && record[1] < 8 && record[2] < 33720));
    assert_eq!(records[0][0], 0);
    // One byte short of the stream: the decoder runs out of words.
    assert!(decompress(&compressed[..compressed.len() - 2], 52 * 12).is_err());
}

#[test]
fn foreign_and_truncated_data_are_errors() {
    assert_eq!(decompress(&[], 4), Err(BitKnitError::MissingMagic));
    assert_eq!(decompress(&words(&[0x1234, 0]), 4), Err(BitKnitError::MissingMagic));
    assert_eq!(decompress(&words(&[BITKNIT2_MAGIC]), 4), Err(BitKnitError::UnexpectedEnd));
    assert_eq!(decompress(&words(&[BITKNIT2_MAGIC, 0x8000]), 4), Err(BitKnitError::UnexpectedEnd));
    // Random coded data never ends in the initial states.
    let noise: Vec<u16> = std::iter::once(BITKNIT2_MAGIC).chain((1..400u32).map(|value| (value.wrapping_mul(40503) >> 3) as u16 | 1)).collect();
    assert!(decompress(&words(&noise), 64).is_err());
}

#[test]
fn initial_models_cover_the_whole_range() {
    let model = DeferredAdaptiveModel::<COMMAND_SYMBOL_COUNT, COMMAND_RARE_SYMBOL_COUNT>::new();
    assert_eq!(model.table.sums[0], 0);
    assert_eq!(u32::from(model.table.sums[COMMAND_SYMBOL_COUNT]), FREQUENCY_TOTAL);
    assert!(model.table.sums.windows(2).all(|pair| pair[0] < pair[1]));
    // The rare symbols have frequency 1, the others about 2^15 / 264.
    assert_eq!(model.table.frequency(COMMAND_SYMBOL_COUNT - 1), 1);
    assert!(model.table.frequency(0) > 100);
    for code in [0, 1, 123, 20000, FREQUENCY_TOTAL - 1] {
        let symbol = model.table.find_symbol(code);
        assert!(model.table.sum_below(symbol) <= code && code < model.table.sum_below(symbol) + model.table.frequency(symbol));
    }
}

#[test]
fn models_adapt_to_frequent_symbols() {
    let mut model = DeferredAdaptiveModel::<OFFSET_LENGTH_SYMBOL_COUNT, 0>::new();
    let before = model.table.frequency(3);
    for _ in 0..ADAPTATION_INTERVAL {
        model.observe_symbol(3);
    }
    assert!(model.table.frequency(3) > before * 4);
    assert_eq!(u32::from(model.table.sums[OFFSET_LENGTH_SYMBOL_COUNT]), FREQUENCY_TOTAL);
    assert!(model.table.sums.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(model.table.find_symbol(model.table.sum_below(3)), 3);
}

#[test]
fn recent_offsets_move_to_front() {
    let mut cache = RecentOffsetCache::new();
    cache.insert(100);
    cache.insert(200);
    // A new offset takes recency position 6 and pushes the entry there to position 7 (the least recent); a hit
    // makes an entry the most recent one.
    assert_eq!(cache.hit(6), 200);
    assert_eq!(cache.order, 0x7543_2106);
    assert_eq!(cache.hit(0), 200);
    assert_eq!(cache.hit(7), 100);
    assert_eq!(cache.hit(1), 200);
    assert_eq!(cache.hit(2), 1);
    assert_eq!(cache.order, 0x5432_1760);
    let mut slots: Vec<u32> = (0..8).map(|index| (cache.order >> (index * 4)) & 15).collect();
    slots.sort_unstable();
    assert_eq!(slots, (0..8).collect::<Vec<_>>());
}
