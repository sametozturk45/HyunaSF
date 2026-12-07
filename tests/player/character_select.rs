//! The character selection: choosing an empire, creating, deleting, selecting a character and entering the game.

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn choosing_an_empire_stores_it_and_resends_the_character_list() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase_as(&mut client, "newbie").await;
    client.send(&ClientEmpire { header: client_to_game::EMPIRE, empire: 3 }.to_wire_bytes()).await;
    let empire = Empire::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!((empire.header, empire.empire), (game_to_client::EMPIRE, 3));
    let list = LoginSuccess::decode(&mut &client.read(<LoginSuccess as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert!(list.players.iter().all(|player| player.id == 0));
}

#[tokio::test]
async fn an_account_with_characters_cannot_change_its_empire() {
    let (mut client, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    client.send(&ClientEmpire { header: client_to_game::EMPIRE, empire: 3 }.to_wire_bytes()).await;
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn an_empire_outside_the_range_closes_the_connection() {
    let (mut client, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase_as(&mut client, "newbie").await;
    client.send(&ClientEmpire { header: client_to_game::EMPIRE, empire: 9 }.to_wire_bytes()).await;
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn a_created_character_appears_in_its_slot() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    client.send(&create_request(1, "Newcomer")).await;
    let created = PlayerCreateSuccess::decode(&mut &client.read(<PlayerCreateSuccess as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((created.header, created.account_character_index), (game_to_client::CHARACTER_CREATE_SUCCESS, 1));
    assert_eq!((created.player.id, created.player.name.to_text_lossy().as_str()), (901, "Newcomer"));
}

#[tokio::test]
async fn refused_creations_report_the_failure_kind() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    let mut failure_kind = async |request: Vec<u8>| {
        client.send(&request).await;
        let failure = CreateFailure::decode(&mut &client.read(2).await[..]).unwrap();
        assert_eq!(failure.header, game_to_client::CHARACTER_CREATE_FAILURE);
        failure.kind
    };
    assert_eq!(failure_kind(create_request(1, "x")).await, 0, "name too short");
    assert_eq!(failure_kind(create_request(1, "hero")).await, 1, "the name of the login");
    assert_eq!(failure_kind(create_request(1, "taken")).await, 1, "the db service says the name exists");
}

#[tokio::test]
async fn deleting_a_character_needs_the_right_social_id() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    let delete = |code: &str| PlayerDelete { header: client_to_game::CHARACTER_DELETE, index: 0, private_code: FixedCString::from_text(code) }.to_wire_bytes();
    client.send(&delete("0000000")).await;
    assert_eq!(client.read(1).await, [game_to_client::CHARACTER_DELETE_WRONG_SOCIAL_ID]);
    client.send(&delete("1234567")).await;
    assert_eq!(client.read(2).await, [game_to_client::CHARACTER_DELETE_SUCCESS, 0]);
    // The slot is empty now: deleting it again is answered with the wrong-id packet without asking the db service.
    client.send(&delete("1234567")).await;
    assert_eq!(client.read(1).await, [game_to_client::CHARACTER_DELETE_WRONG_SOCIAL_ID]);
}

#[tokio::test]
async fn selecting_a_character_loads_it_and_entering_the_game_shows_it() {
    use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, ItemSet, MainCharacter, Points, SkillLevel};
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    client.send(&PlayerSelect { header: client_to_game::CHARACTER_SELECT, index: 0, country: FixedCString::default() }.to_wire_bytes()).await;

    // Loading phase, then what the client needs to prepare the world.
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_LOADING);
    let main = MainCharacter::decode(&mut &client.read(<MainCharacter as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((main.header, main.name.to_text_lossy().as_str(), main.lx, main.ly), (game_to_client::MAIN_CHARACTER, "hero", 1000, 1000));
    let points = Points::decode(&mut &client.read(<Points as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(points.points[hyunasf_game_service::point_types::POINT_LEVEL], 1);
    let skills = SkillLevel::decode(&mut &client.read(<SkillLevel as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(skills.header, game_to_client::SKILL_LEVEL);
    // The db service delivered one carried item; it appears in the inventory window, then the points are resent.
    let item = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((item.cell.window_type, item.cell.cell, item.vnum, item.count), (1, 6, 11, 3));
    let points = Points::decode(&mut &client.read(<Points as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(points.header, game_to_client::CHARACTER_POINTS);

    // The client finished loading: the game phase starts and the character appears.
    client.send(&EnterGame { header: client_to_game::ENTERGAME }.to_wire_bytes()).await;
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_GAME);
    let add = CharacterAdd::decode(&mut &client.read(<CharacterAdd as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((add.vid, add.x, add.y), (main.vid, 1000, 1000));
    let info = CharacterAdditionalInfo::decode(&mut &client.read(<CharacterAdditionalInfo as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((info.vid, info.name.to_text_lossy().as_str()), (main.vid, "hero"));
    let update = CharacterUpdate::decode(&mut &client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(update.vid, main.vid);
    let time = Time::decode(&mut &client.read(<Time as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(time.header, game_to_client::TIME);
    let channel = Channel::decode(&mut &client.read(<Channel as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((channel.header, channel.channel), (game_to_client::CHANNEL, 1));
}

#[tokio::test]
async fn entering_the_game_without_a_loaded_character_closes_the_connection() {
    let (mut client, task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    enter_select_phase(&mut client).await;
    // The enter-game packet is only valid in the loading phase; in the select phase it is ignored.
    client.send(&EnterGame { header: client_to_game::ENTERGAME }.to_wire_bytes()).await;
    client.send(&ClientEmpire { header: client_to_game::EMPIRE, empire: 9 }.to_wire_bytes()).await;
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_CLOSE);
    assert!(task.await.unwrap().is_ok());
}
