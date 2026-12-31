//! A player character that has entered this core (the part of the original `CHARACTER` a player needs): its
//! saved table, its identity in the world (VID) and the packets that describe it to its own client.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hyunasf_protocol::generated::common_packets::AffectElement;
use hyunasf_protocol::generated::game_to_client::{SpecialEffect, ChangeSkillGroup, CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, MainCharacter, PointChange, Points, SkillLevel};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem, PlayerSkill, PlayerTable};
use hyunasf_protocol::management::{BiologistChange, BiologistMission, BiologistProgress, ItemEdit, ManagementFailure};
use hyunasf_protocol::wire::WireCodec;

use hyunasf_protocol::wire::FixedCString;

use hyunasf_protocol::wardrobe::LookSlot;

use crate::boot_tables::BootTables;
use crate::dragon_soul;
use crate::combat::{Archer, AttackerProfile, DefenderProfile, ElementPercents, HitGain, RaceAttackBonuses, WeaponResists, WeaponStats};
use crate::trade::Money;
use crate::vitals::{MaximumRatio, Vitals};
use crate::equipment::{self, Wearer};
use crate::generated::experience_table::EXPERIENCE_TABLE;
use crate::gm::GmLevel;
use crate::affects::{Affect, AffectChange, AffectList};
use crate::ailments::stops_natural_recovery;
use crate::auto_recovery::{self, AutoRecoveryItem, AutoRecoveryKind};
use crate::quest::player_quests::PlayerQuests;
use crate::inventory_sorting::{self, SortedItem};
use crate::inventory::{self, Inventory, ItemChange, Slot, WINDOW_DRAGON_SOUL, WINDOW_EQUIPMENT, WINDOW_INVENTORY};
use crate::job::CharacterJob;
use crate::map_regions::{MapPlace, is_instance};
use crate::mounts;
use crate::party::{EXPERIENCE_ITEM_VNUMS, Leadership, RoleBonuses, SKILL_LEADERSHIP};
use crate::natural_recovery::{self, Activity, Recoverer};
use crate::wardrobe::Wardrobe;
use crate::world::PlayerProgress;
use hyunasf_protocol::generated::constants::{ADD_CHARACTER_STATE_PARTY, INVENTORY_NORMAL_MAX_NUM, PLAYER_MAX_LEVEL_CONST};
use crate::item_ids::ItemIdAllocator;
use crate::item_use::{ItemUseRegistry, UseResult};
use crate::point_types::*;
use crate::special_inventory::SpecialInventoryKind;
use crate::skill_casting::{Fighter, SkillCaster, SkillEffect, SkillUsage, WeaponNumbers, SKILL_EUNHYUNG};
use crate::skills::{self, Learner, SkillPointPool, SkillUpRefusal};

/// Original `CHAR_TYPE_PC`.
const CHARACTER_TYPE_PLAYER: u8 = 6;
/// The most the percent bonuses of elixirs and worn items add together (original `PointChange` of `POINT_MAX_HP` / `_SP`).
const MAX_PERCENT_BONUS_HIT_POINTS: i64 = 3500;
const MAX_PERCENT_BONUS_SPELL_POINTS: i64 = 800;
/// Original default of `POINT_MOV_SPEED` / `POINT_ATT_SPEED` / `POINT_CASTING_SPEED` (percent).
const DEFAULT_SPEED: i64 = 100;
/// Bit of `AFF_YMIR` in the affect flags: the mark game masters carry above their head (original affect bit 1,
/// stored from bit 0 on).
const AFFECT_GAME_MASTER_MARK: u32 = 1 << 0;
/// Bit of `AFF_REVIVE_INVISIBLE` (original affect bit 28, stored from bit 0 on): the half invisible look of a
/// character that was just revived.
const AFFECT_REVIVE_INVISIBLE: u32 = 1 << 27;
/// Bits of `AFF_INVISIBILITY` and `AFF_EUNHYUNG` (original affect bits 2 and 19): monsters do not notice who has one of
/// them.
const AFFECTS_HIDING_FROM_MONSTERS: u32 = 1 << 1 | 1 << 18;
/// Original `PK_MODE_PROTECT`: the character cannot be attacked by players.
const PK_MODE_PROTECT: u8 = 3;
/// Characters below this level are protected from player attacks (original `PK_PROTECT_LEVEL`).
const PK_PROTECT_LEVEL: u8 = 30;
/// Experience that would be needed beyond the last level (original `GetNextExp`).
const NEXT_EXPERIENCE_BEYOND_TABLE: u32 = 2_500_000_000;
/// The highest level a character reaches (original `gPlayerMaxLevel`).
pub const PLAYER_MAX_LEVEL: u8 = 99;
/// Characters get stat points for the steps of a level only up to this level (original
/// `g_iStatusPointGetLevelLimit`).
const STAT_POINT_LEVEL_LIMIT: u8 = 90;
/// The highest value one stat can be raised to by stat points (original `MAX_STAT`).
const MAX_STAT_VALUE: i16 = 90;
/// A level has four steps; the last one is the new level itself (original `POINT_LEVEL_STEP`).
const LEVEL_STEPS: u8 = 4;
/// Hit points and spell points a new level adds, drawn from these ranges (original `JobInitialPoints`, the same
/// for all classes).
const HIT_POINTS_PER_LEVEL: std::ops::RangeInclusive<i32> = 36..=44;
const SPELL_POINTS_PER_LEVEL: std::ops::RangeInclusive<i32> = 18..=22;
/// A stack of items holds at most this many (original `g_bItemCountLimit`).
pub const STACK_LIMIT: u32 = 200;
/// The potion a character gets with every new level (original `AutoGiveItem(27001 / 27002, 2)`).
const LEVEL_UP_GIFT_COUNT: u32 = 2;
const LEVEL_UP_GIFT_SMALL: u32 = 27001;
const LEVEL_UP_GIFT_MEDIUM: u32 = 27002;

/// "There is not enough room in the inventory."
const NO_ROOM_LINE: &str = "[LS;1130]";
/// The most of a victim's resistance against magic an attacker takes away (original `MINMAX(0, ..., 50)`).
const HIGHEST_MAGIC_RESIST_REDUCTION: i32 = 50;
/// One kill in this many gives hit points and spell points back (original `!number(0, 9)`).
const KILL_RECOVERY_ONE_IN: u32 = 10;
/// The skill group of the assassin that shoots (the other one fights with daggers).
const ARCHER_SKILL_GROUP: u8 = 2;
/// What a plain shot costs an assassin of the dagger group.
const PLAIN_SHOT_SPELL_POINTS: i32 = 5;

/// A point change to tell the client about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointUpdate {
    pub bytes: Vec<u8>,
    /// The players around the character get it too (original `PacketAround`): levels are seen by everybody.
    pub to_others: bool,
}

/// What an experience gain did.
#[derive(Debug, Default)]
pub struct ExperienceGain {
    pub updates: Vec<PointUpdate>,
    /// The new level when the character went up a level.
    pub new_level: Option<u8>,
}

pub struct PlayerCharacter {
    /// Identity of this character in the world, valid for the lifetime of the connection.
    vid: u32,
    table: PlayerTable,
    empire: u8,
    /// Start of the play minutes not yet added to the saved play time (original `m_dwPlayStartTime`).
    play_time_checkpoint: Instant,
    pub inventory: Inventory,
    gm_level: GmLevel,
    /// Hit points and the dead state, shared with the world tick (monsters hit through it).
    pub vitals: Arc<Vitals>,
    /// Points a potion will still give back, spread over the next seconds (original `POINT_HP_RECOVERY`).
    hit_point_recovery: i64,
    /// Timed effects (potions, later skills).
    affects: AffectList,
    /// Quest flags and states (loaded after the character).
    pub quests: PlayerQuests,
    spell_point_recovery: i64,
    /// Cooldowns and hit counts of the skills used lately.
    pub skill_usage: SkillUsage,
    /// The id of the item whose pet is out (see [`crate::pets`]).
    pub(crate) active_pet_item: Option<u32>,
    /// The looks the player collected and chose; `None` until the db service delivered them.
    pub(crate) wardrobe: Option<Wardrobe>,
    /// The animal the wardrobe shows in the place of the mount (refreshed with the gear).
    pub(crate) mount_look: Option<u32>,
    /// What the worn gear adds to the points (refreshed whenever the equipment changes).
    gear: GearStats,
    /// Seconds the working dragon soul stones were worn since their time was last written down, by wear cell.
    pub(crate) stone_clocks: std::collections::BTreeMap<u16, i32>,
    /// When the inventory was last sorted ([`Self::sort_inventory`]).
    sorted_at: Option<Instant>,
    /// What the role in its party gives the character; `None` without a party.
    party: Option<RoleBonuses>,
    /// The character is on its way through a warp: what is stored is where it goes, not where it would wake up otherwise.
    is_warping: bool,
}

/// Numbers of the worn gear the points of the character window depend on.
#[derive(Debug, Default, Clone)]
struct GearStats {
    /// Armor of the body, head, feet and shield (value 1 and twice the refine bonus).
    armor: i32,
    weapon_minimum: i32,
    weapon_maximum: i32,
    /// Bonuses the worn items give (point, amount): the `APPLY_*` entries of their kind, their own attributes
    /// and the stones set into them ([`equipment::worn_item_bonuses`]).
    applies: Vec<(usize, i32)>,
}

impl PlayerCharacter {
    pub fn new(vid: u32, table: PlayerTable, empire: u8) -> Self {
        let mut character = Self { vid, table, empire, play_time_checkpoint: Instant::now(), inventory: Inventory::default(), gm_level: GmLevel::PLAYER, vitals: Arc::new(Vitals::new(0, 1)), hit_point_recovery: 0, spell_point_recovery: 0, affects: AffectList::default(), quests: PlayerQuests::default(), skill_usage: SkillUsage::default(), active_pet_item: None, wardrobe: None, mount_look: None, gear: GearStats::default(), stone_clocks: Default::default(), sorted_at: None, party: None, is_warping: false };
        // A character saved with no hit points (or never played) starts with full health.
        let maximum = character.max_hit_points();
        let stored = i64::from(character.table.hp);
        character.vitals = Arc::new(Vitals::new(if stored > 0 { stored } else { maximum }, maximum));
        character
    }

    /// The stored data of the character as it is now.
    pub fn table(&self) -> &PlayerTable {
        &self.table
    }

    pub fn vid(&self) -> u32 {
        self.vid
    }

    pub fn empire(&self) -> u8 {
        self.empire
    }

    pub fn player_id(&self) -> u32 {
        self.table.id
    }

    pub fn gm_level(&self) -> GmLevel {
        self.gm_level
    }

    pub fn set_gm_level(&mut self, level: GmLevel) {
        self.gm_level = level;
    }

    /// The gold in the purse.
    pub fn gold(&self) -> i32 {
        self.table.gold
    }

    /// Whether the character wears the unique item `vnum` in one of its two unique cells (original
    /// `IsEquipUniqueItem`).
    pub fn wears_unique_item(&self, vnum: u32) -> bool {
        [equipment::WEAR_UNIQUE_FIRST, equipment::WEAR_UNIQUE_SECOND].into_iter().any(|wear| self.inventory.get((WINDOW_EQUIPMENT, u16::from(wear))).is_some_and(|worn| worn.vnum == vnum))
    }

    /// The job number as the database keeps it (0 warrior ... 3 shaman, +4 for the second class).
    pub fn job_index(&self) -> u16 {
        self.table.job
    }

    /// Original `ChangeSex`: the character becomes the same class in the other sex. Returns whether it did (a wolfman stays
    /// one). The client shows the new body from the next login on, as the quest tells the player.
    pub fn change_sex(&mut self) -> bool {
        let before = self.table.job;
        self.table.job = equipment::race_of_other_sex(before);
        self.table.job != before
    }

    /// `/resetalldata`: the character becomes the one it was when created (`fresh` is that table). Everything it
    /// carries is taken away, its quest progress is deleted, effects end. Returns what the db service must delete.
    pub fn reset_all_data(&mut self, fresh: PlayerTable) -> Vec<PlayerItem> {
        self.table = fresh;
        let items = self.inventory.take_all();
        self.quests.clear_all();
        self.affects.clear();
        self.stone_clocks.clear();
        self.hit_point_recovery = 0;
        self.spell_point_recovery = 0;
        let maximum = self.max_hit_points();
        self.vitals = Arc::new(Vitals::new(i64::from(self.table.hp).max(1).min(maximum.max(1)), maximum));
        self.play_time_checkpoint = Instant::now();
        items
    }

    /// Adds gold (or takes it with a negative amount); the purse stays between zero and the largest amount.
    pub fn add_gold(&mut self, amount: i64) {
        self.table.gold = (i64::from(self.table.gold) + amount).clamp(0, i64::from(i32::MAX)) as i32;
    }

    /// Everything in the purse.
    pub fn purse(&self) -> Money {
        Money { gold: i64::from(self.table.gold), cheque: i64::from(self.table.cheque), gem: i64::from(self.table.gem) }
    }

    /// Takes one amount out of the purse and puts another one in (a trade; [`crate::trade::check_side`] has made sure
    /// that both fit).
    pub fn exchange_money(&mut self, given: Money, received: Money) {
        let settle = |held: &mut i32, given: i64, received: i64| *held = (i64::from(*held) - given + received).clamp(0, i64::from(i32::MAX)) as i32;
        settle(&mut self.table.gold, given.gold, received.gold);
        settle(&mut self.table.cheque, given.cheque, received.cheque);
        settle(&mut self.table.gem, given.gem, received.gem);
    }

    /// Sets the purse to these amounts; `None` leaves one as it is (the management; [`crate::management`]).
    pub fn set_money(&mut self, gold: Option<u32>, cheque: Option<u32>) -> hyunasf_protocol::management::MoneyChange {
        use hyunasf_protocol::generated::constants::{CHEQUE_MAX, GOLD_MAX};
        let (gold_before, cheque_before) = (self.table.gold, self.table.cheque);
        if let Some(gold) = gold {
            self.table.gold = gold.min(GOLD_MAX) as i32;
        }
        if let Some(cheque) = cheque {
            self.table.cheque = cheque.min(CHEQUE_MAX) as i32;
        }
        hyunasf_protocol::management::MoneyChange { gold_before, cheque_before, gold: self.table.gold, cheque: self.table.cheque }
    }

    /// Sets how far the character is with the biologist; returns the progress before and after (the management). The
    /// biologist himself is not ported yet: nothing is shown to the client.
    pub fn set_biologist(&mut self, change: &BiologistChange, missions: &[BiologistMission]) -> Result<(BiologistProgress, BiologistProgress), ManagementFailure> {
        let before = BiologistProgress { mission: self.table.biolog_actual_mission, collected: self.table.biolog_collected_items, ready_at: self.table.biolog_cooldown };
        let after = change.apply(before, missions)?;
        (self.table.biolog_actual_mission, self.table.biolog_collected_items, self.table.biolog_cooldown) = (after.mission, after.collected, after.ready_at);
        Ok((before, after))
    }

    /// Sets the level; the experience of the level starts over.
    pub fn set_level(&mut self, level: u8) {
        self.table.level = level;
        self.table.exp = 0;
    }

    /// The level of the character.
    pub fn level_value(&self) -> u8 {
        self.table.level
    }

    /// What the world knows about how far the character has come.
    pub fn progress(&self) -> PlayerProgress {
        PlayerProgress { level: self.table.level, skill_group: self.table.skill_group }
    }

    pub fn name(&self) -> String {
        self.table.name.to_text_lossy()
    }

    pub fn position(&self) -> (i32, i32, i32) {
        (self.table.x, self.table.y, self.table.z)
    }

    /// The map the character is on; in a private copy of a map ([`crate::map_instances`]) the number of the copy.
    pub fn map_index(&self) -> i32 {
        self.table.map_index
    }

    pub fn set_map_index(&mut self, map_index: i32) {
        self.table.map_index = map_index;
    }

    /// Where the character stands, with its map.
    pub fn map_place(&self) -> MapPlace {
        MapPlace { map_index: self.table.map_index, x: self.table.x, y: self.table.y }
    }

    /// Which way the character looks: directions are stored in steps of five degrees.
    pub fn facing_degrees(&self) -> u16 {
        u16::from(self.table.dir) * 5
    }

    /// The character walked to a new place (the client reports where it is; the server trusts it for now).
    pub fn move_to(&mut self, x: i32, y: i32, direction: u8) {
        (self.table.x, self.table.y, self.table.dir) = (x, y, direction);
    }

    /// The table to store (original `CreatePlayerProto`): everything loaded, with what changed since: the place,
    /// the play time and the address the player connects from.
    ///
    /// In a private copy of a map the place from before is stored: whoever leaves the game there wakes up outside
    /// (original: `m_posWarp` keeps the exit while the character is inside).
    pub fn save_table(&mut self, client_address: &str) -> PlayerTable {
        // Only whole minutes are stored; the remainder keeps counting towards the next save.
        let whole_minutes = self.play_time_checkpoint.elapsed().as_secs() / 60;
        self.play_time_checkpoint += Duration::from_secs(whole_minutes * 60);
        self.table.playtime = self.table.playtime.saturating_add(whole_minutes as i32);
        self.table.ip = FixedCString::from_text(client_address);
        // A dead character is stored with one hit point so it does not come back dead from the next login.
        self.table.hp = self.vitals.snapshot().hit_points.max(1) as i32;
        let mut stored = self.table.clone();
        if is_instance(stored.map_index) && !self.is_warping && stored.exit_map_index != 0 {
            (stored.x, stored.y, stored.z, stored.map_index) = (stored.exit_x, stored.exit_y, 0, stored.exit_map_index);
        }
        stored
    }

