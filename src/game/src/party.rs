//! Parties (original `party.cpp`: `CParty`, `CPartyManager`, and the invitations of `char.cpp`).
//!
//! The [`PartyRegistry`] knows every party of the channel. A party is named by the character id of its leader. Members
//! may be on different cores: the db service passes every change on to the other cores of the channel (`GD_PARTY_*`,
//! `DG_PARTY_*`), and a member who leaves the game stays in the party until it is taken out.
//!
//! Nothing here sends anything. Every change answers with a [`PartyOutcome`]: packets for players of this core, frames
//! for the db service and the players whose own connection has something to do ([`crate::party_link`] carries it out).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use hyunasf_protocol::generated::common_packets::{PartyAdd as DbPartyAdd, PartyCreate, PartyDelete, PartyRemove as DbPartyRemove, PartySetMemberLevel, PartyStateChange};
use hyunasf_protocol::generated::game_to_client::{PartyAdd, PartyInvite, PartyLink, PartyParameter, PartyRemove, PartyUnlink, PartyUpdate};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_client, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec, WireError};

use crate::block_mode::BlockMode;
use crate::chat;
use crate::emotions::approximate_distance;
use crate::point_types::{POINT_ATT_SPEED, POINT_DEF_GRADE_BONUS, POINT_MAX_HP, POINT_MAX_SP};
use crate::skill_casting::skill_power;
use crate::world::Delivery;

/// Original `PARTY_MAX_MEMBER`.
pub const MAXIMUM_MEMBERS: usize = 8;
/// Members closer to the leader than this work together (original `PARTY_DEFAULT_RANGE`).
pub const NEAR_DISTANCE: i32 = 5000;
/// A member this close to a dead monster may own what it drops (original `GetNextOwnership`).
const LOOT_DISTANCE: i32 = 3000;
/// Members farther away than this do not see each other well, so the client is told where they are (original
/// `UpdatePosition`).
const POSITION_REPORT_DISTANCE: i32 = 3000;
/// Leader and guest may be this many levels apart (original `__party_can_join_by_level`).
const MAXIMUM_LEVEL_DIFFERENCE: u8 = 30;
/// An invitation or a request waits this long for an answer.
pub const ANSWER_TIME_MS: u32 = 10_000;
/// How often a party looks who is near its leader (original `party_update_event`).
const UPDATE_INTERVAL_MS: u32 = 3_000;
/// A party this old gives a little more experience (original `PARTY_ENOUGH_MINUTE_FOR_EXP_BONUS`: 60 minutes).
const LONG_TIME_MS: u32 = 60 * 60 * 1000;
const LONG_TIME_EXPERIENCE_BONUS: i32 = 5;
/// Experience bonus (percent) by the number of members near the leader (original
/// `CHN_aiPartyBonusExpPercentByMemberCount`).
const EXPERIENCE_BONUS_BY_MEMBERS: [i32; MAXIMUM_MEMBERS + 1] = [0, 0, 12, 18, 26, 40, 53, 70, 100];
/// What a unique item of the leader adds to it.
const EXPERIENCE_BONUS_OF_ITEM: i32 = 30;
/// The unique items with that bonus (original `UNIQUE_ITEM_PARTY_BONUS_EXP`, `..._MALL`, `..._GIFT`).
pub const EXPERIENCE_ITEM_VNUMS: [u32; 3] = [70003, 71012, 76011];
/// Original `SKILL_LEADERSHIP`.
pub const SKILL_LEADERSHIP: u32 = 121;
/// From this leadership level on the leader may call members to its side (original `CanSummon`).
const SUMMON_LEADERSHIP: u8 = 20;
/// The health the client shows for a member who is not on its core.
const HEALTH_UNKNOWN: u8 = 255;

/// The weight of a level when the experience is shared by level (original `party_exp_distribute_table`).
const EXPERIENCE_WEIGHTS: [u32; 121] = [
    0, 10, 10, 10, 10, 15, 15, 20, 25, 30, 40, 50, 60, 80, 100, 120, 140, 160, 184, 210, 240, 270, 300, 330, 360, 390, 420, 450, 480, 510, 550, 600, 640, 700, 760, 820, 880, 940, 1000, 1100, 1180, 1260, 1320, 1380, 1440, 1500,
    1560, 1620, 1680, 1740, 1800, 1860, 1920, 2000, 2100, 2200, 2300, 2450, 2600, 2750, 2900, 3050, 3200, 3350, 3500, 3650, 3800, 3950, 4100, 4250, 4400, 4600, 4800, 5000, 5200, 5400, 5600, 5800, 6000, 6200, 6400, 6600, 6900,
    7100, 7300, 7600, 7800, 8000, 8300, 8500, 8800, 9000, 9000, 9000, 9000, 9000, 9000, 9000, 9000, 9000, 9000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 10000, 12000, 12000, 12000, 12000, 12000, 12000,
    12000, 12000, 12000, 12000,
];
/// The weight of a level outside that table (original `__GetPartyExpNP`).
const EXPERIENCE_WEIGHT_BEYOND_TABLE: u32 = 14_000;

const NOT_LEADER_LINE: &str = "[LS;832]";
const OTHER_EMPIRE_LINE: &str = "[LS;821]";
const LEVEL_DIFFERENCE_LINE: &str = "[LS;824]";
const PARTY_FULL_LINE: &str = "[LS;828]";
const PARTY_FULL_FOR_GUEST_LINE: &str = "[LS;831]";
const INVITER_GONE_LINE: &str = "[LS;668]";
const GUEST_JOINED_ALREADY_LINE: &str = "[LS;837]";
const ASKER_HAS_PARTY_LINE: &str = "[LS;549]";
const LEADER_GONE_LINE: &str = "[LS;820]";
const PARTY_GONE_LINE: &str = "[LS;830]";
const DISBANDED_LINE: &str = "[LS;922]";
const EXPELLED_LINE: &str = "[LS;675]";
const LEFT_LINE: &str = "[LS;532]";
const MAY_NOT_EXPEL_LINE: &str = "[LS;677]";
const MAY_NOT_CHANGE_LINE: &str = "[LS;671]";
const NOT_MEMBER_LINE: &str = "[LS;672]";
const LONG_TIME_LINE: &str = "[LS;926]";
const MAY_NOT_SUMMON_LINE: &str = "[LS;684]";
const SUMMONED_IS_AWAY_LINE: &str = "[LS;685]";
const LEADERSHIP_TOO_LOW_LINE: &str = "[LS;923]";
/// Party chat without a party.
pub const NO_PARTY_LINE: &str = "[LS;655]";
/// The command that tells the client of an asker that nothing came of its request.
const REQUEST_DENIED_COMMAND: &str = "PartyRequestDenied";

