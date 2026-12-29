//! The party of the played character as the server has told it, and what the character may do in it: without screens,
//! network and clock.
//!
//! This is what `CPythonPlayer` keeps of a party (`m_PartyMemberMap`, `AppendPartyMember`, `LinkPartyMember`, ...) and the
//! rules of the old client's `uiparty.py` (which orders the leader has for a member) and `uitarget.py` (which of its party
//! buttons the target board shows). Nothing changes here by the player's own wish: a wish is a [`PartyRequest`], and the
//! server's [`PartyNotice`] says what came of it.
//!
//! The game never tells the character its own player number. It is learned as in the old client: it is the number of the
//! member that is linked to the character's own actor.

use glam::Vec2;
use hyunasf_client::party::{ExperienceSharing, MemberState, PartyNotice, PartyRequest, PartyRole};

/// The skill that decides which orders the leader has (`SKILL_LEADERSHIP`, the old client's `SKILL_INDEX_TONGSOL`).
pub const LEADERSHIP_SKILL_VNUM: u32 = 121;
/// From this leadership on the leader can call members to its side. The old client keeps that button switched off; the
/// server allows it from here on.
const CALLING_LEADERSHIP: u8 = 20;
/// How long the server remembers an invitation and a wish to join.
pub const ANSWER_SECONDS: f64 = 10.0;
/// An invitation is accepted only this near to who sent it, in centimetres (`AnswerPartyInvite`).
const FARTHEST_INVITER: f32 = 5000.0;

/// What the chat says when the player accepts an invitation from too far away.
pub const INVITER_TOO_FAR_TEXT: &str = "Gruba katılmak için davet eden oyuncuya yaklaş.";
/// The popup of a player whose wish to join was refused.
pub const REQUEST_DENIED_KEY: &str = "PARTY_REQUEST_DENIED";

/// The roles a leader gives, in the order of their buttons, with the leadership each needs (`__ShowStateButton`) and the
/// one that allows a second member with it (the server's `m_anMaxRole`).
const GIVEN_ROLES: [(PartyRole, u8, Option<u8>); 6] =
    [(PartyRole::Attacker, 10, Some(40)), (PartyRole::Haste, 20, None), (PartyRole::Tanker, 20, None), (PartyRole::Buffer, 25, None), (PartyRole::SkillMaster, 35, None), (PartyRole::Defender, 40, None)];

/// Whether an invitation of somebody who stands at `inviter` can be accepted at `own_position`.
pub fn is_inviter_near(own_position: Vec2, inviter: Vec2) -> bool {
    own_position.distance(inviter) <= FARTHEST_INVITER
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyMember {
    pub player_id: u32,
    /// Empty while the member is out of the game.
    pub name: String,
    /// The member's actor while it is on the character's core.
    pub vid: Option<u32>,
    pub state: MemberState,
}

/// What the leader can have a member do, or do with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberOrder {
    GiveRole(PartyRole),
    /// Take the role back the member has.
    TakeRole,
    /// Call the member to the leader's side.
    Call,
    Expel,
}

/// What the target board offers for the selected player as far as parties go; one thing at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyChoice {
    Invite,
    /// Ask the selected player's party to take the character in.
    AskToJoin,
    /// Leave the party the selected player leads.
    Leave,
    Expel { player_id: u32 },
}

/// The party; without members while the character is in none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Party {
    /// In the order the server told them.
    members: Vec<PartyMember>,
    pub sharing: ExperienceSharing,
    own_player_id: Option<u32>,
}

