//! The alchemy, played by the network layer of the Rust client: a stone is worn, its deck runs and is remembered, and
//! the three kinds of refining answer after the item that came out. The numbers are those of the real table.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::{DragonSoulRefineAnswer, ItemPlace, ServerEvent};
use hyunasf_client::session::DragonSoulRefinement;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::dragon_soul::{DECK_AFFECTS, REFINE_WINDOW_OPEN_LINE};
use hyunasf_game_service::dragon_soul_table::DragonSoulTable;
use hyunasf_game_service::quest::engine::QuestPaths;
use hyunasf_game_service::quest::host::QuestHost;
use hyunasf_protocol::generated::constants::{ITEM_DS, ITEM_FLAG_STACKABLE, ITEM_MATERIAL, LIMIT_TIMER_BASED_ON_WEAR, MATERIAL_DS_REFINE_NORMAL};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable, ItemLimit, ItemTable, MobTable};

type Connection = ServerConnection<DuplexStream>;

const STONE: u32 = 110_000;
const POWDER: u32 = 100_300;
/// The alchemist of the villages.
const ALCHEMIST: u32 = 20_001;
const INVENTORY: u8 = 1;
const STONES: u8 = 5;
const FIRST_DECK_CELL: ItemPlace = ItemPlace { window: INVENTORY, cell: 1112 };

/// The character is a game master who makes stones (every vnum of the first type) and the powder with `/item`.
fn prepare(context: &ServiceContext) {
    let mut stone = ItemTable { vnum: STONE, vnum_range: 10_000, size: 1, kind: ITEM_DS as u8, ..ItemTable::default() };
    stone.limits[0] = ItemLimit { kind: LIMIT_TIMER_BASED_ON_WEAR as u8, value: 86_400 };
    let powder = ItemTable { vnum: POWDER, size: 1, kind: ITEM_MATERIAL as u8, sub_type: MATERIAL_DS_REFINE_NORMAL as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/server/locale/dragon_soul_table.txt")).unwrap();
    context.tables.publish(BootTables {
        items: [(STONE, stone), (POWDER, powder)].into(),
        item_ranges: vec![(STONE, 10_000)],
        mobs: [(ALCHEMIST, MobTable { vnum: ALCHEMIST, max_hp: 100, ..MobTable::default() })].into(),
        admins: vec![admin],
        item_id_range: Some(range),
        dragon_soul: DragonSoulTable::parse(&file).unwrap().into(),
        ..BootTables::default()
    });
}

async fn say(connection: &mut Connection, text: &str) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, text)).await.unwrap();
}

/// Makes an item and says where it lies.
async fn make(connection: &mut Connection, vnum: u32) -> ItemPlace {
    say(connection, &format!("/item {vnum}")).await;
    placed(connection, vnum).await
}

async fn placed(connection: &mut Connection, wanted: u32) -> ItemPlace {
    wait_for_event(connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum, .. } if vnum == wanted => Some(place),
        _ => None,
    })
    .await
}

async fn move_item(connection: &mut Connection, from: ItemPlace, to: ItemPlace) {
    connection.send_item_move(from, to, 0).await.unwrap();
}

async fn line(connection: &mut Connection, wanted: &str) {
    wait_for_event(connection, |event| matches!(event, ServerEvent::Chat(said) if said.text.contains(wanted)).then_some(())).await;
}

/// The answer to a refine, with the last item that was placed before it.
async fn answer(connection: &mut Connection) -> (DragonSoulRefineAnswer, Option<(ItemPlace, u32)>) {
    let mut last = None;
    wait_for_event(connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum, .. } => {
            last = Some((place, vnum));
            None
        }
        ServerEvent::DragonSoulRefined(answer) => Some((answer, last)),
        _ => None,
    })
    .await
}

fn cells(places: &[ItemPlace]) -> [Option<ItemPlace>; 15] {
    std::array::from_fn(|index| places.get(index).copied())
}

async fn effect_started(connection: &mut Connection, wanted: u32) {
    wait_for_event(connection, |event| matches!(event, ServerEvent::AffectAdded { kind, .. } if kind == wanted).then_some(())).await;
}

async fn effect_ended(connection: &mut Connection, wanted: u32) {
    wait_for_event(connection, |event| matches!(event, ServerEvent::AffectRemoved { kind, .. } if kind == wanted).then_some(())).await;
}

#[tokio::test]
async fn a_worn_stone_works_while_its_deck_runs_and_the_deck_runs_again_after_a_new_login() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    prepare(&context);
    let (mut connection, _character) = enter_game_as_core(&context).await;

    let stone = make(&mut connection, STONE).await;
    assert_eq!(stone, ItemPlace { window: STONES, cell: 0 });
    move_item(&mut connection, stone, FIRST_DECK_CELL).await;
    assert_eq!(placed(&mut connection, STONE).await, FIRST_DECK_CELL);
    say(&mut connection, "/dragon_soul activate 0").await;
    effect_started(&mut connection, DECK_AFFECTS[0]).await;
    say(&mut connection, "/dragon_soul activate 1").await;
    effect_ended(&mut connection, DECK_AFFECTS[0]).await;
    effect_started(&mut connection, DECK_AFFECTS[1]).await;
    drop(connection);

    // The db service kept the deck.
    let (mut connection, _character) = enter_game_as_core(&context).await;
    effect_started(&mut connection, DECK_AFFECTS[1]).await;
    say(&mut connection, "/dragon_soul deactivate").await;
    effect_ended(&mut connection, DECK_AFFECTS[1]).await;
}

