//! Shared test harness of the game service: a client that speaks the real handshake over an in-memory socket,
//! a fake db service and fake accounts, and helpers that bring characters into the game.
#![allow(dead_code, unused_imports)]

pub use hyunasf_game_service::connection::{ClientConnection, SAVE_INTERVAL};

pub use hyunasf_protocol::core_relay::headers::{DB_TO_GAME_RELAY, GAME_TO_DB_RELAY};
pub use hyunasf_protocol::core_relay::{RelayDelivery, RelayRequest, RelayedWhisper, ReturnAddress, WhisperRefusal};
pub use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use hyunasf_protocol::wardrobe::headers::{DB_TO_GAME_WARDROBE, GAME_TO_DB_WARDROBE};
use hyunasf_protocol::wardrobe::{BreakRefusal, StoredWardrobe, WardrobeAnswer, WardrobeRequest};
pub use hyunasf_protocol::generated::tables::AccountTable;
pub use std::sync::Arc;
pub use tokio::io::AsyncRead;
pub use tokio::io::AsyncReadExt;
pub use tokio::io::AsyncWrite;
pub use tokio::io::AsyncWriteExt;
pub use hyunasf_protocol::generated::game_to_db::AuthLogin;
pub use hyunasf_protocol::generated::game_to_client::AuthSuccess;
pub use bytes::Bytes;
pub use hyunasf_protocol::generated::game_to_client::Channel;
pub use hyunasf_game_service::chat::ChatInput;
pub use hyunasf_crypto::Cipher;
pub use hyunasf_crypto::CipherRole;
pub use hyunasf_protocol::generated::client_to_game::Chat as ClientChat;
pub use hyunasf_protocol::generated::client_to_game::Empire as ClientEmpire;
pub use hyunasf_protocol::generated::client_to_game::Handshake as ClientHandshake;
pub use hyunasf_protocol::generated::client_to_game::Move as ClientMove;
pub use hyunasf_game_service::client_stream::ClientPacket;
pub use hyunasf_game_service::client_stream::ClientStream;
pub use hyunasf_game_service::commands::CommandContext;
pub use hyunasf_game_service::chat::CountdownStep;
pub use hyunasf_protocol::generated::game_to_client::CreateFailure;
pub use hyunasf_protocol::generated::db_to_game::CreateSuccess;
pub use hyunasf_protocol::db_frame::DbFrame;
pub use hyunasf_game_service::db_client::DbSession;
pub use tokio::io::DuplexStream;
pub use hyunasf_protocol::generated::constants::EMPIRE_MAX_NUM;
pub use hyunasf_protocol::generated::game_to_client::Empire;
pub use hyunasf_protocol::generated::tables::EmpireSelectPacket;
pub use hyunasf_protocol::generated::client_to_game::EnterGame;
pub use hyunasf_game_service::chat::ExitCommand;
pub use hyunasf_game_service::chat::ExitCountdown;
pub use hyunasf_protocol::wire::FixedCString;
pub use hyunasf_game_service::gm::GmLevel;
pub use std::time::Instant;
pub use hyunasf_game_service::inventory::Inventory;
pub use hyunasf_game_service::inventory::ItemChange;
use hyunasf_game_service::equipment::{WEAR_ARROW, WEAR_WEAPON};
pub use hyunasf_protocol::generated::client_to_game::ItemMove;
pub use hyunasf_protocol::generated::tables::ItemPos;
pub use hyunasf_protocol::generated::game_to_client::ItemSet;
pub use hyunasf_protocol::generated::client_to_game::ItemUse;
pub use hyunasf_protocol::generated::common_packets::KeyAgreement;
pub use hyunasf_protocol::generated::common_packets::KeyAgreementCompleted;
pub use hyunasf_protocol::generated::client_to_game::Login2;
pub use hyunasf_protocol::generated::client_to_game::Login3;
pub use hyunasf_protocol::generated::game_to_db::LoginByKey;
pub use hyunasf_protocol::generated::game_to_client::LoginFailure;
pub use hyunasf_protocol::generated::game_to_client::LoginSuccess;
pub use hyunasf_game_service::auth_sessions::LoginTicket;
pub use hyunasf_protocol::generated::tables::LogoutPacket;
pub use hyunasf_protocol::generated::common_packets::NeedLoginLogInfo;
pub use std::sync::OnceLock;
pub use hyunasf_protocol::generated::constants::PHASE_AUTH;
pub use hyunasf_protocol::generated::constants::PHASE_CLOSE;
pub use hyunasf_protocol::generated::constants::PHASE_GAME;
pub use hyunasf_protocol::generated::constants::PHASE_HANDSHAKE;
pub use hyunasf_protocol::generated::constants::PHASE_LOADING;
pub use hyunasf_protocol::generated::constants::PHASE_LOGIN;
pub use hyunasf_protocol::generated::constants::PHASE_SELECT;
pub use hyunasf_protocol::generated::constants::PLAYER_PER_ACCOUNT;
pub use hyunasf_protocol::generated::game_to_client::Phase;
pub use hyunasf_game_service::player_character::PlayerCharacter;
pub use hyunasf_protocol::generated::client_to_game::PlayerCreate;
pub use hyunasf_protocol::generated::tables::PlayerCreatePacket;
pub use hyunasf_protocol::generated::game_to_client::PlayerCreateSuccess;
pub use hyunasf_protocol::generated::client_to_game::PlayerDelete;
pub use hyunasf_protocol::generated::tables::PlayerDeletePacket;
pub use hyunasf_protocol::generated::tables::PlayerItem;
pub use hyunasf_protocol::generated::tables::PlayerLoadPacket;
pub use hyunasf_protocol::generated::client_to_game::PlayerSelect;
pub use hyunasf_protocol::generated::tables::PlayerTable;
pub use hyunasf_protocol::generated::game_to_client::Handshake as ServerHandshake;
pub use hyunasf_protocol::generated::game_to_client::Move as ServerMove;
pub use hyunasf_game_service::service_context::ServiceContext;
pub use hyunasf_game_service::service_config::ServiceRole;
pub use hyunasf_game_service::client_stream::StreamError;
pub use hyunasf_protocol::generated::game_to_client::Time;
pub use hyunasf_protocol::generated::game_to_client::Warp;
pub use hyunasf_protocol::wire::WireCodec;
pub use hyunasf_game_service::world::WorldMember;
pub use hyunasf_game_service::character_creation::build_new_character;
pub use hyunasf_protocol::generated::headers::client_to_game;
pub use hyunasf_protocol::generated::headers::db_to_game;
pub use tracing::debug;
pub use hyunasf_protocol::generated::headers::game_to_client;
pub use hyunasf_protocol::generated::headers::game_to_db;
pub use tracing::info;
pub use hyunasf_common::login::is_valid_login;
pub use hyunasf_common::login::normalize_login;
pub use hyunasf_game_service::chat;
pub use tracing::warn;