impl Party {
    /// Takes in what the server said; `own_vid` is the played character's actor. An invitation changes nothing here.
    pub fn apply(&mut self, notice: &PartyNotice, own_vid: Option<u32>) {
        match notice {
            PartyNotice::Invited { .. } => {}
            PartyNotice::MemberAdded { player_id, name } => match self.member_mut(*player_id) {
                // Told again it is the same member under another name; its actor is told anew, too.
                Some(member) => (member.name, member.vid) = (name.clone(), None),
                None => self.members.push(PartyMember { player_id: *player_id, name: name.clone(), vid: None, state: MemberState::default() }),
            },
            PartyNotice::MemberChanged { player_id, state } => {
                if let Some(member) = self.member_mut(*player_id) {
                    member.state = *state;
                }
            }
            // The party is over for the character. It keeps its number for the next one.
            PartyNotice::MemberRemoved { player_id } if self.own_player_id == Some(*player_id) => *self = Self { own_player_id: self.own_player_id, ..Self::default() },
            PartyNotice::MemberRemoved { player_id } => self.members.retain(|member| member.player_id != *player_id),
            PartyNotice::MemberLinked { player_id, vid } => {
                if own_vid == Some(*vid) {
                    self.own_player_id = Some(*player_id);
                }
                if let Some(member) = self.member_mut(*player_id) {
                    member.vid = Some(*vid);
                }
            }
            PartyNotice::MemberUnlinked { player_id } => {
                if let Some(member) = self.member_mut(*player_id) {
                    member.vid = None;
                }
            }
            PartyNotice::SharingChanged(sharing) => self.sharing = *sharing,
        }
    }

    fn member_mut(&mut self, player_id: u32) -> Option<&mut PartyMember> {
        self.members.iter_mut().find(|member| member.player_id == player_id)
    }

