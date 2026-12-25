//! Interventions in the running game: what a management tool may ask for, what the db service orders from the cores
//! and how both answer. Written by hand; the original had only the text commands of its P2P port (`input_p2p.cpp`,
//! `ProcessTextLine`: `NOTICE`, `DC`, `USER_COUNT`), protected by a password in the source.
//!
//! * [`ManagementRequest`] / [`ManagementResponse`]: between a tool and the db service (the crate
//!   `hyunasf-management` carries them);
//! * [`CoreOrder`] / [`CoreAnswer`]: between the db service and a game core, on their ordinary link.
//!
//! See `docs/architecture/management-channel.md`.

use thiserror::Error;

use crate::generated::constants::{CHEQUE_MAX, GOLD_MAX, ITEM_ATTRIBUTE_MAX_NUM};
use crate::generated::tables::{BiologMissionsProto, PlayerItem};
use crate::message_codec::Packed;
use crate::{message_enum, message_struct};

/// Packet headers of the orders; the numbers are free in the original lists.
pub mod headers {
    /// `db -> game`: one [`super::CoreOrder`]; the handle of the frame is the number of the order.
    pub const DB_TO_GAME_ORDER: u8 = 240;
    /// `game -> db`: the [`super::CoreAnswer`] under the same handle.
    pub const GAME_TO_DB_ORDER_ANSWER: u8 = 242;
}

/// Largest stack one gift may make: the limit of a stack in the game.
pub const MAXIMUM_GIFT_COUNT: u32 = 200;
/// Bonus slots of an item.
pub const MAXIMUM_BONUSES: u32 = ITEM_ATTRIBUTE_MAX_NUM;
/// Sockets of an item a stone can be set into.
pub const MAXIMUM_STONES: u32 = 3;
pub const MAXIMUM_GOLD: u32 = GOLD_MAX;
pub const MAXIMUM_CHEQUE: u32 = CHEQUE_MAX;
/// Longest announcement in characters (one line of the client's chat).
pub const MAXIMUM_ANNOUNCEMENT_LENGTH: u32 = 255;

/// A bonus of an item: the `APPLY_*` number and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBonus {
    pub kind: u8,
    pub value: i16,
}

message_struct!(ItemBonus { kind, value });

/// An item that is to be made for a character.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemGift {
    pub vnum: u32,
    pub count: u32,
    /// Exactly these bonuses; `None` makes the item as a shop or a quest does (only what it always has).
    pub bonuses: Option<Vec<ItemBonus>>,
    /// Stones set into the sockets, from the first one on.
    pub stones: Vec<u32>,
}

message_struct!(ItemGift { vnum, count, bonuses, stones });

/// What is to be changed on an item a character already has; `None` leaves it as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemEdit {
    pub count: Option<u32>,
    /// Exactly these bonuses afterwards; an empty list takes them all away.
    pub bonuses: Option<Vec<ItemBonus>>,
    /// The stone in each socket from the first one on, 0 for none. Sockets behind the end of the list stay.
    pub stones: Option<Vec<u32>>,
}

message_struct!(ItemEdit { count, bonuses, stones });

/// A mission of the biologist, as far as the progress of a character depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiologistMission {
    /// The number in the table (`biolog_missions`), from 0 in a row.
    pub number: u8,
    /// How many items complete it.
    pub item_count: u16,
}

message_struct!(BiologistMission { number, item_count });

impl From<&BiologMissionsProto> for BiologistMission {
    fn from(row: &BiologMissionsProto) -> Self {
        Self { number: row.mission, item_count: row.required_item_count }
    }
}

/// How far a character is with the biologist (`PlayerTable::biolog_actual_mission`, `biolog_collected_items`,
/// `biolog_cooldown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiologistProgress {
    /// The current mission; every one before it is done. One behind the last: all are done.
    pub mission: u8,
    /// Items accepted for the current mission.
    pub collected: u16,
    /// When the next item may be handed in, in unix seconds; 0 when there is no wait.
    pub ready_at: i32,
}

message_struct!(BiologistProgress { mission, collected, ready_at });

/// What is to be set. `None` leaves a value as it is, except that another mission starts from nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BiologistChange {
    pub mission: Option<u8>,
    pub collected: Option<u16>,
    /// The next item may be handed in at once.
    pub end_wait: bool,
}

message_struct!(BiologistChange { mission, collected, end_wait });

