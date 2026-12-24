//! Item attributes ("bonuses", efsun): the random bonuses a weapon or an armor carries in its first five attribute
//! slots, and the scrolls that change or add them (original `item_attribute.cpp`: `GetAttributeSetIndex`,
//! `HasAttr`, `PutAttribute`, `PutAttributeWithLevel`, `AddAttr`, `ChangeAttribute`, `AddAttribute`,
//! `AlterToMagicItem`; `item_addon.cpp`: `ApplyAddonTo`; `char_item.cpp` `UseItemEx`: `USE_CHANGE_ATTRIBUTE`,
//! `USE_CHANGE_ATTRIBUTE2`, `USE_ADD_ATTRIBUTE`, `USE_ADD_ATTRIBUTE2`).
//!
//! Which bonuses an item can get comes from the `item_attr` table (boot packet): every row is one bonus (an apply
//! type), with its weight in the draw (`prob`), its value per level (1 to 5) and, per kind of item (attribute set:
//! weapon, body armor, bracelet, ...), the highest level it reaches there (0: never on that kind). An item never
//! carries the same apply twice, counting the applies of its own table row.
//!
//! The rules here are pure: the caller hands in the tables and the random generator and gets the new attributes
//! (or the line that says why not) back. The two rare slots (6 and 7) are not touched.

use std::collections::BTreeMap;

use hyunasf_protocol::generated::constants::{
    APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS, ARMOR_BODY, ARMOR_EAR, ARMOR_FOOTS, ARMOR_GLOVE, ARMOR_HEAD, ARMOR_NECK, ARMOR_PENDANT, ARMOR_SHIELD, ARMOR_WRIST,
    ATTRIBUTE_SET_BODY, ATTRIBUTE_SET_EAR, ATTRIBUTE_SET_FOOTS, ATTRIBUTE_SET_GLOVE, ATTRIBUTE_SET_HEAD, ATTRIBUTE_SET_NECK, ATTRIBUTE_SET_PENDANT, ATTRIBUTE_SET_SHIELD,
    ATTRIBUTE_SET_WEAPON, ATTRIBUTE_SET_WRIST, ITEM_ARMOR, ITEM_ATTRIBUTE_MAX_LEVEL, ITEM_ATTRIBUTE_NORM_NUM, ITEM_COSTUME, ITEM_DS, ITEM_USE, ITEM_WEAPON, LIMIT_LEVEL, MAX_APPLY_NUM,
    USE_ADD_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_CHANGE_ATTRIBUTE, USE_CHANGE_ATTRIBUTE2, WEAPON_ARROW, WEAPON_QUIVER,
};
use hyunasf_protocol::generated::tables::{ItemAttrTable, ItemTable, PlayerItem, PlayerItemAttribute};

/// The normal attribute slots (original `MAX_NORM_ATTR_NUM`); the rare ones after them are not drawn here.
pub const NORMAL_ATTRIBUTE_SLOTS: usize = ITEM_ATTRIBUTE_NORM_NUM as usize;
/// Levels of a bonus (original `ITEM_ATTRIBUTE_MAX_LEVEL`).
const ATTRIBUTE_LEVELS: usize = ITEM_ATTRIBUTE_MAX_LEVEL as usize;

/// How likely each level (1 to 5) is, in percent, for one drawn bonus.
pub type LevelPercents = [u32; ATTRIBUTE_LEVELS];

/// Levels of the bonuses a change scroll draws (original `tmpChangeProb` in `ChangeAttribute`).
pub const CHANGE_LEVEL_PERCENTS: LevelPercents = [0, 10, 40, 35, 15];
/// Levels for the "green" change scroll (original `USE_CHANGE_ATTRIBUTE2` table). They add up to 73: in 27 of a
/// hundred draws no level is picked and the bonus is not put (original `PutAttribute` falls through to level 6).
pub const CHANGE_LEVEL_PERCENTS_SCROLL2: LevelPercents = [0, 0, 30, 40, 3];
/// Levels for the change scroll 76014 (original vnum check in `UseItemEx`).
pub const CHANGE_LEVEL_PERCENTS_76014: LevelPercents = [0, 10, 50, 39, 1];
/// Levels of the bonus an add scroll puts (original `aiItemAddAttributePercent` in `AddAttribute`).
pub const ADD_LEVEL_PERCENTS: LevelPercents = [40, 50, 10, 0, 0];
/// Levels of the first bonus of a new magic item (original `aiItemMagicAttributePercentHigh`).
pub const MAGIC_LEVEL_PERCENTS_HIGH: LevelPercents = [30, 40, 20, 8, 2];
/// Levels of the second and third bonus of a new magic item (original `aiItemMagicAttributePercentLow`).
pub const MAGIC_LEVEL_PERCENTS_LOW: LevelPercents = [50, 40, 10, 0, 0];

