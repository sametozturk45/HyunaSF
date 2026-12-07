//! BitKnit (version 2) decompression: the LZ77 + rANS scheme newer Granny exporters (2.11+) use for the sections of
//! `.gr2` files (section compression types 3 "BitKnit1" and 4 "BitKnit2"; the client leaves this to `granny2.dll`).
//! In the game's packs 193 models use it (for example `npc/blacksmith/blacksmith.gr2` and the `item/weapon/07*.gr2`
//! weapons); all of them are type 4.
//!
//! This is a Rust port of the decoder in pybg3 (`src/rans.h`, Copyright (C) 2024 Mackenzie Straight, MIT licence:
//! "Permission is hereby granted, free of charge, to any person obtaining a copy of this software ... The above
//! copyright notice and this permission notice shall be included in all copies or substantial portions of the
//! Software."). The structure, the constants and the order of operations follow that code so the two can be
//! compared. Background: Fabian Giesen's posts "rANS in practice" (2015), "Repeated match offsets in BitKnit" (2016)
//! and "A very brief BitKnit retrospective" (2023).
//!
//! Stream layout (little endian 16 bit words):
//! ```text
//! u16 magic 0x75B1
//! quantum*     one per 64 KiB of output:
//!              u16 0, raw bytes                       (stored quantum)
//!              u16 state word 0, u16 state word 1, …  (coded quantum: two interleaved rANS decoders)
//! ```
//! A coded quantum yields commands from adaptive models: a symbol below 256 is a literal stored as the difference to
//! the byte `delta_offset` back; 256..300 starts a copy (length code), followed by an offset that is either one of
//! the eight most recent offsets or a new one (bit length from a model, then raw bits). The models, the recent offset
//! cache and the delta offset carry over from one quantum to the next; the rANS states do not.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitKnitError {
    /// The data does not start with the BitKnit 2 magic word.
    MissingMagic,
    /// The stream ends before the output is complete.
    UnexpectedEnd,
    /// The stream decodes a copy outside the output or ends with inconsistent decoder states.
    CorruptStream,
}

impl fmt::Display for BitKnitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingMagic => write!(formatter, "BitKnit verisi imza ile başlamıyor"),
            Self::UnexpectedEnd => write!(formatter, "BitKnit verisi beklenenden önce bitiyor"),
            Self::CorruptStream => write!(formatter, "BitKnit verisi bozuk"),
        }
    }
}

impl std::error::Error for BitKnitError {}

/// First word of every BitKnit 2 stream.
pub const BITKNIT2_MAGIC: u16 = 0x75B1;
/// Output is coded in independent quanta of this size (the models carry over, the coder states restart).
const QUANTUM_SIZE: usize = 0x10000;
/// Probabilities are slices of 2^15.
const FREQUENCY_BITS: u32 = 15;
const FREQUENCY_TOTAL: u32 = 1 << FREQUENCY_BITS;
/// The symbol lookup table is indexed by the top 10 bits of a code.
const LOOKUP_BITS: u32 = 10;
const LOOKUP_SHIFT: u32 = FREQUENCY_BITS - LOOKUP_BITS;
/// A model rebuilds its distribution after every 1024 symbols.
const ADAPTATION_INTERVAL: u32 = 1024;
/// A rANS state is refilled by 16 bits when it drops below 2^16.
const REFILL_SHIFT: u32 = 16;
const REFILL_THRESHOLD: u32 = 1 << REFILL_SHIFT;

/// Symbols of the command model: 256 literals, 32 short copy lengths (2..=33), 12 long copy length bit counts.
const COMMAND_SYMBOL_COUNT: usize = 300;
/// The last 36 command symbols start with the minimum probability.
const COMMAND_RARE_SYMBOL_COUNT: usize = 36;
/// Symbols of the offset reference model: 8 cache slots, then 32 low parts of a new offset.
const CACHE_REFERENCE_SYMBOL_COUNT: usize = 40;
/// Symbols of the offset bit length model.
const OFFSET_LENGTH_SYMBOL_COUNT: usize = 21;
const FIRST_COPY_COMMAND: u32 = 256;
const FIRST_LONG_COPY_COMMAND: u32 = 288;
const RECENT_OFFSET_COUNT: u32 = 8;