/// A name as the client has it (windows-1254 bytes).
pub type PlayerName = FixedCString<25>;

/// What a member does for the party (original `EPartyRole`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Role {
    #[default]
    Normal = 0,
    Leader = 1,
    Attacker = 2,
    Tanker = 3,
    Buffer = 4,
    SkillMaster = 5,
    Haste = 6,
    Defender = 7,
}

impl Role {
    const ALL: [Self; 8] = [Self::Normal, Self::Leader, Self::Attacker, Self::Tanker, Self::Buffer, Self::SkillMaster, Self::Haste, Self::Defender];

    pub fn from_wire(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    /// How many members may have the role under a leader with this leadership (original `m_anMaxRole`).
    fn limit(self, leadership: u8) -> usize {
        let from = |level: u8| usize::from(leadership >= level);
        match self {
            Self::Normal | Self::Leader => 0,
            Self::Attacker => from(10) + from(40),
            Self::Haste | Self::Tanker => from(20),
            Self::Buffer => from(25),
            Self::SkillMaster => from(35),
            Self::Defender => from(40),
        }
    }
}

/// What the roles add to a member near its leader (original `POINT_PARTY_*_BONUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RoleBonuses {
    pub attack: i32,
    pub hit_points: i32,
    /// Seconds a support skill of the member lasts longer.
    pub support_seconds: i32,
    pub spell_points: i32,
    pub attack_speed: i32,
    pub defense: i32,
}

impl RoleBonuses {
    /// Original `ComputeRolePoint`. The power of the leadership counts only for members with a skill group.
    fn of(role: Role, leadership: u8, has_skill_group: bool) -> Self {
        // Single precision, as in the original: the products are cut off to whole numbers.
        let power = skill_power(leadership, has_skill_group) as f32 / 100.0;
        let bonus = |base: f32, by_power: f32| (base + by_power * power) as i32;
        match role {
            Role::Normal | Role::Leader => Self::default(),
            Role::Attacker => Self { attack: bonus(10.0, 60.0), ..Self::default() },
            Role::Tanker => Self { hit_points: bonus(50.0, 1450.0), ..Self::default() },
            Role::Buffer => Self { support_seconds: bonus(5.0, 45.0), ..Self::default() },
            Role::SkillMaster => Self { spell_points: bonus(25.0, 600.0), ..Self::default() },
            Role::Haste => Self { attack_speed: bonus(1.0, 5.0), ..Self::default() },
            Role::Defender => Self { defense: bonus(5.0, 30.0), ..Self::default() },
        }
    }

    /// The points of the character these bonuses are part of, and by how much.
    pub fn by_point(self) -> [(usize, i32); 4] {
        [(POINT_MAX_HP, self.hit_points), (POINT_MAX_SP, self.spell_points), (POINT_ATT_SPEED, self.attack_speed), (POINT_DEF_GRADE_BONUS, self.defense)]
    }
}

/// How the experience of a kill is shared (original `PARTY_EXP_DISTRIBUTION_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExperienceMode {
    #[default]
    ByLevel,
    Equally,
}

impl ExperienceMode {
    pub fn from_wire(value: u8) -> Option<Self> {
        [Self::ByLevel, Self::Equally].get(usize::from(value)).copied()
    }
}

/// A player of this core as the world knows it ([`crate::world::World::party_candidate`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Candidate {
    pub vid: u32,
    pub player_id: u32,
    pub name: PlayerName,
    pub empire: u8,
    pub level: u8,
    pub has_skill_group: bool,
    pub block_mode: BlockMode,
    pub hit_points_percent: u8,
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
}

impl Candidate {
    fn distance_to(&self, map_index: i32, x: i32, y: i32) -> Option<i32> {
        (self.map_index == map_index).then(|| approximate_distance(self.x - x, self.y - y))
    }

    fn is_within(&self, distance: i32, other: &Self) -> bool {
        self.distance_to(other.map_index, other.x, other.y).is_some_and(|apart| apart < distance)
    }
}

/// What the leader itself brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Leadership {
    /// The level of the leadership skill.
    pub level: u8,
    /// It wears an item that gives the party experience.
    pub has_experience_item: bool,
}

/// What follows a change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartyOutcome {
    pub deliveries: Vec<Delivery>,
    /// Frames for the db service: header and payload.
    pub frames: Vec<(u8, Vec<u8>)>,
    /// Players (by VID) who are in a party now, or not any more, or whose bonuses changed.
    pub affected: Vec<u32>,
}

impl PartyOutcome {
    fn send(&mut self, vid: u32, packet: Vec<u8>) {
        self.deliveries.push(Delivery { vid, packet });
    }

    fn line(&mut self, vid: u32, line: &str) {
        self.send(vid, chat::chat_packet(chat::CHAT_TYPE_INFO, 0, 0, line));
    }

    /// A line with a name in it.
    fn line_about(&mut self, vid: u32, number: u32, name: &PlayerName) {
        let line = [format!("[LS;{number};").as_bytes(), name.as_bytes(), b"]"].concat();
        self.send(vid, chat::chat_packet_bytes(chat::CHAT_TYPE_INFO, 0, 0, &line));
    }

    fn command(&mut self, vid: u32, command: &str) {
        self.send(vid, chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, command));
    }

    fn tell_db(&mut self, header: u8, packet: &impl WireCodec) {
        self.frames.push((header, packet.to_wire_bytes()));
    }

    fn affects(&mut self, vid: u32) {
        if !self.affected.contains(&vid) {
            self.affected.push(vid);
        }
    }
}

/// Why nobody joins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JoinRefusal {
    OtherEmpire,
    LevelDifference,
    AlreadyInParty,
    PartyFull,
}

/// A member who plays on this core.
#[derive(Debug, Clone)]
struct Present {
    player: Candidate,
    is_near: bool,
    bonuses: RoleBonuses,
}

#[derive(Debug, Clone, Default)]
struct Member {
    role: Role,
    level: u8,
    present: Option<Present>,
    /// The name of a member who is in the game on another core.
    name_elsewhere: Option<PlayerName>,
}

impl Member {
    fn name(&self) -> Option<PlayerName> {
        self.present.as_ref().map(|present| present.player.name).or(self.name_elsewhere)
    }
}

#[derive(Debug, Clone, Default)]
struct Party {
    members: BTreeMap<u32, Member>,
    experience_mode: ExperienceMode,
    founded_at_ms: u32,
    updated_at_ms: u32,
    is_long_lasting: bool,
    leadership: Leadership,
    near_count: usize,
    experience_bonus: i32,
    /// Who owns the next item a monster drops, or whoever comes after it.
    next_owner: u32,
    /// What quest scripts keep with the party (`party.setf`). As in the original only this core knows it.
    quest_flags: BTreeMap<String, i32>,
}

