//! A click on a shopkeeper no quest speaks for opens its shop, played by the network layer of the Rust client.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::shop::{ShopNotice, ShopRefusal};
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::quest::engine::QuestPaths;
use hyunasf_game_service::quest::host::QuestHost;
use hyunasf_protocol::generated::constants::ON_CLICK_SHOP;
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable, ShopItemTable, ShopTable};
use tokio::io::{AsyncRead, AsyncWrite};

/// The general store of the villages.
const SHOPKEEPER: u32 = 9003;
const POTION: u32 = 27001;

/// The next thing the server says about a shop.
async fn wait_for_shop<S: AsyncRead + AsyncWrite + Unpin>(connection: &mut ServerConnection<S>) -> ShopNotice {
    wait_for_event(connection, |event| if let ServerEvent::ShopNoticed(notice) = event { Some(notice) } else { None }).await
}

#[tokio::test]
async fn a_click_on_a_shopkeeper_opens_its_shop() {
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
    let (mut connection, _character) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/mob {SHOPKEEPER}"))).await.unwrap();
    let shopkeeper = wait_for_event(&mut connection, |event| match event {
        ServerEvent::CharacterAdded(added) if added.race_num == SHOPKEEPER => Some(added.vid),
        _ => None,
    })
    .await;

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