impl BiologistChange {
    /// The progress after the change, by the rules of the original `CBiologSystem` (`BiologSystemManager.cpp`): every
    /// accepted item counts one up, and the one that completes a mission moves the character to the next with nothing
    /// collected and no wait. So a full count can never be stored: the character would be stuck with it. The change is
    /// refused with [`ManagementFailure::BadAmount`], whose maximum is that of the value that is too large.
    pub fn apply(&self, before: BiologistProgress, missions: &[BiologistMission]) -> Result<BiologistProgress, ManagementFailure> {
        let mission = self.mission.unwrap_or(before.mission);
        if usize::from(mission) > missions.len() {
            return Err(ManagementFailure::BadAmount { maximum: missions.len() as u32 });
        }
        let is_other_mission = mission != before.mission;
        let collected = self.collected.unwrap_or(if is_other_mission { 0 } else { before.collected });
        // Behind the last mission there is nothing to collect.
        let wanted = missions.iter().find(|known| known.number == mission).map_or(1, |known| known.item_count);
        if collected >= wanted {
            return Err(ManagementFailure::BadAmount { maximum: u32::from(wanted.saturating_sub(1)) });
        }
        Ok(BiologistProgress { mission, collected, ready_at: if self.end_wait || is_other_mission { 0 } else { before.ready_at } })
    }
}

/// What a tool asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementRequest {
    /// The characters that are in the game.
    ListCharacters,
    GiveItem { player_id: u32, gift: ItemGift },
    /// The whole stack goes, wherever the character carries or wears it.
    RemoveItem { player_id: u32, item_id: u32 },
    /// Sets the purse to these amounts; `None` leaves one as it is.
    SetMoney { player_id: u32, gold: Option<u32>, cheque: Option<u32> },
    /// The character is stored and its client disconnected.
    Kick { player_id: u32 },
    /// A line everybody in the game reads.
    Announce { text: String },
    /// Changes an item the character carries or wears (see [`ItemEdit`]).
    EditItem { player_id: u32, item_id: u32, count: Option<u32>, bonuses: Option<Vec<ItemBonus>>, stones: Option<Vec<u32>> },
    /// Sets how far the character is with the biologist (see [`BiologistChange`]).
    SetBiologist { player_id: u32, mission: Option<u8>, collected: Option<u16>, end_wait: bool },
}

message_enum!(ManagementRequest {
    1 => ListCharacters {},
    2 => GiveItem { player_id, gift },
    3 => RemoveItem { player_id, item_id },
    4 => SetMoney { player_id, gold, cheque },
    5 => Kick { player_id },
    6 => Announce { text },
    7 => EditItem { player_id, item_id, count, bonuses, stones },
    8 => SetBiologist { player_id, mission, collected, end_wait },
});

fn check_count(count: u32) -> Result<(), ManagementFailure> {
    if (1..=MAXIMUM_GIFT_COUNT).contains(&count) { Ok(()) } else { Err(ManagementFailure::BadCount { maximum: MAXIMUM_GIFT_COUNT }) }
}

fn check_bonuses(bonuses: &[ItemBonus]) -> Result<(), ManagementFailure> {
    if bonuses.len() > MAXIMUM_BONUSES as usize {
        return Err(ManagementFailure::TooManyBonuses { maximum: MAXIMUM_BONUSES });
    }
    if bonuses.iter().any(|bonus| bonus.kind == 0 || bonus.value == 0) { Err(ManagementFailure::EmptyBonus) } else { Ok(()) }
}

fn check_stones(stones: &[u32]) -> Result<(), ManagementFailure> {
    if stones.len() > MAXIMUM_STONES as usize { Err(ManagementFailure::TooManyStones { sockets: MAXIMUM_STONES }) } else { Ok(()) }
}

impl ItemGift {
    /// The limits that need no table.
    pub fn check(&self) -> Result<(), ManagementFailure> {
        check_count(self.count)?;
        check_bonuses(self.bonuses.as_deref().unwrap_or_default())?;
        check_stones(&self.stones)
    }
}

impl ItemEdit {
    /// The limits that need no table.
    pub fn check(&self) -> Result<(), ManagementFailure> {
        self.count.map_or(Ok(()), check_count)?;
        check_bonuses(self.bonuses.as_deref().unwrap_or_default())?;
        check_stones(self.stones.as_deref().unwrap_or_default())
    }
}

