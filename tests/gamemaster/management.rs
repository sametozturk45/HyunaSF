//! Orders of a management tool, as the db service sends them, carried out on a character in the game.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_game_service::management::receive_order;
use hyunasf_protocol::game_events::PresenceChange;
use hyunasf_protocol::game_events::headers::GAME_TO_DB_PRESENCE;
use hyunasf_protocol::generated::game_to_client::{ItemSet, Points};
use hyunasf_protocol::management::headers::{DB_TO_GAME_ORDER, GAME_TO_DB_ORDER_ANSWER};
use hyunasf_protocol::generated::tables::PlayerItemAttribute;
use hyunasf_protocol::management::{BiologistChange, BiologistMission, BiologistProgress, CharacterOrder, CoreAnswer, CoreOrder, HandledItem, ItemBonus, ItemEdit, ItemGift, ManagementFailure, MoneyChange};
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use tokio::sync::mpsc::UnboundedReceiver;

/// The character of the fake db service.
const HERO: u32 = 900;
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

fn order(context: &ServiceContext, number: u32, order: &CoreOrder) {
    receive_order(context, &DbFrame { header: DB_TO_GAME_ORDER, handle: number, payload: Bytes::from(order.to_message_bytes()) });
}

fn to_hero(context: &ServiceContext, number: u32, what: CharacterOrder) {
    order(context, number, &CoreOrder::ToCharacter { player_id: HERO, order: what });
}

/// Vnum 11, which the character carries on cell 6 (item 77), is a sword with two sockets, 28430 a stone.
fn publish_sword_and_stone(context: &ServiceContext) {
    use hyunasf_protocol::generated::constants::{ITEM_METIN, ITEM_WEAPON, WEARABLE_WEAPON};
    use hyunasf_protocol::generated::tables::ItemTable;
    let sword = ItemTable { vnum: 11, size: 1, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, gain_socket_pct: 2, ..ItemTable::default() };
    let stone = ItemTable { vnum: 28430, size: 1, kind: ITEM_METIN as u8, ..ItemTable::default() };
    context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items: [(11, sword), (28430, stone)].into(), ..Default::default() });
}

async fn next_points(client: &mut TestClient) -> Points {
    let bytes = tokio::time::timeout(PATIENCE, client.read(<Points as WireCodec>::WIRE_SIZE)).await.expect("the points were not sent");
    Points::decode(&mut &bytes[..]).unwrap()
}

/// The answer to the order `number` and the headers the db service got before it.
async fn answer_to(frames: &mut UnboundedReceiver<DbFrame>, number: u32) -> (CoreAnswer, Vec<u8>) {
    let mut before = Vec::new();
    loop {
        let frame = tokio::time::timeout(PATIENCE, frames.recv()).await.expect("no answer came").unwrap();
        if frame.header == GAME_TO_DB_ORDER_ANSWER {
            assert_eq!(frame.handle, number);
            return (CoreAnswer::from_message_bytes(&frame.payload).unwrap(), before);
        }
        before.push(frame.header);
    }
}

#[tokio::test]
async fn a_given_item_appears_at_once_and_is_stored_before_the_answer() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_game_master(&context, 0);
    enter_game(&mut client).await;
    to_hero(&context, 1, CharacterOrder::GiveItem { gift: ItemGift { vnum: 27001, count: 25, ..ItemGift::default() } });
    let shown = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((shown.header, shown.vnum, shown.count), (game_to_client::ITEM_SET, 27001, 25));
    let (answer, before) = answer_to(&mut frames, 1).await;
    assert_eq!(answer, CoreAnswer::ItemGiven { item: HandledItem { item_id: 5000, vnum: 27001, count: 25 } });
    assert_eq!(before.last(), Some(&game_to_db::ITEM_SAVE));
}

#[tokio::test]
async fn an_item_is_taken_away_once() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    to_hero(&context, 1, CharacterOrder::RemoveItem { item_id: 77 });
    let (answer, before) = answer_to(&mut frames, 1).await;
    assert_eq!(answer, CoreAnswer::ItemRemoved { item: HandledItem { item_id: 77, vnum: 11, count: 3 } });
    assert_eq!(before.last(), Some(&game_to_db::ITEM_DESTROY));
    to_hero(&context, 2, CharacterOrder::RemoveItem { item_id: 77 });
    assert_eq!(answer_to(&mut frames, 2).await.0, CoreAnswer::Failed { failure: ManagementFailure::ItemNotFound });
}

