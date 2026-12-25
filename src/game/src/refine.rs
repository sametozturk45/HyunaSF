//! Refining an item into its next grade (original `char_item.cpp`: `CHARACTER::RefineInformation`, `DoRefine`,
//! `DoRefineWithScroll`, `RefineItem`, the blacksmith cases of `CanReceiveItem` / `ReceiveItem`;
//! `input_main.cpp`: `CInputMain::Refine`; `item_manager.cpp`: `CopyAllAttrTo`; `refine.cpp`: the refine potions of
//! `ENABLE_FEATURES_REFINE_SYSTEM`).
//!
//! A refine has two steps. First it is offered: the player hands an item to a blacksmith or puts a refine scroll
//! on it, and the server answers with the recipe (`GC_REFINE_INFORMATION`: result, materials, gold, chance) and
//! remembers what it offered ([`RefineWindow`]). Then the client answers with `CG_REFINE` and only then the
//! materials, the gold and the dice decide. A success puts the next grade in the place of the item; a failure at a
//! blacksmith destroys the item, a failure with a scroll usually sends it one grade back.
//!
//! Deliberate differences from the original (see `docs/game/phase4-game-service.md`, F4.20a):
//! - The answer must match the offer (same cell, same item, same kind). The original refined whatever item the
//!   answer named, with or without an offer, so a client could refine at a blacksmith's price anywhere.
//! - The refine potions count for the one attempt they were chosen for and are used up when it is decided. The
//!   original kept the chosen bonus in quest flags across attempts and only took the potions when an attempt was
//!   decided, so a potion could be chosen, the attempt refused (no gold), the potion sold and the bonus still used.
//! - Not ported: guild blacksmiths (no guilds yet: the fee is always the recipe's), the pity counter
//!   (`LIMIT_PITTY_REFINE`; no item of the data has it), the `update_refine_time` event flag (no event flags yet),
//!   refine logs, battle pass and achievements.

use hyunasf_protocol::generated::constants::{
    ARMOR_BODY, ARMOR_HEAD, ARMOR_SHIELD, ITEM_ARMOR, ITEM_METIN, ITEM_STONES_MAX_NUM, ITEM_USE, ITEM_WEAPON, LIMIT_LEVEL,
    REFINE_TYPE_BDRAGON, REFINE_TYPE_HYUNIRON, REFINE_TYPE_MONEY_ONLY, REFINE_TYPE_MUSIN, REFINE_TYPE_NORMAL, REFINE_TYPE_SCROLL, USE_TUNING,
};
use hyunasf_protocol::generated::game_to_client::{RefineClose, RefineInformation};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem, RefineTable};
use hyunasf_protocol::wire::WireCodec;

use crate::boot_tables::BootTables;
use crate::chat;
use crate::inventory::{self, ItemChange, WINDOW_INVENTORY};
use crate::item_apply_random;
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;
use crate::stone_setting::BROKEN_STONE_VNUM;

/// The blacksmith of the villages: everything below the special refine sets (original `BLACKSMITH_MOB`).
pub const BLACKSMITH_NPC: u32 = 20016;
/// The second blacksmith: only the special refine sets from 500 up (original `BLACKSMITH2_MOB`).
pub const SPECIAL_BLACKSMITH_NPC: u32 = 20091;
/// The guild blacksmiths for weapons, armor and accessories (original `BLACKSMITH_WEAPON_MOB` .. `_ACCESSORY_MOB`).
pub const GUILD_WEAPON_BLACKSMITH_NPC: u32 = 20044;
pub const GUILD_ARMOR_BLACKSMITH_NPC: u32 = 20045;
pub const GUILD_ACCESSORY_BLACKSMITH_NPC: u32 = 20046;
/// The blacksmiths of the demon tower: they refine for gold only (original `DEVILTOWER_BLACKSMITH_*_MOB`).
pub const DEMON_TOWER_WEAPON_BLACKSMITH_NPC: u32 = 20074;
pub const DEMON_TOWER_ARMOR_BLACKSMITH_NPC: u32 = 20075;
pub const DEMON_TOWER_ACCESSORY_BLACKSMITH_NPC: u32 = 20076;

/// The refine sets from this one up belong to the special blacksmith; the demon tower does not refine them.
pub const SPECIAL_REFINE_SET_START: u16 = 500;
/// The refine set the black dragon scroll is made for (original `GetRefineSet() != 702`).
pub const BLACK_DRAGON_REFINE_SET: u16 = 702;
/// The refine set no ordinary scroll works on (original `GetRefineSet() == 501`).
pub const SCROLL_REFUSING_REFINE_SET: u16 = 501;
/// The +4 spirit stones (original `28430 .. 28443`) are refined with one scroll only.
pub const BLACK_DRAGON_STONES: std::ops::RangeInclusive<u32> = 28430..=28443;
pub const BLACK_DRAGON_STONE_SCROLL_VNUM: u32 = 71056;
/// Spirit stones come in stacks; a scroll refines one of the stack (original `ENABLE_STONES_STACKFIX`, vnums
/// `28000 .. 29000`).
pub const STACKED_STONES: std::ops::RangeInclusive<u32> = 28000..=29000;

