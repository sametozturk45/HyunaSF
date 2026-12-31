//! Rules for wearing items (original `CHARACTER::EquipItem`, `CanEquipNow`, `CItem::FindEquipCell`,
//! `CItem::CanUsedBy`, `FN_check_item_sex`): which cell an item goes to and whether a character may wear it.

use hyunasf_protocol::generated::constants::{
    APPLY_ATTBONUS_ANIMAL, APPLY_ATTBONUS_DESERT, APPLY_ATTBONUS_DEVIL, APPLY_ATTBONUS_HUMAN, APPLY_ATTBONUS_INSECT, APPLY_ATTBONUS_MILGYO, APPLY_ATTBONUS_MONSTER, APPLY_ATTBONUS_ORC, APPLY_ATTBONUS_UNDEAD, APPLY_MALL_ATTBONUS, APPLY_MALL_DEFBONUS,
    APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_NORMAL_HIT_DEFEND_BONUS, APPLY_PENETRATE_PCT, APPLY_SKILL_DAMAGE_BONUS, APPLY_SKILL_DEFEND_BONUS,
    APPLY_ATT_GRADE_BONUS, APPLY_ATT_SPEED, APPLY_BLOCK, APPLY_BOW_DISTANCE, APPLY_CAST_SPEED, APPLY_CON, APPLY_CRITICAL_PCT, APPLY_DEF_GRADE_BONUS, APPLY_DEX, APPLY_DODGE, APPLY_HP_REGEN, APPLY_INT, APPLY_KILL_HP_RECOVER, APPLY_KILL_SP_RECOVER,
    APPLY_STUN_PCT, APPLY_SLOW_PCT, APPLY_BLEEDING_PCT, APPLY_POISON_REDUCE, APPLY_BLEEDING_REDUCE, APPLY_IMMUNE_SLOW, APPLY_STEAL_HP, APPLY_STEAL_SP, APPLY_MANA_BURN_PCT, APPLY_RESIST_SWORD, APPLY_RESIST_TWOHAND, APPLY_RESIST_DAGGER, APPLY_RESIST_BELL, APPLY_RESIST_FAN, APPLY_RESIST_FIRE, APPLY_RESIST_ELEC, APPLY_RESIST_MAGIC, APPLY_RESIST_WIND, APPLY_RESIST_ICE,
    APPLY_RESIST_EARTH, APPLY_RESIST_DARK, APPLY_RESIST_CLAW, APPLY_RESIST_MAGIC_REDUCTION, APPLY_RESIST_HUMAN, APPLY_ITEM_DROP_BONUS, APPLY_IMMUNE_STUN, APPLY_ENCHANT_ELECT, APPLY_ENCHANT_FIRE, APPLY_ENCHANT_ICE, APPLY_ENCHANT_WIND, APPLY_ENCHANT_EARTH, APPLY_ENCHANT_DARK, APPLY_ANTI_CRITICAL_PCT, APPLY_ANTI_PENETRATE_PCT, APPLY_MAGIC_ATTBONUS_PER, APPLY_MELEE_MAGIC_ATTBONUS_PER,
    APPLY_MAGIC_ATT_GRADE, APPLY_MAGIC_DEF_GRADE, APPLY_MALL_EXPBONUS, APPLY_MAX_HP, APPLY_MAX_HP_PCT, APPLY_MAX_SP, APPLY_MAX_SP_PCT, APPLY_MOUNT, APPLY_MOV_SPEED, APPLY_POISON_PCT, APPLY_REFLECT_MELEE, APPLY_RESIST_BOW, APPLY_SP_REGEN, APPLY_STR, ITEM_STONES_MAX_NUM,
    ITEM_ANTIFLAG_ASSASSIN, ITEM_ANTIFLAG_FEMALE, ITEM_ANTIFLAG_MALE, ITEM_ANTIFLAG_SHAMAN, ITEM_ANTIFLAG_SURA, ITEM_ANTIFLAG_WARRIOR, ITEM_ANTIFLAG_WOLFMAN,
    COSTUME_ACCE, COSTUME_BODY, COSTUME_HAIR, COSTUME_MOUNT, COSTUME_WEAPON, ITEM_ARMOR, ITEM_COSTUME, ITEM_UNIQUE, ITEM_WEAPON, LIMIT_CON, LIMIT_DEX, LIMIT_INT, LIMIT_LEVEL, LIMIT_REAL_TIME, LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_STR, WEARABLE_ARROW, WEARABLE_BODY, WEARABLE_EAR, WEARABLE_FOOTS, WEARABLE_HEAD,
    WEARABLE_NECK, WEARABLE_SHIELD, WEARABLE_UNIQUE, WEARABLE_WEAPON, WEARABLE_WRIST,
};
use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_HIT_PCT, APPLY_SUNGMA_HP, APPLY_SUNGMA_IMMUNE, APPLY_SUNGMA_MOVE, APPLY_SUNGMA_STR};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};