#[tokio::test]
async fn the_new_purse_is_shown_and_stored_before_the_answer() {
    use hyunasf_game_service::point_types::{POINT_CHEQUE, POINT_GOLD};
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    to_hero(&context, 1, CharacterOrder::SetMoney { gold: Some(1_234), cheque: Some(5) });
    let points = Points::decode(&mut &client.read(<Points as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((points.points[POINT_GOLD], points.points[POINT_CHEQUE]), (1_234, 5));
    let (answer, before) = answer_to(&mut frames, 1).await;
    assert_eq!(answer, CoreAnswer::MoneySet { money: MoneyChange { gold_before: 0, cheque_before: 0, gold: 1_234, cheque: 5 } });
    assert_eq!(before.last(), Some(&game_to_db::PLAYER_SAVE));
}

#[tokio::test]
async fn a_kicked_character_is_stored_and_leaves_the_game() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    to_hero(&context, 1, CharacterOrder::Kick);
    let (answer, before) = answer_to(&mut frames, 1).await;
    assert_eq!((answer, before.last()), (CoreAnswer::Kicked, Some(&game_to_db::PLAYER_SAVE)));
    let left = async {
        loop {
            let frame = frames.recv().await.unwrap();
            if frame.header == GAME_TO_DB_PRESENCE {
                return PresenceChange::from_message_bytes(&frame.payload).unwrap();
            }
        }
    };
    assert_eq!(tokio::time::timeout(PATIENCE, left).await.unwrap(), PresenceChange::Left { player_id: HERO });
    to_hero(&context, 2, CharacterOrder::Kick);
    assert_eq!(answer_to(&mut frames, 2).await.0, CoreAnswer::Failed { failure: ManagementFailure::NotInGame });
}

#[tokio::test]
async fn an_announcement_reaches_everybody_and_nobody_when_the_core_is_empty() {
    use hyunasf_protocol::generated::game_to_client::Chat;
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    let announcement = CoreOrder::Announce { text: b"Bak\xfdm".to_vec() };
    order(&context, 1, &announcement);
    assert_eq!(answer_to(&mut frames, 1).await.0, CoreAnswer::Announced { reached: 0 });
    enter_game(&mut client).await;
    order(&context, 2, &announcement);
    assert_eq!(answer_to(&mut frames, 2).await.0, CoreAnswer::Announced { reached: 1 });
    let head = Chat::decode(&mut &client.read(<Chat as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    let text = client.read(usize::from(head.size) - <Chat as WireCodec>::WIRE_SIZE).await;
    assert_eq!((head.kind, &text[..5]), (chat::CHAT_TYPE_NOTICE, &b"Bak\xfdm"[..]));
}

#[tokio::test]
async fn an_order_nobody_understands_is_answered_too() {
    let (_client, context, mut frames) = connect_watching_the_db().await;
    receive_order(&context, &DbFrame { header: DB_TO_GAME_ORDER, handle: 9, payload: Bytes::from_static(&[250]) });
    assert_eq!(answer_to(&mut frames, 9).await.0, CoreAnswer::Failed { failure: ManagementFailure::Internal });
}

#[tokio::test]
async fn an_edited_item_changes_at_once_and_is_stored_before_the_answer() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_sword_and_stone(&context);
    enter_game(&mut client).await;
    let edit = ItemEdit { count: Some(1), bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }]), stones: Some(vec![28430, 0]) };
    to_hero(&context, 1, CharacterOrder::EditItem { item_id: 77, edit });
    let shown = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((shown.header, shown.cell.cell, shown.vnum, shown.count, shown.sockets[0]), (game_to_client::ITEM_SET, 6, 11, 1, 28430));
    let mut saved = None;
    let answer = loop {
        let frame = tokio::time::timeout(PATIENCE, frames.recv()).await.expect("no answer came").unwrap();
        match frame.header {
            GAME_TO_DB_ORDER_ANSWER => break CoreAnswer::from_message_bytes(&frame.payload).unwrap(),
            game_to_db::ITEM_SAVE => saved = Some(PlayerItem::decode(&mut &frame.payload[..]).unwrap()),
            _ => {}
        }
    };
    let CoreAnswer::ItemEdited { before, item } = answer else { panic!("{answer:?}") };
    assert_eq!((before.count, before.bonuses.len(), before.sockets[0]), (3, 0, 0));
    assert_eq!((item.item_id, item.vnum, item.count, item.sockets[0]), (77, 11, 1, 28430));
    assert_eq!(item.bonuses, [ItemBonus { kind: 1, value: 2000 }]);
    let saved = saved.expect("stored before the answer");
    assert_eq!((saved.id, saved.count, saved.sockets[0], &saved.attr[0]), (77, 1, 28430, &PlayerItemAttribute { kind: 1, value: 2000 }));
}