impl ManagementRequest {
    /// The limits that need no table: what no server would ever accept. The rest (does the item exist, has it
    /// sockets, is there room) is decided where the item table is.
    pub fn check(&self) -> Result<(), ManagementFailure> {
        match self {
            Self::GiveItem { gift, .. } => gift.check(),
            Self::EditItem { count: None, bonuses: None, stones: None, .. } => Err(ManagementFailure::NothingToDo),
            Self::EditItem { count, bonuses, stones, .. } => {
                count.map_or(Ok(()), check_count)?;
                check_bonuses(bonuses.as_deref().unwrap_or_default())?;
                check_stones(stones.as_deref().unwrap_or_default())
            }
            Self::SetBiologist { mission: None, collected: None, end_wait: false, .. } => Err(ManagementFailure::NothingToDo),
            Self::SetMoney { gold: None, cheque: None, .. } => Err(ManagementFailure::NothingToDo),
            Self::SetMoney { gold, cheque, .. } => {
                if gold.is_some_and(|gold| gold > MAXIMUM_GOLD) {
                    return Err(ManagementFailure::BadAmount { maximum: MAXIMUM_GOLD });
                }
                if cheque.is_some_and(|cheque| cheque > MAXIMUM_CHEQUE) {
                    return Err(ManagementFailure::BadAmount { maximum: MAXIMUM_CHEQUE });
                }
                Ok(())
            }
            Self::Announce { text } => {
                let length = text.chars().count();
                if text.trim().is_empty() || length > MAXIMUM_ANNOUNCEMENT_LENGTH as usize || text.chars().any(char::is_control) {
                    return Err(ManagementFailure::BadText { maximum: MAXIMUM_ANNOUNCEMENT_LENGTH });
                }
                Ok(())
            }
            Self::ListCharacters | Self::RemoveItem { .. } | Self::Kick { .. } | Self::SetBiologist { .. } => Ok(()),
        }
    }
}

/// A character that is in the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineCharacter {
    pub player_id: u32,
    pub character_name: String,
    pub account_id: u32,
    pub account_name: String,
    pub level: u8,
    pub channel: u8,
    pub core_name: String,
    pub map_index: i32,
}

message_struct!(OnlineCharacter { player_id, character_name, account_id, account_name, level, channel, core_name, map_index });

/// What the purse held before and holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoneyChange {
    pub gold_before: i32,
    pub cheque_before: i32,
    pub gold: i32,
    pub cheque: i32,
}

message_struct!(MoneyChange { gold_before, cheque_before, gold, cheque });

/// An item something was done with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandledItem {
    /// The number of the item; of the stack it joined when a gift was put onto one.
    pub item_id: u32,
    pub vnum: u32,
    /// How many were given or taken.
    pub count: u32,
}

message_struct!(HandledItem { item_id, vnum, count });

/// An item as it was or is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemState {
    pub item_id: u32,
    pub vnum: u32,
    pub count: u32,
    pub bonuses: Vec<ItemBonus>,
    /// All sockets with their raw values: 0 closed, 1 open and empty, otherwise the stone in it; items without
    /// sockets for stones keep times and states there.
    pub sockets: Vec<i32>,
}

message_struct!(ItemState { item_id, vnum, count, bonuses, sockets });

impl From<&PlayerItem> for ItemState {
    fn from(item: &PlayerItem) -> Self {
        let bonuses = item.attr.iter().filter(|slot| slot.kind != 0).map(|slot| ItemBonus { kind: slot.kind, value: slot.value }).collect();
        Self { item_id: item.id, vnum: item.vnum, count: item.count, bonuses, sockets: item.sockets.to_vec() }
    }
}

/// The answer to a [`ManagementRequest`]. `in_game` tells whether the character saw it happen; otherwise the stored
/// character was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementResponse {
    Characters { characters: Vec<OnlineCharacter> },
    ItemGiven { item: HandledItem, in_game: bool },
    ItemRemoved { item: HandledItem, in_game: bool },
    MoneySet { money: MoneyChange, in_game: bool },
    Kicked,
    /// How many characters in the game got the line.
    Announced { reached: u32 },
    Failed { failure: ManagementFailure },
    ItemEdited { before: ItemState, item: ItemState, in_game: bool },
    BiologistSet { before: BiologistProgress, progress: BiologistProgress, in_game: bool },
}

message_enum!(ManagementResponse {
    1 => Characters { characters },
    2 => ItemGiven { item, in_game },
    3 => ItemRemoved { item, in_game },
    4 => MoneySet { money, in_game },
    5 => Kicked {},
    6 => Announced { reached },
    7 => Failed { failure },
    8 => ItemEdited { before, item, in_game },
    9 => BiologistSet { before, progress, in_game },
});