    /// Original `UseItem` (double click) for what this service can use so far: wearing and taking off equipment.
    pub fn use_item(&mut self, cell: &ItemPos, tables: Option<&BootTables>, registry: &ItemUseRegistry) -> ItemChange {
        match inventory::slot_of_client_cell(cell) {
            // A stone of the alchemy goes back into its box; one that lies there is not used by a double click.
            Some(worn @ (WINDOW_EQUIPMENT, cell)) if dragon_soul::deck_of_wear_cell(cell).is_some() => tables.map_or_else(ItemChange::default, |tables| self.take_stone_out(worn, None, None, tables)),
            // A worn item goes back to the first place that fits it.
            Some(worn @ (WINDOW_EQUIPMENT, _)) => self.take_off(worn, None, tables),
            // A carried item is used up when it is a usable kind ...
            Some(carried @ (WINDOW_INVENTORY, _)) if self.is_usable(carried, tables, registry) => self.use_consumable(carried, tables, registry),
            // ... and worn when it is equipment.
            Some(carried @ (WINDOW_INVENTORY, _)) => match self.wear_cell_of(carried, tables) {
                Ok(wear) => self.wear(carried, wear, tables),
                Err(refusal) => ItemChange { info_line: refusal.info_line(), ..ItemChange::default() },
            },
            _ => ItemChange::default(),
        }
    }

    /// Original `UseItemEx` with a target (`ITEM_USE_TO_ITEM`: an item is put down on another one): spirit stones
    /// ([`Self::set_stone`]), the stone remover ([`Self::remove_stones`]), the cleaning scroll
    /// ([`Self::clean_sockets`]), the bonus scrolls ([`Self::use_attribute_scroll`]) and the accessory diamonds and
    /// jewels ([`Self::use_accessory_scroll`]), and the items of the alchemy ([`Self::use_alchemy_item`]). Everything else is left as it is.
    pub fn use_item_on_item(&mut self, cell: &ItemPos, target_cell: &ItemPos, tables: Option<&BootTables>, item_ids: &ItemIdAllocator, random: &mut fastrand::Rng) -> ItemChange {
        let (Some(used), Some(target), Some(tables)) = (inventory::slot_of_client_cell(cell), inventory::slot_of_client_cell(target_cell), tables) else { return ItemChange::default() };
        if used == target || self.vitals.is_dead() {
            return ItemChange::default();
        }
        if let Some(change) = self.use_alchemy_item(used, target, tables, item_ids, random) {
            return change;
        }
        match self.inventory.get(used).and_then(|item| tables.item(item.vnum)) {
            Some(proto) if crate::stone_setting::is_stone(proto) => self.set_stone(used, target, tables, random),
            Some(proto) if crate::stone_setting::is_stone_remover(proto) => self.remove_stones(used, target, tables, item_ids),
            Some(proto) if crate::stone_setting::is_socket_cleaner(proto) => self.clean_sockets(used, target, tables),
            Some(proto) => match (crate::item_attributes::attribute_scroll(proto), crate::accessory_sockets::accessory_scroll(proto)) {
                (Some(scroll), _) => self.use_attribute_scroll(scroll, used, target, tables, random),
                (_, Some(scroll)) => self.use_accessory_scroll(scroll, used, target, tables, random),
                _ => ItemChange::default(),
            },
            None => ItemChange::default(),
        }
    }

    /// Cleans the broken stone pieces out of the item at `target_slot` with the cleaning scroll at `cleaner_slot`
    /// (original `USE_CLEAN_SOCKET`). A worn item can be cleaned too (original `__ACCESSORY_AND_ITEM_EQUIP_CHANGE__`);
    /// its bonuses follow.
    fn clean_sockets(&mut self, cleaner_slot: Slot, target_slot: Slot, tables: &BootTables) -> ItemChange {
        if cleaner_slot.0 != WINDOW_INVENTORY || !matches!(target_slot.0, WINDOW_INVENTORY | WINDOW_EQUIPMENT) {
            return ItemChange::default();
        }
        let (Some(cleaner), Some(target)) = (self.inventory.get(cleaner_slot).cloned(), self.inventory.get(target_slot).cloned()) else { return ItemChange::default() };
        let Some(target_proto) = tables.item(target.vnum) else { return ItemChange::default() };
        if u32::from(target_proto.kind) == hyunasf_protocol::generated::constants::ITEM_COSTUME {
            return ItemChange { info_line: Some(crate::item_attributes::NOT_FOR_THIS_ITEM_LINE), ..ItemChange::default() };
        }
        let sockets = match crate::stone_setting::clean_broken_pieces(&target.sockets) {
            Ok(sockets) => sockets,
            Err(line) => return ItemChange { info_line: Some(line), ..ItemChange::default() },
        };
        let mut change = self.replace_target_item(target_slot, tables, |item| item.sockets = sockets);
        let used = self.set_item_count(cleaner_slot.1, cleaner.count.saturating_sub(1), Some(tables));
        change.packets.extend(used.packets);
        change.saves.extend(used.saves);
        change.destroys.extend(used.destroys);
        change
    }

    /// Uses the bonus scroll at `scroll_slot` on the carried item at `target_slot` (original `UseItemEx`
    /// `USE_CHANGE_ATTRIBUTE`, `USE_CHANGE_ATTRIBUTE2`, `USE_ADD_ATTRIBUTE`, `USE_ADD_ATTRIBUTE2`). A worn item is
    /// refused without a word, as in the original (a costume is refused with a line first).
    fn use_attribute_scroll(&mut self, scroll: crate::item_attributes::AttributeScroll, scroll_slot: Slot, target_slot: Slot, tables: &BootTables, random: &mut fastrand::Rng) -> ItemChange {
        use crate::item_attributes::{NOT_FOR_THIS_ITEM_LINE, use_scroll};
        if scroll_slot.0 != WINDOW_INVENTORY || !matches!(target_slot.0, WINDOW_INVENTORY | WINDOW_EQUIPMENT) {
            return ItemChange::default();
        }
        let (Some(scroll_item), Some(target)) = (self.inventory.get(scroll_slot).cloned(), self.inventory.get(target_slot).cloned()) else { return ItemChange::default() };
        let Some(target_proto) = tables.item(target.vnum) else { return ItemChange::default() };
        if u32::from(target_proto.kind) == hyunasf_protocol::generated::constants::ITEM_COSTUME {
            return ItemChange { info_line: Some(NOT_FOR_THIS_ITEM_LINE), ..ItemChange::default() };
        }
        if target_slot.0 == WINDOW_EQUIPMENT {
            return ItemChange::default();
        }
        let outcome = match use_scroll(scroll, scroll_item.vnum, &target, target_proto, &tables.item_attributes, random) {
            Ok(outcome) => outcome,
            Err(line) => return ItemChange { info_line: line, ..ItemChange::default() },
        };
        let mut change = if outcome.attributes != target.attr {
            let attributes = outcome.attributes;
            self.replace_target_item(target_slot, tables, |item| item.attr = attributes)
        } else {
            ItemChange::default()
        };
        change.info_line = Some(outcome.line);
        if outcome.used_up {
            let used = self.set_item_count(scroll_slot.1, scroll_item.count.saturating_sub(1), Some(tables));
            change.packets.extend(used.packets);
            change.saves.extend(used.saves);
            change.destroys.extend(used.destroys);
        }
        change
    }

    /// Uses the diamond or jewel at `scroll_slot` on the accessory at `target_slot` (original `UseItemEx`
    /// `USE_ADD_ACCESSORY_SOCKET`, `USE_PUT_INTO_ACCESSORY_SOCKET`, `USE_PUT_INTO_BELT_SOCKET`). Diamonds and ore jewels
    /// work on a worn accessory too (original `__ACCESSORY_AND_ITEM_EQUIP_CHANGE__`), the belt jewel does not (refused
    /// without a word, as in the original).
    fn use_accessory_scroll(&mut self, scroll: crate::accessory_sockets::AccessoryScroll, scroll_slot: Slot, target_slot: Slot, tables: &BootTables, random: &mut fastrand::Rng) -> ItemChange {
        use crate::accessory_sockets::{use_scroll, works_on_worn_items};
        if scroll_slot.0 != WINDOW_INVENTORY || !matches!(target_slot.0, WINDOW_INVENTORY | WINDOW_EQUIPMENT) {
            return ItemChange::default();
        }
        let (Some(scroll_item), Some(target)) = (self.inventory.get(scroll_slot).cloned(), self.inventory.get(target_slot).cloned()) else { return ItemChange::default() };
        let (Some(scroll_proto), Some(target_proto)) = (tables.item(scroll_item.vnum), tables.item(target.vnum)) else { return ItemChange::default() };
        if u32::from(target_proto.kind) == hyunasf_protocol::generated::constants::ITEM_COSTUME {
            return ItemChange { info_line: Some(crate::item_attributes::NOT_FOR_THIS_ITEM_LINE), ..ItemChange::default() };
        }
        if target_slot.0 == WINDOW_EQUIPMENT && !works_on_worn_items(scroll_proto) {
            return ItemChange::default();
        }
        let outcome = use_scroll(scroll, scroll_proto, target_proto, target.sockets, random);
        let mut change = if outcome.sockets != target.sockets {
            let sockets = outcome.sockets;
            self.replace_target_item(target_slot, tables, |item| item.sockets = sockets)
        } else {
            ItemChange::default()
        };
        let mut lines = outcome.lines.into_iter();
        change.info_line = lines.next();
        // A second line comes after the first (the first goes out before the packets).
        let later_lines: Vec<Vec<u8>> = lines.map(|line| crate::chat::chat_packet(crate::chat::CHAT_TYPE_INFO, 0, self.empire(), line)).collect();
        change.packets.splice(0..0, later_lines);
        if outcome.used_up {
            let used = self.set_item_count(scroll_slot.1, scroll_item.count.saturating_sub(1), Some(tables));
            change.packets.extend(used.packets);
            change.saves.extend(used.saves);
            change.destroys.extend(used.destroys);
        }
        change
    }

    /// The worn accessories with jewels in were worn for `seconds` more (original `accessory_socket_expire_event`): their
    /// time left goes down, and when it is up a jewel wears off (the chat says so, the bonuses follow).
    pub fn wear_down_accessories(&mut self, seconds: i32, tables: &BootTables) -> ItemChange {
        use crate::accessory_sockets::{JEWEL_WORN_OFF_LINE_START, grade, is_accessory_for_socket, wear_down};
        let mut change = ItemChange::default();
        for wear in 0..equipment::WEAR_CELL_COUNT {
            let slot = (WINDOW_EQUIPMENT, u16::from(wear));
            let Some(item) = self.inventory.get(slot) else { continue };
            let Some(proto) = tables.item(item.vnum) else { continue };
            if !is_accessory_for_socket(proto) || grade(&item.sockets) == 0 {
                continue;
            }
            let (sockets, worn_off) = wear_down(item.sockets, seconds);
            if !worn_off {
                // Only the time left changes: the item, not the points.
                let mut item = item.clone();
                item.sockets = sockets;
                change.packets.push(inventory::item_set_packet(&item, Some(tables)).to_wire_bytes());
                self.inventory.put(item.clone());
                change.saves.push(item);
                continue;
            }
            let line = [JEWEL_WORN_OFF_LINE_START, proto.locale_name.as_bytes(), b"]"].concat();
            change.packets.push(crate::chat::chat_packet_bytes(crate::chat::CHAT_TYPE_INFO, 0, self.empire(), &line));
            let replaced = self.replace_target_item(slot, tables, |item| item.sockets = sockets);
            change.packets.extend(replaced.packets);
            change.saves.extend(replaced.saves);
        }
        change
    }

    /// Changes the item at `target_slot` with `update`, tells the client and stores it; a worn item's bonuses are
    /// counted again and the points go to the client.
    pub(crate) fn replace_target_item(&mut self, target_slot: Slot, tables: &BootTables, update: impl FnOnce(&mut PlayerItem)) -> ItemChange {
        let mut change = ItemChange::default();
        let Some(mut target) = self.inventory.take(target_slot) else { return change };
        update(&mut target);
        change.packets.push(inventory::item_set_packet(&target, Some(tables)).to_wire_bytes());
        self.inventory.put(target.clone());
        change.saves.push(target);
        if target_slot.0 == WINDOW_EQUIPMENT {
            self.refresh_parts(Some(tables));
            change.packets.push(self.points_packet().to_wire_bytes());
        }
        change
    }

    /// Takes the stones out of the item at `target_slot` with the stone remover at `remover_slot` (original
    /// `UseItemEx` `USE_DETACHMENT` + `RefineItem`). The stones come back like a gift (`AutoGiveItem`), one remover
    /// is used up. A worn item gives its stones too (original `__ACCESSORY_AND_ITEM_EQUIP_CHANGE__`); its bonuses
    /// follow.
    fn remove_stones(&mut self, remover_slot: Slot, target_slot: Slot, tables: &BootTables, item_ids: &ItemIdAllocator) -> ItemChange {
        use crate::stone_setting::{TakenStones, take_stones_out};
        if remover_slot.0 != WINDOW_INVENTORY || !matches!(target_slot.0, WINDOW_INVENTORY | WINDOW_EQUIPMENT) {
            return ItemChange::default();
        }
        let (Some(remover), Some(target)) = (self.inventory.get(remover_slot).cloned(), self.inventory.get(target_slot).cloned()) else { return ItemChange::default() };
        let Some(target_proto) = tables.item(target.vnum) else { return ItemChange::default() };
        // The +4 stones take one scroll only, and nothing else (the original's line is a broken Korean text; the
        // nearest numbered line is used, as for the refine).
        if crate::refine::BLACK_DRAGON_STONES.contains(&target.vnum) {
            return ItemChange { info_line: Some(crate::refine::NOT_THIS_WAY_LINE), ..ItemChange::default() };
        }
        let TakenStones { stones, sockets } = match take_stones_out(&target, target_proto) {
            Ok(Some(taken)) => taken,
            Ok(None) => return ItemChange::default(),
            Err(line) => return ItemChange { info_line: Some(line), ..ItemChange::default() },
        };
        let mut change = ItemChange::default();
        for stone in stones {
            let given = self.auto_give_item(stone, 1, item_ids, Some(tables));
            change.packets.extend(given.packets);
            change.saves.extend(given.saves);
            change.to_ground.extend(given.to_ground);
        }
        let replaced = self.replace_target_item(target_slot, tables, |item| item.sockets = sockets);
        change.packets.extend(replaced.packets);
        change.saves.extend(replaced.saves);
        let used = self.set_item_count(remover_slot.1, remover.count.saturating_sub(1), Some(tables));
        change.packets.extend(used.packets);
        change.saves.extend(used.saves);
        change.destroys.extend(used.destroys);
        change
    }

    /// Original `AutoGiveItem`: a new item goes into the inventory (onto a stack when it can; the client is told
    /// with a `DropInfo` line); when there is no room it falls at the character's feet ([`ItemChange::to_ground`]).
    /// An item the table does not know is not given.
    pub fn auto_give_item(&mut self, vnum: u32, count: u32, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        if tables.and_then(|tables| tables.item(vnum)).is_none() {
            tracing::warn!(vnum, "an item the item table does not know is not given");
            return ItemChange::default();
        }
        // `AutoGiveItem` makes the item without the magic chance.
        let mut random = fastrand::Rng::new();
        let mut item = inventory::new_item_with_bonuses(vnum, count, tables, crate::item_attributes::NewItemBonuses::Addon, &mut random);
        crate::item_apply_random::set_rolled(&mut item, &inventory::roll_random_applies(vnum, tables, &mut random));
        self.give_made_item(item, item_ids, tables)
    }

    /// [`Self::auto_give_item`] for an item that is made already (original `AutoGiveItem(LPITEM)`): it keeps what it
    /// has, on the ground too.
    pub(crate) fn give_made_item(&mut self, item: PlayerItem, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        let (vnum, count) = (item.vnum, item.count);
        match self.receive_item(item.clone(), item_ids, tables) {
            Ok((mut packets, saves)) => {
                packets.push(crate::chat::chat_packet(crate::chat::CHAT_TYPE_COMMAND, 0, self.empire(), &format!("DropInfo {vnum} {count}")));
                ItemChange { packets, saves, ..ItemChange::default() }
            }
            Err(reason) => {
                tracing::debug!(vnum, reason, "a given item falls to the ground");
                ItemChange { to_ground: vec![PlayerItem { owner: self.player_id(), ..item }], ..ItemChange::default() }
            }
        }
    }

    /// Sets the carried stone at `stone_slot` into the carried item at `target_slot` (a worn item takes none).
    /// The stone is used up whether it holds or breaks; a stone that cannot be set stays, and the chat says why.
    fn set_stone(&mut self, stone_slot: Slot, target_slot: Slot, tables: &BootTables, random: &mut fastrand::Rng) -> ItemChange {
        use crate::stone_setting::{BROKEN_LINE, BROKEN_STONE_VNUM, SET_LINE, socket_for_stone, stone_holds};
        if stone_slot.0 != WINDOW_INVENTORY || target_slot.0 != WINDOW_INVENTORY {
            return ItemChange::default();
        }
        let (Some(stone), Some(target)) = (self.inventory.get(stone_slot).cloned(), self.inventory.get(target_slot).cloned()) else { return ItemChange::default() };
        let (Some(stone_proto), Some(target_proto)) = (tables.item(stone.vnum), tables.item(target.vnum)) else { return ItemChange::default() };
        let socket = match socket_for_stone(stone_proto, &target, target_proto, tables) {
            Ok(socket) => socket,
            Err(line) => return ItemChange { info_line: Some(line), ..ItemChange::default() },
        };
        let holds = stone_holds(random);
        let mut change = ItemChange { info_line: Some(if holds { SET_LINE } else { BROKEN_LINE }), ..ItemChange::default() };
        let mut target = self.inventory.take(target_slot).expect("the target was just found");
        target.sockets[socket] = if holds { stone.vnum } else { BROKEN_STONE_VNUM } as i32;
        change.packets.push(inventory::item_set_packet(&target, Some(tables)).to_wire_bytes());
        self.inventory.put(target.clone());
        change.saves.push(target);
        let mut stone = self.inventory.take(stone_slot).expect("the stone was just found");
        if stone.count <= 1 {
            change.destroys.push(stone.id);
            change.packets.push(inventory::item_delete_packet(stone_slot).to_wire_bytes());
        } else {
            stone.count -= 1;
            change.packets.push(inventory::item_set_packet(&stone, Some(tables)).to_wire_bytes());
            self.inventory.put(stone.clone());
            change.saves.push(stone);
        }
        change
    }

