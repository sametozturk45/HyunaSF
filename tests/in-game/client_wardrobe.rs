//! The wardrobe as the Rust client core sees it: a costume is broken, its look worn, kept as a preset, and all of it is
//! there again after the next login.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::{ItemPlace, ServerEvent};
use hyunasf_client::session::QUEST_NEXT_ANSWER;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable};

type Client = ServerConnection<DuplexStream>;

const PENGUIN: u32 = 34_437;
const DRAGON: u32 = 34_438;
const FIRST_ADDED_OUTFIT: u32 = 60_001;

fn publish_costumes(context: &ServiceContext) {
    context.tables.publish(costume_boot_tables());
}

fn costume_boot_tables() -> BootTables {
    let animal = |vnum| {
        let mut table = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
        (table.vnum, table.kind, table.moving_speed) = (vnum, 1, 100);
        (vnum, table)
    };
    let items = costume_tables(PENGUIN, DRAGON);
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), mobs: [animal(PENGUIN), animal(DRAGON)].into(), ..BootTables::default() }
}

/// The account `collector` plays a game master from its next login on, and the item table has as many costumes as the real one.
fn make_the_collector_a_game_master(context: &ServiceContext, outfit_count: u32) {
    let mut tables = costume_boot_tables();
    let outfit = tables.items[&OUTFIT].clone();
    tables.items.extend((0..outfit_count).map(|number| (FIRST_ADDED_OUTFIT + number, ItemTable { vnum: FIRST_ADDED_OUTFIT + number, ..outfit.clone() })));
    tables.admins = vec![AdminInfo { account: FixedCString::from_text("collector"), name: FixedCString::from_text("hero"), authority: 1, ..AdminInfo::default() }];
    context.tables.publish(tables);
}

async fn collector_enters(context: &Arc<ServiceContext>) -> Client {
    let (mut client, _) = enter_game_as_core_with(context, "collector").await;
    assert_eq!(next_line(&mut client).await, "WardrobeClear", "the wardrobe is told without being asked for");
    client
}

async fn say(client: &mut Client, line: &str) {
    client.send_chat(chat::CHAT_TYPE_TALKING, line).await.unwrap();
}

/// The next line about the wardrobe.
async fn next_line(client: &mut Client) -> String {
    wait_for_event(client, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_COMMAND && message.text.starts_with("Wardrobe") => Some(message.text),
        _ => None,
    })
    .await
}

/// Waits until the client is told that the character has this body.
async fn wait_for_body(client: &mut Client, vid: u32, body: u32) {
    wait_for_event(client, |event| matches!(event, ServerEvent::CharacterUpdated(update) if update.vid == vid && update.part[0] == body).then_some(())).await;
}

