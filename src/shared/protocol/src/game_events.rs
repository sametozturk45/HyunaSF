//! What a game core tells the db service about the characters on it: the events for the log database and who is in
//! the game. Written by hand: the original wrote its logs from the game core straight into `srv1_log` (`log.cpp`,
//! `LogManager`) and asked the other cores for a player over P2P.
//!
//! A core only reports; which tables and columns there are is the business of the db service.

use crate::{message_enum, message_struct};

/// Packet headers of these messages (`game -> db`); the numbers are free in the original list.
pub mod headers {
    /// A list of [`super::LogRecord`].
    pub const GAME_TO_DB_LOG: u8 = 240;
    /// One [`super::PresenceChange`].
    pub const GAME_TO_DB_PRESENCE: u8 = 241;
    /// The name of the core (a text; `HOSTNAME` of its configuration), once after `GD_SETUP`.
    pub const GAME_TO_DB_CORE_NAME: u8 = 243;
}

/// What happened. The names of the codes are those of `hyn_log.game_event.event_type`
/// (`src/db/scripts/mariadb/KURULUM.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameEventKind {
    Login,
    Logout,
    ItemPickup,
    ItemDrop,
    ItemLoot,
    ItemUse,
    ItemDelete,
    ItemDestroy,
    GoldChange,
    NpcShopBuy,
    NpcShopSell,
    RefineSuccess,
    RefineFail,
    AttributeAddSuccess,
    AttributeAddFail,
    AttributeChange,
    LevelUp,
    QuestReward,
    GmCommand,
    TradeGive,
    TradeReceive,
    SafeboxPut,
    SafeboxGet,
    MallGet,
}

message_enum!(GameEventKind {
    1 => Login {}, 2 => Logout {}, 3 => ItemPickup {}, 4 => ItemDrop {}, 5 => ItemLoot {}, 6 => ItemUse {}, 7 => ItemDelete {},
    8 => ItemDestroy {}, 9 => GoldChange {}, 10 => NpcShopBuy {}, 11 => NpcShopSell {}, 12 => RefineSuccess {}, 13 => RefineFail {},
    14 => AttributeAddSuccess {}, 15 => AttributeAddFail {}, 16 => AttributeChange {}, 17 => LevelUp {}, 18 => QuestReward {},
    19 => GmCommand {}, 20 => TradeGive {}, 21 => TradeReceive {}, 22 => SafeboxPut {}, 23 => SafeboxGet {}, 24 => MallGet {},
});

impl GameEventKind {
    /// The code in the log database.
    pub fn code(self) -> &'static str {
        match self {
            Self::Login => "LOGIN",
            Self::Logout => "LOGOUT",
            Self::ItemPickup => "ITEM_PICKUP",
            Self::ItemDrop => "ITEM_DROP",
            Self::ItemLoot => "ITEM_LOOT",
            Self::ItemUse => "ITEM_USE",
            Self::ItemDelete => "ITEM_DELETE",
            Self::ItemDestroy => "ITEM_DESTROY",
            Self::GoldChange => "GOLD_CHANGE",
            Self::NpcShopBuy => "NPC_SHOP_BUY",
            Self::NpcShopSell => "NPC_SHOP_SELL",
            Self::RefineSuccess => "REFINE_SUCCESS",
            Self::RefineFail => "REFINE_FAIL",
            Self::AttributeAddSuccess => "ATTRIBUTE_ADD_SUCCESS",
            Self::AttributeAddFail => "ATTRIBUTE_ADD_FAIL",
            Self::AttributeChange => "ATTRIBUTE_CHANGE",
            Self::LevelUp => "LEVEL_UP",
            Self::QuestReward => "QUEST_REWARD",
            Self::GmCommand => "GM_COMMAND",
            Self::TradeGive => "TRADE_GIVE",
            Self::TradeReceive => "TRADE_RECEIVE",
            Self::SafeboxPut => "SAFEBOX_PUT",
            Self::SafeboxGet => "SAFEBOX_GET",
            Self::MallGet => "MALL_GET",
        }
    }
}

/// The character an event is about, as it was at that moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventSubject {
    pub account_id: u32,
    pub character_id: u32,
    pub character_name: String,
    pub character_level: u8,
    pub ip_address: String,
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
}

message_struct!(EventSubject { account_id, character_id, character_name, character_level, ip_address, map_index, x, y });

/// The item an event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventItem {
    /// `None` while the item has no number (what lies on the ground after a monster died).
    pub id: Option<u32>,
    pub vnum: u32,
    pub count: u32,
}

message_struct!(EventItem { id, vnum, count });

/// Another character an event is about, as it was at that moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventCounterpart {
    pub character_id: u32,
    pub name: String,
}

message_struct!(EventCounterpart { character_id, name });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEvent {
    /// Milliseconds since 1970 (UTC), when it happened.
    pub happened_at_ms: i64,
    pub kind: GameEventKind,
    /// Shared by the events of one action with several rows (a trade); a number no other action has.
    pub operation_id: Option<u64>,
    pub subject: EventSubject,
    pub item: Option<EventItem>,
    pub gold_change: Option<i64>,
    pub cheque_change: Option<i64>,
    /// The character on the other side.
    pub counterpart: Option<EventCounterpart>,
    /// The kind of the NPC or monster on the other side.
    pub counterpart_vnum: Option<u32>,
    pub detail: Option<String>,
}

message_struct!(GameEvent { happened_at_ms, kind, operation_id, subject, item, gold_change, cheque_change, counterpart, counterpart_vnum, detail });

/// Something a character said for others to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRecord {
    pub happened_at_ms: i64,
    pub kind: ChatRecordKind,
    pub subject: EventSubject,
    pub message: String,
}

message_struct!(ChatRecord { happened_at_ms, kind, subject, message });

/// The kinds of chat the server has so far (`hyn_log.chat_message.chat_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRecordKind {
    Talk,
}

message_enum!(ChatRecordKind { 1 => Talk {} });

impl ChatRecordKind {
    /// The code in the log database.
    pub fn code(self) -> &'static str {
        match self {
            Self::Talk => "TALK",
        }
    }
}

/// One row for the log database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogRecord {
    Event { event: GameEvent },
    Chat { chat: ChatRecord },
}

message_enum!(LogRecord { 1 => Event { event }, 2 => Chat { chat } });

/// A character that is in the game.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharacterPresence {
    pub player_id: u32,
    pub character_name: String,
    pub account_id: u32,
    pub account_name: String,
    pub level: u8,
    pub map_index: i32,
}

message_struct!(CharacterPresence { player_id, character_name, account_id, account_name, level, map_index });

/// A character came into the game, left it, or what is known about it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceChange {
    /// It is in the game (again sent when its level or map changes).
    InGame { character: CharacterPresence },
    /// It left the game. Everything it had stored was sent before this.
    Left { player_id: u32 },
}

message_enum!(PresenceChange { 1 => InGame { character }, 2 => Left { player_id } });

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/game_events.rs"]
mod tests;
