//! The dungeons of the dungeon window: what `dungeon_info.json` says about them and who may go in (original
//! `dungeon_info.cpp`: `CDungeonInfo::Initialize`, `FCheckPlayer`, `DungeonCreate`).
//!
//! A dungeon is known by the vnum of its last monster, the boss: with it the dungeon is asked for, and its death ends it.
//!
//! Deliberate differences from the original (decided by the user, 2026-12-30; `docs/plans/dungeons.md`):
//! - There is no highest level, only a lowest one; the second number of `levelrange` is left unused.
//! - The price is only looked at here; it is taken when the dungeon is open.

use std::collections::{BTreeMap, HashMap};

use crate::inventory::Inventory;
use crate::json_text::JsonValue;
use crate::map_regions::MapPlace;
use crate::player_character::PLAYER_MAX_LEVEL;
use crate::quest::player_quests::PlayerQuests;
use crate::spawn_rules::SpawnRule;

/// The file of the dungeons, next to the group files.
pub const DUNGEON_FILE_NAME: &str = "dungeon_info.json";
/// The gold every visit costs (original: written out in `DungeonCreate`).
pub const ENTRANCE_FEE: i32 = 250_000;
/// Kinds of tickets a dungeon may ask for (original `DUNGEON_INFO_TICKET_COUNT_MAX`).
const TICKET_KINDS_LIMIT: usize = 3;
/// The data folder of the original server, which the file names begin with.
const DATA_FOLDER_PREFIX: &str = "data/";

/// An item that is taken at the entrance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    pub vnum: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dungeon {
    pub boss_vnum: u32,
    pub name: String,
    pub minimum_level: u8,
    /// Only the leader of a party opens it, for the whole party.
    pub is_for_parties: bool,
    /// How long after a visit the next one may begin.
    pub cooldown_seconds: i32,
    pub tickets: Vec<Ticket>,
    /// The monsters, a file below the data folder.
    pub spawn_file: String,
    /// Where the visitors appear.
    pub entrance: MapPlace,
    /// Where they come out.
    pub exit: MapPlace,
    pub time_limit_seconds: u32,
}

/// Who asks to go in.
#[derive(Clone, Copy)]
pub struct Visitor<'a> {
    pub level: u8,
    pub gold: i32,
    pub inventory: &'a Inventory,
    pub quests: &'a PlayerQuests,
    /// The player trades or has a window open that keeps it from warping (original `CanWarp`, `IsHack`).
    pub is_occupied: bool,
    pub now_unix_seconds: i64,
}

/// Why somebody stays outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRefusal {
    NotEnoughGold,
    CoolingDown,
    Occupied,
    LevelTooLow { minimum_level: u8 },
    NotEnoughTickets,
}

impl EntryRefusal {
    /// The line for the player who asked.
    pub fn line(self) -> String {
        match self {
            Self::NotEnoughGold => "[LS;4099]".to_string(),
            Self::CoolingDown => "[LS;4083]".to_string(),
            Self::Occupied => "[LS;4085]".to_string(),
            // "Required level: 75~99": the text has a place for a highest level, which is that of the game.
            Self::LevelTooLow { minimum_level } => format!("[LS;4087;{minimum_level};{PLAYER_MAX_LEVEL}]"),
            Self::NotEnoughTickets => "[LS;4091]".to_string(),
        }
    }
}

impl Dungeon {
    fn parse(boss: &str, value: &JsonValue) -> Result<Self, String> {
        let field = |name: &str| value.member(name).ok_or_else(|| format!("`{name}` is missing"));
        let unusable = |name: &str| format!("`{name}` cannot be used");
        let number = |name: &str| field(name)?.as_whole_number().ok_or_else(|| unusable(name));
        let text = |name: &str| field(name)?.as_text().map(str::to_string).ok_or_else(|| unusable(name));
        let place = |map: &str, x: &str, y: &str| Ok::<_, String>(MapPlace { map_index: number(map)?, x: number(x)?, y: number(y)? });

        let minimum_level = field("levelrange")?.as_list().and_then(|range| u8::try_from(range.first()?.as_whole_number()?).ok()).ok_or_else(|| unusable("levelrange"))?;
        let tickets = field("ticket")?.as_list().and_then(|tickets| tickets.iter().map(parse_ticket).collect::<Option<Vec<Ticket>>>()).filter(|tickets| tickets.len() <= TICKET_KINDS_LIMIT).ok_or_else(|| unusable("ticket"))?;
        let spawn_file = text("regen_file")?;
        Ok(Self {
            boss_vnum: boss.parse().map_err(|_| "its key is no monster number".to_string())?,
            name: text("name")?,
            minimum_level,
            is_for_parties: field("group")?.as_boolean().ok_or_else(|| unusable("group"))?,
            cooldown_seconds: number("cooldown")?.max(0),
            tickets,
            spawn_file: spawn_file.strip_prefix(DATA_FOLDER_PREFIX).unwrap_or(&spawn_file).to_string(),
            entrance: place("map_idx", "x", "y")?,
            exit: place("base_map_idx", "base_x", "base_y")?,
            time_limit_seconds: u32::try_from(number("dungeon_max_time")?).ok().filter(|seconds| *seconds > 0).ok_or_else(|| unusable("dungeon_max_time"))?,
        })
    }