/// Out of a hundred, how often an add scroll works on an item with 0, 1, 2, 3, 4 bonuses (original
/// `aiItemAttributeAddPercent`).
pub const ADD_SUCCESS_PERCENTS: [u32; NORMAL_ATTRIBUTE_SLOTS] = [100, 80, 60, 50, 30];
/// The normal add scroll stops at this many bonuses; the fifth needs the blessing marble (`USE_ADD_ATTRIBUTE2`).
const ADD_SCROLL_LIMIT: usize = 4;

/// The change scroll that only works on the dragon soul stones (original `ENABLE_DRAGON_SOUL_CHANGE_BONUS_WORLDARD`).
pub const DRAGON_SOUL_CHANGE_SCROLL_VNUM: u32 = 71097;
/// The change scroll with its own level table (original vnum check).
pub const CHANGE_SCROLL_76014_VNUM: u32 = 76014;
/// Change scrolls for beginners: only weapons and body armors up to level 40 (original vnum checks).
pub const BEGINNER_CHANGE_SCROLL_VNUMS: [u32; 2] = [71151, 76023];
/// Add scrolls for beginners, same rule.
pub const BEGINNER_ADD_SCROLL_VNUMS: [u32; 2] = [71152, 76024];
/// The highest level limit an item may have for a beginner scroll.
const BEGINNER_SCROLL_HIGHEST_LEVEL_LIMIT: i32 = 40;

/// "You cannot change the bonuses of this item."
pub const NOT_FOR_THIS_ITEM_LINE: &str = "[LS;396]";
/// "There is no bonus you could change."
pub const NO_BONUS_LINE: &str = "[LS;397]";
/// "You changed the bonuses."
pub const CHANGED_LINE: &str = "[LS;399]";
/// "The bonus was added."
pub const ADDED_LINE: &str = "[LS;400]";
/// "The bonus was not added."
pub const NOT_ADDED_LINE: &str = "[LS;401]";
/// "Use the blessing marble to add another bonus to this item."
pub const USE_BLESSING_MARBLE_LINE: &str = "[LS;402]";
/// "The highest number of bonuses is reached."
pub const FULL_LINE: &str = "[LS;404]";
/// "The blessing marble is for items that already have 4 bonuses."
pub const MARBLE_NEEDS_FOUR_LINE: &str = "[LS;405]";
/// What a beginner scroll says on an item it is not for. The original's lines are broken Korean texts without a
/// translation (`LC_TEXT`); the nearest numbered line is used instead (assumption, as for the refine).
pub const BEGINNER_SCROLL_REFUSED_LINE: &str = NOT_FOR_THIS_ITEM_LINE;

/// The `item_attr` rows by apply type (original `g_map_itemAttr`). Rows with an apply type outside the table are
/// left out, a later row for the same apply replaces an earlier one (original boot loop).
#[derive(Debug, Default, Clone)]
pub struct AttributeTable {
    by_apply: BTreeMap<u32, ItemAttrTable>,
}

impl AttributeTable {
    pub fn new(rows: impl IntoIterator<Item = ItemAttrTable>) -> Self {
        let by_apply = rows.into_iter().filter(|row| row.apply_index < MAX_APPLY_NUM).map(|row| (row.apply_index, row)).collect();
        Self { by_apply }
    }

    pub fn row(&self, apply: u32) -> Option<&ItemAttrTable> {
        self.by_apply.get(&apply)
    }

    pub fn len(&self) -> usize {
        self.by_apply.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_apply.is_empty()
    }
}

