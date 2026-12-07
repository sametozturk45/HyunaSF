//! Error types of the client core.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("connection error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cipher error: {0}")]
    Cipher(#[from] hyunasf_crypto::CipherError),
    #[error("malformed packet: {0}")]
    Wire(#[from] hyunasf_protocol::wire::WireError),
    #[error("unknown server packet header {0}")]
    UnknownHeader(u8),
    #[error("server packet 0x{header:02x} announces an invalid length of {length} bytes")]
    InvalidPacketLength { header: u8, length: usize },
    #[error("unexpected packet 0x{header:02x} during {phase}")]
    UnexpectedPacket { header: u8, phase: &'static str },
    #[error("login refused by the server: {0}")]
    LoginRefused(String),
    #[error("chat message is too long")]
    MessageTooLong,
    #[error("connection closed by the server")]
    Closed,
}

pub type ClientResult<T> = Result<T, ClientError>;