#[tokio::test]
async fn a_worn_stone_taken_out_with_a_right_click_finds_its_box() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    prepare(&context);
    let (mut connection, _character) = enter_game_as_core(&context).await;
    let stone = make(&mut connection, STONE + 1000).await;
    assert_eq!(stone, ItemPlace { window: STONES, cell: 32 });
    move_item(&mut connection, stone, FIRST_DECK_CELL).await;
    placed(&mut connection, STONE + 1000).await;
    say(&mut connection, "/dragon_soul activate 0").await;
    effect_started(&mut connection, DECK_AFFECTS[0]).await;
    // The stone is sent again: it works now.
    assert_eq!(placed(&mut connection, STONE + 1000).await, FIRST_DECK_CELL);
    // The client asks for the inventory cell 1, which is no place for a stone.
    move_item(&mut connection, FIRST_DECK_CELL, ItemPlace { window: INVENTORY, cell: 1 }).await;
    assert_eq!(placed(&mut connection, STONE + 1000).await, stone);
    say(&mut connection, "/ds_list").await;
    line(&mut connection, "cell : 32, name : ").await;
}

#[tokio::test]
async fn a_refine_without_the_window_is_refused_but_answered() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    prepare(&context);
    let (mut connection, _character) = enter_game_as_core(&context).await;
    let stones = [make(&mut connection, STONE).await, make(&mut connection, STONE).await];
    connection.send_dragon_soul_refine(DragonSoulRefinement::Grade, cells(&stones)).await.unwrap();
    assert_eq!(answer(&mut connection).await, (DragonSoulRefineAnswer::Refused, None));
}

#[tokio::test]
async fn the_alchemist_opens_the_window_and_the_three_refines_answer_with_what_came_out() {
    let locale_directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/locale");
    let (client, first_connection, _requests, mut context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    let _ = first_connection.await;
    Arc::get_mut(&mut context).expect("nobody else uses the context").quests = Some(QuestHost::start(QuestPaths { locale_directory }).unwrap().0);
    prepare(&context);
    let (mut connection, _character) = enter_game_as_core(&context).await;
    say(&mut connection, "/gold 1000000").await;
    let stones = [make(&mut connection, STONE).await, make(&mut connection, STONE).await];

    // The talk with the alchemist: the first entry is the refine window.
    say(&mut connection, &format!("/mob {ALCHEMIST}")).await;
    let alchemist = wait_for_event(&mut connection, |event| match event {
        ServerEvent::CharacterAdded(added) if added.race_num == ALCHEMIST => Some(added.vid),
        _ => None,
    })
    .await;
    connection.send_click(alchemist).await.unwrap();
    wait_for_event(&mut connection, |event| matches!(event, ServerEvent::QuestTalked(_)).then_some(())).await;
    connection.send_script_answer(0).await.unwrap();
    assert_eq!(answer(&mut connection).await.0, DragonSoulRefineAnswer::Opened);

    // Nothing else is done with items meanwhile.
    move_item(&mut connection, stones[0], FIRST_DECK_CELL).await;
    line(&mut connection, REFINE_WINDOW_OPEN_LINE).await;
    say(&mut connection, "/sort_extra_inventory 0 0").await;
    line(&mut connection, REFINE_WINDOW_OPEN_LINE).await;

    // Two stones become one: of the next class (or purity), or of the same one.
    for (refinement, next) in [(DragonSoulRefinement::Grade, STONE + 1000), (DragonSoulRefinement::Step, STONE + 100)] {
        let stones = [make(&mut connection, STONE).await, make(&mut connection, STONE).await];
        connection.send_dragon_soul_refine(refinement, cells(&stones)).await.unwrap();
        let (answer, made) = answer(&mut connection).await;
        let (place, vnum) = made.expect("the stone comes before the answer");
        let expected = if vnum == next { DragonSoulRefineAnswer::Succeeded(place) } else { DragonSoulRefineAnswer::Failed(place) };
        assert_eq!(answer, expected);
        assert!([STONE, next].contains(&vnum));
    }

    // The first level always succeeds with the ordinary powder.
    let powder = make(&mut connection, POWDER).await;
    connection.send_dragon_soul_refine(DragonSoulRefinement::Strength, cells(&[stones[0], powder])).await.unwrap();
    let (raised, made) = answer(&mut connection).await;
    let (place, vnum) = made.unwrap();
    assert_eq!((raised, vnum), (DragonSoulRefineAnswer::Succeeded(place), STONE + 10));

    // Closed again, items move again.
    connection.send_dragon_soul_refine_close().await.unwrap();
    move_item(&mut connection, stones[1], FIRST_DECK_CELL).await;
    assert_eq!(placed(&mut connection, STONE).await, FIRST_DECK_CELL);
}