/// A minimal client: reads fixed-size server packets and speaks the handshake with the client side of the cipher.
pub struct TestClient {
    socket: DuplexStream,
    cipher: Cipher,
}

impl TestClient {
    pub async fn read(&mut self, length: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; length];
        self.socket.read_exact(&mut bytes).await.unwrap();
        self.cipher.decrypt(&mut bytes);
        bytes
    }

    pub async fn send(&mut self, packet: &[u8]) {
        let mut bytes = packet.to_vec();
        self.cipher.encrypt(&mut bytes);
        self.socket.write_all(&bytes).await.unwrap();
    }
}

pub fn handshake_echo(id: u32, time: u32, delta: i32) -> Vec<u8> {
    ClientHandshake { header: client_to_game::HANDSHAKE, handshake: id, time, delta }.to_wire_bytes()
}

pub async fn connect(role: ServiceRole) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>) {
    let (client, task, _requests) = connect_with(role, None).await;
    (client, task)
}

/// Connects with a fake db service: every `GD_AUTH_LOGIN` it receives is reported through the returned channel
/// and answered with `db_answer`.
pub async fn connect_with(
    role: ServiceRole,
    accounts: Option<Arc<dyn hyunasf_game_service::account_directory::AccountDirectory>>,
) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>, tokio::sync::mpsc::UnboundedReceiver<AuthLogin>) {
    let (client, task, requests, _) = connect_full(role, accounts).await;
    (client, task, requests)
}

/// Like [`connect_with`], also returning the context (to arrange maps) and answering `GD_LOGIN_BY_KEY` with the
/// account `channelplayer` (one character at position 1000/1000 on map 1).
pub async fn connect_full(
    role: ServiceRole,
    accounts: Option<Arc<dyn hyunasf_game_service::account_directory::AccountDirectory>>,
) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>, tokio::sync::mpsc::UnboundedReceiver<AuthLogin>, Arc<ServiceContext>) {
    connect_recording(role, accounts, None, None).await
}

/// Characters of the fake db service that shoot: `archer` is of the skill group of the bow and knows the arrow skills,
/// `cutthroat` of the dagger group.
const ARCHER_ID: u32 = 902;
const CUTTHROAT_ID: u32 = 903;
/// The account `neighbour` plays a warrior of this name: somebody the others can address.
const NEIGHBOUR_ID: u32 = 904;
pub const NEIGHBOUR_NAME: &str = "neighbour";
/// Its purse, and the id of the item it carries (the other characters carry item 77 and have no gold).
pub const NEIGHBOUR_GOLD: i32 = 5_000;
pub const NEIGHBOUR_ITEM_ID: u32 = 97;
/// The item that waits in the mall: five potions (vnum 27001) on its first cell.
pub const MALL_ITEM_ID: u32 = 88;
/// What both wear; a test that needs them publishes their item tables.
pub const BOW_VNUM: u32 = 2000;
pub const ARROW_VNUM: u32 = 8000;

fn assassin_of_group(skill_group: u8, mut table: PlayerTable) -> PlayerTable {
    (table.job, table.skill_group) = (1, skill_group);
    if skill_group == 2 {
        for skill in 46..=51 {
            table.skills[skill].level = 20;
        }
    }
    table
}

/// Like [`connect_full`]; every `GD_PLAYER_SAVE` the connection sends is also handed to `saves`.
pub async fn connect_recording(
    role: ServiceRole,
    accounts: Option<Arc<dyn hyunasf_game_service::account_directory::AccountDirectory>>,
    saves: Option<tokio::sync::mpsc::UnboundedSender<PlayerTable>>,
    item_saves: Option<tokio::sync::mpsc::UnboundedSender<PlayerItem>>,
) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>, tokio::sync::mpsc::UnboundedReceiver<AuthLogin>, Arc<ServiceContext>) {
    connect_to_fake_db(role, accounts, saves, item_saves, None, None).await
}

/// Like [`connect_full`]; also returns every frame the db service gets, in their order.
pub async fn connect_watching_the_db() -> (TestClient, Arc<ServiceContext>, tokio::sync::mpsc::UnboundedReceiver<DbFrame>) {
    let (frames_sender, frames) = tokio::sync::mpsc::unbounded_channel();
    let (client, _task, _requests, context) = connect_to_fake_db(ServiceRole::GameChannelCore, None, None, None, Some(frames_sender), None).await;
    (client, context, frames)
}

