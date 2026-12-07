//! Oodle1 decompression, the adaptive arithmetic coder + LZ scheme Granny uses for the sections of `.gr2` files
//! (section compression type 2; the client leaves this to `granny2.dll`, `GrannyReadEntireFile`).
//!
//! This is a Rust port of the publicly documented reimplementation in libopengrn (`oodle1.c`, MPL-2.0, itself derived
//! from nwn2mdk's `gr2_decompress.cpp`); the structure and the constants follow that code so the two can be compared.
//!
//! A compressed section starts with three 12 byte parameter blocks, one per part of the section (the 32 bit, 16 bit
//! and 8 bit regions that end at `first_16bit`, `first_8bit` and the section size), followed by one arithmetic coded
//! stream shared by the three parts. Each part is decoded with a fresh dictionary: a set of adaptive frequency tables
//! ("weigh windows") that code either a literal byte or a back reference (length, then offset in three pieces).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oodle1Error {
    /// The data is shorter than the three parameter blocks.
    MissingParameters,
    /// The stream refers to data before the start of the output or decodes an impossible symbol.
    CorruptStream,
}

impl fmt::Display for Oodle1Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingParameters => {
                write!(formatter, "Oodle1 verisi parametre bloklarını içermiyor")
            }
            Self::CorruptStream => write!(formatter, "Oodle1 verisi bozuk"),
        }
    }
}

impl std::error::Error for Oodle1Error {}

const PARAMETER_BLOCK_SIZE: usize = 12;
const PARAMETER_BLOCK_COUNT: usize = 3;
/// Every probability range is a slice of this total.
const RANGE_TOTAL: u32 = 0x4000;
/// Back reference lengths for the length codes 61..=64.
const LONG_MATCH_LENGTHS: [usize; 4] = [128, 192, 256, 512];

/// The per part parameters stored in front of the stream.
#[derive(Debug, Clone, Copy)]
struct Parameters {
    decoded_value_max: u32,
    backref_value_max: u32,
    decoded_count: u32,
    highbit_count: u32,
    sizes_count: [u8; 4],
}

impl Parameters {
    /// Bit layout (little endian words): word 0 = `decoded_value_max:9, backref_value_max:23`,
    /// word 1 = `decoded_count:9, padding:10, highbit_count:13`, then four size counts.
    fn parse(block: &[u8]) -> Self {
        let first = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
        let second = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        Self { decoded_value_max: first & 0x1FF, backref_value_max: first >> 9, decoded_count: second & 0x1FF, highbit_count: second >> 19, sizes_count: [block[8], block[9], block[10], block[11]] }
    }
}

/// The arithmetic decoder over the compressed stream. Reads past the end yield zero bytes (the original pads the
/// buffer with four zero bytes for the same reason).
struct Decoder<'stream> {
    numerator: u32,
    denominator: u32,
    next_denominator: u32,
    stream: &'stream [u8],
    position: usize,
}

impl<'stream> Decoder<'stream> {
    fn new(stream: &'stream [u8]) -> Self {
        let first = stream.first().copied().unwrap_or(0);
        Self { numerator: u32::from(first >> 1), denominator: 0x80, next_denominator: 0, stream, position: 0 }
    }

    fn byte(&self, offset: usize) -> u32 {
        u32::from(self.stream.get(self.position + offset).copied().unwrap_or(0))
    }

    /// The next symbol in `0..max`, without consuming it.
    fn decode(&mut self, max: u32) -> u32 {
        while self.denominator <= 0x0080_0000 {
            self.numerator <<= 8;
            self.numerator |= (self.byte(0) << 7) & 0x80;
            self.numerator |= (self.byte(1) >> 1) & 0x7F;
            self.position += 1;
            self.denominator <<= 8;
        }
        self.next_denominator = self.denominator / max.max(1);
        (self.numerator / self.next_denominator.max(1)).min(max.saturating_sub(1))
    }

