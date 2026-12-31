//! What the core reports for the log database (original `log.cpp`: `LogManager::ItemLog`, `CharLog`, `GoldBarLog`, ...).
//!
//! The original wrote a row wherever an item or gold moved, by hand and with a text for what happened. Here an action
//! is looked at from the outside: what the character held before ([`Holdings`]) and what it holds afterwards says which
//! items came and went and what it cost. The functions of this module turn that into events; the connection sends them
//! to the db service (`connection::reporting`), which writes them (`src/db/src/game_log.rs`).

use std::collections::BTreeMap;

use hyunasf_common::game_text;
use hyunasf_protocol::game_events::{EventCounterpart, EventItem, EventSubject, GameEvent, GameEventKind};
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerItemAttribute};

use crate::ground_items::GroundItem;
use crate::item_attributes::{AttributeScroll, attribute_count};
use crate::player_character::PlayerCharacter;
use crate::safebox::StorageKind;
use crate::trade::{Offer, Settlement};
use crate::treasure_chests::{OpenedChest, Reward};

/// `detail` of an item that fell to the ground because the inventory was full.
pub const NO_ROOM: &str = "NO_ROOM";
/// The item was broken into a look of the wardrobe.
pub const WARDROBE: &str = "WARDROBE";
/// `detail` of an item nobody picked up in time.
pub const LEFT_ON_GROUND: &str = "LEFT_ON_GROUND";
/// `detail` of what `/resetalldata` took.
pub const RESET_ALL_DATA: &str = "RESET_ALL_DATA";
/// `detail` of an item whose time or charge ran out.
pub const RUN_OUT: &str = "RUN_OUT";
/// `detail` of what the entrance of a dungeon cost.
pub const DUNGEON_ENTRANCE: &str = "DUNGEON";
/// `detail` of gold that was picked up or thrown away.
pub const GOLD_FROM_GROUND: &str = "PICKUP";
pub const GOLD_TO_GROUND: &str = "DROP";

/// An event without the character and the time, which the connection adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDraft {
    pub kind: GameEventKind,
    pub item: Option<EventItem>,
    pub gold_change: Option<i64>,
    pub cheque_change: Option<i64>,
    /// See [`new_operation_id`].
    pub operation_id: Option<u64>,
    pub counterpart: Option<EventCounterpart>,
    pub counterpart_vnum: Option<u32>,
    pub detail: Option<String>,
}

impl EventDraft {
    pub fn new(kind: GameEventKind) -> Self {
        Self { kind, item: None, gold_change: None, cheque_change: None, operation_id: None, counterpart: None, counterpart_vnum: None, detail: None }
    }

    pub fn item(self, item: EventItem) -> Self {
        Self { item: Some(item), ..self }
    }

    /// The change of the purse; no change is no value.
    pub fn gold(self, change: i64) -> Self {
        Self { gold_change: (change != 0).then_some(change), ..self }
    }

    pub fn counterpart(self, vnum: Option<u32>) -> Self {
        Self { counterpart_vnum: vnum, ..self }
    }

    pub fn detail(self, detail: impl Into<String>) -> Self {
        Self { detail: Some(detail.into()), ..self }
    }

    /// The whole event.
    pub fn happened(self, happened_at_ms: i64, subject: EventSubject) -> GameEvent {
        GameEvent { happened_at_ms, kind: self.kind, operation_id: self.operation_id, subject, item: self.item, gold_change: self.gold_change, cheque_change: self.cheque_change, counterpart: self.counterpart, counterpart_vnum: self.counterpart_vnum, detail: self.detail }
    }
}

/// The character of an event, as it is now.
pub fn subject_of(character: &PlayerCharacter, account_id: u32, ip_address: &str, map_index: i32) -> EventSubject {
    let (x, y, _) = character.position();
    EventSubject {
        account_id,
        character_id: character.player_id(),
        character_name: game_text::decode(character.table().name.as_bytes()),
        character_level: character.level_value(),
        ip_address: ip_address.to_string(),
        map_index,
        x,
        y,
    }
}

