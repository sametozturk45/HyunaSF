//! The storages of an account: the safebox and the mall.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::time::Duration;

use hyunasf_protocol::game_events::{EventItem, GameEventKind, LogRecord, headers::GAME_TO_DB_LOG};
use hyunasf_protocol::generated::client_to_game::{Exchange, SafeboxCheckin, SafeboxCheckout, SafeboxSize};
use hyunasf_protocol::generated::constants::EXCHANGE_SUBHEADER_CG_START;
use hyunasf_protocol::generated::game_to_client::ItemDelDeprecated;
use hyunasf_protocol::message_codec::MessageCodec;
use tokio::sync::mpsc::UnboundedReceiver;

const ACCOUNT_ID: u32 = 5;
const HERO_ID: u32 = 900;
const CARRIED_ITEM_ID: u32 = 77;
const CARRIED_CELL: u16 = 6;

fn inventory_cell(cell: u16) -> ItemPos {
    ItemPos { window_type: 1, cell }
}

async fn command(client: &mut TestClient, text: &str) {
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, text)).await;
}

async fn put_carried_item(client: &mut TestClient, safe_pos: u8) {
    client.send(&SafeboxCheckin { header: client_to_game::SAFEBOX_CHECKIN, safe_pos, item_pos: inventory_cell(CARRIED_CELL) }.to_wire_bytes()).await;
}

async fn take_out(client: &mut TestClient, header: u8, safe_pos: u8, cell: u16) {
    client.send(&SafeboxCheckout { header, safe_pos, item_pos: inventory_cell(cell) }.to_wire_bytes()).await;
}

/// The next packet has to be the opening of a window; returns its rows.
async fn read_opening(client: &mut TestClient, header: u8) -> u8 {
    let opened = SafeboxSize::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(opened.header, header);
    opened.size
}

async fn read_item(client: &mut TestClient) -> ItemSet {
    ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap()
}

async fn read_removal(client: &mut TestClient) -> u16 {
    let removed = ItemDelDeprecated::decode(&mut &client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(removed.header, game_to_client::ITEM_DEL);
    removed.cell.cell
}

/// What has to come within a few seconds; without it the test fails instead of hanging.
async fn soon<T>(answer: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), answer).await.expect("an answer was expected")
}

/// The next chat line and its kind.
async fn read_line(client: &mut TestClient) -> (u8, String) {
    let (kind, _, text) = soon(read_chat(client)).await;
    (kind, text)
}

fn info(text: &str) -> (u8, String) {
    (chat::CHAT_TYPE_INFO, text.to_string())
}

fn client_command(text: &str) -> (u8, String) {
    (chat::CHAT_TYPE_COMMAND, text.to_string())
}

async fn hero() -> (TestClient, u32, Arc<ServiceContext>, UnboundedReceiver<DbFrame>) {
    let (mut client, context, frames) = connect_watching_the_db().await;
    publish_game_master(&context, 0);
    let vid = enter_game(&mut client).await;
    (client, vid, context, frames)
}

/// The next frame with this header the db service gets.
async fn frame_of(frames: &mut UnboundedReceiver<DbFrame>, header: u8) -> DbFrame {
    loop {
        let frame = soon(frames.recv()).await.unwrap();
        if frame.header == header {
            return frame;
        }
    }
}

async fn saved_item(frames: &mut UnboundedReceiver<DbFrame>) -> PlayerItem {
    PlayerItem::decode(&mut &frame_of(frames, game_to_db::ITEM_SAVE).await.payload[..]).unwrap()
}

/// The next `count` events about an item that the log database gets: what happened, to whom and to which item.
async fn logged_items(frames: &mut UnboundedReceiver<DbFrame>, count: usize) -> Vec<(GameEventKind, u32, EventItem)> {
    let mut logged = Vec::new();
    while logged.len() < count {
        let records = Vec::<LogRecord>::from_message_bytes(&frame_of(frames, GAME_TO_DB_LOG).await.payload).unwrap();
        logged.extend(records.into_iter().filter_map(|record| match record {
            LogRecord::Event { event } => event.item.map(|item| (event.kind, event.subject.character_id, item)),
            LogRecord::Chat { .. } => None,
        }));
    }
    logged
}

