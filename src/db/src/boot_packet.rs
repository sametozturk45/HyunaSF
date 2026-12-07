//! `DG_BOOT`: the one big packet that gives a game core every table it needs (port of `QUERY_BOOT`).
//!
//! Layout (little endian): `u32 total_size | u8 version | sections... | u16 0xFFFF`. Every section is
//! `u16 element_size | u16 element_count | elements`, so a core can detect struct size mismatches
//! between db and game before it parses anything. Sections, in this exact order:
//! mobs, items, shops, skills, refines, item attributes, rare attributes, costume attributes, banwords,
//! lands, object protos, objects, **`i32` unix time**, item id ranges (count 1: working + spare),
//! GM hosts (16 byte strings), GM admins, monarch (count 1), monarch candidates, biolog missions /
//! rewards / monsters.

use bytes::{BufMut, Bytes, BytesMut};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable, Land, MonarchInfo, Object, TMonarchCandidacy};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use thiserror::Error;

use crate::boot::BootData;

/// Packet format version (`bPacketVersion`).
pub const BOOT_PACKET_VERSION: u8 = 6;
/// Marks the end of the packet; other systems send their own packets after it.
const END_MARKER: u16 = 0xFFFF;
/// Width of a GM host entry on the wire.
const HOST_ENTRY_LENGTH: usize = 16;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BootPacketError {
    #[error("section `{section}` has {count} elements, more than the 65535 the format can count")]
    TooManyElements { section: &'static str, count: usize },
    #[error("element of section `{section}` is {size} bytes, more than the 65535 the format can describe")]
    ElementTooLarge { section: &'static str, size: usize },
}

/// The per-boot parts that are not plain tables.
pub struct BootPacketContext<'a> {
    /// Seconds since the unix epoch, as the 4 byte `time_t` of the original (i386) build.
    pub unix_time: i32,
    pub item_range: ItemIDRangeTable,
    pub spare_item_range: ItemIDRangeTable,
    pub gm_hosts: &'a [String],
    pub admins: &'a [AdminInfo],
    /// Monarchs and candidates as they are now (they change while the db runs).
    pub monarch: MonarchInfo,
    pub monarch_candidates: Vec<TMonarchCandidacy>,
    /// Guild lands and buildings as they are now.
    pub lands: Vec<Land>,
    pub objects: Vec<Object>,
}

/// Builds the payload of `DG_BOOT`.
pub fn encode_boot_packet(data: &BootData, context: &BootPacketContext) -> Result<Bytes, BootPacketError> {
    let mut packet = BytesMut::new();
    // The total size comes first but is only known at the end.
    packet.put_u32_le(0);
    packet.put_u8(BOOT_PACKET_VERSION);

    write_section(&mut packet, "mobs", &data.mobs)?;
    write_section(&mut packet, "items", &data.items)?;
    write_section(&mut packet, "shops", &data.shops)?;
    write_section(&mut packet, "skills", &data.skills)?;
    write_section(&mut packet, "refines", &data.refines)?;
    write_section(&mut packet, "item attributes", &data.item_attrs)?;
    write_section(&mut packet, "rare attributes", &data.item_rares)?;
    write_section(&mut packet, "costume attributes", &data.item_attr_costumes)?;
    write_section(&mut packet, "banwords", &data.banwords)?;
    write_section(&mut packet, "lands", &context.lands)?;
    write_section(&mut packet, "object protos", &data.object_protos)?;
    write_section(&mut packet, "objects", &context.objects)?;

    packet.put_i32_le(context.unix_time);

    // Working and spare range share one section whose count says 1 (kept as is).
    write_section_header(&mut packet, "item id ranges", ItemIDRangeTable::WIRE_SIZE, 1)?;
    context.item_range.encode(&mut packet);
    context.spare_item_range.encode(&mut packet);

    write_section_header(&mut packet, "gm hosts", HOST_ENTRY_LENGTH, context.gm_hosts.len())?;
    for host in context.gm_hosts {
        FixedCString::<HOST_ENTRY_LENGTH>::from_text(host).encode(&mut packet);
    }
    write_section(&mut packet, "admins", context.admins)?;

    write_section_header(&mut packet, "monarch", hyunasf_protocol::generated::tables::MonarchInfo::WIRE_SIZE, 1)?;
    context.monarch.encode(&mut packet);
    write_section(&mut packet, "monarch candidates", &context.monarch_candidates)?;

    write_section(&mut packet, "biolog missions", &data.biolog_missions)?;
    write_section(&mut packet, "biolog rewards", &data.biolog_rewards)?;
    write_section(&mut packet, "biolog monsters", &data.biolog_monsters)?;

    packet.put_u16_le(END_MARKER);

    let total_size = packet.len() as u32;
    packet[..4].copy_from_slice(&total_size.to_le_bytes());
    Ok(packet.freeze())
}

fn write_section_header(packet: &mut BytesMut, section: &'static str, element_size: usize, count: usize) -> Result<(), BootPacketError> {
    let element_size_field = u16::try_from(element_size).map_err(|_| BootPacketError::ElementTooLarge { section, size: element_size })?;
    let count_field = u16::try_from(count).map_err(|_| BootPacketError::TooManyElements { section, count })?;
    packet.put_u16_le(element_size_field);
    packet.put_u16_le(count_field);
    Ok(())
}

fn write_section<T: WireCodec>(packet: &mut BytesMut, section: &'static str, elements: &[T]) -> Result<(), BootPacketError> {
    write_section_header(packet, section, T::WIRE_SIZE, elements.len())?;
    for element in elements {
        element.encode(packet);
    }
    Ok(())
}

/// `DG_RELOAD_PROTO` payload: skills, banwords, items, mobs, each as `u16 count | elements` (no size words).
pub fn encode_reload_proto_packet(data: &BootData) -> Result<Bytes, BootPacketError> {
    let mut packet = BytesMut::new();
    write_counted(&mut packet, "skills", &data.skills)?;
    write_counted(&mut packet, "banwords", &data.banwords)?;
    write_counted(&mut packet, "items", &data.items)?;
    write_counted(&mut packet, "mobs", &data.mobs)?;
    Ok(packet.freeze())
}

fn write_counted<T: WireCodec>(packet: &mut BytesMut, section: &'static str, elements: &[T]) -> Result<(), BootPacketError> {
    let count = u16::try_from(elements.len()).map_err(|_| BootPacketError::TooManyElements { section, count: elements.len() })?;
    packet.put_u16_le(count);
    for element in elements {
        element.encode(packet);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/unit/db/boot_packet.rs"]
mod tests;
