//! How a quest shows up in the quest list of the client (original `QuestState` title/clock/counter/icon members and
//! `PC::SendQuestInfoPakcet`, packet `GC_QUEST_INFO`).
//!
//! A script sets what it wants to show (`q.set_title`, `q.start`, `q.set_counter_value`...). Only what changed is
//! sent, announced by a bit set in the packet; the client keeps the rest.

use hyunasf_protocol::generated::common_packets::QuestInfo;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;

/// Bits announcing which parts a `GC_QUEST_INFO` carries, in the order the parts follow the header.
pub const SEND_IS_BEGIN: u8 = 1 << 0;
pub const SEND_TITLE: u8 = 1 << 1;
pub const SEND_CLOCK_NAME: u8 = 1 << 2;
pub const SEND_CLOCK_VALUE: u8 = 1 << 3;
pub const SEND_COUNTER_NAME: u8 = 1 << 4;
pub const SEND_COUNTER_VALUE: u8 = 1 << 5;
pub const SEND_ICON_FILE: u8 = 1 << 6;

/// Sizes of the text parts on the wire (the text, zero padded, plus a terminating zero).
const TITLE_BYTES: usize = 30 + 1;
const CLOCK_NAME_BYTES: usize = 16 + 1;
const COUNTER_NAME_BYTES: usize = 16 + 1;
const ICON_FILE_BYTES: usize = 24 + 1;

/// What the client shows of one quest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestPresentation {
    /// The quest is on the list as running (the letter icon of the quest).
    pub is_begun: bool,
    pub title: String,
    pub clock_name: String,
    pub clock_value: i32,
    pub counter_name: String,
    pub counter_value: i32,
    pub icon_file: String,
    /// What changed since the last packet.
    pub pending_parts: u8,
}

impl QuestPresentation {
    /// Puts the quest on the list (original `SetCurrentQuestStartFlag`).
    pub fn begin(&mut self) {
        if !self.is_begun {
            self.is_begun = true;
            self.pending_parts |= SEND_IS_BEGIN;
        }
    }

    /// Takes the quest off the list (original `SetCurrentQuestDoneFlag`).
    pub fn finish(&mut self) {
        if self.is_begun {
            self.is_begun = false;
            self.pending_parts |= SEND_IS_BEGIN;
        }
    }

    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_string();
        self.pending_parts |= SEND_TITLE;
    }

    pub fn set_clock_name(&mut self, name: &str) {
        self.clock_name = name.to_string();
        self.pending_parts |= SEND_CLOCK_NAME;
    }

    pub fn set_clock_value(&mut self, value: i32) {
        self.clock_value = value;
        self.pending_parts |= SEND_CLOCK_VALUE;
    }

    pub fn set_counter_name(&mut self, name: &str) {
        self.counter_name = name.to_string();
        self.pending_parts |= SEND_COUNTER_NAME;
    }

    pub fn set_counter_value(&mut self, value: i32) {
        self.counter_value = value;
        self.pending_parts |= SEND_COUNTER_VALUE;
    }

    pub fn set_icon_file(&mut self, file: &str) {
        self.icon_file = file.to_string();
        self.pending_parts |= SEND_ICON_FILE;
    }

    /// The packet with the parts that changed, or `None` when nothing did. Forgets what it sent.
    pub fn take_packet(&mut self, quest_index: u32, category_index: u16) -> Option<Vec<u8>> {
        if self.pending_parts == 0 {
            return None;
        }
        let parts = std::mem::take(&mut self.pending_parts);
        let mut body = Vec::new();
        if parts & SEND_IS_BEGIN != 0 {
            body.push(u8::from(self.is_begun));
        }
        if parts & SEND_TITLE != 0 {
            push_text(&mut body, &self.title, TITLE_BYTES);
        }
        if parts & SEND_CLOCK_NAME != 0 {
            push_text(&mut body, &self.clock_name, CLOCK_NAME_BYTES);
        }
        if parts & SEND_CLOCK_VALUE != 0 {
            body.extend(self.clock_value.to_le_bytes());
        }
        if parts & SEND_COUNTER_NAME != 0 {
            push_text(&mut body, &self.counter_name, COUNTER_NAME_BYTES);
        }
        if parts & SEND_COUNTER_VALUE != 0 {
            body.extend(self.counter_value.to_le_bytes());
        }
        if parts & SEND_ICON_FILE != 0 {
            push_text(&mut body, &self.icon_file, ICON_FILE_BYTES);
        }
        let header = QuestInfo {
            header: game_to_client::QUEST_INFO,
            size: (<QuestInfo as WireCodec>::WIRE_SIZE + body.len()) as u16,
            index: quest_index as u16,
            c_index: category_index,
            flag: parts,
        };
        let mut bytes = header.to_wire_bytes();
        bytes.extend(body);
        Some(bytes)
    }
}

/// `text` cut and zero padded to exactly `width` bytes.
fn push_text(body: &mut Vec<u8>, text: &str, width: usize) {
    let bytes = text.as_bytes();
    let used = bytes.len().min(width - 1);
    body.extend_from_slice(&bytes[..used]);
    body.resize(body.len() + (width - used), 0);
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/quest_info.rs"]
mod tests;
