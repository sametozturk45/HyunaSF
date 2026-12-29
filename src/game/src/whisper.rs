//! Whispers: private messages from one player to another (original `CInputMain::Whisper`, `ProcessTextTag`,
//! `CBanwordManager::ConvertString`).
//!
//! Pure rules only: what becomes of a text and which answer the sender gets. Texts and names stay the bytes the client
//! sent (see `chat.rs`). Whispers are not recorded anywhere (decision of the project owner, 2026-12-28).
//!
//! Not ported: the garbling between empires (`EMPIRE_LANGUAGE_CHECK: 0` turns it off), the price of a prism per item link
//! (`PRISM_ITEM_REQUIRE: 0`), and the spam score by address (`spam_db` is empty).

pub use hyunasf_protocol::core_relay::WhisperRefusal;
use hyunasf_protocol::generated::constants::{CHAT_MAX_LEN, WHISPER_TYPE_ERROR, WHISPER_TYPE_GM, WHISPER_TYPE_NORMAL, WHISPER_TYPE_NOT_EXIST, WHISPER_TYPE_SENDER_BLOCKED, WHISPER_TYPE_TARGET_BLOCKED};
use hyunasf_protocol::generated::game_to_client::Whisper;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use crate::block_mode::BlockMode;

/// The line a player reads who may not talk for a while (original `[LS;652]`).
pub const CHAT_BLOCKED_LINE: &str = "[LS;652]";
/// The item whose name the refusal of a colored text mentions (original `ITEM_PRISM`).
pub const ITEM_PRISM: u32 = 71_113;
/// This many whispers within [`FLOOD_WINDOW_MS`] end the connection (original `IncreaseChatCounter() >= 10`).
const FLOOD_LIMIT: u32 = 10;
/// The original set the counters of all players back every five seconds; here the time runs from a player's first whisper.
const FLOOD_WINDOW_MS: u32 = 5_000;

type PlayerName = FixedCString<25>;

/// Counts the whispers of one player.
#[derive(Debug, Default)]
pub struct FloodGuard {
    window_start_ms: u32,
    count: u32,
}

impl FloodGuard {
    /// Counts one more; `true` when it is one too many.
    pub fn is_flooding(&mut self, now_ms: u32) -> bool {
        if self.count == 0 || now_ms.wrapping_sub(self.window_start_ms) >= FLOOD_WINDOW_MS {
            *self = Self { window_start_ms: now_ms, count: 0 };
        }
        self.count += 1;
        self.count >= FLOOD_LIMIT
    }
}

/// Whether a whisper may go out. `target` is what the addressee refuses, `None` when nobody of that name is in the game.
pub fn check_delivery(sender: BlockMode, target: Option<BlockMode>) -> Result<(), WhisperRefusal> {
    if sender.blocks(BlockMode::WHISPER) {
        return Err(WhisperRefusal::SenderBlocks);
    }
    match target {
        None => Err(WhisperRefusal::NotInGame),
        Some(target) if target.blocks(BlockMode::WHISPER) => Err(WhisperRefusal::TargetBlocks),
        Some(_) => Ok(()),
    }
}

/// What a text turns into on its way.
#[derive(Debug, PartialEq, Eq)]
pub enum WhisperText {
    Empty,
    /// Colors without an item link are refused (original result 4 of `ProcessTextTag`).
    ColorsWithoutLink,
    Message { text: Vec<u8>, has_links: bool },
}

/// Prepares the bytes after the fixed part of the packet: up to the terminator, cut to the longest chat line, item links
/// named by number and banned words starred out.
pub fn prepare_text(raw: &[u8], banned_words: &[String]) -> WhisperText {
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len()).min(CHAT_MAX_LEN as usize);
    let tags = text_tags(&raw[..end]);
    let mut text = if tags.has_links { name_links_by_number(&raw[..end]) } else { raw[..end].to_vec() };
    text.truncate(CHAT_MAX_LEN as usize);
    star_out(&mut text, banned_words);
    if tags.has_colors && !tags.has_links {
        WhisperText::ColorsWithoutLink
    } else if text.is_empty() {
        WhisperText::Empty
    } else {
        WhisperText::Message { text, has_links: tags.has_links }
    }
}

struct TextTags {
    has_links: bool,
    has_colors: bool,
}

