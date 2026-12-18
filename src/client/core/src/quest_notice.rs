//! What the server tells about one quest of the played character's quest list (`GC_QUEST_INFO`).
//!
//! The packet carries only the parts that changed: a bit set after the fixed head says which, and the parts
//! follow in the order of the bits (`CPythonNetworkStream::RecvQuestInfoPacket`; the server writes it in
//! `quest::quest_info`). Texts have a fixed width and end with a NUL byte.

use bytes::Buf;
use hyunasf_protocol::generated::common_packets::QuestInfo;
use hyunasf_protocol::wire::{WireCodec, WireError};

/// The bits that announce the parts of the packet (`QUEST_SEND_*`), in the order the parts follow the head.
pub mod quest_part {
    pub const IS_BEGIN: u8 = 1 << 0;
    pub const TITLE: u8 = 1 << 1;
    pub const CLOCK_NAME: u8 = 1 << 2;
    pub const CLOCK_VALUE: u8 = 1 << 3;
    pub const COUNTER_NAME: u8 = 1 << 4;
    pub const COUNTER_VALUE: u8 = 1 << 5;
    pub const ICON_FILE: u8 = 1 << 6;
}

/// Bytes of the text parts on the wire: the longest text plus its NUL byte.
const TITLE_BYTES: usize = 30 + 1;
const CLOCK_NAME_BYTES: usize = 16 + 1;
const COUNTER_NAME_BYTES: usize = 16 + 1;
const ICON_FILE_BYTES: usize = 24 + 1;

/// One `GC_QUEST_INFO`: the parts of a quest that changed; `None` for a part the packet does not carry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestNotice {
    /// The number the server knows the quest by.
    pub index: u16,
    /// The group of the quest list the quest belongs to (`c_index`).
    pub category: u16,
    /// `Some(true)`: the quest comes onto the list; `Some(false)`: it leaves it; `None`: it changes.
    pub is_begun: Option<bool>,
    pub title: Option<String>,
    /// What the quest's clock counts down to, in words.
    pub clock_name: Option<String>,
    /// Seconds the clock has left from now on.
    pub clock_value: Option<i32>,
    /// What the quest counts, in words.
    pub counter_name: Option<String>,
    pub counter_value: Option<i32>,
    /// The picture of the quest, a file of the quest icon directory.
    pub icon_file: Option<String>,
}

impl QuestNotice {
    /// Reads a whole packet, head included.
    pub fn decode(mut input: &[u8]) -> Result<Self, WireError> {
        let head = QuestInfo::decode(&mut input)?;
        let carries = |part: u8| head.flag & part != 0;
        // The parts are read in the order of their bits, whichever of them are there.
        let is_begun = carries(quest_part::IS_BEGIN).then(|| take_bytes(&mut input, 1).map(|bytes| bytes[0] != 0)).transpose()?;
        let title = carries(quest_part::TITLE).then(|| take_text(&mut input, TITLE_BYTES)).transpose()?;
        let clock_name = carries(quest_part::CLOCK_NAME).then(|| take_text(&mut input, CLOCK_NAME_BYTES)).transpose()?;
        let clock_value = carries(quest_part::CLOCK_VALUE).then(|| take_number(&mut input)).transpose()?;
        let counter_name = carries(quest_part::COUNTER_NAME).then(|| take_text(&mut input, COUNTER_NAME_BYTES)).transpose()?;
        let counter_value = carries(quest_part::COUNTER_VALUE).then(|| take_number(&mut input)).transpose()?;
        let icon_file = carries(quest_part::ICON_FILE).then(|| take_text(&mut input, ICON_FILE_BYTES)).transpose()?;
        Ok(Self { index: head.index, category: head.c_index, is_begun, title, clock_name, clock_value, counter_name, counter_value, icon_file })
    }
}

/// Takes the next `count` bytes off `input`.
fn take_bytes<'input>(input: &mut &'input [u8], count: usize) -> Result<&'input [u8], WireError> {
    if input.len() < count {
        return Err(WireError::InsufficientBytes { needed: count, available: input.len() });
    }
    let (taken, rest) = input.split_at(count);
    *input = rest;
    Ok(taken)
}

/// Takes a text of `width` bytes off `input`: what stands before its first NUL byte.
fn take_text(input: &mut &[u8], width: usize) -> Result<String, WireError> {
    let bytes = take_bytes(input, width)?;
    let text = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
    Ok(String::from_utf8_lossy(text).into_owned())
}

fn take_number(input: &mut &[u8]) -> Result<i32, WireError> {
    take_bytes(input, size_of::<i32>()).map(|mut bytes| bytes.get_i32_le())
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/quest_notice.rs"]
mod tests;
