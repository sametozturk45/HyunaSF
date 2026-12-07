//! Cuts complete server packets out of the (already decrypted) receive buffer.

use bytes::{Buf, Bytes, BytesMut};

use crate::error::{ClientError, ClientResult};
use crate::server_packets::{DYNAMIC_PREFIX_LENGTH, LARGE_DYNAMIC_PREFIX_LENGTH, PacketLength, server_packet_spec};

/// A dynamic packet longer than this is refused (the server never sends more than a few KiB per packet).
const MAX_DYNAMIC_PACKET_LENGTH: usize = 1024 * 1024;

/// Takes the next complete packet (header byte first) out of `buffer`.
///
/// Returns `Ok(None)` while more bytes are needed. Like the original client, zero header bytes between packets are
/// skipped (padding); an unknown header is an error because the stream can no longer be trusted.
pub fn take_packet(buffer: &mut BytesMut) -> ClientResult<Option<Bytes>> {
    while buffer.first() == Some(&0) {
        buffer.advance(1);
    }
    let Some(&header) = buffer.first() else {
        return Ok(None);
    };
    let spec = server_packet_spec(header).ok_or(ClientError::UnknownHeader(header))?;

    let total_length = match spec.length {
        PacketLength::Fixed(length) => length,
        PacketLength::Dynamic => {
            if buffer.len() < DYNAMIC_PREFIX_LENGTH {
                return Ok(None);
            }
            usize::from(u16::from_le_bytes([buffer[1], buffer[2]]))
        }
        PacketLength::LargeDynamic => {
            if buffer.len() < LARGE_DYNAMIC_PREFIX_LENGTH {
                return Ok(None);
            }
            usize::try_from(i32::from_le_bytes([buffer[1], buffer[2], buffer[3], buffer[4]])).unwrap_or(0)
        }
    };

    // A dynamic packet cannot be shorter than its own length announcement nor absurdly long.
    let minimum = match spec.length {
        PacketLength::Fixed(length) => length,
        PacketLength::Dynamic => DYNAMIC_PREFIX_LENGTH,
        PacketLength::LargeDynamic => LARGE_DYNAMIC_PREFIX_LENGTH,
    };
    if total_length < minimum || total_length > MAX_DYNAMIC_PACKET_LENGTH {
        return Err(ClientError::InvalidPacketLength { header, length: total_length });
    }
    if buffer.len() < total_length {
        return Ok(None);
    }
    Ok(Some(buffer.split_to(total_length).freeze()))
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/packet_framer.rs"]
mod tests;