    fn is_usable(&self, slot: Slot, tables: Option<&BootTables>, registry: &ItemUseRegistry) -> bool {
        let proto = self.inventory.get(slot).and_then(|item| tables?.item(item.vnum));
        proto.is_some_and(|proto| registry.handler_for(proto).is_some())
    }

    /// Uses a carried item that has a handler: the handler does the effect, the stack shrinks.
    fn use_consumable(&mut self, slot: Slot, tables: Option<&BootTables>, registry: &ItemUseRegistry) -> ItemChange {
        let Some(item) = self.inventory.get(slot).cloned() else { return ItemChange::default() };
        let Some(proto) = tables.and_then(|tables| tables.item(item.vnum)).cloned() else { return ItemChange::default() };
        let Some(handler) = registry.handler_for(&proto) else { return ItemChange::default() };
        if self.vitals.is_dead() {
            return ItemChange::default();
        }
        let effects = match handler.apply(self, &item, &proto) {
            UseResult::Used(effects) => effects,
            UseResult::Refused(line) => return ItemChange { info_line: line, ..ItemChange::default() },
        };
        let mut change = ItemChange { shown_to_all: effects.shown_to_all, packets: effects.own_packets, ..ItemChange::default() };
        if effects.consume_one {
            let mut item = self.inventory.take(slot).expect("the item was just found");
            if item.count <= 1 {
                change.destroys.push(item.id);
                change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
            } else {
                item.count -= 1;
                change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
                self.inventory.put(item.clone());
                change.saves.push(item);
            }
        }
        change
    }

    /// A potion adds hit points to the pool that heals over time; `false` when the character is already full
    /// (the potion is not used then).
    pub fn add_hit_point_recovery(&mut self, amount: i64) -> bool {
        let snapshot = self.vitals.snapshot();
        if self.hit_point_recovery + snapshot.hit_points >= snapshot.max_hit_points {
            return false;
        }
        self.hit_point_recovery += amount;
        true
    }

    pub fn add_spell_point_recovery(&mut self, amount: i64) -> bool {
        if self.spell_point_recovery + i64::from(self.table.sp) >= self.max_spell_points() {
            return false;
        }
        self.spell_point_recovery += amount;
        true
    }

    /// Starts a timed effect. `None` when the same one is active already; otherwise the packets for the owner.
    pub fn add_affect(&mut self, affect: Affect) -> Option<Vec<Vec<u8>>> {
        let point = usize::from(affect.apply_on);
        let packet = affect.add_packet();
        if !self.affects.add(affect) {
            return None;
        }
        let mut packets = vec![packet];
        packets.extend(self.point_bonus_packets(point as u8));
        Some(packets)
    }

    /// The client's new values after a bonus to `point` changed: the point itself and the ones computed from it
    /// (a defense bonus moves the defense and the magic defense, ...).
    fn point_bonus_packets(&self, point: u8) -> Vec<Vec<u8>> {
        let point = usize::from(point);
        let changed: &[usize] = match point {
            POINT_ATT_SPEED | POINT_MOV_SPEED | POINT_CASTING_SPEED | POINT_MAX_SP => &[point],
            POINT_MAX_HP | POINT_MAX_HP_PCT => {
                // The bar of the health follows the bonus (a smaller maximum also cuts the current value).
                self.vitals.set_maximum(self.max_hit_points());
                if point == POINT_MAX_HP { &[POINT_MAX_HP] } else { &[POINT_MAX_HP_PCT, POINT_MAX_HP] }
            }
            POINT_MAX_SP_PCT => &[POINT_MAX_SP_PCT, POINT_MAX_SP],
            POINT_ATT_GRADE_BONUS => &[POINT_ATT_GRADE],
            POINT_DEF_GRADE_BONUS => &[POINT_DEF_GRADE, POINT_CLIENT_DEF_GRADE, POINT_MAGIC_DEF_GRADE],
            POINT_MAGIC_ATT_GRADE_BONUS => &[POINT_MAGIC_ATT_GRADE],
            POINT_MAGIC_DEF_GRADE_BONUS => &[POINT_MAGIC_DEF_GRADE],
            // An attribute moves everything that is computed from it.
            POINT_ST => &[POINT_ST, POINT_ATT_GRADE],
            POINT_DX => &[POINT_DX, POINT_ATT_GRADE],
            POINT_IQ => &[POINT_IQ, POINT_MAX_SP, POINT_ATT_GRADE, POINT_MAGIC_ATT_GRADE, POINT_MAGIC_DEF_GRADE],
            POINT_HT => {
                self.vitals.set_maximum(self.max_hit_points());
                &[POINT_HT, POINT_MAX_HP, POINT_MAX_STAMINA, POINT_ATT_GRADE, POINT_DEF_GRADE, POINT_CLIENT_DEF_GRADE, POINT_MAGIC_DEF_GRADE]
            }
            point if BONUS_ONLY_POINTS.contains(&point) || ITEM_FIGHT_POINTS.contains(&point) => &[point],
            _ => &[],
        };
        changed.iter().map(|point| self.point_change(*point, 0, self.point_value(*point))).collect()
    }

    /// The value the client shows for a point that buffs and gear move (original `ComputeBattlePoints` and the
    /// bonus points).
    fn point_value(&self, point: usize) -> i64 {
        let (level, health, intelligence) = (i64::from(self.table.level), i64::from(self.health()), i64::from(self.intelligence()));
        let bonus = |point: usize| i64::from(self.total_bonus(point as u8));
        let armor = i64::from(self.gear.armor) + bonus(POINT_DEF_GRADE_BONUS);
        match point {
            POINT_ATT_SPEED | POINT_MOV_SPEED | POINT_CASTING_SPEED => self.speed_point(point),
            POINT_MAX_HP => self.max_hit_points(),
            POINT_MAX_SP => self.max_spell_points(),
            POINT_MAX_STAMINA => self.max_stamina(),
            POINT_ST => i64::from(self.strength()),
            POINT_HT => health,
            POINT_DX => i64::from(self.dexterity()),
            POINT_IQ => intelligence,
            POINT_ATT_GRADE => i64::from(self.bare_attacker(None).attack_grade) + bonus(POINT_ATT_GRADE_BONUS),
            POINT_DEF_GRADE => level + health * 100 / 125 + armor,
            // The client adds this to the defense to show the number of the character window.
            POINT_CLIENT_DEF_GRADE => (level + health + armor) - self.point_value(POINT_DEF_GRADE),
            POINT_MAGIC_ATT_GRADE => level * 2 + intelligence * 2 + bonus(POINT_MAGIC_ATT_GRADE_BONUS),
            POINT_MAGIC_DEF_GRADE => level + (intelligence * 3 + health) / 3 + armor / 2 + bonus(POINT_MAGIC_DEF_GRADE_BONUS),
            POINT_WEAPON_MIN => i64::from(self.gear.weapon_minimum),
            POINT_WEAPON_MAX => i64::from(self.gear.weapon_maximum),
            point => bonus(point),
        }
    }

    /// The sum of everything that adds to a point: the running effects and the worn items.
    fn total_bonus(&self, point: u8) -> i32 {
        let from_items: i32 = self.gear.applies.iter().filter(|(applied, _)| *applied == usize::from(point)).map(|(_, amount)| *amount).sum();
        let from_party: i32 = self.party.iter().flat_map(|bonuses| bonuses.by_point()).filter(|(applied, _)| *applied == usize::from(point)).map(|(_, amount)| amount).sum();
        self.affects.bonus_of(point) + from_items + from_party
    }

    /// The character is in a party with these bonuses, or in none (original `SetParty`, `ComputeRolePoint`). Returns the
    /// packets with the new points; `None` when nothing changed.
    pub fn set_party(&mut self, party: Option<RoleBonuses>) -> Option<Vec<Vec<u8>>> {
        let before = std::mem::replace(&mut self.party, party);
        if before == party {
            return None;
        }
        let (before, after) = (before.unwrap_or_default().by_point(), party.unwrap_or_default().by_point());
        let moved: Vec<usize> = before.iter().zip(after).filter(|(old, new)| **old != *new).map(|(_, (point, _))| point).collect();
        self.table.sp = self.table.sp.min(self.max_spell_points() as i32);
        Some(moved.into_iter().flat_map(|point| self.point_bonus_packets(point as u8)).collect())
    }

    /// The state the clients see beside the effects (original `m_bAddChrState`): whether it is in a party.
    fn state_flag(&self) -> u8 {
        if self.party.is_some() { ADD_CHARACTER_STATE_PARTY as u8 } else { 0 }
    }

    /// What the character brings as the leader of a party. The unique group 10010 of the original adds no item here that
    /// is not listed.
    pub fn leadership(&self) -> Leadership {
        Leadership { level: self.skill_level_of(SKILL_LEADERSHIP), has_experience_item: EXPERIENCE_ITEM_VNUMS.into_iter().any(|vnum| self.wears_unique_item(vnum)) }
    }

    // The attributes the formulas work with: the trained value plus what gear and effects add (original
    // `GetPoint(POINT_ST)` and the like). The saved table keeps the trained value only.

    fn strength(&self) -> i32 {
        i32::from(self.table.st) + self.total_bonus(POINT_ST as u8)
    }

    fn health(&self) -> i32 {
        i32::from(self.table.ht) + self.total_bonus(POINT_HT as u8)
    }

    fn dexterity(&self) -> i32 {
        i32::from(self.table.dx) + self.total_bonus(POINT_DX as u8)
    }

    fn intelligence(&self) -> i32 {
        i32::from(self.table.iq) + self.total_bonus(POINT_IQ as u8)
    }

    /// A speed point: the default plus the bonus of the active effects.
    fn speed_point(&self, point: usize) -> i64 {
        DEFAULT_SPEED + i64::from(self.total_bonus(point as u8))
    }

    /// The hit points that come back on their own (see [`natural_recovery`]). Returns the packet that shows the new
    /// value; `None` when nothing was gained.
    pub fn recover_hit_points(&self, activity: Activity) -> Option<Vec<u8>> {
        if stops_natural_recovery(self.affects.flag_bits()) {
            return None;
        }
        let before = self.vitals.snapshot();
        let gained = self.vitals.recover(natural_recovery::hit_points(before.max_hit_points, i64::from(self.total_bonus(POINT_HP_REGEN as u8)), activity));
        (gained > 0).then(|| self.hit_points_change_packet(gained, before.hit_points + gained))
    }

    /// The spell points that come back on their own (see [`natural_recovery`]). Returns the packet that shows the new
    /// value; `None` when nothing was gained.
    pub fn recover_spell_points(&mut self, activity: Activity) -> Option<Vec<u8>> {
        let vitals = self.vitals.snapshot();
        let (current, max_spell_points) = (i64::from(self.table.sp), self.max_spell_points());
        if vitals.dead || current >= max_spell_points || stops_natural_recovery(self.affects.flag_bits()) {
            return None;
        }
        let recoverer = Recoverer {
            job: self.job(),
            skill_group: self.table.skill_group,
            max_spell_points,
            has_full_hit_points: vitals.hit_points >= vitals.max_hit_points,
            regeneration_percent: i64::from(self.total_bonus(POINT_SP_REGEN as u8)),
        };
        let gained = natural_recovery::spell_points(&recoverer, activity).min(max_spell_points - current);
        if gained <= 0 {
            return None;
        }
        self.table.sp = (current + gained) as i32;
        Some(self.point_change(POINT_SP, gained, i64::from(self.table.sp)))
    }

    /// The pools of the potions as point values, so the client can draw the pale part of the gauge that is still
    /// to be filled (original `PointChange(POINT_HP_RECOVERY / POINT_SP_RECOVERY)`).
    pub fn recovery_pool_packets(&self) -> Vec<Vec<u8>> {
        vec![
            self.point_change(POINT_HP_RECOVERY, 0, self.hit_point_recovery),
            self.point_change(POINT_SP_RECOVERY, 0, self.spell_point_recovery),
        ]
    }

    /// Whether a potion still has something to give.
    pub fn is_recovering(&self) -> bool {
        self.hit_point_recovery > 0 || self.spell_point_recovery > 0 || !self.affects.is_empty()
    }