use crate::boot_tables::BootTables;
use crate::item_apply_random;
use crate::job::CharacterJob;
use crate::{accessory_sockets, stone_setting};

/// Cells of the worn items (original `EWearPositions`).
pub const WEAR_BODY: u8 = 0;
pub const WEAR_HEAD: u8 = 1;
pub const WEAR_FOOTS: u8 = 2;
pub const WEAR_WRIST: u8 = 3;
pub const WEAR_WEAPON: u8 = 4;
/// Number of wear cells (original `WEAR_MAX_NUM`).
pub const WEAR_CELL_COUNT: u8 = 32;
pub const WEAR_NECK: u8 = 5;
pub const WEAR_EAR: u8 = 6;
/// The two cells of the unique items (the boots of the wind and the like).
pub const WEAR_UNIQUE_FIRST: u8 = 7;
pub const WEAR_UNIQUE_SECOND: u8 = 8;
pub const WEAR_ARROW: u8 = 9;
pub const WEAR_SHIELD: u8 = 10;
/// The cells of the costumes: an outfit over the armor, a hair style, a sash on the back and a skin over the
/// weapon (original `WEAR_COSTUME_BODY`, `WEAR_COSTUME_HAIR`, `WEAR_COSTUME_ACCE`, `WEAR_COSTUME_WEAPON`).
pub const WEAR_COSTUME_BODY: u8 = 19;
pub const WEAR_COSTUME_HAIR: u8 = 20;
/// The mount the character rides (original `WEAR_COSTUME_MOUNT`): wearing it is riding it ([`crate::mounts`]).
pub const WEAR_COSTUME_MOUNT: u8 = 21;
pub const WEAR_COSTUME_SASH: u8 = 22;
pub const WEAR_COSTUME_WEAPON: u8 = 23;

/// The value of a costume's item table row that says what it looks like: the hair number of a hair costume, the
/// weapon kind (a weapon sub type) of a weapon costume.
pub(crate) const COSTUME_LOOK_VALUE_INDEX: usize = 3;
/// Indices of the look parts (original `PART_MAIN`, `PART_WEAPON`, `PART_HEAD`, `PART_HAIR`, `PART_ACCE`).
const PART_BODY_INDEX: usize = 0;
const PART_WEAPON_INDEX: usize = 1;
const PART_HEAD_INDEX: usize = 2;
const PART_HAIR_INDEX: usize = 3;
const PART_SASH_INDEX: usize = 4;

/// Armor sub type of a body armor (original `ARMOR_BODY`).
const ARMOR_SUB_TYPE_BODY: u8 = 0;

/// What the character needs to show to wear something.
#[derive(Debug, Clone, Copy)]
pub struct Wearer {
    /// Race (class and sex in one number); decides the job and the sex.
    pub race: u16,
    pub level: u8,
    pub strength: i16,
    pub health: i16,
    pub dexterity: i16,
    pub intelligence: i16,
}

/// Why an item cannot be worn. Every refusal but `NotWearable` has a line for the chat window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WearRefusal {
    NotWearable,
    Job,
    Sex,
    Level,
    Strength,
    Intelligence,
    Dexterity,
    Constitution,
    /// A weapon costume goes over a weapon of its own kind only.
    CostumeWeaponMismatch,
    /// Wedding clothes are not put on while riding.
    WeddingClothesOnMount,
}