    /// Everybody in the party, the played character too.
    pub fn members(&self) -> &[PartyMember] {
        &self.members
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn member(&self, player_id: u32) -> Option<&PartyMember> {
        self.members.iter().find(|member| member.player_id == player_id)
    }

    fn member_of_actor(&self, vid: u32) -> Option<&PartyMember> {
        self.members.iter().find(|member| member.vid == Some(vid))
    }

    /// Whether the actor `vid` is in the party.
    pub fn has_actor(&self, vid: u32) -> bool {
        self.member_of_actor(vid).is_some()
    }

    /// Everybody in the party but the played character.
    pub fn others(&self) -> impl Iterator<Item = &PartyMember> {
        self.members.iter().filter(|member| Some(member.player_id) != self.own_player_id)
    }

    /// The names of the others and where they stand (game world), as far as that is known: `actor_position` tells where an
    /// actor is that the character sees; of the rest the server tells the place every few seconds, while they are on the
    /// character's core.
    pub fn places_of_others(&self, actor_position: impl Fn(u32) -> Option<Vec2>) -> impl Iterator<Item = (&str, Vec2)> {
        self.others().filter_map(move |member| {
            let told_position = member.state.health_percent.map(|_| Vec2::new(member.state.x as f32, member.state.y as f32));
            Some((member.name.as_str(), member.vid.and_then(&actor_position).or(told_position)?))
        })
    }

    /// Whether the played character leads the party.
    pub fn is_led_by_player(&self) -> bool {
        self.own_player_id.and_then(|player_id| self.member(player_id)).is_some_and(|member| member.state.role == PartyRole::Leader)
    }

    /// Whether another member can be given `role` under this leadership.
    fn has_place_for(&self, role: PartyRole, leadership: u8) -> bool {
        let taken = self.members.iter().filter(|member| member.state.role == role).count();
        GIVEN_ROLES.iter().filter(|(given_role, ..)| *given_role == role).any(|(_, first, second)| taken < usize::from(leadership >= *first) + usize::from(second.is_some_and(|second| leadership >= second)))
    }

    /// What the played character can order the member to do, in the order of the buttons: nothing when it does not lead
    /// the party, and nothing for the leader itself. In the place of the role the member has stands taking it back.
    pub fn orders_for(&self, player_id: u32, leadership: u8) -> Vec<MemberOrder> {
        let Some(member) = self.member(player_id).filter(|member| self.is_led_by_player() && member.state.role != PartyRole::Leader) else { return Vec::new() };
        let roles = GIVEN_ROLES.iter().filter(|(_, first, _)| leadership >= *first).map(|(role, ..)| if member.state.role == *role { MemberOrder::TakeRole } else { MemberOrder::GiveRole(*role) });
        let mut orders: Vec<MemberOrder> = roles.collect();
        // A role given under a higher leadership can still be taken back.
        if member.state.role != PartyRole::Normal && !orders.contains(&MemberOrder::TakeRole) {
            orders.push(MemberOrder::TakeRole);
        }
        if leadership >= CALLING_LEADERSHIP && member.vid.is_some() {
            orders.push(MemberOrder::Call);
        }
        orders.push(MemberOrder::Expel);
        orders
    }

    /// Whether the server would follow the order: a role that is taken by as many members as may have it is not given.
    /// (The old client asks anyway, and the member loses the role it had.)
    pub fn can_be_followed(&self, order: MemberOrder, leadership: u8) -> bool {
        match order {
            MemberOrder::GiveRole(role) => self.has_place_for(role, leadership),
            MemberOrder::TakeRole | MemberOrder::Call | MemberOrder::Expel => true,
        }
    }

    /// What has to be asked of the server for the order. A role is given only to a member without one: the one it has is
    /// taken back first.
    pub fn requests_of(&self, player_id: u32, order: MemberOrder, leadership: u8) -> Vec<PartyRequest> {
        let Some(member) = self.member(player_id).filter(|_| self.can_be_followed(order, leadership)) else { return Vec::new() };
        let role = member.state.role;
        let taking_back = (role != PartyRole::Normal).then_some(PartyRequest::TakeRole { player_id, role });
        match order {
            MemberOrder::GiveRole(role) => taking_back.into_iter().chain([PartyRequest::GiveRole { player_id, role }]).collect(),
            MemberOrder::TakeRole => taking_back.into_iter().collect(),
            MemberOrder::Call => member.vid.map(|vid| PartyRequest::CallMember { vid }).into_iter().collect(),
            MemberOrder::Expel => vec![PartyRequest::Remove { player_id }],
        }
    }

    /// Leaves the party; `None` while the character is in none.
    pub fn leaving_request(&self) -> Option<PartyRequest> {
        self.own_player_id.filter(|player_id| self.member(*player_id).is_some()).map(|player_id| PartyRequest::Remove { player_id })
    }

    /// What the target board offers for the other player `vid` (`TargetBoard.RefreshButton`); `is_in_a_party` as
    /// everybody can see it on that player. (The old client offers nothing for players of another empire; this client
    /// does not keep their empires, and the server says why it refuses.)
    pub fn choice_for(&self, vid: u32, is_in_a_party: bool) -> Option<PartyChoice> {
        match self.member_of_actor(vid) {
            Some(member) if member.state.role == PartyRole::Leader => Some(PartyChoice::Leave),
            Some(member) => self.is_led_by_player().then_some(PartyChoice::Expel { player_id: member.player_id }),
            None if !self.is_empty() => self.is_led_by_player().then_some(PartyChoice::Invite),
            None if is_in_a_party => Some(PartyChoice::AskToJoin),
            None => Some(PartyChoice::Invite),
        }
    }
}

/// What the server tells a client about parties with a command line in the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyCommand {
    /// The player `vid` wants to join the party the character leads.
    WishToJoin { vid: u32 },
    /// The character's own wish to join was refused.
    WishDenied,
}

impl PartyCommand {
    /// `None` for a command line about something else.
    pub fn parse(command_line: &str) -> Option<Self> {
        let mut words = command_line.split_whitespace();
        match words.next()? {
            "PartyRequest" => Some(Self::WishToJoin { vid: words.next()?.parse().ok()? }),
            "PartyRequestDenied" => Some(Self::WishDenied),
            _ => None,
        }
    }
}

/// The chat line that asks the party of the player `vid` to take the character in.
pub fn wish_to_join_line(vid: u32) -> String {
    format!("/party_request {vid}")
}

/// The chat line that answers the wish of the player `vid` to join.
pub fn wish_answer_line(vid: u32, is_accepted: bool) -> String {
    format!("/party_request_{} {vid}", if is_accepted { "accept" } else { "deny" })
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/party.rs"]
mod tests;
