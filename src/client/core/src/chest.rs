//! Chests (`GC_CHEST_DROP_INFO`, `CG_CHEST_DROP_INFO`, `CG_OPEN_CHEST`; `CPythonNetworkStream::RecvChestDropInfo`,
//! `SendChestDropInfo` and `SendChestOpenPacket`): asking what is in one, reading the answer, and opening several at once.
//!
//! What comes out of an opened chest arrives with the usual item packets and chat lines; opening a single one is using it.

use hyunasf_protocol::generated::client_to_game::{self as request, ChestOpen};
use hyunasf_protocol::generated::game_to_client::ChestDropInfo;
use hyunasf_protocol::generated::headers::client_to_game;
use hyunasf_protocol::generated::tables::ChestDropInfoTable;
use hyunasf_protocol::wire::{WireCodec, WireError};

use crate::events::ItemPlace;

/// How many pages of contents there can be, and how many cells one has: 15 columns, 5 rows.
pub const CONTENTS_PAGE_COUNT: u8 = 5;
pub const CONTENTS_PAGE_CELL_COUNT: u8 = 75;
/// The most chests the server opens at once (`hyunasf_game_service::treasure_chests::OPEN_AT_ONCE_LIMIT`).
pub const OPEN_AT_ONCE_LIMIT: u16 = 850;

/// Something a chest can give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChestItem {
    /// The page it is shown on, counted from 0 (the packet counts from 1).
    pub page: u8,
    /// The cell of the page its top lies in, row by row.
    pub cell: u8,
    pub vnum: u32,
    /// How many of it; the packet has no room for more than 255.
    pub count: u8,
}

/// What the server says is in the chests of a kind. The packet does not say which cell was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestContents {
    pub chest_vnum: u32,
    /// Empty for an item that is no chest and for a chest nobody has said the contents of.
    pub items: Vec<ChestItem>,
}

impl ChestContents {
    /// Decodes a complete packet. An item on a page or in a cell the window does not have is left out.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut rest = bytes;
        let chest_vnum = ChestDropInfo::decode(&mut rest)?.chest_vnum;
        let mut items = Vec::with_capacity(rest.len() / ChestDropInfoTable::WIRE_SIZE);
        while !rest.is_empty() {
            let entry = ChestDropInfoTable::decode(&mut rest)?;
            if (1..=CONTENTS_PAGE_COUNT).contains(&entry.page_index) && entry.slot_index < CONTENTS_PAGE_CELL_COUNT {
                items.push(ChestItem { page: entry.page_index - 1, cell: entry.slot_index, vnum: entry.item_vnum, count: entry.item_count });
            }
        }
        Ok(Self { chest_vnum, items })
    }
}

/// What the player asks of the server about a chest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChestRequest {
    /// What is in the chest in this cell of the inventory window? An empty cell and a worn item get no answer.
    LookInto { cell: u16 },
    /// Open `count` chests of the kind that lies at `place`.
    Open { place: ItemPlace, count: u16 },
}

impl ChestRequest {
    pub(crate) fn to_wire_bytes(self) -> Vec<u8> {
        match self {
            Self::LookInto { cell } => request::ChestDropInfo { header: client_to_game::CHEST_DROP_INFO, inventory_cell: cell }.to_wire_bytes(),
            Self::Open { place, count } => ChestOpen { header: client_to_game::OPEN_CHEST, pos: place.to_wire(), count: i32::from(count) }.to_wire_bytes(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/chest.rs"]
mod tests;
