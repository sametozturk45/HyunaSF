//! Encrypted connection to a game or auth core: sends raw packets and yields complete server packets.

use bytes::{Bytes, BytesMut};
use hyunasf_crypto::Cipher;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, ToSocketAddrs};

use crate::error::{ClientError, ClientResult};
use crate::packet_framer::take_packet;

/// Bytes requested from the socket per read.
const READ_CHUNK_SIZE: usize = 8192;

/// A connection with the stream cipher of the legacy protocol.
///
/// The cipher becomes active in the middle of the byte stream (right after `GC_KEY_AGREEMENT_COMPLETED`), so bytes
/// are decrypted when they are read from the socket and [`Self::activate_cipher`] decrypts what is already buffered.
pub struct ServerConnection<S> {
    stream: S,
    cipher: Cipher,
    /// Received bytes: decrypted if the cipher was active when they arrived, otherwise still clear text
    /// (which is what they are, the cipher only starts after the completion packet).
    buffer: BytesMut,
}

impl ServerConnection<TcpStream> {
    /// Opens a TCP connection (Nagle off: packets are tiny and latency matters).
    pub async fn connect(address: impl ToSocketAddrs) -> ClientResult<Self> {
        let stream = TcpStream::connect(address).await?;
        stream.set_nodelay(true)?;
        Ok(Self::new(stream))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ServerConnection<S> {
    pub fn new(stream: S) -> Self {
        Self { stream, cipher: Cipher::new(), buffer: BytesMut::new() }
    }

    pub fn cipher_mut(&mut self) -> &mut Cipher {
        &mut self.cipher
    }

    /// Sends one packet; encrypted once the cipher is active.
    pub async fn send(&mut self, packet: &[u8]) -> ClientResult<()> {
        let mut bytes = packet.to_vec();
        self.cipher.encrypt(&mut bytes);
        self.stream.write_all(&bytes).await?;
        Ok(())
    }

    /// Waits for the next complete server packet (header byte first).
    pub async fn next_packet(&mut self) -> ClientResult<Bytes> {
        loop {
            if let Some(packet) = take_packet(&mut self.buffer)? {
                return Ok(packet);
            }
            let mut chunk = [0u8; READ_CHUNK_SIZE];
            let count = self.stream.read(&mut chunk).await?;
            if count == 0 {
                return Err(ClientError::Closed);
            }
            self.cipher.decrypt(&mut chunk[..count]);
            self.buffer.extend_from_slice(&chunk[..count]);
        }
    }

    /// Activates the cipher after the key agreement. Bytes that arrived behind the completion packet but were not
    /// consumed yet were buffered as received (the cipher was inactive), so they are decrypted here.
    pub fn activate_cipher(&mut self, role: hyunasf_crypto::CipherRole, agreed_length: usize, peer_data: &[u8]) -> ClientResult<()> {
        self.cipher.activate(role, agreed_length, peer_data)?;
        self.cipher.decrypt(&mut self.buffer);
        Ok(())
    }
}