/// A channel core whose quest thread runs the quest tree of the repository; `None` when the tree is not there. The client
/// is only the first connection of the service, others come with [`attach_client`].
pub async fn connect_with_quests() -> Option<(TestClient, Arc<ServiceContext>)> {
    let locale_directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/locale");
    if !locale_directory.join("quest/questlib.lua").exists() {
        return None;
    }
    let (quests, _) = hyunasf_game_service::quest::host::QuestHost::start(hyunasf_game_service::quest::engine::QuestPaths { locale_directory }).expect("the quest engine boots");
    let (client, _task, _requests, context) = connect_to_fake_db(ServiceRole::GameChannelCore, None, None, None, None, Some(quests)).await;
    Some((client, context))
}

async fn connect_to_fake_db(
    role: ServiceRole,
    accounts: Option<Arc<dyn hyunasf_game_service::account_directory::AccountDirectory>>,
    saves: Option<tokio::sync::mpsc::UnboundedSender<PlayerTable>>,
    item_saves: Option<tokio::sync::mpsc::UnboundedSender<PlayerItem>>,
    frames: Option<tokio::sync::mpsc::UnboundedSender<DbFrame>>,
    quests: Option<hyunasf_game_service::quest::host::QuestHost>,
) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>, tokio::sync::mpsc::UnboundedReceiver<AuthLogin>, Arc<ServiceContext>) {
    let (db, mut outbound) = hyunasf_game_service::db_client::DbClient::new();
    let (requests_sender, requests) = tokio::sync::mpsc::unbounded_channel();
    let responder = db.clone();
    // The effects that were stored, by character: they come back with the next load.
    let mut stored_affects: std::collections::HashMap<u32, Vec<hyunasf_protocol::generated::common_packets::AffectElement>> = std::collections::HashMap::new();
    // Where the characters were stored inside a private map or on the way to one, and where they come out: `x`, `y`, map, then
    // the same of the exit. Other places are not kept: everybody starts at the same spot.
    let mut stored_places: std::collections::HashMap<u32, [i32; 6]> = std::collections::HashMap::new();
    // The costumes of the character list (body, hair, weapon) as they were stored, by character.
    let mut stored_costumes: std::collections::HashMap<u32, [u32; 3]> = std::collections::HashMap::new();
    // The quest flags that were stored, by character and name: they come back too.
    let mut stored_quests: std::collections::BTreeMap<(u32, String, String), hyunasf_protocol::generated::tables::QuestTable> = std::collections::BTreeMap::new();
    // Where items lay and the sockets they had when they were saved, by item id: they come back with the next load too.
    let mut stored_items: std::collections::HashMap<u32, (u8, u16, [i32; 6])> = std::collections::HashMap::new();
    // The storages of the account (everybody plays on account 5), by item id, and their password: a potion waits in the mall.
    let mut stored_in_storages: std::collections::BTreeMap<u32, PlayerItem> = [(MALL_ITEM_ID, PlayerItem { id: MALL_ITEM_ID, window: 4, pos: 0, vnum: 27001, count: 5, owner: 5, ..PlayerItem::default() })].into();
    let mut storage_password = "000000".to_string();
    // The wardrobe of `collector` (nobody else gets one) and the costumes that were broken for it, by item id.
    let mut wardrobe = StoredWardrobe::default();
    let mut broken_items: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    tokio::spawn(async move {
        while let Some(frame) = outbound.recv().await {
            if let Some(frames) = &frames {
                // A test that has seen enough stops listening.
                let _ = frames.send(frame.clone());
            }
            match frame.header {
                game_to_db::AUTH_LOGIN => {
                    requests_sender.send(AuthLogin::decode(&mut &frame.payload[..]).unwrap()).unwrap();
                    responder.route(DbFrame { header: db_to_game::AUTH_LOGIN, handle: frame.handle, payload: Bytes::from_static(&[1]) });
                }
                game_to_db::LOGIN_BY_KEY => {
                    let ask = LoginByKey::decode(&mut &frame.payload[..]).unwrap();
                    // `newbie` has neither characters nor an empire yet.
                    let newbie = ask.login.to_text_lossy() == "newbie";
                    let mut account = AccountTable { id: 5, login: ask.login, status: FixedCString::from_text("OK"), empire: if newbie { 0 } else { 2 }, ..AccountTable::default() };
                    // `archer` and `cutthroat` play assassins with a bow; everybody else the warrior.
                    account.players[0].id = match ask.login.to_text_lossy().as_str() {
                        "newbie" => 0,
                        "archer" => ARCHER_ID,
                        "cutthroat" => CUTTHROAT_ID,
                        "collector" => COLLECTOR_ID,
                        NEIGHBOUR_NAME => NEIGHBOUR_ID,
                        _ => 900,
                    };
                    account.players[0].name = FixedCString::from_text("hero");
                    // `faraway` stands where no map is.
                    let (x, y) = if ask.login.to_text_lossy() == "faraway" { (9000, 9000) } else { (1000, 1000) };
                    account.players[0].x = x;
                    account.players[0].y = y;
                    let costumes = stored_costumes.get(&account.players[0].id).copied().unwrap_or_default();
                    [account.players[0].costume_armor, account.players[0].costume_hair, account.players[0].costume_weapon] = costumes;
                    let payload = if ask.login_key == 111 { Bytes::from(account.to_wire_bytes()) } else { Bytes::new() };
                    let header = if ask.login_key == 111 { db_to_game::LOGIN_SUCCESS } else { db_to_game::LOGIN_NOT_EXIST };
                    responder.route(DbFrame { header, handle: frame.handle, payload });
                }
                game_to_db::EMPIRE_SELECT => {
                    let request = EmpireSelectPacket::decode(&mut &frame.payload[..]).unwrap();
                    responder.route(DbFrame { header: db_to_game::EMPIRE_SELECT, handle: frame.handle, payload: Bytes::copy_from_slice(&[request.empire]) });
                }
                game_to_db::PLAYER_CREATE => {
                    let request = PlayerCreatePacket::decode(&mut &frame.payload[..]).unwrap();
                    if request.player_table.name.to_text_lossy() == "taken" {
                        responder.route(DbFrame { header: db_to_game::PLAYER_CREATE_ALREADY, handle: frame.handle, payload: Bytes::new() });
                        continue;
                    }
                    let mut created = CreateSuccess { account_character_index: request.account_index, ..CreateSuccess::default() };
                    created.player.id = 901;
                    created.player.name = request.player_table.name;
                    created.player.x = request.player_table.x;
                    created.player.y = request.player_table.y;
                    responder.route(DbFrame { header: db_to_game::PLAYER_CREATE_SUCCESS, handle: frame.handle, payload: Bytes::from(created.to_wire_bytes()) });
                }
                game_to_db::PLAYER_SAVE => {
                    let table = PlayerTable::decode(&mut &frame.payload[..]).unwrap();
                    if hyunasf_game_service::map_regions::is_instance(table.map_index) || stored_places.contains_key(&table.id) {
                        stored_places.insert(table.id, [table.x, table.y, table.map_index, table.exit_x, table.exit_y, table.exit_map_index]);
                    }
                    stored_costumes.insert(table.id, [table.costume_armor, table.costume_hair, table.costume_weapon]);
                    if let Some(saves) = &saves {
                        saves.send(table).unwrap();
                    }
                }
                game_to_db::ITEM_SAVE => {
                    let item = PlayerItem::decode(&mut &frame.payload[..]).unwrap();
                    stored_items.insert(item.id, (item.window, item.pos, item.sockets));
                    stored_in_storages.remove(&item.id);
                    if matches!(item.window, 3 | 4) {
                        stored_in_storages.insert(item.id, item.clone());
                    }
                    if let Some(item_saves) = &item_saves {
                        item_saves.send(item).unwrap();
                    }
                }
                game_to_db::PLAYER_LOAD => {
                    let request = PlayerLoadPacket::decode(&mut &frame.payload[..]).unwrap();
                    let table = PlayerTable { id: request.player_id, name: FixedCString::from_text(if request.player_id == NEIGHBOUR_ID { NEIGHBOUR_NAME } else { "hero" }), level: 1, st: 6, ht: 4, dx: 3, iq: 3, hp: 760, sp: 260, x: 1000, y: 1000, gold: if request.player_id == NEIGHBOUR_ID { NEIGHBOUR_GOLD } else { 0 }, ..PlayerTable::default() };
                    let mut table = table;
                    // Old enough to change its sex.
                    if request.player_id == COLLECTOR_ID {
                        table.level = 50;
                    }
                    if let Some(place) = stored_places.get(&request.player_id) {
                        [table.x, table.y, table.map_index, table.exit_x, table.exit_y, table.exit_map_index] = *place;
                    }
                    [table.costume_armor, table.costume_hair, table.costume_weapon] = stored_costumes.get(&request.player_id).copied().unwrap_or_default();
                    let shoots = matches!(request.player_id, ARCHER_ID | CUTTHROAT_ID);
                    let table = if shoots { assassin_of_group(if request.player_id == ARCHER_ID { 2 } else { 1 }, table) } else { table };
                    responder.route(DbFrame { header: db_to_game::PLAYER_LOAD_SUCCESS, handle: frame.handle, payload: Bytes::from(table.to_wire_bytes()) });
                    // The account plays this character for the first time since its login.
                    responder.route(DbFrame { header: db_to_game::NEED_LOGIN_LOG, handle: frame.handle, payload: Bytes::new() });
                    if request.player_id == COLLECTOR_ID {
                        let answer = WardrobeAnswer::Delivered { wardrobe: wardrobe.clone() };
                        responder.route(DbFrame { header: DB_TO_GAME_WARDROBE, handle: frame.handle, payload: Bytes::from(answer.to_message_bytes()) });
                    }
                    // The items follow, like the real db service sends them: one carried item, or bow and arrows.
                    let carried = PlayerItem { id: if request.player_id == NEIGHBOUR_ID { NEIGHBOUR_ITEM_ID } else { 77 }, window: 1, pos: 6, vnum: 11, count: 3, ..PlayerItem::default() };
                    let worn = |id, cell: u8, vnum, count| PlayerItem { id, window: 2, pos: u16::from(cell), vnum, count, ..PlayerItem::default() };
                    let mut owned = if shoots { vec![worn(78, WEAR_WEAPON, BOW_VNUM, 1), worn(79, WEAR_ARROW, ARROW_VNUM, 200)] } else { vec![carried] };
                    if request.player_id == COLLECTOR_ID {
                        owned = COLLECTOR_ITEMS.into_iter().map(|(id, cell, vnum)| PlayerItem { id, window: 1, pos: cell, vnum, count: 1, ..PlayerItem::default() }).filter(|item| !broken_items.contains(&item.id)).collect();
                    }
                    owned.iter_mut().for_each(|item| (item.window, item.pos, item.sockets) = stored_items.get(&item.id).copied().unwrap_or((item.window, item.pos, item.sockets)));
                    owned.retain(|item| !stored_in_storages.contains_key(&item.id));
                    let mut items = bytes::BytesMut::new();
                    bytes::BufMut::put_u32_le(&mut items, owned.len() as u32);
                    owned.iter().for_each(|item| item.encode(&mut items));
                    responder.route(DbFrame { header: db_to_game::ITEM_LOAD, handle: frame.handle, payload: items.freeze() });
                    // The quest flags; without stored ones nothing was started yet.
                    let quests: Vec<_> = stored_quests.values().filter(|row| row.pid == request.player_id).collect();
                    let mut payload = (quests.len() as u32).to_le_bytes().to_vec();
                    quests.iter().for_each(|row| payload.extend(row.to_wire_bytes()));
                    responder.route(DbFrame { header: db_to_game::QUEST_LOAD, handle: frame.handle, payload: Bytes::from(payload) });
                    let affects = stored_affects.entry(request.player_id).or_default();
                    let mut payload = bytes::BytesMut::new();
                    bytes::BufMut::put_u32_le(&mut payload, request.player_id);
                    bytes::BufMut::put_u32_le(&mut payload, affects.len() as u32);
                    affects.iter().for_each(|affect| affect.encode(&mut payload));
                    responder.route(DbFrame { header: db_to_game::AFFECT_LOAD, handle: frame.handle, payload: payload.freeze() });
                }
                game_to_db::SAFEBOX_LOAD | game_to_db::MALL_LOAD => {
                    use hyunasf_protocol::generated::tables::{SafeboxLoadPacket, SafeboxTable};
                    let request = SafeboxLoadPacket::decode(&mut &frame.payload[..]).unwrap();
                    if request.password.to_text_lossy() != storage_password {
                        responder.route(DbFrame { header: db_to_game::SAFEBOX_WRONG_PASSWORD, handle: frame.handle, payload: Bytes::new() });
                        continue;
                    }
                    let (header, window) = if frame.header == game_to_db::MALL_LOAD { (db_to_game::MALL_LOAD, 4) } else { (db_to_game::SAFEBOX_LOAD, 3) };
                    let items: Vec<_> = stored_in_storages.values().filter(|item| item.window == window).collect();
                    let mut payload = SafeboxTable { id: request.id, size: 1, gold: 0, item_count: items.len() as u16 }.to_wire_bytes();
                    items.iter().for_each(|item| payload.extend(item.to_wire_bytes()));
                    responder.route(DbFrame { header, handle: frame.handle, payload: Bytes::from(payload) });
                }
                game_to_db::SAFEBOX_CHANGE_PASSWORD => {
                    let request = hyunasf_protocol::generated::tables::SafeboxChangePasswordPacket::decode(&mut &frame.payload[..]).unwrap();
                    let is_right = request.old_password.to_text_lossy() == storage_password;
                    if is_right {
                        storage_password = request.new_password.to_text_lossy();
                    }
                    responder.route(DbFrame { header: db_to_game::SAFEBOX_CHANGE_PASSWORD_ANSWER, handle: frame.handle, payload: Bytes::copy_from_slice(&[u8::from(is_right)]) });
                }
                // Nobody is on another core.
                GAME_TO_DB_RELAY => {
                    if let RelayRequest::Whisper { whisper } = RelayRequest::from_message_bytes(&frame.payload).unwrap() {
                        let answer = RelayDelivery::WhisperRefused { target_name: whisper.target_name, refusal: WhisperRefusal::NotInGame };
                        responder.route(DbFrame { header: DB_TO_GAME_RELAY, handle: frame.handle, payload: Bytes::from(answer.to_message_bytes()) });
                    }
                }
                GAME_TO_DB_WARDROBE => match WardrobeRequest::from_message_bytes(&frame.payload).unwrap() {
                    WardrobeRequest::Break { item_id, vnum, .. } => {
                        let answer = if vnum == UNBREAKABLE_COSTUME {
                            WardrobeAnswer::NotBroken { item_id, refusal: BreakRefusal::Failed }
                        } else {
                            wardrobe.collected.push(vnum);
                            broken_items.insert(item_id);
                            WardrobeAnswer::Broken { item_id, vnum }
                        };
                        responder.route(DbFrame { header: DB_TO_GAME_WARDROBE, handle: frame.handle, payload: Bytes::from(answer.to_message_bytes()) });
                    }
                    WardrobeRequest::KeepLooks { looks, .. } => wardrobe.looks = looks,
                    WardrobeRequest::KeepPreset { preset, .. } => {
                        wardrobe.presets.retain(|stored| stored.number != preset.number);
                        wardrobe.presets.push(preset);
                    }
                    WardrobeRequest::DeletePreset { number, .. } => wardrobe.presets.retain(|stored| stored.number != number),
                    WardrobeRequest::Empty { .. } => wardrobe = StoredWardrobe::default(),
                },
                game_to_db::QUEST_SAVE => {
                    let mut rows = &frame.payload[..];
                    while !rows.is_empty() {
                        let row = hyunasf_protocol::generated::tables::QuestTable::decode(&mut rows).unwrap();
                        let key = (row.pid, row.name.to_text_lossy(), row.state.to_text_lossy());
                        if row.value == 0 { stored_quests.remove(&key) } else { stored_quests.insert(key, row) };
                    }
                }
                game_to_db::ADD_AFFECT => {
                    let request = hyunasf_protocol::generated::game_to_db::AddAffect::decode(&mut &frame.payload[..]).unwrap();
                    // The key of the table: a second value for the same effect and point is a row of its own.
                    let stored = stored_affects.entry(request.pid).or_default();
                    stored.retain(|affect| (affect.kind, affect.apply_on, affect.apply_value) != (request.elem.kind, request.elem.apply_on, request.elem.apply_value));
                    stored.push(request.elem);
                }
                game_to_db::REMOVE_AFFECT => {
                    let request = hyunasf_protocol::generated::game_to_db::RemoveAffect::decode(&mut &frame.payload[..]).unwrap();
                    stored_affects.entry(request.pid).or_default().retain(|affect| (affect.kind, affect.apply_on) != (request.kind, request.apply_on));
                }
                game_to_db::PLAYER_DELETE => {
                    let request = PlayerDeletePacket::decode(&mut &frame.payload[..]).unwrap();
                    if request.private_code.to_text_lossy() == "1234567" {
                        responder.route(DbFrame { header: db_to_game::PLAYER_DELETE_SUCCESS, handle: frame.handle, payload: Bytes::copy_from_slice(&[request.account_index]) });
                    } else {
                        responder.route(DbFrame { header: db_to_game::PLAYER_DELETE_FAILED, handle: frame.handle, payload: Bytes::new() });
                    }
                }
                _ => {}
            }
        }
    });
    let regions = hyunasf_game_service::map_regions::MapRegions::new(vec![hyunasf_game_service::map_regions::MapRegion { index: 1, name: "a1".into(), start_x: 0, start_y: 0, end_x: 5000, end_y: 5000, spawn: (0, 0) }]);
    let locations = Arc::new(hyunasf_game_service::map_locations::MapLocations::default());
    let mut announced = hyunasf_protocol::generated::tables::MapLocation { channel: 1, host: FixedCString::from_text("10.1.2.3"), port: 30003, ..Default::default() };
    announced.maps[0] = 1;
    locations.insert(&announced);
    let parties: Arc<std::sync::Mutex<hyunasf_game_service::party::PartyRegistry>> = Arc::default();
    let context = Arc::new(ServiceContext {
        role,
        channel: 1,
        proxy_address: None,
        db,
        accounts,
        sessions: Arc::default(),
        regions: Arc::new(regions),
        locations,
        map_instances: Arc::new(std::sync::Mutex::new(hyunasf_game_service::map_instances::MapInstances::new([1]))),
        dungeon_runs: Arc::default(),
        dungeons: Arc::default(),
        tables: Arc::default(),
        commands: Arc::default(),
        emotions: Arc::default(),
        item_ids: Arc::default(),
        world: Arc::default(),
        population: Arc::new(std::sync::Mutex::new(hyunasf_game_service::population::Population::default().with_parties(Arc::clone(&parties)))),
        item_uses: Arc::default(),
        ground_items: Arc::default(),
        trades: Arc::default(),
        parties,
        drop_tables: Arc::default(),
        treasure_chests: Arc::default(),
        quests,
        vid_counter: Default::default(),
    });
    let (client, task) = attach_client(&context);
    (client, task, requests, context)
}