impl Party {
    fn present(&self) -> impl Iterator<Item = (u32, &Present)> {
        self.members.iter().filter_map(|(player_id, member)| Some((*player_id, member.present.as_ref()?)))
    }

    fn vids(&self) -> Vec<u32> {
        self.present().map(|(_, present)| present.player.vid).collect()
    }

    fn send_to_all(&self, outcome: &mut PartyOutcome, packet: &impl WireCodec) {
        for vid in self.vids() {
            outcome.send(vid, packet.to_wire_bytes());
        }
    }

    /// Original `BuildUpdatePartyPacket` and `SendPartyInfoOneToAll`: how a member is.
    fn state_of(&self, leader_id: u32, player_id: u32) -> Option<PartyUpdate> {
        let member = self.members.get(&player_id)?;
        let unknown = PartyUpdate { header: game_to_client::PARTY_UPDATE, pid: player_id, role: member.role as u8, percent_hp: HEALTH_UNKNOWN, ..PartyUpdate::default() };
        let Some(present) = &member.present else { return Some(unknown) };
        let leader = self.members.get(&leader_id).and_then(|leader| leader.present.as_ref());
        let affects = if leader.is_some_and(|leader| present.player.is_within(NEAR_DISTANCE, &leader.player)) {
            let RoleBonuses { attack, hit_points, support_seconds, spell_points, attack_speed, defense } = present.bonuses;
            // The largest is 1862, far below the limit of the packet.
            [self.experience_bonus, attack, hit_points, support_seconds, spell_points, attack_speed, defense].map(|bonus| bonus as i16)
        } else {
            [0; 7]
        };
        Some(PartyUpdate { percent_hp: present.player.hit_points_percent, affects, x: present.player.x, y: present.player.y, ..unknown })
    }

    fn show_to_all(&self, outcome: &mut PartyOutcome, leader_id: u32, player_id: u32) {
        if let Some(state) = self.state_of(leader_id, player_id) {
            self.send_to_all(outcome, &state);
        }
    }

    fn total_experience_bonus(&self) -> i32 {
        if self.near_count <= 1 {
            return 0;
        }
        self.experience_bonus + if self.is_long_lasting { LONG_TIME_EXPERIENCE_BONUS } else { 0 }
    }

    /// Original `Update`: who is near the leader, and what the members get from it. Everybody is shown anew when
    /// something changed for the whole party, otherwise only those near the leader.
    fn update(&mut self, outcome: &mut PartyOutcome, leader_id: u32, now_ms: u32) {
        self.updated_at_ms = now_ms;
        let leader = self.members.get(&leader_id).and_then(|leader| leader.present.as_ref()).map(|present| present.player.clone());
        let is_near = |player: &Candidate| leader.as_ref().is_some_and(|leader| player.is_within(NEAR_DISTANCE, leader));
        let near_count = self.present().filter(|(_, present)| is_near(&present.player)).count();
        // The leader alone is no party.
        let near_count = if near_count <= 1 { 0 } else { near_count };
        let experience_bonus = if near_count == 0 { 0 } else { EXPERIENCE_BONUS_BY_MEMBERS[near_count.min(MAXIMUM_MEMBERS)] + if self.leadership.has_experience_item { EXPERIENCE_BONUS_OF_ITEM } else { 0 } };
        let mut shows_all = (near_count, experience_bonus) != (self.near_count, self.experience_bonus);
        (self.near_count, self.experience_bonus) = (near_count, experience_bonus);
        if leader.is_some() && !self.is_long_lasting && now_ms.wrapping_sub(self.founded_at_ms) > LONG_TIME_MS {
            self.is_long_lasting = true;
            shows_all = true;
            self.vids().into_iter().for_each(|vid| outcome.line(vid, LONG_TIME_LINE));
        }
        let leadership = self.leadership.level;
        for member in self.members.values_mut() {
            let Some(present) = &mut member.present else { continue };
            present.is_near = near_count > 0 && is_near(&present.player);
            let bonuses = if present.is_near { RoleBonuses::of(member.role, leadership, present.player.has_skill_group) } else { RoleBonuses::default() };
            if bonuses != present.bonuses {
                present.bonuses = bonuses;
                outcome.affects(present.player.vid);
            }
        }
        let shown: Vec<u32> = self.present().filter(|(_, present)| shows_all || present.is_near).map(|(player_id, _)| player_id).collect();
        for player_id in shown {
            self.show_to_all(outcome, leader_id, player_id);
        }
    }
}

/// An invitation or a request that waits for its answer.
#[derive(Debug, Clone)]
struct Pending {
    asked_at_ms: u32,
    /// The connection of who gets the answer.
    asker_vid: u32,
}

impl Pending {
    fn is_over(&self, now_ms: u32) -> bool {
        now_ms.wrapping_sub(self.asked_at_ms) >= ANSWER_TIME_MS
    }
}

/// The parties of the channel. A lock around it is held for short stretches only.
#[derive(Default)]
pub struct PartyRegistry {
    /// By the character id of the leader.
    parties: BTreeMap<u32, Party>,
    /// The leader of everybody who is in a party.
    leader_of: BTreeMap<u32, u32>,
    /// Who invited whom (character ids), with the name of the guest.
    invitations: BTreeMap<(u32, u32), (Pending, u32, PlayerName)>,
    /// Who asks which leader (guest id, leader id).
    requests: BTreeMap<u32, (Pending, u32)>,
}

fn invalid_levels(leader: &Candidate, guest: &Candidate) -> bool {
    leader.level.abs_diff(guest.level) > MAXIMUM_LEVEL_DIFFERENCE
}

impl PartyRegistry {
    pub fn is_member(&self, player_id: u32) -> bool {
        self.leader_of.contains_key(&player_id)
    }

    /// The character id of the leader of this member's party.
    pub fn leader_of(&self, player_id: u32) -> Option<u32> {
        self.leader_of.get(&player_id).copied()
    }

    /// Whose quests hear of what this player kills (original `CQuestManager::Kill`): the leader's, or its own without a party.
    /// `None` when the leader is not on this core.
    pub fn kill_witness(&self, player_id: u32, vid: u32) -> Option<u32> {
        let Some(leader_id) = self.leader_of(player_id) else { return Some(vid) };
        Some(self.party_of(player_id)?.members.get(&leader_id)?.present.as_ref()?.player.vid)
    }

    /// The character ids of the members on a map of this core (original `ForEachOnMapMember`).
    pub fn members_on_map(&self, player_id: u32, map_index: i32) -> Vec<u32> {
        self.party_of(player_id).map(|party| party.present().filter(|(_, present)| present.player.map_index == map_index).map(|(member_id, _)| member_id).collect()).unwrap_or_default()
    }