/// An item as events name it.
pub fn event_item(item: &PlayerItem) -> EventItem {
    EventItem { id: (item.id != 0).then_some(item.id), vnum: item.vnum, count: item.count }
}

/// What a character owned at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holdings {
    gold: i64,
    /// Vnum and count by item id.
    items: BTreeMap<u32, (u32, u32)>,
}

/// What came and what went between two moments; a stack that grew or shrank counts with the difference.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HoldingsChange {
    pub gained: Vec<EventItem>,
    pub lost: Vec<EventItem>,
    pub gold: i64,
}

impl Holdings {
    pub fn of(character: &PlayerCharacter) -> Self {
        Self { gold: i64::from(character.gold()), items: character.inventory.items().map(|item| (item.id, (item.vnum, item.count))).collect() }
    }

    pub fn change_to(&self, after: &Holdings) -> HoldingsChange {
        // What `one` has more of than `other`.
        let surplus = |one: &Holdings, other: &Holdings| -> Vec<EventItem> {
            let more = |(id, (vnum, count)): (&u32, &(u32, u32))| {
                let left = other.items.get(id).filter(|(other_vnum, _)| other_vnum == vnum).map_or(0, |(_, count)| *count);
                (*count > left).then(|| EventItem { id: Some(*id), vnum: *vnum, count: count - left })
            };
            one.items.iter().filter_map(more).collect()
        };
        HoldingsChange { gained: surplus(after, self), lost: surplus(self, after), gold: after.gold - self.gold }
    }
}

/// One event for each of the items.
fn each(kind: GameEventKind, items: &[EventItem]) -> impl Iterator<Item = EventDraft> + '_ {
    items.iter().map(move |item| EventDraft::new(kind).item(*item))
}

/// The items that went away, all for the same reason.
pub fn items_lost(kind: GameEventKind, change: &HoldingsChange) -> Vec<EventDraft> {
    each(kind, &change.lost).collect()
}

/// The items that came, all for the same reason.
pub fn items_gained(kind: GameEventKind, change: &HoldingsChange) -> Vec<EventDraft> {
    each(kind, &change.gained).collect()
}

/// A deal with a shopkeeper: what was bought or sold and the gold for it.
pub fn shop_deal(kind: GameEventKind, change: &HoldingsChange, shopkeeper_vnum: Option<u32>) -> Vec<EventDraft> {
    let items = if kind == GameEventKind::NpcShopBuy { &change.gained } else { &change.lost };
    each(kind, items).take(1).map(|draft| draft.gold(change.gold).counterpart(shopkeeper_vnum)).collect()
}

/// What a quest did to a player: gifts are rewards, items it took were handed in, gold it took was paid.
pub fn quest_effects(quest: &str, change: &HoldingsChange, experience: u32) -> Vec<EventDraft> {
    let mut drafts: Vec<EventDraft> = each(GameEventKind::QuestReward, &change.gained).chain(each(GameEventKind::ItemUse, &change.lost)).collect();
    match change.gold {
        0 => {}
        1.. => drafts.push(EventDraft::new(GameEventKind::QuestReward).gold(change.gold)),
        _ => drafts.push(EventDraft::new(GameEventKind::GoldChange).gold(change.gold)),
    }
    let mut drafts: Vec<EventDraft> = drafts.into_iter().map(|draft| draft.detail(quest)).collect();
    if experience > 0 {
        drafts.push(EventDraft::new(GameEventKind::QuestReward).detail(format!("{quest} (exp {experience})")));
    }
    drafts
}

