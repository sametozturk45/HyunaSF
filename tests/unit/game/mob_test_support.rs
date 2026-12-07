//! Helpers for the tests of the mob modules.

use std::collections::HashMap;

use hyunasf_protocol::generated::tables::MobTable;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

/// A mob table entry with everything zero except what is given.
pub fn mob(vnum: u32, kind: u8, moving_speed: i16) -> MobTable {
    let mut table = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).expect("a zeroed table decodes");
    table.vnum = vnum;
    table.kind = kind;
    table.moving_speed = moving_speed;
    table.locale_name = FixedCString::from_text("Mob");
    table
}

/// Two wolves, an NPC and a metin stone.
pub fn catalog() -> HashMap<u32, MobTable> {
    [mob(101, 0, 100), mob(102, 0, 100), mob(20300, 1, 0), mob(8001, 2, 0)].into_iter().map(|table| (table.vnum, table)).collect()
}