/// The input as a sequence of 16 bit words read front to back.
struct WordStream<'data> {
    data: &'data [u8],
    position: usize,
}

impl<'data> WordStream<'data> {
    fn new(data: &'data [u8]) -> Self {
        // A trailing odd byte is not part of any word.
        Self { data: &data[..data.len() / 2 * 2], position: 0 }
    }

    fn is_at_end(&self) -> bool {
        self.position >= self.data.len()
    }

    fn peek(&self) -> Option<u16> {
        self.data.get(self.position..self.position + 2).map(|word| u16::from_le_bytes([word[0], word[1]]))
    }

    fn pop(&mut self) -> Result<u16, BitKnitError> {
        let word = self.peek().ok_or(BitKnitError::UnexpectedEnd)?;
        self.position += 2;
        Ok(word)
    }

    fn remaining_bytes(&self) -> &'data [u8] {
        &self.data[self.position..]
    }

    fn skip_bytes(&mut self, count: usize) {
        self.position += count;
    }
}

/// A quantized distribution: `sums[symbol]` is the total frequency of the symbols before `symbol`,
/// `sums[symbol_count]` is 2^15, every symbol has a non zero frequency.
#[derive(Clone)]
struct FrequencyTable<const SYMBOL_COUNT: usize> {
    /// `SYMBOL_COUNT + 1` prefix sums.
    sums: Vec<u16>,
    /// For the top bits of a code, the first symbol whose range may contain it.
    lookup: [u16; 1 << LOOKUP_BITS],
}

impl<const SYMBOL_COUNT: usize> FrequencyTable<SYMBOL_COUNT> {
    fn find_symbol(&self, code: u32) -> usize {
        let mut symbol = usize::from(self.lookup[(code >> LOOKUP_SHIFT) as usize]);
        while code >= u32::from(self.sums[symbol + 1]) {
            symbol += 1;
        }
        symbol
    }

    fn frequency(&self, symbol: usize) -> u32 {
        u32::from(self.sums[symbol + 1]) - u32::from(self.sums[symbol])
    }

    fn sum_below(&self, symbol: usize) -> u32 {
        u32::from(self.sums[symbol])
    }

    /// Rebuilds the lookup table after the sums changed.
    fn rebuild_lookup(&mut self) {
        let (mut code, mut symbol) = (0u32, 0usize);
        let mut next = u32::from(self.sums[1]);
        while code < FREQUENCY_TOTAL {
            if code < next {
                self.lookup[(code >> LOOKUP_SHIFT) as usize] = symbol as u16;
                code += 1 << LOOKUP_SHIFT;
            } else {
                symbol += 1;
                next = u32::from(self.sums[symbol + 1]);
            }
        }
    }
}

/// A distribution that is rebuilt from the symbols seen since the last rebuild every [`ADAPTATION_INTERVAL`]
/// symbols. It starts with `SYMBOL_COUNT - RARE_SYMBOL_COUNT` (about) equally likely symbols followed by
/// `RARE_SYMBOL_COUNT` symbols of the minimum frequency.
#[derive(Clone)]
struct DeferredAdaptiveModel<const SYMBOL_COUNT: usize, const RARE_SYMBOL_COUNT: usize> {
    table: FrequencyTable<SYMBOL_COUNT>,
    frequency_accumulator: Vec<u16>,
    adaptation_counter: u32,
}

impl<const SYMBOL_COUNT: usize, const RARE_SYMBOL_COUNT: usize> DeferredAdaptiveModel<SYMBOL_COUNT, RARE_SYMBOL_COUNT> {
    const EQUALLY_LIKELY_SYMBOL_COUNT: usize = SYMBOL_COUNT - RARE_SYMBOL_COUNT;
    const FREQUENCY_INCREMENT: u32 = (FREQUENCY_TOTAL - SYMBOL_COUNT as u32) / ADAPTATION_INTERVAL;
    const LAST_FREQUENCY_INCREMENT: u32 = 1 + FREQUENCY_TOTAL - SYMBOL_COUNT as u32 - Self::FREQUENCY_INCREMENT * ADAPTATION_INTERVAL;