/// Original `GetAttributeSetIndex`: the kind of item for the `item_attr` table, or `None` for an item that takes no
/// bonuses (arrows, quivers, costumes, everything that is neither weapon nor armor). Costumes are out because the
/// original's costume case is commented out.
pub fn attribute_set(proto: &ItemTable) -> Option<usize> {
    let sub_type = u32::from(proto.sub_type);
    let set = match u32::from(proto.kind) {
        ITEM_WEAPON if sub_type == WEAPON_ARROW || sub_type == WEAPON_QUIVER => return None,
        ITEM_WEAPON => ATTRIBUTE_SET_WEAPON,
        ITEM_ARMOR => match sub_type {
            ARMOR_BODY => ATTRIBUTE_SET_BODY,
            ARMOR_WRIST => ATTRIBUTE_SET_WRIST,
            ARMOR_FOOTS => ATTRIBUTE_SET_FOOTS,
            ARMOR_NECK => ATTRIBUTE_SET_NECK,
            ARMOR_HEAD => ATTRIBUTE_SET_HEAD,
            ARMOR_SHIELD => ATTRIBUTE_SET_SHIELD,
            ARMOR_EAR => ATTRIBUTE_SET_EAR,
            ARMOR_PENDANT => ATTRIBUTE_SET_PENDANT,
            ARMOR_GLOVE => ATTRIBUTE_SET_GLOVE,
            _ => return None,
        },
        _ => return None,
    };
    Some(set as usize)
}

/// Original `GetAttributeCount`: the normal bonuses up to the first empty slot.
pub fn attribute_count(attributes: &[PlayerItemAttribute]) -> usize {
    attributes.iter().take(NORMAL_ATTRIBUTE_SLOTS).take_while(|attribute| attribute.kind != 0).count()
}

/// Original `HasAttr`: the item's table row or one of its normal bonuses already has this apply.
fn has_apply(attributes: &[PlayerItemAttribute], proto: &ItemTable, apply: u32) -> bool {
    proto.applies.iter().any(|item_apply| u32::from(item_apply.kind) == apply) || attributes.iter().take(NORMAL_ATTRIBUTE_SLOTS).any(|attribute| u32::from(attribute.kind) == apply)
}

/// Original `AddAttribute(bApply, sValue)`: a bonus with a known value goes into the next empty slot, unless the item
/// has that apply already or the value is 0.
fn add_attribute_value(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, apply: u32, value: i16) {
    let index = attribute_count(attributes);
    if has_apply(attributes, proto, apply) || index >= NORMAL_ATTRIBUTE_SLOTS || value == 0 {
        return;
    }
    attributes[index] = PlayerItemAttribute { kind: apply as u8, value };
}

/// Original `PutAttribute`: draws a level from `level_percents`, then a bonus for it.
fn put_attribute(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, level_percents: &LevelPercents, random: &mut fastrand::Rng) {
    let mut draw = random.u32(1..=100);
    let mut level = ATTRIBUTE_LEVELS + 1;
    for (index, percent) in level_percents.iter().enumerate() {
        if draw <= *percent {
            level = index + 1;
            break;
        }
        draw -= percent;
    }
    put_attribute_with_level(attributes, proto, table, level, random);
}

/// Original `PutAttributeWithLevel`: draws one bonus the item does not have yet, weighted by `prob`, among those its
/// kind can get, and puts it at `level` (or at the highest level the bonus reaches on that kind). A level past the
/// fifth puts nothing.
fn put_attribute_with_level(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, level: usize, random: &mut fastrand::Rng) {
    let Some(set) = attribute_set(proto) else { return };
    if level > ATTRIBUTE_LEVELS {
        return;
    }
    let available: Vec<&ItemAttrTable> = table.by_apply.values().filter(|row| row.max_level_by_set[set] != 0 && !has_apply(attributes, proto, row.apply_index)).collect();
    let total: u32 = available.iter().map(|row| row.prob).sum();
    if total == 0 {
        tracing::warn!(set, level, "no item attribute is left to put");
        return;
    }
    let mut draw = random.u32(1..=total);
    let Some(row) = available.into_iter().find(|row| {
        if draw <= row.prob {
            return true;
        }
        draw -= row.prob;
        false
    }) else {
        return;
    };
    let level = level.min(usize::from(row.max_level_by_set[set]));
    add_attribute_at_level(attributes, proto, row, level);
}

/// Original `AddAttr`: the bonus at its level's value (level 1 to 5) in the next empty slot.
fn add_attribute_at_level(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, row: &ItemAttrTable, level: usize) {
    if level == 0 {
        return;
    }
    let value = row.values[(level - 1).min(ATTRIBUTE_LEVELS - 1)];
    add_attribute_value(attributes, proto, row.apply_index, value as i16);
}