/// Why a request was not carried out. Except for [`ManagementFailure::OutcomeUnknown`] nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManagementFailure {
    #[error("there is no such character")]
    UnknownCharacter,
    #[error("the character is entering the game or changing maps, try again in a moment")]
    CharacterBusy,
    #[error("the character is not in the game")]
    NotInGame,
    #[error("there is no item {vnum}")]
    UnknownItemKind { vnum: u32 },
    #[error("the count must be between 1 and {maximum}")]
    BadCount { maximum: u32 },
    #[error("this item does not stack, the count must be 1")]
    NotStackable,
    #[error("an item has at most {maximum} bonuses")]
    TooManyBonuses { maximum: u32 },
    #[error("a bonus needs a kind and a value")]
    EmptyBonus,
    #[error("items that stack have no bonuses")]
    BonusesOnStack,
    #[error("this item has {sockets} sockets for stones")]
    TooManyStones { sockets: u32 },
    #[error("item {vnum} is not a stone")]
    NotAStone { vnum: u32 },
    #[error("the inventory has no room for the item")]
    NoRoom,
    #[error("the character does not carry this item")]
    ItemNotFound,
    #[error("no amount is given")]
    NothingToDo,
    #[error("the amount must be between 0 and {maximum}")]
    BadAmount { maximum: u32 },
    #[error("the text must have 1 to {maximum} characters on one line that the client can show")]
    BadText { maximum: u32 },
    #[error("no game core is running")]
    NoGameCore,
    #[error("the game core did not answer in time; it is unknown whether it was done")]
    OutcomeUnknown,
    #[error("the server could not do it, its log has the reason")]
    Internal,
}

message_enum!(ManagementFailure {
    1 => UnknownCharacter {},
    2 => CharacterBusy {},
    3 => NotInGame {},
    4 => UnknownItemKind { vnum },
    5 => BadCount { maximum },
    6 => NotStackable {},
    7 => TooManyBonuses { maximum },
    8 => EmptyBonus {},
    9 => BonusesOnStack {},
    10 => TooManyStones { sockets },
    11 => NotAStone { vnum },
    12 => NoRoom {},
    13 => ItemNotFound {},
    14 => NothingToDo {},
    15 => BadAmount { maximum },
    16 => BadText { maximum },
    17 => NoGameCore {},
    18 => OutcomeUnknown {},
    19 => Internal {},
});

/// Something a character in the game gets done to it; its own connection carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharacterOrder {
    GiveItem { gift: ItemGift },
    RemoveItem { item_id: u32 },
    SetMoney { gold: Option<u32>, cheque: Option<u32> },
    Kick,
    EditItem { item_id: u32, edit: ItemEdit },
    /// The missions come along: the db service has their table, the cores do not read it.
    SetBiologist { change: BiologistChange, missions: Vec<BiologistMission> },
}

message_enum!(CharacterOrder {
    1 => GiveItem { gift },
    2 => RemoveItem { item_id },
    3 => SetMoney { gold, cheque },
    4 => Kick {},
    5 => EditItem { item_id, edit },
    6 => SetBiologist { change, missions },
});

/// What the db service orders from a game core.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreOrder {
    ToCharacter { player_id: u32, order: CharacterOrder },
    /// A line for every character on the core, as the bytes the client shows.
    Announce { text: Vec<u8> },
    /// Makes a gift for a character that is not in the game: the core has the item table and the rules of the
    /// inventory, the db service has the items (`items`) and stores the result.
    PrepareGift { player_id: u32, items: Vec<Packed<PlayerItem>>, gift: ItemGift },
    /// Changes an item of a character that is not in the game, for the same reason.
    PrepareEdit { item: Packed<PlayerItem>, edit: ItemEdit },
}

message_enum!(CoreOrder {
    1 => ToCharacter { player_id, order },
    2 => Announce { text },
    3 => PrepareGift { player_id, items, gift },
    4 => PrepareEdit { item, edit },
});

/// The answer of the core. What a character got done to it was sent to be stored before the answer.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreAnswer {
    ItemGiven { item: HandledItem },
    ItemRemoved { item: HandledItem },
    MoneySet { money: MoneyChange },
    Kicked,
    Announced { reached: u32 },
    /// The row to store: a new item, or the stack the gift joined with its new count.
    GiftPrepared { item: HandledItem, row: Packed<PlayerItem> },
    Failed { failure: ManagementFailure },
    ItemEdited { before: ItemState, item: ItemState },
    /// The row to store.
    EditPrepared { row: Packed<PlayerItem> },
    BiologistSet { before: BiologistProgress, progress: BiologistProgress },
}

message_enum!(CoreAnswer {
    1 => ItemGiven { item },
    2 => ItemRemoved { item },
    3 => MoneySet { money },
    4 => Kicked {},
    5 => Announced { reached },
    6 => GiftPrepared { item, row },
    7 => Failed { failure },
    8 => ItemEdited { before, item },
    9 => EditPrepared { row },
    10 => BiologistSet { before, progress },
});

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/management.rs"]
mod tests;
