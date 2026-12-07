//! Wire (de)serialisation primitives.
//!
//! Every legacy packet struct is `#pragma pack(1)`: fields are laid out back to back
//! in little-endian order without padding. The generated packet types implement
//! [`WireCodec`] on top of the primitives defined here.

use bytes::{Buf, BufMut};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WireError {
    #[error("not enough bytes: needed {needed}, available {available}")]
    InsufficientBytes { needed: usize, available: usize },
}

/// A type with a fixed-size wire representation.
pub trait WireCodec: Sized {
    /// Exact number of bytes the value occupies on the wire.
    const WIRE_SIZE: usize;

    fn encode(&self, output: &mut impl BufMut);

    /// Decodes one value, consuming exactly [`Self::WIRE_SIZE`] bytes from `input`.
    fn decode(input: &mut impl Buf) -> Result<Self, WireError>;

    /// Convenience helper: encodes into a freshly allocated buffer.
    fn to_wire_bytes(&self) -> Vec<u8> {
        let mut buffer = Vec::with_capacity(Self::WIRE_SIZE);
        self.encode(&mut buffer);
        buffer
    }
}

/// Ensures `input` holds at least `needed` bytes before any primitive read, so decoding
/// returns an error instead of panicking on truncated network input.
pub fn ensure_remaining(input: &impl Buf, needed: usize) -> Result<(), WireError> {
    let available = input.remaining();
    if available < needed {
        return Err(WireError::InsufficientBytes { needed, available });
    }
    Ok(())
}

/// Skips alignment padding of unpacked C++ structs while decoding.
pub fn skip_bytes(input: &mut impl Buf, count: usize) -> Result<(), WireError> {
    ensure_remaining(input, count)?;
    input.advance(count);
    Ok(())
}

macro_rules! impl_wire_codec_for_integer {
    ($type:ty, $put:ident, $get:ident, $size:expr) => {
        impl WireCodec for $type {
            const WIRE_SIZE: usize = $size;

            fn encode(&self, output: &mut impl BufMut) {
                output.$put(*self);
            }

            fn decode(input: &mut impl Buf) -> Result<Self, WireError> {
                ensure_remaining(input, $size)?;
                Ok(input.$get())
            }
        }
    };
}

impl_wire_codec_for_integer!(u8, put_u8, get_u8, 1);
impl_wire_codec_for_integer!(i8, put_i8, get_i8, 1);
impl_wire_codec_for_integer!(u16, put_u16_le, get_u16_le, 2);
impl_wire_codec_for_integer!(i16, put_i16_le, get_i16_le, 2);
impl_wire_codec_for_integer!(u32, put_u32_le, get_u32_le, 4);
impl_wire_codec_for_integer!(i32, put_i32_le, get_i32_le, 4);
impl_wire_codec_for_integer!(u64, put_u64_le, get_u64_le, 8);
impl_wire_codec_for_integer!(i64, put_i64_le, get_i64_le, 8);
impl_wire_codec_for_integer!(f32, put_f32_le, get_f32_le, 4);

/// C++ `bool` is a single byte; any non-zero value is `true`.
impl WireCodec for bool {
    const WIRE_SIZE: usize = 1;

    fn encode(&self, output: &mut impl BufMut) {
        output.put_u8(u8::from(*self));
    }

    fn decode(input: &mut impl Buf) -> Result<Self, WireError> {
        ensure_remaining(input, 1)?;
        Ok(input.get_u8() != 0)
    }
}

impl<T: WireCodec, const LENGTH: usize> WireCodec for [T; LENGTH] {
    const WIRE_SIZE: usize = T::WIRE_SIZE * LENGTH;

    fn encode(&self, output: &mut impl BufMut) {
        for element in self {
            element.encode(output);
        }
    }

    fn decode(input: &mut impl Buf) -> Result<Self, WireError> {
        ensure_remaining(input, Self::WIRE_SIZE)?;
        let mut decoded = Vec::with_capacity(LENGTH);
        for _ in 0..LENGTH {
            decoded.push(T::decode(input)?);
        }
        // Length is exactly LENGTH by construction, so the conversion cannot fail.
        Ok(decoded.try_into().unwrap_or_else(|_| unreachable!()))
    }
}

/// Fixed-capacity, NUL-terminated byte string (C `char name[N]`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FixedCString<const CAPACITY: usize>([u8; CAPACITY]);

impl<const CAPACITY: usize> FixedCString<CAPACITY> {
    pub const fn empty() -> Self {
        Self([0; CAPACITY])
    }

    /// Copies `text` truncating to `CAPACITY - 1` bytes so a terminating NUL always remains.
    pub fn from_text(text: &str) -> Self {
        let mut bytes = [0u8; CAPACITY];
        let copy_length = text.len().min(CAPACITY.saturating_sub(1));
        bytes[..copy_length].copy_from_slice(&text.as_bytes()[..copy_length]);
        Self(bytes)
    }

    /// Copies raw bytes (e.g. a latin1 name straight from the database), truncating to
    /// `CAPACITY - 1` bytes so a terminating NUL always remains. No re-encoding happens.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut buffer = [0u8; CAPACITY];
        let copy_length = bytes.len().min(CAPACITY.saturating_sub(1));
        buffer[..copy_length].copy_from_slice(&bytes[..copy_length]);
        Self(buffer)
    }

    /// Bytes up to (excluding) the first NUL.
    pub fn as_bytes(&self) -> &[u8] {
        let end = self.0.iter().position(|&byte| byte == 0).unwrap_or(CAPACITY);
        &self.0[..end]
    }

    /// Lossy UTF-8 view. Legacy locales (latin1/cp1254) are not guaranteed to be UTF-8.
    pub fn to_text_lossy(&self) -> String {
        String::from_utf8_lossy(self.as_bytes()).into_owned()
    }
}

impl<const CAPACITY: usize> Default for FixedCString<CAPACITY> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<const CAPACITY: usize> std::fmt::Debug for FixedCString<CAPACITY> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}", self.to_text_lossy())
    }
}

impl<const CAPACITY: usize> WireCodec for FixedCString<CAPACITY> {
    const WIRE_SIZE: usize = CAPACITY;

    fn encode(&self, output: &mut impl BufMut) {
        output.put_slice(&self.0);
    }

    fn decode(input: &mut impl Buf) -> Result<Self, WireError> {
        ensure_remaining(input, CAPACITY)?;
        let mut bytes = [0u8; CAPACITY];
        input.copy_to_slice(&mut bytes);
        Ok(Self(bytes))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/wire.rs"]
mod tests;
