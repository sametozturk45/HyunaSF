//! Parties of two players on the same core (`CG_PARTY_*`, `/party_request`, `/ungroup`, the party chat).

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_game_service::population::{KillReport, credit_kill};
use hyunasf_protocol::generated::client_to_game::{PartyInvite as ClientPartyInvite, PartyInviteAnswer, PartyParameter as ClientPartyParameter, PartyRemove as ClientPartyRemove};
use hyunasf_protocol::generated::constants::ADD_CHARACTER_STATE_PARTY;
use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterDelete, PointChange, CharacterUpdate, Chat, PartyAdd, PartyInvite, PartyLink, PartyParameter, PartyRemove, PartyUnlink, PartyUpdate};
use hyunasf_protocol::generated::tables::MobTable;

const HERO_ID: u32 = 900;
const NEIGHBOUR_ID: u32 = 904;
/// The point number of the experience.
const POINT_EXP: u8 = 3;

/// What a client is told, as far as these tests look at it.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    Invited { leader_vid: u32 },
    Member { player_id: u32, name: String },
    Linked { player_id: u32, vid: u32 },
    Unlinked { player_id: u32, vid: u32 },
    State { player_id: u32, role: u8, hit_points_percent: u8 },
    Removed { player_id: u32 },
    ExperienceMode(u8),
    /// Kind, speaker, text.
    Line(u8, u32, String),
    /// Whether the character of this VID is shown as a member of a party.
    Look { vid: u32, is_in_party: bool },
    Experience(i64),
    Other,
}

struct Player {
    client: TestClient,
    vid: u32,
}

impl Player {
    async fn packet<T: WireCodec>(&mut self, header: u8) -> T {
        let mut bytes = vec![header];
        bytes.extend(self.client.read(T::WIRE_SIZE - 1).await);
        T::decode(&mut &bytes[..]).unwrap()
    }

    /// The next packet; one that never comes fails the test instead of hanging it.
    async fn told(&mut self) -> Told {
        let header = tokio::time::timeout(std::time::Duration::from_secs(15), self.client.read(1)).await.expect("a packet was expected")[0];
        match header {
            game_to_client::PARTY_INVITE => Told::Invited { leader_vid: self.packet::<PartyInvite>(header).await.leader_vid },
            game_to_client::PARTY_ADD => {
                let add: PartyAdd = self.packet(header).await;
                Told::Member { player_id: add.pid, name: add.name.to_text_lossy() }
            }
            game_to_client::PARTY_LINK => {
                let link: PartyLink = self.packet(header).await;
                Told::Linked { player_id: link.pid, vid: link.vid }
            }
            game_to_client::PARTY_UNLINK => {
                let link: PartyUnlink = self.packet(header).await;
                Told::Unlinked { player_id: link.pid, vid: link.vid }
            }
            game_to_client::PARTY_UPDATE => {
                let state: PartyUpdate = self.packet(header).await;
                Told::State { player_id: state.pid, role: state.role, hit_points_percent: state.percent_hp }
            }
            game_to_client::PARTY_REMOVE => Told::Removed { player_id: self.packet::<PartyRemove>(header).await.pid },
            game_to_client::PARTY_PARAMETER => Told::ExperienceMode(self.packet::<PartyParameter>(header).await.distribute_mode),
            game_to_client::CHAT => {
                let chat: Chat = self.packet(header).await;
                let text = self.client.read(usize::from(chat.size) - <Chat as WireCodec>::WIRE_SIZE).await;
                Told::Line(chat.kind, chat.id, String::from_utf8_lossy(&text).into_owned())
            }
            game_to_client::CHARACTER_UPDATE => {
                let look: CharacterUpdate = self.packet(header).await;
                Told::Look { vid: look.vid, is_in_party: u32::from(look.state_flag) & ADD_CHARACTER_STATE_PARTY != 0 }
            }
            game_to_client::CHARACTER_POINT_CHANGE => {
                let change: PointChange = self.packet(header).await;
                if change.kind == POINT_EXP { Told::Experience(change.amount) } else { Told::Other }
            }
            game_to_client::CHARACTER_ADD => self.packet::<CharacterAdd>(header).await.into_other(),
            game_to_client::CHAR_ADDITIONAL_INFO => self.packet::<CharacterAdditionalInfo>(header).await.into_other(),
            game_to_client::CHARACTER_DEL => self.packet::<CharacterDelete>(header).await.into_other(),
            other => panic!("unexpected packet {other}"),
        }
    }

