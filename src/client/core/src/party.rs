//! Parties (`CG_PARTY_*`, `GC_PARTY_*`; `CPythonNetworkStream::RecvParty...` and `SendParty...Packet`): what the server says
//! about the played character's party and what it can be asked for.
//!
//! A member is named by its player number (`pid`), which it keeps while it is out of the game or on another core; only a
//! member on the character's own core has a `vid` besides ([`PartyNotice::MemberLinked`]). The rules are the server's
//! (`game/src/party.rs`): what a player asks for shows only once the server says so.

use hyunasf_protocol::generated::client_to_game::{PartyInvite as ClientPartyInvite, PartyInviteAnswer, PartyParameter as ClientPartyParameter, PartyRemove as ClientPartyRemove, PartySetState, PartyUseSkill};
use hyunasf_protocol::generated::constants::PARTY_SKILL_WARP;
use hyunasf_protocol::generated::game_to_client::{PartyAdd, PartyInvite, PartyLink, PartyParameter, PartyRemove, PartyUnlink, PartyUpdate};
use hyunasf_protocol::generated::headers::{client_to_game, game_to_client};
use hyunasf_protocol::wire::{WireCodec, WireError};

/// The health of a member the character's core knows nothing about (`percent_hp`).
const HEALTH_UNKNOWN: u8 = 255;

/// What a member does for its party (`EPartyRole`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum PartyRole {
    #[default]
    Normal = 0,
    Leader = 1,
    Attacker = 2,
    Tanker = 3,
    Buffer = 4,
    SkillMaster = 5,
    /// The old client's script calls it `BERSERKER`.
    Haste = 6,
    Defender = 7,
}

impl PartyRole {
    pub const ALL: [Self; 8] = [Self::Normal, Self::Leader, Self::Attacker, Self::Tanker, Self::Buffer, Self::SkillMaster, Self::Haste, Self::Defender];

    /// A number no role has is a member like any other.
    fn from_number(number: u8) -> Self {
        Self::ALL.get(usize::from(number)).copied().unwrap_or_default()
    }
}

/// How the party shares the experience of a kill (`PARTY_EXP_DISTRIBUTION_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ExperienceSharing {
    /// The higher a member's level, the more it gets.
    #[default]
    ByLevel = 0,
    Equally = 1,
}

/// What a member has of being near its leader (`affects`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PartyBonuses {
    /// Percent.
    pub experience: i16,
    pub attack: i16,
    pub hit_points: i16,
    /// Seconds a support skill lasts longer.
    pub support_seconds: i16,
    pub spell_points: i16,
    pub attack_speed: i16,
    pub defense: i16,
}

/// How a member is right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemberState {
    pub role: PartyRole,
    /// Of a hundred; `None` while the member is not on the character's core.
    pub health_percent: Option<u8>,
    pub bonuses: PartyBonuses,
    /// Game world position in centimetres; the origin while the member is not on the character's core.
    pub x: i32,
    pub y: i32,
}

/// One thing the server says about parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyNotice {
    /// The player `leader_vid` asks the character into its party. The server forgets the invitation after ten seconds.
    Invited { leader_vid: u32 },
    /// Somebody belongs to the party, the character itself too. Told again when the name changes: it is empty while the
    /// member is out of the game.
    MemberAdded { player_id: u32, name: String },
    MemberChanged { player_id: u32, state: MemberState },
    /// Somebody left. The character's own number says that it is in no party any more.
    MemberRemoved { player_id: u32 },
    /// The member is on the character's core, as this actor.
    MemberLinked { player_id: u32, vid: u32 },
    MemberUnlinked { player_id: u32 },
    SharingChanged(ExperienceSharing),
}

