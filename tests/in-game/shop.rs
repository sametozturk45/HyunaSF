//! A click on a shopkeeper no quest speaks for opens its shop, played by the network layer of the Rust client.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::session::PlayedCharacter;
use hyunasf_client::shop::{ShopNotice, ShopRefusal};
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::quest::engine::QuestPaths;
use hyunasf_game_service::quest::host::QuestHost;
use hyunasf_protocol::generated::client_to_game::Exchange;
use hyunasf_protocol::generated::constants::{EXCHANGE_SUBHEADER_CG_START, ON_CLICK_SHOP};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable, ShopItemTable, ShopTable};
use tokio::io::{AsyncRead, AsyncWrite};

/// The general store of the villages.
const SHOPKEEPER: u32 = 9003;
const POTION: u32 = 27001;

/// The next thing the server says about a shop.
async fn wait_for_shop<S: AsyncRead + AsyncWrite + Unpin>(connection: &mut ServerConnection<S>) -> ShopNotice {
    wait_for_event(connection, |event| if let ServerEvent::ShopNoticed(notice) = event { Some(notice) } else { None }).await
}

/// The hero in the game next to a shopkeeper that sells potions, whose vid is returned too.
async fn hero_at_a_shop() -> (ServerConnection<tokio::io::DuplexStream>, PlayedCharacter, u32, Arc<ServiceContext>) {
    let locale_directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/locale");
    let (client, first_connection, _requests, mut context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    let _ = first_connection.await;
    Arc::get_mut(&mut context).expect("nobody else uses the context").quests = Some(QuestHost::start(QuestPaths { locale_directory }).unwrap().0);
    let mut shop = ShopTable { vnum: 3, npc_vnum: SHOPKEEPER, item_count: 1, ..ShopTable::default() };
    shop.items[0] = ShopItemTable { vnum: POTION, count: 1, ..ShopItemTable::default() };
    context.tables.publish(BootTables {
        items: [(POTION, ItemTable { vnum: POTION, size: 1, gold: 50, ..ItemTable::default() })].into(),
        mobs: [(SHOPKEEPER, MobTable { vnum: SHOPKEEPER, max_hp: 100, on_click_type: ON_CLICK_SHOP as u8, ..MobTable::default() })].into(),
        admins: vec![AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() }],
        shops: [(3, shop)].into(),
        shop_by_npc: [(SHOPKEEPER, 3)].into(),
        ..BootTables::default()
    });
    let (mut connection, hero) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/mob {SHOPKEEPER}"))).await.unwrap();
    let shopkeeper = wait_for_event(&mut connection, |event| match event {
        ServerEvent::CharacterAdded(added) if added.race_num == SHOPKEEPER => Some(added.vid),
        _ => None,
    })
    .await;
    (connection, hero, shopkeeper, context)
}

#[tokio::test]
async fn a_click_on_a_shopkeeper_opens_its_shop() {
    let (mut connection, _hero, shopkeeper, _context) = hero_at_a_shop().await;
    connection.send_click(shopkeeper).await.unwrap();
    let ShopNotice::Opened { shopkeeper_vid, offers } = wait_for_shop(&mut connection).await else { panic!("the shop opens") };
    // The shopkeeper a game master called belongs to no empire: like one of another empire it shows three times the price.
    assert_eq!((shopkeeper_vid, offers.len()), (shopkeeper, 1));
    assert_eq!((offers[0].cell, offers[0].vnum, offers[0].price, offers[0].properties.count), (0, POTION, 150, 1));

    // Without money nothing is bought, and an empty cell sells nothing (the server finds it free but unknown).
    connection.send_shop_buy(0).await.unwrap();
    assert_eq!(wait_for_shop(&mut connection).await, ShopNotice::Refused(ShopRefusal::NotEnoughMoney));
    connection.send_shop_buy(1).await.unwrap();
    assert_eq!(wait_for_shop(&mut connection).await, ShopNotice::Refused(ShopRefusal::SoldOut));
    // Only a visit that was ended makes room for the next one.
    connection.send_shop_end().await.unwrap();
    assert_eq!(wait_for_shop(&mut connection).await, ShopNotice::Closed);
    connection.send_click(shopkeeper).await.unwrap();
    assert!(matches!(wait_for_shop(&mut connection).await, ShopNotice::Opened { .. }));
}

