//! The byte stream of one game client: frame splitting and the packet cipher.
//!
//! Client packets are a header byte followed by a fixed-size body (table in [`crate::client_packet_table`]);
//! some packets announce extra bytes in their fixed part. Once the key agreement finished, every byte in both
//! directions goes through the stream cipher (original `DESC` + `Cipher`).

use bytes::{Buf, Bytes, BytesMut};
use hyunasf_crypto::Cipher;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::client_packet_table::client_packet_info;

/// Bytes read from the socket at a time (the original input buffer held 8 KiB..).
const READ_CHUNK: usize = 8192;
/// A packet longer than this is refused (the original closed the connection on oversized input).
const MAX_PACKET_LENGTH: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum StreamError {
    #[error("connection error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unknown client packet header {0}")]
    UnknownHeader(u8),
    #[error("packet of {0} bytes is too long")]
    PacketTooLong(usize),
}

/// One complete client packet, header byte first, already decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPacket {
    pub header: u8,
    pub name: &'static str,
    pub bytes: Bytes,
}

pub struct ClientStream<S> {
    stream: S,
    cipher: Cipher,
    /// Bytes received but not decrypted yet (they may belong to a cipher that is not active yet).
    received: BytesMut,
    /// Decrypted bytes of the packet being assembled.
    plain: BytesMut,
    closed: bool,
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientStream<S> {
    pub fn new(stream: S) -> Self {
        Self { stream, cipher: Cipher::new(), received: BytesMut::new(), plain: BytesMut::new(), closed: false }
    }

    pub fn cipher_mut(&mut self) -> &mut Cipher {
        &mut self.cipher
    }

    /// Moves up to `count` bytes from the raw buffer into the plain buffer, decrypting them if the cipher is active.
    /// Only the bytes of the packet that is being read are decrypted, so bytes that follow the key agreement
    /// packet stay raw until the cipher is active.
    fn pull(&mut self, count: usize) {
        let take = count.min(self.received.len());
        if take == 0 {
            return;
        }
        let mut chunk = self.received.split_to(take);
        self.cipher.decrypt(&mut chunk);
        self.plain.extend_from_slice(&chunk);
    }

    /// Reads the next complete packet; `Ok(None)` when the client closed the connection.
    ///
    /// `extra_length(header, fixed_part)` returns how many bytes follow the fixed part of packets of variable
    /// length (0 for all others).
    pub async fn read_packet<F: Fn(u8, &[u8]) -> usize>(&mut self, extra_length: F) -> Result<Option<ClientPacket>, StreamError> {
        loop {
            if let Some(packet) = self.try_assemble(&extra_length)? {
                return Ok(Some(packet));
            }
            if self.closed {
                return Ok(None);
            }
            let mut chunk = [0u8; READ_CHUNK];
            let read = self.stream.read(&mut chunk).await?;
            if read == 0 {
                self.closed = true;
                return Ok(None);
            }
            self.received.extend_from_slice(&chunk[..read]);
        }
    }

    /// Tries to complete a packet from what is buffered; asks for more input (`None`) otherwise.
    fn try_assemble<F: Fn(u8, &[u8]) -> usize>(&mut self, extra_length: &F) -> Result<Option<ClientPacket>, StreamError> {
        loop {
            // The header byte.
            if self.plain.is_empty() {
                self.pull(1);
                if self.plain.is_empty() {
                    return Ok(None);
                }
            }
            let header = self.plain[0];
            // A zero byte is padding and counts as a packet of its own.
            if header == 0 {
                self.plain.advance(1);
                continue;
            }
            let Some((fixed_length, name)) = client_packet_info(header) else { return Err(StreamError::UnknownHeader(header)) };

            // The fixed part, then whatever it announces.
            if self.plain.len() < fixed_length {
                self.pull(fixed_length - self.plain.len());
                if self.plain.len() < fixed_length {
                    return Ok(None);
                }
            }
            let total_length = fixed_length + extra_length(header, &self.plain[..fixed_length]);
            if total_length > MAX_PACKET_LENGTH {
                return Err(StreamError::PacketTooLong(total_length));
            }
            if self.plain.len() < total_length {
                self.pull(total_length - self.plain.len());
                if self.plain.len() < total_length {
                    return Ok(None);
                }
            }
            return Ok(Some(ClientPacket { header, name, bytes: self.plain.split_to(total_length).freeze() }));
        }
    }

    /// Encrypts (once the cipher is active) and sends one packet or a batch of packets.
    pub async fn send(&mut self, packet: &[u8]) -> Result<(), StreamError> {
        let mut data = packet.to_vec();
        self.cipher.encrypt(&mut data);
        self.stream.write_all(&data).await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/client_stream.rs"]
mod tests;
