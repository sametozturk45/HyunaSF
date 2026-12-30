//! The party of this connection's character (original `CInputMain::Party*`, the invitations of `char.cpp`; the rules are in
//! [`crate::party`]).

use std::time::Duration;

use hyunasf_protocol::generated::client_to_game::{PartyInvite, PartyInviteAnswer, PartyParameter, PartyRemove, PartySetState, PartyUseSkill};
use hyunasf_protocol::generated::tables::SkillTable;

use super::*;
use crate::commands::PartyCommand;
use crate::map_instances::WarpPlace;
use crate::map_regions::MapPlace;
use crate::party::{Candidate, ExperienceMode, NO_PARTY_LINE, PartyOutcome};
use crate::party_link;

/// How often the health of a member is looked at. The original told the party of every change at once.
const BEAT_INTERVAL: Duration = Duration::from_millis(250);
/// Every so many beats, three seconds, the client learns where the members far away are (original `party_position_event`).
const BEATS_PER_POSITION_REPORT: u32 = 12;
/// Original `PARTY_SKILL_WARP`. The other skill, a heal for the party, was switched off in the original.
const PARTY_SKILL_SUMMON: u8 = 2;

/// Runs while the character is in a party or waits for an answer.
pub(super) struct PartyBeat {
    timer: tokio::time::Interval,
    count: u32,
}