    /// Consumes the range `[value, value + width)` of `max`.
    fn commit(&mut self, max: u32, value: u32, width: u32) {
        self.numerator = self.numerator.wrapping_sub(self.next_denominator.wrapping_mul(value));
        if value + width < max {
            self.denominator = self.next_denominator.wrapping_mul(width);
        } else {
            self.denominator = self.denominator.wrapping_sub(self.next_denominator.wrapping_mul(value));
        }
    }

    fn decode_and_commit(&mut self, max: u32) -> u32 {
        let value = self.decode(max);
        self.commit(max, value, 1);
        value
    }
}

/// What a weigh window decoded.
enum Decoded {
    /// A value the window already knows.
    Known(u32),
    /// A new slot: the caller decodes the raw value and stores it with [`WeighWindow::set_value`].
    NewSlot(usize),
}

/// An adaptive frequency table: slot 0 is the escape ("a value not seen yet"), the others are values seen so far.
struct WeighWindow {
    count_cap: usize,
    ranges: Vec<u16>,
    values: Vec<u16>,
    weights: Vec<u16>,
    weight_total: u32,
    threshold_increase: u32,
    threshold_increase_cap: u32,
    threshold_range_rebuild: u32,
    threshold_weight_rebuild: u32,
}

impl WeighWindow {
    fn new(max_value: u32, count_cap: u32) -> Self {
        let threshold_weight_rebuild = max_value.saturating_mul(32).clamp(256, 15160);
        let threshold_increase_cap = if max_value > 64 { max_value.saturating_mul(2).min(threshold_weight_rebuild / 2 - 32) } else { 128 };
        Self {
            count_cap: count_cap as usize + 1,
            ranges: vec![0, RANGE_TOTAL as u16],
            values: vec![0],
            weights: vec![4],
            weight_total: 4,
            threshold_increase: 4,
            threshold_increase_cap,
            threshold_range_rebuild: 8,
            threshold_weight_rebuild,
        }
    }

    fn rebuild_ranges(&mut self) {
        self.ranges.clear();
        let range_weight = 8 * RANGE_TOTAL / self.weight_total.max(1);
        let mut range_start = 0u32;
        for weight in &self.weights {
            self.ranges.push(range_start as u16);
            range_start = range_start.wrapping_add(u32::from(*weight) * range_weight / 8);
        }
        self.ranges.push(RANGE_TOTAL as u16);
        if self.threshold_increase > self.threshold_increase_cap / 2 {
            self.threshold_range_rebuild = self.weight_total + self.threshold_increase_cap;
        } else {
            self.threshold_increase *= 2;
            self.threshold_range_rebuild = self.weight_total + self.threshold_increase;
        }
    }

    fn rebuild_weights(&mut self) {
        for weight in &mut self.weights {
            *weight /= 2;
        }
        self.weight_total = self.weights.iter().map(|weight| u32::from(*weight)).sum();
        // Drop values whose weight fell to zero (the escape slot stays).
        let mut slot = 1;
        while slot < self.weights.len() {
            while slot < self.weights.len() && self.weights[slot] == 0 {
                self.weights.swap_remove(slot);
                self.values.swap_remove(slot);
            }
            slot += 1;
        }
        // The heaviest value moves to the end.
        let mut heaviest = 1;
        let mut heaviest_weight = 0;
        for slot in 1..self.weights.len() {
            if self.weights[slot] > heaviest_weight {
                heaviest_weight = self.weights[slot];
                heaviest = slot;
            }
        }
        if heaviest < self.weights.len() {
            let last = self.weights.len() - 1;
            self.weights.swap(heaviest, last);
            self.values.swap(heaviest, last);
        }
        if self.weights.len() < self.count_cap && self.weights[0] == 0 {
            self.weights[0] = 1;
            self.weight_total += 1;
        }
    }

