//! What the server says about whispers, the private messages between two players (`GC_WHISPER`): one that arrived, or
//! why one of the played character's own did not.
//!
//! The packet is a fixed head and the text behind it, up to the length the head announces
//! (`CPythonNetworkStream::RecvWhisperPacket`; the server writes it in `game/src/whisper.rs`). The text is in the encoding
//! of the server's locale files, so it is kept as bytes here; whoever shows it decodes it.

use hyunasf_protocol::generated::constants::{WHISPER_TYPE_GM, WHISPER_TYPE_NORMAL, WHISPER_TYPE_NOT_EXIST, WHISPER_TYPE_SENDER_BLOCKED, WHISPER_TYPE_TARGET_BLOCKED};
use hyunasf_protocol::generated::game_to_client::Whisper;
use hyunasf_protocol::wire::{WireCodec, WireError};

/// What a [`WhisperNotice`] is about (`WHISPER_TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhisperKind {
    /// The named player said the text.
    Message,
    /// The named player, a game master, said the text.
    GameMasterMessage,
    /// The text is the server's own word about the talk with the named player (a whisper that was refused, a system
    /// message).
    SystemMessage,
    /// The played character's whisper did not arrive: nobody of that name is in the game.
    NotInGame,
    /// It did not arrive: the named player refuses whispers.
    RefusedByPartner,
    /// It was not sent: the played character itself refuses whispers.
    RefusedByOneself,
}

impl WhisperKind {
    /// Every number the client has no meaning of its own for is a word of the server, as in the old client.
    fn from_number(number: u8) -> Self {
        match u32::from(number) {
            WHISPER_TYPE_NORMAL => Self::Message,
            WHISPER_TYPE_GM => Self::GameMasterMessage,
            WHISPER_TYPE_NOT_EXIST => Self::NotInGame,
            WHISPER_TYPE_TARGET_BLOCKED => Self::RefusedByPartner,
            WHISPER_TYPE_SENDER_BLOCKED => Self::RefusedByOneself,
            _ => Self::SystemMessage,
        }
    }
}

/// One `GC_WHISPER`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhisperNotice {
    pub kind: WhisperKind,
    /// The other side of the talk: who said the text, or whom the played character wrote to.
    pub partner_name: String,
    /// In the encoding of the server's locale files; empty when the kind says it all.
    pub text: Vec<u8>,
    /// The server wrote things into the text by number (`[IN;27001]`, `[LS;1027;...]`) that the client has to write out.
    /// Without it such letters are what a player typed.
    pub has_marks: bool,
}

impl WhisperNotice {
    /// Reads a whole packet. The text ends at the length the head announces, where the packet ends or at a NUL byte,
    /// whichever is first.
    pub fn decode(packet: &[u8]) -> Result<Self, WireError> {
        let head = Whisper::decode(&mut &*packet)?;
        let text_end = usize::from(head.size).clamp(Whisper::WIRE_SIZE, packet.len().max(Whisper::WIRE_SIZE));
        let text = packet.get(Whisper::WIRE_SIZE..text_end).unwrap_or_default();
        let text = text.split(|byte| *byte == 0).next().unwrap_or_default();
        Ok(Self { kind: WhisperKind::from_number(head.kind), partner_name: head.name_from.to_text_lossy(), text: text.to_vec(), has_marks: head.can_format })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/whisper.rs"]
mod tests;