/// The kind of a refine scroll: its value 0 (original `enum_RefineScrolls`).
pub mod scroll_kind {
    /// Blessing scroll: the recipe's chance; a failure sends the item one grade back.
    pub const BLESSING: i32 = 0;
    /// Magic metal: the recipe's chance; a failure does not send the item back.
    pub const MAGIC_METAL: i32 = 1;
    /// Dragon god scroll: its own chances by grade.
    pub const DRAGON_GOD: i32 = 2;
    /// War god scroll: always works, up to +4.
    pub const WAR_GOD: i32 = 3;
    /// Blacksmith's handbook: its own chances by grade.
    pub const HANDBOOK: i32 = 4;
    /// Memo scroll: always works on the grade its value 1 names.
    pub const MEMO: i32 = 5;
    /// Black dragon scroll: the +4 spirit stones, 80 in a hundred.
    pub const BLACK_DRAGON: i32 = 6;
}

/// Chances of the dragon god scroll and of the handbook by the grade of the item (original `hyuniron_prob`,
/// `yagong_prob`; grades above 8 use the last one).
const DRAGON_GOD_CHANCES: [i32; 9] = [100, 75, 65, 55, 45, 40, 35, 25, 20];
const HANDBOOK_CHANCES: [i32; 9] = [100, 100, 90, 80, 70, 60, 50, 30, 20];
/// The war god scroll works up to this grade (exclusive).
const WAR_GOD_GRADE_LIMIT: i32 = 4;
/// The black dragon scroll works on stones of this grade.
const BLACK_DRAGON_STONE_GRADE: i32 = 4;
const BLACK_DRAGON_CHANCE: i32 = 80;
const CERTAIN_CHANCE: i32 = 100;
/// A refine for gold only (demon tower) is ten points less likely (original `prob -= 10`).
const GOLD_ONLY_PENALTY: i32 = 10;

/// The refine potions the client may choose and the points each adds to the chance (original
/// `REFINE_VNUM_POTION_*`, `REFINE_PERCENTAGE_*`), in the order of the `CG_REFINE` fields low, medium, extra.
pub const REFINE_POTIONS: [(u32, i32); 3] = [(56001, 5), (56002, 10), (56003, 15)];
/// The client's total of chosen bonus points may not go above this (original `lTotal > 100`).
const POTION_TOTAL_LIMIT: u8 = 100;

/// How near a player has to stand to hand an item to a blacksmith (original `CanReceiveItem`: 2000).
pub const HANDING_DISTANCE_UNITS: i32 = 2000;

/// The type of `CG_REFINE` that closes the window without refining.
pub const CANCEL_KIND: u8 = 255;

/// Quest flags the refine reads or writes.
pub const AUTO_REFINE_FLAG: &str = "refine.auto_refine";
/// Free refines the first main quest gives (weapons up to level 20; original `main_quest_lv7.refine_chance`).
pub const FREE_REFINE_FLAG: &str = "main_quest_lv7.refine_chance";
const FREE_REFINE_LEVEL_LIMIT: i32 = 20;
/// Refines the demon tower still grants (original `deviltower_zone.can_refine`).
pub const DEMON_TOWER_FLAG: &str = "deviltower_zone.can_refine";

pub const NOT_ENOUGH_GOLD_LINE: &str = "[LS;67]";
pub const MEMO_GRADE_LINE: &str = "[LS;162]";
pub const NO_FURTHER_GRADE_LINE: &str = "[LS;991]";
pub const CANNOT_IMPROVE_LINE: &str = "[LS;1002]";
pub const FREE_REFINE_WEAPONS_LINE: &str = "[LS;1003]";
pub const OTHER_WINDOW_LINE: &str = "[LS;1014]";
pub const NOT_ENOUGH_MATERIALS_LINE: &str = "[LS;1035]";
pub const WAR_GOD_GRADE_LINE: &str = "[LS;1056]";
pub const DEMON_TOWER_ONCE_LINE: &str = "[LS;1067]";
pub const NOT_THIS_WAY_LINE: &str = "[LS;1077]";
pub const SCROLL_NEEDED_LINE: &str = "[LS;1096]";
/// The original's untranslated lines (`LC_TEXT` keys without an entry in `locale_string.txt`), sent as they are.
pub const NO_ROOM_LINE: &str = "No stack.";
pub const NO_ROOM_FOR_SCROLL_REFINE_LINE: &str = "Inventory full.";
pub const POTION_OVERFLOW_LINE: &str = "refine_overflow";
pub const POTION_MISSING_LINE: &str = "refine_cannot_find_item";