#[tokio::test]
async fn what_goes_into_a_storage_and_comes_out_is_on_record() {
    let (mut client, _, _context, mut frames) = hero().await;
    command(&mut client, "/safebox_open").await;
    read_opening(&mut client, game_to_client::SAFEBOX_SIZE).await;
    // The first one has no room beside the grid: what is refused did not happen.
    put_carried_item(&mut client, 200).await;
    assert_eq!(read_line(&mut client).await, info("[LS;666]"));
    put_carried_item(&mut client, 2).await;
    take_out(&mut client, client_to_game::SAFEBOX_CHECKOUT, 2, 20).await;
    command(&mut client, "/mall_open").await;
    // The answer of the db service comes on another way than the packets of the client.
    tokio::time::sleep(Duration::from_millis(200)).await;
    take_out(&mut client, client_to_game::MALL_CHECKOUT, 0, 0).await;

    let carried = EventItem { id: Some(CARRIED_ITEM_ID), vnum: 11, count: 3 };
    let bought = EventItem { id: Some(MALL_ITEM_ID), vnum: 27001, count: 5 };
    let expected = [(GameEventKind::SafeboxPut, HERO_ID, carried), (GameEventKind::SafeboxGet, HERO_ID, carried), (GameEventKind::MallGet, HERO_ID, bought)];
    assert_eq!(logged_items(&mut frames, 3).await, expected);
}

#[tokio::test]
async fn an_item_goes_into_the_safebox_is_moved_there_and_comes_back() {
    let (mut client, _, _context, mut frames) = hero().await;
    command(&mut client, "/safebox_open").await;
    assert_eq!(read_opening(&mut client, game_to_client::SAFEBOX_SIZE).await, 9);

    put_carried_item(&mut client, 2).await;
    assert_eq!(read_removal(&mut client).await, CARRIED_CELL);
    let stored = read_item(&mut client).await;
    assert_eq!((stored.header, stored.cell.window_type, stored.cell.cell, stored.vnum, stored.count), (game_to_client::SAFEBOX_SET, 3, 2, 11, 3));
    let saved = saved_item(&mut frames).await;
    assert_eq!((saved.id, saved.window, saved.pos, saved.owner), (CARRIED_ITEM_ID, 3, 2, ACCOUNT_ID));

    let safebox_cell = |cell| ItemPos { window_type: 3, cell };
    client.send(&ItemMove { header: client_to_game::SAFEBOX_ITEM_MOVE, cell: safebox_cell(2), cell_to: safebox_cell(8), count: 0 }.to_wire_bytes()).await;
    assert_eq!(client.read(2).await, [game_to_client::SAFEBOX_DEL, 2]);
    assert_eq!(read_item(&mut client).await.cell, safebox_cell(8));
    assert_eq!(saved_item(&mut frames).await.pos, 8);

    take_out(&mut client, client_to_game::SAFEBOX_CHECKOUT, 8, 20).await;
    assert_eq!(client.read(2).await, [game_to_client::SAFEBOX_DEL, 8]);
    let back = read_item(&mut client).await;
    assert_eq!((back.header, back.cell, back.count), (game_to_client::ITEM_SET, inventory_cell(20), 3));
    let saved = saved_item(&mut frames).await;
    assert_eq!((saved.id, saved.window, saved.pos, saved.owner), (CARRIED_ITEM_ID, 1, 20, HERO_ID));
    assert_eq!(frame_of(&mut frames, game_to_db::ITEM_FLUSH).await.payload[..], CARRIED_ITEM_ID.to_le_bytes());

    command(&mut client, "/safebox_close").await;
    assert_eq!(read_line(&mut client).await, client_command("CloseSafebox"));
    // It is closed: nothing is taken any more, and it does not open again at once.
    client.send(&SafeboxCheckin { header: client_to_game::SAFEBOX_CHECKIN, safe_pos: 0, item_pos: inventory_cell(20) }.to_wire_bytes()).await;
    command(&mut client, "/safebox_open").await;
    assert_eq!(read_line(&mut client).await, info("[LS;528]"));
}