    /// How many members are near the leader, the leader too (original `GetNearMemberCount`); 0 without a party.
    pub fn near_count_of(&self, player_id: u32) -> usize {
        self.party_of(player_id).map_or(0, |party| party.near_count)
    }

    /// The lowest and the highest level in the party (original `GetMemberMinLevel`, `GetMemberMaxLevel`). A member whose
    /// level this core has not heard yet does not count.
    pub fn level_range_of(&self, player_id: u32) -> Option<(u8, u8)> {
        let levels = || self.party_of(player_id).into_iter().flat_map(|party| party.members.values()).map(|member| member.level).filter(|level| *level > 0);
        Some((levels().min()?, levels().max()?))
    }

    /// What a quest script kept with the party under this name; 0 for nothing.
    pub fn quest_flag(&self, player_id: u32, name: &str) -> i32 {
        self.party_of(player_id).and_then(|party| party.quest_flags.get(name)).copied().unwrap_or(0)
    }

    /// Without a party nothing is kept.
    pub fn set_quest_flag(&mut self, player_id: u32, name: String, value: i32) {
        if let Some(party) = self.leader_of(player_id).and_then(|leader_id| self.parties.get_mut(&leader_id)) {
            party.quest_flags.insert(name, value);
        }
    }

    /// What its role gives the member now; `None` for a character without a party.
    pub fn bonuses_of(&self, player_id: u32) -> Option<RoleBonuses> {
        let member = self.party_of(player_id)?.members.get(&player_id)?;
        Some(member.present.as_ref().map(|present| present.bonuses).unwrap_or_default())
    }

    fn party_of(&self, player_id: u32) -> Option<&Party> {
        self.parties.get(self.leader_of.get(&player_id)?)
    }

    fn leads_nobody_else(&self, player_id: u32) -> bool {
        self.leader_of(player_id).is_none_or(|leader_id| leader_id == player_id)
    }

    /// Whether the player waits for an answer that may run out of time.
    pub fn waits_for_answer(&self, player_id: u32) -> bool {
        self.requests.contains_key(&player_id) || self.invitations.keys().any(|(inviter_id, _)| *inviter_id == player_id)
    }

    /// Original `IsPartyJoinableMutableCondition`. Dungeons and the observer mode come with their systems.
    fn check_joining(&self, leader: &Candidate, guest: &Candidate) -> Result<(), JoinRefusal> {
        if invalid_levels(leader, guest) {
            Err(JoinRefusal::LevelDifference)
        } else if self.is_member(guest.player_id) {
            Err(JoinRefusal::AlreadyInParty)
        } else if self.party_of(leader.player_id).is_some_and(|party| party.members.len() >= MAXIMUM_MEMBERS) {
            Err(JoinRefusal::PartyFull)
        } else {
            Ok(())
        }
    }

    /// Original `IsPartyJoinableCondition`.
    fn check_joining_and_empire(&self, leader: &Candidate, guest: &Candidate) -> Result<(), JoinRefusal> {
        if leader.empire != guest.empire { Err(JoinRefusal::OtherEmpire) } else { self.check_joining(leader, guest) }
    }

    /// Original `PartyInvite`: the client of the guest asks whether it wants to join. (The original let players invite
    /// themselves into a party of one.)
    pub fn invite(&mut self, inviter: &Candidate, guest: &Candidate, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        if inviter.player_id == guest.player_id {
            return outcome;
        }
        if !self.leads_nobody_else(inviter.player_id) {
            outcome.line(inviter.vid, NOT_LEADER_LINE);
        } else if guest.block_mode.blocks(BlockMode::PARTY_INVITE) {
            outcome.line_about(inviter.vid, 833, &guest.name);
        } else if let Err(refusal) = self.check_joining_and_empire(inviter, guest) {
            match refusal {
                JoinRefusal::OtherEmpire => outcome.line(inviter.vid, OTHER_EMPIRE_LINE),
                JoinRefusal::LevelDifference => outcome.line(inviter.vid, LEVEL_DIFFERENCE_LINE),
                JoinRefusal::AlreadyInParty => outcome.line_about(inviter.vid, 834, &guest.name),
                JoinRefusal::PartyFull => outcome.line(inviter.vid, PARTY_FULL_LINE),
            }
        } else if let Entry::Vacant(place) = self.invitations.entry((inviter.player_id, guest.player_id)) {
            place.insert((Pending { asked_at_ms: now_ms, asker_vid: inviter.vid }, guest.vid, guest.name));
            outcome.send(guest.vid, PartyInvite { header: game_to_client::PARTY_INVITE, leader_vid: inviter.vid }.to_wire_bytes());
        }
        outcome
    }

    /// Original `PartyInviteAnswer`, `PartyInviteAccept`, `PartyInviteDeny`. `inviter`: who the client named, if that player is
    /// still in the game.
    pub fn answer_invitation(&mut self, guest: &Candidate, inviter: Option<&Candidate>, is_accepted: bool, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some(inviter) = inviter else {
            outcome.line(guest.vid, INVITER_GONE_LINE);
            return outcome;
        };
        let Some((pending, ..)) = self.invitations.remove(&(inviter.player_id, guest.player_id)) else { return outcome };
        // Out of time, only nobody has looked yet.
        if !is_accepted || pending.is_over(now_ms) {
            outcome.line_about(inviter.vid, 838, &guest.name);
        } else if !self.leads_nobody_else(inviter.player_id) {
            outcome.line(inviter.vid, NOT_LEADER_LINE);
        } else {
            match self.check_joining(inviter, guest) {
                Ok(()) => self.join(&mut outcome, inviter, guest, now_ms),
                Err(JoinRefusal::PartyFull) => {
                    outcome.line(inviter.vid, PARTY_FULL_LINE);
                    outcome.line(guest.vid, PARTY_FULL_FOR_GUEST_LINE);
                }
                Err(JoinRefusal::AlreadyInParty) => outcome.line(guest.vid, GUEST_JOINED_ALREADY_LINE),
                Err(JoinRefusal::LevelDifference | JoinRefusal::OtherEmpire) => outcome.line(guest.vid, LEVEL_DIFFERENCE_LINE),
            }
        }
        outcome
    }

    /// The leader on this core whom a request to the player `target_id` goes to.
    pub fn leader_vid_for_request(&self, target: &Candidate) -> Option<u32> {
        match self.leader_of(target.player_id) {
            Some(leader_id) => self.parties.get(&leader_id)?.members.get(&leader_id)?.present.as_ref().map(|present| present.player.vid),
            None => Some(target.vid),
        }
    }