/// Connects one more client to a service: same db service, same world.
pub fn attach_client(context: &Arc<ServiceContext>) -> (TestClient, tokio::task::JoinHandle<Result<(), StreamError>>) {
    let (socket, server_side) = tokio::io::duplex(64 * 1024);
    let task = tokio::spawn(ClientConnection::new(server_side, Arc::clone(context), "192.0.2.7".into()).run());
    (TestClient { socket, cipher: Cipher::new() }, task)
}

/// Runs the whole handshake as a client and returns the phase the server announced (encrypted) at the end.
pub async fn complete_handshake(client: &mut TestClient) -> u32 {
    // GC_PHASE(HANDSHAKE), GC_HANDSHAKE.
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!((phase.header, u32::from(phase.phase)), (game_to_client::PHASE, PHASE_HANDSHAKE));
    let hello = ServerHandshake::decode(&mut &client.read(13).await[..]).unwrap();
    assert_eq!((hello.header, hello.delta), (game_to_client::HANDSHAKE, 0));

    // A client clock that is far off gets a corrected delta; echoing it back makes the clocks agree.
    client.send(&handshake_echo(hello.handshake, hello.time.wrapping_sub(5_000), 0)).await;
    let retry = ServerHandshake::decode(&mut &client.read(13).await[..]).unwrap();
    assert!(retry.delta > 0, "the server proposes a positive delta");
    client.send(&handshake_echo(retry.handshake, retry.time, 0)).await;

    // GC_KEY_AGREEMENT: answer with the client's own key data.
    let offer = KeyAgreement::decode(&mut &client.read(261).await[..]).unwrap();
    assert_eq!(offer.header, game_to_client::KEY_AGREEMENT);
    let client_offer = client.cipher.prepare().unwrap();
    let mut answer = KeyAgreement { header: client_to_game::KEY_AGREEMENT, agreed_length: client_offer.agreed_length, data_length: client_offer.data.len() as u16, data: [0; 256] };
    answer.data[..client_offer.data.len()].copy_from_slice(&client_offer.data);
    client.send(&answer.to_wire_bytes()).await;

    // The completion packet is in clear text; then both sides switch to the cipher.
    let completed = KeyAgreementCompleted::decode(&mut &client.read(4).await[..]).unwrap();
    assert_eq!(completed.header, game_to_client::KEY_AGREEMENT_COMPLETED);
    client.cipher.activate(CipherRole::Client, usize::from(offer.agreed_length), &offer.data[..usize::from(offer.data_length)]).unwrap();

    // The next phase packet is encrypted; decoding it correctly proves that both ends derived the same keys.
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(phase.header, game_to_client::PHASE);
    u32::from(phase.phase)
}