    /// One second of potion recovery (original `UpdateAffect`): the pools give back at most seven percent of the
    /// maximum each. Returns the point changes for the client.
    pub fn recovery_tick(&mut self) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        let pools_before = (self.hit_point_recovery, self.spell_point_recovery);
        let effects = self.affects.tick(self.table.sp);
        packets.extend(self.spend_spell_points(effects.spent_spell_points).filter(|_| effects.spent_spell_points > 0));
        packets.extend(self.ended_affect_packets(&effects.ended));
        if self.hit_point_recovery > 0 {
            let snapshot = self.vitals.snapshot();
            if snapshot.hit_points >= snapshot.max_hit_points {
                self.hit_point_recovery = 0;
            } else {
                let share = self.hit_point_recovery.min(snapshot.max_hit_points * 7 / 100);
                let healed = self.vitals.recover(share);
                self.hit_point_recovery -= share;
                if healed > 0 {
                    packets.push(self.hit_points_change_packet(healed, snapshot.hit_points + healed));
                }
            }
        }
        if self.spell_point_recovery > 0 {
            let max = self.max_spell_points();
            let current = i64::from(self.table.sp);
            if current >= max {
                self.spell_point_recovery = 0;
            } else {
                let share = self.spell_point_recovery.min(max * 7 / 100);
                let gained = share.min(max - current);
                self.table.sp += gained as i32;
                self.spell_point_recovery -= share;
                packets.push(self.point_change(POINT_SP, gained, i64::from(self.table.sp)));
            }
        }
        if pools_before != (self.hit_point_recovery, self.spell_point_recovery) {
            packets.extend(self.recovery_pool_packets());
        }
        packets
    }

    /// Original `MoveItem` (dragging an item from one cell to another). `count` is how many of a stack are moved
    /// between carried cells; zero, or as many as there are, moves the whole stack.
    pub fn move_item(&mut self, from: &ItemPos, to: &ItemPos, count: u32, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        let (Some(from), Some(to)) = (inventory::slot_of_client_cell(from), inventory::slot_of_client_cell(to)) else { return ItemChange::default() };
        let moved_item_id = self.inventory.get(from).map(|item| item.id);
        let mut change = self.move_item_between(from, to, count, item_ids, tables);
        // Original `SyncQuickslot`: a hotbar slot follows its item to the carried cell the item lies in now (a part
        // split off a stack is a new item, the slot stays with the rest).
        if let (WINDOW_INVENTORY, Some((WINDOW_INVENTORY, new_cell))) = (from.0, moved_item_id.and_then(|item_id| self.inventory.slot_of_id(item_id)))
            && new_cell != from.1
        {
            change.packets.extend(crate::quickslots::sync_moved_item(&mut self.table.quickslot, from.1, new_cell));
        }
        change
    }

    fn move_item_between(&mut self, from: Slot, to: Slot, count: u32, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        // The stones of the alchemy have their own inventory, their own wear cells and their own rules.
        let is_stone_place = |slot: Slot| slot.0 == WINDOW_DRAGON_SOUL || (slot.0 == WINDOW_EQUIPMENT && dragon_soul::deck_of_wear_cell(slot.1).is_some());
        if is_stone_place(from) || is_stone_place(to) {
            return tables.map_or_else(ItemChange::default, |tables| self.move_stone(from, to, tables));
        }
        match (from.0, to.0) {
            // Dragged onto a wear cell: only the cell the item belongs to takes it.
            (WINDOW_INVENTORY, WINDOW_EQUIPMENT) => match self.wear_cell_of(from, tables) {
                Ok(wear) if u16::from(wear) == to.1 => self.wear(from, wear, tables),
                // A unique item may be dropped on either unique cell.
                Ok(wear) if matches!(wear, equipment::WEAR_UNIQUE_FIRST | equipment::WEAR_UNIQUE_SECOND) && matches!(to.1 as u8, equipment::WEAR_UNIQUE_FIRST | equipment::WEAR_UNIQUE_SECOND) => self.wear(from, to.1 as u8, tables),
                Ok(_) => ItemChange::default(),
                Err(refusal) => ItemChange { info_line: refusal.info_line(), ..ItemChange::default() },
            },
            // Dragged off a wear cell onto a carried cell: the item must fit there.
            (WINDOW_EQUIPMENT, WINDOW_INVENTORY) => self.take_off(from, Some(to.1), tables),
            (WINDOW_INVENTORY, WINDOW_INVENTORY) => self.shift(from.1, to.1, count, item_ids, tables),
            _ => ItemChange::default(),
        }
    }

    /// The wear cell of the carried item in `slot`, or why it cannot be worn.
    fn wear_cell_of(&self, slot: Slot, tables: Option<&BootTables>) -> Result<u8, equipment::WearRefusal> {
        let proto = self.inventory.get(slot).and_then(|item| tables?.item(item.vnum)).ok_or(equipment::WearRefusal::NotWearable)?;
        if !equipment::is_equipment(proto) {
            return Err(equipment::WearRefusal::NotWearable);
        }
        let wearer = Wearer {
            race: self.table.job,
            level: self.table.level,
            strength: self.table.st,
            health: self.table.ht,
            dexterity: self.table.dx,
            intelligence: self.table.iq,
        };
        let cell = equipment::check_wearable(proto, &wearer)?;
        // A weapon costume dresses the weapon in the hand; it needs one of its own kind there.
        let worn_weapon = self.inventory.get((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON))).and_then(|worn| tables?.item(worn.vnum));
        if cell == equipment::WEAR_COSTUME_WEAPON && !equipment::costume_fits_weapon(proto, worn_weapon) {
            return Err(equipment::WearRefusal::CostumeWeaponMismatch);
        }
        if cell == equipment::WEAR_BODY && self.is_riding() && mounts::is_wedding_clothing(proto.vnum) {
            return Err(equipment::WearRefusal::WeddingClothesOnMount);
        }
        // The second unique cell takes the item when the first one is busy (original `FindEquipCell`).
        let first_unique_busy = self.inventory.get((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_UNIQUE_FIRST))).is_some_and(|worn| worn.id != self.inventory.get(slot).map_or(0, |item| item.id));
        Ok(if cell == equipment::WEAR_UNIQUE_FIRST && first_unique_busy { equipment::WEAR_UNIQUE_SECOND } else { cell })
    }

    /// Wears the carried item at `carried`. What was worn on that cell takes the freed place when it fits there
    /// (original `SwapItem`), else the first place that fits it; with no room the whole action is refused.
    fn wear(&mut self, carried: Slot, wear_cell: u8, tables: Option<&BootTables>) -> ItemChange {
        let worn_slot = (WINDOW_EQUIPMENT, u16::from(wear_cell));
        let (Some(moved), previous) = (self.inventory.get(carried).cloned(), self.inventory.get(worn_slot).cloned()) else { return ItemChange::default() };
        // Where the previously worn item goes.
        let previous_cell = match &previous {
            None => None,
            Some(old) => {
                let size = inventory::item_size(old, tables);
                let ignoring = [moved.id];
                match [carried.1].into_iter().find(|cell| Self::may_lie_at(old, *cell, tables) && self.inventory.fits(*cell, size, &ignoring, tables)).or_else(|| self.free_cell_for_taken_off(old, &ignoring, tables)) {
                    Some(cell) => Some(cell),
                    None => return ItemChange::default(),
                }
            }
        };
        let mut change = ItemChange::default();
        self.inventory.take(carried);
        self.inventory.take(worn_slot);
        // Like the original (`UnequipItem` then `EquipItem`), the old item comes off first and the character looks
        // bare for a moment. The client only detaches the old weapon when it sees the model without it: without this
        // step an assassin that swaps a dagger for a bow keeps the dagger in the other hand.
        // For the same reason a rider that changes mounts is on foot in between.
        let mount_before = self.shown_mount_vnum();
        let points_before = self.points_packet().to_wire_bytes();
        let looked_bare = previous.is_some() && (self.refresh_parts(tables) || self.shown_mount_vnum() != mount_before);
        let mut moved = moved;
        (moved.window, moved.pos) = worn_slot;
        mounts::forget_walking_beside(&mut moved, worn_slot);
        match (previous, previous_cell) {
            (Some(mut old), Some(cell)) => {
                (old.window, old.pos) = (WINDOW_INVENTORY, cell);
                mounts::forget_walking_beside(&mut old, worn_slot);
                if cell != carried.1 {
                    change.packets.push(inventory::item_delete_packet(carried).to_wire_bytes());
                }
                change.packets.push(inventory::item_set_packet(&old, tables).to_wire_bytes());
                self.inventory.put(old.clone());
                change.saves.push(old);
            }
            _ => change.packets.push(inventory::item_delete_packet(carried).to_wire_bytes()),
        }
        if looked_bare {
            let bare_look = self.look_since(mount_before);
            change.intermediate_looks.push(bare_look.clone());
            change.packets.push(bare_look);
        }
        change.packets.push(inventory::item_set_packet(&moved, tables).to_wire_bytes());
        self.inventory.put(moved.clone());
        change.saves.push(moved);
        self.finish_equipment_change_since(change, &points_before, tables)
    }

    /// Takes the worn item off; it lands on `target` when given (it must fit there), else on the first place that fits.
    fn take_off(&mut self, worn_slot: Slot, target: Option<u16>, tables: Option<&BootTables>) -> ItemChange {
        let Some(mut item) = self.inventory.get(worn_slot).cloned() else { return ItemChange::default() };
        let size = inventory::item_size(&item, tables);
        let cell = match target {
            // A costume may come off onto the costume pages; nothing else that is worn has special pages (the original
            // keeps worn items off all of them: `MoveItem`, `@fixme22`).
            Some(cell) => (Self::may_lie_at(&item, cell, tables) && self.inventory.fits(cell, size, &[], tables)).then_some(cell),
            None => self.free_cell_for_taken_off(&item, &[], tables),
        };
        // The original says so when the item is to find a place by itself (`CanUnequipNow`).
        let Some(cell) = cell else { return ItemChange { info_line: target.is_none().then_some(NO_ROOM_LINE), ..ItemChange::default() } };
        self.inventory.take(worn_slot);
        (item.window, item.pos) = (WINDOW_INVENTORY, cell);
        mounts::forget_walking_beside(&mut item, worn_slot);
        let mut change = ItemChange::default();
        change.packets.push(inventory::item_delete_packet(worn_slot).to_wire_bytes());
        change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
        self.inventory.put(item.clone());
        change.saves.push(item);
        self.finish_equipment_change(change, tables)
    }

    /// Where a worn item goes when it comes off by itself: a costume onto the costume pages, and onto the normal ones
    /// when those are full (a character must always be able to undress); everything else onto the normal pages.
    fn free_cell_for_taken_off(&self, item: &PlayerItem, ignoring: &[u32], tables: Option<&BootTables>) -> Option<u16> {
        let size = inventory::item_size(item, tables);
        let kind = tables.and_then(|tables| tables.item(item.vnum)).and_then(SpecialInventoryKind::of_item);
        kind.and_then(|kind| kind.cells().find(|cell| self.inventory.fits(*cell, size, ignoring, tables))).or_else(|| self.inventory.first_free_cell(size, ignoring, tables))
    }

    /// Moves everything on the normal pages that has special pages onto those (the special inventory's button; HyunaSF's
    /// own, the user's wish of 2026-12-27). A stack joins the stacks of its kind that lie there before it takes a cell of
    /// its own. What finds no room stays where it is, and the player is told.
    pub fn collect_special_items(&mut self, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        let mut change = ItemChange::default();
        let kind_of = |item: &PlayerItem| tables.and_then(|tables| tables.item(item.vnum)).and_then(SpecialInventoryKind::of_item);
        let misplaced: Vec<(u16, SpecialInventoryKind)> =
            self.inventory.items_of_window(WINDOW_INVENTORY).filter(|item| item.pos < inventory::NORMAL_CELL_COUNT && !self.inventory.is_offered(item)).filter_map(|item| Some((item.pos, kind_of(item)?))).collect();
        for (cell, kind) in misplaced {
            // Every step fills a stack or empties the cell, so this ends.
            while let Some(item) = self.inventory.get((WINDOW_INVENTORY, cell)) {
                let Some(target) = self.special_cell_for(item, kind, tables) else {
                    change.info_line = Some(NO_ROOM_LINE);
                    break;
                };
                let position = |cell| ItemPos { window_type: WINDOW_INVENTORY, cell };
                let step = self.move_item(&position(cell), &position(target), 0, item_ids, tables);
                if step.packets.is_empty() {
                    break;
                }
                change.append(step);
            }
        }
        change
    }

    /// Puts the items in the carried cells `cells` in order (original `SortInventory`; see [`crate::inventory_sorting`]).
    /// The item of the pet that is out stays where it is, as in the original, and so does what lies on the table of a trade. The hotbar follows the items (the
    /// original emptied its slots).
    pub fn sort_inventory(&mut self, cells: std::ops::Range<u16>, now: Instant, tables: Option<&BootTables>) -> ItemChange {
        if self.sorted_at.is_some_and(|sorted_at| now.saturating_duration_since(sorted_at) < inventory_sorting::SORT_REST) {
            return ItemChange { info_line: Some(inventory_sorting::SORT_REST_LINE), ..ItemChange::default() };
        }
        let Some(tables) = tables.filter(|_| !self.vitals.is_dead()) else { return ItemChange::default() };
        self.sorted_at = Some(now);
        let (mut sorted, mut taken) = (Vec::new(), Vec::new());
        for item in self.inventory.items_of_window(WINDOW_INVENTORY).filter(|item| cells.contains(&item.pos)) {
            let size = inventory::item_size(item, Some(tables));
            match tables.item(item.vnum).filter(|_| self.active_pet_item != Some(item.id) && !self.inventory.is_offered(item)) {
                Some(proto) => sorted.push(SortedItem { kind: proto.kind, sub_type: proto.sub_type, vnum: item.vnum, size, cell: item.pos }),
                None => taken.extend((0..u16::from(size)).map(|row| item.pos + row * inventory::INVENTORY_COLUMNS)),
            }
        }
        let Some(places) = inventory_sorting::arrange(&sorted, cells, &taken) else {
            return ItemChange { info_line: Some(NO_ROOM_LINE), ..ItemChange::default() };
        };
        let moves: Vec<(u16, u16)> = places.into_iter().filter(|(old_cell, new_cell)| old_cell != new_cell).collect();
        // Every moved item is taken up before the first one is laid down: they lie on each other's cells.
        let lifted: Vec<PlayerItem> = moves.iter().filter_map(|(old_cell, new_cell)| Some(PlayerItem { pos: *new_cell, ..self.inventory.take((WINDOW_INVENTORY, *old_cell))? })).collect();
        let mut change = ItemChange::default();
        change.packets.extend(moves.iter().map(|(old_cell, _)| inventory::item_delete_packet((WINDOW_INVENTORY, *old_cell)).to_wire_bytes()));
        for item in lifted {
            change.packets.push(inventory::item_set_packet(&item, Some(tables)).to_wire_bytes());
            self.inventory.put(item.clone());
            change.saves.push(item);
        }
        change.packets.extend(crate::quickslots::sync_moved_items(&mut self.table.quickslot, &moves));
        change
    }

    /// The cell of the pages of `kind` that takes `item`: a stack it can join, else the first one it fits on.
    fn special_cell_for(&self, item: &PlayerItem, kind: SpecialInventoryKind, tables: Option<&BootTables>) -> Option<u16> {
        let joins = |cell: &u16| self.inventory.item_at_top_cell(*cell).is_some_and(|other| other.count < STACK_LIMIT && !self.inventory.is_offered(other) && Self::are_alike(item, other));
        let stack = if Self::is_stackable(item, tables) { kind.cells().find(joins) } else { None };
        stack.or_else(|| kind.cells().find(|cell| self.inventory.fits(*cell, inventory::item_size(item, tables), &[], tables)))
    }

    /// Whether two stacks may join: only those alike in everything do (potions with different values in their sockets
    /// do not).
    fn are_alike(item: &PlayerItem, other: &PlayerItem) -> bool {
        other.vnum == item.vnum && other.sockets == item.sockets && other.attr == item.attr
    }

    /// Whether `item` may lie in the carried cell `cell`: the special pages take only their own kind of item
    /// ([`crate::special_inventory`]).
    fn may_lie_at(item: &PlayerItem, cell: u16, tables: Option<&BootTables>) -> bool {
        crate::special_inventory::cell_takes(cell, tables.and_then(|tables| tables.item(item.vnum)))
    }

    /// Whether items like `item` lie in stacks (the item table says so and does not forbid it).
    fn is_stackable(item: &PlayerItem, tables: Option<&BootTables>) -> bool {
        use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_STACK, ITEM_FLAG_STACKABLE};
        tables.and_then(|tables| tables.item(item.vnum)).is_some_and(|proto| proto.flags & ITEM_FLAG_STACKABLE != 0 && proto.anti_flags & ITEM_ANTIFLAG_STACK == 0)
    }

    /// Puts `count` of the stack at `from` (all of it for zero) onto the stack `onto` of the same kind, as far as
    /// that one has room; a stack that is used up disappears.
    fn merge_stacks(&mut self, mut moved: PlayerItem, mut onto: PlayerItem, count: u32, tables: Option<&BootTables>) -> ItemChange {
        let wanted = if count == 0 { moved.count } else { count.min(moved.count) };
        let amount = wanted.min(STACK_LIMIT.saturating_sub(onto.count));
        let mut change = ItemChange::default();
        if amount == 0 {
            return change;
        }
        let from = (WINDOW_INVENTORY, moved.pos);
        self.inventory.take(from);
        self.inventory.take((WINDOW_INVENTORY, onto.pos));
        moved.count -= amount;
        onto.count += amount;
        if moved.count == 0 {
            change.destroys.push(moved.id);
            change.packets.push(inventory::item_delete_packet(from).to_wire_bytes());
        } else {
            change.packets.push(inventory::item_set_packet(&moved, tables).to_wire_bytes());
            self.inventory.put(moved.clone());
            change.saves.push(moved);
        }
        change.packets.push(inventory::item_set_packet(&onto, tables).to_wire_bytes());
        self.inventory.put(onto.clone());
        change.saves.push(onto);
        change
    }

    /// Takes `count` off the stack `moved` and lays them on the free cell `to` as a stack of their own, with a
    /// new item id. Nothing happens when the cell has no room or no id is left.
    fn split_stack(&mut self, mut moved: PlayerItem, to: u16, count: u32, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        let mut change = ItemChange::default();
        if !Self::may_lie_at(&moved, to, tables) || !self.inventory.fits(to, inventory::item_size(&moved, tables), &[], tables) {
            return change;
        }
        let Some(id) = item_ids.allocate() else { return change };
        self.inventory.take((WINDOW_INVENTORY, moved.pos));
        let part = PlayerItem { id, pos: to, count, ..moved.clone() };
        moved.count -= count;
        for item in [moved, part] {
            change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
            self.inventory.put(item.clone());
            change.saves.push(item);
        }
        change
    }

    /// Moves a carried item to another carried cell (original `MoveItem`). Onto a stack of its own kind a stack
    /// is added; a part of a stack (`count` below what it holds) moved to a free cell becomes a stack of its
    /// own; otherwise the whole item moves, and an item that is in the way swaps places with it when both fit.
    fn shift(&mut self, from: u16, to: u16, count: u32, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> ItemChange {
        let Some(moved) = self.inventory.get((WINDOW_INVENTORY, from)).cloned() else { return ItemChange::default() };
        let size = inventory::item_size(&moved, tables);
        let in_the_way = self.inventory.item_at_top_cell(to).filter(|other| other.id != moved.id).cloned();
        let is_stackable = Self::is_stackable(&moved, tables);
        match &in_the_way {
            Some(other) if is_stackable && Self::are_alike(&moved, other) => return self.merge_stacks(moved, other.clone(), count, tables),
            None if is_stackable && count > 0 && count < moved.count => return self.split_stack(moved, to, count, item_ids, tables),
            _ => {}
        }
        let mut change = ItemChange::default();
        match in_the_way {
            // A special page takes only its own kind of item (original `MoveItem`: `IsItemBook` and its like).
            None if !Self::may_lie_at(&moved, to, tables) => return ItemChange::default(),
            None if self.inventory.fits(to, size, &[moved.id], tables) => {
                self.inventory.take((WINDOW_INVENTORY, from));
                let mut moved = moved;
                moved.pos = to;
                change.packets.push(inventory::item_delete_packet((WINDOW_INVENTORY, from)).to_wire_bytes());
                change.packets.push(inventory::item_set_packet(&moved, tables).to_wire_bytes());
                self.inventory.put(moved.clone());
                change.saves.push(moved);
            }
            Some(other) => {
                let ignoring = [moved.id, other.id];
                let other_size = inventory::item_size(&other, tables);
                // Each of the two must be allowed where the other one was.
                if !(Self::may_lie_at(&moved, to, tables) && Self::may_lie_at(&other, from, tables)) {
                    return ItemChange::default();
                }
                if !(self.inventory.fits(to, size, &ignoring, tables) && self.inventory.fits(from, other_size, &ignoring, tables)) {
                    return ItemChange::default();
                }
                self.inventory.take((WINDOW_INVENTORY, from));
                self.inventory.take((WINDOW_INVENTORY, to));
                let (mut moved, mut other) = (moved, other);
                (moved.pos, other.pos) = (to, from);
                change.packets.push(inventory::item_set_packet(&other, tables).to_wire_bytes());
                change.packets.push(inventory::item_set_packet(&moved, tables).to_wire_bytes());
                self.inventory.put(other.clone());
                self.inventory.put(moved.clone());
                change.saves.extend([other, moved]);
            }
            None => return ItemChange::default(),
        }
        change
    }

    /// After wearing or taking off: the look may have changed.
    pub(crate) fn finish_equipment_change(&mut self, change: ItemChange, tables: Option<&BootTables>) -> ItemChange {
        let points_before = self.points_packet().to_wire_bytes();
        self.finish_equipment_change_since(change, &points_before, tables)
    }

    /// The same when the points moved before already; `points_before` is what the client was told last.
    pub(crate) fn finish_equipment_change_since(&mut self, mut change: ItemChange, points_before: &[u8], tables: Option<&BootTables>) -> ItemChange {
        let (look_before, mount_before) = (self.update_packet().to_wire_bytes(), self.shown_mount_vnum());
        self.refresh_parts(tables);
        if self.update_packet().to_wire_bytes() != look_before {
            change.packets.push(self.look_since(mount_before));
            change.appearance_changed = true;
            change.mount_changed = self.shown_mount_vnum() != mount_before;
        }
        // The gear moves points (speed, attack, defense, ...): when it did, the client gets them all again.
        let points = self.points_packet().to_wire_bytes();
        if points != points_before {
            change.packets.push(points);
        }
        change
    }

    /// Recomputes what the character looks like from what it wears (original `ModifyPoints`): armor, weapon and
    /// the costumes over them decide the parts of the model ([`equipment::visible_parts`]). Returns whether the
    /// look changed.
    ///
    /// The health and the spell points move in the proportion in which the items moved their maxima (original
    /// `ApplyPoint`: `APPLY_MAX_HP`, `APPLY_MAX_HP_PCT` and the two of the spell points). What constitution and
    /// intelligence give moves the maximum only, and so do effects.
    pub fn refresh_parts(&mut self, tables: Option<&BootTables>) -> bool {
        let points = self.job().initial_points();
        let from_attributes = |character: &Self| (i64::from(character.health()) * i64::from(points.hit_points_per_health), i64::from(character.intelligence()) * i64::from(points.spell_points_per_intelligence));
        let (health_before, spell_before) = (self.max_hit_points(), self.max_spell_points());
        let (constitution_before, intelligence_before) = from_attributes(self);
        let changed = self.refresh_gear(tables);
        let (constitution_after, intelligence_after) = from_attributes(self);

        let health = MaximumRatio { before: health_before, after: self.max_hit_points() - (constitution_after - constitution_before) };
        self.vitals.set_maximum_in_proportion(self.max_hit_points(), health);
        let max_spell_points = self.max_spell_points();
        let spell = MaximumRatio { before: spell_before, after: max_spell_points - (intelligence_after - intelligence_before) };
        if spell.after != spell.before && !self.vitals.is_dead() {
            self.table.sp = spell.of(i64::from(self.table.sp)).min(max_spell_points) as i32;
        }
        changed
    }

    /// The look, the costumes of the character list and the sums of what is worn, without touching the health.
    fn refresh_gear(&mut self, tables: Option<&BootTables>) -> bool {
        let worn = |wear: u8| self.inventory.get((WINDOW_EQUIPMENT, u16::from(wear))).and_then(|item| tables?.item(item.vnum));
        let look = equipment::WornLook {
            body: worn(equipment::WEAR_BODY),
            weapon: worn(equipment::WEAR_WEAPON),
            costume_body: worn(equipment::WEAR_COSTUME_BODY),
            costume_hair: worn(equipment::WEAR_COSTUME_HAIR),
            costume_sash: worn(equipment::WEAR_COSTUME_SASH),
            costume_weapon: worn(equipment::WEAR_COSTUME_WEAPON),
        };
        // The looks of the wardrobe go over what is really worn; the bonuses below know nothing of them.
        let race = self.job_index();
        let wardrobe = self.wardrobe.as_ref().zip(tables);
        let look = wardrobe.map_or(look, |(wardrobe, tables)| wardrobe.dress(look, race, tables));
        let mount_look = wardrobe.and_then(|(wardrobe, tables)| wardrobe.shown_animal(LookSlot::Mount, race, tables));
        let parts = equipment::visible_parts(&look, u32::from(self.table.part_base), self.table.parts[2]);
        let changed = parts != self.table.parts;
        self.table.parts = parts;
        let listed = equipment::ListedCostumes { body: self.table.costume_armor, hair: self.table.costume_hair, weapon: self.table.costume_weapon };
        let listed = self.wardrobe.as_ref().map_or(listed, |wardrobe| wardrobe.without_looks(listed)).after_wearing(&look);
        self.mount_look = mount_look;
        (self.table.costume_armor, self.table.costume_hair, self.table.costume_weapon) = (listed.body, listed.hair, listed.weapon);
        self.gear = self.worn_gear(tables);
        changed
    }

    /// Takes the costumes that `leaves` names out of the character list.
    pub(crate) fn unlist_costumes(&mut self, leaves: impl Fn(u32) -> bool) {
        for listed in [&mut self.table.costume_armor, &mut self.table.costume_hair, &mut self.table.costume_weapon] {
            if leaves(*listed) {
                *listed = 0;
            }
        }
    }

    /// The worn items arrive after the character itself (login): the look and the points follow them. The health
    /// was saved with the gear on, so what the bare maximum cut off at the start is given back.
    pub fn equipment_loaded(&mut self, tables: Option<&BootTables>) {
        self.rest_loaded_stones();
        self.gear_resumed(tables);
    }

    /// Login only: what was worn (or worked) at the logout counts again, and the health is the saved one as far as it
    /// fits. It was saved with the gear on: moved in proportion it would grow at every login.
    pub(crate) fn gear_resumed(&mut self, tables: Option<&BootTables>) {
        self.refresh_gear(tables);
        self.vitals.set_maximum(self.max_hit_points());
        let cut_off = i64::from(self.table.hp) - self.vitals.snapshot().hit_points;
        if cut_off > 0 {
            self.vitals.recover(cut_off);
        }
    }

    /// What the worn items add to armor and weapon damage (original `ComputeBattlePoints`, the item part).
    fn worn_gear(&self, tables: Option<&BootTables>) -> GearStats {
        use hyunasf_protocol::generated::constants::{ARMOR_BODY, ARMOR_FOOTS, ARMOR_GLOVE, ARMOR_HEAD, ARMOR_PENDANT, ARMOR_SHIELD, ITEM_ARMOR, ITEM_BELT, ITEM_WEAPON};
        let worn = |wear: u8| self.inventory.get((WINDOW_EQUIPMENT, u16::from(wear)));
        // Talismans, gloves and belts count as in Owsap's `ComputeBattlePoints`; the original Nidavelir2 left them out.
        let is_armor = |proto: &&ItemTable| match u32::from(proto.kind) {
            ITEM_ARMOR => matches!(u32::from(proto.sub_type), ARMOR_BODY | ARMOR_HEAD | ARMOR_FOOTS | ARMOR_SHIELD | ARMOR_PENDANT | ARMOR_GLOVE),
            ITEM_BELT => true,
            _ => false,
        };
        let armor = (0..equipment::WEAR_CELL_COUNT)
            .filter_map(&worn)
            .filter_map(|item| tables?.item(item.vnum))
            .filter(is_armor)
            .map(|proto| proto.values[1] + 2 * proto.values[5])
            .sum();
        let weapon = worn(equipment::WEAR_WEAPON).and_then(|item| tables?.item(item.vnum)).filter(|proto| u32::from(proto.kind) == ITEM_WEAPON);
        // Of the dragon soul stones only the ones that work right now count.
        let working_stones = (0..dragon_soul::DECK_COUNT).flat_map(dragon_soul::deck_cells).filter_map(|cell| self.inventory.get((WINDOW_EQUIPMENT, cell))).filter(|stone| dragon_soul::is_active(stone));
        // A mount gives its bonuses (and is ridden) only while it carries the character.
        let applies = (0..equipment::WEAR_CELL_COUNT)
            .filter_map(|wear| worn(wear).filter(|item| wear != equipment::WEAR_COSTUME_MOUNT || !mounts::walks_beside(item)))
            .chain(working_stones)
            .chain(self.pet_item_with_bonuses(tables))
            .filter_map(|item| Some((item, tables?, tables?.item(item.vnum)?)))
            .flat_map(|(item, tables, proto)| equipment::worn_item_bonuses(item, proto, tables))
            .collect();
        GearStats { armor, weapon_minimum: weapon.map_or(0, |proto| proto.values[3]), weapon_maximum: weapon.map_or(0, |proto| proto.values[4]), applies }
    }

    /// The character is taken to a new place (original `WarpSet`); the next save stores it there. From a shared map into a
    /// private copy it remembers where it was (original `SaveExitLocation`, which the callers had to think of).
    pub fn warp_to(&mut self, place: MapPlace) {
        if is_instance(place.map_index) && !is_instance(self.table.map_index) {
            (self.table.exit_x, self.table.exit_y, self.table.exit_map_index) = (self.table.x, self.table.y, self.table.map_index);
        }
        (self.table.x, self.table.y, self.table.map_index) = (place.x, place.y, place.map_index);
        self.is_warping = true;
    }

    /// Where the character comes out of the private map it is in.
    pub fn exit_place(&self) -> MapPlace {
        MapPlace { map_index: self.table.exit_map_index, x: self.table.exit_x, y: self.table.exit_y }
    }

    /// The private map has an exit of its own (original `SetWarpLocation`).
    pub fn set_exit_place(&mut self, place: MapPlace) {
        (self.table.exit_x, self.table.exit_y, self.table.exit_map_index) = (place.x, place.y, place.map_index);
    }

    /// The level, the stats and the weapon as an attacker, before any bonus.
    fn bare_attacker(&self, weapon: Option<WeaponStats>) -> AttackerProfile {
        let on_foot = AttackerProfile::player(i32::from(self.table.level), self.strength(), self.dexterity(), self.health(), self.intelligence(), self.job(), weapon);
        if self.is_riding() { on_foot.riding(self.strength()) } else { on_foot }
    }

    /// The mob number of the mount the character rides, 0 on foot (original `GetMountVnum`). What is worn (or felt)
    /// decides; the `mount_vnum` of the saved table is something else, the *item* chosen when the character was made.
    pub fn mount_vnum(&self) -> u32 {
        // A negative sum cannot come from the item table; it would mean no mount.
        u32::try_from(self.total_bonus(POINT_MOUNT as u8)).unwrap_or(0)
    }

    pub fn is_riding(&self) -> bool {
        self.mount_vnum() != 0
    }

    /// The animal everybody sees the character on, 0 on foot: that of its mount, or the one the wardrobe shows in its
    /// place. Only for the eyes: what the mount does goes by [`Self::mount_vnum`].
    pub fn shown_mount_vnum(&self) -> u32 {
        match self.mount_vnum() {
            0 => 0,
            own => self.mount_look.unwrap_or(own),
        }
    }

    /// Gets on the first mount on the ordinary inventory pages (original `do_ride`). `None` when there is none. A
    /// mount the character may not ride yet ends the search with its refusal, like in the original.
    pub fn ride_carried_mount(&mut self, tables: Option<&BootTables>) -> Option<ItemChange> {
        let carried = (0..INVENTORY_NORMAL_MAX_NUM as u16).map(|cell| (WINDOW_INVENTORY, cell)).find(|slot| self.inventory.get(*slot).and_then(|item| tables?.item(item.vnum)).is_some_and(mounts::is_mount_item))?;
        Some(match self.wear_cell_of(carried, tables) {
            Ok(wear) => self.wear(carried, wear, tables),
            Err(refusal) => ItemChange { info_line: refusal.info_line(), ..ItemChange::default() },
        })
    }

    /// The packets that show the current look to somebody who last saw the character on `mount_before`: an update, or
    /// the whole appearance when the mount is another one (see [`ItemChange::mount_changed`]).
    fn look_since(&self, mount_before: u32) -> Vec<u8> {
        if self.shown_mount_vnum() == mount_before { self.update_packet().to_wire_bytes() } else { self.appearance_packets() }
    }

    /// What this character brings to a melee hit. `None` when it cannot strike in melee: it holds a bow (original
    /// `CalcMeleeDamage` returns 0 for those), or a worn item is not a usable weapon.
    pub fn attacker_profile(&self, tables: Option<&BootTables>) -> Option<AttackerProfile> {
        let weapon = match self.inventory.get((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON))) {
            None => None,
            Some(worn) => {
                let proto = tables?.item(worn.vnum)?;
                if u32::from(proto.kind) != hyunasf_protocol::generated::constants::ITEM_WEAPON || u32::from(proto.sub_type) == hyunasf_protocol::generated::constants::WEAPON_BOW {
                    return None;
                }
                Some((proto.sub_type, WeaponStats { minimum_damage: proto.values[3], maximum_damage: proto.values[4], refine_bonus: proto.values[5] }))
            }
        };
        Some(self.attacker_with(weapon))
    }

    /// What this character brings to a shot. `None` without a bow in hand and arrows in their cell, or when the time of
    /// the quiver is over (original `GetArrowAndBow`). Shooting does not use arrows up: the original has the lines that
    /// did commented out in `UseArrow`.
    pub fn archer_profile(&self, tables: Option<&BootTables>, now_unix_seconds: i64) -> Option<Archer> {
        use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEAPON_ARROW, WEAPON_BOW, WEAPON_QUIVER};
        let worn_weapon = |cell: u8| {
            let worn = self.inventory.get((WINDOW_EQUIPMENT, u16::from(cell)))?;
            let proto = tables?.item(worn.vnum)?;
            (u32::from(proto.kind) == ITEM_WEAPON).then_some((worn, proto))
        };
        let (_, bow) = worn_weapon(equipment::WEAR_WEAPON).filter(|(_, proto)| u32::from(proto.sub_type) == WEAPON_BOW)?;
        let (arrows, arrow_proto) = worn_weapon(equipment::WEAR_ARROW)?;
        let shoots_from_quiver = match u32::from(arrow_proto.sub_type) {
            WEAPON_ARROW => false,
            WEAPON_QUIVER if equipment::real_time_is_over(arrows, arrow_proto, now_unix_seconds) => return None,
            WEAPON_QUIVER => true,
            _ => return None,
        };
        let mut attacker = self.attacker_with(Some((bow.sub_type, WeaponStats { minimum_damage: bow.values[3], maximum_damage: bow.values[4], refine_bonus: bow.values[5] })));
        attacker.arrow_damage = arrow_proto.values[3];
        Some(Archer { attacker, shoots_from_quiver, reach_bonus_meters: self.total_bonus(POINT_BOW_DISTANCE as u8) })
    }

    /// How this character fights right now, for the skills; `None` when its weapon is of no use (a bow without arrows).
    pub fn fighter(&self, tables: Option<&BootTables>, now_unix_seconds: i64) -> Option<Fighter> {
        self.archer_profile(tables, now_unix_seconds).map(Fighter::Archer).or_else(|| self.attacker_profile(tables).map(Fighter::Melee))
    }

    /// The spell points of one plain shot, or `None` for a class that does not shoot (original `CFuncShoot`, type 0): an
    /// assassin shoots for free until it chooses the way of the dagger.
    pub fn plain_shot_cost(&self) -> Option<i32> {
        (self.job() == CharacterJob::Assassin).then_some(if matches!(self.table.skill_group, 0 | ARCHER_SKILL_GROUP) { 0 } else { PLAIN_SHOT_SPELL_POINTS })
    }

    /// The numbers of this character with a weapon (its sub type and its damage) in hand.
    fn attacker_with(&self, weapon: Option<(u8, WeaponStats)>) -> AttackerProfile {
        let mut profile = self.bare_attacker(weapon.map(|(_, stats)| stats));
        profile.weapon_sub_type = weapon.map(|(sub_type, _)| sub_type);
        // Buffs of the attack grade (original `POINT_ATT_GRADE_BONUS`).
        profile.attack_grade += self.total_bonus(POINT_ATT_GRADE_BONUS as u8);
        profile.party_attack_bonus = self.party.map_or(0, |bonuses| bonuses.attack);
        profile.critical_percent = self.total_bonus(POINT_CRITICAL_PCT as u8);
        profile.penetrate_percent = self.total_bonus(POINT_PENETRATE_PCT as u8);
        profile.attack_bonus_percent = self.total_bonus(POINT_ATT_BONUS as u8) + self.total_bonus(POINT_MELEE_MAGIC_ATT_BONUS_PER as u8);
        profile.steal_hit_points_percent = self.total_bonus(POINT_STEAL_HP as u8);
        profile.steal_spell_points_percent = self.total_bonus(POINT_STEAL_SP as u8);
        profile.hit_recovery_hit_points_percent = self.total_bonus(POINT_HIT_HP_RECOVERY as u8);
        profile.hit_recovery_spell_points_percent = self.total_bonus(POINT_HIT_SP_RECOVERY as u8);
        profile.stun_percent = self.total_bonus(POINT_STUN_PCT as u8);
        profile.slow_percent = self.total_bonus(POINT_SLOW_PCT as u8);
        profile.poison_percent = self.total_bonus(POINT_POISON_PCT as u8);
        profile.bleeding_percent = self.total_bonus(POINT_BLEEDING_PCT as u8);
        // In the order of `combat::ELEMENT_*`.
        profile.element_bonuses = ElementPercents([POINT_ENCHANT_ELECT, POINT_ENCHANT_FIRE, POINT_ENCHANT_ICE, POINT_ENCHANT_WIND, POINT_ENCHANT_EARTH, POINT_ENCHANT_DARK].map(|point| self.total_bonus(point as u8)));
        profile.monster_bonus_percent = self.total_bonus(POINT_ATTBONUS_MONSTER as u8);
        profile.normal_hit_bonus_percent = self.total_bonus(POINT_NORMAL_HIT_DAMAGE_BONUS as u8);
        profile.stone_bonus_percent = self.total_bonus(POINT_ATTBONUS_STONE as u8);
        // In the order of `combat::BONUS_RACE_FLAGS`.
        profile.race_bonuses = RaceAttackBonuses([POINT_ATTBONUS_ANIMAL, POINT_ATTBONUS_UNDEAD, POINT_ATTBONUS_DEVIL, POINT_ATTBONUS_HUMAN, POINT_ATTBONUS_ORC, POINT_ATTBONUS_MILGYO, POINT_ATTBONUS_INSECT, POINT_ATTBONUS_DESERT].map(|point| self.total_bonus(point as u8)));
        profile
    }

    /// Original `PointChange(POINT_EXP, amount)` with its level steps: the experience fills the bar of the level;
    /// at each quarter the character gets a level step (a stat point for the first three), and when the bar is
    /// full the character goes up a level, with the rest of the experience carried over.
    pub fn gain_experience(&mut self, amount: u32, random: &mut fastrand::Rng) -> ExperienceGain {
        let mut gain = ExperienceGain::default();
        let mut remaining = i64::from(amount);
        while remaining > 0 && self.table.level < PLAYER_MAX_LEVEL {
            let next = i64::from(self.next_experience());
            let current = i64::from(self.table.exp);
            let reaches_next_level = current + remaining >= next;
            let applied = if reaches_next_level { next - current } else { remaining };
            let carried_over = remaining - applied;
            self.table.exp = if reaches_next_level { 0 } else { (current + remaining) as u32 };
            // The bar counts as full for the step logic when the level is reached.
            let bar = if reaches_next_level { next } else { i64::from(self.table.exp) };
            let quarter = next / 4;
            let steps_due: u8 = match bar {
                full if full >= next => 4,
                bar if bar >= quarter * 3 => 3,
                bar if bar >= quarter * 2 => 2,
                bar if bar >= quarter => 1,
                _ => 0,
            };
            // The steps still missing (a new level starts the count over, so they are counted before).
            for _ in 0..steps_due.saturating_sub(self.table.level_step) {
                self.advance_level_step(&mut gain, random);
            }
            gain.updates.push(PointUpdate { bytes: self.point_change(POINT_EXP, applied, i64::from(self.table.exp)), to_others: false });
            remaining = carried_over;
        }
        gain
    }

    /// Original `SkillLevelUp` by `/skillup`: a skill point raises the skill; the client gets the new points and
    /// all skill levels.
    pub fn skill_level_up(&mut self, vnum: u32, tables: Option<&BootTables>, random: &mut fastrand::Rng) -> Result<Vec<Vec<u8>>, SkillUpRefusal> {
        let tables = tables.ok_or(SkillUpRefusal::NoSuchSkill)?;
        let learner = Learner { job: self.job(), skill_group: self.table.skill_group, level: self.table.level, skill_points: i64::from(self.table.skill_point), sub_skill_points: i64::from(self.table.sub_skill_point) };
        let up = skills::level_up_by_point(&mut self.table.skills, &tables.skills, &learner, vnum, random)?;
        let packet = match up.pool {
            SkillPointPool::Skill => {
                self.table.skill_point -= 1;
                self.point_change(POINT_SKILL, -1, i64::from(self.table.skill_point))
            }
            SkillPointPool::SubSkill => {
                self.table.sub_skill_point -= 1;
                self.point_change(POINT_SUB_SKILL, -1, i64::from(self.table.sub_skill_point))
            }
        };
        Ok(vec![packet, self.skill_level_packet().to_wire_bytes()])
    }

    /// Original `do_set_skill_group` (`/setjob`): the character takes a skill group (0 to 2) and loses its class
    /// skills. Returns what the client needs to learn about it.
    pub fn set_skill_group(&mut self, group: u8, tables: Option<&BootTables>) -> Vec<Vec<u8>> {
        self.table.skill_group = group.min(2);
        // Support skills (kind 0) stay; the class skills are cleared.
        for (vnum, skill) in self.table.skills.iter_mut().enumerate() {
            let is_support = tables.and_then(|tables| tables.skills.get(&(vnum as u32))).is_some_and(|proto| proto.kind == 0);
            if !is_support {
                *skill = PlayerSkill::default();
            }
        }
        vec![self.main_character_packet().to_wire_bytes(), self.skill_level_packet().to_wire_bytes()]
    }

    /// The hotbar: what the client asked to add, delete and swap is stored with the character.
    pub fn quickslots_mut(&mut self) -> &mut [hyunasf_protocol::generated::tables::Quickslot] {
        &mut self.table.quickslot
    }

    /// The packets that show the stored hotbar after login.
    /// Empties the hotbar slots whose item is not in its carried cell any more (original `SyncQuickslot` with no new
    /// place: the item was used up, dropped, worn, given away). Returns the packets for the client. Nothing
    /// happens before the items have arrived.
    pub fn forget_quickslots_of_missing_items(&mut self) -> Vec<Vec<u8>> {
        if !self.inventory.is_loaded() {
            return Vec::new();
        }
        let inventory = &self.inventory;
        crate::quickslots::forget_empty_item_cells(&mut self.table.quickslot, |cell| inventory.get((WINDOW_INVENTORY, cell)).is_some())
    }

    pub fn quickslot_login_packets(&self) -> Vec<Vec<u8>> {
        crate::quickslots::login_packets(&self.table.quickslot)
    }

    /// Original `CHARACTER::SetSkillGroup` (a quest lets the character choose a skill group): groups 0 to 2, and only
    /// from level 5. The client is told with `GC_SKILL_GROUP`.
    pub fn choose_skill_group(&mut self, group: u8) -> Option<Vec<u8>> {
        if group > 2 || self.table.level < 5 {
            return None;
        }
        self.table.skill_group = group;
        Some(ChangeSkillGroup { header: game_to_client::SKILL_GROUP, skill_group: group }.to_wire_bytes())
    }

    /// Original `CHARACTER::ClearSkill` (`pc.clear_skill`): the class skills are forgotten and the character gets
    /// all the skill points of its level back (4 at level 5, one more per level).
    pub fn clear_skills(&mut self, tables: Option<&BootTables>) -> Vec<Vec<u8>> {
        self.table.skill_point = (4 + i32::from(self.table.level) - 5).max(0) as i16;
        for (vnum, skill) in self.table.skills.iter_mut().enumerate() {
            let is_support = tables.and_then(|tables| tables.skills.get(&(vnum as u32))).is_some_and(|proto| proto.kind == 0);
            if !is_support {
                *skill = PlayerSkill::default();
            }
        }
        let points = i64::from(self.table.skill_point);
        vec![self.point_change(POINT_SKILL, 0, points), self.skill_level_packet().to_wire_bytes()]
    }

    /// The level of a skill (0 when the character does not know it).
    pub fn skill_level_of(&self, vnum: u32) -> u8 {
        self.table.skills.get(vnum as usize).map_or(0, |skill| skill.level)
    }

    /// Whether this character may use the skill: it is one of its class (or a support skill) and learned. On a mount
    /// only the riders of a military horse use skills.
    pub fn may_use_skill(&self, vnum: u32) -> bool {
        (!self.is_riding() || mounts::can_use_skills_while_riding(self.table.horse.level)) && skills::can_use_skill(self.job(), self.table.skill_group, vnum) && self.skill_level_of(vnum) > 0
    }

    /// What the formulas of a skill need to know about this character (original `SetPointVar` calls).
    pub fn skill_caster(&self, vnum: u32, tables: Option<&BootTables>) -> SkillCaster {
        let weapon = self.inventory.get((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON))).and_then(|worn| {
            let proto = tables?.item(worn.vnum)?;
            (u32::from(proto.kind) == hyunasf_protocol::generated::constants::ITEM_WEAPON).then(|| WeaponNumbers {
                sub_type: proto.sub_type,
                physical: (proto.values[3], proto.values[4]),
                magical: (proto.values[1], proto.values[2]),
                refine_bonus: proto.values[5],
            })
        });
        let skill = self.table.skills.get(vnum as usize).cloned().unwrap_or_default();
        let snapshot = self.vitals.snapshot();
        SkillCaster {
            level: i32::from(self.table.level),
            strength: self.strength(),
            dexterity: self.dexterity(),
            constitution: self.health(),
            intelligence: self.intelligence(),
            defense_grade: self.defender_profile(tables).defense_grade,
            max_hit_points: snapshot.max_hit_points,
            hit_points: snapshot.hit_points,
            max_spell_points: self.max_spell_points(),
            spell_points: i64::from(self.table.sp),
            casting_speed: self.speed_point(POINT_CASTING_SPEED) as i32,
            skill_level: skill.level,
            master_type: skill.master_type,
            has_skill_group: self.table.skill_group != 0,
            skill_damage_bonus_percent: self.total_bonus(POINT_SKILL_DAMAGE_BONUS as u8),
            critical_percent: self.total_bonus(POINT_CRITICAL_PCT as u8),
            penetrate_percent: self.total_bonus(POINT_PENETRATE_PCT as u8),
            magic_attack_bonus_percent: self.total_bonus(POINT_MAGIC_ATT_BONUS_PER as u8) + self.total_bonus(POINT_MELEE_MAGIC_ATT_BONUS_PER as u8),
            magic_attack_grade_bonus: self.total_bonus(POINT_MAGIC_ATT_GRADE_BONUS as u8),
            magic_resist_reduction_percent: self.magic_resist_reduction(),
            support_seconds_bonus: self.party.map_or(0, |bonuses| bonuses.support_seconds),
            is_camouflaged: self.has_affect(SKILL_EUNHYUNG),
            weapon,
        }
    }

    /// How much of a victim's resistance against magic does not count (original `FuncSplashDamage`): half of the bonus
    /// for a sura, at most [`HIGHEST_MAGIC_RESIST_REDUCTION`].
    fn magic_resist_reduction(&self) -> i32 {
        let bonus = self.total_bonus(POINT_RESIST_MAGIC_REDUCTION as u8);
        let counted = if self.job() == CharacterJob::Sura { bonus / 2 } else { bonus };
        counted.clamp(0, HIGHEST_MAGIC_RESIST_REDUCTION)
    }

    /// The character gets what it drew out of a hit or a kill. Returns the packets that show the new values.
    pub fn take_hit_gain(&mut self, gain: HitGain) -> Vec<Vec<u8>> {
        match gain {
            HitGain::HitPoints(amount) => self.change_point_now(POINT_HP, amount),
            HitGain::SpellPoints(amount) => self.change_point_now(POINT_SP, amount),
        }
    }

    /// What a killed monster gives back (original `CHARACTER::Reward`): one kill in ten gives the worn percent
    /// (`POINT_KILL_HP_RECOVERY`, `POINT_KILL_SP_RECOVER`) of the maximum.
    pub fn roll_kill_recovery(&self, random: &mut fastrand::Rng) -> Vec<HitGain> {
        if random.u32(0..KILL_RECOVERY_ONE_IN) != 0 {
            return Vec::new();
        }
        let share = |maximum: i64, point: usize| (maximum * i64::from(self.total_bonus(point as u8)) / 100) as i32;
        let gains = [HitGain::HitPoints(share(self.max_hit_points(), POINT_KILL_HP_RECOVERY)), HitGain::SpellPoints(share(self.max_spell_points(), POINT_KILL_SP_RECOVER))];
        gains.into_iter().filter(|(HitGain::HitPoints(amount) | HitGain::SpellPoints(amount))| *amount > 0).collect()
    }

    /// Takes spell points for a skill. `None` (nothing taken) when the character has fewer than `amount`;
    /// otherwise the packet that shows the new value.
    pub fn spend_spell_points(&mut self, amount: i32) -> Option<Vec<u8>> {
        if amount > self.table.sp {
            return None;
        }
        self.table.sp -= amount;
        Some(self.point_change(POINT_SP, -i64::from(amount), i64::from(self.table.sp)))
    }

    /// Switches an elixir on or off (original `UseItemEx`, `ITEM_AUTO_*_RECOVERY_*`). `None` when the item at
    /// `cell` is not an elixir. A stack gives one elixir to switch on; two elixirs of a kind never run together.
    pub fn toggle_auto_recovery(&mut self, cell: &ItemPos, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> Option<ItemChange> {
        let slot = inventory::slot_of_client_cell(cell).filter(|slot| slot.0 == WINDOW_INVENTORY)?;
        let item = self.inventory.get(slot)?.clone();
        let elixir = auto_recovery::auto_recovery_item(item.vnum)?;
        let proto = tables?.item(item.vnum)?;
        let mut change = ItemChange::default();
        if self.vitals.is_dead() {
            return Some(change);
        }
        // One elixir of a stack is split off to be the one that runs.
        let mut item = item;
        if item.count > 1 {
            let Some(free) = self.inventory.first_free_cell(proto.size.max(1), &[], tables) else {
                change.info_line = Some(NO_ROOM_LINE);
                return Some(change);
            };
            let Some(id) = item_ids.allocate() else { return Some(change) };
            let mut rest = self.inventory.take(slot).expect("the item was just found");
            rest.count -= 1;
            change.packets.push(inventory::item_set_packet(&rest, tables).to_wire_bytes());
            self.inventory.put(rest.clone());
            change.saves.push(rest);
            item = PlayerItem { id, window: WINDOW_INVENTORY, pos: free, count: 1, ..item };
            item.sockets[auto_recovery::SOCKET_ACTIVE] = 0;
            self.inventory.put(item.clone());
        }
        if item.sockets[auto_recovery::SOCKET_FULL] == 0 {
            item.sockets[auto_recovery::SOCKET_FULL] = proto.values[0];
        }

        let affect_kind = elixir.kind.affect_kind();
        let running = self.affects.find_kind(affect_kind).map(|affect| affect.item_id);
        // The one that ran before (when it is another item) is switched off.
        if let Some(previous_id) = running {
            let old_slot = self.inventory.slot_of_id(previous_id).filter(|_| previous_id != item.id);
            if let Some(old_slot) = old_slot {
                let mut old = self.inventory.take(old_slot).expect("the item was just found");
                old.sockets[auto_recovery::SOCKET_ACTIVE] = 0;
                change.packets.push(inventory::item_set_packet(&old, tables).to_wire_bytes());
                self.inventory.put(old.clone());
                change.saves.push(old);
            }
            change.packets.extend(self.remove_affects_of(affect_kind));
        }
        if running == Some(item.id) {
            // Used again: it is switched off.
            item.sockets[auto_recovery::SOCKET_ACTIVE] = 0;
        } else {
            item.sockets[auto_recovery::SOCKET_ACTIVE] = 1;
            change.packets.extend(self.start_auto_recovery_affect(elixir, item.id));
        }
        change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
        self.inventory.take((item.window, item.pos));
        self.inventory.put(item.clone());
        change.saves.push(item);
        let refill = self.auto_recovery_refill(elixir.kind, tables);
        change.packets.extend(refill.packets);
        change.saves.extend(refill.saves);
        change.destroys.extend(refill.destroys);
        change.shown_to_all.extend(refill.shown_to_all);
        Some(change)
    }

    /// The effect-list entry of an elixir that runs (original `AddAffect(type, bonus, 4, item id, infinite)`).
    fn start_auto_recovery_affect(&mut self, elixir: AutoRecoveryItem, item_id: u32) -> Vec<Vec<u8>> {
        let apply_on = match (elixir.special, elixir.kind) {
            (true, AutoRecoveryKind::HitPoints) => POINT_MAX_HP_PCT as u8,
            (true, AutoRecoveryKind::SpellPoints) => POINT_MAX_SP_PCT as u8,
            (false, _) => POINT_NONE as u8,
        };
        let affect = Affect { kind: elixir.kind.affect_kind(), apply_on, value: auto_recovery::SPECIAL_BONUS_PERCENT, seconds_left: auto_recovery::INFINITE_AFFECT_DURATION, flag: 0, sp_cost: 0, item_id };
        let mut packets = vec![affect.add_packet()];
        self.affects.push(affect);
        packets.extend(self.point_bonus_packets(apply_on));
        packets
    }

    /// One second of the elixirs (original `AutoRecoveryItemProcess`, called from `UpdateAffect`): every running
    /// elixir fills the pool of its kind with what is missing.
    pub fn auto_recovery_tick(&mut self, tables: Option<&BootTables>) -> ItemChange {
        let mut change = ItemChange::default();
        for kind in AutoRecoveryKind::ALL {
            if self.affects.has_kind(kind.affect_kind()) {
                let refill = self.auto_recovery_refill(kind, tables);
                change.packets.extend(refill.packets);
                change.saves.extend(refill.saves);
                change.destroys.extend(refill.destroys);
                change.shown_to_all.extend(refill.shown_to_all);
            }
        }
        change
    }

    fn auto_recovery_refill(&mut self, kind: AutoRecoveryKind, tables: Option<&BootTables>) -> ItemChange {
        let mut change = ItemChange::default();
        let affect_kind = kind.affect_kind();
        if self.vitals.is_dead() {
            return change;
        }
        let Some(item_id) = self.affects.find_kind(affect_kind).map(|affect| affect.item_id) else { return change };
        // An elixir that is gone, or that was switched off some other way, ends its effect.
        let slot = self.inventory.slot_of_id(item_id).filter(|slot| self.inventory.get(*slot).is_some_and(|item| item.sockets[auto_recovery::SOCKET_ACTIVE] != 0));
        let Some(slot) = slot else {
            change.packets.extend(self.remove_affects_of(affect_kind));
            return change;
        };
        let snapshot = self.vitals.snapshot();
        let missing = match kind {
            AutoRecoveryKind::HitPoints => snapshot.max_hit_points - (snapshot.hit_points + self.hit_point_recovery),
            AutoRecoveryKind::SpellPoints => self.max_spell_points() - (i64::from(self.table.sp) + self.spell_point_recovery),
        };
        let mut item = self.inventory.take(slot).expect("the item was just found");
        let Some(refill) = auto_recovery::refill(item.sockets[auto_recovery::SOCKET_USED], item.sockets[auto_recovery::SOCKET_FULL], missing) else {
            self.inventory.put(item);
            return change;
        };
        if refill.used_up {
            change.destroys.push(item.id);
            change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
        } else {
            item.sockets[auto_recovery::SOCKET_USED] = refill.used_after;
            change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
            self.inventory.put(item.clone());
            change.saves.push(item);
        }
        let vid = self.vid;
        let (pool, effect) = match kind {
            AutoRecoveryKind::HitPoints => (&mut self.hit_point_recovery, hyunasf_protocol::generated::constants::SE_AUTO_HPUP),
            AutoRecoveryKind::SpellPoints => (&mut self.spell_point_recovery, hyunasf_protocol::generated::constants::SE_AUTO_SPUP),
        };
        *pool += refill.amount;
        change.packets.extend(self.recovery_pool_packets());
        change.shown_to_all.push(SpecialEffect { header: game_to_client::SEPCIAL_EFFECT, kind: effect as u8, vid }.to_wire_bytes());
        change
    }

    /// Whether an effect of this skill (or potion) runs.
    pub fn has_affect(&self, kind: u32) -> bool {
        self.affects.has_kind(kind)
    }

    /// The player asked to end an effect of the list (a click on its icon): the packets for the owner. `key` is what
    /// the client's list calls the effect.
    pub fn remove_affects_by_client_key(&mut self, key: u32) -> Vec<Vec<u8>> {
        // A deck of dragon soul stones is stopped in its own window.
        if crate::dragon_soul_actions::is_alchemy_affect(key) {
            return Vec::new();
        }
        let removed = self.affects.remove_by_client_key(key);
        self.ended_affect_packets(&removed)
    }

    /// Ends every effect of a skill (original `RemoveAffect(skill)`): the packets for the owner.
    pub fn remove_affects_of(&mut self, kind: u32) -> Vec<Vec<u8>> {
        let removed = self.affects.remove_kind(kind);
        self.ended_affect_packets(&removed)
    }

    /// The buffs of a character that died are over (original `Dead`: `ClearAffect(true)`); potions and elixirs go on.
    /// Returns the packets for the owner, none while the character lives.
    pub fn end_affects_of_the_dead(&mut self) -> Vec<Vec<u8>> {
        if !self.vitals.is_dead() {
            return Vec::new();
        }
        let ended = self.affects.end_by_death();
        self.ended_affect_packets(&ended)
    }

    /// The client forgets the effects that ended and learns the points without them.
    fn ended_affect_packets(&self, ended: &[Affect]) -> Vec<Vec<u8>> {
        ended.iter().flat_map(|affect| std::iter::once(affect.remove_packet()).chain(self.point_bonus_packets(affect.apply_on))).collect()
    }

    /// The effects the character left the game with run again for the time they had left (original `LoadAffect`).
    /// The ones of the alchemy start with their stones (`resume_alchemy`). Returns the packets for the owner.
    pub fn resume_affects(&mut self, stored: &[AffectElement], tables: Option<&BootTables>) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        for affect in stored.iter().filter(|element| !crate::dragon_soul_actions::is_alchemy_affect(element.kind)).map(Affect::from_element) {
            // One that was started again before the stored ones arrived is the newer one.
            if self.affects.contains(affect.kind, affect.apply_on) {
                continue;
            }
            // An elixir runs only as long as its item is there.
            let has_lost_item = affect.item_id != 0 && self.inventory.slot_of_id(affect.item_id).is_none();
            if has_lost_item || !affect.comes_back() {
                self.affects.forget_stored(&affect);
                continue;
            }
            let apply_on = affect.apply_on;
            packets.push(affect.add_packet());
            self.affects.restore(affect);
            packets.extend(self.point_bonus_packets(apply_on));
        }
        // The health was saved with the effects on, like the one with the gear on.
        let before = self.vitals.snapshot().hit_points;
        self.gear_resumed(tables);
        let after = self.vitals.snapshot().hit_points;
        if after > before {
            packets.push(self.hit_points_change_packet(after - before, after));
        }
        packets
    }

    /// The effects that started and ended since the last time, for the db service.
    pub fn take_affect_changes(&mut self) -> Vec<AffectChange> {
        self.affects.take_changes()
    }

    /// The running effects with the time they have left, for the db service.
    pub fn stored_affects(&self) -> Vec<AffectElement> {
        self.affects.stored_elements()
    }

    /// Applies what a support skill does to this character (original `ComputeSkill` on the victim): timed bonuses
    /// join the effect list and the client's list of effects (top left), look effects reach the update packet
    /// (the caller sends it), and immediate changes heal. Returns the packets for the owner.
    pub fn apply_skill_effects(&mut self, skill_vnum: u32, effects: &[SkillEffect]) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        for effect in effects {
            match *effect {
                SkillEffect::ClearOwn => packets.extend(self.remove_affects_of(skill_vnum)),
                SkillEffect::Timed { apply_on, amount, flag, duration_seconds, sp_cost, replaces } => {
                    let affect = Affect { kind: skill_vnum, apply_on, value: amount, seconds_left: duration_seconds, flag, sp_cost, item_id: 0 };
                    let add_packet = affect.add_packet();
                    let replaced = if replaces { self.affects.replace(affect) } else {
                        self.affects.push(affect);
                        Vec::new()
                    };
                    // The client first forgets the effects that were replaced, then lists the new one.
                    packets.extend(self.ended_affect_packets(&replaced));
                    packets.push(add_packet);
                    packets.extend(self.point_bonus_packets(apply_on));
                }
                SkillEffect::Immediate { point, amount } => packets.extend(self.change_point_now(usize::from(point), amount)),
            }
        }
        packets
    }

    /// A change of a point that happens at once (the heals of the skills); points that are not modelled change
    /// nothing.
    fn change_point_now(&mut self, point: usize, amount: i32) -> Vec<Vec<u8>> {
        match point {
            POINT_HP if amount > 0 => {
                let before = self.vitals.snapshot().hit_points;
                let healed = self.vitals.recover(i64::from(amount));
                if healed > 0 { vec![self.hit_points_change_packet(healed, before + healed)] } else { Vec::new() }
            }
            POINT_SP if amount != 0 => {
                let new_value = (i64::from(self.table.sp) + i64::from(amount)).clamp(0, self.max_spell_points());
                let change = new_value - i64::from(self.table.sp);
                self.table.sp = new_value as i32;
                vec![self.point_change(POINT_SP, change, new_value)]
            }
            _ => Vec::new(),
        }
    }

    /// Original `do_stat` (`/stat st|dx|ht|iq`): a stat point is spent on a stat. Returns the points packet, or `None`
    /// when nothing can be spent (no stat point, or the stat is at its highest).
    pub fn spend_stat_point(&mut self, stat: &str) -> Option<Vec<u8>> {
        if self.table.stat_point <= 0 {
            return None;
        }
        let value = match stat {
            "st" => &mut self.table.st,
            "dx" => &mut self.table.dx,
            "ht" => &mut self.table.ht,
            "iq" => &mut self.table.iq,
            _ => return None,
        };
        if *value >= MAX_STAT_VALUE {
            return None;
        }
        *value += 1;
        self.table.stat_point -= 1;
        // More health or intelligence raises the maximums; the client gets everything again.
        let (max_hit_points, max_spell_points) = (self.max_hit_points(), self.max_spell_points());
        self.vitals.set_maximum(max_hit_points);
        self.table.sp = self.table.sp.min(max_spell_points as i32);
        Some(self.points_packet().to_wire_bytes())
    }

    /// Original `do_set_skill_point` (`/setskillpoint`).
    pub fn set_skill_points(&mut self, points: i16) -> Vec<u8> {
        self.table.skill_point = points.max(0);
        self.point_change(POINT_SKILL, 0, i64::from(self.table.skill_point))
    }

    /// Original `pc_set_level` (a quest moves the character to a level): the points a level brings are granted for
    /// the levels in between, the hit points follow, the character recovers fully. Returns the points packet.
    pub fn jump_to_level(&mut self, new_level: u8, random: &mut fastrand::Rng) -> Vec<u8> {
        let old_level = i32::from(self.table.level);
        let new_level = i32::from(new_level).clamp(1, PLAYER_MAX_LEVEL_CONST as i32);
        let gained = new_level - old_level;
        self.table.skill_point = (i32::from(self.table.skill_point) + gained).max(0) as i16;
        let sub_skill_gain = if new_level < 10 { 0 } else { new_level - old_level.max(9) };
        self.table.sub_skill_point = (i32::from(self.table.sub_skill_point) + sub_skill_gain).max(0) as i16;
        self.table.stat_point = (i32::from(self.table.stat_point) + gained * 3 + i32::from(self.table.level_step)).max(0) as i16;
        self.table.level = new_level as u8;
        let levels_to_grow = (new_level - 1) as i16;
        self.table.random_hp = levels_to_grow * random.i32(HIT_POINTS_PER_LEVEL) as i16;
        self.table.random_sp = levels_to_grow * random.i32(SPELL_POINTS_PER_LEVEL) as i16;
        let (max_hit_points, max_spell_points) = (self.max_hit_points(), self.max_spell_points());
        self.vitals.set_maximum(max_hit_points);
        self.vitals.recover(max_hit_points);
        self.table.sp = max_spell_points as i32;
        self.points_packet().to_wire_bytes()
    }

    /// The class number quests use (`pc.get_job`).
    pub fn job_number(&self) -> u8 {
        CharacterJob::from_race(self.table.job).map_or(0, CharacterJob::number)
    }

    /// Original `do_setskill`: sets the level of a skill directly.
    pub fn set_skill_level_for_gm(&mut self, vnum: u32, level: u8) -> Vec<u8> {
        if let Some(skill) = self.table.skills.get_mut(vnum as usize) {
            skills::set_skill_level(skill, level);
        }
        self.skill_level_packet().to_wire_bytes()
    }

    /// What a share of a kill is worth to this character (see `experience::experience_for_share`): worn items and some
    /// mounts add to it.
    pub fn experience_from_kill(&self, share: u32, monster_level: u8) -> u32 {
        // The original never lets the sum of the bonuses take experience away.
        let bonus_percent = u32::try_from(self.total_bonus(POINT_MALL_EXPBONUS as u8)).unwrap_or(0) + mounts::experience_bonus_percent(self.mount_vnum());
        crate::experience::experience_for_share(share, monster_level, self.table.level, bonus_percent, self.next_experience())
    }

    fn point_change(&self, kind: usize, amount: i64, value: i64) -> Vec<u8> {
        PointChange { header: i32::from(game_to_client::CHARACTER_POINT_CHANGE), vid: self.vid, kind: kind as u8, amount, value }.to_wire_bytes()
    }

    /// One more level step (original `PointChange(POINT_LEVEL_STEP, 1)`): a stat point for the first three, the
    /// level itself for the fourth.
    fn advance_level_step(&mut self, gain: &mut ExperienceGain, random: &mut fastrand::Rng) {
        self.table.level_step += 1;
        let step = self.table.level_step;
        if step < LEVEL_STEPS {
            if self.table.level <= STAT_POINT_LEVEL_LIMIT {
                self.table.stat_point += 1;
                gain.updates.push(PointUpdate { bytes: self.point_change(POINT_STAT, 1, i64::from(self.table.stat_point)), to_others: false });
            }
            gain.updates.push(PointUpdate { bytes: self.point_change(POINT_LEVEL_STEP, 0, i64::from(step)), to_others: true });
            return;
        }
        // The level: more hit points and spell points, skill points, the level, a full recovery.
        let (hit_points, spell_points) = (random.i32(HIT_POINTS_PER_LEVEL), random.i32(SPELL_POINTS_PER_LEVEL));
        self.table.random_hp += hit_points as i16;
        self.table.random_sp += spell_points as i16;
        self.table.level += 1;
        self.table.level_step = 0;
        let level = self.table.level;
        if self.table.skill_group != 0 {
            if level >= 5 {
                self.table.skill_point += 1;
                gain.updates.push(PointUpdate { bytes: self.point_change(POINT_SKILL, 1, i64::from(self.table.skill_point)), to_others: false });
            }
            if level >= 9 {
                self.table.sub_skill_point += 1;
                gain.updates.push(PointUpdate { bytes: self.point_change(POINT_SUB_SKILL, 1, i64::from(self.table.sub_skill_point)), to_others: false });
            }
        }
        let (max_hit_points, max_spell_points) = (self.max_hit_points(), self.max_spell_points());
        self.vitals.set_maximum(max_hit_points);
        let healed = self.vitals.recover(max_hit_points);
        self.table.sp = max_spell_points as i32;
        self.table.stamina = self.max_stamina() as i16;
        gain.updates.extend([
            PointUpdate { bytes: self.point_change(POINT_MAX_HP, i64::from(hit_points), max_hit_points), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_MAX_SP, i64::from(spell_points), max_spell_points), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_LEVEL, 0, i64::from(level)), to_others: true },
            PointUpdate { bytes: self.point_change(POINT_NEXT_EXP, 0, i64::from(self.next_experience())), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_HP, healed, max_hit_points), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_SP, 0, max_spell_points), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_STAMINA, 0, self.max_stamina()), to_others: false },
            PointUpdate { bytes: self.point_change(POINT_LEVEL_STEP, 0, 0), to_others: true },
        ]);
        gain.new_level = Some(level);
    }

    /// The potions a new level brings (original: two small ones up to level 10, two medium ones after).
    pub fn level_up_gift(level: u8) -> (u32, u32) {
        (if level <= 10 { LEVEL_UP_GIFT_SMALL } else { LEVEL_UP_GIFT_MEDIUM }, LEVEL_UP_GIFT_COUNT)
    }

    /// Puts new items into the inventory (original `AutoGiveItem`): stackable items join an existing stack that
    /// has room, otherwise they take the first free place. Returns the packets for the client and the items to
    /// store, or why it did not work.
    /// `bonuses` says whether the item may come out magic (see [`crate::item_attributes::NewItemBonuses`]).
    /// A brand-new item also rolls its random base bonuses ([`crate::item_apply_random`]).
    pub fn give_new_item(&mut self, vnum: u32, count: u32, bonuses: crate::item_attributes::NewItemBonuses, item_ids: &ItemIdAllocator, tables: Option<&BootTables>, random: &mut fastrand::Rng) -> Result<(Vec<Vec<u8>>, Vec<PlayerItem>), &'static str> {
        let mut template = inventory::new_item_with_bonuses(vnum, count, tables, bonuses, random);
        crate::item_apply_random::set_rolled(&mut template, &inventory::roll_random_applies(vnum, tables, random));
        self.receive_item(template, item_ids, tables)
    }

    /// Original `CreateItem` for the loaded items: carried and worn items whose kind is always magic but that have no
    /// bonuses get them now. Returns the changed items (to store and show).
    pub fn complete_always_magic_items(&mut self, tables: &BootTables, random: &mut fastrand::Rng) -> Vec<PlayerItem> {
        let mut changed = Vec::new();
        for mut item in self.inventory.take_all() {
            if let Some(proto) = tables.item(item.vnum)
                && crate::item_attributes::complete_always_magic_item(&mut item.attr, proto, &tables.item_attributes, random)
            {
                changed.push(item.clone());
            }
            self.inventory.put(item);
        }
        changed
    }

    /// Takes an item into the inventory (what a pickup does): stackable items without special values join a
    /// stack that has room; otherwise the item takes the first free place and gets a new item id. Sockets,
    /// attributes, rolled random base bonuses ([`crate::item_apply_random`]) and look of `template` are kept.
    pub fn receive_item(&mut self, template: PlayerItem, item_ids: &ItemIdAllocator, tables: Option<&BootTables>) -> Result<(Vec<Vec<u8>>, Vec<PlayerItem>), &'static str> {
        use hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE;
        let proto = tables.and_then(|tables| tables.item(template.vnum)).ok_or("item does not exist")?;
        let stackable = proto.flags & ITEM_FLAG_STACKABLE != 0;
        let count = if stackable { template.count.max(1) } else { 1 };
        let defaults = PlayerItem::default();
        let plain = template.sockets == defaults.sockets && template.attr == defaults.attr && template.apply_random == defaults.apply_random;
        let stack = if stackable && plain { self.inventory.stack_with_room(template.vnum, count, STACK_LIMIT) } else { None };
        if let Some(slot) = stack {
            let mut stack = self.inventory.take(slot).expect("the stack was just found");
            stack.count += count;
            let packet = inventory::new_item_set_packet(&stack, tables).to_wire_bytes();
            self.inventory.put(stack.clone());
            return Ok((vec![packet], vec![stack]));
        }
        let (window, cell) = self.inventory.first_free_place_for(proto, template.vnum, tables).ok_or("Not enough inventory space.")?;
        let id = item_ids.allocate().ok_or("No item ids left.")?;
        let item = PlayerItem { id, window, pos: cell, count, owner: self.player_id(), ..template };
        let packet = inventory::new_item_set_packet(&item, tables).to_wire_bytes();
        self.inventory.put(item.clone());
        Ok((vec![packet], vec![item]))
    }

    /// Takes up to `count` items of `vnum` out of the carried inventory (original `RemoveSpecifyItem`), stack by
    /// stack; returns what changed and how many were really taken.
    pub fn remove_items(&mut self, vnum: u32, count: u32, tables: Option<&BootTables>) -> (ItemChange, u32) {
        let mut change = ItemChange::default();
        let mut left = count;
        let slots: Vec<Slot> = self.inventory.slots_of(vnum);
        for slot in slots {
            if left == 0 {
                break;
            }
            let Some(mut item) = self.inventory.take(slot) else { continue };
            if item.count <= left {
                left -= item.count;
                change.destroys.push(item.id);
                change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
            } else {
                item.count -= left;
                left = 0;
                change.packets.push(inventory::item_set_packet(&item, tables).to_wire_bytes());
                self.inventory.put(item.clone());
                change.saves.push(item);
            }
        }
        (change, count - left)
    }

    /// The skill group the character chose (0 none, 1 or 2).
    pub fn skill_group_index(&self) -> u8 {
        self.table.skill_group
    }

    /// Original `DropItem`: takes `count` of the carried item out of the inventory (all of it when `count` is 0 or
    /// too big). Returns the dropped part as it was (to lie on the ground) and what changed in the inventory, or
    /// why it cannot be dropped.
    pub fn take_item_to_drop(&mut self, cell: &ItemPos, count: u32, tables: Option<&BootTables>) -> Result<(PlayerItem, ItemChange), Box<ItemChange>> {
        use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_DROP, ITEM_ANTIFLAG_GIVE};
        let nothing = || Box::new(ItemChange::default());
        let slot = inventory::slot_of_client_cell(cell).filter(|slot| matches!(slot.0, WINDOW_INVENTORY | WINDOW_DRAGON_SOUL)).ok_or_else(nothing)?;
        let item = self.inventory.get(slot).cloned().ok_or_else(nothing)?;
        if self.vitals.is_dead() {
            return Err(nothing());
        }
        if tables.and_then(|tables| tables.item(item.vnum)).is_some_and(|proto| proto.anti_flags & (ITEM_ANTIFLAG_DROP | ITEM_ANTIFLAG_GIVE) != 0) {
            return Err(Box::new(ItemChange { info_line: Some("[LS;442]"), ..ItemChange::default() }));
        }
        let count = if count == 0 || count >= item.count { item.count } else { count };
        let mut change = ItemChange::default();
        let mut dropped = item.clone();
        dropped.count = count;
        if count == item.count {
            self.inventory.take(slot);
            change.destroys.push(item.id);
            change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
        } else {
            let mut rest = self.inventory.take(slot).expect("the item was just found");
            rest.count -= count;
            change.packets.push(inventory::item_set_packet(&rest, tables).to_wire_bytes());
            self.inventory.put(rest.clone());
            change.saves.push(rest);
        }
        Ok((dropped, change))
    }

    /// Original `DestroyItem`: the carried item is thrown away for good.
    pub fn destroy_item(&mut self, cell: &ItemPos) -> ItemChange {
        let Some(slot) = inventory::slot_of_client_cell(cell).filter(|slot| matches!(slot.0, WINDOW_INVENTORY | WINDOW_DRAGON_SOUL)) else { return ItemChange::default() };
        if self.vitals.is_dead() {
            return ItemChange::default();
        }
        let Some(item) = self.inventory.take(slot) else { return ItemChange::default() };
        ItemChange { destroys: vec![item.id], packets: vec![inventory::item_delete_packet(slot).to_wire_bytes()], ..ItemChange::default() }
    }

    /// Takes the item with this id away for good, wherever the character carries or wears it (the management).
    pub fn take_away_item(&mut self, item_id: u32, tables: Option<&BootTables>) -> Option<(PlayerItem, ItemChange)> {
        let slot = self.inventory.slot_of_id(item_id)?;
        let points_before = self.points_packet().to_wire_bytes();
        let item = self.inventory.take(slot)?;
        let mut change = ItemChange { destroys: vec![item.id], packets: vec![inventory::item_delete_packet(slot).to_wire_bytes()], ..ItemChange::default() };
        if slot.0 == WINDOW_EQUIPMENT {
            // A dragon soul stone may have been the last one that kept its deck running.
            self.stone_clocks.remove(&slot.1);
            self.stop_deck_without_stones(&mut change);
            change = self.finish_equipment_change_since(change, &points_before, tables);
        }
        Some((item, change))
    }

    /// Whether the item is at work and stays with the character (original `isLocked`): an elixir that is switched on.
    pub fn is_locked(&self, item: &PlayerItem) -> bool {
        AutoRecoveryKind::ALL.into_iter().any(|kind| self.affects.find_kind(kind.affect_kind()).is_some_and(|affect| affect.item_id == item.id))
    }

    /// Gives the item at `slot` out of the hands of the character, worn ones too (original `RemoveFromCharacter`). A
    /// weapon under a weapon costume needs room for the costume, which comes off first; without room the character keeps
    /// both.
    pub fn hand_over_item(&mut self, slot: Slot, tables: &BootTables) -> (Option<PlayerItem>, ItemChange) {
        let mut change = ItemChange::default();
        let costume_slot = (WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_WEAPON));
        if slot == (WINDOW_EQUIPMENT, u16::from(equipment::WEAR_WEAPON)) && self.inventory.get(costume_slot).is_some() {
            change = self.take_off(costume_slot, None, Some(tables));
            if self.inventory.get(costume_slot).is_some() {
                return (None, change);
            }
        }
        let Some(item_id) = self.inventory.get(slot).map(|item| item.id) else { return (None, change) };
        let Some((mut item, removal)) = self.take_away_item(item_id, Some(tables)) else { return (None, change) };
        // It changes hands, it is not gone.
        change.append(ItemChange { destroys: Vec::new(), ..removal });
        mounts::forget_walking_beside(&mut item, slot);
        if tables.item(item.vnum).is_some_and(dragon_soul::is_stone) {
            item.sockets[dragon_soul::SOCKET_ACTIVE] = 0;
        }
        (Some(item), change)
    }

    /// Takes an item over that has its number already, onto a place that is known to be free.
    pub fn take_over_item(&mut self, mut item: PlayerItem, place: Slot, tables: &BootTables) -> ItemChange {
        ((item.window, item.pos), item.owner) = (place, self.player_id());
        let change = ItemChange { packets: vec![inventory::item_set_packet(&item, Some(tables)).to_wire_bytes()], saves: vec![item.clone()], ..ItemChange::default() };
        self.inventory.put(item);
        change
    }

    /// Changes the item with this id, wherever the character carries or wears it (the management). Returns the item
    /// before and after, and what the client has to learn.
    pub fn edit_item(&mut self, item_id: u32, edit: &ItemEdit, tables: &BootTables) -> Result<(PlayerItem, PlayerItem, ItemChange), ManagementFailure> {
        let before = self.inventory.slot_of_id(item_id).and_then(|slot| self.inventory.get(slot)).cloned().ok_or(ManagementFailure::ItemNotFound)?;
        let after = crate::management::edited_item(&before, edit, tables)?;
        let points_before = self.points_packet().to_wire_bytes();
        self.inventory.put(after.clone());
        let change = ItemChange { packets: vec![inventory::item_set_packet(&after, Some(tables)).to_wire_bytes()], saves: vec![after.clone()], ..ItemChange::default() };
        // Not only worn items count: the item of a pet that is out gives its bonuses from the inventory.
        let change = self.finish_equipment_change_since(change, &points_before, Some(tables));
        Ok((before, after, change))
    }

    /// Sets the size of the stack at a carried cell (a quest changes it); 0 removes the item.
    pub fn set_item_count(&mut self, cell: u16, count: u32, tables: Option<&BootTables>) -> ItemChange {
        let slot = (WINDOW_INVENTORY, cell);
        if count == 0 {
            return self.destroy_item(&inventory::client_cell(slot));
        }
        let Some(mut item) = self.inventory.take(slot) else { return ItemChange::default() };
        item.count = count;
        let packet = inventory::item_set_packet(&item, tables).to_wire_bytes();
        self.inventory.put(item.clone());
        ItemChange { packets: vec![packet], saves: vec![item], ..ItemChange::default() }
    }

    /// Original `DropGold`: `amount` leaves the purse (never more than the character has).
    pub fn take_gold_to_drop(&mut self, amount: u32) -> Option<Vec<u8>> {
        if amount == 0 || i64::from(amount) > i64::from(self.table.gold) || self.vitals.is_dead() {
            return None;
        }
        self.add_gold(-i64::from(amount));
        Some(self.points_packet().to_wire_bytes())
    }

    /// What this character brings to defending itself (original `ComputeBattlePoints`): level plus constitution
    /// over 1.25, plus the armor of the body, head, feet, shield, talisman, glove and belt (value 1 and twice the refine bonus).
    pub fn defender_profile(&self, tables: Option<&BootTables>) -> DefenderProfile {
        let armor = self.worn_gear(tables).armor;
        DefenderProfile {
            level: i32::from(self.table.level),
            dexterity: self.dexterity(),
            defense_grade: i32::from(self.table.level) + self.health() * 100 / 125 + armor + self.total_bonus(POINT_DEF_GRADE_BONUS as u8),
            damage_resist_percent: self.total_bonus(POINT_RESIST_NORMAL_DAMAGE as u8),
            dodge_percent: self.total_bonus(POINT_DODGE as u8),
            block_percent: self.total_bonus(POINT_BLOCK as u8),
            defense_bonus_percent: self.total_bonus(POINT_DEF_BONUS as u8),
            normal_hit_resist_percent: self.total_bonus(POINT_NORMAL_HIT_DEFEND_BONUS as u8),
            skill_resist_percent: self.total_bonus(POINT_SKILL_DEFEND_BONUS as u8),
            critical_resist_percent: self.total_bonus(POINT_RESIST_CRITICAL as u8),
            penetrate_resist_percent: self.total_bonus(POINT_RESIST_PENETRATE as u8),
            weapon_resists: WeaponResists {
                sword: self.total_bonus(POINT_RESIST_SWORD as u8),
                two_handed: self.total_bonus(POINT_RESIST_TWOHAND as u8),
                dagger: self.total_bonus(POINT_RESIST_DAGGER as u8),
                bell: self.total_bonus(POINT_RESIST_BELL as u8),
                fan: self.total_bonus(POINT_RESIST_FAN as u8),
                claw: self.total_bonus(POINT_RESIST_CLAW as u8),
                bow: self.total_bonus(POINT_RESIST_BOW as u8),
            },
            magic_resist_percent: self.total_bonus(POINT_RESIST_MAGIC as u8),
            // In the order of `combat::ELEMENT_*`.
            element_resists: ElementPercents([POINT_RESIST_ELEC, POINT_RESIST_FIRE, POINT_RESIST_ICE, POINT_RESIST_WIND, POINT_RESIST_EARTH, POINT_RESIST_DARK].map(|point| self.total_bonus(point as u8))),
            human_resist_percent: self.total_bonus(POINT_RESIST_HUMAN as u8),
            reflect_percent: self.total_bonus(POINT_REFLECT_MELEE as u8),
            is_stun_immune: self.total_bonus(POINT_IMMUNE_STUN as u8) != 0,
            is_slow_immune: self.total_bonus(POINT_IMMUNE_SLOW as u8) != 0,
            // Nothing stuns or poisons a player yet; and a player is neither a monster nor a stone.
            ..DefenderProfile::default()
        }
    }

    /// `GC_CHARACTER_POINT_CHANGE` for the hit points: tells the client the new value.
    pub fn hit_points_change_packet(&self, amount: i64, value: i64) -> Vec<u8> {
        crate::combat::hit_points_change_packet(self.vid, amount, value)
    }

    /// The class of this character; the saved `job` field holds the race.
    fn job(&self) -> CharacterJob {
        CharacterJob::from_race(self.table.job).unwrap_or(CharacterJob::Warrior)
    }

    fn level(&self) -> usize {
        usize::from(self.table.level)
    }

    /// Experience needed to leave the current level (original `GetNextExp`).
    fn next_experience(&self) -> u32 {
        EXPERIENCE_TABLE.get(self.level()).copied().unwrap_or(NEXT_EXPERIENCE_BEYOND_TABLE)
    }

    // The maxima follow the original `ComputePoints`: class base + saved random part + trained attribute is the bare
    // maximum (`GetRealPoint`). The percent bonuses, from elixirs and worn items together, count from that alone and
    // stop at a limit; the plain bonuses and the attributes given by gear and effects come on top of it
    // (`PointChange` of `POINT_MAX_HP` / `POINT_MAX_SP`).

    pub fn max_hit_points(&self) -> i64 {
        let points = self.job().initial_points();
        let per_health = i64::from(points.hit_points_per_health);
        let bare = i64::from(points.max_hit_points) + i64::from(self.table.random_hp) + i64::from(self.table.ht) * per_health;
        let from_percent = (bare * i64::from(self.total_bonus(POINT_MAX_HP_PCT as u8)) / 100).min(MAX_PERCENT_BONUS_HIT_POINTS);
        bare + from_percent + i64::from(self.total_bonus(POINT_HT as u8)) * per_health + i64::from(self.total_bonus(POINT_MAX_HP as u8))
    }

    fn max_spell_points(&self) -> i64 {
        let points = self.job().initial_points();
        let per_intelligence = i64::from(points.spell_points_per_intelligence);
        let bare = i64::from(points.max_spell_points) + i64::from(self.table.random_sp) + i64::from(self.table.iq) * per_intelligence;
        let from_percent = (bare * i64::from(self.total_bonus(POINT_MAX_SP_PCT as u8)) / 100).min(MAX_PERCENT_BONUS_SPELL_POINTS);
        bare + from_percent + i64::from(self.total_bonus(POINT_IQ as u8)) * per_intelligence + i64::from(self.total_bonus(POINT_MAX_SP as u8))
    }

    fn max_stamina(&self) -> i64 {
        let points = self.job().initial_points();
        i64::from(points.max_stamina) + i64::from(self.health()) * i64::from(points.stamina_per_health)
    }

    /// Original `MainCharacterPacket` (the variant without background music).
    pub fn main_character_packet(&self) -> MainCharacter {
        let (x, y, z) = self.position();
        MainCharacter {
            header: game_to_client::MAIN_CHARACTER,
            vid: self.vid,
            race_num: u32::from(self.table.job),
            name: self.table.name,
            lx: x,
            ly: y,
            lz: z,
            empire: self.empire,
            skill_group: self.table.skill_group,
        }
    }

    /// Original `PointsPacket`.
    pub fn points_packet(&self) -> Points {
        let mut points = Points { header: game_to_client::CHARACTER_POINTS, points: [0; 255] };
        points.points[POINT_LEVEL] = i64::from(self.table.level);
        points.points[POINT_EXP] = i64::from(self.table.exp);
        points.points[POINT_NEXT_EXP] = i64::from(self.next_experience());
        let vitals = self.vitals.snapshot();
        points.points[POINT_HP] = vitals.hit_points;
        points.points[POINT_MAX_HP] = vitals.max_hit_points;
        points.points[POINT_SP] = i64::from(self.table.sp);
        points.points[POINT_MAX_SP] = self.max_spell_points();
        points.points[POINT_GOLD] = i64::from(self.table.gold);
        points.points[POINT_CHEQUE] = i64::from(self.table.cheque);
        points.points[POINT_GEM] = i64::from(self.table.gem);
        points.points[POINT_STAMINA] = i64::from(self.table.stamina);
        points.points[POINT_MAX_STAMINA] = self.max_stamina();
        points.points[POINT_ST] = i64::from(self.strength());
        points.points[POINT_HT] = i64::from(self.health());
        points.points[POINT_DX] = i64::from(self.dexterity());
        points.points[POINT_IQ] = i64::from(self.intelligence());
        points.points[POINT_MOV_SPEED] = self.speed_point(POINT_MOV_SPEED);
        points.points[POINT_ATT_SPEED] = self.speed_point(POINT_ATT_SPEED);
        points.points[POINT_CASTING_SPEED] = self.speed_point(POINT_CASTING_SPEED);
        points.points[POINT_LEVEL_STEP] = i64::from(self.table.level_step);
        points.points[POINT_STAT] = i64::from(self.table.stat_point);
        points.points[POINT_SKILL] = i64::from(self.table.skill_point);
        points.points[POINT_SUB_SKILL] = i64::from(self.table.sub_skill_point);
        points.points[POINT_PLAYTIME] = i64::from(self.table.playtime);
        // The numbers of the character window: attack, defense, magic, weapon damage and the bonus points.
        for point in [POINT_ATT_GRADE, POINT_DEF_GRADE, POINT_CLIENT_DEF_GRADE, POINT_MAGIC_ATT_GRADE, POINT_MAGIC_DEF_GRADE, POINT_WEAPON_MIN, POINT_WEAPON_MAX].into_iter().chain(BONUS_ONLY_POINTS).chain(ITEM_FIGHT_POINTS).chain(ITEM_HELD_POINTS).chain(MAXIMUM_PERCENT_POINTS).chain(MOUNT_POINTS) {
            points.points[point] = self.point_value(point);
        }
        points
    }

    /// Original `SkillLevelPacket`.
    pub fn skill_level_packet(&self) -> SkillLevel {
        SkillLevel { header: game_to_client::SKILL_LEVEL, skills: self.table.skills.clone() }
    }

    /// The effects shown on the character (original `m_afAffectFlag`): game masters above the lowest wizard
    /// level carry a mark.
    /// What the running effects change in the look of the character: the effect flags and the two speeds that
    /// the others see. Compared before and after an action, it tells whether the look has to be sent again.
    pub fn effect_look(&self) -> ([u32; 2], i64, i64) {
        (self.affect_flags(), self.speed_point(POINT_MOV_SPEED), self.speed_point(POINT_ATT_SPEED))
    }

    pub fn affect_flags(&self) -> [u32; 2] {
        let mark = if self.gm_level > GmLevel::LOW_WIZARD { AFFECT_GAME_MASTER_MARK } else { 0 };
        // A character that just stood up looks half invisible until its protection is over.
        let reviving = if self.vitals.is_protected() { AFFECT_REVIVE_INVISIBLE } else { 0 };
        let [low, high] = self.affects.flag_bits();
        [mark | reviving | low, high]
    }

    /// Whether monsters that look for somebody to attack miss this character: it is camouflaged or invisible. (The
    /// protection after a revival hides it too; the world knows that one from the vitals.)
    pub fn is_hidden_from_monsters(&self) -> bool {
        self.affects.flag_bits()[0] & AFFECTS_HIDING_FROM_MONSTERS != 0
    }

    /// The character attacks, which ends its camouflage (original `OnMove(true)`). Returns the packets for the owner;
    /// `None` when it was not camouflaged.
    pub fn end_camouflage(&mut self) -> Option<Vec<Vec<u8>>> {
        self.has_affect(SKILL_EUNHYUNG).then(|| self.remove_affects_of(SKILL_EUNHYUNG))
    }

    /// Who may attack the character: game masters and newcomers are protected.
    fn pk_mode(&self) -> u8 {
        if self.gm_level > GmLevel::LOW_WIZARD || self.table.level < PK_PROTECT_LEVEL { PK_MODE_PROTECT } else { 0 }
    }

    /// Original `EncodeInsertPacket`, first half: the character appears in the world.
    pub fn character_add_packet(&self) -> CharacterAdd {
        let (x, y, z) = self.position();
        CharacterAdd {
            header: game_to_client::CHARACTER_ADD,
            vid: self.vid,
            angle: f32::from(self.facing_degrees()),
            x,
            y,
            z,
            kind: CHARACTER_TYPE_PLAYER,
            race_num: u32::from(self.table.job),
            moving_speed: DEFAULT_SPEED as u8,
            attack_speed: DEFAULT_SPEED as u8,
            affect_flag: self.affect_flags(),
            state_flag: self.state_flag(),
        }
    }

    /// What another client needs to show this character: it appears, with its name and look, and is updated.
    pub fn appearance_packets(&self) -> Vec<u8> {
        let mut bytes = self.character_add_packet().to_wire_bytes();
        bytes.extend(self.additional_info_packet().to_wire_bytes());
        bytes.extend(self.update_packet().to_wire_bytes());
        bytes
    }

    /// Original `EncodeInsertPacket`, second half: name, look and level of a player.
    pub fn additional_info_packet(&self) -> CharacterAdditionalInfo {
        CharacterAdditionalInfo {
            header: game_to_client::CHAR_ADDITIONAL_INFO,
            vid: self.vid,
            name: self.table.name,
            part: self.table.parts,
            empire: self.empire,
            level: u32::from(self.table.level),
            alignment: self.table.alignment.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
            pk_mode: self.pk_mode(),
            mount_vnum: self.shown_mount_vnum(),
            ..CharacterAdditionalInfo::default()
        }
    }

    /// Original `UpdatePacket`.
    pub fn update_packet(&self) -> CharacterUpdate {
        CharacterUpdate {
            header: game_to_client::CHARACTER_UPDATE,
            vid: self.vid,
            part: self.table.parts,
            moving_speed: self.speed_point(POINT_MOV_SPEED).clamp(0, i64::from(u8::MAX)) as u8,
            attack_speed: self.speed_point(POINT_ATT_SPEED).clamp(0, i64::from(u8::MAX)) as u8,
            alignment: self.table.alignment.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
            affect_flag: self.affect_flags(),
            pk_mode: self.pk_mode(),
            mount_vnum: self.shown_mount_vnum(),
            state_flag: self.state_flag(),
            ..CharacterUpdate::default()
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/player_character.rs"]
mod tests;