impl WearRefusal {
    /// The locale string line the original sent (`[LS;<id>]`).
    pub fn info_line(self) -> Option<&'static str> {
        match self {
            Self::NotWearable => None,
            Self::Job => Some("[LS;1004]"),
            Self::Sex => Some("[LS;1005]"),
            Self::Level => Some("[LS;462]"),
            Self::Strength => Some("[LS;463]"),
            Self::Intelligence => Some("[LS;464]"),
            Self::Dexterity => Some("[LS;465]"),
            Self::Constitution => Some("[LS;466]"),
            Self::CostumeWeaponMismatch => Some("[LS;1220]"),
            Self::WeddingClothesOnMount => Some(crate::mounts::LOCALE_NO_WEDDING_CLOTHES),
        }
    }
}

/// The cell a costume belongs to: costumes carry no wear flag, their sub type decides (original `FindEquipCell`).
fn costume_wear_cell(proto: &ItemTable) -> Option<u8> {
    match u32::from(proto.sub_type) {
        COSTUME_BODY => Some(WEAR_COSTUME_BODY),
        COSTUME_HAIR => Some(WEAR_COSTUME_HAIR),
        COSTUME_MOUNT => Some(WEAR_COSTUME_MOUNT),
        COSTUME_ACCE => Some(WEAR_COSTUME_SASH),
        COSTUME_WEAPON => Some(WEAR_COSTUME_WEAPON),
        _ => None,
    }
}

/// Whether the item is a costume of the given sub type (`COSTUME_*`).
fn is_costume(proto: &ItemTable, sub_type: u32) -> bool {
    u32::from(proto.kind) == ITEM_COSTUME && u32::from(proto.sub_type) == sub_type
}

/// The cell of the worn items an item belongs to (original `FindEquipCell`, the common cells).
pub fn wear_cell(proto: &ItemTable) -> Option<u8> {
    if u32::from(proto.kind) == ITEM_COSTUME {
        return costume_wear_cell(proto);
    }
    let flags = proto.wear_flags;
    [
        (WEARABLE_BODY, WEAR_BODY),
        (WEARABLE_HEAD, WEAR_HEAD),
        (WEARABLE_FOOTS, WEAR_FOOTS),
        (WEARABLE_WRIST, WEAR_WRIST),
        (WEARABLE_WEAPON, WEAR_WEAPON),
        (WEARABLE_SHIELD, WEAR_SHIELD),
        (WEARABLE_NECK, WEAR_NECK),
        (WEARABLE_EAR, WEAR_EAR),
        (WEARABLE_ARROW, WEAR_ARROW),
        (WEARABLE_UNIQUE, WEAR_UNIQUE_FIRST),
    ]
    .into_iter()
    .find(|(flag, _)| flags & flag != 0)
    .map(|(_, cell)| cell)
}

/// Is the sex of the race male? (original `GET_SEX`; race table: warrior m, assassin w/m, sura m/w, shaman w/m,
/// wolfman m)
pub fn is_male(race: u16) -> bool {
    matches!(race, 0 | 2 | 5 | 7 | 8)
}

/// The same class in the other sex (original `ChangeSex`). There is no female wolfman: that race stays what it is, and so
/// does a number that is no race.
pub fn race_of_other_sex(race: u16) -> u16 {
    match race {
        0..=3 => race + 4,
        4..=7 => race - 4,
        _ => race,
    }
}

/// May this character wear the item, and where does it go? Checks in the order of the original.
pub fn check_wearable(proto: &ItemTable, wearer: &Wearer) -> Result<u8, WearRefusal> {
    let cell = wear_cell(proto).ok_or(WearRefusal::NotWearable)?;
    check_race(proto, wearer.race)?;
    for limit in &proto.limits {
        let (value, refusal) = match u32::from(limit.kind) {
            LIMIT_LEVEL => (i32::from(wearer.level), WearRefusal::Level),
            LIMIT_STR => (i32::from(wearer.strength), WearRefusal::Strength),
            LIMIT_INT => (i32::from(wearer.intelligence), WearRefusal::Intelligence),
            LIMIT_DEX => (i32::from(wearer.dexterity), WearRefusal::Dexterity),
            LIMIT_CON => (i32::from(wearer.health), WearRefusal::Constitution),
            _ => continue,
        };
        if value < limit.value {
            return Err(refusal);
        }
    }
    Ok(cell)
}