    /// Whether the visitor may go in (original `DungeonCreate` and `FCheckPlayer`, in their order).
    pub fn check_entry(&self, visitor: &Visitor) -> Result<(), EntryRefusal> {
        if visitor.gold < ENTRANCE_FEE {
            return Err(EntryRefusal::NotEnoughGold);
        }
        if i64::from(visitor.quests.flag(&cooldown_flag(self.boss_vnum))) > visitor.now_unix_seconds {
            return Err(EntryRefusal::CoolingDown);
        }
        if visitor.is_occupied {
            return Err(EntryRefusal::Occupied);
        }
        if visitor.level < self.minimum_level {
            return Err(EntryRefusal::LevelTooLow { minimum_level: self.minimum_level });
        }
        if self.tickets.iter().any(|ticket| visitor.inventory.count_of(ticket.vnum) < ticket.count) {
            return Err(EntryRefusal::NotEnoughTickets);
        }
        Ok(())
    }
}

fn parse_ticket(value: &JsonValue) -> Option<Ticket> {
    let [vnum, count] = value.as_list()? else { return None };
    Some(Ticket { vnum: u32::try_from(vnum.as_whole_number()?).ok()?, count: u32::try_from(count.as_whole_number()?).ok()? })
}

/// The quest flag with the time (unix seconds) the next visit may begin.
pub fn cooldown_flag(boss_vnum: u32) -> String {
    format!("dungeon.{boss_vnum}_cooldown")
}

/// The quest flag with the shortest time in seconds the boss was beaten in.
fn fastest_flag(boss_vnum: u32) -> String {
    format!("dungeon.{boss_vnum}_fastest")
}

/// The quest flag that counts the finished visits.
fn completed_flag(boss_vnum: u32) -> String {
    format!("dungeon.{boss_vnum}_completed")
}

/// The quest flag with the hardest hit against the boss.
fn damage_flag(boss_vnum: u32) -> String {
    format!("dungeon.{boss_vnum}_damage")
}

/// A finished visit goes into the records of the player (original `FDungeonInfoSetFlags`).
pub fn record_completion(quests: &mut PlayerQuests, boss_vnum: u32, seconds: i32) {
    let fastest = quests.flag(&fastest_flag(boss_vnum));
    if seconds > 0 && (fastest == 0 || seconds < fastest) {
        quests.set_flag(&fastest_flag(boss_vnum), seconds);
    }
    let completed = quests.flag(&completed_flag(boss_vnum));
    quests.set_flag(&completed_flag(boss_vnum), completed.saturating_add(1));
}

/// A hit against the boss of a dungeon, inside or anywhere else, goes into the records when it is the hardest so far
/// (original `CHARACTER::Damage`).
pub fn record_damage(quests: &mut PlayerQuests, boss_vnum: u32, damage: i32) {
    if damage > quests.flag(&damage_flag(boss_vnum)) {
        quests.set_flag(&damage_flag(boss_vnum), damage);
    }
}

/// The monsters of a dungeon come once, and those with room to walk attack on sight, whatever the file says (original
/// `regen_do` with `bOnce`; a monster on an exact point keeps its nature).
pub fn dungeon_spawns(rules: Vec<SpawnRule>) -> Vec<SpawnRule> {
    rules.into_iter().map(|rule| SpawnRule { respawn_seconds: 0, aggressive: !rule.area.is_point(), ..rule }).collect()
}

/// The dungeons by the vnum of their boss.
#[derive(Debug, Default)]
pub struct DungeonCatalog {
    dungeons: BTreeMap<u32, Dungeon>,
    spawns: HashMap<u32, Vec<SpawnRule>>,
}

impl DungeonCatalog {
    /// Reads the file. A dungeon with something missing is left out and reported in the second result.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let value = match JsonValue::parse(text) {
            Ok(value) => value,
            Err(error) => return (Self::default(), vec![error.to_string()]),
        };
        let mut catalog = Self::default();
        let mut problems = Vec::new();
        for (boss, dungeon) in value.as_object().unwrap_or_default() {
            match Dungeon::parse(boss, dungeon) {
                Ok(dungeon) => {
                    catalog.dungeons.insert(dungeon.boss_vnum, dungeon);
                }
                Err(problem) => problems.push(format!("dungeon {boss}: {problem}")),
            }
        }
        (catalog, problems)
    }

    pub fn dungeons(&self) -> impl Iterator<Item = &Dungeon> {
        self.dungeons.values()
    }

    pub fn dungeon(&self, boss_vnum: u32) -> Option<&Dungeon> {
        self.dungeons.get(&boss_vnum)
    }

    /// The monsters of the dungeon, as [`dungeon_spawns`] makes them.
    pub fn set_spawns(&mut self, boss_vnum: u32, rules: Vec<SpawnRule>) {
        self.spawns.insert(boss_vnum, rules);
    }

    pub fn spawns_of(&self, boss_vnum: u32) -> &[SpawnRule] {
        self.spawns.get(&boss_vnum).map(Vec::as_slice).unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/dungeon_catalog.rs"]
mod tests;