    /// Reads on until this is told.
    async fn is_told(&mut self, expected: Told) {
        while self.told().await != expected {}
    }

    async fn is_told_line(&mut self, line: &str) {
        self.is_told(Told::Line(chat::CHAT_TYPE_INFO, 0, line.to_string())).await;
    }

    async fn is_told_command(&mut self, command: &str) {
        self.is_told(Told::Line(chat::CHAT_TYPE_COMMAND, 0, command.to_string())).await;
    }

    async fn types(&mut self, kind: u8, text: &str) {
        self.client.send(&chat_request(kind, text)).await;
    }

    async fn invites(&mut self, vid: u32) {
        self.client.send(&ClientPartyInvite { header: client_to_game::PARTY_INVITE, vid }.to_wire_bytes()).await;
    }

    async fn answers(&mut self, leader_vid: u32, is_accepted: bool) {
        self.client.send(&PartyInviteAnswer { header: client_to_game::PARTY_INVITE_ANSWER, leader_vid, accept: u8::from(is_accepted) }.to_wire_bytes()).await;
    }
}

trait IntoOther: Sized {
    fn into_other(self) -> Told {
        Told::Other
    }
}

impl<T: WireCodec> IntoOther for T {}

async fn hero_and_neighbour() -> (Player, Player, tokio::task::JoinHandle<Result<(), StreamError>>, Arc<ServiceContext>) {
    let (mut hero, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let hero_vid = enter_game(&mut hero).await;
    let (mut neighbour, neighbour_task) = attach_client(&context);
    let neighbour_vid = enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    (Player { client: hero, vid: hero_vid }, Player { client: neighbour, vid: neighbour_vid }, neighbour_task, context)
}

/// The hero has invited the neighbour, who accepted; both have read everything about it.
async fn a_party_of_both() -> (Player, Player, tokio::task::JoinHandle<Result<(), StreamError>>, Arc<ServiceContext>) {
    let (mut hero, mut neighbour, task, context) = hero_and_neighbour().await;
    hero.invites(neighbour.vid).await;
    neighbour.is_told(Told::Invited { leader_vid: hero.vid }).await;
    neighbour.answers(hero.vid, true).await;
    for player in [&mut hero, &mut neighbour] {
        player.is_told(Told::Member { player_id: NEIGHBOUR_ID, name: NEIGHBOUR_NAME.to_string() }).await;
    }
    (hero, neighbour, task, context)
}

#[tokio::test(start_paused = true)]
async fn two_players_found_a_party_talk_in_it_and_end_it() {
    let (mut hero, mut neighbour, _task, _context) = a_party_of_both().await;
    hero.is_told(Told::Linked { player_id: NEIGHBOUR_ID, vid: neighbour.vid }).await;
    // Everybody in sight sees that they are in a party.
    let (hero_vid, neighbour_vid) = (hero.vid, neighbour.vid);
    hero.is_told(Told::Look { vid: neighbour_vid, is_in_party: true }).await;
    neighbour.is_told(Told::Look { vid: hero_vid, is_in_party: true }).await;

    neighbour.types(chat::CHAT_TYPE_PARTY, "hello").await;
    for player in [&mut hero, &mut neighbour] {
        player.is_told(Told::Line(chat::CHAT_TYPE_PARTY, neighbour_vid, format!("{NEIGHBOUR_NAME} : hello"))).await;
    }
    hero.client.send(&ClientPartyParameter { header: client_to_game::PARTY_PARAMETER, distribute_mode: 1 }.to_wire_bytes()).await;
    neighbour.is_told(Told::ExperienceMode(1)).await;

    neighbour.types(chat::CHAT_TYPE_TALKING, "/ungroup").await;
    hero.is_told(Told::Removed { player_id: HERO_ID }).await;
    hero.is_told_line("[LS;922]").await;
    hero.is_told(Told::Look { vid: neighbour_vid, is_in_party: false }).await;
    neighbour.is_told(Told::Removed { player_id: NEIGHBOUR_ID }).await;
    neighbour.types(chat::CHAT_TYPE_PARTY, "anybody?").await;
    neighbour.is_told_line("[LS;655]").await;
}

#[tokio::test(start_paused = true)]
async fn a_refused_invitation_is_reported_to_the_inviter() {
    let (mut hero, mut neighbour, _task, _context) = hero_and_neighbour().await;
    hero.invites(neighbour.vid).await;
    neighbour.is_told(Told::Invited { leader_vid: hero.vid }).await;
    neighbour.answers(hero.vid, false).await;
    hero.is_told_line(&format!("[LS;838;{NEIGHBOUR_NAME}]")).await;
}

#[tokio::test]
async fn the_party_sees_the_health_of_a_member() {
    let (mut hero, neighbour, _task, context) = a_party_of_both().await;
    let snapshot = context.world.player_snapshots().into_iter().find(|player| player.vid == neighbour.vid).unwrap();
    let health = snapshot.vitals.snapshot();
    snapshot.vitals.take_damage(health.hit_points - health.max_hit_points / 2);
    hero.is_told(Told::State { player_id: NEIGHBOUR_ID, role: 0, hit_points_percent: 50 }).await;
}

#[tokio::test]
async fn a_member_who_comes_back_is_still_in_the_party() {
    let (mut hero, neighbour, task, context) = a_party_of_both().await;
    let old_vid = neighbour.vid;
    drop(neighbour);
    let _ = task.await;
    hero.is_told(Told::Member { player_id: NEIGHBOUR_ID, name: String::new() }).await;
    hero.is_told(Told::Unlinked { player_id: NEIGHBOUR_ID, vid: old_vid }).await;

    let (mut client, _task) = attach_client(&context);
    let vid = enter_game_as(&mut client, NEIGHBOUR_NAME).await;
    let mut neighbour = Player { client, vid };
    // It is seen as a member from its first moment.
    hero.is_told(Told::Look { vid, is_in_party: true }).await;
    hero.is_told(Told::Linked { player_id: NEIGHBOUR_ID, vid }).await;
    neighbour.is_told(Told::Member { player_id: HERO_ID, name: "hero".to_string() }).await;
    neighbour.is_told(Told::ExperienceMode(0)).await;
    // The leader takes it out.
    hero.client.send(&ClientPartyRemove { header: client_to_game::PARTY_REMOVE, pid: NEIGHBOUR_ID }.to_wire_bytes()).await;
    neighbour.is_told(Told::Removed { player_id: NEIGHBOUR_ID }).await;
}

#[tokio::test]
async fn a_player_can_ask_to_be_taken_in() {
    let (mut hero, mut neighbour, _task, _context) = hero_and_neighbour().await;
    neighbour.types(chat::CHAT_TYPE_TALKING, &format!("/party_request {}", hero.vid)).await;
    hero.is_told_command(&format!("PartyRequest {}", neighbour.vid)).await;
    neighbour.is_told_line("[LS;829;hero]").await;
    hero.types(chat::CHAT_TYPE_TALKING, &format!("/party_request_deny {}", neighbour.vid)).await;
    neighbour.is_told_command("PartyRequestDenied").await;
    neighbour.types(chat::CHAT_TYPE_TALKING, &format!("/party_request {}", hero.vid)).await;
    hero.is_told_command(&format!("PartyRequest {}", neighbour.vid)).await;
    // The hero leads no party.
    hero.types(chat::CHAT_TYPE_TALKING, &format!("/party_request_accept {}", neighbour.vid)).await;
    neighbour.is_told_line("[LS;830]").await;
}

#[tokio::test]
async fn a_kill_of_one_member_brings_both_experience() {
    let (mut hero, mut neighbour, _task, context) = a_party_of_both().await;
    let kill = KillReport { vid: 5000, vnum: 101, level: 1, experience: 100, gold_minimum: 0, gold_maximum: 0, drop_item_vnum: 0, x: 1000, y: 1000, damage_by_player: vec![(hero.vid, 10)], map_index: 1, table: MobTable::default() };
    credit_kill(&context.world, &context.parties, &kill);
    for player in [&mut hero, &mut neighbour] {
        while !matches!(player.told().await, Told::Experience(amount) if amount > 0) {}
    }
}