/// Accounts of the tests: `known` / `secret` is a normal account, `banned` has a status text.
pub struct FakeAccounts;

impl hyunasf_game_service::account_directory::AccountDirectory for FakeAccounts {
    fn lookup<'a>(&'a self, login: &'a str, password: &'a str) -> hyunasf_game_service::account_directory::AccountFuture<'a, Option<hyunasf_game_service::account_directory::AccountRecord>> {
        Box::pin(async move {
            let status = match login {
                "known" | "second" => "OK",
                "banned" => "BLOCK",
                _ => return Ok(None),
            };
            Ok(Some(hyunasf_game_service::account_directory::AccountRecord {
                id: 77,
                password_matches: password == "secret",
                social_id: "1234567".into(),
                hwid: String::new(),
                status: status.into(),
                unavailable: login == "second" && password == "later",
                premium_times: [0, 1, 2, 3, 4, 5, 6, 0, 0],
            }))
        })
    }

    fn touch_last_play<'a>(&'a self, _account_id: u32) -> hyunasf_game_service::account_directory::AccountFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

pub fn login3(login: &str, password: &str) -> Vec<u8> {
    Login3 { header: client_to_game::LOGIN3, login: FixedCString::from_text(login), passwd: FixedCString::from_text(password), client_key: [1, 2, 3, 4] }.to_wire_bytes()
}