/// Whether the item is made for the class and the sex of a character of this race (0 to 7).
pub fn check_race(proto: &ItemTable, race: u16) -> Result<(), WearRefusal> {
    let job_flag = match CharacterJob::from_race(race) {
        Some(CharacterJob::Warrior) => ITEM_ANTIFLAG_WARRIOR,
        Some(CharacterJob::Assassin) => ITEM_ANTIFLAG_ASSASSIN,
        Some(CharacterJob::Sura) => ITEM_ANTIFLAG_SURA,
        Some(CharacterJob::Shaman) => ITEM_ANTIFLAG_SHAMAN,
        Some(CharacterJob::Wolfman) => ITEM_ANTIFLAG_WOLFMAN,
        None => 0,
    };
    if proto.anti_flags & job_flag != 0 {
        return Err(WearRefusal::Job);
    }
    if is_for_sex_of(proto, race) { Ok(()) } else { Err(WearRefusal::Sex) }
}

/// Whether the item is made for the sex of the race, whatever class it is for.
pub fn is_for_sex_of(proto: &ItemTable, race: u16) -> bool {
    let sex_flag = if is_male(race) { ITEM_ANTIFLAG_MALE } else { ITEM_ANTIFLAG_FEMALE };
    proto.anti_flags & sex_flag == 0
}

/// Whether the time of an item that lasts until a moment (`LIMIT_REAL_TIME`, `LIMIT_REAL_TIME_START_FIRST_USE`; the
/// moment is in its first socket) is over. The server does not start these clocks yet, so an item without a moment
/// has not begun to run out; the original starts them when the item is made and would call it expired.
pub fn real_time_is_over(item: &PlayerItem, proto: &ItemTable, now_unix_seconds: i64) -> bool {
    let has_limit = proto.limits.iter().any(|limit| matches!(u32::from(limit.kind), LIMIT_REAL_TIME | LIMIT_REAL_TIME_START_FIRST_USE) && limit.value != 0);
    has_limit && item.sockets[0] != 0 && i64::from(item.sockets[0]) <= now_unix_seconds
}

/// Whether a weapon costume may go over the worn weapon: both have to be the same kind of weapon (a sword skin
/// over a sword), and without a weapon there is nothing to dress.
pub fn costume_fits_weapon(costume: &ItemTable, weapon: Option<&ItemTable>) -> bool {
    weapon.is_some_and(|weapon| u32::from(weapon.kind) == ITEM_WEAPON && costume.values[COSTUME_LOOK_VALUE_INDEX] == i32::from(weapon.sub_type))
}

/// The worn items that decide what a character looks like, each as its item table row; `None` for an empty cell
/// (and for an item the tables do not know).
#[derive(Debug, Clone, Copy, Default)]
pub struct WornLook<'tables> {
    pub body: Option<&'tables ItemTable>,
    pub weapon: Option<&'tables ItemTable>,
    pub costume_body: Option<&'tables ItemTable>,
    pub costume_hair: Option<&'tables ItemTable>,
    pub costume_sash: Option<&'tables ItemTable>,
    pub costume_weapon: Option<&'tables ItemTable>,
}