/// What the server offered and waits an answer for (original `SetRefineMode` + the item in the window).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefineWindow {
    /// The carried cell of the item and its id: an answer for another item is not taken.
    pub cell: u16,
    pub item_id: u32,
    /// `REFINE_TYPE_*`.
    pub kind: u8,
    /// The carried cell and id of the scroll of a scroll refine.
    pub scroll: Option<(u16, u32)>,
}

/// An offer of a refine: the `GC_REFINE_INFORMATION` packet and the window to remember, or the line that says why
/// there is none (`None`: nothing is said).
pub type RefineOffer = Result<(Vec<u8>, RefineWindow), Option<&'static str>>;

/// What a blacksmith does with an item handed to it.
#[derive(Debug, PartialEq, Eq)]
pub enum BlacksmithAnswer {
    /// Not a blacksmith: the item goes to the quests.
    NotABlacksmith,
    /// A blacksmith that does not take this kind of item; nothing is said (original `CanReceiveItem` false).
    Ignores,
    /// Offers a refine of this `REFINE_TYPE_*`.
    Offers(u8),
    /// Takes the item but cannot refine it.
    Refuses(&'static str),
}

/// Original `CanReceiveItem` + `ReceiveItem` for the blacksmiths.
pub fn blacksmith_answer(npc_vnum: u32, proto: &ItemTable) -> BlacksmithAnswer {
    let kind = u32::from(proto.kind);
    let sub_type = u32::from(proto.sub_type);
    let refinable = proto.refined_vnum != 0;
    let body_shield_or_head = matches!(sub_type, ARMOR_BODY | ARMOR_SHIELD | ARMOR_HEAD);
    let takes = match npc_vnum {
        GUILD_WEAPON_BLACKSMITH_NPC | DEMON_TOWER_WEAPON_BLACKSMITH_NPC => kind == ITEM_WEAPON && refinable,
        GUILD_ARMOR_BLACKSMITH_NPC | DEMON_TOWER_ARMOR_BLACKSMITH_NPC => kind == ITEM_ARMOR && body_shield_or_head && refinable,
        GUILD_ACCESSORY_BLACKSMITH_NPC | DEMON_TOWER_ACCESSORY_BLACKSMITH_NPC => kind == ITEM_ARMOR && !body_shield_or_head && refinable,
        BLACKSMITH_NPC => refinable && proto.refine_set < SPECIAL_REFINE_SET_START,
        SPECIAL_BLACKSMITH_NPC => proto.refine_set >= SPECIAL_REFINE_SET_START,
        _ => return BlacksmithAnswer::NotABlacksmith,
    };
    if !takes {
        return BlacksmithAnswer::Ignores;
    }
    match npc_vnum {
        DEMON_TOWER_WEAPON_BLACKSMITH_NPC | DEMON_TOWER_ARMOR_BLACKSMITH_NPC | DEMON_TOWER_ACCESSORY_BLACKSMITH_NPC => {
            if refinable && proto.refine_set != 0 && proto.refine_set < SPECIAL_REFINE_SET_START {
                BlacksmithAnswer::Offers(REFINE_TYPE_MONEY_ONLY as u8)
            } else {
                BlacksmithAnswer::Refuses(CANNOT_IMPROVE_LINE)
            }
        }
        _ if refinable => BlacksmithAnswer::Offers(REFINE_TYPE_NORMAL as u8),
        _ => BlacksmithAnswer::Refuses(CANNOT_IMPROVE_LINE),
    }
}

/// Is this item a refine scroll (original `ITEM_USE` / `USE_TUNING`)?
pub fn is_refine_scroll(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_USE && u32::from(proto.sub_type) == USE_TUNING
}

/// Which refine a scroll put on an item offers (original `UseItemEx` `USE_TUNING` + `RefineItem`); `Err(None)`
/// refuses without a word.
pub fn scroll_answer(scroll: &ItemTable, target: &ItemTable) -> Result<u8, Option<&'static str>> {
    // The +4 stones take the black dragon scroll only. The original's line is a broken Korean text; the nearest
    // numbered line is used (assumption).
    if BLACK_DRAGON_STONES.contains(&target.vnum) && scroll.vnum != BLACK_DRAGON_STONE_SCROLL_VNUM {
        return Err(Some(NOT_THIS_WAY_LINE));
    }
    match scroll.values[0] {
        scroll_kind::WAR_GOD => Ok(REFINE_TYPE_MUSIN as u8),
        scroll_kind::MAGIC_METAL => Ok(REFINE_TYPE_HYUNIRON as u8),
        scroll_kind::BLACK_DRAGON if target.refine_set != BLACK_DRAGON_REFINE_SET => Err(None),
        scroll_kind::BLACK_DRAGON => Ok(REFINE_TYPE_BDRAGON as u8),
        _ if target.refine_set == SCROLL_REFUSING_REFINE_SET => Err(None),
        _ => Ok(REFINE_TYPE_SCROLL as u8),
    }
}