    fn try_decode(&mut self, decoder: &mut Decoder<'_>) -> Result<Decoded, Oodle1Error> {
        if self.weight_total >= self.threshold_range_rebuild {
            if self.threshold_range_rebuild >= self.threshold_weight_rebuild {
                self.rebuild_weights();
            }
            self.rebuild_ranges();
        }
        let value = decoder.decode(RANGE_TOTAL);
        // The last range whose start is not above the value.
        let above = self.ranges.iter().position(|start| u32::from(*start) > value).unwrap_or(self.ranges.len() - 1);
        let slot = above.checked_sub(1).ok_or(Oodle1Error::CorruptStream)?;
        let (start, end) = (u32::from(self.ranges[slot]), u32::from(self.ranges[slot + 1]));
        decoder.commit(RANGE_TOTAL, start, end.wrapping_sub(start));
        let weight = self.weights.get_mut(slot).ok_or(Oodle1Error::CorruptStream)?;
        *weight = weight.wrapping_add(1);
        self.weight_total += 1;
        if slot > 0 {
            return Ok(Decoded::Known(u32::from(self.values[slot])));
        }
        // Escape: either one of the values added since the ranges were last rebuilt, or a brand new one.
        if self.weights.len() >= self.ranges.len() && decoder.decode_and_commit(2) == 1 {
            let recent = decoder.decode_and_commit((self.weights.len() - self.ranges.len() + 1) as u32) as usize;
            let slot = (self.ranges.len() + recent).checked_sub(1).ok_or(Oodle1Error::CorruptStream)?;
            let weight = self.weights.get_mut(slot).ok_or(Oodle1Error::CorruptStream)?;
            *weight = weight.wrapping_add(2);
            self.weight_total += 2;
            return Ok(Decoded::Known(u32::from(self.values[slot])));
        }
        self.values.push(0);
        self.weights.push(2);
        self.weight_total += 2;
        if self.weights.len() == self.count_cap {
            self.weight_total = self.weight_total.saturating_sub(u32::from(self.weights[0]));
            self.weights[0] = 0;
        }
        Ok(Decoded::NewSlot(self.values.len() - 1))
    }

    fn set_value(&mut self, slot: usize, value: u32) {
        self.values[slot] = value as u16;
    }

    /// Decodes a value; a new slot's raw value is read with `raw_max` as its range.
    fn decode_value(&mut self, decoder: &mut Decoder<'_>, raw_max: u32) -> Result<u32, Oodle1Error> {
        match self.try_decode(decoder)? {
            Decoded::Known(value) => Ok(value),
            Decoded::NewSlot(slot) => {
                let value = decoder.decode_and_commit(raw_max);
                self.set_value(slot, value);
                Ok(value)
            }
        }
    }
}

/// The frequency tables of one part of a section.
struct Dictionary {
    decoded_size: u32,
    backref_size: u32,
    decoded_value_max: u32,
    backref_value_max: u32,
    lowbit_value_max: u32,
    lowbit_window: WeighWindow,
    highbit_window: WeighWindow,
    midbit_windows: Vec<WeighWindow>,
    /// One literal table per output position modulo 4.
    decoded_windows: Vec<WeighWindow>,
    /// One length table per previous length code (0..=64).
    size_windows: Vec<WeighWindow>,
}

