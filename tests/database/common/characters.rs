//! A stored character and the packets that bring it into and out of the game.

use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{AffectElement, NeedLoginLogInfo};
use hyunasf_protocol::generated::game_to_db::{AuthLogin, LoginByKey};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{AccountTable, LogoutPacket, PlayerItem, PlayerLoadPacket, PlayerTable, QuestTable};
use hyunasf_protocol::message_codec::MessageCodec;
use hyunasf_protocol::wardrobe::headers::DB_TO_GAME_WARDROBE;
use hyunasf_protocol::wardrobe::{StoredWardrobe, WardrobeAnswer};
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use super::{TestPeer, TestServer, game_core_setup};

pub const CLIENT_KEY: [u32; 4] = [5, 6, 7, 8];

/// Ids that belong to one test.
#[derive(Clone, Copy)]
pub struct Fixture {
    pub account_id: u32,
    pub player_id: u32,
}

impl Fixture {
    pub fn login_name(&self) -> String {
        format!("pf{}", self.account_id)
    }
}

pub async fn execute(server: &TestServer, statement: &str, binds: &[u32]) {
    let mut query = sqlx::query(statement);
    for value in binds {
        query = query.bind(*value);
    }
    query.execute(&server.state.pools.player).await.unwrap();
}

/// Creates the account's `player_index` row and one character, removing leftovers of earlier runs.
pub async fn seed(server: &TestServer, fixture: Fixture) {
    let pool = &server.state.pools.player;
    for table in ["item WHERE owner_id", "quest WHERE dwPID", "affect WHERE dwPID", "player WHERE id"] {
        execute(server, &format!("DELETE FROM {table}=?"), &[fixture.player_id]).await;
    }
    execute(server, "DELETE FROM player_index WHERE id=?", &[fixture.account_id]).await;
    execute(server, "INSERT INTO player_index (id, pid1, empire) VALUES(?, ?, 1)", &[fixture.account_id, fixture.player_id]).await;

    // Skill blob: raw bytes of `TPlayerSkill[255]` (3 + ... bytes each); only the levels matter here.
    let mut skills = PlayerTable::default().skills;
    skills[121].level = 7;
    skills[123].level = 9; // reset to 0 on load
    sqlx::query("INSERT INTO player (id, account_id, name, job, level, gold, x, y, st, skill_level) VALUES(?, ?, ?, 2, 30, 777, 1000, 2000, 11, ?)")
        .bind(fixture.player_id)
        .bind(fixture.account_id)
        .bind(format!("Pf{}", fixture.player_id))
        .bind(skills.to_wire_bytes())
        .execute(pool)
        .await
        .unwrap();
}

pub async fn core_peer(server: &TestServer, port: u16) -> TestPeer {
    let mut core = TestPeer::connect(server).await;
    core.send_setup(&game_core_setup(1, port)).await;
    core.receive().await; // DG_MAP_LOCATIONS
    core
}

/// AUTH_LOGIN + LOGIN_BY_KEY: afterwards the account has a login record the player load can use.
pub async fn log_in(core: &mut TestPeer, fixture: Fixture, login_key: u32) -> AccountTable {
    let request = AuthLogin {
        id: fixture.account_id,
        login_key,
        login: FixedCString::from_text(&fixture.login_name()),
        client_key: CLIENT_KEY,
        ..AuthLogin::default()
    };
    core.send_packet(game_to_db::AUTH_LOGIN, 1, &request).await;
    core.receive().await;
    let by_key = LoginByKey { login: FixedCString::from_text(&fixture.login_name()), login_key, client_key: CLIENT_KEY, ip: FixedCString::from_text("203.0.113.9") };
    core.send_packet(game_to_db::LOGIN_BY_KEY, 2, &by_key).await;
    let reply = core.receive().await;
    assert_eq!(reply.header, db_to_game::LOGIN_SUCCESS);
    AccountTable::decode(&mut &reply.payload[..]).unwrap()
}

pub async fn log_out(core: &mut TestPeer, fixture: Fixture) {
    let logout = LogoutPacket { login: FixedCString::from_text(&fixture.login_name()), ..LogoutPacket::default() };
    core.send_packet(game_to_db::LOGOUT, 0, &logout).await;
}

pub async fn request_load(core: &mut TestPeer, fixture: Fixture, handle: u32) {
    core.send_packet(game_to_db::PLAYER_LOAD, handle, &PlayerLoadPacket { account_id: fixture.account_id, player_id: fixture.player_id, account_index: 0 }).await;
}

/// The full successful load answer, decoded.
pub struct LoadedCharacter {
    pub player: PlayerTable,
    pub login_log: Option<NeedLoginLogInfo>,
    pub wardrobe: StoredWardrobe,
    pub items: Vec<PlayerItem>,
    pub quests: Vec<QuestTable>,
    pub affects: Vec<AffectElement>,
    pub affect_owner: u32,
}

pub fn decode_counted<T: WireCodec>(frame: &DbFrame, skip: usize) -> Vec<T> {
    let mut payload = &frame.payload[skip..];
    let count = u32::decode(&mut payload).unwrap() as usize;
    assert_eq!(payload.len(), count * T::WIRE_SIZE, "payload length must match the count");
    (0..count).map(|_| T::decode(&mut payload).unwrap()).collect()
}

pub async fn receive_loaded_character(core: &mut TestPeer, handle: u32) -> LoadedCharacter {
    let success = core.receive().await;
    assert_eq!((success.header, success.handle), (db_to_game::PLAYER_LOAD_SUCCESS, handle));
    let player = PlayerTable::decode(&mut &success.payload[..]).unwrap();

    let mut next = core.receive().await;
    let login_log = (next.header == db_to_game::NEED_LOGIN_LOG).then(|| NeedLoginLogInfo::decode(&mut &next.payload[..]).unwrap());
    if login_log.is_some() {
        next = core.receive().await;
    }
    assert_eq!(next.header, DB_TO_GAME_WARDROBE, "the core has to know the looks before the items");
    let Ok(WardrobeAnswer::Delivered { wardrobe }) = WardrobeAnswer::from_message_bytes(&next.payload) else { panic!("not a wardrobe") };
    next = core.receive().await;
    assert_eq!(next.header, db_to_game::ITEM_LOAD);
    let items = decode_counted(&next, 0);
    let quest_frame = core.receive().await;
    assert_eq!(quest_frame.header, db_to_game::QUEST_LOAD);
    let quests = decode_counted(&quest_frame, 0);
    let affect_frame = core.receive().await;
    assert_eq!(affect_frame.header, db_to_game::AFFECT_LOAD);
    let affect_owner = u32::decode(&mut &affect_frame.payload[..]).unwrap();
    let affects = decode_counted(&affect_frame, 4);
    LoadedCharacter { player, login_log, wardrobe, items, quests, affects, affect_owner }
}
