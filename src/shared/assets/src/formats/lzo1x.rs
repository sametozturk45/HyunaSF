//! LZO1X decompression (the stream produced by `lzo1x_1_compress` / `lzo1x_999_compress`), bounds checked.
//! Port of `lzo1x_decompress_safe` from the LZO library the client links (`Extern/include/lzo/lzo1x.h`); the client
//! calls it from `EterBase/lzo.cpp` (`CLZObject::Decompress`).
//!
//! Stream layout: a sequence of instructions, each a literal run and / or a match (copy of `length` bytes that start
//! `distance` bytes back in the output). The two low bits of the previous instruction say how many literals (0-3)
//! follow a match directly. The stream ends with a match instruction of distance `0x4000` and length code 1.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lzo1xError {
    /// The compressed stream ended in the middle of an instruction.
    InputOverrun,
    /// The stream produces more than the declared size.
    OutputOverrun,
    /// A match points before the start of the output.
    LookBehindOverrun,
    /// The end marker came before / after the declared size was produced.
    SizeMismatch { produced: usize, expected: usize },
}

impl fmt::Display for Lzo1xError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputOverrun => write!(formatter, "LZO verisi beklenmedik yerde bitti"),
            Self::OutputOverrun => write!(formatter, "LZO verisi bildirilen boyuttan fazla çıktı üretiyor"),
            Self::LookBehindOverrun => write!(formatter, "LZO verisi çıktının öncesine başvuruyor"),
            Self::SizeMismatch { produced, expected } => write!(formatter, "LZO çıktısı {produced} bayt, beklenen {expected} bayt"),
        }
    }
}

impl std::error::Error for Lzo1xError {}

/// Reads the compressed stream byte by byte.
struct InputCursor<'input> {
    input: &'input [u8],
    position: usize,
}

impl InputCursor<'_> {
    fn next_byte(&mut self) -> Result<usize, Lzo1xError> {
        let byte = *self.input.get(self.position).ok_or(Lzo1xError::InputOverrun)?;
        self.position += 1;
        Ok(usize::from(byte))
    }

    fn next_little_endian_u16(&mut self) -> Result<usize, Lzo1xError> {
        let low = self.next_byte()?;
        let high = self.next_byte()?;
        Ok(low | (high << 8))
    }

    /// A length that did not fit its instruction: every zero byte adds 255, the first non zero byte ends it.
    fn extended_length(&mut self, base: usize) -> Result<usize, Lzo1xError> {
        let mut length = base;
        loop {
            let byte = self.next_byte()?;
            if byte != 0 {
                return Ok(length + byte);
            }
            length += 255;
        }
    }

    /// The two "trailing literal count" bits of the instruction that was just read.
    fn trailing_literal_count(&self) -> usize {
        usize::from(self.input[self.position - 2] & 3)
    }
}

/// Collects the output and performs literal / match copies with bounds checks.
struct OutputWindow {
    output: Vec<u8>,
    expected_size: usize,
}

impl OutputWindow {
    fn copy_literals(&mut self, cursor: &mut InputCursor<'_>, count: usize) -> Result<(), Lzo1xError> {
        let end = cursor.position.checked_add(count).ok_or(Lzo1xError::InputOverrun)?;
        let literals = cursor.input.get(cursor.position..end).ok_or(Lzo1xError::InputOverrun)?;
        if self.output.len() + count > self.expected_size {
            return Err(Lzo1xError::OutputOverrun);
        }
        self.output.extend_from_slice(literals);
        cursor.position = end;
        Ok(())
    }

    fn copy_match(&mut self, distance: usize, length: usize) -> Result<(), Lzo1xError> {
        if distance == 0 || distance > self.output.len() {
            return Err(Lzo1xError::LookBehindOverrun);
        }
        if self.output.len() + length > self.expected_size {
            return Err(Lzo1xError::OutputOverrun);
        }
        let start = self.output.len() - distance;
        if distance >= length {
            self.output.extend_from_within(start..start + length);
        } else {
            // Overlapping copy: the match repeats the bytes it is producing.
            for offset in 0..length {
                let byte = self.output[start + offset];
                self.output.push(byte);
            }
        }
        Ok(())
    }
}