/// A refine that was decided: `before` was tried, `refined_vnum` is what it would become. The fee is in the change.
pub fn refine_attempt(before: &PlayerItem, refined_vnum: u32, change: &HoldingsChange) -> EventDraft {
    let result = change.gained.iter().find(|item| item.vnum == refined_vnum).or(change.gained.first());
    let kind = if result.is_some_and(|item| item.vnum == refined_vnum) { GameEventKind::RefineSuccess } else { GameEventKind::RefineFail };
    let detail = match result {
        Some(item) => format!("{} -> {}", before.vnum, item.vnum),
        None if change.lost.iter().any(|item| item.id == Some(before.id)) => format!("{} -> DESTROYED", before.vnum),
        None => format!("{} -> UNCHANGED", before.vnum),
    };
    EventDraft::new(kind).item(EventItem { id: Some(before.id), vnum: before.vnum, count: 1 }).gold(change.gold).detail(detail)
}

/// A refine of dragon soul stones; nothing when it was refused (nothing went into it).
pub fn dragon_soul_refine(has_succeeded: bool, change: &HoldingsChange) -> Option<EventDraft> {
    let offered = change.lost.first()?;
    let kind = if has_succeeded { GameEventKind::RefineSuccess } else { GameEventKind::RefineFail };
    let used = change.lost.iter().map(|item| format!("{} x{}", item.vnum, item.count)).collect::<Vec<_>>().join(", ");
    let result = change.gained.first().map_or_else(|| "DESTROYED".to_string(), |item| item.vnum.to_string());
    Some(EventDraft::new(kind).item(*offered).gold(change.gold).detail(format!("{used} -> {result}")))
}

/// The bonuses of an item as `kind:value` pairs.
pub fn attributes_text(attributes: &[PlayerItemAttribute]) -> String {
    attributes.iter().filter(|attribute| attribute.kind != 0).map(|attribute| format!("{}:{}", attribute.kind, attribute.value)).collect::<Vec<_>>().join(" ")
}

/// An item was put onto another one (`before` and `after`: the other one). A bonus scroll is an event of the item it
/// was used on; everything else is a use of what was used up.
pub fn item_used_on_item(scroll: Option<AttributeScroll>, before: &PlayerItem, after: Option<&PlayerItem>, change: &HoldingsChange) -> Vec<EventDraft> {
    let Some(scroll) = scroll else {
        return each(GameEventKind::ItemUse, &change.lost).map(|draft| draft.detail(format!("on {} ({})", before.id, before.vnum))).collect();
    };
    let attributes = after.map_or(&before.attr, |after| &after.attr);
    // A refused scroll stays and changes nothing.
    if change.lost.is_empty() && *attributes == before.attr {
        return Vec::new();
    }
    let kind = match scroll {
        AttributeScroll::Change | AttributeScroll::ChangeWithLevels => GameEventKind::AttributeChange,
        AttributeScroll::Add | AttributeScroll::AddFifth if attribute_count(attributes) > attribute_count(&before.attr) => GameEventKind::AttributeAddSuccess,
        AttributeScroll::Add | AttributeScroll::AddFifth => GameEventKind::AttributeAddFail,
    };
    let detail = match kind {
        GameEventKind::AttributeChange => format!("{} -> {}", attributes_text(&before.attr), attributes_text(attributes)),
        _ => attributes_text(attributes),
    };
    vec![EventDraft::new(kind).item(event_item(before)).detail(detail)]
}

/// A command of a game master with what it put into the character's own hands, and the other character it was aimed at.
pub fn game_master_command(command: &str, change: &HoldingsChange, target: Option<EventCounterpart>) -> EventDraft {
    let draft = EventDraft { counterpart: target, ..EventDraft::new(GameEventKind::GmCommand).gold(change.gold).detail(format!("/{command}")) };
    match change.gained.first() {
        Some(item) => draft.item(*item),
        None => draft,
    }
}