/// What the worn items show on the character (original `CItem::ModifyPoints`, the `SetPart` calls): the five part
/// numbers everybody around is told.
///
/// * body: the outfit when one is worn, else the body armor, else `bare_body` (the character's own body);
/// * weapon: the weapon, or the costume over it while that fits the weapon ([`costume_fits_weapon`]);
/// * head: nothing wears there, it stays as it is;
/// * hair: the hair number of the hair costume, else the character's own hair (0);
/// * sash: the sash.
pub fn visible_parts(worn: &WornLook, bare_body: u32, head: u32) -> [u32; 5] {
    let body_armor = worn.body.filter(|proto| u32::from(proto.kind) == ITEM_ARMOR && proto.sub_type == ARMOR_SUB_TYPE_BODY);
    let outfit = worn.costume_body.filter(|proto| is_costume(proto, COSTUME_BODY));
    let weapon = worn.weapon.filter(|proto| u32::from(proto.kind) == ITEM_WEAPON);
    let weapon_skin = worn.costume_weapon.filter(|proto| is_costume(proto, COSTUME_WEAPON) && costume_fits_weapon(proto, weapon));
    let hair = worn.costume_hair.filter(|proto| is_costume(proto, COSTUME_HAIR));
    let sash = worn.costume_sash.filter(|proto| is_costume(proto, COSTUME_ACCE));

    let mut parts = [0; 5];
    parts[PART_BODY_INDEX] = outfit.or(body_armor).map_or(bare_body, |proto| proto.vnum);
    parts[PART_WEAPON_INDEX] = weapon_skin.or(weapon).map_or(0, |proto| proto.vnum);
    parts[PART_HEAD_INDEX] = head;
    parts[PART_HAIR_INDEX] = hair.map_or(0, |proto| u32::try_from(proto.values[COSTUME_LOOK_VALUE_INDEX]).unwrap_or(0));
    parts[PART_SASH_INDEX] = sash.map_or(0, |proto| proto.vnum);
    parts
}

/// The costumes the character list shows (`costume_armor`, `costume_hair`, `costume_weapon` of the character's table):
/// the item numbers of the costumes put on last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedCostumes {
    pub body: u32,
    pub hair: u32,
    pub weapon: u32,
}

impl ListedCostumes {
    /// What the list shows once `worn` is worn (original `UseItemEx`: `SetPlayerCostumeArmor`, `SetPlayerCostumeHair`,
    /// `SetPlayerCostumeWeapon`). An empty cell keeps the number, as in the original: a costume that was taken off stays
    /// in the list until another one is put on.
    ///
    /// Not the original: it set the numbers in the double click only, even when the costume was refused. Here they
    /// follow what is really worn, however it got there.
    pub fn after_wearing(self, worn: &WornLook) -> Self {
        let number = |costume: Option<&ItemTable>, sub_type: u32, listed: u32| costume.filter(|proto| is_costume(proto, sub_type)).map_or(listed, |proto| proto.vnum);
        Self {
            body: number(worn.costume_body, COSTUME_BODY, self.body),
            hair: number(worn.costume_hair, COSTUME_HAIR, self.hair),
            weapon: number(worn.costume_weapon, COSTUME_WEAPON, self.weapon),
        }
    }
}

/// Weapons, armor, unique items and costumes are the items this service can wear so far.
pub fn is_equipment(proto: &ItemTable) -> bool {
    matches!(u32::from(proto.kind), ITEM_WEAPON | ITEM_ARMOR | ITEM_UNIQUE | ITEM_COSTUME)
}