#[tokio::test]
async fn what_was_stored_is_there_for_the_next_character_of_the_account() {
    let (mut client, _, context, _frames) = hero().await;
    command(&mut client, "/safebox_open").await;
    read_opening(&mut client, game_to_client::SAFEBOX_SIZE).await;
    put_carried_item(&mut client, 2).await;
    read_removal(&mut client).await;
    read_item(&mut client).await;
    drop(client);

    let (mut other, _task) = attach_client(&context);
    enter_game_as(&mut other, NEIGHBOUR_NAME).await;
    command(&mut other, "/safebox_open").await;
    read_opening(&mut other, game_to_client::SAFEBOX_SIZE).await;
    let found = read_item(&mut other).await;
    assert_eq!((found.header, found.cell.cell, found.vnum), (game_to_client::SAFEBOX_SET, 2, 11));
}

#[tokio::test(start_paused = true)]
async fn an_account_with_a_password_is_asked_for_it() {
    let (mut client, _, _context, _frames) = hero().await;
    command(&mut client, "/safebox_change_password 000000 toolong").await;
    assert_eq!(read_line(&mut client).await, info("[LS;526]"));
    command(&mut client, "/safebox_change_password 111111 secret").await;
    assert_eq!(read_line(&mut client).await, info("[LS;775]"));
    // Nobody told this connection: it finds out when the default password does not open the mall.
    command(&mut client, "/safebox_change_password 000000 secret").await;
    assert_eq!(read_line(&mut client).await, info("[LS;774]"));

    command(&mut client, "/safebox_open").await;
    assert_eq!(read_line(&mut client).await, client_command("ShowMeSafeboxPassword"));
    command(&mut client, "/safebox_password guess").await;
    assert_eq!(client.read(1).await, [game_to_client::SAFEBOX_WRONG_PASSWORD]);
    command(&mut client, "/safebox_password secret").await;
    assert_eq!(read_line(&mut client).await, info("[LS;528]"));
    tokio::time::sleep(Duration::from_secs(10)).await;
    command(&mut client, "/safebox_password secret").await;
    // The natural recovery may speak up meanwhile.
    loop {
        let header = client.read(1).await[0];
        if header == game_to_client::SAFEBOX_SIZE {
            break assert_eq!(client.read(1).await, [9]);
        }
        assert_eq!(header, game_to_client::CHARACTER_POINT_CHANGE);
        client.read(<hyunasf_protocol::generated::game_to_client::PointChange as WireCodec>::WIRE_SIZE - 1).await;
    }
}

#[tokio::test]
async fn a_password_nobody_knew_of_is_found_out_when_the_storage_is_opened() {
    let (mut client, _, context, _frames) = hero().await;
    command(&mut client, "/safebox_change_password 000000 secret").await;
    read_line(&mut client).await;
    drop(client);
    let (mut client, _task) = attach_client(&context);
    enter_game(&mut client).await;
    command(&mut client, "/mall_open").await;
    assert_eq!(read_line(&mut client).await, client_command("ShowMeMallPassword"));
    command(&mut client, "/mall_password secret").await;
    assert_eq!(read_opening(&mut client, game_to_client::MALL_OPEN).await, 27);
}

#[tokio::test]
async fn the_mall_gives_but_does_not_take() {
    let (mut client, _, _context, mut frames) = hero().await;
    command(&mut client, "/mall_open").await;
    assert_eq!(read_opening(&mut client, game_to_client::MALL_OPEN).await, 27);
    let waiting = read_item(&mut client).await;
    assert_eq!((waiting.header, waiting.cell.window_type, waiting.vnum, waiting.count), (game_to_client::MALL_SET, 4, 27001, 5));

    // The safebox is not open, so there is nowhere to put the item; the next answer is about the potions.
    put_carried_item(&mut client, 5).await;
    take_out(&mut client, client_to_game::MALL_CHECKOUT, 0, CARRIED_CELL).await;
    take_out(&mut client, client_to_game::MALL_CHECKOUT, 0, 0).await;
    assert_eq!(client.read(2).await, [game_to_client::MALL_DEL, 0]);
    assert_eq!(read_item(&mut client).await.cell, inventory_cell(0));
    let saved = saved_item(&mut frames).await;
    assert_eq!((saved.id, saved.window, saved.owner), (MALL_ITEM_ID, 1, HERO_ID));
    command(&mut client, "/mall_close").await;
    assert_eq!(read_line(&mut client).await, client_command("CloseMall"));
}

