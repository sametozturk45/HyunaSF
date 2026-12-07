//! Framing of the game/auth <-> db link.
//!
//! Layout (little endian, no padding), verified against `CPeer::PeekPacket`:
//! `| header: u8 | handle: u32 | payload_length: u32 | payload ... |`

use bytes::{Buf, BufMut, Bytes, BytesMut};
use thiserror::Error;
use tokio_util::codec::{Decoder, Encoder};

/// Size of the fixed frame prefix in bytes.
pub const DB_FRAME_PREFIX_LENGTH: usize = 9;

/// Upper bound for a single payload. Protects against corrupt or hostile length fields. `DG_BOOT` alone is
/// several MiB (every item and mob prototype), hence the generous limit.
pub const MAX_DB_FRAME_PAYLOAD_LENGTH: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbFrame {
    /// Packet type (`HEADER_GD_*` / `HEADER_DG_*`).
    pub header: u8,
    /// Request correlation handle (descriptor id of the requesting connection).
    pub handle: u32,
    pub payload: Bytes,
}

#[derive(Debug, Error)]
pub enum DbFrameError {
    #[error("frame payload length {0} exceeds the maximum of {MAX_DB_FRAME_PAYLOAD_LENGTH}")]
    PayloadTooLarge(usize),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DbFrameCodec;

impl Decoder for DbFrameCodec {
    type Item = DbFrame;
    type Error = DbFrameError;

    fn decode(&mut self, source: &mut BytesMut) -> Result<Option<DbFrame>, DbFrameError> {
        if source.len() < DB_FRAME_PREFIX_LENGTH {
            return Ok(None);
        }
        let header = source[0];
        let handle = u32::from_le_bytes([source[1], source[2], source[3], source[4]]);
        let payload_length = u32::from_le_bytes([source[5], source[6], source[7], source[8]]) as usize;
        if payload_length > MAX_DB_FRAME_PAYLOAD_LENGTH {
            return Err(DbFrameError::PayloadTooLarge(payload_length));
        }
        let total_length = DB_FRAME_PREFIX_LENGTH + payload_length;
        if source.len() < total_length {
            // Reserve up front so a large payload is read without repeated reallocation.
            source.reserve(total_length - source.len());
            return Ok(None);
        }
        source.advance(DB_FRAME_PREFIX_LENGTH);
        let payload = source.split_to(payload_length).freeze();
        Ok(Some(DbFrame { header, handle, payload }))
    }
}

impl Encoder<DbFrame> for DbFrameCodec {
    type Error = DbFrameError;

    fn encode(&mut self, frame: DbFrame, destination: &mut BytesMut) -> Result<(), DbFrameError> {
        if frame.payload.len() > MAX_DB_FRAME_PAYLOAD_LENGTH {
            return Err(DbFrameError::PayloadTooLarge(frame.payload.len()));
        }
        destination.reserve(DB_FRAME_PREFIX_LENGTH + frame.payload.len());
        destination.put_u8(frame.header);
        destination.put_u32_le(frame.handle);
        destination.put_u32_le(frame.payload.len() as u32);
        destination.extend_from_slice(&frame.payload);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/db_frame.rs"]
mod tests;
