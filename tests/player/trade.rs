//! Trades between two players on the same core (`CG_EXCHANGE`).

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;

use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::game_events::headers::GAME_TO_DB_LOG;
use hyunasf_protocol::game_events::{GameEvent, GameEventKind, LogRecord};
use hyunasf_protocol::generated::client_to_game::{Exchange as ClientExchange, ItemDrop2, ItemMove, Move};
use hyunasf_protocol::generated::common_packets::Exchange;
use hyunasf_protocol::generated::constants::*;
use hyunasf_protocol::generated::game_to_client::{Chat, ItemDelDeprecated, ItemSet, Points};
use hyunasf_protocol::generated::tables::ItemTable;
use hyunasf_protocol::message_codec::MessageCodec;
use tokio::sync::mpsc::UnboundedReceiver;

/// The cell of the item every character of the fake db service carries.
const CARRIED_CELL: u16 = 6;
const HERO_ID: u32 = 900;

fn inventory_cell(cell: u16) -> ItemPos {
    ItemPos { window_type: 1, cell }
}

fn trade_request(sub_header: u32, value: i64) -> ClientExchange {
    ClientExchange { header: client_to_game::EXCHANGE, sub_header: sub_header as u8, arg1: value, ..ClientExchange::default() }
}

/// What a client is told, as far as these tests look at it.
#[derive(Debug, PartialEq)]
enum Told {
    /// Sub header, whether it is about the own side, the value.
    Trade(u32, bool, i64),
    Line(String),
    ItemGone(u16),
    /// Vnum and count.
    ItemThere(u32, i16),
    Gold(i64),
}

struct Trader {
    client: TestClient,
    vid: u32,
}

impl Trader {
    async fn send(&mut self, request: ClientExchange) {
        self.client.send(&request.to_wire_bytes()).await;
    }

    async fn lay_carried_item(&mut self, table_cell: u8) {
        self.send(ClientExchange { arg2: table_cell, pos: inventory_cell(CARRIED_CELL), ..trade_request(EXCHANGE_SUBHEADER_CG_ITEM_ADD, 0) }).await;
    }

    /// The next packet; a packet that never comes fails the test instead of hanging it.
    async fn told(&mut self) -> Told {
        let header = tokio::time::timeout(std::time::Duration::from_secs(8), self.client.read(1)).await.expect("a packet was expected")[0];
        macro_rules! rest {
            ($packet:ty) => {{
                let mut bytes = vec![header];
                bytes.extend(self.client.read(<$packet as WireCodec>::WIRE_SIZE - 1).await);
                <$packet>::decode(&mut &bytes[..]).unwrap()
            }};
        }
        match header {
            game_to_client::EXCHANGE => {
                let packet = rest!(Exchange);
                Told::Trade(u32::from(packet.sub_header), packet.is_me != 0, packet.arg1)
            }
            game_to_client::CHAT => {
                let head = rest!(Chat);
                let text = self.client.read(usize::from(head.size) - <Chat as WireCodec>::WIRE_SIZE).await;
                Told::Line(String::from_utf8(text).unwrap())
            }
            game_to_client::ITEM_DEL => Told::ItemGone(rest!(ItemDelDeprecated).cell.cell),
            game_to_client::ITEM_SET => {
                let packet = rest!(ItemSet);
                Told::ItemThere(packet.vnum, packet.count)
            }
            game_to_client::CHARACTER_POINTS => Told::Gold(rest!(Points).points[11]),
            other => panic!("packet {other} was not expected"),
        }
    }
}

async fn both_told(first: &mut Trader, second: &mut Trader, sub_header: u32, value: i64) {
    assert_eq!(first.told().await, Told::Trade(sub_header, true, value));
    assert_eq!(second.told().await, Told::Trade(sub_header, false, value));
}

/// `hero` and `neighbour` next to each other, and what the db service gets.
async fn hero_and_neighbour() -> (Trader, Trader, Arc<ServiceContext>, UnboundedReceiver<DbFrame>) {
    let (mut hero, context, frames) = connect_watching_the_db().await;
    // Vnum 11 may be given away; the characters carry three of it.
    context.tables.publish(BootTables { items: [(11, ItemTable { vnum: 11, size: 1, ..ItemTable::default() })].into(), ..BootTables::default() });
    let hero_vid = enter_game(&mut hero).await;
    let (mut neighbour, _task) = attach_client(&context);
    let neighbour_vid = enter_game_as(&mut neighbour, NEIGHBOUR_NAME).await;
    read_appearance(&mut hero).await;
    read_appearance(&mut neighbour).await;
    (Trader { client: hero, vid: hero_vid }, Trader { client: neighbour, vid: neighbour_vid }, context, frames)
}

/// The same with the windows open; the hero asked.
async fn trading() -> (Trader, Trader, Arc<ServiceContext>, UnboundedReceiver<DbFrame>) {
    let (mut hero, mut neighbour, context, frames) = hero_and_neighbour().await;
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_START, i64::from(neighbour.vid))).await;
    assert_eq!(hero.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_START, false, i64::from(neighbour.vid)));
    assert_eq!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_START, false, i64::from(hero.vid)));
    (hero, neighbour, context, frames)
}