    /// Original `RequestToParty` (`/party_request`). `leader`: whoever [`Self::leader_vid_for_request`] named, if it is in the
    /// game on this core.
    pub fn request(&mut self, asker: &Candidate, leader: Option<&Candidate>, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        if self.is_member(asker.player_id) {
            outcome.line(asker.vid, ASKER_HAS_PARTY_LINE);
            return outcome;
        }
        let is_refused = match leader {
            None => {
                outcome.line(asker.vid, LEADER_GONE_LINE);
                true
            }
            Some(leader) if leader.player_id == asker.player_id || self.requests.contains_key(&asker.player_id) || leader.block_mode.blocks(BlockMode::PARTY_REQUEST) => true,
            Some(leader) => match self.check_joining_and_empire(leader, asker) {
                Ok(()) => {
                    self.requests.insert(asker.player_id, (Pending { asked_at_ms: now_ms, asker_vid: asker.vid }, leader.player_id));
                    outcome.command(leader.vid, &format!("PartyRequest {}", asker.vid));
                    outcome.line_about(asker.vid, 829, &leader.name);
                    false
                }
                Err(refusal) => {
                    match refusal {
                        JoinRefusal::OtherEmpire => outcome.line(asker.vid, OTHER_EMPIRE_LINE),
                        JoinRefusal::LevelDifference => outcome.line(asker.vid, LEVEL_DIFFERENCE_LINE),
                        JoinRefusal::PartyFull => outcome.line(asker.vid, PARTY_FULL_LINE),
                        JoinRefusal::AlreadyInParty => {}
                    }
                    true
                }
            },
        };
        if is_refused {
            outcome.command(asker.vid, REQUEST_DENIED_COMMAND);
        }
        outcome
    }

    /// Original `AcceptToParty`, `DenyToParty`: the leader answers a request.
    pub fn answer_request(&mut self, leader: &Candidate, guest: &Candidate, is_accepted: bool, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some((pending, _)) = self.requests.get(&guest.player_id).filter(|(_, leader_id)| *leader_id == leader.player_id).cloned() else { return outcome };
        self.requests.remove(&guest.player_id);
        if !is_accepted || pending.is_over(now_ms) {
            outcome.command(guest.vid, REQUEST_DENIED_COMMAND);
            return outcome;
        }
        // A request goes to somebody without a party too, but only the leader of a party can take somebody in (original).
        if self.leader_of(leader.player_id) != Some(leader.player_id) {
            outcome.line(guest.vid, PARTY_GONE_LINE);
            outcome.command(guest.vid, REQUEST_DENIED_COMMAND);
            return outcome;
        }
        match self.check_joining_and_empire(leader, guest) {
            Ok(()) => {
                self.join(&mut outcome, leader, guest, now_ms);
                return outcome;
            }
            Err(JoinRefusal::OtherEmpire) => {}
            Err(JoinRefusal::LevelDifference) => outcome.line(guest.vid, LEVEL_DIFFERENCE_LINE),
            Err(JoinRefusal::AlreadyInParty) => outcome.line(guest.vid, GUEST_JOINED_ALREADY_LINE),
            Err(JoinRefusal::PartyFull) => {
                outcome.line(leader.vid, PARTY_FULL_LINE);
                outcome.line(guest.vid, PARTY_FULL_FOR_GUEST_LINE);
            }
        }
        outcome.command(guest.vid, REQUEST_DENIED_COMMAND);
        outcome
    }

    /// The guest joins the party of the leader, which comes into being when there is none (original `PartyJoin`,
    /// `CreateParty`).
    fn join(&mut self, outcome: &mut PartyOutcome, leader: &Candidate, guest: &Candidate, now_ms: u32) {
        if self.is_member(leader.player_id) {
            outcome.line_about(leader.vid, 839, &guest.name);
            outcome.line_about(guest.vid, 840, &leader.name);
        } else {
            self.create(leader.player_id, now_ms);
            outcome.tell_db(game_to_db::PARTY_CREATE, &PartyCreate { leader_pid: leader.player_id });
            self.add(leader.player_id, leader.player_id, Role::Leader);
            outcome.tell_db(game_to_db::PARTY_ADD, &DbPartyAdd { leader_pid: leader.player_id, pid: leader.player_id, state: 0 });
            self.link(outcome, leader, now_ms);
        }
        self.add(leader.player_id, guest.player_id, Role::Normal);
        outcome.tell_db(game_to_db::PARTY_ADD, &DbPartyAdd { leader_pid: leader.player_id, pid: guest.player_id, state: 0 });
        self.link(outcome, guest, now_ms);
    }

    fn create(&mut self, leader_id: u32, now_ms: u32) {
        self.parties.entry(leader_id).or_insert_with(|| Party { founded_at_ms: now_ms, updated_at_ms: now_ms, ..Party::default() });
    }

    fn add(&mut self, leader_id: u32, player_id: u32, role: Role) {
        let Some(party) = self.parties.get_mut(&leader_id) else { return };
        let role = if player_id == leader_id { Role::Leader } else { role };
        party.members.entry(player_id).or_insert_with(|| Member { role, ..Member::default() });
        self.leader_of.insert(player_id, leader_id);
    }

    /// A character entered the game on this core: a member is shown to its party and sees it (original `Link`).
    pub fn enter(&mut self, player: &Candidate, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        self.link(&mut outcome, player, now_ms);
        outcome
    }

    fn link(&mut self, outcome: &mut PartyOutcome, player: &Candidate, now_ms: u32) {
        let Some(leader_id) = self.leader_of(player.player_id) else { return };
        let Some(party) = self.parties.get_mut(&leader_id) else { return };
        let Some(member) = party.members.get_mut(&player.player_id) else { return };
        (member.level, member.name_elsewhere) = (player.level, None);
        member.present = Some(Present { player: player.clone(), is_near: false, bonuses: RoleBonuses::default() });
        outcome.affects(player.vid);
        outcome.tell_db(game_to_db::PARTY_SET_MEMBER_LEVEL, &PartySetMemberLevel { leader_pid: leader_id, pid: player.player_id, level: player.level });

        let introduction = |player_id: u32, name: PlayerName| PartyAdd { header: game_to_client::PARTY_ADD, pid: player_id, name };
        let link = |player_id: u32, vid: u32| PartyLink { header: game_to_client::PARTY_LINK, pid: player_id, vid };
        let others: Vec<u32> = party.vids().into_iter().filter(|vid| *vid != player.vid).collect();
        for vid in others {
            outcome.send(vid, introduction(player.player_id, player.name).to_wire_bytes());
            outcome.send(vid, link(player.player_id, player.vid).to_wire_bytes());
            if let Some(state) = party.state_of(leader_id, player.player_id) {
                outcome.send(vid, state.to_wire_bytes());
            }
        }
        // The client can show a member only after it has heard of it.
        for (player_id, member) in &party.members {
            outcome.send(player.vid, introduction(*player_id, member.name().unwrap_or_default()).to_wire_bytes());
        }
        for (player_id, present) in party.present() {
            outcome.send(player.vid, link(player_id, present.player.vid).to_wire_bytes());
        }
        for player_id in party.members.keys() {
            if let Some(state) = party.state_of(leader_id, *player_id) {
                outcome.send(player.vid, state.to_wire_bytes());
            }
        }
        outcome.send(player.vid, PartyParameter { header: game_to_client::PARTY_PARAMETER, distribute_mode: party.experience_mode as u8 }.to_wire_bytes());
        // The next beat of the leader looks who is near.
        party.updated_at_ms = now_ms.wrapping_sub(UPDATE_INTERVAL_MS);
    }