    fn new() -> Self {
        let mut sums = vec![0u16; SYMBOL_COUNT + 1];
        let total = FREQUENCY_TOTAL as usize;
        for (index, sum) in sums.iter_mut().enumerate() {
            *sum = if index < Self::EQUALLY_LIKELY_SYMBOL_COUNT { ((total - RARE_SYMBOL_COUNT) * index / Self::EQUALLY_LIKELY_SYMBOL_COUNT) as u16 } else { (total - SYMBOL_COUNT + index) as u16 };
        }
        let mut table = FrequencyTable { sums, lookup: [0; 1 << LOOKUP_BITS] };
        table.rebuild_lookup();
        Self { table, frequency_accumulator: vec![1; SYMBOL_COUNT], adaptation_counter: 0 }
    }

    fn observe_symbol(&mut self, symbol: usize) {
        self.frequency_accumulator[symbol] = self.frequency_accumulator[symbol].wrapping_add(Self::FREQUENCY_INCREMENT as u16);
        self.adaptation_counter = (self.adaptation_counter + 1) % ADAPTATION_INTERVAL;
        if self.adaptation_counter != 0 {
            return;
        }
        self.frequency_accumulator[symbol] = self.frequency_accumulator[symbol].wrapping_add(Self::LAST_FREQUENCY_INCREMENT as u16);
        // Every prefix sum moves half way to the new prefix sum. The difference is taken in wrapping 32 bit
        // arithmetic like the reference (C++ promotes the 16 bit sum to the 32 bit type), so a negative half
        // rounds towards minus infinity.
        let mut sum = 0u32;
        for index in 1..=SYMBOL_COUNT {
            sum += u32::from(self.frequency_accumulator[index - 1]);
            let old = self.table.sums[index];
            self.table.sums[index] = old.wrapping_add((sum.wrapping_sub(u32::from(old)) / 2) as u16);
            self.frequency_accumulator[index - 1] = 1;
        }
        self.table.rebuild_lookup();
    }
}

/// One rANS decoder state; always at least 2^16 between operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RansState {
    bits: u32,
}

impl RansState {
    fn refill_if_needed(&mut self, stream: &mut WordStream<'_>) -> Result<(), BitKnitError> {
        if self.bits < REFILL_THRESHOLD {
            self.bits = (self.bits << REFILL_SHIFT) | u32::from(stream.pop()?);
        }
        Ok(())
    }

    /// Takes `bit_count` (< 16) raw bits.
    fn pop_bits(&mut self, stream: &mut WordStream<'_>, bit_count: u32) -> Result<u32, BitKnitError> {
        let value = self.bits & ((1 << bit_count) - 1);
        self.bits >>= bit_count;
        self.refill_if_needed(stream)?;
        Ok(value)
    }

    /// Takes one symbol coded with `table`.
    fn pop_symbol<const SYMBOL_COUNT: usize>(&mut self, stream: &mut WordStream<'_>, table: &FrequencyTable<SYMBOL_COUNT>) -> Result<usize, BitKnitError> {
        let code = self.bits & (FREQUENCY_TOTAL - 1);
        let symbol = table.find_symbol(code);
        self.bits = (self.bits >> FREQUENCY_BITS) * table.frequency(symbol) + code - table.sum_below(symbol);
        self.refill_if_needed(stream)?;
        Ok(symbol)
    }
}

/// The two interleaved decoders of a quantum; every operation uses the current one, then switches.
struct InterleavedStates {
    states: [RansState; 2],
    current: usize,
}