#[tokio::test]
async fn the_points_follow_a_worn_item_that_is_edited() {
    use hyunasf_game_service::point_types::POINT_MAX_HP;
    use hyunasf_protocol::generated::game_to_client::{CharacterUpdate, ItemDelDeprecated};
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_sword_and_stone(&context);
    enter_game(&mut client).await;
    client.send(&item_use(1, 6)).await;
    client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await;
    client.read(<ItemSet as WireCodec>::WIRE_SIZE).await;
    client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await;

    let give_health = |value| CharacterOrder::EditItem { item_id: 77, edit: ItemEdit { bonuses: Some(vec![ItemBonus { kind: 1, value }]), ..ItemEdit::default() } };
    to_hero(&context, 1, give_health(2000));
    client.read(<ItemSet as WireCodec>::WIRE_SIZE).await;
    let more = next_points(&mut client).await.points[POINT_MAX_HP];
    assert!(matches!(answer_to(&mut frames, 1).await.0, CoreAnswer::ItemEdited { .. }));
    to_hero(&context, 2, give_health(500));
    client.read(<ItemSet as WireCodec>::WIRE_SIZE).await;
    assert_eq!(more - next_points(&mut client).await.points[POINT_MAX_HP], 1500);
}

#[tokio::test]
async fn an_edit_that_is_refused_changes_nothing() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_sword_and_stone(&context);
    enter_game(&mut client).await;
    let edit = |item_id, stone| CharacterOrder::EditItem { item_id, edit: ItemEdit { count: Some(1), stones: Some(vec![stone]), ..ItemEdit::default() } };
    to_hero(&context, 1, edit(77, 11));
    let (answer, before) = answer_to(&mut frames, 1).await;
    assert_eq!(answer, CoreAnswer::Failed { failure: ManagementFailure::NotAStone { vnum: 11 } });
    assert!(!before.contains(&game_to_db::ITEM_SAVE));
    to_hero(&context, 2, edit(78, 28430));
    assert_eq!(answer_to(&mut frames, 2).await.0, CoreAnswer::Failed { failure: ManagementFailure::ItemNotFound });
    // The item is still the three it was.
    to_hero(&context, 3, CharacterOrder::RemoveItem { item_id: 77 });
    assert_eq!(answer_to(&mut frames, 3).await.0, CoreAnswer::ItemRemoved { item: HandledItem { item_id: 77, vnum: 11, count: 3 } });
}

#[tokio::test]
async fn an_item_of_a_character_that_is_not_here_is_edited_by_the_same_rules() {
    let (_client, context, mut frames) = connect_watching_the_db().await;
    let prepare = |stone| CoreOrder::PrepareEdit { item: Packed(PlayerItem { id: 9, vnum: 11, count: 1, ..PlayerItem::default() }), edit: ItemEdit { stones: Some(vec![stone]), ..ItemEdit::default() } };
    order(&context, 1, &prepare(28430));
    assert_eq!(answer_to(&mut frames, 1).await.0, CoreAnswer::Failed { failure: ManagementFailure::CharacterBusy }, "the tables are not here yet");
    publish_sword_and_stone(&context);
    order(&context, 2, &prepare(28430));
    let CoreAnswer::EditPrepared { row: Packed(row) } = answer_to(&mut frames, 2).await.0 else { panic!("a row was expected") };
    assert_eq!((row.id, row.sockets[0]), (9, 28430));
    order(&context, 3, &prepare(11));
    assert_eq!(answer_to(&mut frames, 3).await.0, CoreAnswer::Failed { failure: ManagementFailure::NotAStone { vnum: 11 } });
}

#[tokio::test]
async fn the_progress_with_the_biologist_is_stored_before_the_answer() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    enter_game(&mut client).await;
    let missions = vec![BiologistMission { number: 0, item_count: 10 }, BiologistMission { number: 1, item_count: 15 }];
    let set = |mission, collected| CharacterOrder::SetBiologist { change: BiologistChange { mission, collected, end_wait: false }, missions: missions.clone() };
    to_hero(&context, 1, set(Some(1), Some(3)));
    let (answer, before) = answer_to(&mut frames, 1).await;
    let progress = BiologistProgress { mission: 1, collected: 3, ready_at: 0 };
    assert_eq!(answer, CoreAnswer::BiologistSet { before: BiologistProgress { mission: 0, collected: 0, ready_at: 0 }, progress });
    assert_eq!(before.last(), Some(&game_to_db::PLAYER_SAVE));
    to_hero(&context, 2, set(None, Some(15)));
    assert_eq!(answer_to(&mut frames, 2).await.0, CoreAnswer::Failed { failure: ManagementFailure::BadAmount { maximum: 14 } });
    to_hero(&context, 3, set(None, Some(4)));
    assert_eq!(answer_to(&mut frames, 3).await.0, CoreAnswer::BiologistSet { before: progress, progress: BiologistProgress { collected: 4, ..progress } });
}
