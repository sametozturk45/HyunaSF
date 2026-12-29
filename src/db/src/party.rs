//! Party membership as the db tracks it (original `m_map_pkChannelParty`).
//!
//! Parties live in memory only and are per channel: a party never spans channels. The db keeps them
//! so that a core that registers late (or restarts) can be told about the parties of its channel.

use std::collections::BTreeMap;

use thiserror::Error;

/// What the db remembers about one party member.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartyMember {
    pub role: u8,
    pub level: u8,
}

/// Why a party change was refused; the original only logged these.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PartyError {
    #[error("party of leader {leader} already exists")]
    AlreadyExists { leader: u32 },
    #[error("party of leader {leader} does not exist")]
    UnknownParty { leader: u32 },
    #[error("player {player} is already in the party of leader {leader}")]
    AlreadyMember { leader: u32, player: u32 },
    #[error("player {player} is not in the party of leader {leader}")]
    NotMember { leader: u32, player: u32 },
}

/// Members of one party by player id.
type Members = BTreeMap<u32, PartyMember>;

/// A party as replayed to a registering core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartySnapshot {
    pub leader: u32,
    pub members: Vec<(u32, PartyMember)>,
}

#[derive(Default)]
pub struct PartyRegistry {
    /// Channel -> leader player id -> members.
    channels: BTreeMap<u8, BTreeMap<u32, Members>>,
}

impl PartyRegistry {
    fn party_mut(&mut self, channel: u8, leader: u32) -> Result<&mut Members, PartyError> {
        self.channels.get_mut(&channel).and_then(|parties| parties.get_mut(&leader)).ok_or(PartyError::UnknownParty { leader })
    }

    /// A new, empty party (its leader joins with a separate add).
    pub fn create(&mut self, channel: u8, leader: u32) -> Result<(), PartyError> {
        let parties = self.channels.entry(channel).or_default();
        if parties.contains_key(&leader) {
            return Err(PartyError::AlreadyExists { leader });
        }
        parties.insert(leader, Members::new());
        Ok(())
    }

    pub fn delete(&mut self, channel: u8, leader: u32) -> Result<(), PartyError> {
        self.channels.get_mut(&channel).and_then(|parties| parties.remove(&leader)).map(|_| ()).ok_or(PartyError::UnknownParty { leader })
    }

    pub fn add_member(&mut self, channel: u8, leader: u32, player: u32) -> Result<(), PartyError> {
        let members = self.party_mut(channel, leader)?;
        if members.contains_key(&player) {
            return Err(PartyError::AlreadyMember { leader, player });
        }
        members.insert(player, PartyMember::default());
        Ok(())
    }

    pub fn remove_member(&mut self, channel: u8, leader: u32, player: u32) -> Result<(), PartyError> {
        self.party_mut(channel, leader)?.remove(&player).map(|_| ()).ok_or(PartyError::NotMember { leader, player })
    }

    /// A role is set when `flag` is on and cleared (back to 0) when it is off.
    pub fn change_state(&mut self, channel: u8, leader: u32, player: u32, role: u8, flag: bool) -> Result<(), PartyError> {
        let member = self.party_mut(channel, leader)?.get_mut(&player).ok_or(PartyError::NotMember { leader, player })?;
        member.role = if flag { role } else { 0 };
        Ok(())
    }

    pub fn set_member_level(&mut self, channel: u8, leader: u32, player: u32, level: u8) -> Result<(), PartyError> {
        self.party_mut(channel, leader)?.get_mut(&player).ok_or(PartyError::NotMember { leader, player })?.level = level;
        Ok(())
    }

    /// The channels on which the player is in a party.
    pub fn channels_of(&self, player: u32) -> Vec<u8> {
        self.channels.iter().filter(|(_, parties)| parties.values().any(|members| members.contains_key(&player))).map(|(channel, _)| *channel).collect()
    }

    /// Every party of a channel, leaders and members in id order.
    pub fn snapshot(&self, channel: u8) -> Vec<PartySnapshot> {
        let Some(parties) = self.channels.get(&channel) else { return Vec::new() };
        parties.iter().map(|(leader, members)| PartySnapshot { leader: *leader, members: members.iter().map(|(id, member)| (*id, *member)).collect() }).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/party.rs"]
mod tests;