/// What was stored and written down until both have left.
async fn stored(hero: Trader, neighbour: Trader, mut frames: UnboundedReceiver<DbFrame>) -> (Vec<PlayerItem>, Vec<u32>, HashMap<u32, i32>, Vec<GameEvent>) {
    drop((hero, neighbour));
    let (mut items, mut destroyed, mut gold, mut events, mut logouts) = (Vec::new(), Vec::new(), HashMap::new(), Vec::new(), 0);
    while logouts < 2 {
        let frame = tokio::time::timeout(std::time::Duration::from_secs(10), frames.recv()).await.expect("both leave").expect("the link is there");
        match frame.header {
            game_to_db::ITEM_SAVE => items.push(PlayerItem::decode(&mut &frame.payload[..]).unwrap()),
            game_to_db::ITEM_DESTROY => destroyed.push(u32::decode(&mut &frame.payload[..]).unwrap()),
            game_to_db::PLAYER_SAVE => {
                let table = PlayerTable::decode(&mut &frame.payload[..]).unwrap();
                gold.insert(table.id, table.gold);
            }
            GAME_TO_DB_LOG => {
                for record in Vec::<LogRecord>::from_message_bytes(&frame.payload).unwrap() {
                    if let LogRecord::Event { event } = record {
                        logouts += usize::from(event.kind == GameEventKind::Logout);
                        events.push(event);
                    }
                }
            }
            _ => {}
        }
    }
    (items, destroyed, gold, events)
}

#[tokio::test]
async fn an_item_changes_hands_for_gold() {
    let (mut hero, mut neighbour, _context, frames) = trading().await;
    hero.lay_carried_item(2).await;
    both_told(&mut hero, &mut neighbour, EXCHANGE_SUBHEADER_GC_ITEM_ADD, 11).await;
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_ELK_ADD, 1_200)).await;
    both_told(&mut neighbour, &mut hero, EXCHANGE_SUBHEADER_GC_GOLD_ADD, 1_200).await;
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_ACCEPT, 0)).await;
    both_told(&mut hero, &mut neighbour, EXCHANGE_SUBHEADER_GC_ACCEPT, 1).await;
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_ACCEPT, 0)).await;

    let end = Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0);
    assert_eq!([hero.told().await, hero.told().await], [Told::ItemGone(CARRIED_CELL), Told::Gold(1_200)]);
    assert_eq!([hero.told().await, hero.told().await], [Told::Line("[LS;900;neighbour]".into()), end]);
    assert_eq!([neighbour.told().await, neighbour.told().await], [Told::ItemThere(11, 3), Told::Gold(3_800)]);
    assert_eq!([neighbour.told().await, neighbour.told().await], [Told::Line("[LS;900;hero]".into()), Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0)]);

    // The item is the neighbour's now: its row changes the owner, nothing is deleted and nothing is made.
    let (items, destroyed, gold, events) = stored(hero, neighbour, frames).await;
    assert_eq!(items.iter().map(|item| (item.id, item.count, item.owner)).collect::<Vec<_>>(), [(77, 3, 904)]);
    assert!(destroyed.is_empty(), "{destroyed:?}");
    assert_eq!((gold[&HERO_ID], gold[&904]), (1_200, NEIGHBOUR_GOLD - 1_200));
    // Both sides are on record, as one action.
    let trades: Vec<&GameEvent> = events.iter().filter(|event| matches!(event.kind, GameEventKind::TradeGive | GameEventKind::TradeReceive)).collect();
    let of = |character_id| trades.iter().filter(|event| event.subject.character_id == character_id).map(|event| (event.kind, event.item.map(|item| (item.id, item.count)), event.gold_change, event.counterpart.as_ref().unwrap().character_id)).collect::<Vec<_>>();
    assert_eq!(of(HERO_ID), [(GameEventKind::TradeGive, Some((Some(77), 3)), None, 904), (GameEventKind::TradeReceive, None, Some(1_200), 904)]);
    assert_eq!(of(904), [(GameEventKind::TradeGive, None, Some(-1_200), HERO_ID), (GameEventKind::TradeReceive, Some((Some(77), 3)), None, HERO_ID)]);
    assert!(trades[0].operation_id.is_some() && trades.iter().all(|event| event.operation_id == trades[0].operation_id));
    assert!(trades.iter().all(|event| event.happened_at_ms == trades[0].happened_at_ms), "both sides tell the same time");
}

