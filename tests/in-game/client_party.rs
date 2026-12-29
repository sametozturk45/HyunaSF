//! A party of two Rust client cores: the invitation, what both are told of each other, the party chat and the end.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::ServerEvent;
use hyunasf_client::party::{ExperienceSharing, PartyNotice, PartyRequest, PartyRole};
use hyunasf_client::session::PlayedCharacter;
use hyunasf_client::transport::ServerConnection;
use tokio::io::DuplexStream;

const HERO_ID: u32 = 900;
const NEIGHBOUR_ID: u32 = 904;

struct Player {
    connection: ServerConnection<DuplexStream>,
    character: PlayedCharacter,
}

impl Player {
    async fn asks(&mut self, request: PartyRequest) {
        self.connection.send_party(request).await.unwrap();
    }

    async fn is_told(&mut self, expected: PartyNotice) {
        wait_for_event(&mut self.connection, |event| (event == ServerEvent::PartyNoticed(expected.clone())).then_some(())).await;
    }

    /// The next news about how the member is: its role and its health.
    async fn state_of(&mut self, member_id: u32) -> (PartyRole, Option<u8>) {
        wait_for_event(&mut self.connection, |event| match event {
            ServerEvent::PartyNoticed(PartyNotice::MemberChanged { player_id, state }) if player_id == member_id => Some((state.role, state.health_percent)),
            _ => None,
        })
        .await
    }

    /// The next chat line of this kind: who said it and what.
    async fn hears(&mut self, kind: u8) -> (u32, String) {
        wait_for_event(&mut self.connection, |event| match event {
            ServerEvent::Chat(message) if message.kind == kind => Some((message.speaker_vid, message.text)),
            _ => None,
        })
        .await
    }
}

async fn hero_and_neighbour() -> (Player, Player) {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (hero, hero_character) = enter_game_as_core(&context).await;
    let (neighbour, neighbour_character) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;
    (Player { connection: hero, character: hero_character }, Player { connection: neighbour, character: neighbour_character })
}

#[tokio::test]
async fn two_clients_found_a_party_talk_in_it_and_end_it() {
    let (mut hero, mut neighbour) = hero_and_neighbour().await;
    let (hero_vid, neighbour_vid) = (hero.character.vid, neighbour.character.vid);
    hero.asks(PartyRequest::Invite { vid: neighbour_vid }).await;
    neighbour.is_told(PartyNotice::Invited { leader_vid: hero_vid }).await;
    neighbour.asks(PartyRequest::AnswerInvitation { leader_vid: hero_vid, is_accepted: true }).await;

    // The new member is told of everybody: first who there is, then which actor each one is (its own number is the one
    // with its own actor), then how they are.
    neighbour.is_told(PartyNotice::MemberAdded { player_id: HERO_ID, name: "hero".to_owned() }).await;
    neighbour.is_told(PartyNotice::MemberAdded { player_id: NEIGHBOUR_ID, name: NEIGHBOUR_NAME.to_owned() }).await;
    neighbour.is_told(PartyNotice::MemberLinked { player_id: HERO_ID, vid: hero_vid }).await;
    neighbour.is_told(PartyNotice::MemberLinked { player_id: NEIGHBOUR_ID, vid: neighbour_vid }).await;
    assert_eq!(neighbour.state_of(HERO_ID).await.0, PartyRole::Leader);
    neighbour.is_told(PartyNotice::SharingChanged(ExperienceSharing::ByLevel)).await;
    hero.is_told(PartyNotice::MemberLinked { player_id: NEIGHBOUR_ID, vid: neighbour_vid }).await;
    let (role, health_percent) = hero.state_of(NEIGHBOUR_ID).await;
    assert_eq!(role, PartyRole::Normal);
    assert!(health_percent.is_some_and(|percent| percent > 0), "a member on the same core has a known health");

    neighbour.connection.send_chat(chat::CHAT_TYPE_PARTY, "hello").await.unwrap();
    for player in [&mut hero, &mut neighbour] {
        assert_eq!(player.hears(chat::CHAT_TYPE_PARTY).await, (neighbour_vid, format!("{NEIGHBOUR_NAME} : hello")));
    }
    hero.asks(PartyRequest::ShareExperience(ExperienceSharing::Equally)).await;
    neighbour.is_told(PartyNotice::SharingChanged(ExperienceSharing::Equally)).await;

    // The leader leaves: that is the end of it, and everybody is told so with their own number.
    hero.asks(PartyRequest::Remove { player_id: HERO_ID }).await;
    hero.is_told(PartyNotice::MemberRemoved { player_id: HERO_ID }).await;
    neighbour.is_told(PartyNotice::MemberRemoved { player_id: NEIGHBOUR_ID }).await;
}

#[tokio::test]
async fn a_wish_to_join_reaches_the_other_client_as_a_command() {
    let (mut hero, mut neighbour) = hero_and_neighbour().await;
    let (hero_vid, neighbour_vid) = (hero.character.vid, neighbour.character.vid);
    neighbour.connection.send_chat(chat::CHAT_TYPE_TALKING, &format!("/party_request {hero_vid}")).await.unwrap();
    assert_eq!(hero.hears(chat::CHAT_TYPE_COMMAND).await.1, format!("PartyRequest {neighbour_vid}"));
    hero.connection.send_chat(chat::CHAT_TYPE_TALKING, &format!("/party_request_deny {neighbour_vid}")).await.unwrap();
    assert_eq!(neighbour.hears(chat::CHAT_TYPE_COMMAND).await.1, "PartyRequestDenied");
}