/// Looks for `|H` (a link) and `|c` (a color); `||` is a written bar (original `GetTextTagInfo`).
fn text_tags(text: &[u8]) -> TextTags {
    let mut tags = TextTags { has_links: false, has_colors: false };
    let mut position = 0;
    while position < text.len() {
        let tag = if text[position] == b'|' { text.get(position + 1) } else { None };
        match tag {
            Some(b'H') => tags.has_links = true,
            Some(b'c') => tags.has_colors = true,
            _ => {}
        }
        position += if matches!(tag, Some(b'|' | b'c' | b'H' | b'h')) { 2 } else { 1 };
    }
    tags
}

fn find(text: &[u8], wanted: &[u8], from: usize) -> Option<usize> {
    text.get(from..)?.windows(wanted.len()).position(|window| window == wanted).map(|offset| from + offset)
}

/// The name inside an item link (`|Hitem:<vnum in hex>:...|h[<name>]|h`) becomes `[IN;<vnum>]`, which every client shows in
/// its own language (original `__FormatHyperLinkItemString`). A link that is cut off or has no number stays as it is.
fn name_links_by_number(text: &[u8]) -> Vec<u8> {
    const LINK_START: &[u8] = b"|Hitem:";
    const NAME_START: &[u8] = b"|h[";
    let mut named = text.to_vec();
    let mut search_from = 0;
    while let Some(link) = find(&named, LINK_START, search_from) {
        let number_start = link + LINK_START.len();
        let Some(number_end) = find(&named, b":", number_start) else { break };
        let Some(name_start) = find(&named, NAME_START, number_end).map(|start| start + NAME_START.len()) else { break };
        let Some(name_end) = find(&named, b"]|h|", name_start) else { break };
        let vnum = std::str::from_utf8(&named[number_start..number_end]).ok().and_then(|digits| u32::from_str_radix(digits, 16).ok());
        search_from = name_end;
        if let Some(vnum) = vnum {
            let name = format!("[IN;{vnum}]");
            search_from = name_start + name.len();
            named.splice(name_start..name_end, name.into_bytes());
        }
    }
    named
}

/// Every banned word becomes stars. Like in the original the case counts: the words are stored in lower case.
fn star_out(text: &mut [u8], banned_words: &[String]) {
    for word in banned_words.iter().map(String::as_bytes).filter(|word| !word.is_empty()) {
        let mut position = 0;
        while position + word.len() <= text.len() {
            if text[position..].starts_with(word) {
                text[position..position + word.len()].fill(b'*');
                position += word.len();
            } else {
                position += 1;
            }
        }
    }
}

/// The whisper as the addressee gets it.
pub fn message_packet(sender_name: PlayerName, sender_empire: u8, is_game_master: bool, text: &[u8], has_links: bool) -> Vec<u8> {
    let kind = if is_game_master { WHISPER_TYPE_GM } else { WHISPER_TYPE_NORMAL };
    packet(kind, sender_name, sender_empire, has_links, text)
}

/// Tells the sender that the whisper to `target_name` did not arrive.
pub fn refusal_packet(refusal: WhisperRefusal, target_name: PlayerName) -> Vec<u8> {
    let kind = match refusal {
        WhisperRefusal::NotInGame => WHISPER_TYPE_NOT_EXIST,
        WhisperRefusal::TargetBlocks => WHISPER_TYPE_TARGET_BLOCKED,
        WhisperRefusal::SenderBlocks => WHISPER_TYPE_SENDER_BLOCKED,
    };
    packet(kind, target_name, 0, true, &[])
}

/// Tells the sender that a colored text needs an item link (`prism_name`: the item the line of the client mentions).
pub fn colors_refused_packet(target_name: PlayerName, prism_name: &[u8]) -> Vec<u8> {
    // The original sent this text with its terminator.
    packet(WHISPER_TYPE_ERROR, target_name, 0, true, &[b"[LS;1027;", prism_name, b"]\0"].concat())
}

fn packet(kind: u32, name_from: PlayerName, empire: u8, can_format: bool, text: &[u8]) -> Vec<u8> {
    let size = (<Whisper as WireCodec>::WIRE_SIZE + text.len()) as u16;
    let mut bytes = Whisper { header: game_to_client::WHISPER, size, kind: kind as u8, name_from, can_format, empire, country: FixedCString::default() }.to_wire_bytes();
    bytes.extend_from_slice(text);
    bytes
}

#[cfg(test)]
#[path = "../../../tests/unit/game/whisper.rs"]
mod tests;