    /// A character left the game or this core; it stays in the party (original `UpdateOfflineState`, `Unlink`). A
    /// connection that is only the old one of a player who has come back already changes nothing.
    pub fn leave_game(&mut self, player_id: u32, vid: u32, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        self.invitations.retain(|(inviter_id, guest_id), (pending, guest_vid, _)| !((*inviter_id == player_id && pending.asker_vid == vid) || (*guest_id == player_id && *guest_vid == vid)));
        self.requests.retain(|_, (pending, _)| pending.asker_vid != vid);
        let Some(leader_id) = self.leader_of(player_id) else { return outcome };
        let Some(party) = self.parties.get_mut(&leader_id) else { return outcome };
        let Some(member) = party.members.get_mut(&player_id).filter(|member| member.present.as_ref().is_some_and(|present| present.player.vid == vid)) else { return outcome };
        member.present = None;
        // It may have arrived on another core before this one let go of it.
        let name = member.name_elsewhere.unwrap_or_default();
        party.send_to_all(&mut outcome, &PartyAdd { header: game_to_client::PARTY_ADD, pid: player_id, name });
        party.send_to_all(&mut outcome, &PartyUnlink { header: game_to_client::PARTY_UNLINK, pid: player_id, vid });
        party.update(&mut outcome, leader_id, now_ms);
        outcome
    }

