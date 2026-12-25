//! Who may speak on the management channel, and how its messages are protected.
//!
//! Both sides know the same key ([`ManagementKey`]); it never travels. Greeting:
//!
//! 1. the server sends its version and a random number;
//! 2. the client sends its version, a random number of its own, who uses the tool, and the proof that it has the key: an
//!    HMAC-SHA-256 over both numbers and everything it said;
//! 3. the server checks the proof and answers with its own (so a tool notices a foreign server), or hangs up.
//!
//! Both then hold a session key, an HMAC over the same words. Every message after the greeting carries an HMAC under
//! that key over its direction, its number and its bytes: a message that was changed, repeated, left out or sent back
//! ends the connection. The messages are **not encrypted**: the channel is for the own machine only (the service
//! listens on the loopback address).

use std::fmt;

use hyunasf_crypto::sha256::{Digest, hmac_sha256, is_same_digest, random_digest};
use hyunasf_protocol::message_codec::{MessageCodec, MessageError};
use hyunasf_protocol::{message_enum, message_struct};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Raised with every change of the messages; both sides must have the same.
pub const PROTOCOL_VERSION: u16 = 1;
/// The shortest key that is accepted, in characters.
pub const MINIMUM_KEY_LENGTH: usize = 32;
/// The longest name of the person who uses the tool, in characters (`management_action.operator_name`).
pub const MAXIMUM_OPERATOR_NAME_LENGTH: usize = 64;
/// The longest message before the other side has proved that it has the key.
const MAXIMUM_GREETING_BYTES: usize = 1024;
/// The longest request, and the longest answer (the list of the characters).
const MAXIMUM_MESSAGE_BYTES: usize = 1024 * 1024;

const CLIENT_PROOF: &[u8] = b"hyunasf management: client";
const SERVER_PROOF: &[u8] = b"hyunasf management: server";
const SESSION_KEY: &[u8] = b"hyunasf management: session";

/// The secret both sides share. It is never printed.
#[derive(Clone)]
pub struct ManagementKey(Vec<u8>);

impl ManagementKey {
    /// A key from the configuration; `None` when it is too short to protect anything.
    pub fn from_text(text: &str) -> Option<Self> {
        let text = text.trim();
        (text.chars().count() >= MINIMUM_KEY_LENGTH).then(|| Self(text.as_bytes().to_vec()))
    }
}

impl fmt::Debug for ManagementKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ManagementKey(..)")
    }
}

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("the connection failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("the other side hung up")]
    Closed,
    #[error("the other side does not have the same key")]
    WrongKey,
    #[error("the other side speaks version {theirs} of the management protocol, this one {PROTOCOL_VERSION}")]
    OtherVersion { theirs: u16 },
    #[error("the name of the operator must have 1 to {MAXIMUM_OPERATOR_NAME_LENGTH} characters and no control characters")]
    BadOperatorName,
    #[error("a message has {0} bytes, more than allowed")]
    TooLong(usize),
    #[error("a message was changed on its way")]
    Forged,
    #[error("a message cannot be read: {0}")]
    Malformed(#[from] MessageError),
    #[error("no random numbers: {0}")]
    Random(#[from] hyunasf_crypto::CryptoError),
}

/// Which program the operator uses (`management_action.source` of what the tool does in the database by itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Toolkit,
    Tools,
}

message_enum!(ToolKind { 1 => Toolkit {}, 2 => Tools {} });

impl ToolKind {
    /// The code in the log database; the db service names the tool in its own log, its rows have `SERVER`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Toolkit => "TOOLKIT",
            Self::Tools => "TOOLS",
        }
    }
}

/// Who asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operator {
    /// The name of the person; it goes into the log with everything done.
    pub name: String,
    pub tool: ToolKind,
}

message_struct!(Operator { name, tool });

impl Operator {
    fn is_valid(&self) -> bool {
        let length = self.name.chars().count();
        !self.name.trim().is_empty() && length <= MAXIMUM_OPERATOR_NAME_LENGTH && !self.name.chars().any(char::is_control)
    }
}

struct ServerGreeting {
    version: u16,
    number: Digest,
}

message_struct!(ServerGreeting { version, number });

struct ClientGreeting {
    version: u16,
    number: Digest,
    operator: Operator,
    proof: Digest,
}

message_struct!(ClientGreeting { version, number, operator, proof });

/// The words of the greeting both sides sign.
fn transcript(server: &ServerGreeting, client_version: u16, client_number: &Digest, operator: &Operator) -> Vec<u8> {
    let mut words = server.to_message_bytes();
    client_version.write(&mut words);
    client_number.write(&mut words);
    operator.write(&mut words);
    words
}

/// Which way a message goes; part of what is signed, so none can be sent back to its sender.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    ToServer = 1,
    ToClient = 2,
}