/// Chests of one kind were opened: a use of so many of them, the detail says what was inside, equal things added up.
/// Nothing when they stayed closed.
pub fn chests_opened(chest: &PlayerItem, opened: &OpenedChest) -> Option<EventDraft> {
    let mut amounts: Vec<(String, u32)> = Vec::new();
    for reward in &opened.rewards {
        let (content, amount) = match reward {
            Reward::Item { vnum, count } => (vnum.to_string(), *count),
            Reward::Monster { vnum } => (format!("mob {vnum}"), 1),
        };
        match amounts.iter_mut().find(|(known, _)| *known == content) {
            Some((_, total)) => *total += amount,
            None => amounts.push((content, amount)),
        }
    }
    let contents = amounts.iter().map(|(content, amount)| format!("{content} x{amount}")).collect::<Vec<_>>().join(", ");
    (opened.opened > 0).then(|| EventDraft::new(GameEventKind::ItemUse).item(EventItem { count: opened.opened, ..event_item(chest) }).detail(format!("-> {contents}")))
}

/// One action that leaves several rows, such as those of both sides of a trade: they share its number and its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    pub id: u64,
    pub happened_at_ms: i64,
}

impl Operation {
    /// An action of this moment. Cores draw the numbers without asking each other: among 63 random bits the same one
    /// does not come up twice.
    pub fn now() -> Self {
        Self { id: fastrand::u64(1..=i64::MAX as u64), happened_at_ms: unix_milliseconds() }
    }
}

/// A trade as one side sees it: a row for every item and every kind of money it gave or received. The log has no column
/// for gaya, its amount is in the detail.
pub fn trade(settlement: &Settlement, operation_id: u64) -> Vec<EventDraft> {
    let rows = |kind: GameEventKind, offer: &Offer, sign: i64| -> Vec<EventDraft> {
        let mut drafts: Vec<EventDraft> = offer.items.iter().map(|item| EventDraft::new(kind).item(event_item(item))).collect();
        if offer.money.gold != 0 {
            drafts.push(EventDraft::new(kind).gold(sign * offer.money.gold));
        }
        if offer.money.cheque != 0 {
            drafts.push(EventDraft { cheque_change: Some(sign * offer.money.cheque), ..EventDraft::new(kind) });
        }
        if offer.money.gem != 0 {
            drafts.push(EventDraft::new(kind).detail(format!("gem {:+}", sign * offer.money.gem)));
        }
        drafts
    };
    let counterpart = EventCounterpart { character_id: settlement.partner.character_id, name: settlement.partner.name.clone() };
    let drafts = rows(GameEventKind::TradeGive, &settlement.giving, -1).into_iter().chain(rows(GameEventKind::TradeReceive, &settlement.receiving, 1));
    drafts.map(|draft| EventDraft { operation_id: Some(operation_id), counterpart: Some(counterpart.clone()), ..draft }).collect()
}

/// An item the character laid into the safebox (original `SAFEBOX PUT`).
pub fn put_into_safebox(item: &PlayerItem) -> EventDraft {
    EventDraft::new(GameEventKind::SafeboxPut).item(event_item(item))
}

/// An item the character took out of a storage (original `SAFEBOX GET`, `MALL GET`).
pub fn taken_from_storage(kind: StorageKind, item: &PlayerItem) -> EventDraft {
    let event = match kind {
        StorageKind::Safebox => GameEventKind::SafeboxGet,
        StorageKind::Mall => GameEventKind::MallGet,
    };
    EventDraft::new(event).item(event_item(item))
}

/// Something a player threw away and nobody took. What monsters drop is left out: most of it is never picked up, and
/// that it fell is on record.
pub fn vanished_from_ground(item: &GroundItem, happened_at_ms: i64) -> Option<GameEvent> {
    let original = item.original.as_ref()?;
    let subject = EventSubject { map_index: item.map_index, x: item.x, y: item.y, ..EventSubject::default() };
    let lost = EventItem { count: item.count, ..event_item(original) };
    Some(EventDraft::new(GameEventKind::ItemDestroy).item(lost).detail(LEFT_ON_GROUND).happened(happened_at_ms, subject))
}

/// Milliseconds since 1970 (UTC).
pub fn unix_milliseconds() -> i64 {
    // A clock before 1970 counts as 1970.
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/event_log.rs"]
mod tests;