#[tokio::test]
async fn a_costume_becomes_a_look_that_is_worn_kept_and_there_again_after_the_login() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_costumes(&context);
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let (mut client, played) = enter_game_as_core_with(&context, "collector").await;
    assert_eq!(next_line(&mut client).await, "WardrobeClear");
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");

    say(&mut client, &format!("/wardrobe_wear {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused not-owned");
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    let emptied = wait_for_event(&mut client, |event| if let ServerEvent::ItemRemoved { place } = event { Some(place) } else { None }).await;
    assert_eq!(emptied, ItemPlace { window: 1, cell: 0 });
    assert_eq!(next_line(&mut client).await, format!("WardrobeAdded {OUTFIT}"));
    say(&mut client, &format!("/wardrobe_break 1 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused owned");

    // Everybody sees the look, with nothing worn underneath.
    say(&mut client, &format!("/wardrobe_wear {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeLook body={OUTFIT}"));
    wait_for_body(&mut client, played.vid, OUTFIT).await;
    wait_for_body(&mut watcher, played.vid, OUTFIT).await;
    say(&mut client, "/wardrobe_preset_save Kış şöleni").await;
    let preset = format!("WardrobePreset 1 body={OUTFIT} Kış şöleni");
    assert_eq!(next_line(&mut client).await, preset);
    say(&mut client, "/wardrobe_take_off all").await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");
    wait_for_body(&mut watcher, played.vid, 0).await;
    say(&mut client, "/wardrobe_preset_wear 1").await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeLook body={OUTFIT}"));
    wait_for_body(&mut watcher, played.vid, OUTFIT).await;
    drop(client);

    // The next login: the broken costume is not among the items, the look is there and worn from the first moment.
    let (mut client, played) = enter_game_as_core_with(&context, "collector").await;
    let first_look = wait_for_event(&mut watcher, |event| match event {
        ServerEvent::CharacterDescribed(description) if description.vid == played.vid => Some(description.part[0]),
        _ => None,
    })
    .await;
    assert_eq!(first_look, OUTFIT);
    let mut lines = Vec::new();
    while lines.last() != Some(&preset) {
        lines.push(next_line(&mut client).await);
    }
    assert_eq!(lines, ["WardrobeClear".to_string(), format!("WardrobeItems {OUTFIT}"), format!("WardrobeLook body={OUTFIT}"), preset]);
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused gone");
    say(&mut client, "/wardrobe_preset_delete 1").await;
    assert_eq!(next_line(&mut client).await, "WardrobePresetRemoved 1");
}

#[tokio::test]
async fn a_costume_the_db_service_cannot_break_comes_back() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_costumes(&context);
    let mut client = collector_enters(&context).await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");
    say(&mut client, &format!("/wardrobe_break 2 {UNBREAKABLE_COSTUME}")).await;
    let place = ItemPlace { window: 1, cell: 2 };
    let what_happened = async |client: &mut Client| {
        wait_for_event(client, |event| match event {
            ServerEvent::ItemRemoved { place } => Some((place, 0)),
            ServerEvent::ItemPlaced { place, vnum, .. } => Some((place, vnum)),
            _ => None,
        })
        .await
    };
    assert_eq!(what_happened(&mut client).await, (place, 0));
    assert_eq!(what_happened(&mut client).await, (place, UNBREAKABLE_COSTUME));
    assert_eq!(next_line(&mut client).await, "WardrobeRefused busy");
}

#[tokio::test]
async fn nothing_is_broken_while_a_storage_is_open_or_the_wardrobe_is_unknown() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_costumes(&context);
    let mut client = collector_enters(&context).await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");
    say(&mut client, "/safebox_open").await;
    wait_for_event(&mut client, |event| matches!(event, ServerEvent::StorageNoticed(_)).then_some(())).await;
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused busy");
    say(&mut client, "/safebox_close").await;
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeAdded {OUTFIT}"));

    // The db service delivered no wardrobe for this one: nothing is announced and nothing is changed.
    let (mut hero, _) = enter_game_as_core(&context).await;
    say(&mut hero, "/wardrobe_take_off all").await;
    assert_eq!(next_line(&mut hero).await, "WardrobeRefused busy");
}

