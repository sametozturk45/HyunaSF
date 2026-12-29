//! What players on different cores tell each other. The cores are connected to the db service only, and it knows which core
//! a character is on: it passes these messages on. The original connected the cores with each other (`input_p2p.cpp`,
//! `TPacketGGRelay`) and gave no answer when the addressee refused whispers.
//!
//! The db service keeps nothing of what it passes on, neither in its database nor in the log database (decision of the
//! project owner, 2026-12-28).

use crate::message_codec::Packed;
use crate::wire::FixedCString;
use crate::{message_enum, message_struct};

/// Packet headers of these messages; the numbers are free in the original lists.
pub mod headers {
    /// `game -> db`: one [`super::RelayRequest`].
    pub const GAME_TO_DB_RELAY: u8 = 244;
    /// `db -> game`: one [`super::RelayDelivery`]. Handle 0 is for the core, any other for the connection that asked.
    pub const DB_TO_GAME_RELAY: u8 = 244;
}

/// A name as the client sent it.
pub type RelayName = Packed<FixedCString<25>>;

/// Why a whisper does not arrive; the client has a line for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhisperRefusal {
    /// Nobody of that name is in the game.
    NotInGame,
    TargetBlocks,
    SenderBlocks,
}

message_enum!(WhisperRefusal { 1 => NotInGame {}, 2 => TargetBlocks {}, 3 => SenderBlocks {} });

/// The connection an answer goes back to. Only the db service reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnAddress {
    pub core: u32,
    pub handle: u32,
}

message_struct!(ReturnAddress { core, handle });

/// A whisper on its way to another core.
#[derive(Debug, Clone, PartialEq)]
pub struct RelayedWhisper {
    pub target_name: RelayName,
    /// The packet for the client of the addressee, ready to be sent.
    pub packet: Vec<u8>,
}

message_struct!(RelayedWhisper { target_name, packet });

/// What a core asks the db service to pass on.
#[derive(Debug, Clone, PartialEq)]
pub enum RelayRequest {
    /// The handle of the frame is the connection of the sender.
    Whisper { whisper: RelayedWhisper },
    /// A whisper that was delivered to this core did not reach its addressee.
    WhisperRefused { sender: ReturnAddress, target_name: RelayName, refusal: WhisperRefusal },
    /// A line of the party chat for the members on the other cores of the channel. `packet` is ready for the clients.
    PartyChat { leader_id: u32, packet: Vec<u8> },
}

message_enum!(RelayRequest { 1 => Whisper { whisper }, 2 => WhisperRefused { sender, target_name, refusal }, 3 => PartyChat { leader_id, packet } });

/// What the db service passes on to a core.
#[derive(Debug, Clone, PartialEq)]
pub enum RelayDelivery {
    Whisper { sender: ReturnAddress, whisper: RelayedWhisper },
    WhisperRefused { target_name: RelayName, refusal: WhisperRefusal },
    PartyChat { leader_id: u32, packet: Vec<u8> },
    /// A member of a party of the channel is in the game on another core (with its name), or not any more. The original cores
    /// told each other who logs in (`P2PLogin`, `P2PLogout`).
    PartyMemberPresence { player_id: u32, name: Option<String> },
}

message_enum!(RelayDelivery { 1 => Whisper { sender, whisper }, 2 => WhisperRefused { target_name, refusal }, 3 => PartyChat { leader_id, packet }, 4 => PartyMemberPresence { player_id, name } });

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/core_relay.rs"]
mod tests;