pub async fn failure_status(client: &mut TestClient) -> String {
    let failure = LoginFailure::decode(&mut &client.read(10).await[..]).unwrap();
    assert_eq!(failure.header, game_to_client::LOGIN_FAILURE);
    failure.status.to_text_lossy()
}

pub fn login2(login: &str, key: u32) -> Vec<u8> {
    Login2 { header: client_to_game::LOGIN2, login: FixedCString::from_text(login), login_key: key, client_key: [1, 2, 3, 4] }.to_wire_bytes()
}

/// Logs in by key and swallows the empire, phase and character list packets; the connection is in the select phase.
pub async fn enter_select_phase(client: &mut TestClient) -> LoginSuccess {
    enter_select_phase_as(client, "hero").await
}

pub async fn enter_select_phase_as(client: &mut TestClient, login: &str) -> LoginSuccess {
    complete_handshake(client).await;
    client.send(&login2(login, 111)).await;
    client.read(2).await;
    client.read(2).await;
    LoginSuccess::decode(&mut &client.read(<LoginSuccess as WireCodec>::WIRE_SIZE).await[..]).unwrap()
}

pub fn create_request(slot: u8, name: &str) -> Vec<u8> {
    PlayerCreate {
        header: client_to_game::CHARACTER_CREATE,
        index: slot,
        name: FixedCString::from_text(name),
        job: 0,
        shape: 0,
        mount: 71_300,
        pet: 53_348,
        costume_armor: 49_007,
        costume_hair: 49_008,
        costume_weapon: 40_192,
        ..PlayerCreate::default()
    }
    .to_wire_bytes()
}

