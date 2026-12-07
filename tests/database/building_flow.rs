//! Building packets against a real MariaDB (run with `tools/test-db.sh`).

mod common;

use futures::StreamExt;
use hyunasf_protocol::generated::game_to_db::CreateObject;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{Land, Object};
use hyunasf_protocol::wire::WireCodec;
use sqlx::Row;

use common::{TestPeer, TestServer, game_core_setup, start_server_with_database};

const LAND: u32 = 990_500;

async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut peer = TestPeer::connect(server).await;
    peer.send_setup(&game_core_setup(channel, port)).await;
    drain(&mut peer).await;
    peer
}

async fn drain(peer: &mut TestPeer) {
    while tokio::time::timeout(std::time::Duration::from_millis(150), peer.framed.next()).await.is_ok() {}
}

async fn number(pool: &sqlx::MySqlPool, statement: &str) -> i64 {
    sqlx::query(statement).fetch_one(pool).await.unwrap().get::<i64, _>(0)
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn buildings_and_lands_are_stored_relayed_and_kept_for_booting_cores() {
    let server = start_server_with_database().await;
    let pool = server.state.pools.player.clone();
    sqlx::query("DELETE FROM object WHERE land_id = ?").bind(LAND).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM land WHERE id = ?").bind(LAND).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO land (id, map_index, x, y, width, height, guild_id, enable) VALUES (?, 1, 100, 200, 30, 30, 0, 'YES')").bind(LAND).execute(&pool).await.unwrap();
    server.state.buildings.lock().unwrap().load(vec![Land { id: LAND, map_index: 1, ..Land::default() }], Vec::new());

    let mut first = core(&server, 1, 31001).await;
    let mut second = core(&server, 2, 31003).await;
    for peer in [&mut first, &mut second] {
        drain(peer).await;
    }

    // A building is stored, announced with its id (life 0) and kept for booting cores.
    let request = CreateObject { vnum: 14_000, land_id: LAND, map_index: 1, x: 110, y: 210, x_rot: 0.5, y_rot: 0.25, z_rot: 90.0 };
    first.send_packet(game_to_db::CREATE_OBJECT, 0, &request).await;
    let mut created = Vec::new();
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, db_to_game::CREATE_OBJECT);
        created.push(Object::decode(&mut &frame.payload[..]).unwrap());
    }
    assert_eq!(created[0], created[1]);
    let object = &created[0];
    assert!(object.id > 0);
    assert_eq!((object.vnum, object.land_id, object.x, object.y, object.x_rot, object.y_rot, object.z_rot, object.life), (14_000, LAND, 110, 210, 0.5, 0.25, 90.0, 0));
    assert_eq!(number(&pool, &format!("SELECT COUNT(*) FROM object WHERE id = {}", object.id)).await, 1);
    assert_eq!(server.state.buildings.lock().unwrap().objects().len(), 1);

    // A land changes hands; unknown lands are ignored.
    first.send(game_to_db::UPDATE_LAND, [LAND.to_le_bytes(), 777u32.to_le_bytes()].concat()).await;
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!(frame.header, db_to_game::UPDATE_LAND);
        let land = Land::decode(&mut &frame.payload[..]).unwrap();
        assert_eq!((land.id, land.guild_id), (LAND, 777));
    }
    assert_eq!(number(&pool, &format!("SELECT CAST(guild_id AS SIGNED) FROM land WHERE id = {LAND}")).await, 777);
    first.send(game_to_db::UPDATE_LAND, [999_999_999u32.to_le_bytes(), 1u32.to_le_bytes()].concat()).await;
    first.expect_silence().await;
    assert_eq!(server.state.buildings.lock().unwrap().lands()[0].guild_id, 777);

    // Deleting the building announces its id once; an unknown id only logs.
    first.send(game_to_db::DELETE_OBJECT, object.id.to_le_bytes().to_vec()).await;
    for peer in [&mut first, &mut second] {
        let frame = peer.receive().await;
        assert_eq!((frame.header, u32::decode(&mut &frame.payload[..]).unwrap()), (db_to_game::DELETE_OBJECT, object.id));
    }
    assert_eq!(number(&pool, &format!("SELECT COUNT(*) FROM object WHERE id = {}", object.id)).await, 0);
    assert!(server.state.buildings.lock().unwrap().objects().is_empty());
    first.send(game_to_db::DELETE_OBJECT, object.id.to_le_bytes().to_vec()).await;
    first.expect_silence().await;
    sqlx::query("DELETE FROM land WHERE id = ?").bind(LAND).execute(&pool).await.unwrap();
}
