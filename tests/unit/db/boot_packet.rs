//! Unit tests of `src/db/src/boot_packet.rs`; compiled into that module as its `tests` child.

use bytes::Buf;
use hyunasf_protocol::generated::tables::{BanwordTable, ItemTable, Land, MobTable, SkillTable};

use super::*;

/// Reads back the section headers of a packet (`(element size, count)` in order) and checks the framing.
fn section_headers(payload: &[u8], sections_before_time: usize) -> Vec<(u16, u16)> {
    let mut input = payload;
    assert_eq!(input.get_u32_le() as usize, payload.len(), "the first word is the total size");
    assert_eq!(input.get_u8(), BOOT_PACKET_VERSION);
    let mut headers = Vec::new();
    for _ in 0..sections_before_time {
        let (size, count) = (input.get_u16_le(), input.get_u16_le());
        input.advance(size as usize * count as usize);
        headers.push((size, count));
    }
    headers
}

fn sample_data() -> BootData {
    BootData {
        mobs: vec![MobTable::default(); 2],
        items: vec![ItemTable::default(); 3],
        skills: vec![SkillTable::default()],
        banwords: vec![BanwordTable::default(); 4],
        ..BootData::default()
    }
}

fn context() -> BootPacketContext<'static> {
    BootPacketContext {
        unix_time: 0x0102_0304,
        item_range: ItemIDRangeTable { min: 10, max: 20, usable_item_id_min: 11 },
        spare_item_range: ItemIDRangeTable { min: 30, max: 40, usable_item_id_min: 31 },
        gm_hosts: &[],
        admins: &[],
        monarch: MonarchInfo::default(),
        monarch_candidates: Vec::new(),
        lands: vec![Land::default(); 5],
        objects: Vec::new(),
    }
}

#[test]
fn sections_follow_the_original_order_with_struct_sizes() {
    let payload = encode_boot_packet(&sample_data(), &context()).unwrap();
    let headers = section_headers(&payload, 12);
    let sizes: Vec<u16> = headers.iter().map(|(size, _)| *size).collect();
    let counts: Vec<u16> = headers.iter().map(|(_, count)| *count).collect();
    assert_eq!(sizes[0] as usize, MobTable::WIRE_SIZE);
    assert_eq!(sizes[1] as usize, ItemTable::WIRE_SIZE);
    assert_eq!(sizes[3] as usize, SkillTable::WIRE_SIZE);
    assert_eq!(sizes[8] as usize, BanwordTable::WIRE_SIZE);
    assert_eq!(sizes[9] as usize, Land::WIRE_SIZE);
    assert_eq!(counts, vec![2, 3, 0, 1, 0, 0, 0, 0, 4, 5, 0, 0]);
}

#[test]
fn time_ranges_and_terminator_close_the_packet() {
    let payload = encode_boot_packet(&sample_data(), &context()).unwrap();
    let mut rest = &payload[..];
    // Skip the 12 table sections, then read the fixed tail parts.
    let _ = section_headers(&payload, 12);
    let consumed: usize = {
        let mut input = &payload[5..];
        for _ in 0..12 {
            let (size, count) = (input.get_u16_le(), input.get_u16_le());
            input.advance(size as usize * count as usize);
        }
        payload.len() - input.len()
    };
    rest.advance(consumed);
    assert_eq!(rest.get_i32_le(), 0x0102_0304, "time is a 4 byte i32");
    assert_eq!((rest.get_u16_le(), rest.get_u16_le()), (ItemIDRangeTable::WIRE_SIZE as u16, 1));
    let working = ItemIDRangeTable::decode(&mut rest).unwrap();
    let spare = ItemIDRangeTable::decode(&mut rest).unwrap();
    assert_eq!((working.min, working.usable_item_id_min, spare.min), (10, 11, 30));
    assert_eq!(&payload[payload.len() - 2..], &[0xFF, 0xFF], "the packet ends with 0xFFFF");
}

#[test]
fn gm_hosts_are_fixed_16_byte_strings() {
    let hosts = vec!["127.0.0.1".to_string(), "203.0.113.200".to_string()];
    let context = BootPacketContext { gm_hosts: &hosts, ..context() };
    let with_hosts = encode_boot_packet(&sample_data(), &context).unwrap();
    let without = encode_boot_packet(&sample_data(), &super::tests::context()).unwrap();
    assert_eq!(with_hosts.len(), without.len() + 2 * HOST_ENTRY_LENGTH);
}

#[test]
fn counts_beyond_65535_are_rejected() {
    let data = BootData { banwords: vec![BanwordTable::default(); 70_000], ..BootData::default() };
    assert_eq!(encode_boot_packet(&data, &context()).unwrap_err(), BootPacketError::TooManyElements { section: "banwords", count: 70_000 });
}

#[test]
fn reload_proto_packet_has_counts_without_size_words() {
    let payload = encode_reload_proto_packet(&sample_data()).unwrap();
    let expected = 2 + SkillTable::WIRE_SIZE + 2 + 4 * BanwordTable::WIRE_SIZE + 2 + 3 * ItemTable::WIRE_SIZE + 2 + 2 * MobTable::WIRE_SIZE;
    assert_eq!(payload.len(), expected);
    assert_eq!(u16::from_le_bytes([payload[0], payload[1]]), 1, "starts with the skill count");
}