    /// The db service says that a member is in the game on another core (with its name), or not any more.
    pub fn set_name_elsewhere(&mut self, player_id: u32, name: Option<PlayerName>) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some(leader_id) = self.leader_of(player_id) else { return outcome };
        let Some(party) = self.parties.get_mut(&leader_id) else { return outcome };
        let Some(member) = party.members.get_mut(&player_id) else { return outcome };
        if std::mem::replace(&mut member.name_elsewhere, name) != name && member.present.is_none() {
            party.send_to_all(&mut outcome, &PartyAdd { header: game_to_client::PARTY_ADD, pid: player_id, name: name.unwrap_or_default() });
            party.show_to_all(&mut outcome, leader_id, player_id);
        }
        outcome
    }

    /// Original `PartyRemove` (`/ungroup` names the player itself): a member leaves, the leader takes one out or ends the
    /// party.
    pub fn remove(&mut self, player: &Candidate, removed_id: u32, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some(leader_id) = self.leader_of(player.player_id) else { return outcome };
        let Some(party) = self.parties.get(&leader_id) else { return outcome };
        let is_leader = leader_id == player.player_id;
        if !is_leader && removed_id != player.player_id {
            outcome.line(player.vid, MAY_NOT_EXPEL_LINE);
            return outcome;
        }
        let Some(member) = party.members.get(&removed_id) else { return outcome };
        // One alone is no party.
        if removed_id == leader_id || party.members.len() <= 2 {
            self.delete(&mut outcome, leader_id);
            outcome.tell_db(game_to_db::PARTY_DELETE, &PartyDelete { leader_pid: leader_id });
            return outcome;
        }
        match (&member.present, is_leader) {
            (Some(present), true) => outcome.line(present.player.vid, EXPELLED_LINE),
            _ if !is_leader => outcome.line(player.vid, LEFT_LINE),
            _ => {}
        }
        self.take_out(&mut outcome, leader_id, removed_id, now_ms);
        outcome.tell_db(game_to_db::PARTY_REMOVE, &DbPartyRemove { leader_pid: leader_id, pid: removed_id });
        outcome
    }

    /// Original `Destroy`.
    fn delete(&mut self, outcome: &mut PartyOutcome, leader_id: u32) {
        let Some(party) = self.parties.remove(&leader_id) else { return };
        self.leader_of.retain(|_, leader| *leader != leader_id);
        for (player_id, present) in party.present() {
            outcome.send(present.player.vid, PartyRemove { header: game_to_client::PARTY_REMOVE, pid: player_id }.to_wire_bytes());
            outcome.line(present.player.vid, DISBANDED_LINE);
            outcome.affects(present.player.vid);
        }
    }

    /// Original `P2PQuit`: everybody hears of it, the one who goes too.
    fn take_out(&mut self, outcome: &mut PartyOutcome, leader_id: u32, player_id: u32, now_ms: u32) {
        let Some(party) = self.parties.get_mut(&leader_id) else { return };
        party.send_to_all(outcome, &PartyRemove { header: game_to_client::PARTY_REMOVE, pid: player_id });
        if let Some(present) = party.members.remove(&player_id).and_then(|member| member.present) {
            outcome.affects(present.player.vid);
        }
        self.leader_of.remove(&player_id);
        party.update(outcome, leader_id, now_ms);
    }

    /// Original `PartySetState`. A role is given to a member without one and taken back; how many there may be of it
    /// depends on the leadership.
    pub fn set_role(&mut self, player: &Candidate, leadership: Leadership, member_id: u32, role: u8, is_given: bool, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some(leader_id) = self.leader_of(player.player_id) else { return outcome };
        if leader_id != player.player_id {
            outcome.line(player.vid, MAY_NOT_CHANGE_LINE);
            return outcome;
        }
        let Some(party) = self.parties.get_mut(&leader_id) else { return outcome };
        party.leadership = leadership;
        let Some(role) = Role::from_wire(role).filter(|role| !matches!(role, Role::Normal | Role::Leader)) else { return outcome };
        // Counted anew every time: the original kept a count that the client could lead astray.
        let taken = party.members.values().filter(|member| member.role == role).count();
        let Some(member) = party.members.get_mut(&member_id) else {
            outcome.line(player.vid, NOT_MEMBER_LINE);
            return outcome;
        };
        let new_role = match (is_given, member.role) {
            (true, Role::Normal) if taken < role.limit(leadership.level) => role,
            (false, current) if !matches!(current, Role::Normal | Role::Leader) => Role::Normal,
            _ => return outcome,
        };
        member.role = new_role;
        self.role_changed(&mut outcome, leader_id, member_id, now_ms);
        outcome.tell_db(game_to_db::PARTY_STATE_CHANGE, &PartyStateChange { leader_pid: leader_id, pid: member_id, role: role as u8, flag: u8::from(is_given) });
        outcome
    }

    fn role_changed(&mut self, outcome: &mut PartyOutcome, leader_id: u32, member_id: u32, now_ms: u32) {
        let Some(party) = self.parties.get_mut(&leader_id) else { return };
        party.update(outcome, leader_id, now_ms);
        // Those near the leader were shown just now, with the new role.
        let was_shown = party.members.get(&member_id).and_then(|member| member.present.as_ref()).is_some_and(|present| present.is_near);
        if !was_shown {
            party.show_to_all(outcome, leader_id, member_id);
        }
    }

    /// Original `PartyParameter`: how the experience is shared. As in the original every member may choose; the
    /// other cores do not hear of it.
    pub fn set_experience_mode(&mut self, player_id: u32, mode: ExperienceMode) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        let Some(party) = self.leader_of(player_id).and_then(|leader_id| self.parties.get_mut(&leader_id)) else { return outcome };
        party.experience_mode = mode;
        party.send_to_all(&mut outcome, &PartyParameter { header: game_to_client::PARTY_PARAMETER, distribute_mode: mode as u8 });
        outcome
    }

    /// The beat of a player who is in a party or waits for an answer: its health, its place, and for the leader the
    /// update of the whole party.
    pub fn beat(&mut self, player: &Candidate, leadership: Leadership, reports_positions: bool, now_ms: u32) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        self.expire(&mut outcome, player, now_ms);
        let Some(leader_id) = self.leader_of(player.player_id) else { return outcome };
        let Some(party) = self.parties.get_mut(&leader_id) else { return outcome };
        let Some(member) = party.members.get_mut(&player.player_id) else { return outcome };
        let Some(present) = member.present.as_mut().filter(|present| present.player.vid == player.vid) else { return outcome };
        let before = std::mem::replace(&mut present.player, player.clone());
        if std::mem::replace(&mut member.level, player.level) != player.level {
            outcome.tell_db(game_to_db::PARTY_SET_MEMBER_LEVEL, &PartySetMemberLevel { leader_pid: leader_id, pid: player.player_id, level: player.level });
        }
        if before.hit_points_percent != player.hit_points_percent {
            party.show_to_all(&mut outcome, leader_id, player.player_id);
        }
        if reports_positions {
            for (other_id, other) in party.present() {
                if player.distance_to(other.player.map_index, other.player.x, other.player.y).is_some_and(|distance| distance >= POSITION_REPORT_DISTANCE) {
                    outcome.deliveries.extend(party.state_of(leader_id, other_id).map(|state| Delivery { vid: player.vid, packet: state.to_wire_bytes() }));
                }
            }
        }
        if player.player_id == leader_id {
            party.leadership = leadership;
            if now_ms.wrapping_sub(party.updated_at_ms) >= UPDATE_INTERVAL_MS {
                party.update(&mut outcome, leader_id, now_ms);
            }
        }
        outcome
    }

    /// The player's invitations and its request that nobody answered in time.
    fn expire(&mut self, outcome: &mut PartyOutcome, player: &Candidate, now_ms: u32) {
        self.invitations.retain(|(inviter_id, _), (pending, _, guest_name)| {
            let is_over = *inviter_id == player.player_id && pending.is_over(now_ms);
            if is_over {
                outcome.line_about(player.vid, 838, guest_name);
            }
            !is_over
        });
        if self.requests.get(&player.player_id).is_some_and(|(pending, _)| pending.is_over(now_ms)) {
            self.requests.remove(&player.player_id);
            outcome.command(player.vid, REQUEST_DENIED_COMMAND);
        }
    }

    /// The members on this core get a line of the party chat, the speaker too; `None` when it has no party. The number is
    /// the leader's, under which the other cores know the party.
    pub fn say(&self, player_id: u32, packet: &[u8]) -> Option<(u32, PartyOutcome)> {
        let leader_id = self.leader_of(player_id)?;
        Some((leader_id, self.deliver_to(leader_id, packet)))
    }

    /// The same for a line from another core.
    pub fn deliver_to(&self, leader_id: u32, packet: &[u8]) -> PartyOutcome {
        let vids = self.parties.get(&leader_id).map(Party::vids).unwrap_or_default();
        PartyOutcome { deliveries: vids.into_iter().map(|vid| Delivery { vid, packet: packet.to_vec() }).collect(), ..PartyOutcome::default() }
    }

    /// Whom a skill for the party reaches (original `ForEachNearMember`); empty when nobody is near the leader.
    pub fn near_members_of(&self, player_id: u32) -> Vec<u32> {
        self.party_of(player_id).map(|party| party.present().filter(|(_, present)| present.is_near).map(|(_, present)| present.player.vid).collect()).unwrap_or_default()
    }

    /// Original `PartyUseSkill` with `PARTY_SKILL_WARP`: the leader calls a member. Answers whose connection brings its
    /// character to the leader.
    ///
    /// The original also let a leadership of 12 call members who had just died, but measured the 180 seconds as
    /// milliseconds; nobody could ever use that, so it is left out.
    pub fn summon(&self, player: &Candidate, leadership: Leadership, member_vid: u32) -> Result<u32, PartyOutcome> {
        let refuse = |line: &str| {
            let mut outcome = PartyOutcome::default();
            outcome.line(player.vid, line);
            Err(outcome)
        };
        let Some(party) = self.party_of(player.player_id) else { return Err(PartyOutcome::default()) };
        if self.leader_of(player.player_id) != Some(player.player_id) {
            return refuse(MAY_NOT_SUMMON_LINE);
        }
        if member_vid == player.vid {
            return Err(PartyOutcome::default());
        }
        if !party.present().any(|(_, present)| present.player.vid == member_vid) {
            return refuse(SUMMONED_IS_AWAY_LINE);
        }
        if leadership.level < SUMMON_LEADERSHIP { refuse(LEADERSHIP_TOO_LOW_LINE) } else { Ok(member_vid) }
    }

    /// Who owns the next item of a monster that died at a place: the members near it take turns (original
    /// `GetNextOwnership`). `None` when no member is near, or `player_id` has no party.
    pub fn next_owner(&mut self, player_id: u32, map_index: i32, x: i32, y: i32) -> Option<(u32, PlayerName)> {
        let leader_id = self.leader_of(player_id)?;
        let party = self.parties.get_mut(&leader_id)?;
        let turn = party.next_owner;
        let is_near = |present: &Present| present.player.distance_to(map_index, x, y).is_some_and(|distance| distance < LOOT_DISTANCE);
        let near: Vec<(u32, PlayerName)> = party.present().filter(|(_, present)| is_near(present)).map(|(member_id, present)| (member_id, present.player.name)).collect();
        let owner = near.iter().find(|(member_id, _)| *member_id >= turn).or(near.first()).copied()?;
        party.next_owner = owner.0 + 1;
        Some(owner)
    }

    /// Shares the experience of a kill (original `DistributeExp`, `NPartyExpDistribute`): the damage of the members counts as
    /// one, and what the party gets goes to its members near the monster. `damage` lists (VID, damage); the answer (VID,
    /// experience).
    pub fn share_experience(&self, total: u32, damage: &[(u32, u32)], map_index: i32, x: i32, y: i32) -> Vec<(u32, u32)> {
        let leaders: BTreeMap<u32, u32> = self.parties.iter().flat_map(|(leader_id, party)| party.vids().into_iter().map(|vid| (vid, *leader_id))).collect();
        let mut by_party: BTreeMap<u32, u32> = BTreeMap::new();
        let mut takers = Vec::new();
        for (vid, dealt) in damage {
            match leaders.get(vid) {
                Some(leader_id) => {
                    let sum = by_party.entry(*leader_id).or_default();
                    *sum = sum.saturating_add(*dealt);
                }
                None => takers.push((Taker::Player(*vid), *dealt)),
            }
        }
        takers.extend(by_party.into_iter().map(|(leader_id, dealt)| (Taker::Party(leader_id), dealt)));
        let mut shares = Vec::new();
        for (taker, share) in crate::experience::split_by_damage(total, &takers) {
            match taker {
                Taker::Player(vid) => shares.push((vid, share)),
                Taker::Party(leader_id) => shares.extend(self.parties.get(&leader_id).map(|party| party.divide(leader_id, share, map_index, x, y)).unwrap_or_default()),
            }
        }
        shares
    }

    /// A change on another core of the channel, or what the db service tells a core that has just started (`DG_PARTY_*`).
    /// `None` for a header that is none of them.
    pub fn apply_announcement(&mut self, header: u8, mut payload: &[u8], now_ms: u32) -> Option<Result<PartyOutcome, WireError>> {
        Some(match header {
            db_to_game::PARTY_CREATE => PartyCreate::decode(&mut payload).map(|change| {
                self.create(change.leader_pid, now_ms);
                PartyOutcome::default()
            }),
            db_to_game::PARTY_DELETE => PartyDelete::decode(&mut payload).map(|change| {
                let mut outcome = PartyOutcome::default();
                self.delete(&mut outcome, change.leader_pid);
                outcome
            }),
            db_to_game::PARTY_ADD => DbPartyAdd::decode(&mut payload).map(|change| self.added_elsewhere(&change)),
            db_to_game::PARTY_REMOVE => DbPartyRemove::decode(&mut payload).map(|change| {
                let mut outcome = PartyOutcome::default();
                if self.leader_of(change.pid) == Some(change.leader_pid) {
                    self.take_out(&mut outcome, change.leader_pid, change.pid, now_ms);
                }
                outcome
            }),
            // The core of the leader has checked the limit of the role; this one does not know the leadership.
            db_to_game::PARTY_STATE_CHANGE => PartyStateChange::decode(&mut payload).map(|change| {
                let mut outcome = PartyOutcome::default();
                let role = if change.flag == 0 { Role::Normal } else { Role::from_wire(change.role).unwrap_or_default() };
                let member = self.parties.get_mut(&change.leader_pid).and_then(|party| party.members.get_mut(&change.pid)).filter(|member| member.role != Role::Leader);
                if let Some(member) = member {
                    member.role = role;
                    self.role_changed(&mut outcome, change.leader_pid, change.pid, now_ms);
                }
                outcome
            }),
            db_to_game::PARTY_SET_MEMBER_LEVEL => PartySetMemberLevel::decode(&mut payload).map(|change| {
                // A member who plays here tells its level itself.
                let member = self.parties.get_mut(&change.leader_pid).and_then(|party| party.members.get_mut(&change.pid)).filter(|member| member.present.is_none());
                if let Some(member) = member {
                    member.level = change.level;
                }
                PartyOutcome::default()
            }),
            _ => return None,
        })
    }

    fn added_elsewhere(&mut self, change: &DbPartyAdd) -> PartyOutcome {
        let mut outcome = PartyOutcome::default();
        if self.is_member(change.pid) {
            return outcome;
        }
        self.add(change.leader_pid, change.pid, Role::from_wire(change.state).unwrap_or_default());
        // The name follows when the db service knows that the member is in the game.
        if let Some(party) = self.parties.get(&change.leader_pid) {
            party.send_to_all(&mut outcome, &PartyAdd { header: game_to_client::PARTY_ADD, pid: change.pid, name: PlayerName::default() });
            party.show_to_all(&mut outcome, change.leader_pid, change.pid);
        }
        outcome
    }
}

