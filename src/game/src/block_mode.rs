//! What a player does not want to be asked or told by others (original `EBlockAction`, `CHARACTER::SetBlockMode`):
//! trades, party and guild invitations, whispers, friend requests.
//!
//! The choice is kept in the quest flags `game_option.block_*`, where the original wrote it too.

use crate::quest::player_quests::PlayerQuests;

/// A set of refusals; the numbers are those of the client's options window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockMode(pub u8);

impl BlockMode {
    pub const EXCHANGE: Self = Self(1 << 0);
    pub const PARTY_INVITE: Self = Self(1 << 1);
    pub const GUILD_INVITE: Self = Self(1 << 2);
    pub const WHISPER: Self = Self(1 << 3);
    pub const MESSENGER_INVITE: Self = Self(1 << 4);
    pub const PARTY_REQUEST: Self = Self(1 << 5);

    const QUEST_FLAGS: [(Self, &str); 6] = [
        (Self::EXCHANGE, "game_option.block_exchange"),
        (Self::PARTY_INVITE, "game_option.block_party_invite"),
        (Self::GUILD_INVITE, "game_option.block_guild_invite"),
        (Self::WHISPER, "game_option.block_whisper"),
        (Self::MESSENGER_INVITE, "game_option.block_messenger_invite"),
        (Self::PARTY_REQUEST, "game_option.block_party_request"),
    ];

    /// Whether everything in `other` is refused.
    pub fn blocks(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The stored choice. The original left reading it back to the quest `game_option`, which is not among the compiled quests:
    /// there the choice was forgotten with every login. Here it lasts.
    pub fn stored_in(quests: &PlayerQuests) -> Self {
        Self(Self::QUEST_FLAGS.iter().filter(|(_, flag)| quests.flag(flag) != 0).fold(0, |bits, (block, _)| bits | block.0))
    }

    pub fn store_in(self, quests: &mut PlayerQuests) {
        for (block, flag) in Self::QUEST_FLAGS {
            quests.set_flag(flag, i32::from(self.blocks(block)));
        }
    }

    /// The command that shows the choice in the client's options window.
    pub fn client_command(self) -> String {
        format!("setblockmode {}", self.0)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/block_mode.rs"]
mod tests;