/// Waits for the next beat; forever without a timer.
pub(super) async fn next_beat(beat: &mut Option<PartyBeat>) {
    match beat {
        Some(beat) => {
            beat.timer.tick().await;
        }
        None => std::future::pending().await,
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    fn own_candidate(&self) -> Option<Candidate> {
        self.context.world.party_candidate(self.character.as_ref()?.vid())
    }

    pub(super) async fn on_party_invite(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PartyInvite::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let (Some(own), Some(guest)) = (self.own_candidate(), self.context.world.party_candidate(request.vid)) else { return Ok(()) };
        party_link::change(&self.context, |parties| parties.invite(&own, &guest, now_ms()));
        self.keep_beating();
        Ok(())
    }

    pub(super) async fn on_party_invite_answer(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(answer) = PartyInviteAnswer::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(own) = self.own_candidate() else { return Ok(()) };
        let inviter = self.context.world.party_candidate(answer.leader_vid);
        party_link::change(&self.context, |parties| parties.answer_invitation(&own, inviter.as_ref(), answer.accept != 0, now_ms()));
        Ok(())
    }

    pub(super) async fn on_party_remove(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PartyRemove::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(own) = self.own_candidate() else { return Ok(()) };
        party_link::change(&self.context, |parties| parties.remove(&own, request.pid, now_ms()));
        Ok(())
    }

    pub(super) async fn on_party_set_state(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PartySetState::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let (Some(own), Some(character)) = (self.own_candidate(), &self.character) else { return Ok(()) };
        let leadership = character.leadership();
        party_link::change(&self.context, |parties| parties.set_role(&own, leadership, request.pid, request.role, request.flag != 0, now_ms()));
        Ok(())
    }

    pub(super) async fn on_party_parameter(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PartyParameter::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let (Some(character), Some(mode)) = (&self.character, ExperienceMode::from_wire(request.distribute_mode)) else { return Ok(()) };
        party_link::change(&self.context, |parties| parties.set_experience_mode(character.player_id(), mode));
        Ok(())
    }

    pub(super) async fn on_party_use_skill(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PartyUseSkill::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if request.skill_index != PARTY_SKILL_SUMMON {
            return Ok(());
        }
        let (Some(own), Some(character)) = (self.own_candidate(), &self.character) else { return Ok(()) };
        let leadership = character.leadership();
        let mut summoned = None;
        party_link::change(&self.context, |parties| match parties.summon(&own, leadership, request.vid) {
            Ok(member_vid) => {
                summoned = Some(member_vid);
                PartyOutcome::default()
            }
            Err(refusal) => refusal,
        });
        if let Some(member_vid) = summoned {
            // The original picked a free place 250 units around the leader. The server does not know yet which places are
            // free, only that the leader stands on one.
            self.context.world.notify(member_vid, PlayerEvent::PartySummons { place: MapPlace { map_index: own.map_index, x: own.x, y: own.y }.into() });
        }
        Ok(())
    }

    /// The leader calls. The original moved the character within the core; here it goes the way of every warp.
    pub(super) async fn on_party_summons(&mut self, place: WarpPlace) -> Result<(), StreamError> {
        // Coming back through a warp would bring the dead to life for nothing.
        if self.character.as_ref().is_none_or(|character| character.vitals.is_dead()) {
            return Ok(());
        }
        self.warp_to(place).await
    }

    /// The character killed a monster: the `party_kill` scripts run for the leader of its party, however far away the leader
    /// is, or for the character itself without a party (original `CQuestManager::Kill`).
    pub(super) fn tell_party_of_kill(&self, monster_vnum: u32) {
        let Some(character) = &self.character else { return };
        let witness = self.context.parties.lock().expect("parties poisoned").kill_witness(character.player_id(), character.vid());
        if let Some(witness_vid) = witness {
            self.context.world.notify(witness_vid, PlayerEvent::PartyKill { monster_vnum });
        }
    }

    /// `/ungroup`, `/party_request` and the answers of a leader.
    pub(super) fn run_party_command(&mut self, command: PartyCommand) {
        let Some(own) = self.own_candidate() else { return };
        let now = now_ms();
        let world = &self.context.world;
        match command {
            PartyCommand::Leave => party_link::change(&self.context, |parties| parties.remove(&own, own.player_id, now)),
            PartyCommand::Request { target_vid } => {
                let Some(target) = world.party_candidate(target_vid) else { return };
                party_link::change(&self.context, |parties| {
                    let leader = parties.leader_vid_for_request(&target).and_then(|leader_vid| world.party_candidate(leader_vid));
                    parties.request(&own, leader.as_ref(), now)
                });
                self.keep_beating();
            }
            PartyCommand::Accept { guest_vid } | PartyCommand::Deny { guest_vid } => {
                let Some(guest) = world.party_candidate(guest_vid) else { return };
                let is_accepted = matches!(command, PartyCommand::Accept { .. });
                party_link::change(&self.context, |parties| parties.answer_request(&own, &guest, is_accepted, now));
            }
        }
    }

    /// A line of the party chat. The original reached only the members on the core of the speaker; here the db service
    /// brings it to the other cores of the channel. Nothing of it is written to the log database.
    pub(super) async fn say_to_party(&mut self, message: &[u8]) -> Result<(), StreamError> {
        let Some(character) = &self.character else { return Ok(()) };
        if character.has_affect(AFFECT_BLOCK_CHAT) {
            return self.send_info(whisper::CHAT_BLOCKED_LINE).await;
        }
        let line = chat::speech_line(character.table().name.as_bytes(), message);
        let packet_of = |speaker_vid| chat::chat_packet_bytes(chat::CHAT_TYPE_PARTY, speaker_vid, character.empire(), &line);
        let mut said_in = None;
        party_link::change(&self.context, |parties| {
            let Some((leader_id, outcome)) = parties.say(character.player_id(), &packet_of(character.vid())) else { return PartyOutcome::default() };
            said_in = Some(leader_id);
            outcome
        });
        match said_in {
            Some(leader_id) => {
                // On another core the VID of the speaker would be somebody else's.
                let request = RelayRequest::PartyChat { leader_id, packet: packet_of(0) };
                self.db.send(GAME_TO_DB_RELAY, Bytes::from(request.to_message_bytes()));
                Ok(())
            }
            None => self.send_info(NO_PARTY_LINE).await,
        }
    }

    /// Whether a support skill reaches the party instead of one target: skills for the party, and the buffs of the shamans
    /// when they are cast on a member.
    pub(super) fn reaches_the_party(&self, skill: &SkillTable, own_vid: u32, target_vid: u32) -> bool {
        if skill.flag & skill_casting::FLAG_PARTY != 0 {
            return true;
        }
        if !skill_casting::PARTY_BUFF_SKILLS.contains(&skill.vnum) {
            return false;
        }
        let target_vid = if target_vid == 0 { own_vid } else { target_vid };
        let (Some(own), Some(target)) = (self.own_candidate(), self.context.world.party_candidate(target_vid)) else { return false };
        let parties = self.context.parties.lock().expect("parties poisoned");
        parties.leader_of(own.player_id).is_some_and(|leader_id| parties.leader_of(target.player_id) == Some(leader_id))
    }

    /// The character is in the game: its party sees it and it sees its party.
    pub(super) fn enter_party_view(&mut self) {
        if let Some(own) = self.own_candidate() {
            party_link::change(&self.context, |parties| parties.enter(&own, now_ms()));
        }
    }

    /// The character leaves the game or this core. It stays in its party.
    pub(super) fn leave_party_view(&mut self) {
        self.party_beat = None;
        if let Some(character) = &self.character {
            party_link::change(&self.context, |parties| parties.leave_game(character.player_id(), character.vid(), now_ms()));
        }
    }

    /// The character joined a party, left it, or its role gives it something else.
    pub(super) async fn on_party_changed(&mut self) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        let bonuses = self.context.parties.lock().expect("parties poisoned").bonuses_of(character.player_id());
        if let Some(packets) = character.set_party(bonuses) {
            let tables = self.context.tables.current();
            self.context.world.update_defense(character.vid(), character.defender_profile(tables.as_deref()));
            for packet in packets {
                self.stream.send(&packet).await?;
            }
            self.send_look_update().await?;
        }
        self.keep_beating();
        Ok(())
    }

    /// Starts the beat when the character is in a party or waits for an answer, and ends it when neither is so.
    fn keep_beating(&mut self) {
        let is_needed = self.character.as_ref().is_some_and(|character| {
            let parties = self.context.parties.lock().expect("parties poisoned");
            parties.is_member(character.player_id()) || parties.waits_for_answer(character.player_id())
        });
        if !is_needed {
            self.party_beat = None;
        } else if self.party_beat.is_none() {
            let mut timer = tokio::time::interval(BEAT_INTERVAL);
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            self.party_beat = Some(PartyBeat { timer, count: 0 });
        }
    }

    pub(super) fn on_party_beat(&mut self) {
        let (Some(own), Some(character), Some(beat)) = (self.own_candidate(), &self.character, &mut self.party_beat) else { return };
        beat.count = beat.count.wrapping_add(1);
        let reports_positions = beat.count % BEATS_PER_POSITION_REPORT == 0;
        party_link::change(&self.context, |parties| parties.beat(&own, character.leadership(), reports_positions, now_ms()));
        self.keep_beating();
    }
}
