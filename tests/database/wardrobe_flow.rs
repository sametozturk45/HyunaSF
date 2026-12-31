//! The wardrobe against a real MariaDB (run with `tools/test-db.sh`): a costume becomes a look or stays an item, and what
//! a character wears comes back with it. Every test has its own account and character ids.

mod common;

use hyunasf_protocol::generated::constants::INVENTORY;
use hyunasf_protocol::generated::headers::game_to_db;
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerTable};
use hyunasf_protocol::message_codec::MessageCodec;
use hyunasf_protocol::wardrobe::headers::{DB_TO_GAME_WARDROBE, GAME_TO_DB_WARDROBE};
use hyunasf_protocol::wardrobe::{BreakRefusal, ChosenLook, LookPreset, LookSlot, StoredWardrobe, WardrobeAnswer, WardrobeRequest};
use sqlx::Row;

use common::characters::*;
use common::{TestPeer, TestServer, start_server_with_database};

const OUTFIT: u32 = 41_003;
const WARDROBE_TABLES: [&str; 4] = ["wardrobe_collection", "wardrobe_look", "wardrobe_preset", "wardrobe_preset_look"];

fn outfit(id: u32, fixture: Fixture) -> PlayerItem {
    PlayerItem { id, owner: fixture.player_id, window: INVENTORY as u8, pos: 3, count: 1, vnum: OUTFIT, ..PlayerItem::default() }
}

/// A character in the game with an empty wardrobe.
async fn play(server: &TestServer, fixture: Fixture, port: u16) -> TestPeer {
    seed(server, fixture).await;
    for table in WARDROBE_TABLES {
        execute(server, &format!("DELETE FROM {table} WHERE player_id=?"), &[fixture.player_id]).await;
    }
    let mut core = core_peer(server, port).await;
    assert_eq!(come_back(&mut core, fixture).await.wardrobe, StoredWardrobe::default());
    core
}

async fn come_back(core: &mut TestPeer, fixture: Fixture) -> LoadedCharacter {
    log_in(core, fixture, fixture.account_id).await;
    request_load(core, fixture, 1).await;
    receive_loaded_character(core, 1).await
}

async fn tell(core: &mut TestPeer, request: &WardrobeRequest) {
    core.send_with_handle(GAME_TO_DB_WARDROBE, 7, request.to_message_bytes()).await;
}

async fn break_item(core: &mut TestPeer, fixture: Fixture, item_id: u32, vnum: u32) -> WardrobeAnswer {
    tell(core, &WardrobeRequest::Break { player_id: fixture.player_id, item_id, vnum }).await;
    let answer = core.receive().await;
    assert_eq!((answer.header, answer.handle), (DB_TO_GAME_WARDROBE, 7));
    WardrobeAnswer::from_message_bytes(&answer.payload).unwrap()
}