/// Plays the select -> loading -> game transitions and returns the VID of the character.
pub async fn enter_game(client: &mut TestClient) -> u32 {
    enter_game_as(client, "hero").await
}

/// [`enter_game`] with another account of the fake db service.
pub async fn enter_game_as(client: &mut TestClient, login: &str) -> u32 {
    use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, ItemSet, MainCharacter, Points, SkillLevel};
    enter_select_phase_as(client, login).await;
    select_first_character(client).await;
    client.read(2).await; // loading phase
    let main = MainCharacter::decode(&mut &client.read(<MainCharacter as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    client.read(<Points as WireCodec>::WIRE_SIZE).await;
    client.read(<SkillLevel as WireCodec>::WIRE_SIZE).await;
    client.read(<ItemSet as WireCodec>::WIRE_SIZE).await; // the carried item
    client.read(<Points as WireCodec>::WIRE_SIZE).await; // points again
    client.send(&EnterGame { header: client_to_game::ENTERGAME }.to_wire_bytes()).await;
    client.read(2).await; // game phase
    client.read(<CharacterAdd as WireCodec>::WIRE_SIZE).await;
    client.read(<CharacterAdditionalInfo as WireCodec>::WIRE_SIZE).await;
    client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await;
    client.read(<Time as WireCodec>::WIRE_SIZE).await;
    client.read(<Channel as WireCodec>::WIRE_SIZE).await;
    main.vid
}

pub async fn select_first_character(client: &mut TestClient) {
    client.send(&PlayerSelect { header: client_to_game::CHARACTER_SELECT, index: 0, country: FixedCString::default() }.to_wire_bytes()).await;
}

/// A chat packet as the client sends it: fixed part, then the text with its terminator.
pub fn chat_request(kind: u8, text: &str) -> Vec<u8> {
    let fixed = <ClientChat as WireCodec>::WIRE_SIZE;
    let size = (fixed + text.len() + 1) as u16;
    let mut packet = ClientChat { header: client_to_game::CHAT, size, kind }.to_wire_bytes();
    packet.extend_from_slice(text.as_bytes());
    packet.push(0);
    packet
}

/// Reads one `GC_CHAT` packet and returns (kind, speaker vid, text).
pub async fn read_chat(client: &mut TestClient) -> (u8, u32, String) {
    use hyunasf_protocol::generated::game_to_client::Chat;
    let fixed = <Chat as WireCodec>::WIRE_SIZE;
    let head = Chat::decode(&mut &client.read(fixed).await[..]).unwrap();
    assert_eq!(head.header, game_to_client::CHAT);
    let text = client.read(usize::from(head.size) - fixed).await;
    (head.kind, head.id, String::from_utf8(text).unwrap())
}

/// The character of the account `collector`: the only one with a wardrobe, and with costumes to break.
pub const COLLECTOR_ID: u32 = 905;
/// An outfit, a second item of the same kind, an outfit the db service fails to break, two pet items and what changes the sex: id, cell, vnum.
pub const COLLECTOR_ITEMS: [(u32, u16, u32); 6] = [(801, 0, OUTFIT), (802, 1, OUTFIT), (803, 2, UNBREAKABLE_COSTUME), (804, 3, PET_SEAL), (805, 4, OTHER_PET_SEAL), (806, 5, SEX_CHANGE_CHARM)];
pub const OUTFIT: u32 = 41_003;
pub const UNBREAKABLE_COSTUME: u32 = 41_004;
pub const PET_SEAL: u32 = 57_581;
pub const OTHER_PET_SEAL: u32 = 57_582;
pub const SEX_CHANGE_CHARM: u32 = 71_048;

/// Item table entries for what the collector carries; the two pet items call these animals.
pub fn costume_tables(pet_vnum: u32, other_pet_vnum: u32) -> Vec<hyunasf_protocol::generated::tables::ItemTable> {
    use hyunasf_protocol::generated::constants::{COSTUME_BODY, ITEM_COSTUME, ITEM_PET, ITEM_QUEST, PET_PAY};
    use hyunasf_protocol::generated::tables::ItemTable;
    let costume = |vnum| ItemTable { vnum, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_BODY as u8, ..ItemTable::default() };
    let seal = |vnum, animal: u32| ItemTable { vnum, size: 1, kind: ITEM_PET as u8, sub_type: PET_PAY as u8, values: [animal as i32, 0, 0, 0, 0, 0], ..ItemTable::default() };
    vec![costume(OUTFIT), costume(UNBREAKABLE_COSTUME), seal(PET_SEAL, pet_vnum), seal(OTHER_PET_SEAL, other_pet_vnum), ItemTable { vnum: SEX_CHANGE_CHARM, size: 1, kind: ITEM_QUEST as u8, ..ItemTable::default() }]
}

/// Item table entries for the item tests: vnum 11 is a weapon for everybody, vnum 12 a weapon the fake warrior
/// may not use (the character of the fake db service is a warrior).
pub fn publish_weapons(context: &ServiceContext) {
    use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_WARRIOR, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::ItemTable;
    let weapon = |vnum: u32, anti_flags: u32| (vnum, ItemTable { vnum, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, anti_flags, ..ItemTable::default() });
    let items = [weapon(11, 0), weapon(12, ITEM_ANTIFLAG_WARRIOR)].into();
    context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items, ..hyunasf_game_service::boot_tables::BootTables::default() });
}