/// The point an `APPLY_*` bonus of a worn item changes, for the points this service models (original
/// `aApplyInfo`). The attribute bonuses move everything computed from the attribute (attack, defense, maxima).
pub fn point_of_item_apply(apply: u8) -> Option<usize> {
    use crate::point_types::*;
    Some(match u32::from(apply) {
        APPLY_MAX_HP => POINT_MAX_HP,
        APPLY_MAX_SP => POINT_MAX_SP,
        APPLY_MAX_HP_PCT => POINT_MAX_HP_PCT,
        APPLY_MAX_SP_PCT => POINT_MAX_SP_PCT,
        APPLY_CON => POINT_HT,
        APPLY_INT => POINT_IQ,
        APPLY_STR => POINT_ST,
        APPLY_DEX => POINT_DX,
        APPLY_ATT_SPEED => POINT_ATT_SPEED,
        APPLY_MOV_SPEED => POINT_MOV_SPEED,
        APPLY_CAST_SPEED => POINT_CASTING_SPEED,
        APPLY_HP_REGEN => POINT_HP_REGEN,
        APPLY_SP_REGEN => POINT_SP_REGEN,
        APPLY_POISON_PCT => POINT_POISON_PCT,
        APPLY_CRITICAL_PCT => POINT_CRITICAL_PCT,
        APPLY_PENETRATE_PCT => POINT_PENETRATE_PCT,
        APPLY_ATTBONUS_HUMAN => POINT_ATTBONUS_HUMAN,
        APPLY_ATTBONUS_ANIMAL => POINT_ATTBONUS_ANIMAL,
        APPLY_ATTBONUS_ORC => POINT_ATTBONUS_ORC,
        APPLY_ATTBONUS_MILGYO => POINT_ATTBONUS_MILGYO,
        APPLY_ATTBONUS_UNDEAD => POINT_ATTBONUS_UNDEAD,
        APPLY_ATTBONUS_DEVIL => POINT_ATTBONUS_DEVIL,
        APPLY_ATTBONUS_INSECT => POINT_ATTBONUS_INSECT,
        APPLY_ATTBONUS_DESERT => POINT_ATTBONUS_DESERT,
        APPLY_ATTBONUS_MONSTER => POINT_ATTBONUS_MONSTER,
        APPLY_MALL_ATTBONUS => POINT_ATT_BONUS,
        APPLY_MALL_DEFBONUS => POINT_DEF_BONUS,
        APPLY_SKILL_DAMAGE_BONUS => POINT_SKILL_DAMAGE_BONUS,
        APPLY_NORMAL_HIT_DAMAGE_BONUS => POINT_NORMAL_HIT_DAMAGE_BONUS,
        APPLY_SKILL_DEFEND_BONUS => POINT_SKILL_DEFEND_BONUS,
        APPLY_NORMAL_HIT_DEFEND_BONUS => POINT_NORMAL_HIT_DEFEND_BONUS,
        APPLY_BLOCK => POINT_BLOCK,
        APPLY_DODGE => POINT_DODGE,
        APPLY_RESIST_BOW => POINT_RESIST_BOW,
        APPLY_REFLECT_MELEE => POINT_REFLECT_MELEE,
        APPLY_KILL_SP_RECOVER => POINT_KILL_SP_RECOVER,
        APPLY_KILL_HP_RECOVER => POINT_KILL_HP_RECOVERY,
        APPLY_BOW_DISTANCE => POINT_BOW_DISTANCE,
        APPLY_ATT_GRADE_BONUS => POINT_ATT_GRADE_BONUS,
        APPLY_DEF_GRADE_BONUS => POINT_DEF_GRADE_BONUS,
        APPLY_MAGIC_ATT_GRADE => POINT_MAGIC_ATT_GRADE_BONUS,
        APPLY_MAGIC_DEF_GRADE => POINT_MAGIC_DEF_GRADE_BONUS,
        APPLY_STUN_PCT => POINT_STUN_PCT,
        APPLY_SLOW_PCT => POINT_SLOW_PCT,
        APPLY_BLEEDING_PCT => POINT_BLEEDING_PCT,
        APPLY_POISON_REDUCE => POINT_POISON_REDUCE,
        APPLY_BLEEDING_REDUCE => POINT_BLEEDING_REDUCE,
        APPLY_IMMUNE_SLOW => POINT_IMMUNE_SLOW,
        APPLY_STEAL_HP => POINT_STEAL_HP,
        APPLY_STEAL_SP => POINT_STEAL_SP,
        APPLY_MANA_BURN_PCT => POINT_MANA_BURN_PCT,
        APPLY_RESIST_SWORD => POINT_RESIST_SWORD,
        APPLY_RESIST_TWOHAND => POINT_RESIST_TWOHAND,
        APPLY_RESIST_DAGGER => POINT_RESIST_DAGGER,
        APPLY_RESIST_BELL => POINT_RESIST_BELL,
        APPLY_RESIST_FAN => POINT_RESIST_FAN,
        APPLY_RESIST_FIRE => POINT_RESIST_FIRE,
        APPLY_RESIST_ELEC => POINT_RESIST_ELEC,
        APPLY_RESIST_MAGIC => POINT_RESIST_MAGIC,
        APPLY_RESIST_WIND => POINT_RESIST_WIND,
        APPLY_RESIST_ICE => POINT_RESIST_ICE,
        APPLY_RESIST_EARTH => POINT_RESIST_EARTH,
        APPLY_RESIST_DARK => POINT_RESIST_DARK,
        APPLY_RESIST_CLAW => POINT_RESIST_CLAW,
        APPLY_RESIST_MAGIC_REDUCTION => POINT_RESIST_MAGIC_REDUCTION,
        APPLY_RESIST_HUMAN => POINT_RESIST_HUMAN,
        APPLY_ITEM_DROP_BONUS => POINT_ITEM_DROP_BONUS,
        APPLY_IMMUNE_STUN => POINT_IMMUNE_STUN,
        APPLY_ENCHANT_ELECT => POINT_ENCHANT_ELECT,
        APPLY_ENCHANT_FIRE => POINT_ENCHANT_FIRE,
        APPLY_ENCHANT_ICE => POINT_ENCHANT_ICE,
        APPLY_ENCHANT_WIND => POINT_ENCHANT_WIND,
        APPLY_ENCHANT_EARTH => POINT_ENCHANT_EARTH,
        APPLY_ENCHANT_DARK => POINT_ENCHANT_DARK,
        APPLY_ANTI_CRITICAL_PCT => POINT_RESIST_CRITICAL,
        APPLY_ANTI_PENETRATE_PCT => POINT_RESIST_PENETRATE,
        APPLY_MAGIC_ATTBONUS_PER => POINT_MAGIC_ATT_BONUS_PER,
        APPLY_MELEE_MAGIC_ATTBONUS_PER => POINT_MELEE_MAGIC_ATT_BONUS_PER,
        APPLY_ATTBONUS_STONE => POINT_ATTBONUS_STONE,
        APPLY_SUNGMA_STR => POINT_SUNGMA_STR,
        APPLY_SUNGMA_HP => POINT_SUNGMA_HP,
        APPLY_SUNGMA_MOVE => POINT_SUNGMA_MOVE,
        APPLY_SUNGMA_IMMUNE => POINT_SUNGMA_IMMUNE,
        APPLY_HIT_PCT => POINT_HIT_PCT,
        APPLY_MOUNT => POINT_MOUNT,
        APPLY_MALL_EXPBONUS => POINT_MALL_EXPBONUS,
        _ => return None,
    })
}

