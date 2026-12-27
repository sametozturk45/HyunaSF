//! Wearing, taking off and refusing items.

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn wearing_a_weapon_moves_it_to_its_wear_cell_and_changes_the_look() {
    use hyunasf_protocol::generated::game_to_client::{CharacterUpdate, ItemDelDeprecated};
    let (item_saves, mut saved_items) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, None, Some(item_saves)).await;
    publish_weapons(&context);
    enter_game(&mut client).await;

    // The weapon lies on carried cell 6 (see the fake db service); a double click wears it.
    client.send(&item_use(1, 6)).await;
    let removed = ItemDelDeprecated::decode(&mut &client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((removed.header, removed.cell.window_type, removed.cell.cell), (game_to_client::ITEM_DEL, 1, 6));
    let worn = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((worn.cell.window_type, worn.cell.cell, worn.vnum), (1, 1080 + 4, 11), "wear cell 4 is the weapon cell");
    let update = CharacterUpdate::decode(&mut &client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(update.part[1], 11, "the weapon shows on the model");
    // The item is stored with its new place: the equipment window, wear cell 4.
    let stored = saved_items.recv().await.unwrap();
    assert_eq!((stored.id, stored.window, stored.pos), (77, 2, 4));
}

#[tokio::test]
async fn taking_a_worn_weapon_off_returns_it_to_the_first_free_cell() {
    use hyunasf_protocol::generated::game_to_client::{CharacterUpdate, ItemDelDeprecated};
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_weapons(&context);
    enter_game(&mut client).await;
    client.send(&item_use(1, 6)).await;
    client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await;
    client.read(<ItemSet as WireCodec>::WIRE_SIZE).await;
    client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await;

    client.send(&item_use(1, 1080 + 4)).await;
    let removed = ItemDelDeprecated::decode(&mut &client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((removed.cell.window_type, removed.cell.cell), (1, 1080 + 4));
    let back = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((back.cell.window_type, back.cell.cell, back.vnum), (1, 0, 11), "cell 0 is the first free one");
    let update = CharacterUpdate::decode(&mut &client.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(update.part[1], 0, "no weapon on the model any more");
}

#[tokio::test]
async fn an_item_of_another_job_is_refused_with_a_message() {
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_weapons(&context);
    // The fake db service delivers vnum 11; this test swaps in the warrior-forbidden vnum 12 by publishing a
    // table where 11 carries the anti flag.
    {
        use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_WARRIOR, ITEM_WEAPON, WEARABLE_WEAPON};
        use hyunasf_protocol::generated::tables::ItemTable;
        let forbidden = ItemTable { vnum: 11, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, anti_flags: ITEM_ANTIFLAG_WARRIOR, ..ItemTable::default() };
        context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items: [(11, forbidden)].into(), ..hyunasf_game_service::boot_tables::BootTables::default() });
    }
    enter_game(&mut client).await;
    client.send(&item_use(1, 6)).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_INFO, 0, "[LS;1004]".to_string()));
}

#[tokio::test]
async fn collecting_moves_a_costume_from_the_bag_onto_the_costume_pages_and_stores_it() {
    use hyunasf_protocol::generated::constants::ITEM_COSTUME;
    use hyunasf_protocol::generated::game_to_client::ItemDelDeprecated;
    use hyunasf_protocol::generated::tables::ItemTable;
    let (item_saves, mut saved_items) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, None, Some(item_saves)).await;
    // The item on carried cell 6 (see the fake db service) is a costume here.
    let costume = ItemTable { vnum: 11, kind: ITEM_COSTUME as u8, size: 2, ..ItemTable::default() };
    context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items: [(11, costume)].into(), ..hyunasf_game_service::boot_tables::BootTables::default() });
    enter_game(&mut client).await;

    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/collect_special_items")).await;
    let removed = ItemDelDeprecated::decode(&mut &client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((removed.cell.window_type, removed.cell.cell), (1, 6));
    let moved = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((moved.cell.window_type, moved.cell.cell, moved.vnum), (1, 1170, 11));
    let stored = saved_items.recv().await.unwrap();
    assert_eq!((stored.id, stored.window, stored.pos), (77, 1, 1170));
}

#[tokio::test]
async fn the_sort_button_puts_the_bag_in_order_and_stores_it() {
    use hyunasf_protocol::generated::game_to_client::ItemDelDeprecated;
    use hyunasf_protocol::generated::tables::ItemTable;
    let (item_saves, mut saved_items) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, None, Some(item_saves)).await;
    context.tables.publish(hyunasf_game_service::boot_tables::BootTables { items: [(11, ItemTable { vnum: 11, size: 2, ..ItemTable::default() })].into(), ..hyunasf_game_service::boot_tables::BootTables::default() });
    enter_game(&mut client).await;

    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/sort_extra_inventory 0 0")).await;
    let removed = ItemDelDeprecated::decode(&mut &client.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((removed.cell.window_type, removed.cell.cell), (1, 6));
    let moved = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((moved.cell.window_type, moved.cell.cell, moved.vnum), (1, 0, 11));
    let stored = saved_items.recv().await.unwrap();
    assert_eq!((stored.id, stored.window, stored.pos), (77, 1, 0));

    // Again within ten seconds: the client is asked to wait.
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/sort_extra_inventory 0 0")).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_INFO, 0, "[LS;4025]".to_string()));
}