/// The VID and the kind of the pet that appears next.
async fn next_pet(client: &mut Client) -> (u32, u32) {
    wait_for_event(client, |event| match event {
        ServerEvent::CharacterAdded(added) if [PENGUIN, DRAGON].contains(&added.race_num) => Some((added.vid, added.race_num)),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn a_pet_that_is_out_cannot_be_broken_and_shows_the_look_of_another_one() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_costumes(&context);
    let mut client = collector_enters(&context).await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");
    client.send(&item_use(1, 3)).await.unwrap();
    let (penguin, kind) = next_pet(&mut client).await;
    assert_eq!(kind, PENGUIN);
    say(&mut client, &format!("/wardrobe_break 3 {PET_SEAL}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused in-use");
    say(&mut client, &format!("/wardrobe_break 4 {OTHER_PET_SEAL}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeAdded {OTHER_PET_SEAL}"));

    say(&mut client, &format!("/wardrobe_wear {OTHER_PET_SEAL}")).await;
    wait_for_event(&mut client, |event| matches!(event, ServerEvent::CharacterRemoved { vid } if vid == penguin).then_some(())).await;
    assert_eq!(next_pet(&mut client).await.1, DRAGON);
    say(&mut client, "/wardrobe_take_off pet").await;
    assert_eq!(next_pet(&mut client).await.1, PENGUIN);
}

/// The next page of the talk with a quest, as bytes in the encoding of the server.
async fn next_page(client: &mut Client) -> Vec<u8> {
    wait_for_event(client, |event| if let ServerEvent::QuestTalked(script) = event { Some(script.text) } else { None }).await
}

#[tokio::test]
async fn the_change_of_the_sex_warns_first_and_empties_the_wardrobe() {
    let Some((_socket, context)) = connect_with_quests().await else { return };
    publish_costumes(&context);
    let mut client = collector_enters(&context).await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -");
    for request in [format!("/wardrobe_break 0 {OUTFIT}"), format!("/wardrobe_wear {OUTFIT}"), "/wardrobe_preset_save Kış".to_string()] {
        say(&mut client, &request).await;
        assert!(!next_line(&mut client).await.starts_with("WardrobeRefused"), "{request}");
    }

    client.send(&item_use(1, 5)).await.unwrap();
    next_page(&mut client).await;
    client.send_script_answer(QUEST_NEXT_ANSWER).await.unwrap();
    let question = next_page(&mut client).await;
    let warning = b"Dikkat! Gard\xfdrobundaki b\xfct\xfcn kost\xfcm g\xf6r\xfcn\xfcmleri";
    assert!(question.windows(warning.len()).any(|bytes| bytes == warning), "the player is told before being asked: {}", String::from_utf8_lossy(&question));
    client.send_script_answer(0).await.unwrap();
    assert_eq!([next_line(&mut client).await, next_line(&mut client).await], ["WardrobeClear", "WardrobeLook -"]);
    say(&mut client, "/wardrobe_preset_wear 1").await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused not-owned");
    drop(client);

    // The db service forgot it as well; the costumes that were not broken are still there.
    let mut client = collector_enters(&context).await;
    assert_eq!(next_line(&mut client).await, "WardrobeLook -", "no collected looks before it");
    say(&mut client, &format!("/wardrobe_break 1 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeAdded {OUTFIT}"), "nothing of a preset either");
}

/// The looks the client is told until it learns what is shown, and that line.
async fn told_looks(client: &mut Client) -> (Vec<u32>, String) {
    let mut looks = Vec::new();
    loop {
        let line = next_line(client).await;
        match line.strip_prefix("WardrobeItems ") {
            Some(vnums) => looks.extend(vnums.split(' ').map(|vnum| vnum.parse::<u32>().unwrap())),
            None => return (looks, line),
        }
    }
}

#[tokio::test]
async fn a_game_master_wears_any_costume_there_is_until_it_is_none_any_more() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_costumes(&context);
    make_the_collector_a_game_master(&context, 4_400);
    let mut client = collector_enters(&context).await;
    let (looks, shown) = told_looks(&mut client).await;
    assert_eq!((looks.len(), shown.as_str()), (4_404, "WardrobeLook -"), "two outfits and two pets besides the added ones");
    let added = FIRST_ADDED_OUTFIT + 4_399;
    assert!(looks.contains(&added) && !looks.contains(&SEX_CHANGE_CHARM));
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, "WardrobeRefused owned");
    say(&mut client, &format!("/wardrobe_wear {added}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeLook body={added}"));
    drop(client);

    // It is worn after the next login too, though nothing was ever broken.
    let (mut client, played) = enter_game_as_core_with(&context, "collector").await;
    wait_for_body(&mut client, played.vid, added).await;
    assert_eq!(next_line(&mut client).await, "WardrobeClear");
    assert_eq!(told_looks(&mut client).await.1, format!("WardrobeLook body={added}"));
    drop(client);

    publish_costumes(&context);
    let mut client = collector_enters(&context).await;
    assert_eq!(told_looks(&mut client).await, (Vec::new(), "WardrobeLook -".to_string()));
    say(&mut client, &format!("/wardrobe_break 0 {OUTFIT}")).await;
    assert_eq!(next_line(&mut client).await, format!("WardrobeAdded {OUTFIT}"));
}