/// Who takes a share of the experience.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taker {
    Player(u32),
    /// By its leader.
    Party(u32),
}

impl Party {
    /// The share of the party for its members near the monster (original `FPartyDistributor`).
    fn divide(&self, leader_id: u32, share: u32, map_index: i32, x: i32, y: i32) -> Vec<(u32, u32)> {
        let distance_of = |present: &Present| present.player.distance_to(map_index, x, y);
        let is_near_leader = self.members.get(&leader_id).and_then(|leader| leader.present.as_ref()).and_then(distance_of).is_some_and(|distance| distance < NEAR_DISTANCE);
        let bonus = if is_near_leader { self.total_experience_bonus() } else { 0 };
        let share = u64::from(share) * (100 + u64::try_from(bonus).unwrap_or(0)) / 100;
        let takers: Vec<&Present> = self.present().map(|(_, present)| present).filter(|present| distance_of(present).is_some_and(|distance| distance <= NEAR_DISTANCE)).collect();
        let total_weight: u64 = takers.iter().map(|present| u64::from(experience_weight(present.player.level))).sum();
        let part_of = |present: &Present| match self.experience_mode {
            ExperienceMode::ByLevel => share * u64::from(experience_weight(present.player.level)) / total_weight.max(1),
            ExperienceMode::Equally => share / takers.len() as u64,
        };
        takers.iter().map(|present| (present.player.vid, u32::try_from(part_of(present)).unwrap_or(u32::MAX))).collect()
    }
}

/// Original `__GetPartyExpNP`.
fn experience_weight(level: u8) -> u32 {
    EXPERIENCE_WEIGHTS.get(usize::from(level)).copied().filter(|weight| *weight > 0).unwrap_or(EXPERIENCE_WEIGHT_BEYOND_TABLE)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/party.rs"]
mod tests;
