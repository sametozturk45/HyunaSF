//! `GD_BOOT`, `GD_RELOAD_PROTO` and item id ranges over real TCP connections against the seeded MariaDB.
//! Run with `tools/test-db.sh`.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Buf;
use hyunasf_db_service::boot_packet::BOOT_PACKET_VERSION;
use hyunasf_db_service::item_id_range::{is_set, overlaps};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::game_to_db::Boot;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable};
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use common::{TestPeer, TestServer, game_core_setup, start_server_with_boot_data, start_server_with_database};

/// A `DG_BOOT` payload taken apart.
struct ParsedBoot {
    /// `(element size, element count)` of the 12 table sections.
    tables: Vec<(u16, u16)>,
    unix_time: i32,
    working_range: ItemIDRangeTable,
    spare_range: ItemIDRangeTable,
    gm_hosts: Vec<String>,
    admins: Vec<AdminInfo>,
    /// `(element size, count)` of monarch, candidates and the three biolog sections.
    trailing_sections: Vec<(u16, u16)>,
}

fn parse_boot(frame: &DbFrame) -> ParsedBoot {
    assert_eq!(frame.header, db_to_game::BOOT);
    let mut input = &frame.payload[..];
    assert_eq!(input.get_u32_le() as usize, frame.payload.len(), "the first word is the total size");
    assert_eq!(input.get_u8(), BOOT_PACKET_VERSION);

    let section = |input: &mut &[u8]| {
        let (size, count) = (input.get_u16_le(), input.get_u16_le());
        (size, count)
    };
    let mut tables = Vec::new();
    for _ in 0..12 {
        let (size, count) = section(&mut input);
        input.advance(size as usize * count as usize);
        tables.push((size, count));
    }
    let unix_time = input.get_i32_le();

    let (range_size, range_count) = section(&mut input);
    assert_eq!((range_size as usize, range_count), (ItemIDRangeTable::WIRE_SIZE, 1));
    let working_range = ItemIDRangeTable::decode(&mut input).unwrap();
    let spare_range = ItemIDRangeTable::decode(&mut input).unwrap();

    let (host_size, host_count) = section(&mut input);
    assert_eq!(host_size, 16);
    let gm_hosts = (0..host_count).map(|_| FixedCString::<16>::decode(&mut input).unwrap().to_text_lossy()).collect();

    let (admin_size, admin_count) = section(&mut input);
    assert_eq!(admin_size as usize, AdminInfo::WIRE_SIZE);
    let admins = (0..admin_count).map(|_| AdminInfo::decode(&mut input).unwrap()).collect();

    let mut trailing_sections = Vec::new();
    for _ in 0..5 {
        let (size, count) = section(&mut input);
        input.advance(size as usize * count as usize);
        trailing_sections.push((size, count));
    }
    assert_eq!(input.get_u16_le(), 0xFFFF, "end marker");
    assert!(input.is_empty(), "nothing follows the end marker");
    ParsedBoot { tables, unix_time, working_range, spare_range, gm_hosts, admins, trailing_sections }
}

async fn core(server: &TestServer, channel: u8, port: u16) -> TestPeer {
    let mut core = TestPeer::connect(server).await;
    core.send_setup(&game_core_setup(channel, port)).await;
    core.receive().await; // DG_MAP_LOCATIONS
    core
}