/// Original `ChangeAttribute`: the normal bonuses are drawn anew, as many as there were. An item with an addon type
/// gets its two damage bonuses first; they count, so such an item may end up with more bonuses than before
/// (original). An item without bonuses stays without.
pub fn change_attributes(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, level_percents: &LevelPercents, random: &mut fastrand::Rng) {
    let count = attribute_count(attributes);
    clear_attributes(attributes);
    if count == 0 {
        return;
    }
    if proto.addon_type != 0 {
        apply_addon(attributes, proto, random);
    }
    for _ in attribute_count(attributes)..count {
        put_attribute(attributes, proto, table, level_percents, random);
    }
}

/// Original `AddAttribute()`: one more bonus, if a slot is free.
pub fn add_random_attribute(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) {
    if attribute_count(attributes) < NORMAL_ATTRIBUTE_SLOTS {
        put_attribute(attributes, proto, table, &ADD_LEVEL_PERCENTS, random);
    }
}

/// Original `ClearAttribute`: the normal slots are emptied, the rare ones stay.
fn clear_attributes(attributes: &mut [PlayerItemAttribute]) {
    for attribute in attributes.iter_mut().take(NORMAL_ATTRIBUTE_SLOTS) {
        *attribute = PlayerItemAttribute::default();
    }
}

/// Original `CItemAddonManager::ApplyAddonTo`: the average damage and skill damage bonuses of an item with an addon
/// type, drawn together (a high skill bonus comes with a low average damage bonus). The original first removed
/// those two applies through a `RemoveAttributeType` that called itself with the slot number as the apply type
/// (it removed nothing useful); here the bonuses are always added to cleared slots, so nothing has to go.
pub fn apply_addon(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, random: &mut fastrand::Rng) {
    let skill_bonus = ((gaussian(random, 0.0, 5.0) + 0.5) as i32).clamp(-30, 30);
    let normal_hit_bonus = if skill_bonus.abs() <= 20 {
        -2 * skill_bonus + (random.i32(-8..=8) + random.i32(-8..=8)).abs() + random.i32(1..=4)
    } else {
        -2 * skill_bonus + random.i32(1..=5)
    };
    add_attribute_value(attributes, proto, APPLY_NORMAL_HIT_DAMAGE_BONUS, normal_hit_bonus as i16);
    add_attribute_value(attributes, proto, APPLY_SKILL_DAMAGE_BONUS, skill_bonus as i16);
}

/// Original `AlterToMagicItem`: the bonuses of a new magic item: one for sure, a second and a third by chance (a
/// weapon is likelier to get them than an armor).
pub fn alter_to_magic_item(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) {
    if attribute_set(proto).is_none() {
        return;
    }
    let (second_percent, third_percent) = match (u32::from(proto.kind), u32::from(proto.sub_type)) {
        (ITEM_WEAPON, _) => (20, 5),
        // The original also lists costumes here, but they have no attribute set and never get this far.
        (ITEM_ARMOR, ARMOR_BODY) => (10, 2),
        (ITEM_ARMOR, _) => (10, 1),
        _ => return,
    };
    put_attribute(attributes, proto, table, &MAGIC_LEVEL_PERCENTS_HIGH, random);
    if random.u32(1..=100) <= second_percent {
        put_attribute(attributes, proto, table, &MAGIC_LEVEL_PERCENTS_LOW, random);
    }
    if random.u32(1..=100) <= third_percent {
        put_attribute(attributes, proto, table, &MAGIC_LEVEL_PERCENTS_LOW, random);
    }
}

/// How a brand-new item gets its bonuses (original `ITEM_MANAGER::CreateItem`: `bTryMagic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewItemBonuses {
    /// Only the damage bonuses of an item with an addon type (shops, quests, gifts, `AutoGiveItem`).
    Addon,
    /// Those, and by the item's own chance (`alter_to_magic_item_pct`) the bonuses of a magic item (monster drops,
    /// the game master's `/item`).
    AddonAndMagic,
}

/// Original `CreateItem` for an item that did not exist before: the addon bonuses of its kind, then perhaps the
/// bonuses of a magic item.
pub fn bless_new_item(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, bonuses: NewItemBonuses, random: &mut fastrand::Rng) {
    if proto.addon_type != 0 {
        apply_addon(attributes, proto, random);
    }
    if bonuses == NewItemBonuses::AddonAndMagic && random.u32(1..=100) <= u32::from(proto.alter_to_magic_item_pct) {
        alter_to_magic_item(attributes, proto, table, random);
    }
}