/// Original `UseItemEx` for a refine scroll put on a carried item: the offer of the scroll refine. `None` when the
/// used item is no refine scroll (another use of one item on another takes over).
pub fn scroll_offer(character: &PlayerCharacter, scroll_cell: &ItemPos, target_cell: &ItemPos, tables: &BootTables) -> Option<RefineOffer> {
    let scroll_slot = inventory::slot_of_client_cell(scroll_cell)?;
    let scroll = character.inventory.get(scroll_slot)?;
    let scroll_proto = tables.item(scroll.vnum).filter(|proto| is_refine_scroll(proto))?;
    // A worn item takes no scroll; neither does the scroll itself.
    let target_slot = inventory::slot_of_client_cell(target_cell).filter(|slot| *slot != scroll_slot);
    let target = target_slot.filter(|slot| slot.0 == WINDOW_INVENTORY && scroll_slot.0 == WINDOW_INVENTORY).and_then(|slot| character.inventory.get(slot));
    let Some((target, target_proto)) = target.and_then(|target| Some((target, tables.item(target.vnum)?))) else { return Some(Err(None)) };
    if character.vitals.is_dead() {
        return Some(Err(None));
    }
    Some(scroll_answer(scroll_proto, target_proto).and_then(|kind| offer(character, target.pos, kind, Some(scroll.pos), tables)))
}

/// The grade of an item: the number after the last `+` of its name (original `CItem::GetRefineLevel`), 0 without.
pub fn refine_level(proto: &ItemTable) -> i32 {
    let name = proto.name.as_bytes();
    let Some(plus) = name.iter().rposition(|byte| *byte == b'+') else { return 0 };
    // Like `str_to_number`: the leading digits, nothing when there are none.
    name[plus + 1..].iter().take_while(|byte| byte.is_ascii_digit()).fold(0i32, |level, digit| level.saturating_mul(10).saturating_add(i32::from(digit - b'0')))
}

/// Does the item's level limit allow a free refine (original `CheckItemUseLevel(20)`)? The first level limit decides.
fn usable_up_to(proto: &ItemTable, level: i32) -> bool {
    proto.limits.iter().find(|limit| u32::from(limit.kind) == LIMIT_LEVEL).is_none_or(|limit| limit.value <= level)
}

/// What the refined item keeps of the old one (original `ITEM_MANAGER::CopyAllAttrTo`) over the sockets it was made
/// with (`fresh`, see [`inventory::new_item`]): an accessory (bracelet, necklace, earring, belt: its sockets hold its
/// jewels, see [`crate::accessory_sockets`]) takes all the old sockets; anything else a free socket
/// for each socket of the old item up to the first missing one, then the stones that were set, in order (broken
/// pieces are lost). Fresh sockets beyond those stay.
pub fn carried_sockets(old: &PlayerItem, old_proto: &ItemTable, fresh: [i32; 6]) -> [i32; 6] {
    if crate::accessory_sockets::is_accessory_for_socket(old_proto) {
        return old.sockets;
    }
    let mut sockets = fresh;
    for (index, socket) in old.sockets.iter().enumerate() {
        if *socket == 0 {
            break;
        }
        sockets[index] = 1;
    }
    let stones = old.sockets[..ITEM_STONES_MAX_NUM as usize].iter().filter(|socket| **socket > 2 && **socket != BROKEN_STONE_VNUM as i32);
    for (index, stone) in stones.enumerate() {
        sockets[index] = *stone;
    }
    sockets
}

/// Original `RefineInformation`: the offer of a refine of the carried item at `cell`. `Err(None)` says nothing.
pub fn offer(character: &PlayerCharacter, cell: u16, kind: u8, scroll_cell: Option<u16>, tables: &BootTables) -> RefineOffer {
    let item = character.inventory.get((WINDOW_INVENTORY, cell)).ok_or(None)?;
    let proto = tables.item(item.vnum).ok_or(None)?;
    if u32::from(kind) == REFINE_TYPE_MONEY_ONLY && character.quests.flag(DEMON_TOWER_FLAG) == 0 {
        return Err(Some(DEMON_TOWER_ONCE_LINE));
    }
    if proto.refined_vnum == 0 {
        return Err(Some(CANNOT_IMPROVE_LINE));
    }
    let scroll = scroll_cell.and_then(|scroll_cell| character.inventory.get((WINDOW_INVENTORY, scroll_cell)));
    // A scroll that can itself be refined: only with another scroll. (The original also sends a broken Korean
    // line before the numbered one; it is left out.)
    if is_refine_scroll(proto) {
        if u32::from(kind) == REFINE_TYPE_NORMAL {
            return Err(Some(NOT_THIS_WAY_LINE));
        }
        if scroll.is_none_or(|scroll| scroll.vnum == item.vnum) {
            return Err(Some(SCROLL_NEEDED_LINE));
        }
    }
    let recipe = tables.refines.get(&u32::from(proto.refine_set)).ok_or(Some(CANNOT_IMPROVE_LINE))?;
    let cost = if character.quests.flag(FREE_REFINE_FLAG) > 0 {
        if !usable_up_to(proto, FREE_REFINE_LEVEL_LIMIT) || u32::from(proto.kind) != ITEM_WEAPON {
            return Err(Some(FREE_REFINE_WEAPONS_LINE));
        }
        0
    } else {
        i64::from(recipe.cost)
    };
    let gold_only = u32::from(kind) == REFINE_TYPE_MONEY_ONLY;
    let packet = RefineInformation {
        header: game_to_client::REFINE_INFORMATION,
        kind,
        pos: cell,
        src_vnum: item.vnum,
        result_vnum: proto.refined_vnum,
        material_count: if gold_only { 0 } else { recipe.material_count },
        cost,
        prob: recipe.prob,
        materials: if gold_only { Default::default() } else { recipe.materials.clone() },
    };
    let window = RefineWindow { cell, item_id: item.id, kind, scroll: scroll.map(|scroll| (scroll.pos, scroll.id)) };
    Ok((packet.to_wire_bytes(), window))
}