impl InterleavedStates {
    /// Reads the merged initial states at the start of a coded quantum ("tying the knot": the two states share
    /// their top bits, a 4 bit field tells where the second one's highest set bit is).
    fn read(stream: &mut WordStream<'_>) -> Result<Self, BitKnitError> {
        let (first_word, second_word) = (stream.pop()?, stream.pop()?);
        let mut merged = RansState { bits: (u32::from(first_word) << 16) | u32::from(second_word) };
        let split_point = merged.pop_bits(stream, 4)?;
        let mut first = RansState { bits: merged.bits >> split_point };
        first.refill_if_needed(stream)?;
        let mut second_bits = (merged.bits << 16) | u32::from(stream.pop()?);
        second_bits &= (1u32 << (16 + split_point)) - 1;
        second_bits |= 1u32 << (16 + split_point);
        Ok(Self { states: [first, RansState { bits: second_bits }], current: 0 })
    }

    fn pop_bits(&mut self, stream: &mut WordStream<'_>, bit_count: u32) -> Result<u32, BitKnitError> {
        let value = self.states[self.current].pop_bits(stream, bit_count)?;
        self.current ^= 1;
        Ok(value)
    }

    fn pop_symbol<const SYMBOL_COUNT: usize, const RARE_SYMBOL_COUNT: usize>(&mut self, stream: &mut WordStream<'_>, model: &mut DeferredAdaptiveModel<SYMBOL_COUNT, RARE_SYMBOL_COUNT>) -> Result<u32, BitKnitError> {
        let symbol = self.states[self.current].pop_symbol(stream, &model.table)?;
        model.observe_symbol(symbol);
        self.current ^= 1;
        Ok(symbol as u32)
    }

    /// A quantum is consistent when both states are back at their initial value.
    fn are_final(&self) -> bool {
        self.states.iter().all(|state| state.bits == REFILL_THRESHOLD)
    }
}

/// The eight most recent copy offsets. Entries stay in place; their order is a permutation of slot numbers kept
/// in 4 bit fields of one word (most recent first), and a hit rotates the fields up to the used one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RecentOffsetCache {
    entries: [u32; 8],
    order: u32,
}

impl RecentOffsetCache {
    fn new() -> Self {
        Self { entries: [1; 8], order: 0x7654_3210 }
    }

    /// Stores a new offset at recency position 6; the entry there moves to position 7, the least recent entry is
    /// dropped.
    fn insert(&mut self, offset: u32) {
        let insertion_slot = ((self.order >> 24) & 15) as usize;
        self.entries[(self.order >> 28) as usize] = self.entries[insertion_slot];
        self.entries[insertion_slot] = offset;
    }

    /// The offset at `index` in recency order; it becomes the most recent one.
    fn hit(&mut self, index: u32) -> u32 {
        let shift = index * 4;
        let slot = (self.order >> shift) & 15;
        let rotate_mask = (16u32 << shift).wrapping_sub(1);
        let rotated = ((self.order << 4) | slot) & rotate_mask;
        self.order = (self.order & !rotate_mask) | rotated;
        self.entries[slot as usize]
    }
}

/// Decoder state that lives for the whole stream.
struct Decoder<'data> {
    stream: WordStream<'data>,
    output: Vec<u8>,
    expanded_size: usize,
    command_models: [DeferredAdaptiveModel<COMMAND_SYMBOL_COUNT, COMMAND_RARE_SYMBOL_COUNT>; 4],
    cache_reference_models: [DeferredAdaptiveModel<CACHE_REFERENCE_SYMBOL_COUNT, 0>; 4],
    offset_length_model: DeferredAdaptiveModel<OFFSET_LENGTH_SYMBOL_COUNT, 0>,
    recent_offsets: RecentOffsetCache,
    /// Literals are stored as the difference to the byte this far back (the last copy offset).
    delta_offset: usize,
}