/// A greeted connection.
pub struct Session<S> {
    stream: S,
    key: Digest,
    sends: Direction,
    receives: Direction,
    sent: u64,
    received: u64,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Session<S> {
    fn new(stream: S, key: Digest, sends: Direction, receives: Direction) -> Self {
        Self { stream, key, sends, receives, sent: 0, received: 0 }
    }

    fn signature(&self, direction: Direction, number: u64, message: &[u8]) -> Digest {
        hmac_sha256(&self.key, &[&[direction as u8], &number.to_le_bytes(), message])
    }

    pub async fn send<T: MessageCodec>(&mut self, message: &T) -> Result<(), SessionError> {
        let mut bytes = message.to_message_bytes();
        let signature = self.signature(self.sends, self.sent, &bytes);
        self.sent += 1;
        bytes.extend_from_slice(&signature);
        write_block(&mut self.stream, &bytes).await
    }

    /// The next message; `None` when the other side is done.
    pub async fn receive<T: MessageCodec>(&mut self) -> Result<Option<T>, SessionError> {
        let Some(mut bytes) = read_block(&mut self.stream, MAXIMUM_MESSAGE_BYTES).await? else { return Ok(None) };
        let length = bytes.len().checked_sub(size_of::<Digest>()).ok_or(SessionError::Forged)?;
        let signature = bytes.split_off(length);
        let expected = self.signature(self.receives, self.received, &bytes);
        if !is_same_digest(&expected, &signature) {
            return Err(SessionError::Forged);
        }
        self.received += 1;
        Ok(Some(T::from_message_bytes(&bytes)?))
    }
}

/// The greeting on the side of the tool.
pub async fn greet_server<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, key: &ManagementKey, operator: &Operator) -> Result<Session<S>, SessionError> {
    if !operator.is_valid() {
        return Err(SessionError::BadOperatorName);
    }
    let greeting = read_block(&mut stream, MAXIMUM_GREETING_BYTES).await?.ok_or(SessionError::Closed)?;
    let server = ServerGreeting::from_message_bytes(&greeting)?;
    if server.version != PROTOCOL_VERSION {
        return Err(SessionError::OtherVersion { theirs: server.version });
    }
    let number = random_digest()?;
    let words = transcript(&server, PROTOCOL_VERSION, &number, operator);
    let proof = hmac_sha256(&key.0, &[CLIENT_PROOF, &words]);
    write_block(&mut stream, &ClientGreeting { version: PROTOCOL_VERSION, number, operator: operator.clone(), proof }.to_message_bytes()).await?;
    // A server that does not accept the proof hangs up without a word.
    let answer = read_block(&mut stream, MAXIMUM_GREETING_BYTES).await?.ok_or(SessionError::WrongKey)?;
    if !is_same_digest(&hmac_sha256(&key.0, &[SERVER_PROOF, &words]), &answer) {
        return Err(SessionError::WrongKey);
    }
    Ok(Session::new(stream, hmac_sha256(&key.0, &[SESSION_KEY, &words]), Direction::ToServer, Direction::ToClient))
}

/// The greeting on the side of the server: who is there, once the proof is right.
pub async fn greet_client<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, key: &ManagementKey) -> Result<(Session<S>, Operator), SessionError> {
    let server = ServerGreeting { version: PROTOCOL_VERSION, number: random_digest()? };
    write_block(&mut stream, &server.to_message_bytes()).await?;
    let greeting = read_block(&mut stream, MAXIMUM_GREETING_BYTES).await?.ok_or(SessionError::Closed)?;
    // The version comes first: the rest of the message may differ in another one.
    let theirs = u16::read(&mut &greeting[..])?;
    if theirs != PROTOCOL_VERSION {
        return Err(SessionError::OtherVersion { theirs });
    }
    let client = ClientGreeting::from_message_bytes(&greeting)?;
    let words = transcript(&server, client.version, &client.number, &client.operator);
    if !is_same_digest(&hmac_sha256(&key.0, &[CLIENT_PROOF, &words]), &client.proof) {
        return Err(SessionError::WrongKey);
    }
    if !client.operator.is_valid() {
        return Err(SessionError::BadOperatorName);
    }
    write_block(&mut stream, &hmac_sha256(&key.0, &[SERVER_PROOF, &words])).await?;
    Ok((Session::new(stream, hmac_sha256(&key.0, &[SESSION_KEY, &words]), Direction::ToClient, Direction::ToServer), client.operator))
}

/// A block on the wire: its length (`u32`, little endian) and its bytes.
async fn write_block<S: AsyncWrite + Unpin>(stream: &mut S, bytes: &[u8]) -> Result<(), SessionError> {
    let length = u32::try_from(bytes.len()).map_err(|_| SessionError::TooLong(bytes.len()))?;
    let mut block = length.to_le_bytes().to_vec();
    block.extend_from_slice(bytes);
    stream.write_all(&block).await?;
    stream.flush().await?;
    Ok(())
}

/// `None` when the stream ended before a block began.
async fn read_block<S: AsyncRead + Unpin>(stream: &mut S, maximum: usize) -> Result<Option<Vec<u8>>, SessionError> {
    let mut length = [0; 4];
    match stream.read_exact(&mut length).await {
        Ok(_) => {}
        Err(error) if matches!(error.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset) => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > maximum {
        return Err(SessionError::TooLong(length));
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await?;
    Ok(Some(bytes))
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/management/session.rs"]
mod tests;
