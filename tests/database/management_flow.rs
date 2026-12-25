//! The management channel against a real MariaDB: characters in the game (a test peer plays the core) and stored ones,
//! with and without rows in the write-behind cache (run with `tools/test-db.sh`).

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use futures::StreamExt;
use hyunasf_management::client::{ClientError, ManagementClient};
use hyunasf_management::session::{MINIMUM_KEY_LENGTH, ManagementKey, Operator, SessionError, ToolKind};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::game_events::{CharacterPresence, PresenceChange, headers};
use hyunasf_protocol::generated::constants::INVENTORY;
use hyunasf_protocol::generated::headers::game_to_db;
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerItemAttribute, PlayerTable};
use hyunasf_protocol::management::headers::{DB_TO_GAME_ORDER, GAME_TO_DB_ORDER_ANSWER};
use hyunasf_protocol::management::{BiologistChange, BiologistProgress, CharacterOrder, CoreAnswer, CoreOrder, HandledItem, ItemBonus, ItemEdit, ItemGift, ItemState, ManagementFailure, ManagementRequest, ManagementResponse, MoneyChange};
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use sqlx::{MySqlPool, Row};

use common::characters::*;
use hyunasf_db_service::boot::BootData;
use common::{SILENCE_WINDOW, TestPeer, TestServer, start_server_with_management};

fn key(letter: &str) -> ManagementKey {
    ManagementKey::from_text(&letter.repeat(MINIMUM_KEY_LENGTH)).unwrap()
}

/// The operator is named after the test, so its rows in the log are found again.
async fn connect(address: SocketAddr, name: &str) -> ManagementClient {
    ManagementClient::connect(address, &key("k"), &Operator { name: name.into(), tool: ToolKind::Tools }).await.unwrap()
}

async fn next_order(core: &mut TestPeer) -> (u32, CoreOrder) {
    loop {
        let frame: DbFrame = core.receive().await;
        if frame.header == DB_TO_GAME_ORDER {
            return (frame.handle, CoreOrder::from_message_bytes(&frame.payload).unwrap());
        }
    }
}

async fn answer(core: &mut TestPeer, number: u32, answer: CoreAnswer) {
    core.send_with_handle(GAME_TO_DB_ORDER_ANSWER, number, answer.to_message_bytes()).await;
}

async fn stored_money(server: &TestServer, player_id: u32) -> (i64, i64) {
    let row = sqlx::query("SELECT CAST(gold AS SIGNED), CAST(cheque AS SIGNED) FROM player WHERE id=?").bind(player_id).fetch_one(&server.state.pools.player).await.unwrap();
    (row.get(0), row.get(1))
}

async fn stored_items(server: &TestServer, player_id: u32) -> Vec<(u32, u32)> {
    let items = server.state.items.load_for_owner(player_id).await.unwrap();
    items.iter().map(|item| (item.id, item.count)).collect()
}

async fn stored_biologist(server: &TestServer, player_id: u32) -> BiologistProgress {
    server.state.players.biologist(player_id).await.unwrap().unwrap()
}

/// The missions of the seed data; `main` loads them before it listens.
async fn load_boot_data(server: &TestServer) {
    let data = BootData::load(&server.state.boot_tables, &server.state.config.proto_dir).await.unwrap();
    server.state.set_boot_data(data);
}