impl Dictionary {
    fn new(parameters: &Parameters) -> Self {
        let backref_value_max = parameters.backref_value_max;
        let lowbit_value_max = (backref_value_max + 1).min(4);
        let midbit_value_max = (backref_value_max / 4 + 1).min(256);
        let highbit_value_max = backref_value_max / 1024 + 1;
        let mut size_windows = Vec::with_capacity(65);
        for group in 0..4 {
            for _ in 0..16 {
                size_windows.push(WeighWindow::new(64, u32::from(parameters.sizes_count[3 - group])));
            }
        }
        size_windows.push(WeighWindow::new(64, u32::from(parameters.sizes_count[0])));
        Self {
            decoded_size: 0,
            backref_size: 0,
            decoded_value_max: parameters.decoded_value_max,
            backref_value_max,
            lowbit_value_max,
            lowbit_window: WeighWindow::new(lowbit_value_max - 1, lowbit_value_max),
            highbit_window: WeighWindow::new(highbit_value_max - 1, parameters.highbit_count + 1),
            midbit_windows: (0..highbit_value_max).map(|_| WeighWindow::new(midbit_value_max - 1, midbit_value_max)).collect(),
            decoded_windows: (0..4).map(|_| WeighWindow::new(parameters.decoded_value_max.wrapping_sub(1), parameters.decoded_count)).collect(),
            size_windows,
        }
    }

    /// Decodes one literal or one back reference onto the end of `output`.
    fn decompress_block(&mut self, decoder: &mut Decoder<'_>, output: &mut Vec<u8>) -> Result<(), Oodle1Error> {
        let size_window = self.size_windows.get_mut(self.backref_size as usize).ok_or(Oodle1Error::CorruptStream)?;
        self.backref_size = size_window.decode_value(decoder, 65)?;
        if self.backref_size == 0 {
            let window = &mut self.decoded_windows[output.len() % 4];
            let value = window.decode_value(decoder, self.decoded_value_max)?;
            output.push(value as u8);
            self.decoded_size += 1;
            return Ok(());
        }
        let length = if self.backref_size < 61 { self.backref_size as usize + 1 } else { *LONG_MATCH_LENGTHS.get(self.backref_size as usize - 61).ok_or(Oodle1Error::CorruptStream)? };
        let backref_range = self.backref_value_max.min(self.decoded_size);
        let low = self.lowbit_window.decode_value(decoder, self.lowbit_value_max)?;
        let high = self.highbit_window.decode_value(decoder, backref_range / 1024 + 1)?;
        let middle_window = self.midbit_windows.get_mut(high as usize).ok_or(Oodle1Error::CorruptStream)?;
        let middle = middle_window.decode_value(decoder, (backref_range / 4 + 1).min(256))?;
        let offset = ((high << 10) + (middle << 2) + low + 1) as usize;
        self.decoded_size += length as u32;
        let start = output.len().checked_sub(offset).ok_or(Oodle1Error::CorruptStream)?;
        // The copy may overlap itself: the source repeats with period `offset`.
        for index in 0..length {
            let byte = output[start + index];
            output.push(byte);
        }
        Ok(())
    }
}

/// Decompresses one section into `expanded_size` bytes. `first_16bit` and `first_8bit` are the section's part
/// boundaries from the file's section table.
pub fn decompress(compressed: &[u8], expanded_size: usize, first_16bit: usize, first_8bit: usize) -> Result<Vec<u8>, Oodle1Error> {
    if compressed.is_empty() {
        return Ok(vec![0; expanded_size]);
    }
    let parameters_size = PARAMETER_BLOCK_SIZE * PARAMETER_BLOCK_COUNT;
    if compressed.len() < parameters_size {
        return Err(Oodle1Error::MissingParameters);
    }
    let mut decoder = Decoder::new(&compressed[parameters_size..]);
    let mut output = Vec::with_capacity(expanded_size + LONG_MATCH_LENGTHS[3]);
    let stops = [first_16bit.min(expanded_size), first_8bit.min(expanded_size), expanded_size];
    for (part, stop) in stops.into_iter().enumerate() {
        let parameters = Parameters::parse(&compressed[part * PARAMETER_BLOCK_SIZE..(part + 1) * PARAMETER_BLOCK_SIZE]);
        let mut dictionary = Dictionary::new(&parameters);
        while output.len() < stop {
            dictionary.decompress_block(&mut decoder, &mut output)?;
        }
    }
    output.truncate(expanded_size);
    Ok(output)
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/granny/oodle1.rs"]
mod tests;