#[tokio::test]
async fn nobody_trades_with_an_open_safebox() {
    let (mut hero, hero_vid, context, _frames) = hero().await;
    let (mut neighbour, _task) = attach_client(&context);
    let neighbour_vid = enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    read_appearance(&mut hero).await;
    read_appearance(&mut neighbour).await;
    command(&mut hero, "/safebox_open").await;
    read_opening(&mut hero, game_to_client::SAFEBOX_SIZE).await;

    let ask = |vid: u32| Exchange { header: client_to_game::EXCHANGE, sub_header: EXCHANGE_SUBHEADER_CG_START as u8, arg1: i64::from(vid), ..Exchange::default() }.to_wire_bytes();
    hero.send(&ask(neighbour_vid)).await;
    assert_eq!(read_line(&mut hero).await, info("[LS;664]"));
    neighbour.send(&ask(hero_vid)).await;
    assert_eq!(read_line(&mut neighbour).await, info("[LS;895]"));

    command(&mut hero, "/safebox_close").await;
    assert_eq!(read_line(&mut hero).await, client_command("CloseSafebox"));
    neighbour.send(&ask(hero_vid)).await;
    assert_eq!(neighbour.read(1).await, [game_to_client::EXCHANGE]);
}

#[tokio::test]
async fn the_safebox_does_not_open_during_a_trade() {
    let (mut hero, _, context, _frames) = hero().await;
    let (mut neighbour, _task) = attach_client(&context);
    let neighbour_vid = enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    read_appearance(&mut hero).await;
    hero.send(&Exchange { header: client_to_game::EXCHANGE, sub_header: EXCHANGE_SUBHEADER_CG_START as u8, arg1: i64::from(neighbour_vid), ..Exchange::default() }.to_wire_bytes()).await;
    hero.read(<hyunasf_protocol::generated::common_packets::Exchange as WireCodec>::WIRE_SIZE).await;
    command(&mut hero, "/safebox_open").await;
    assert_eq!(read_line(&mut hero).await, info("[LS;773]"));
}

#[tokio::test]
async fn the_safebox_of_somebody_who_dies_closes() {
    let (mut client, vid, context, _frames) = hero().await;
    command(&mut client, "/safebox_open").await;
    read_opening(&mut client, game_to_client::SAFEBOX_SIZE).await;
    context.world.player_snapshots().into_iter().find(|player| player.vid == vid).expect("in the game").vitals.take_damage(1_000_000).expect("alive before");
    assert_eq!(read_line(&mut client).await, client_command("CloseSafebox"));
    // The dead open none either: the next answer is about the mall, which does not mind.
    command(&mut client, "/safebox_open").await;
    command(&mut client, "/mall_open").await;
    read_opening(&mut client, game_to_client::MALL_OPEN).await;
}

#[tokio::test]
async fn an_elixir_that_is_switched_on_stays_with_the_character() {
    use hyunasf_client::events::ServerEvent;
    use hyunasf_game_service::boot_tables::BootTables;
    use hyunasf_protocol::generated::tables::ItemTable;
    const ELIXIR: u32 = 72_723;
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    publish_game_master(&context, 5);
    let mut elixir = ItemTable { vnum: ELIXIR, size: 1, ..ItemTable::default() };
    elixir.values[0] = 1_000;
    let admins = context.tables.current().unwrap().admins.clone();
    context.tables.publish(BootTables { items: [(ELIXIR, elixir)].into(), admins, ..BootTables::default() });
    let (mut connection, _hero) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/item {ELIXIR}"))).await.unwrap();
    connection.send(&item_use(1, 0)).await.unwrap();
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/safebox_open")).await.unwrap();
    // The answer of the db service comes on another way than the packets of the client.
    tokio::time::sleep(Duration::from_millis(200)).await;
    connection.send(&SafeboxCheckin { header: client_to_game::SAFEBOX_CHECKIN, safe_pos: 0, item_pos: inventory_cell(0) }.to_wire_bytes()).await.unwrap();
    let line = wait_for_event(&mut connection, |event| match event {
        ServerEvent::Chat(line) if line.text.starts_with("[LS;") => Some(line.text),
        _ => None,
    });
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), line).await.expect("a refusal"), "[LS;667]");
}