/// The core says that the character is in the game.
async fn announce_in_game(server: &TestServer, core: &mut TestPeer, fixture: Fixture) {
    let character = CharacterPresence { player_id: fixture.player_id, character_name: format!("Pf{}", fixture.player_id), account_id: fixture.account_id, account_name: fixture.login_name(), level: 30, map_index: 21 };
    core.send(headers::GAME_TO_DB_PRESENCE, PresenceChange::InGame { character }.to_message_bytes()).await;
    while server.state.presence.find(fixture.player_id).is_none() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn wait_until_left(server: &TestServer, fixture: Fixture) {
    while server.state.logins.is_playing(fixture.player_id) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn failed(failure: ManagementFailure) -> ManagementResponse {
    ManagementResponse::Failed { failure }
}

fn potion(id: u32, owner: u32, count: u32) -> PlayerItem {
    PlayerItem { id, owner, window: INVENTORY as u8, pos: 3, count, vnum: 27001, ..PlayerItem::default() }
}

/// The recorded actions of an operator: kind, success, gold change, detail.
async fn recorded(pool: &MySqlPool, operator: &str, count: usize) -> Vec<(String, bool, Option<i64>, Option<String>)> {
    for _ in 0..100 {
        let rows = sqlx::query("SELECT CONVERT(action_type USING utf8mb4), is_success, gold_change, detail FROM management_action WHERE operator_name=? ORDER BY id").bind(operator).fetch_all(pool).await.unwrap();
        if rows.len() >= count {
            assert_eq!(rows.len(), count);
            return rows.iter().map(|row| (row.get(0), row.get(1), row.get(2), row.get(3))).collect();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{count} actions of {operator} were never recorded");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_tool_without_the_key_gets_nothing() {
    let (_server, address, _pool) = start_server_with_management(&key("k")).await;
    let refused = ManagementClient::connect(address, &key("x"), &Operator { name: "stranger".into(), tool: ToolKind::Tools }).await;
    assert!(matches!(refused.map(|_| ()), Err(ClientError::Session(SessionError::WrongKey | SessionError::Closed | SessionError::Io(_)))));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn the_money_of_a_stored_character_is_changed_in_the_table_and_in_the_cache() {
    let (server, address, pool) = start_server_with_management(&key("k")).await;
    let fixture = Fixture { account_id: 970, player_id: 970_001 };
    seed(&server, fixture).await;
    let mut tool = connect(address, "money-test").await;

    // Never loaded: only the table has it.
    let set = |gold, cheque| ManagementRequest::SetMoney { player_id: fixture.player_id, gold, cheque };
    let money = MoneyChange { gold_before: 777, cheque_before: 0, gold: 1_000, cheque: 0 };
    assert_eq!(tool.request(&set(Some(1_000), None)).await.unwrap(), ManagementResponse::MoneySet { money, in_game: false });
    assert_eq!(stored_money(&server, fixture.player_id).await, (1_000, 0));

    // While the account plays it, but no core says it is in the game yet, nobody touches it.
    let mut core = core_peer(&server, 30971).await;
    log_in(&mut core, fixture, 9701).await;
    request_load(&mut core, fixture, 5).await;
    let mut player = receive_loaded_character(&mut core, 5).await.player;
    assert_eq!(player.gold, 1_000);
    assert_eq!(tool.request(&set(Some(5), None)).await.unwrap(), failed(ManagementFailure::CharacterBusy));

    // It logs out with a changed purse, which only the cache knows so far.
    player.gold = 2_500;
    core.send_packet(game_to_db::PLAYER_SAVE, 0, &player).await;
    log_out(&mut core, fixture).await;
    let money = MoneyChange { gold_before: 2_500, cheque_before: 0, gold: 50, cheque: 7 };
    let mut response = failed(ManagementFailure::CharacterBusy);
    for _ in 0..50 {
        response = tool.request(&set(Some(50), Some(7))).await.unwrap();
        if response != failed(ManagementFailure::CharacterBusy) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(response, ManagementResponse::MoneySet { money, in_game: false });
    // The cache does not bring the old purse back.
    server.state.cache.flush_all().await;
    assert_eq!(stored_money(&server, fixture.player_id).await, (50, 7));
    log_in(&mut core, fixture, 9702).await;
    request_load(&mut core, fixture, 6).await;
    let player = receive_loaded_character(&mut core, 6).await.player;
    assert_eq!((player.gold, player.cheque), (50, 7));

    assert_eq!(tool.request(&ManagementRequest::SetMoney { player_id: 4_000_000_000, gold: Some(1), cheque: None }).await.unwrap(), failed(ManagementFailure::UnknownCharacter));
    let refusals = "SELECT COUNT(*) FROM management_action WHERE operator_name='money-test' AND is_success=0";
    for _ in 0..100 {
        if sqlx::query_scalar::<_, i64>(refusals).fetch_one(&pool).await.unwrap() >= 2 {
            // The account of the service may add rows and nothing else.
            let sources: Vec<String> = sqlx::query_scalar("SELECT DISTINCT CONVERT(source USING utf8mb4) FROM management_action WHERE operator_name='money-test'").fetch_all(&pool).await.unwrap();
            assert_eq!(sources, ["SERVER"], "the server did it, whichever tool asked");
            assert!(sqlx::query("DELETE FROM management_action WHERE operator_name='money-test'").execute(&pool).await.is_err());
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("refusals are recorded too");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_stored_character_gets_and_loses_items_in_the_table_and_in_the_cache() {
    let (server, address, pool) = start_server_with_management(&key("k")).await;
    let fixture = Fixture { account_id: 971, player_id: 971_001 };
    seed(&server, fixture).await;
    let (old_item, new_item) = (971_501, 971_502);
    server.state.items.save(&potion(old_item, fixture.player_id, 10)).await.unwrap();
    let mut tool = connect(address, "item-test").await;
    let gift = ItemGift { vnum: 27001, count: 5, ..ItemGift::default() };
    let give = ManagementRequest::GiveItem { player_id: fixture.player_id, gift: gift.clone() };
    assert_eq!(tool.request(&give).await.unwrap(), failed(ManagementFailure::NoGameCore), "no core can make the item");

    let mut core = core_peer(&server, 30972).await;
    let core_side = async |core: &mut TestPeer, expected: Vec<(u32, u32)>, row: PlayerItem| {
        let (number, order) = next_order(core).await;
        let CoreOrder::PrepareGift { player_id, items, gift: wanted } = order else { panic!("{order:?}") };
        assert_eq!((player_id, &wanted), (fixture.player_id, &gift));
        assert_eq!(items.iter().map(|Packed(item)| (item.id, item.count)).collect::<Vec<_>>(), expected);
        let item = HandledItem { item_id: row.id, vnum: row.vnum, count: 5 };
        answer(core, number, CoreAnswer::GiftPrepared { item, row: Packed(row) }).await;
        ManagementResponse::ItemGiven { item, in_game: false }
    };
    // Not in the cache: the table is enough.
    let (given, expected) = tokio::join!(tool.request(&give), core_side(&mut core, vec![(old_item, 10)], potion(old_item, fixture.player_id, 15)));
    assert_eq!(given.unwrap(), expected);
    assert_eq!(stored_items(&server, fixture.player_id).await, [(old_item, 15)]);

    // In the cache of a character that just left: both must know.
    log_in(&mut core, fixture, 9711).await;
    request_load(&mut core, fixture, 5).await;
    receive_loaded_character(&mut core, 5).await;
    core.send_packet(game_to_db::ITEM_SAVE, 0, &potion(old_item, fixture.player_id, 9)).await;
    log_out(&mut core, fixture).await;
    while server.state.logins.is_playing(fixture.player_id) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let (given, expected) = tokio::join!(tool.request(&give), core_side(&mut core, vec![(old_item, 9)], PlayerItem { pos: 4, ..potion(new_item, fixture.player_id, 5) }));
    assert_eq!(given.unwrap(), expected);
    let remove = |item_id| ManagementRequest::RemoveItem { player_id: fixture.player_id, item_id };
    let removed = tool.request(&remove(old_item)).await.unwrap();
    assert_eq!(removed, ManagementResponse::ItemRemoved { item: HandledItem { item_id: old_item, vnum: 27001, count: 9 }, in_game: false });
    assert_eq!(tool.request(&remove(old_item)).await.unwrap(), failed(ManagementFailure::ItemNotFound));
    server.state.cache.flush_all().await;
    assert_eq!(stored_items(&server, fixture.player_id).await, [(new_item, 5)], "the cache does not bring the removed item back");
    log_in(&mut core, fixture, 9712).await;
    request_load(&mut core, fixture, 6).await;
    assert_eq!(receive_loaded_character(&mut core, 6).await.items.iter().map(|item| item.id).collect::<Vec<_>>(), [new_item]);

    let actions = recorded(&pool, "item-test", 5).await;
    assert_eq!(actions.iter().map(|action| (action.0.as_str(), action.1)).collect::<Vec<_>>(), [("GIVE_ITEM", false), ("GIVE_ITEM", true), ("GIVE_ITEM", true), ("REMOVE_ITEM", true), ("REMOVE_ITEM", false)]);
    assert_eq!(actions[0].3, Some(ManagementFailure::NoGameCore.to_string()));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_character_in_the_game_is_left_to_the_core_it_is_on() {
    let (server, address, pool) = start_server_with_management(&key("k")).await;
    let fixture = Fixture { account_id: 972, player_id: 972_001 };
    seed(&server, fixture).await;
    let mut other_core = core_peer(&server, 30973).await;
    let mut core = core_peer(&server, 30974).await;
    core.send(headers::GAME_TO_DB_CORE_NAME, "srv1-ch1-core2".to_string().to_message_bytes()).await;
    let character = CharacterPresence { player_id: fixture.player_id, character_name: "Pf972001".into(), account_id: fixture.account_id, account_name: "pf972".into(), level: 30, map_index: 21 };
    core.send(headers::GAME_TO_DB_PRESENCE, PresenceChange::InGame { character }.to_message_bytes()).await;
    while server.state.presence.find(fixture.player_id).is_none() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let mut tool = connect(address, "online-test").await;
    let ManagementResponse::Characters { characters } = tool.request(&ManagementRequest::ListCharacters).await.unwrap() else { panic!("a list was expected") };
    assert_eq!(characters.len(), 1);
    assert_eq!((characters[0].player_id, characters[0].channel, characters[0].core_name.as_str(), characters[0].map_index), (fixture.player_id, 1, "srv1-ch1-core2", 21));

    let money = MoneyChange { gold_before: 777, cheque_before: 0, gold: 100, cheque: 0 };
    let set = ManagementRequest::SetMoney { player_id: fixture.player_id, gold: Some(100), cheque: None };
    let (response, ()) = tokio::join!(tool.request(&set), async {
        let (number, order) = next_order(&mut core).await;
        assert_eq!(order, CoreOrder::ToCharacter { player_id: fixture.player_id, order: CharacterOrder::SetMoney { gold: Some(100), cheque: None } });
        answer(&mut core, number, CoreAnswer::MoneySet { money }).await;
    });
    assert_eq!(response.unwrap(), ManagementResponse::MoneySet { money, in_game: true });
    assert_eq!(stored_money(&server, fixture.player_id).await.0, 777, "the core stores it, not the management");
    while let Ok(Some(frame)) = tokio::time::timeout(SILENCE_WINDOW, other_core.framed.next()).await {
        assert_ne!(frame.unwrap().header, DB_TO_GAME_ORDER, "the other core has nothing to do with it");
    }

    // It is between two maps: the core does not have it any more, the next one not yet.
    let kick = ManagementRequest::Kick { player_id: fixture.player_id };
    let (response, ()) = tokio::join!(tool.request(&kick), async {
        let (number, _) = next_order(&mut core).await;
        answer(&mut core, number, CoreAnswer::Failed { failure: ManagementFailure::NotInGame }).await;
    });
    assert_eq!(response.unwrap(), failed(ManagementFailure::CharacterBusy));

    // Every core shows an announcement, in the character set of the client.
    let announce = ManagementRequest::Announce { text: "Bakım başlıyor".into() };
    let announced = async |core: &mut TestPeer, reached| {
        let (number, order) = next_order(core).await;
        assert_eq!(order, CoreOrder::Announce { text: b"Bak\xfdm ba\xfel\xfdyor".to_vec() });
        answer(core, number, CoreAnswer::Announced { reached }).await;
    };
    let (response, (), ()) = tokio::join!(tool.request(&announce), announced(&mut core, 2), announced(&mut other_core, 3));
    assert_eq!(response.unwrap(), ManagementResponse::Announced { reached: 5 });

    // The core is gone, and its characters with it.
    drop(core);
    while server.state.presence.find(fixture.player_id).is_some() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(tool.request(&kick).await.unwrap(), failed(ManagementFailure::NotInGame));

    let actions = recorded(&pool, "online-test", 5).await;
    assert_eq!(actions.iter().map(|action| (action.0.as_str(), action.1)).collect::<Vec<_>>(), [("LIST_CHARACTERS", true), ("SET_MONEY", true), ("KICK", false), ("ANNOUNCE", true), ("KICK", false)]);
    assert_eq!(actions[1].2, Some(-677));
    assert_eq!(actions[3].3.as_deref(), Some("Bakım başlıyor"));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn an_item_of_a_stored_character_is_edited_in_the_table_and_in_the_cache() {
    let (server, address, pool) = start_server_with_management(&key("k")).await;
    let fixture = Fixture { account_id: 973, player_id: 973_001 };
    seed(&server, fixture).await;
    let item_id = 973_501;
    let sword = PlayerItem { vnum: 19, sockets: [1, 1, 0, 0, 0, 0], ..potion(item_id, fixture.player_id, 1) };
    server.state.items.save(&sword).await.unwrap();
    let mut tool = connect(address, "edit-test").await;
    let edit = ItemEdit { count: None, bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }]), stones: Some(vec![28430]) };
    let request = |item_id| ManagementRequest::EditItem { player_id: fixture.player_id, item_id, count: edit.count, bonuses: edit.bonuses.clone(), stones: edit.stones.clone() };
    assert_eq!(tool.request(&request(item_id)).await.unwrap(), failed(ManagementFailure::NoGameCore), "no core knows the rules");

    let mut core = core_peer(&server, 30975).await;
    assert_eq!(tool.request(&request(1)).await.unwrap(), failed(ManagementFailure::ItemNotFound));
    let core_side = async |core: &mut TestPeer, before: &PlayerItem, row: &PlayerItem| {
        let (number, order) = next_order(core).await;
        assert_eq!(order, CoreOrder::PrepareEdit { item: Packed(before.clone()), edit: edit.clone() });
        answer(core, number, CoreAnswer::EditPrepared { row: Packed(row.clone()) }).await;
        ManagementResponse::ItemEdited { before: ItemState::from(before), item: ItemState::from(row), in_game: false }
    };
    let wanted = request(item_id);
    // Not in the cache: the table is enough.
    let mut edited = PlayerItem { sockets: [28430, 1, 0, 0, 0, 0], ..sword.clone() };
    edited.attr[0] = PlayerItemAttribute { kind: 1, value: 2000 };
    let (response, expected) = tokio::join!(tool.request(&wanted), core_side(&mut core, &sword, &edited));
    assert_eq!(response.unwrap(), expected);
    assert_eq!(server.state.items.load_for_owner(fixture.player_id).await.unwrap(), [edited.clone()]);

    // In the cache of a character that just left, with a place only the cache knows.
    log_in(&mut core, fixture, 9731).await;
    request_load(&mut core, fixture, 5).await;
    receive_loaded_character(&mut core, 5).await;
    let moved = PlayerItem { pos: 40, ..edited };
    core.send_packet(game_to_db::ITEM_SAVE, 0, &moved).await;
    log_out(&mut core, fixture).await;
    wait_until_left(&server, fixture).await;
    let edited = PlayerItem { sockets: [1, 1, 0, 0, 0, 0], ..moved.clone() };
    let (response, expected) = tokio::join!(tool.request(&wanted), core_side(&mut core, &moved, &edited));
    assert_eq!(response.unwrap(), expected);
    assert_eq!(server.state.items.load_for_owner(fixture.player_id).await.unwrap(), std::slice::from_ref(&edited));

    // It changes while the core works on it: nothing is stored.
    let (response, ()) = tokio::join!(tool.request(&wanted), async {
        let (number, _) = next_order(&mut core).await;
        core.send_packet(game_to_db::ITEM_SAVE, 0, &PlayerItem { pos: 41, ..edited.clone() }).await;
        answer(&mut core, number, CoreAnswer::EditPrepared { row: Packed(PlayerItem { count: 9, ..edited.clone() }) }).await;
    });
    assert_eq!(response.unwrap(), failed(ManagementFailure::CharacterBusy));
    log_in(&mut core, fixture, 9732).await;
    request_load(&mut core, fixture, 6).await;
    let items = receive_loaded_character(&mut core, 6).await.items;
    assert_eq!((items.len(), items[0].pos, items[0].count, items[0].sockets), (1, 41, 1, [1, 1, 0, 0, 0, 0]));

    let actions = recorded(&pool, "edit-test", 5).await;
    assert!(actions.iter().all(|action| action.0 == "EDIT_ITEM"));
    assert_eq!(actions.iter().map(|action| action.1).collect::<Vec<_>>(), [false, false, true, true, false]);
    assert_eq!(actions[2].3.as_deref(), Some("bonuses none -> 1:2000; sockets [1, 1, 0, 0, 0, 0] -> [28430, 1, 0, 0, 0, 0]"));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn the_biologist_of_a_stored_character_is_set_in_the_table_and_in_the_cache() {
    let (server, address, pool) = start_server_with_management(&key("k")).await;
    load_boot_data(&server).await;
    let fixture = Fixture { account_id: 974, player_id: 974_001 };
    seed(&server, fixture).await;
    let mut tool = connect(address, "biologist-test").await;
    let set = |mission, collected, end_wait| ManagementRequest::SetBiologist { player_id: fixture.player_id, mission, collected, end_wait };
    let progress = |mission, collected, ready_at| BiologistProgress { mission, collected, ready_at };

    // The first mission of the seed data wants ten items.
    let response = tool.request(&set(None, Some(9), false)).await.unwrap();
    assert_eq!(response, ManagementResponse::BiologistSet { before: progress(0, 0, 0), progress: progress(0, 9, 0), in_game: false });
    assert_eq!(stored_biologist(&server, fixture.player_id).await, progress(0, 9, 0));
    assert_eq!(tool.request(&set(None, Some(10), false)).await.unwrap(), failed(ManagementFailure::BadAmount { maximum: 9 }));
    let missions = server.state.boot_data().unwrap().biolog_missions.len();
    assert_eq!(tool.request(&set(Some(missions as u8 + 1), None, false)).await.unwrap(), failed(ManagementFailure::BadAmount { maximum: missions as u32 }));

    // It logs out with a wait and more gold, which only the cache knows so far.
    let mut core = core_peer(&server, 30976).await;
    log_in(&mut core, fixture, 9741).await;
    request_load(&mut core, fixture, 5).await;
    let player = receive_loaded_character(&mut core, 5).await.player;
    core.send_packet(game_to_db::PLAYER_SAVE, 0, &PlayerTable { biolog_cooldown: 5_000, gold: 888, ..player }).await;
    log_out(&mut core, fixture).await;
    wait_until_left(&server, fixture).await;
    let response = tool.request(&set(None, None, true)).await.unwrap();
    assert_eq!(response, ManagementResponse::BiologistSet { before: progress(0, 9, 5_000), progress: progress(0, 9, 0), in_game: false });
    assert_eq!((stored_biologist(&server, fixture.player_id).await, stored_money(&server, fixture.player_id).await.0), (progress(0, 9, 0), 888), "everything that waited is written");
    tool.request(&set(Some(missions as u8), None, false)).await.unwrap();
    server.state.cache.flush_all().await;
    assert_eq!(stored_biologist(&server, fixture.player_id).await, progress(missions as u8, 0, 0));

    let actions = recorded(&pool, "biologist-test", 5).await;
    assert_eq!(actions.iter().map(|action| (action.0.as_str(), action.1)).collect::<Vec<_>>(), [("SET_BIOLOGIST", true), ("SET_BIOLOGIST", false), ("SET_BIOLOGIST", false), ("SET_BIOLOGIST", true), ("SET_BIOLOGIST", true)]);
    assert_eq!(actions[3].3.as_deref(), Some("mission 0 -> 0, collected 9 -> 9, ready at 5000 -> 0"));
}

/// The core stores what it did in the cache; the tables have it when the tool reads the answer.
#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn what_a_character_in_the_game_gets_is_in_the_tables_when_the_answer_comes() {
    let (server, address, _pool) = start_server_with_management(&key("k")).await;
    load_boot_data(&server).await;
    let fixture = Fixture { account_id: 975, player_id: 975_001 };
    seed(&server, fixture).await;
    let mut core = core_peer(&server, 30977).await;
    log_in(&mut core, fixture, 9751).await;
    request_load(&mut core, fixture, 5).await;
    let mut player = receive_loaded_character(&mut core, 5).await.player;
    announce_in_game(&server, &mut core, fixture).await;
    let mut tool = connect(address, "written-test").await;

    // A new item.
    let item_id = 975_501;
    let row = potion(item_id, fixture.player_id, 5);
    let handled = HandledItem { item_id, vnum: 27001, count: 5 };
    let give = ManagementRequest::GiveItem { player_id: fixture.player_id, gift: ItemGift { vnum: 27001, count: 5, ..ItemGift::default() } };
    let (response, ()) = tokio::join!(tool.request(&give), async {
        let (number, _) = next_order(&mut core).await;
        core.send_packet(game_to_db::ITEM_SAVE, 0, &row).await;
        answer(&mut core, number, CoreAnswer::ItemGiven { item: handled }).await;
    });
    assert_eq!(response.unwrap(), ManagementResponse::ItemGiven { item: handled, in_game: true });
    assert_eq!(stored_items(&server, fixture.player_id).await, [(item_id, 5)]);

    // The same item with another count.
    let more = PlayerItem { count: 50, ..row.clone() };
    let edit = ManagementRequest::EditItem { player_id: fixture.player_id, item_id, count: Some(50), bonuses: None, stones: None };
    let (before, item) = (ItemState::from(&row), ItemState::from(&more));
    let (response, ()) = tokio::join!(tool.request(&edit), async {
        let (number, order) = next_order(&mut core).await;
        assert_eq!(order, CoreOrder::ToCharacter { player_id: fixture.player_id, order: CharacterOrder::EditItem { item_id, edit: ItemEdit { count: Some(50), ..ItemEdit::default() } } });
        core.send_packet(game_to_db::ITEM_SAVE, 0, &more).await;
        answer(&mut core, number, CoreAnswer::ItemEdited { before: before.clone(), item: item.clone() }).await;
    });
    assert_eq!(response.unwrap(), ManagementResponse::ItemEdited { before, item, in_game: true });
    assert_eq!(stored_items(&server, fixture.player_id).await, [(item_id, 50)]);

    // The purse.
    player.gold = 100;
    let money = MoneyChange { gold_before: 777, cheque_before: 0, gold: 100, cheque: 0 };
    let set = ManagementRequest::SetMoney { player_id: fixture.player_id, gold: Some(100), cheque: None };
    let (response, ()) = tokio::join!(tool.request(&set), async {
        let (number, _) = next_order(&mut core).await;
        core.send_packet(game_to_db::PLAYER_SAVE, 0, &player).await;
        answer(&mut core, number, CoreAnswer::MoneySet { money }).await;
    });
    assert_eq!(response.unwrap(), ManagementResponse::MoneySet { money, in_game: true });
    assert_eq!(stored_money(&server, fixture.player_id).await.0, 100);

    // The biologist; the core is told the missions.
    let (before, progress) = (BiologistProgress { mission: 0, collected: 0, ready_at: 0 }, BiologistProgress { mission: 1, collected: 0, ready_at: 0 });
    let set = ManagementRequest::SetBiologist { player_id: fixture.player_id, mission: Some(1), collected: None, end_wait: false };
    let (response, ()) = tokio::join!(tool.request(&set), async {
        let (number, order) = next_order(&mut core).await;
        let CoreOrder::ToCharacter { order: CharacterOrder::SetBiologist { change, missions }, .. } = order else { panic!("{order:?}") };
        assert_eq!(change, BiologistChange { mission: Some(1), ..BiologistChange::default() });
        assert_eq!((missions[0].number, missions[0].item_count), (0, 10));
        core.send_packet(game_to_db::PLAYER_SAVE, 0, &PlayerTable { biolog_actual_mission: 1, ..player.clone() }).await;
        answer(&mut core, number, CoreAnswer::BiologistSet { before, progress }).await;
    });
    assert_eq!(response.unwrap(), ManagementResponse::BiologistSet { before, progress, in_game: true });
    assert_eq!(stored_biologist(&server, fixture.player_id).await, progress);
}