/// The packet that closes the refine window of the client (original `SendRefineClosePacket`).
pub fn close_packet() -> Vec<u8> {
    RefineClose { header: game_to_client::REFINE_CLOSE }.to_wire_bytes()
}

/// The answer of the client (`CG_REFINE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefineRequest {
    pub cell: u16,
    pub kind: u8,
    /// Whether each refine potion (low, medium, extra) is to be used.
    pub potions: [bool; 3],
    /// The client's total of the chosen bonus points.
    pub potion_total: u8,
    /// Open the window again for the next grade when this one works.
    pub reopen: bool,
}

/// What an answer did: the item changes (with the lines and packets for the client) and the window the server
/// offered again, if any.
#[derive(Debug, Default)]
pub struct RefineOutcome {
    /// The dice were thrown (the refine was not refused).
    pub decided: bool,
    pub change: ItemChange,
    pub reopened: Option<RefineWindow>,
}

impl RefineOutcome {
    fn refused(line: Option<&'static str>) -> Self {
        Self { decided: false, change: ItemChange { info_line: line, ..ItemChange::default() }, reopened: None }
    }
}

/// How the dice went for a scroll refine.
enum Roll {
    Success,
    /// A scroll refine that failed and sends the item one grade back.
    Downgrade(u32),
    /// A scroll refine that failed and leaves the item as it was.
    Kept,
}

/// Original `CInputMain::Refine` and what it calls: decides the answer to `window`. The window is closed by the
/// answer whatever it says; a refine that works may offer the next grade (`reopened`).
pub fn answer(character: &mut PlayerCharacter, window: &RefineWindow, request: &RefineRequest, item_ids: &ItemIdAllocator, tables: &BootTables, random: &mut fastrand::Rng) -> RefineOutcome {
    // The answer must be for what was offered (see the module comment).
    let item = character.inventory.get((WINDOW_INVENTORY, request.cell)).cloned();
    let Some(item) = item.filter(|item| request.cell == window.cell && item.id == window.item_id && request.kind == window.kind) else { return RefineOutcome::default() };
    let Some(proto) = tables.item(item.vnum).cloned() else { return RefineOutcome::default() };
    // Original `CRefineManager::GetPercentage`: the chosen potions must be there; stones take none.
    if request.potion_total > POTION_TOTAL_LIMIT {
        return RefineOutcome::refused(Some(POTION_OVERFLOW_LINE));
    }
    let mut potions = Vec::new();
    for ((vnum, bonus), chosen) in REFINE_POTIONS.iter().zip(request.potions) {
        if !chosen {
            continue;
        }
        if u32::from(proto.kind) == ITEM_METIN {
            return RefineOutcome::default();
        }
        if character.inventory.count_of(*vnum) == 0 {
            return RefineOutcome::refused(Some(POTION_MISSING_LINE));
        }
        potions.push((*vnum, *bonus));
    }
    character.quests.set_flag(AUTO_REFINE_FLAG, i32::from(request.reopen));
    let kind = u32::from(request.kind);
    let mut refine = Refine { character, item, proto, potions, item_ids, tables, change: ItemChange::default() };
    match kind {
        REFINE_TYPE_NORMAL => refine.at_blacksmith(false, random),
        REFINE_TYPE_SCROLL | REFINE_TYPE_HYUNIRON | REFINE_TYPE_MUSIN | REFINE_TYPE_BDRAGON => refine.with_scroll(window, random),
        REFINE_TYPE_MONEY_ONLY => {
            if refine.proto.refine_set >= SPECIAL_REFINE_SET_START {
                // The demon tower never offers these: a forged answer (original `DEVIL_TOWER_REFINE_HACK` log).
                tracing::warn!(player = refine.character.player_id(), "demon tower refine of a special refine set refused");
                return RefineOutcome::default();
            }
            let left = refine.character.quests.flag(DEMON_TOWER_FLAG);
            if left <= 0 {
                return RefineOutcome::refused(Some(DEMON_TOWER_ONCE_LINE));
            }
            let outcome = refine.at_blacksmith(true, random);
            if outcome.decided {
                refine.character.quests.set_flag(DEMON_TOWER_FLAG, left - 1);
            }
            outcome
        }
        _ => return RefineOutcome::default(),
    }
    .into_outcome()
}