impl<'data> Decoder<'data> {
    fn decode_quantum(&mut self) -> Result<(), BitKnitError> {
        let offset = self.output.len();
        let quantum_end = self.expanded_size.min((offset & !(QUANTUM_SIZE - 1)) + QUANTUM_SIZE);
        if self.stream.peek() == Some(0) {
            // Stored quantum.
            self.stream.skip_bytes(2);
            let raw = self.stream.remaining_bytes();
            let length = raw.len().min(quantum_end - offset);
            self.output.extend_from_slice(&raw[..length]);
            self.stream.skip_bytes(length / 2 * 2);
            return Ok(());
        }
        let mut states = InterleavedStates::read(&mut self.stream)?;
        if self.output.is_empty() {
            let first_byte = states.pop_bits(&mut self.stream, 8)?;
            self.output.push(first_byte as u8);
        }
        while self.output.len() < quantum_end {
            let model_index = self.output.len() % 4;
            let command = states.pop_symbol(&mut self.stream, &mut self.command_models[model_index])?;
            if command >= FIRST_COPY_COMMAND {
                self.decode_copy(command, &mut states)?;
            } else {
                let position = self.output.len();
                let reference = *position.checked_sub(self.delta_offset).and_then(|index| self.output.get(index)).ok_or(BitKnitError::CorruptStream)?;
                self.output.push((command as u8).wrapping_add(reference));
            }
        }
        if !states.are_final() {
            return Err(BitKnitError::CorruptStream);
        }
        Ok(())
    }

    fn decode_copy(&mut self, command: u32, states: &mut InterleavedStates) -> Result<(), BitKnitError> {
        let model_index = self.output.len() % 4;
        let copy_length = if command < FIRST_LONG_COPY_COMMAND {
            // Short copies: 2..=33 bytes.
            command - 254
        } else {
            let length_bit_count = command - 287;
            let length_bits = states.pop_bits(&mut self.stream, length_bit_count)?;
            (1 << length_bit_count) + length_bits + 32
        } as usize;
        let cache_reference = states.pop_symbol(&mut self.stream, &mut self.cache_reference_models[model_index])?;
        let copy_offset = if cache_reference < RECENT_OFFSET_COUNT {
            self.recent_offsets.hit(cache_reference)
        } else {
            let offset_length = states.pop_symbol(&mut self.stream, &mut self.offset_length_model)?;
            let mut offset_bits = states.pop_bits(&mut self.stream, offset_length % 16)?;
            if offset_length >= 16 {
                offset_bits = (offset_bits << 16) | u32::from(self.stream.pop()?);
            }
            // The cache reference symbols 8..40 carry the low five bits; `- 32` lets a zero bit length code the
            // offsets 1..=32.
            let offset = (32u32 << offset_length).wrapping_add(offset_bits << 5).wrapping_sub(32).wrapping_add(cache_reference - 7);
            self.recent_offsets.insert(offset);
            offset
        } as usize;
        let position = self.output.len();
        if copy_offset == 0 || copy_offset > position || copy_length > self.expanded_size - position {
            return Err(BitKnitError::CorruptStream);
        }
        self.delta_offset = copy_offset;
        // Byte by byte: the source may overlap the bytes being written.
        for index in position..position + copy_length {
            let byte = self.output[index - copy_offset];
            self.output.push(byte);
        }
        Ok(())
    }
}

/// Expands a BitKnit 2 stream into exactly `expanded_size` bytes.
pub fn decompress(compressed: &[u8], expanded_size: usize) -> Result<Vec<u8>, BitKnitError> {
    let mut stream = WordStream::new(compressed);
    if stream.pop().map_err(|_| BitKnitError::MissingMagic)? != BITKNIT2_MAGIC {
        return Err(BitKnitError::MissingMagic);
    }
    let mut decoder = Decoder {
        stream,
        output: Vec::with_capacity(expanded_size),
        expanded_size,
        command_models: std::array::from_fn(|_| DeferredAdaptiveModel::new()),
        cache_reference_models: std::array::from_fn(|_| DeferredAdaptiveModel::new()),
        offset_length_model: DeferredAdaptiveModel::new(),
        recent_offsets: RecentOffsetCache::new(),
        delta_offset: 1,
    };
    while decoder.output.len() < expanded_size {
        if decoder.stream.is_at_end() {
            return Err(BitKnitError::UnexpectedEnd);
        }
        decoder.decode_quantum()?;
    }
    decoder.output.truncate(expanded_size);
    Ok(decoder.output)
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/bitknit.rs"]
mod tests;