async fn request_boot(core: &mut TestPeer) -> ParsedBoot {
    core.send_packet(game_to_db::BOOT, 0, &Boot { ip: FixedCString::from_text("10.0.0.7"), ..Boot::default() }).await;
    // Other cores setting up meanwhile announce themselves to this one first; skip those.
    loop {
        let frame = core.receive().await;
        if frame.header != db_to_game::MAP_LOCATIONS && frame.header != db_to_game::P2P {
            return parse_boot(&frame);
        }
    }
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn boot_packet_carries_every_table() {
    let server = start_server_with_boot_data().await;
    let mut core = core(&server, 1, 30003).await;
    let boot = request_boot(&mut core).await;

    let data = server.state.boot_data().unwrap();
    let counts: Vec<u16> = boot.tables.iter().map(|(_, count)| *count).collect();
    assert_eq!(
        counts,
        vec![
            data.mobs.len() as u16, data.items.len() as u16, data.shops.len() as u16, data.skills.len() as u16, data.refines.len() as u16,
            data.item_attrs.len() as u16, data.item_rares.len() as u16, data.item_attr_costumes.len() as u16, data.banwords.len() as u16,
            data.lands.len() as u16, data.object_protos.len() as u16, data.objects.len() as u16,
        ]
    );
    assert_eq!((boot.tables[0].1, boot.tables[1].1), (2_945, 11_627));
    assert_eq!(boot.trailing_sections.iter().map(|(_, count)| *count).collect::<Vec<_>>(), vec![1, 0, 10, 10, 5], "monarch, candidates, biolog x3");

    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    assert!((i64::from(boot.unix_time) - now).abs() < 60, "the packet carries the current time");
    assert!(is_set(&boot.working_range) && is_set(&boot.spare_range), "the core got a working and a spare item id range");
    assert!(!overlaps(&boot.working_range, &boot.spare_range));

    assert_eq!(boot.gm_hosts, vec!["127.0.0.1".to_string()]);
    let mut accounts: Vec<String> = boot.admins.iter().map(|admin| admin.account.to_text_lossy()).collect();
    accounts.sort();
    assert_eq!(accounts, vec!["admin", "kaze"], "GM rows for ALL servers; authority names are mapped");
    assert!(boot.admins.iter().all(|admin| admin.authority == 5), "both seed GMs are IMPLEMENTOR");

    let (working, spare) = server.state.peers.newest_first()[0].item_ranges();
    assert_eq!((working, spare), (boot.working_range, boot.spare_range), "the db remembers what it handed out");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn cores_receive_disjoint_item_id_ranges_that_return_when_they_leave() {
    let server = start_server_with_boot_data().await;
    let (mut first, mut second) = (core(&server, 1, 30003).await, core(&server, 1, 30005).await);
    let available_before = server.state.item_ids.available_count();
    let (a, b) = (request_boot(&mut first).await, request_boot(&mut second).await);

    let ranges = [&a.working_range, &a.spare_range, &b.working_range, &b.spare_range];
    for (index, range) in ranges.iter().enumerate() {
        assert!(is_set(range));
        for other in &ranges[index + 1..] {
            assert!(!overlaps(range, other), "{range:?} overlaps {other:?}");
        }
    }
    assert_eq!(server.state.item_ids.available_count(), available_before - 4);

    drop(first);
    tokio::time::timeout(Duration::from_secs(5), async {
        while server.state.item_ids.available_count() < available_before - 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("both ranges of the disconnected core were returned");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn spare_range_request_promotes_the_spare_and_issues_a_new_one() {
    let server = start_server_with_boot_data().await;
    let mut core = core(&server, 1, 30003).await;
    let boot = request_boot(&mut core).await;

    core.send(game_to_db::REQ_SPARE_ITEM_ID_RANGE, vec![]).await;
    let reply = core.receive().await;
    assert_eq!(reply.header, db_to_game::ACK_SPARE_ITEM_ID_RANGE);
    let new_spare = ItemIDRangeTable::decode(&mut &reply.payload[..]).unwrap();

    assert!(is_set(&new_spare) && new_spare != boot.spare_range);
    let (working, spare) = server.state.peers.newest_first()[0].item_ranges();
    assert_eq!((working, spare), (boot.spare_range, new_spare), "the old spare is now the working range");

    // Without any range left the reply is an all-zero range.
    let mut empty_core = TestPeer::connect(&server).await;
    empty_core.send(game_to_db::REQ_SPARE_ITEM_ID_RANGE, vec![]).await;
    let reply = empty_core.receive().await;
    assert!(!is_set(&ItemIDRangeTable::decode(&mut &reply.payload[..]).unwrap()));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn reload_proto_pushes_the_tables_to_every_set_up_core() {
    let server = start_server_with_boot_data().await;
    let (mut asking, mut other) = (core(&server, 1, 30003).await, core(&server, 2, 30201).await);
    // A peer that never set up is not told.
    let mut silent = TestPeer::connect(&server).await;
    // Drain the announcement the first core got when the second core set up.
    let announcement = asking.receive().await;
    assert_eq!(announcement.header, db_to_game::MAP_LOCATIONS);
    let p2p = asking.receive().await;
    assert_eq!(p2p.header, db_to_game::P2P);

    asking.send(game_to_db::RELOAD_PROTO, vec![]).await;
    let data = server.state.boot_data().unwrap();
    for receiver in [&mut asking, &mut other] {
        let frame = receiver.receive().await;
        assert_eq!(frame.header, db_to_game::RELOAD_PROTO);
        let mut input = &frame.payload[..];
        // skills, banwords, items, mobs; each `u16 count` then the elements.
        let skill_count = input.get_u16_le() as usize;
        assert_eq!(skill_count, data.skills.len());
        input.advance(skill_count * hyunasf_protocol::generated::tables::SkillTable::WIRE_SIZE);
        let banword_count = input.get_u16_le() as usize;
        assert_eq!(banword_count, data.banwords.len());
        input.advance(banword_count * hyunasf_protocol::generated::tables::BanwordTable::WIRE_SIZE);
        let item_count = input.get_u16_le() as usize;
        assert_eq!(item_count, data.items.len());
        input.advance(item_count * hyunasf_protocol::generated::tables::ItemTable::WIRE_SIZE);
        let mob_count = input.get_u16_le() as usize;
        assert_eq!(mob_count, data.mobs.len());
        input.advance(mob_count * hyunasf_protocol::generated::tables::MobTable::WIRE_SIZE);
        assert!(input.is_empty());
    }
    silent.expect_silence().await;
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn boot_before_the_tables_are_loaded_is_not_answered() {
    let server = start_server_with_database().await; // no boot data
    let mut core = core(&server, 1, 30003).await;
    core.send_packet(game_to_db::BOOT, 0, &Boot::default()).await;
    core.expect_silence().await;
}
