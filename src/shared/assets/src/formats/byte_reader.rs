//! A bounds checked little endian reader over a byte slice, for the small binary formats that are read field by
//! field (`.mdatr`, `.spt`). Every read fails with a [`FormatError`] naming the file kind instead of panicking.

use super::format_error::FormatError;

pub struct ByteReader<'data> {
    data: &'data [u8],
    position: usize,
    file_kind: &'static str,
}

impl<'data> ByteReader<'data> {
    pub fn new(data: &'data [u8], file_kind: &'static str) -> Self {
        Self { data, position: 0, file_kind }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.position
    }

    pub fn is_at_end(&self) -> bool {
        self.position >= self.data.len()
    }

    /// An error at the current position.
    pub fn error(&self, message: impl std::fmt::Display) -> FormatError {
        FormatError::new(format!("{}: konum {}: {message}", self.file_kind, self.position))
    }

    pub fn bytes(&mut self, count: usize) -> Result<&'data [u8], FormatError> {
        let end = self.position.checked_add(count).filter(|&end| end <= self.data.len()).ok_or_else(|| self.error(format!("{count} bayt gerekli, {} kaldı", self.remaining())))?;
        let bytes = &self.data[self.position..end];
        self.position = end;
        Ok(bytes)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], FormatError> {
        let bytes = self.bytes(N)?;
        Ok(std::array::from_fn(|index| bytes[index]))
    }

    pub fn byte(&mut self) -> Result<u8, FormatError> {
        Ok(self.array::<1>()?[0])
    }

    pub fn unsigned_32(&mut self) -> Result<u32, FormatError> {
        self.array::<4>().map(u32::from_le_bytes)
    }

    pub fn signed_32(&mut self) -> Result<i32, FormatError> {
        self.array::<4>().map(i32::from_le_bytes)
    }

    pub fn real(&mut self) -> Result<f32, FormatError> {
        self.array::<4>().map(f32::from_le_bytes)
    }

    pub fn reals<const N: usize>(&mut self) -> Result<[f32; N], FormatError> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = self.real()?;
        }
        Ok(values)
    }

    /// A fixed size, zero padded C string field (`char name[32]`), decoded as latin1.
    pub fn fixed_text(&mut self, size: usize) -> Result<String, FormatError> {
        let bytes = self.bytes(size)?;
        let length = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
        Ok(super::latin1::decode_latin1(&bytes[..length]))
    }

    /// Peeks at the next `u32` without moving.
    pub fn peek_unsigned_32(&self) -> Option<u32> {
        let bytes = self.data.get(self.position..self.position.checked_add(4)?)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/byte_reader.rs"]
mod tests;