/// Original `CreateItem` for an item that is loaded: one whose kind is always magic (`alter_to_magic_item_pct` of
/// 100) but that has no bonuses gets them now. Returns whether it changed.
pub fn complete_always_magic_item(attributes: &mut [PlayerItemAttribute], proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> bool {
    if proto.alter_to_magic_item_pct != ALWAYS_MAGIC_PERCENT || attribute_count(attributes) != 0 || attribute_set(proto).is_none() {
        return false;
    }
    alter_to_magic_item(attributes, proto, table, random);
    attribute_count(attributes) != 0
}

/// The magic chance of kinds of items that always have bonuses.
const ALWAYS_MAGIC_PERCENT: u8 = 100;

/// A normally distributed number (original `gauss_random`, Marsaglia's polar method; the original kept the second
/// value of each pair for the next call, which only saves work).
fn gaussian(random: &mut fastrand::Rng, mean: f32, deviation: f32) -> f32 {
    loop {
        let (first, second) = (random.f64() * 2.0 - 1.0, random.f64() * 2.0 - 1.0);
        let squared = first * first + second * second;
        if squared >= 1.0 || squared.abs() < f64::from(f32::EPSILON) {
            continue;
        }
        let multiplier = (-2.0 * squared.ln() / squared).sqrt();
        return (first * multiplier) as f32 * deviation + mean;
    }
}

/// The bonus scrolls (`ITEM_USE` with one of these sub types).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeScroll {
    /// `USE_CHANGE_ATTRIBUTE`: all bonuses drawn anew.
    Change,
    /// `USE_CHANGE_ATTRIBUTE2`: the same with its own level table first (see [`change_with_scroll`]).
    ChangeWithLevels,
    /// `USE_ADD_ATTRIBUTE`: one more bonus, up to four.
    Add,
    /// `USE_ADD_ATTRIBUTE2` (blessing marble): the fifth bonus.
    AddFifth,
}

/// Which bonus scroll an item is, if any.
pub fn attribute_scroll(proto: &ItemTable) -> Option<AttributeScroll> {
    if u32::from(proto.kind) != ITEM_USE {
        return None;
    }
    match u32::from(proto.sub_type) {
        USE_CHANGE_ATTRIBUTE => Some(AttributeScroll::Change),
        USE_CHANGE_ATTRIBUTE2 => Some(AttributeScroll::ChangeWithLevels),
        USE_ADD_ATTRIBUTE => Some(AttributeScroll::Add),
        USE_ADD_ATTRIBUTE2 => Some(AttributeScroll::AddFifth),
        _ => None,
    }
}

/// What a bonus scroll did to an item.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollOutcome {
    /// The line for the chat window.
    pub line: &'static str,
    /// The item's attributes afterwards (unchanged when an add scroll failed).
    pub attributes: [PlayerItemAttribute; 7],
    /// One scroll is used up.
    pub used_up: bool,
}

/// What a scroll that does nothing says: `None` says nothing (the original returns without a line), the scroll
/// stays either way.
pub type ScrollRefusal = Option<&'static str>;

