//! Snappy decompression (the raw block format, no framing), bounds checked. The client's `MCSP` compressed objects
//! (`locale/<language>/item_proto_gf`, `mob_proto_gf`) hold such a stream; see [`super::compressed_object`].
//!
//! Stream layout: the uncompressed length as a little endian base 128 varint, then a sequence of elements. The two low
//! bits of an element's first byte (the tag) give its kind:
//! ```text
//! 00 literal   length - 1 in the upper six bits; 60..=63 mean the length - 1 follows in 1..=4 bytes
//! 01 copy      length 4..=11 (three bits), 11 bit distance (three tag bits + one byte)
//! 10 copy      length 1..=64 (six bits), 16 bit distance (two bytes)
//! 11 copy      length 1..=64 (six bits), 32 bit distance (four bytes)
//! ```
//! A copy repeats `length` bytes that start `distance` bytes back in the output (it may overlap its own output).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnappyError {
    /// The stream ended in the middle of an element or of the length prefix.
    InputOverrun,
    /// The stream produces more than its declared size.
    OutputOverrun,
    /// A copy points before the start of the output (or has distance zero).
    LookBehindOverrun,
    /// The declared size is not the size the caller expects, or the stream ended before producing it.
    SizeMismatch { produced: usize, expected: usize },
}

impl fmt::Display for SnappyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputOverrun => write!(formatter, "Snappy verisi beklenmedik yerde bitti"),
            Self::OutputOverrun => write!(formatter, "Snappy verisi bildirilen boyuttan fazla çıktı üretiyor"),
            Self::LookBehindOverrun => {
                write!(formatter, "Snappy verisi çıktının öncesine başvuruyor")
            }
            Self::SizeMismatch { produced, expected } => write!(formatter, "Snappy çıktısı {produced} bayt, beklenen {expected} bayt"),
        }
    }
}

impl std::error::Error for SnappyError {}

const TAG_LITERAL: u8 = 0;
const TAG_COPY_SHORT_DISTANCE: u8 = 1;
const TAG_COPY_TWO_BYTE_DISTANCE: u8 = 2;
/// Literal length codes from here on mean "the length follows in `code - 59` bytes".
const FIRST_EXTENDED_LITERAL_CODE: usize = 60;

/// Reads the compressed stream.
struct InputCursor<'input> {
    input: &'input [u8],
    position: usize,
}

impl<'input> InputCursor<'input> {
    fn take(&mut self, count: usize) -> Result<&'input [u8], SnappyError> {
        let end = self.position.checked_add(count).ok_or(SnappyError::InputOverrun)?;
        let bytes = self.input.get(self.position..end).ok_or(SnappyError::InputOverrun)?;
        self.position = end;
        Ok(bytes)
    }

    fn next_byte(&mut self) -> Result<u8, SnappyError> {
        Ok(self.take(1)?[0])
    }

    /// A little endian number of `byte_count` (1..=4) bytes.
    fn little_endian(&mut self, byte_count: usize) -> Result<usize, SnappyError> {
        Ok(self.take(byte_count)?.iter().rev().fold(0usize, |value, &byte| (value << 8) | usize::from(byte)))
    }

    /// The length prefix: seven bits per byte, lowest first, the high bit says "more follows".
    fn varint(&mut self) -> Result<usize, SnappyError> {
        let mut value = 0usize;
        for shift in (0..usize::BITS).step_by(7) {
            let byte = self.next_byte()?;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(SnappyError::InputOverrun)
    }

    fn is_at_end(&self) -> bool {
        self.position >= self.input.len()
    }
}

fn copy_from_output(output: &mut Vec<u8>, distance: usize, length: usize, expected_size: usize) -> Result<(), SnappyError> {
    if distance == 0 || distance > output.len() {
        return Err(SnappyError::LookBehindOverrun);
    }
    if output.len() + length > expected_size {
        return Err(SnappyError::OutputOverrun);
    }
    let start = output.len() - distance;
    if distance >= length {
        output.extend_from_within(start..start + length);
    } else {
        // Overlapping copy: the copy repeats the bytes it is producing.
        for offset in 0..length {
            let byte = output[start + offset];
            output.push(byte);
        }
    }
    Ok(())
}

/// Decompresses `input` into exactly `expected_size` bytes.
pub fn decompress(input: &[u8], expected_size: usize) -> Result<Vec<u8>, SnappyError> {
    let mut cursor = InputCursor { input, position: 0 };
    let declared_size = cursor.varint()?;
    if declared_size != expected_size {
        return Err(SnappyError::SizeMismatch { produced: declared_size, expected: expected_size });
    }
    let mut output = Vec::with_capacity(expected_size);
    while output.len() < expected_size {
        if cursor.is_at_end() {
            return Err(SnappyError::SizeMismatch { produced: output.len(), expected: expected_size });
        }
        let tag = cursor.next_byte()?;
        let upper_bits = usize::from(tag >> 2);
        match tag & 3 {
            TAG_LITERAL => {
                let length = if upper_bits < FIRST_EXTENDED_LITERAL_CODE { upper_bits + 1 } else { cursor.little_endian(upper_bits - FIRST_EXTENDED_LITERAL_CODE + 1)?.checked_add(1).ok_or(SnappyError::OutputOverrun)? };
                let literals = cursor.take(length)?;
                if output.len() + length > expected_size {
                    return Err(SnappyError::OutputOverrun);
                }
                output.extend_from_slice(literals);
            }
            TAG_COPY_SHORT_DISTANCE => {
                let length = (upper_bits & 7) + 4;
                let distance = ((upper_bits >> 3) << 8) | usize::from(cursor.next_byte()?);
                copy_from_output(&mut output, distance, length, expected_size)?;
            }
            TAG_COPY_TWO_BYTE_DISTANCE => {
                let distance = cursor.little_endian(2)?;
                copy_from_output(&mut output, distance, upper_bits + 1, expected_size)?;
            }
            _ => {
                let distance = cursor.little_endian(4)?;
                copy_from_output(&mut output, distance, upper_bits + 1, expected_size)?;
            }
        }
    }
    Ok(output)
}

/// Builders of Snappy streams for unit tests (this crate has no Snappy compressor).
#[doc(hidden)]
pub mod test_support {
    /// The length prefix of a stream that decompresses to `size` bytes.
    pub fn length_prefix(mut size: usize) -> Vec<u8> {
        let mut prefix = Vec::new();
        while size >= 0x80 {
            prefix.push((size & 0x7f) as u8 | 0x80);
            size >>= 7;
        }
        prefix.push(size as u8);
        prefix
    }

    /// A stream that holds `content` as literal elements only.
    pub fn literal_stream(content: &[u8]) -> Vec<u8> {
        let mut stream = length_prefix(content.len());
        for chunk in content.chunks(0x1_0000) {
            match chunk.len() {
                length @ 1..=60 => stream.push(((length - 1) as u8) << 2),
                length @ 61..=256 => stream.extend_from_slice(&[60 << 2, (length - 1) as u8]),
                length => stream.extend_from_slice(&[61 << 2, ((length - 1) & 0xff) as u8, ((length - 1) >> 8) as u8]),
            }
            stream.extend_from_slice(chunk);
        }
        stream
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/snappy.rs"]
mod tests;