#[tokio::test]
async fn an_offered_item_is_not_used_moved_or_thrown_away_until_the_trade_is_over() {
    let (mut hero, mut neighbour, _context, _frames) = trading().await;
    hero.lay_carried_item(0).await;
    both_told(&mut hero, &mut neighbour, EXCHANGE_SUBHEADER_GC_ITEM_ADD, 11).await;
    let move_away = ItemMove { header: client_to_game::ITEM_MOVE, cell: inventory_cell(CARRIED_CELL), cell_to: inventory_cell(9), count: 0 }.to_wire_bytes();
    hero.client.send(&move_away).await;
    hero.client.send(&item_use(1, CARRIED_CELL)).await;
    hero.client.send(&ItemDrop2 { header: client_to_game::ITEM_DROP2, cell: inventory_cell(CARRIED_CELL), gold: 0, count: 1 }.to_wire_bytes()).await;
    hero.client.send(&hyunasf_protocol::generated::client_to_game::ItemDestroy { header: client_to_game::ITEM_DESTROY, cell: inventory_cell(CARRIED_CELL) }.to_wire_bytes()).await;
    // The first answer is the one to the cancel: nothing happened to the item.
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_CANCEL, 0)).await;
    assert_eq!(hero.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0));
    assert_eq!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0));
    hero.client.send(&move_away).await;
    assert_eq!([hero.told().await, hero.told().await], [Told::ItemGone(CARRIED_CELL), Told::ItemThere(11, 3)]);
}

#[tokio::test]
async fn a_deal_that_one_side_cannot_keep_changes_nothing_on_either_side() {
    let (mut hero, mut neighbour, context, frames) = trading().await;
    hero.lay_carried_item(0).await;
    both_told(&mut hero, &mut neighbour, EXCHANGE_SUBHEADER_GC_ITEM_ADD, 11).await;
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_ELK_ADD, 5_000)).await;
    both_told(&mut neighbour, &mut hero, EXCHANGE_SUBHEADER_GC_GOLD_ADD, 5_000).await;
    // The gold it promised goes to the ground.
    neighbour.client.send(&ItemDrop2 { header: client_to_game::ITEM_DROP2, cell: inventory_cell(0), gold: 100, count: 0 }.to_wire_bytes()).await;
    let ground = <hyunasf_protocol::generated::game_to_client::ItemGroundAdd as WireCodec>::WIRE_SIZE;
    hero.client.read(ground).await;
    let _ = neighbour.told().await;
    let _ = neighbour.told().await;
    neighbour.client.read(ground).await;
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_ACCEPT, 0)).await;
    both_told(&mut neighbour, &mut hero, EXCHANGE_SUBHEADER_GC_ACCEPT, 1).await;
    // The hero's side is fine, the other connection refuses.
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_ACCEPT, 0)).await;
    assert_eq!([hero.told().await, hero.told().await], [Told::Line("[LS;898]".into()), Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0)]);
    assert_eq!([neighbour.told().await, neighbour.told().await], [Told::Line("[LS;897]".into()), Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0)]);
    assert!(!context.trades.lock().unwrap().is_trading(hero.vid));
    let (items, _, gold, _) = stored(hero, neighbour, frames).await;
    assert_eq!((items.len(), gold[&HERO_ID], gold[&904]), (0, 0, 4_900));
}

#[tokio::test]
async fn who_leaves_or_walks_away_ends_the_trade() {
    let (mut hero, mut neighbour, context, _frames) = trading().await;
    hero.client.send(&Move { header: client_to_game::MOVE, func: 1, x: 2_500, y: 1_000, ..Move::default() }.to_wire_bytes()).await;
    assert_eq!(hero.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0));
    neighbour.client.read(<hyunasf_protocol::generated::game_to_client::Move as WireCodec>::WIRE_SIZE).await;
    assert_eq!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0));
    // Too far to ask again; close enough it works, and the other one hears of a lost connection.
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_START, i64::from(neighbour.vid))).await;
    hero.client.send(&Move { header: client_to_game::MOVE, func: 1, x: 1_500, y: 1_000, ..Move::default() }.to_wire_bytes()).await;
    neighbour.client.read(<hyunasf_protocol::generated::game_to_client::Move as WireCodec>::WIRE_SIZE).await;
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_START, i64::from(hero.vid))).await;
    assert!(matches!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_START, ..)));
    let hero_vid = hero.vid;
    drop(hero);
    assert_eq!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_END, false, 0));
    assert!(!context.trades.lock().unwrap().is_trading(hero_vid));
}

#[tokio::test]
async fn who_refuses_trades_is_not_bothered() {
    let (mut hero, mut neighbour, _context, _frames) = hero_and_neighbour().await;
    neighbour.client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/setblockmode 1")).await;
    assert_eq!(neighbour.told().await, Told::Line("setblockmode 1".into()));
    hero.send(trade_request(EXCHANGE_SUBHEADER_CG_START, i64::from(neighbour.vid))).await;
    assert_eq!(hero.told().await, Told::Line("[LS;896]".into()));
    // Refusing trades keeps nobody from asking for one.
    neighbour.send(trade_request(EXCHANGE_SUBHEADER_CG_START, i64::from(hero.vid))).await;
    assert!(matches!(neighbour.told().await, Told::Trade(EXCHANGE_SUBHEADER_GC_START, ..)));
}