/// How many rows `item` and the collection hold for this item.
async fn rows(server: &TestServer, item_id: u32) -> (i64, i64) {
    let count = async |statement: &str| sqlx::query(statement).bind(item_id).fetch_one(&server.state.pools.player).await.unwrap().get::<i64, _>(0);
    (count("SELECT COUNT(*) FROM item WHERE id=?").await, count("SELECT COUNT(*) FROM wardrobe_collection WHERE item_id=?").await)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_broken_costume_is_gone_for_good_and_its_look_stays_with_the_character() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 960, player_id: 960_001 };
    let mut core = play(&server, fixture, 30961).await;
    // One costume has its row in the database, the other only lives in the cache so far; both have unwritten changes.
    let (stored, cached) = (960_501, 960_502);
    core.send_packet(game_to_db::ITEM_SAVE, 0, &outfit(stored, fixture)).await;
    core.send(game_to_db::ITEM_FLUSH, stored.to_le_bytes().to_vec()).await;
    core.send_packet(game_to_db::ITEM_SAVE, 0, &PlayerItem { pos: 4, ..outfit(stored, fixture) }).await;
    core.send_packet(game_to_db::ITEM_SAVE, 0, &PlayerItem { pos: 5, vnum: OUTFIT + 1, ..outfit(cached, fixture) }).await;

    assert_eq!(break_item(&mut core, fixture, stored, OUTFIT).await, WardrobeAnswer::Broken { item_id: stored, vnum: OUTFIT });
    assert_eq!(break_item(&mut core, fixture, cached, OUTFIT + 1).await, WardrobeAnswer::Broken { item_id: cached, vnum: OUTFIT + 1 });
    server.state.cache.flush_all().await;
    assert_eq!((rows(&server, stored).await, rows(&server, cached).await), ((0, 1), (0, 1)), "the flush must not bring the items back");

    log_out(&mut core, fixture).await;
    let loaded = come_back(&mut core, fixture).await;
    assert!(loaded.items.is_empty());
    assert_eq!(loaded.wardrobe.collected, [OUTFIT, OUTFIT + 1]);
    // Another character, of the same account or not, has none of it.
    assert_eq!(server.state.wardrobes.load(fixture.player_id + 1).await.unwrap(), StoredWardrobe::default());
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_costume_that_is_not_broken_stays_an_item() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 961, player_id: 961_001 };
    let mut core = play(&server, fixture, 30962).await;
    let (first, second) = (961_501, 961_502);
    for item_id in [first, second] {
        core.send_packet(game_to_db::ITEM_SAVE, 0, &outfit(item_id, fixture)).await;
    }
    let refused = |item_id, refusal| WardrobeAnswer::NotBroken { item_id, refusal };
    assert_eq!(break_item(&mut core, fixture, first, OUTFIT + 1).await, refused(first, BreakRefusal::Gone), "another costume than the player saw");
    assert_eq!(break_item(&mut core, fixture, 961_509, OUTFIT).await, refused(961_509, BreakRefusal::Gone));
    assert_eq!(break_item(&mut core, fixture, first, OUTFIT).await, WardrobeAnswer::Broken { item_id: first, vnum: OUTFIT });
    assert_eq!(break_item(&mut core, fixture, second, OUTFIT).await, refused(second, BreakRefusal::Owned));
    assert_eq!(break_item(&mut core, fixture, first, OUTFIT).await, refused(first, BreakRefusal::Gone));

    server.state.cache.flush_all().await;
    assert_eq!(rows(&server, second).await, (1, 0));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn looks_and_presets_come_back_with_the_character_and_go_with_it() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 962, player_id: 962_001 };
    let mut core = play(&server, fixture, 30963).await;
    let looks = |vnum| vec![ChosenLook { slot: LookSlot::Body, vnum }, ChosenLook { slot: LookSlot::TwoHanded, vnum: 40_102 }];
    let preset = |number, name: &str, looks| LookPreset { number, name: name.into(), looks };
    let player_id = fixture.player_id;
    for request in [
        WardrobeRequest::KeepLooks { player_id, looks: looks(1) },
        WardrobeRequest::KeepLooks { player_id, looks: looks(2) },
        WardrobeRequest::KeepPreset { player_id, preset: preset(1, "Eski", looks(1)) },
        WardrobeRequest::KeepPreset { player_id, preset: preset(1, "Kış ığüşöç 🐺", looks(3)) },
        WardrobeRequest::KeepPreset { player_id, preset: preset(2, "Boş", Vec::new()) },
        WardrobeRequest::KeepPreset { player_id, preset: preset(3, "Silinen", looks(1)) },
        WardrobeRequest::DeletePreset { player_id, number: 3 },
    ] {
        tell(&mut core, &request).await;
    }
    log_out(&mut core, fixture).await;
    let expected = StoredWardrobe { collected: Vec::new(), looks: looks(2), presets: vec![preset(1, "Kış ığüşöç 🐺", looks(3)), preset(2, "Boş", Vec::new())] };
    assert_eq!(come_back(&mut core, fixture).await.wardrobe, expected);

    // Nothing outlives the character.
    collect_one(&server, player_id).await;
    server.state.characters.purge(player_id, b"Pf962001").await.unwrap();
    assert_eq!(wardrobe_rows(&server, player_id).await, [0; 4]);
}

async fn collect_one(server: &TestServer, player_id: u32) {
    execute(server, "INSERT INTO wardrobe_collection (player_id, vnum, item_id) VALUES(?, 41003, 1)", &[player_id]).await;
}

/// How many rows each of the tables holds for the character.
async fn wardrobe_rows(server: &TestServer, player_id: u32) -> [i64; 4] {
    let mut counts = [0; 4];
    for (count, table) in counts.iter_mut().zip(WARDROBE_TABLES) {
        *count = sqlx::query(&format!("SELECT COUNT(*) FROM {table} WHERE player_id=?")).bind(player_id).fetch_one(&server.state.pools.player).await.unwrap().get(0);
    }
    counts
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn a_change_of_the_sex_is_stored_before_the_wardrobe_is_emptied() {
    let server = start_server_with_database().await;
    let fixture = Fixture { account_id: 963, player_id: 963_001 };
    let mut core = play(&server, fixture, 30964).await;
    let player_id = fixture.player_id;
    let looks = vec![ChosenLook { slot: LookSlot::Body, vnum: OUTFIT }];
    collect_one(&server, player_id).await;
    tell(&mut core, &WardrobeRequest::KeepLooks { player_id, looks: looks.clone() }).await;
    tell(&mut core, &WardrobeRequest::KeepPreset { player_id, preset: LookPreset { number: 20, name: "Son".into(), looks } }).await;
    log_out(&mut core, fixture).await;
    let loaded = come_back(&mut core, fixture).await;
    assert_eq!((loaded.wardrobe.collected.len(), loaded.wardrobe.presets.len()), (1, 1));
    assert_eq!(wardrobe_rows(&server, player_id).await, [1; 4]);

    let changed = PlayerTable { job: loaded.player.job + 4, ..loaded.player };
    core.send_packet(game_to_db::PLAYER_SAVE, 0, &changed).await;
    tell(&mut core, &WardrobeRequest::Empty { player_id }).await;
    // The frames of a core are handled in their order: the answer to this one comes after the wardrobe was emptied.
    assert_eq!(break_item(&mut core, fixture, 963_509, OUTFIT).await, WardrobeAnswer::NotBroken { item_id: 963_509, refusal: BreakRefusal::Gone });
    assert_eq!(wardrobe_rows(&server, player_id).await, [0; 4]);
    let stored: i64 = sqlx::query("SELECT CAST(job AS SIGNED) FROM player WHERE id=?").bind(player_id).fetch_one(&server.state.pools.player).await.unwrap().get(0);
    assert_eq!(stored, i64::from(changed.job), "written without waiting for the flush of the cache");
}