pub fn item_use(window: u8, cell: u16) -> Vec<u8> {
    ItemUse { header: client_to_game::ITEM_USE, cell: ItemPos { window_type: window, cell } }.to_wire_bytes()
}

/// Publishes boot tables where the fake character (`hero`, played from the account `hero`) is a game master
/// of the given level, and a stackable item (vnum 27001) with an item id range.
pub fn publish_game_master(context: &ServiceContext, authority: i32) {
    use hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE;
    use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable, ItemTable};
    let potion = ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    // The item the fake db service delivers with the character must be known, or it is left out.
    let delivered = ItemTable { vnum: 11, size: 1, ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items: [(27001, potion), (11, delivered)].into(), admins: vec![admin], item_id_range: Some(range), ..hyunasf_game_service::boot_tables::BootTables::default() });
}

/// Reads the three packets that make a character appear on a client and returns its vid and the update packet.
pub async fn read_appearance(client: &mut TestClient) -> (u32, hyunasf_protocol::generated::game_to_client::CharacterUpdate) {
    use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate};
    let add = CharacterAdd::decode(&mut &client.read(<CharacterAdd as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    let info = CharacterAdditionalInfo::decode(&mut &client.read(<CharacterAdditionalInfo as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    let update = CharacterUpdate::decode(&mut &client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((add.vid, info.vid, update.vid), (add.vid, add.vid, add.vid));
    (add.vid, update)
}

/// Two characters standing on the same spot: the first one in, then the second one.
pub async fn two_players_in_the_game() -> (TestClient, u32, TestClient, u32, Arc<ServiceContext>) {
    let (mut first, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let first_vid = enter_game(&mut first).await;
    let (mut second, _second_task) = attach_client(&context);
    let second_vid = enter_game(&mut second).await;
    assert_ne!(first_vid, second_vid);
    // Each sees the other one appear.
    assert_eq!(read_appearance(&mut first).await.0, second_vid);
    assert_eq!(read_appearance(&mut second).await.0, first_vid);
    (first, first_vid, second, second_vid, context)
}

/// Connects a Rust client core (`hyunasf-client`) to a fresh server-side connection of `context`.
pub fn attach_core_client(context: &Arc<ServiceContext>) -> hyunasf_client::transport::ServerConnection<DuplexStream> {
    let (socket, server_side) = tokio::io::duplex(64 * 1024);
    tokio::spawn(ClientConnection::new(server_side, Arc::clone(context), "192.0.2.7".into()).run());
    hyunasf_client::transport::ServerConnection::new(socket)
}

/// Brings a Rust client core all the way into the game as the fake account's character; returns the connection and
/// the character it plays. The loading-phase packets are consumed by [`hyunasf_client::transport::ServerConnection::enter_game`].
pub async fn enter_game_as_core(context: &Arc<ServiceContext>) -> (hyunasf_client::transport::ServerConnection<DuplexStream>, hyunasf_client::session::PlayedCharacter) {
    enter_game_as_core_with(context, "hero").await
}

/// [`enter_game_as_core`] with another account of the fake db service.
pub async fn enter_game_as_core_with(context: &Arc<ServiceContext>, login: &str) -> (hyunasf_client::transport::ServerConnection<DuplexStream>, hyunasf_client::session::PlayedCharacter) {
    let mut connection = attach_core_client(context);
    connection.handshake().await.unwrap();
    connection.login_with_key(login, 111).await.unwrap();
    let character = connection.select_character(0).await.unwrap();
    connection.enter_game().await.unwrap();
    (connection, character)
}

/// Waits (at most ten seconds) for the first server event `pick` accepts; other events are skipped.
pub async fn wait_for_event<S, T>(connection: &mut hyunasf_client::transport::ServerConnection<S>, mut pick: impl FnMut(hyunasf_client::events::ServerEvent) -> Option<T>) -> T
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if let Some(found) = pick(connection.next_event().await.unwrap()) {
                return found;
            }
        }
    })
    .await
    .expect("the expected server event never came")
}