impl PartyNotice {
    /// Decodes a complete packet with the header `header`; `None` when it is not about parties.
    pub(crate) fn decode(header: u8, bytes: &[u8]) -> Result<Option<Self>, WireError> {
        let mut input = bytes;
        Ok(Some(match header {
            game_to_client::PARTY_INVITE => Self::Invited { leader_vid: PartyInvite::decode(&mut input)?.leader_vid },
            game_to_client::PARTY_ADD => {
                let added = PartyAdd::decode(&mut input)?;
                Self::MemberAdded { player_id: added.pid, name: added.name.to_text_lossy() }
            }
            game_to_client::PARTY_UPDATE => {
                let update = PartyUpdate::decode(&mut input)?;
                let [experience, attack, hit_points, support_seconds, spell_points, attack_speed, defense] = update.affects;
                let state = MemberState {
                    role: PartyRole::from_number(update.role),
                    health_percent: (update.percent_hp != HEALTH_UNKNOWN).then_some(update.percent_hp.min(100)),
                    bonuses: PartyBonuses { experience, attack, hit_points, support_seconds, spell_points, attack_speed, defense },
                    x: update.x,
                    y: update.y,
                };
                Self::MemberChanged { player_id: update.pid, state }
            }
            game_to_client::PARTY_REMOVE => Self::MemberRemoved { player_id: PartyRemove::decode(&mut input)?.pid },
            game_to_client::PARTY_LINK => {
                let link = PartyLink::decode(&mut input)?;
                Self::MemberLinked { player_id: link.pid, vid: link.vid }
            }
            game_to_client::PARTY_UNLINK => Self::MemberUnlinked { player_id: PartyUnlink::decode(&mut input)?.pid },
            game_to_client::PARTY_PARAMETER => {
                let is_equal = PartyParameter::decode(&mut input)?.distribute_mode == ExperienceSharing::Equally as u8;
                Self::SharingChanged(if is_equal { ExperienceSharing::Equally } else { ExperienceSharing::ByLevel })
            }
            _ => return Ok(None),
        }))
    }
}

/// What the player asks of the server about its party.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyRequest {
    /// Ask the player `vid` into the party; the first invitation that is accepted founds one.
    Invite { vid: u32 },
    AnswerInvitation { leader_vid: u32, is_accepted: bool },
    /// The own number: leave (a leader who leaves ends the party). Another one's: the leader puts that member out.
    Remove { player_id: u32 },
    /// The leader gives a member that has no role this one.
    GiveRole { player_id: u32, role: PartyRole },
    /// The leader takes the member's role `role` back.
    TakeRole { player_id: u32, role: PartyRole },
    /// The leader calls the member `vid` to its side.
    CallMember { vid: u32 },
    ShareExperience(ExperienceSharing),
}

impl PartyRequest {
    pub(crate) fn to_wire_bytes(self) -> Vec<u8> {
        let set_role = |player_id: u32, role: PartyRole, flag: u8| PartySetState { header: client_to_game::PARTY_SET_STATE, pid: player_id, role: role as u8, flag }.to_wire_bytes();
        match self {
            Self::Invite { vid } => ClientPartyInvite { header: client_to_game::PARTY_INVITE, vid }.to_wire_bytes(),
            Self::AnswerInvitation { leader_vid, is_accepted } => PartyInviteAnswer { header: client_to_game::PARTY_INVITE_ANSWER, leader_vid, accept: u8::from(is_accepted) }.to_wire_bytes(),
            Self::Remove { player_id } => ClientPartyRemove { header: client_to_game::PARTY_REMOVE, pid: player_id }.to_wire_bytes(),
            Self::GiveRole { player_id, role } => set_role(player_id, role, 1),
            Self::TakeRole { player_id, role } => set_role(player_id, role, 0),
            Self::CallMember { vid } => PartyUseSkill { header: client_to_game::PARTY_USE_SKILL, skill_index: PARTY_SKILL_WARP as u8, vid }.to_wire_bytes(),
            Self::ShareExperience(sharing) => ClientPartyParameter { header: client_to_game::PARTY_PARAMETER, distribute_mode: sharing as u8 }.to_wire_bytes(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/party.rs"]
mod tests;