/// Every bonus one worn item gives, as (point, amount): the bonuses of its kind (the item table, where an
/// `APPLY_RANDOM` slot gives what this item rolled there (`PlayerItem::apply_random`), see
/// [`item_apply_random::effective_applies`]; an
/// accessory's are stronger with every jewel in it, the rolled ones too), the ones this very item carries (its
/// attributes) and those of the spirit stones set into it (original `CItem::ModifyPoints`). Bonuses of points this
/// service does not model are left out.
pub fn worn_item_bonuses(item: &PlayerItem, proto: &ItemTable, tables: &BootTables) -> Vec<(usize, i32)> {
    let is_accessory = accessory_sockets::is_accessory_for_socket(proto);
    let jewels = if is_accessory { accessory_sockets::grade(&item.sockets) } else { 0 };
    let of_kind = item_apply_random::effective_applies(proto, &item_apply_random::rolled(item)).into_iter().map(move |(kind, value)| (kind, accessory_sockets::boosted_bonus(value, jewels)));
    let of_this_item = item.attr.iter().map(|attribute| (attribute.kind, i32::from(attribute.value)));
    // Only weapons and armor hold stones; other items use their sockets for something else (a costume's time, an
    // accessory's jewels).
    let holds_stones = matches!(u32::from(proto.kind), ITEM_WEAPON | ITEM_ARMOR) && !is_accessory;
    let of_stones = item.sockets[..ITEM_STONES_MAX_NUM as usize]
        .iter()
        .filter(move |_| holds_stones)
        .filter_map(|socket| tables.item(u32::try_from(*socket).ok()?))
        .filter(|stone| stone_setting::is_stone(stone))
        .flat_map(|stone| stone.applies.iter().map(|apply| (apply.kind, apply.value)));
    of_kind.chain(of_this_item).chain(of_stones).filter(|(_, amount)| *amount != 0).filter_map(|(apply, amount)| Some((point_of_item_apply(apply)?, amount))).collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/game/equipment.rs"]
mod tests;