/// Where the decoder continues after an instruction.
enum Step {
    /// Read a new instruction byte that may start a literal run.
    Instruction,
    /// A literal run was just copied: the next byte is a match (with the special short form for codes below 16).
    AfterLiteralRun,
    /// Decode the match encoded by this instruction byte.
    Match(usize),
    /// Copy this many (1-3) literals, then a match follows.
    TrailingLiterals(usize),
}

/// Decompresses `input` into exactly `expected_size` bytes.
pub fn decompress(input: &[u8], expected_size: usize) -> Result<Vec<u8>, Lzo1xError> {
    const SHORT_MATCH_MAX_DISTANCE: usize = 0x0800;
    let mut cursor = InputCursor { input, position: 0 };
    let mut window = OutputWindow { output: Vec::with_capacity(expected_size), expected_size };

    let mut step = Step::Instruction;
    // A first byte above 17 is a literal run of `byte - 17` bytes.
    if let Some(&first) = input.first()
        && first > 17
    {
        cursor.position = 1;
        let count = usize::from(first) - 17;
        if count < 4 {
            step = Step::TrailingLiterals(count);
        } else {
            window.copy_literals(&mut cursor, count)?;
            step = Step::AfterLiteralRun;
        }
    }

    loop {
        step = match step {
            Step::Instruction => {
                let instruction = cursor.next_byte()?;
                if instruction >= 16 {
                    Step::Match(instruction)
                } else {
                    let count = if instruction == 0 { cursor.extended_length(15)? } else { instruction };
                    window.copy_literals(&mut cursor, count + 3)?;
                    Step::AfterLiteralRun
                }
            }
            Step::AfterLiteralRun => {
                let instruction = cursor.next_byte()?;
                if instruction >= 16 {
                    Step::Match(instruction)
                } else {
                    // Three byte match just beyond the short match range.
                    let distance = 1 + SHORT_MATCH_MAX_DISTANCE + (instruction >> 2) + (cursor.next_byte()? << 2);
                    window.copy_match(distance, 3)?;
                    after_match(&cursor)
                }
            }
            Step::Match(instruction) => {
                if instruction >= 64 {
                    let distance = 1 + ((instruction >> 2) & 7) + (cursor.next_byte()? << 3);
                    window.copy_match(distance, (instruction >> 5) + 1)?;
                } else if instruction >= 32 {
                    let length = if instruction & 31 == 0 { cursor.extended_length(31)? } else { instruction & 31 };
                    let distance = 1 + (cursor.next_little_endian_u16()? >> 2);
                    window.copy_match(distance, length + 2)?;
                } else if instruction >= 16 {
                    let high_distance = (instruction & 8) << 11;
                    let length = if instruction & 7 == 0 { cursor.extended_length(7)? } else { instruction & 7 };
                    let distance = high_distance + (cursor.next_little_endian_u16()? >> 2);
                    if distance == 0 {
                        // End of stream marker.
                        let produced = window.output.len();
                        return if produced == expected_size { Ok(window.output) } else { Err(Lzo1xError::SizeMismatch { produced, expected: expected_size }) };
                    }
                    window.copy_match(distance + 0x4000, length + 2)?;
                } else {
                    // Two byte match right after another match.
                    let distance = 1 + (instruction >> 2) + (cursor.next_byte()? << 2);
                    window.copy_match(distance, 2)?;
                }
                after_match(&cursor)
            }
            Step::TrailingLiterals(count) => {
                window.copy_literals(&mut cursor, count)?;
                Step::Match(cursor.next_byte()?)
            }
        };
    }
}

fn after_match(cursor: &InputCursor<'_>) -> Step {
    match cursor.trailing_literal_count() {
        0 => Step::Instruction,
        count => Step::TrailingLiterals(count),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/lzo1x.rs"]
mod tests;
