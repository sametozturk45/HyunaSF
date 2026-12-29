//! The storages of the account, the safebox and the mall where bought items wait (`GC_SAFEBOX_*`, `GC_MALL_*`,
//! `CG_SAFEBOX_*`, `CG_MALL_CHECKOUT`; `CPythonNetworkStream::RecvSafeBoxSetPacket` and its neighbours,
//! `PythonNetworkStreamPhaseGameItem.cpp`): what the server says about them and what it can be asked for.
//!
//! They are opened, closed and given a password with chat commands, and the server asks for the password with one; those
//! lines are the game's business, not this module's.

use hyunasf_protocol::generated::client_to_game::{ItemMove, SafeboxCheckin, SafeboxCheckout};
use hyunasf_protocol::generated::constants::{MALL, SAFEBOX};
use hyunasf_protocol::generated::game_to_client::ItemSet;
use hyunasf_protocol::generated::headers::{client_to_game, game_to_client as header};
use hyunasf_protocol::generated::tables::ItemPos;
use hyunasf_protocol::wire::{WireCodec, WireError};

use crate::events::{ItemPlace, ItemProperties};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageKind {
    /// Where the player keeps items; every character of the account sees the same ones.
    Safebox,
    /// Where bought items wait. Nothing can be put into it, and nothing is moved in it.
    Mall,
}

impl StorageKind {
    /// The server's window the storage's items lie in.
    pub fn window(self) -> u8 {
        (match self {
            Self::Safebox => SAFEBOX,
            Self::Mall => MALL,
        }) as u8
    }
}

/// One thing the server says about a storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageNotice {
    /// The storage opened, empty and this many rows high; its items follow one by one.
    Opened { kind: StorageKind, rows: u8 },
    /// This item lies in the storage with its top in this cell.
    ItemPlaced { kind: StorageKind, cell: u8, vnum: u32, properties: ItemProperties },
    ItemRemoved { kind: StorageKind, cell: u8 },
    /// The password was wrong. The packet does not say of which storage.
    WrongPassword,
}

impl StorageNotice {
    /// Decodes a complete packet about a storage; `None` for one of another kind, and for an item in a cell no storage has.
    pub(crate) fn decode(packet_header: u8, bytes: &[u8]) -> Result<Option<Self>, WireError> {
        let kind = if matches!(packet_header, header::MALL_OPEN | header::MALL_SET | header::MALL_DEL) { StorageKind::Mall } else { StorageKind::Safebox };
        // The header, then a single number: the rows of the opening, the cell of the removal.
        let number = || <[u8; 2]>::decode(&mut &bytes[..]).map(|[_, number]| number);
        Ok(match packet_header {
            header::SAFEBOX_SIZE | header::MALL_OPEN => Some(Self::Opened { kind, rows: number()? }),
            header::SAFEBOX_SET | header::MALL_SET => {
                let set = ItemSet::decode(&mut &bytes[..])?;
                u8::try_from(set.cell.cell).ok().map(|cell| Self::ItemPlaced { kind, cell, vnum: set.vnum, properties: ItemProperties::from_wire(set.count, set.sockets, &set.attr, &set.apply_random, set.look) })
            }
            header::SAFEBOX_DEL | header::MALL_DEL => Some(Self::ItemRemoved { kind, cell: number()? }),
            header::SAFEBOX_WRONG_PASSWORD => Some(Self::WrongPassword),
            _ => None,
        })
    }
}

/// What the player asks of the server about an open storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageRequest {
    /// Put the whole item at `place` into the safebox, its top in `cell`.
    PutIn { place: ItemPlace, cell: u8 },
    /// Take the item whose top lies in `cell` out, to `place`.
    TakeOut { kind: StorageKind, cell: u8, place: ItemPlace },
    /// Move the whole item in the safebox from one cell to another, onto its like or to a free place.
    MoveWithin { from: u8, to: u8 },
}

impl StorageRequest {
    pub(crate) fn to_wire_bytes(self) -> Vec<u8> {
        match self {
            Self::PutIn { place, cell } => SafeboxCheckin { header: client_to_game::SAFEBOX_CHECKIN, safe_pos: cell, item_pos: place.to_wire() }.to_wire_bytes(),
            Self::TakeOut { kind, cell, place } => {
                let header = match kind {
                    StorageKind::Safebox => client_to_game::SAFEBOX_CHECKOUT,
                    StorageKind::Mall => client_to_game::MALL_CHECKOUT,
                };
                SafeboxCheckout { header, safe_pos: cell, item_pos: place.to_wire() }.to_wire_bytes()
            }
            Self::MoveWithin { from, to } => {
                let position = |cell: u8| ItemPos { window_type: StorageKind::Safebox.window(), cell: u16::from(cell) };
                // A count of zero is the whole stack, which is all the old client asks for.
                ItemMove { header: client_to_game::SAFEBOX_ITEM_MOVE, cell: position(from), cell_to: position(to), count: 0 }.to_wire_bytes()
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/storage.rs"]
mod tests;