/// Original `UseItemEx` for a bonus scroll put on `target` (which must not be worn: the caller refuses worn items
/// without a word, as the original does). The waiting time between two changes (`CHANGE_ATTR_TIME_LIMIT`) is not
/// ported: the configuration turns it off.
pub fn use_scroll(scroll: AttributeScroll, scroll_vnum: u32, target: &PlayerItem, target_proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> Result<ScrollOutcome, ScrollRefusal> {
    if u32::from(target_proto.kind) == ITEM_COSTUME {
        return Err(Some(NOT_FOR_THIS_ITEM_LINE));
    }
    match scroll {
        AttributeScroll::Change | AttributeScroll::ChangeWithLevels => change_with_scroll(scroll, scroll_vnum, target, target_proto, table, random),
        AttributeScroll::Add => add_with_scroll(scroll_vnum, target, target_proto, table, random),
        AttributeScroll::AddFifth => add_fifth_with_scroll(target, target_proto, table, random),
    }
}

/// The change scrolls. With the dragon soul build option on (as in the original's configuration) every change ends
/// with a plain [`change_attributes`]; the `USE_CHANGE_ATTRIBUTE2` and 76014 tables are drawn before it, so their
/// only lasting effect is that a bonus the first draw lost (the `USE_CHANGE_ATTRIBUTE2` table adds up to 73) stays
/// lost, and an addon item may gain one. Kept as in the original (see `legacy-findings.md`).
fn change_with_scroll(scroll: AttributeScroll, scroll_vnum: u32, target: &PlayerItem, target_proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> Result<ScrollOutcome, ScrollRefusal> {
    // The dragon soul change scroll is for dragon soul stones only, and those take no other scroll. The scroll on a stone
    // is handled before this (`PlayerCharacter::use_alchemy_item`), so here it always lies on something else. The
    // original's line is a plain Spanish text, the numbered refusal is used instead.
    if (u32::from(target_proto.kind) == ITEM_DS) != (scroll_vnum == DRAGON_SOUL_CHANGE_SCROLL_VNUM) {
        return Err(Some(NOT_FOR_THIS_ITEM_LINE));
    }
    if attribute_set(target_proto).is_none() {
        return Err(Some(NOT_FOR_THIS_ITEM_LINE));
    }
    if attribute_count(&target.attr) == 0 {
        return Err(Some(NO_BONUS_LINE));
    }
    let mut attributes = target.attr.clone();
    if scroll == AttributeScroll::ChangeWithLevels {
        change_attributes(&mut attributes, target_proto, table, &CHANGE_LEVEL_PERCENTS_SCROLL2, random);
    } else if scroll_vnum == CHANGE_SCROLL_76014_VNUM {
        change_attributes(&mut attributes, target_proto, table, &CHANGE_LEVEL_PERCENTS_76014, random);
    } else if BEGINNER_CHANGE_SCROLL_VNUMS.contains(&scroll_vnum) && !beginner_scroll_fits(target_proto) {
        return Err(Some(BEGINNER_SCROLL_REFUSED_LINE));
    }
    change_attributes(&mut attributes, target_proto, table, &CHANGE_LEVEL_PERCENTS, random);
    Ok(ScrollOutcome { line: CHANGED_LINE, attributes, used_up: true })
}

/// `USE_ADD_ATTRIBUTE`: works by chance (fewer bonuses, better chance), the scroll is used up either way.
fn add_with_scroll(scroll_vnum: u32, target: &PlayerItem, target_proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> Result<ScrollOutcome, ScrollRefusal> {
    if attribute_set(target_proto).is_none() {
        return Err(Some(NOT_FOR_THIS_ITEM_LINE));
    }
    let count = attribute_count(&target.attr);
    if count >= ADD_SCROLL_LIMIT {
        return Err(Some(USE_BLESSING_MARBLE_LINE));
    }
    if BEGINNER_ADD_SCROLL_VNUMS.contains(&scroll_vnum) && !beginner_scroll_fits(target_proto) {
        return Err(Some(BEGINNER_SCROLL_REFUSED_LINE));
    }
    Ok(roll_one_more(count, target, target_proto, table, random))
}

/// `USE_ADD_ATTRIBUTE2` (blessing marble): only on an item with exactly four bonuses.
fn add_fifth_with_scroll(target: &PlayerItem, target_proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> Result<ScrollOutcome, ScrollRefusal> {
    if attribute_set(target_proto).is_none() {
        return Err(Some(NOT_FOR_THIS_ITEM_LINE));
    }
    match attribute_count(&target.attr) {
        count if count == ADD_SCROLL_LIMIT => Ok(roll_one_more(count, target, target_proto, table, random)),
        count if count < ADD_SCROLL_LIMIT => Err(Some(MARBLE_NEEDS_FOUR_LINE)),
        _ => Err(Some(FULL_LINE)),
    }
}

/// The add roll both add scrolls share. When it works but no bonus is left to draw, the item stays as it is and the
/// line still says it worked (original).
fn roll_one_more(count: usize, target: &PlayerItem, target_proto: &ItemTable, table: &AttributeTable, random: &mut fastrand::Rng) -> ScrollOutcome {
    let mut attributes = target.attr.clone();
    let line = if random.u32(1..=100) <= ADD_SUCCESS_PERCENTS[count] {
        add_random_attribute(&mut attributes, target_proto, table, random);
        ADDED_LINE
    } else {
        NOT_ADDED_LINE
    };
    ScrollOutcome { line, attributes, used_up: true }
}

/// The beginner scrolls work on weapons and body armors whose level limit is at most 40.
fn beginner_scroll_fits(proto: &ItemTable) -> bool {
    let weapon_or_body = u32::from(proto.kind) == ITEM_WEAPON || (u32::from(proto.kind) == ITEM_ARMOR && u32::from(proto.sub_type) == ARMOR_BODY);
    weapon_or_body && !proto.limits.iter().any(|limit| u32::from(limit.kind) == LIMIT_LEVEL && limit.value > BEGINNER_SCROLL_HIGHEST_LEVEL_LIMIT)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/item_attributes.rs"]
mod tests;
