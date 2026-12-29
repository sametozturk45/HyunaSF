//! A trade between two Rust client cores: what one lays on the table is what the other sees there, and the deal changes
//! hands.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::{ItemPlace, ServerEvent};
use hyunasf_client::trade::{Currency, TradeNotice, TradeRequest};
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::tables::ItemTable;
use tokio::io::DuplexStream;

/// The cell of the item every character of the fake db service carries.
const CARRIED_PLACE: ItemPlace = ItemPlace { window: 1, cell: 6 };

async fn next_notice(client: &mut ServerConnection<DuplexStream>) -> TradeNotice {
    wait_for_event(client, |event| if let ServerEvent::TradeNoticed(notice) = event { Some(notice) } else { None }).await
}

/// `hero` and `neighbour` with the windows open; the hero asked.
async fn trading(context: &Arc<ServiceContext>) -> (ServerConnection<DuplexStream>, ServerConnection<DuplexStream>) {
    context.tables.publish(BootTables { items: [(11, ItemTable { vnum: 11, size: 1, ..ItemTable::default() })].into(), ..BootTables::default() });
    let (mut hero, hero_character) = enter_game_as_core(context).await;
    let (mut neighbour, neighbour_character) = enter_game_as_core_with(context, NEIGHBOUR_NAME).await;
    hero.send_trade(TradeRequest::Start { vid: neighbour_character.vid }).await.unwrap();
    assert_eq!(next_notice(&mut hero).await, TradeNotice::Opened { partner_vid: neighbour_character.vid });
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::Opened { partner_vid: hero_character.vid });
    (hero, neighbour)
}

#[tokio::test]
async fn an_item_and_gold_change_hands() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut hero, mut neighbour) = trading(&context).await;

    hero.send_trade(TradeRequest::LayItem { place: CARRIED_PLACE, cell: 9 }).await.unwrap();
    for (client, place) in [(&mut hero, Some(CARRIED_PLACE)), (&mut neighbour, None)] {
        let TradeNotice::ItemLaid { is_own, cell, vnum, properties, place: told_place } = next_notice(client).await else { panic!("the item is laid down") };
        assert_eq!((is_own, cell, vnum, properties.count, told_place), (place.is_some(), 9, 11, 3, place));
    }
    neighbour.send_trade(TradeRequest::LayMoney { currency: Currency::Gold, amount: 1_200 }).await.unwrap();
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::MoneyLaid { is_own: true, currency: Currency::Gold, amount: 1_200 });
    assert_eq!(next_notice(&mut hero).await, TradeNotice::MoneyLaid { is_own: false, currency: Currency::Gold, amount: 1_200 });

    hero.send_trade(TradeRequest::Accept).await.unwrap();
    assert_eq!(next_notice(&mut hero).await, TradeNotice::AcceptanceChanged { is_own: true, has_accepted: true });
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::AcceptanceChanged { is_own: false, has_accepted: true });
    neighbour.send_trade(TradeRequest::Accept).await.unwrap();
    let received = wait_for_event(&mut neighbour, |event| if let ServerEvent::ItemPlaced { vnum, .. } = event { Some(vnum) } else { None }).await;
    assert_eq!(received, 11);
    assert_eq!((next_notice(&mut hero).await, next_notice(&mut neighbour).await), (TradeNotice::Closed, TradeNotice::Closed));
}

#[tokio::test]
async fn an_item_is_taken_back_and_the_trade_called_off() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut hero, mut neighbour) = trading(&context).await;
    hero.send_trade(TradeRequest::LayItem { place: CARRIED_PLACE, cell: 0 }).await.unwrap();
    hero.send_trade(TradeRequest::TakeItemBack { cell: 0 }).await.unwrap();
    assert!(matches!(next_notice(&mut neighbour).await, TradeNotice::ItemLaid { is_own: false, cell: 0, .. }));
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::ItemTakenBack { is_own: false, cell: 0 });
    neighbour.send_trade(TradeRequest::LayMoney { currency: Currency::Gem, amount: 500_000 }).await.unwrap();
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::TooLittle(Currency::Gem));
    neighbour.send_trade(TradeRequest::Cancel).await.unwrap();
    assert_eq!(next_notice(&mut neighbour).await, TradeNotice::Closed);
}