/// The state of one refine attempt.
struct Refine<'a> {
    character: &'a mut PlayerCharacter,
    item: PlayerItem,
    proto: ItemTable,
    /// The chosen potions (vnum, bonus points).
    potions: Vec<(u32, i32)>,
    item_ids: &'a ItemIdAllocator,
    tables: &'a BootTables,
    change: ItemChange,
}

/// An attempt that ended: what changed, whether the dice were thrown, the window offered again.
struct Attempt {
    change: ItemChange,
    decided: bool,
    reopened: Option<RefineWindow>,
}

impl Attempt {
    fn into_outcome(self) -> RefineOutcome {
        RefineOutcome { decided: self.decided, change: self.change, reopened: self.reopened }
    }
}

impl Refine<'_> {
    fn refused(&mut self, line: Option<&'static str>) -> Attempt {
        let mut change = std::mem::take(&mut self.change);
        change.info_line = line;
        Attempt { change, decided: false, reopened: None }
    }

    fn recipe(&self) -> Option<RefineTable> {
        self.tables.refines.get(&u32::from(self.proto.refine_set)).cloned()
    }

    /// Original `DoRefine`: at a blacksmith, for gold and materials (or for gold only in the demon tower).
    fn at_blacksmith(&mut self, gold_only: bool, random: &mut fastrand::Rng) -> Attempt {
        // `ENABLE_STONES_STACKFIX` asks for a free place even here, where the item is refined in place.
        if self.character.inventory.first_free_cell_for(&self.proto, Some(self.tables)).is_none() {
            return self.refused(Some(NO_ROOM_LINE));
        }
        let Some(recipe) = self.recipe() else { return self.refused(None) };
        let result_vnum = self.proto.refined_vnum;
        let mut cost = i64::from(recipe.cost);
        let free_refines = self.character.quests.flag(FREE_REFINE_FLAG);
        if free_refines > 0 {
            if !usable_up_to(&self.proto, FREE_REFINE_LEVEL_LIMIT) || u32::from(self.proto.kind) != ITEM_WEAPON {
                return self.refused(Some(FREE_REFINE_WEAPONS_LINE));
            }
            // Like the original, the free refine is used up here, even when a later check refuses.
            cost = 0;
            self.character.quests.set_flag(FREE_REFINE_FLAG, free_refines - 1);
        }
        if result_vnum == 0 {
            return self.refused(Some(NO_FURTHER_GRADE_LINE));
        }
        if is_refine_scroll(&self.proto) {
            return self.refused(None);
        }
        if self.tables.item(result_vnum).is_none() {
            return self.refused(Some(CANNOT_IMPROVE_LINE));
        }
        if i64::from(self.character.gold()) < cost {
            return self.refused(Some(NOT_ENOUGH_GOLD_LINE));
        }
        if !gold_only && free_refines <= 0 && !self.take_materials(&recipe) {
            return self.refused(Some(NOT_ENOUGH_MATERIALS_LINE));
        }
        let mut roll = random.i32(1..=100);
        if gold_only {
            roll -= GOLD_ONLY_PENALTY;
        }
        let refined = if roll <= recipe.prob + self.potion_bonus() { self.replace(result_vnum, "RefineSuceeded") } else {
            self.lose();
            None
        };
        self.pay(cost);
        self.use_potions();
        let reopened = self.offer_again(refined, REFINE_TYPE_NORMAL as u8, None);
        Attempt { change: std::mem::take(&mut self.change), decided: true, reopened }
    }

    /// Original `DoRefineWithScroll`.
    fn with_scroll(&mut self, window: &RefineWindow, random: &mut fastrand::Rng) -> Attempt {
        let Some(free_cell) = self.character.inventory.first_free_cell_for(&self.proto, Some(self.tables)) else { return self.refused(Some(NO_ROOM_FOR_SCROLL_REFINE_LINE)) };
        let Some(recipe) = self.recipe() else { return self.refused(None) };
        let scroll = window.scroll.and_then(|(cell, id)| self.character.inventory.get((WINDOW_INVENTORY, cell)).filter(|scroll| scroll.id == id).cloned());
        let Some((scroll, scroll_proto)) = scroll.and_then(|scroll| Some((scroll.clone(), self.tables.item(scroll.vnum)?.clone()))) else { return self.refused(None) };
        if !is_refine_scroll(&scroll_proto) || scroll.vnum == self.item.vnum {
            return self.refused(None);
        }
        let result_vnum = self.proto.refined_vnum;
        let back_vnum = self.tables.refined_from.get(&self.item.vnum).copied().unwrap_or(0);
        if result_vnum == 0 {
            return self.refused(Some(NO_FURTHER_GRADE_LINE));
        }
        let level = refine_level(&self.proto);
        let scroll_kind = scroll_proto.values[0];
        match scroll_kind {
            scroll_kind::WAR_GOD if level >= WAR_GOD_GRADE_LIMIT => return self.refused(Some(WAR_GOD_GRADE_LINE)),
            scroll_kind::MEMO if level != scroll_proto.values[1] => return self.refused(Some(MEMO_GRADE_LINE)),
            // The original's line is a broken Korean text; the nearest numbered line is used (assumption).
            scroll_kind::BLACK_DRAGON if u32::from(self.proto.kind) != ITEM_METIN || level != BLACK_DRAGON_STONE_GRADE => return self.refused(Some(NOT_THIS_WAY_LINE)),
            _ => {}
        }
        if self.tables.item(result_vnum).is_none() {
            return self.refused(Some(CANNOT_IMPROVE_LINE));
        }
        let cost = i64::from(recipe.cost);
        if i64::from(self.character.gold()) < cost {
            return self.refused(Some(NOT_ENOUGH_GOLD_LINE));
        }
        if !self.take_materials(&recipe) {
            return self.refused(Some(NOT_ENOUGH_MATERIALS_LINE));
        }
        let grade = level.clamp(0, 8) as usize;
        let chance = match scroll_kind {
            scroll_kind::DRAGON_GOD => DRAGON_GOD_CHANCES[grade],
            scroll_kind::HANDBOOK => HANDBOOK_CHANCES[grade],
            scroll_kind::WAR_GOD | scroll_kind::MEMO => CERTAIN_CHANCE,
            scroll_kind::BLACK_DRAGON => BLACK_DRAGON_CHANCE,
            _ => recipe.prob,
        };
        // Magic metal does not send the item back; neither does any scroll on an item that has no grade below.
        let downgrades = scroll_kind != scroll_kind::MAGIC_METAL && back_vnum != 0;
        let scrolls_left = self.use_one_scroll(&scroll);
        let roll = if random.i32(1..=100) <= chance + self.potion_bonus() {
            Roll::Success
        } else if downgrades {
            Roll::Downgrade(back_vnum)
        } else {
            Roll::Kept
        };
        let stacked = STACKED_STONES.contains(&self.item.vnum).then_some(free_cell);
        let now_at = match roll {
            Roll::Success => self.replace_or_split(result_vnum, stacked, "RefineSuceeded"),
            Roll::Downgrade(vnum) => self.replace_or_split(vnum, stacked, "RefineFailed"),
            Roll::Kept => {
                self.command("RefineFailed");
                Some(self.item.pos)
            }
        };
        self.pay(cost);
        self.use_potions();
        // The window comes back as an ordinary scroll refine, whatever scroll it was (as in the original).
        let reopened = self.offer_again(now_at.filter(|_| scrolls_left > 0), REFINE_TYPE_SCROLL as u8, Some(scroll.pos));
        Attempt { change: std::mem::take(&mut self.change), decided: true, reopened }
    }

    fn potion_bonus(&self) -> i32 {
        self.potions.iter().map(|(_, bonus)| bonus).sum()
    }

    /// Original `CRefineManager::Reset`: one of each chosen potion is used up.
    fn use_potions(&mut self) {
        for (vnum, _) in std::mem::take(&mut self.potions) {
            let (change, _) = self.character.remove_items(vnum, 1, Some(self.tables));
            self.absorb(change);
        }
    }

    /// Takes the recipe's materials if all of them are there (original `CountSpecifyItem` + `RemoveSpecifyItem`).
    fn take_materials(&mut self, recipe: &RefineTable) -> bool {
        let materials = &recipe.materials[..usize::try_from(recipe.material_count).unwrap_or(0).min(recipe.materials.len())];
        if materials.iter().any(|material| i64::from(self.character.inventory.count_of(material.vnum)) < i64::from(material.count)) {
            return false;
        }
        for material in materials {
            let (change, _) = self.character.remove_items(material.vnum, u32::try_from(material.count).unwrap_or(0), Some(self.tables));
            self.absorb(change);
        }
        true
    }

    /// One scroll is used up; returns how many are left.
    fn use_one_scroll(&mut self, scroll: &PlayerItem) -> u32 {
        let slot = (WINDOW_INVENTORY, scroll.pos);
        let change = self.character.set_item_count(scroll.pos, scroll.count.saturating_sub(1), Some(self.tables));
        self.absorb(change);
        self.character.inventory.get(slot).map_or(0, |scroll| scroll.count)
    }

    /// Original `PayRefineFee` (no guild takes a share yet).
    fn pay(&mut self, cost: i64) {
        self.character.add_gold(-cost);
        self.change.packets.push(self.character.points_packet().to_wire_bytes());
    }

    fn command(&mut self, text: &str) {
        self.change.packets.push(chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, self.character.empire(), text));
    }

    /// The failure at a blacksmith: the item is destroyed.
    fn lose(&mut self) {
        self.command("RefineFailed");
        let slot = (WINDOW_INVENTORY, self.item.pos);
        if self.character.inventory.take(slot).is_some() {
            self.change.destroys.push(self.item.id);
            self.change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
        }
    }

    /// A refined (or downgraded) stone of a stack goes to a free place and the stack shrinks by one; anything
    /// else is replaced in its own place.
    fn replace_or_split(&mut self, vnum: u32, stacked: Option<u16>, command: &str) -> Option<u16> {
        match stacked {
            Some(free_cell) => {
                let Some(new_item) = self.new_item(vnum, free_cell) else {
                    self.command("RefineFailed");
                    return Some(self.item.pos);
                };
                self.command(command);
                let change = self.character.set_item_count(self.item.pos, self.item.count.saturating_sub(1), Some(self.tables));
                self.absorb(change);
                self.put(new_item)
            }
            None => self.replace(vnum, command),
        }
    }

    /// The item is replaced by a new one of `vnum` in its place; returns that place. When no new item can be made
    /// (no item ids left) the old one stays and the refine counts as failed (original `cannot create item`).
    fn replace(&mut self, vnum: u32, command: &str) -> Option<u16> {
        let Some(new_item) = self.new_item(vnum, self.item.pos) else {
            tracing::error!(vnum, "cannot create the refined item: no item ids left");
            self.command("RefineFailed");
            return Some(self.item.pos);
        };
        self.command(command);
        let slot = (WINDOW_INVENTORY, self.item.pos);
        if self.character.inventory.take(slot).is_some() {
            self.change.destroys.push(self.item.id);
            self.change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
        }
        self.put(new_item)
    }

    /// The item the old one turns into. It takes over the random base bonuses of the old one: same type and path, the
    /// value of its own level (Owsap `GetRandomApplyTable(GET_NEXT / GET_PREVIOUS)` in `DoRefine` /
    /// `DoRefineWithScroll`; see [`crate::item_apply_random::ItemApplyRandomTable::carry_over`]).
    fn new_item(&self, vnum: u32, cell: u16) -> Option<PlayerItem> {
        let id = self.item_ids.allocate()?;
        let fresh = inventory::new_item(vnum, 1, Some(self.tables)).sockets;
        let rolled = self.tables.item(vnum).map(|next| self.tables.item_apply_random.carry_over(&item_apply_random::rolled(&self.item), next)).unwrap_or_default();
        Some(PlayerItem {
            id,
            window: WINDOW_INVENTORY,
            pos: cell,
            count: 1,
            vnum,
            sockets: carried_sockets(&self.item, &self.proto, fresh),
            attr: self.item.attr.clone(),
            apply_random: rolled.map(Into::into),
            owner: self.character.player_id(),
            // The look of a changed-look item is not carried over (the original copies sockets and attributes only).
            look: 0,
        })
    }

    /// Lays the new item in its place.
    fn put(&mut self, item: PlayerItem) -> Option<u16> {
        let cell = item.pos;
        self.change.packets.push(inventory::new_item_set_packet(&item, Some(self.tables)).to_wire_bytes());
        self.character.inventory.put(item.clone());
        self.change.saves.push(item);
        Some(cell)
    }

    /// After a decided refine: the window opens again for the item now at `cell` when the player asked for it and
    /// the item has a next grade (original `CanBeAutoRefined`), otherwise it closes; no `cell` (the item is gone, no
    /// scroll is left) closes it too. An offer that is refused closes nothing (as in the original: the client keeps
    /// its window).
    fn offer_again(&mut self, cell: Option<u16>, kind: u8, scroll_cell: Option<u16>) -> Option<RefineWindow> {
        let item_proto = cell.and_then(|cell| self.character.inventory.get((WINDOW_INVENTORY, cell))).and_then(|item| self.tables.item(item.vnum));
        let auto_refinable = self.character.quests.flag(AUTO_REFINE_FLAG) != 0 && item_proto.is_some_and(|proto| proto.refined_vnum != 0 && proto.refine_set != 0);
        let Some(cell) = cell.filter(|_| auto_refinable) else {
            self.change.packets.push(close_packet());
            return None;
        };
        match offer(self.character, cell, kind, scroll_cell, self.tables) {
            Ok((packet, window)) => {
                self.change.packets.push(packet);
                Some(window)
            }
            Err(line) => {
                if self.change.info_line.is_none() {
                    self.change.info_line = line;
                }
                None
            }
        }
    }

    fn absorb(&mut self, change: ItemChange) {
        self.change.packets.extend(change.packets);
        self.change.saves.extend(change.saves);
        self.change.destroys.extend(change.destroys);
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/refine.rs"]
mod tests;