/// The next line of the chat window that is one of the numbered lines of the server.
async fn wait_for_line<S: AsyncRead + AsyncWrite + Unpin>(connection: &mut ServerConnection<S>) -> String {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(line) if line.text.starts_with("[LS;") => Some(line.text),
        _ => None,
    })
    .await
}

fn ask_for_a_trade(vid: u32) -> Vec<u8> {
    Exchange { header: client_to_game::EXCHANGE, sub_header: EXCHANGE_SUBHEADER_CG_START as u8, arg1: i64::from(vid), ..Exchange::default() }.to_wire_bytes()
}

#[tokio::test]
async fn nobody_shops_and_trades_at_the_same_time() {
    let (mut hero, hero_character, shopkeeper, context) = hero_at_a_shop().await;
    let (mut neighbour, neighbour_character) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;
    hero.send_click(shopkeeper).await.unwrap();
    assert!(matches!(wait_for_shop(&mut hero).await, ShopNotice::Opened { .. }));
    neighbour.send(&ask_for_a_trade(hero_character.vid)).await.unwrap();
    assert_eq!(wait_for_line(&mut neighbour).await, "[LS;895]");
    hero.send(&ask_for_a_trade(neighbour_character.vid)).await.unwrap();
    assert_eq!(wait_for_line(&mut hero).await, "[LS;664]");

    hero.send_shop_end().await.unwrap();
    assert_eq!(wait_for_shop(&mut hero).await, ShopNotice::Closed);
    hero.send(&ask_for_a_trade(neighbour_character.vid)).await.unwrap();
    hero.send_click(shopkeeper).await.unwrap();
    assert_eq!(wait_for_line(&mut hero).await, "[LS;876]");
    assert!(context.trades.lock().unwrap().is_trading(neighbour_character.vid));
}

#[tokio::test]
async fn no_shop_opens_beside_an_open_safebox() {
    let (mut connection, _hero, shopkeeper, _context) = hero_at_a_shop().await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/safebox_open")).await.unwrap();
    connection.send_click(shopkeeper).await.unwrap();
    assert_eq!(wait_for_line(&mut connection).await, "[LS;876]");
    // Closed again it is in nobody's way.
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/safebox_close")).await.unwrap();
    connection.send_click(shopkeeper).await.unwrap();
    assert!(matches!(wait_for_shop(&mut connection).await, ShopNotice::Opened { .. }));
}

#[tokio::test]
async fn no_safebox_opens_beside_an_open_shop() {
    let (mut connection, _hero, shopkeeper, _context) = hero_at_a_shop().await;
    connection.send_click(shopkeeper).await.unwrap();
    assert!(matches!(wait_for_shop(&mut connection).await, ShopNotice::Opened { .. }));
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/safebox_open")).await.unwrap();
    assert_eq!(wait_for_line(&mut connection).await, "[LS;773]");
}

/// Types a command that warps and comes back into the game where it leads.
async fn warp_with(mut connection: ServerConnection<tokio::io::DuplexStream>, context: &Arc<ServiceContext>, line: &str) -> ServerConnection<tokio::io::DuplexStream> {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, line)).await.unwrap();
    wait_for_event(&mut connection, |event| matches!(event, ServerEvent::Warped { .. }).then_some(())).await;
    drop(connection);
    enter_game_as_core(context).await.0
}

#[tokio::test]
async fn a_shopkeeper_of_the_shared_map_serves_nobody_in_a_private_copy() {
    let (connection, hero, shopkeeper, context) = hero_at_a_shop().await;
    let connection = warp_with(connection, &context, "/private 1").await;
    // To the very place where the shopkeeper stands in the shared map.
    let mut connection = warp_with(connection, &context, &format!("/goto {} {}", hero.x / 100, hero.y / 100)).await;
    connection.send_click(shopkeeper).await.unwrap();
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/mob {SHOPKEEPER}"))).await.unwrap();
    let own_shopkeeper = wait_for_event(&mut connection, |event| match event {
        ServerEvent::CharacterAdded(added) if added.race_num == SHOPKEEPER => Some(added.vid),
        _ => None,
    })
    .await;
    connection.send_click(own_shopkeeper).await.unwrap();
    // The first shop that opens is the one of the copy.
    assert!(matches!(wait_for_shop(&mut connection).await, ShopNotice::Opened { shopkeeper_vid, .. } if shopkeeper_vid == own_shopkeeper));
}
