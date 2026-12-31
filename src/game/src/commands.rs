//! Chat commands that change the game (original `interpret_command`, `cmd.cpp`, `cmd_gm.cpp`).
//!
//! Every command is a small object that says how much game master power it needs and what it does to the
//! character; the registry finds it by name. The exit commands (`/logout`, ...) are handled by `chat.rs`.

use std::collections::HashMap;
use std::time::Instant;

use hyunasf_protocol::game_events::EventCounterpart;
use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, PLAYER_MAX_LEVEL_CONST};
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::wire::WireCodec;

use crate::item_attributes::NewItemBonuses;
use crate::block_mode::BlockMode;
use crate::boot_tables::BootTables;
use crate::chat;
use crate::emotions::{self, EmotionActor, EmotionKind, EmotionRefusal, EmotionStage};
use crate::equipment;
use crate::gm::GmLevel;
use crate::inventory::ItemChange;
use crate::inventory_sorting;

use crate::item_ids::ItemIdAllocator;
use crate::map_instances::WarpPlace;
use crate::map_regions::{MapPlace, MapRegions};
use crate::mounts;
use crate::player_character::PlayerCharacter;
use crate::safebox::{StorageKind, StorageRequest};
use crate::vitals::REVIVE_PROTECTION;
use crate::wardrobe::{WardrobeCommand, WardrobeRefusal};
use crate::world::World;

/// Hit points a character has when it stands up again (the wish: just a few, not half of the health).
const REVIVE_HIT_POINTS: i64 = 10;
/// How long a dead character has to wait before it may restart here, and in the town (the original: 10 and 7
/// seconds; the wish: 5 and 10). The restart dialog of the client counts the same times down on its buttons
/// (`tools/client-ui/uirestart.py`).
const RESTART_HERE_DELAY: std::time::Duration = std::time::Duration::from_secs(5);
const RESTART_TOWN_DELAY: std::time::Duration = std::time::Duration::from_secs(10);
/// Most monsters a game master may call with one command.
const MAX_SUMMONED_MONSTERS: u32 = 20;
/// Largest stack a game master may create at once (original `g_bItemCountLimit`).
const MAX_CREATED_STACK: u32 = 200;

/// What a command works with.
pub struct CommandContext<'a> {
    pub character: &'a mut PlayerCharacter,
    pub tables: Option<&'a BootTables>,
    pub item_ids: &'a ItemIdAllocator,
    pub world: &'a World,
    pub regions: &'a MapRegions,
    pub emotions: &'a EmotionStage,
    /// Randomness for what a command makes (the bonuses of a new item).
    pub random: &'a mut fastrand::Rng,
}

/// What a command did: lines for the chat window, packets for the client, and items for the db service.
#[derive(Debug, Default)]
pub struct CommandOutcome {
    pub messages: Vec<String>,
    pub packets: Vec<Vec<u8>>,
    /// Packets for everybody who sees the character, the character itself included.
    pub packets_around: Vec<Vec<u8>>,
    pub saves: Vec<PlayerItem>,
    /// The character is to be teleported to this world position (original `WarpSet`).
    pub warp: Option<WarpPlace>,
    /// A private copy of this map is to be opened, and the character sent to its town (original `do_private`).
    pub private_map: Option<i32>,
    /// Characters (by name; `None` for the commanding one) that are to be reset to a new character.
    pub reset_all_data: Option<Option<String>>,
    /// The character stood up from the dead: its look (half invisible for a while) is to be sent around.
    pub revived: bool,
    /// Effects of the character ended: its look and defense are refreshed.
    pub affects_changed: bool,
    /// The player chose anew what it refuses from others.
    pub block_mode_changed: bool,
    /// What the player wants of its party or of somebody else's.
    pub party: Option<PartyCommand>,
    /// What the player wants of its safebox or of the mall.
    pub storage: Option<StorageRequest>,
    /// What the player wants of its wardrobe, or why the line asks for nothing that can be done.
    pub wardrobe: Option<Result<WardrobeCommand, WardrobeRefusal>>,
    /// What the command did to the items (a mount put on or taken off).
    pub item_change: Option<ItemChange>,
    /// Monsters that are to appear around the character.
    pub summon: Option<MonsterSummon>,
    /// What the player wants of the dungeons.
    pub dungeon: Option<DungeonCommand>,
    /// The other character the command was aimed at (for the log database).
    pub target: Option<EventCounterpart>,
}

/// The commands about parties; the numbers are VIDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyCommand {
    Leave,
    /// Asks the player, or the leader of its party, to be taken in.
    Request { target_vid: u32 },
    Accept { guest_vid: u32 },
    Deny { guest_vid: u32 },
}

/// The commands of the dungeon window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonCommand {
    /// Opens the dungeon of this boss and goes in; a test costs nothing and brings nothing.
    Enter { boss_vnum: u32, is_test: bool },
}

/// Monsters a game master called: the population creates them around the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterSummon {
    pub vnum: u32,
    pub count: u32,
}

impl CommandOutcome {
    fn message(text: impl Into<String>) -> Self {
        Self { messages: vec![text.into()], ..Self::default() }
    }
}

pub trait GameCommand: Send + Sync {
    /// The lowest game master level that may use the command.
    fn minimum_level(&self) -> GmLevel;
    fn usage(&self) -> &'static str;
    /// Whether the command moves carried items: refused while a window that works on them is open (original
    /// `CanHandleItem`).
    fn moves_items(&self) -> bool {
        false
    }
    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome;
}

pub struct CommandRegistry {
    commands: HashMap<&'static str, Box<dyn GameCommand>>,
}

impl CommandRegistry {
    /// The commands this server has so far.
    pub fn standard() -> Self {
        let mut commands: HashMap<&'static str, Box<dyn GameCommand>> = HashMap::new();
        commands.insert("item", Box::new(CreateItem));
        commands.insert("gold", Box::new(AddGold));
        commands.insert("level", Box::new(SetLevel));
        commands.insert("goto", Box::new(GoToPosition));
        commands.insert("private", Box::new(OpenPrivateMap));
        commands.insert("dungeon_info", Box::new(DungeonInfo));
        commands.insert("skillup", Box::new(SkillUp));
        commands.insert("setjob", Box::new(SetSkillGroup));
        commands.insert("setskillpoint", Box::new(SetSkillPoint));
        commands.insert("setskill", Box::new(SetSkill));
        commands.insert("warp", Box::new(WarpToPlayer));
        commands.insert("stat", Box::new(SpendStatPoint));
        commands.insert("remove_affect", Box::new(RemoveAffect));
        commands.insert("resetalldata", Box::new(ResetAllData));
        // The short name is what game masters type; both are the same command.
        commands.insert("mob", Box::new(SummonMonster));
        commands.insert("m", Box::new(SummonMonster));
        commands.insert("restart_here", Box::new(Restart { at_town: false }));
        commands.insert("restart_town", Box::new(Restart { at_town: true }));
        for kind in &emotions::EMOTION_KINDS {
            commands.insert(kind.command, Box::new(ActEmotion { kind }));
        }
        commands.insert("emotion_allow", Box::new(AllowEmotion));
        commands.insert("dragon_soul", Box::new(DragonSoulDeck));
        commands.insert("ds_list", Box::new(ListDragonSouls));
        commands.insert("collect_special_items", Box::new(CollectSpecialItems));
        commands.insert("sort_extra_inventory", Box::new(SortInventory));
        commands.insert("ride", Box::new(Ride));
        commands.insert("unmount", Box::new(Unmount));
        commands.insert("setblockmode", Box::new(SetBlockMode));
        commands.insert("ungroup", Box::new(LeaveParty));
        commands.insert("party_request", Box::new(PartyRequestCommand { usage: "Usage: party_request <vid>", request: |target_vid| PartyCommand::Request { target_vid } }));
        commands.insert("party_request_accept", Box::new(PartyRequestCommand { usage: "Usage: party_request_accept <vid>", request: |guest_vid| PartyCommand::Accept { guest_vid } }));
        commands.insert("party_request_deny", Box::new(PartyRequestCommand { usage: "Usage: party_request_deny <vid>", request: |guest_vid| PartyCommand::Deny { guest_vid } }));
        commands.insert("safebox_open", Box::new(UseStorage { usage: "Usage: safebox_open", request: |_| StorageRequest::Open(StorageKind::Safebox) }));
        commands.insert("safebox_password", Box::new(UseStorage { usage: "Usage: safebox_password <password>", request: |words| StorageRequest::EnterPassword(StorageKind::Safebox, word(words, 0)) }));
        commands.insert("safebox_close", Box::new(UseStorage { usage: "Usage: safebox_close", request: |_| StorageRequest::Close(StorageKind::Safebox) }));
        commands.insert("safebox_change_password", Box::new(UseStorage { usage: "Usage: safebox_change_password <old> <new>", request: |words| StorageRequest::ChangePassword { old: word(words, 0), new: word(words, 1) } }));
        commands.insert("mall_open", Box::new(UseStorage { usage: "Usage: mall_open", request: |_| StorageRequest::Open(StorageKind::Mall) }));
        commands.insert("mall_password", Box::new(UseStorage { usage: "Usage: mall_password <password>", request: |words| StorageRequest::EnterPassword(StorageKind::Mall, word(words, 0)) }));
        commands.insert("mall_close", Box::new(UseStorage { usage: "Usage: mall_close", request: |_| StorageRequest::Close(StorageKind::Mall) }));
        commands.insert("click_mall", Box::new(UseStorage { usage: "Usage: click_mall", request: |_| StorageRequest::AskPassword(StorageKind::Mall) }));
        commands.insert("wardrobe_break", Box::new(UseWardrobe { usage: "Usage: wardrobe_break <cell> <vnum>", request: WardrobeCommand::read_break }));
        commands.insert("wardrobe_wear", Box::new(UseWardrobe { usage: "Usage: wardrobe_wear <vnum>", request: WardrobeCommand::read_wear }));
        commands.insert("wardrobe_take_off", Box::new(UseWardrobe { usage: "Usage: wardrobe_take_off <slot>|all", request: WardrobeCommand::read_take_off }));
        commands.insert("wardrobe_preset_save", Box::new(UseWardrobe { usage: "Usage: wardrobe_preset_save <name>", request: WardrobeCommand::read_save_preset }));
        commands.insert("wardrobe_preset_wear", Box::new(UseWardrobe { usage: "Usage: wardrobe_preset_wear <number>", request: WardrobeCommand::read_wear_preset }));
        commands.insert("wardrobe_preset_delete", Box::new(UseWardrobe { usage: "Usage: wardrobe_preset_delete <number>", request: WardrobeCommand::read_delete_preset }));
        Self { commands }
    }

    /// Runs the command line (without the slash). `None` when no such command exists or the level is too low; the
    /// two look the same to the player, like in the original.
    pub fn execute(&self, line: &str, level: GmLevel, context: &mut CommandContext) -> Option<CommandOutcome> {
        let mut words = line.split_whitespace();
        let command = self.commands.get(words.next()?).filter(|command| level >= command.minimum_level())?;
        let arguments: Vec<&str> = words.collect();
        Some(command.run(context, &arguments))
    }
}

impl CommandRegistry {
    /// Whether the command line is one of the commands only game masters have (their use is recorded).
    pub fn is_for_game_masters(&self, line: &str) -> bool {
        line.split_whitespace().next().and_then(|name| self.commands.get(name)).is_some_and(|command| command.minimum_level() > GmLevel::PLAYER)
    }

    /// Whether the command line is a command that moves carried items ([`GameCommand::moves_items`]).
    pub fn moves_items(&self, line: &str) -> bool {
        line.split_whitespace().next().and_then(|name| self.commands.get(name)).is_some_and(|command| command.moves_items())
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::standard()
    }
}

/// `/item <vnum> [count]`: puts a new item into the inventory (original `do_item`, game god).
struct CreateItem;

impl GameCommand for CreateItem {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::GOD
    }

    fn usage(&self) -> &'static str {
        "Usage: item <item vnum> [count]"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(vnum) = arguments.first().and_then(|vnum| vnum.parse::<u32>().ok()) else { return CommandOutcome::message(self.usage()) };
        let Some(proto) = context.tables.and_then(|tables| tables.item(vnum)) else {
            return CommandOutcome::message(format!("#{vnum} item not exist by that vnum."));
        };
        // Only stackable items come in numbers.
        let requested = arguments.get(1).and_then(|count| count.parse::<u32>().ok()).unwrap_or(1).clamp(1, MAX_CREATED_STACK);
        let count = if proto.flags & ITEM_FLAG_STACKABLE != 0 { requested } else { 1 };

        // The game master's items may come out magic (original `do_item`: `CreateItem(..., true)`).
        match context.character.give_new_item(vnum, count, NewItemBonuses::AddonAndMagic, context.item_ids, context.tables, context.random) {
            Ok((packets, saves)) => CommandOutcome { packets, saves, ..CommandOutcome::default() },
            Err(reason) => CommandOutcome::message(reason),
        }
    }
}

/// `/gold <amount>`: adds gold (a negative amount takes it away; the purse never goes below zero).
struct AddGold;

impl GameCommand for AddGold {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::IMPLEMENTOR
    }

    fn usage(&self) -> &'static str {
        "Usage: gold <amount>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(amount) = arguments.first().and_then(|amount| amount.parse::<i64>().ok()) else { return CommandOutcome::message(self.usage()) };
        context.character.add_gold(amount);
        CommandOutcome { packets: vec![context.character.points_packet().to_wire_bytes()], ..CommandOutcome::default() }
    }
}

/// `/level <level>`: sets the level of the character (1 to the highest level).
struct SetLevel;

impl GameCommand for SetLevel {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::LOW_WIZARD
    }

    fn usage(&self) -> &'static str {
        "Usage: level <level>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(level) = arguments.first().and_then(|level| level.parse::<u32>().ok()) else { return CommandOutcome::message(self.usage()) };
        let level = level.clamp(1, PLAYER_MAX_LEVEL_CONST) as u8;
        // Unlike the original `/level`, the stat and skill points of the levels in between are granted (as a quest that
        // moves the character to a level does), so a tester can use them at once.
        let points = context.character.jump_to_level(level, &mut fastrand::Rng::new());
        CommandOutcome { packets: vec![points], messages: vec![format!("Level is now {level}.")], ..CommandOutcome::default() }
    }
}

/// `/goto <x> <y>`: teleports to a place of the map the character is on, in meters from the map's corner
/// (original `do_goto`). In a private copy of a map the character stays in it.
struct GoToPosition;

impl GameCommand for GoToPosition {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::LOW_WIZARD
    }

    fn usage(&self) -> &'static str {
        "Usage: goto <x meter> <y meter>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let (Some(x), Some(y)) = (arguments.first().and_then(|x| x.parse::<i32>().ok()), arguments.get(1).and_then(|y| y.parse::<i32>().ok())) else {
            return CommandOutcome::message(self.usage());
        };
        let (here_x, here_y, _) = context.character.position();
        let Some(map) = context.regions.region_containing(here_x, here_y) else { return CommandOutcome::message("You are on no known map.") };
        // Meters count from the corner of the map; the world counts in centimeters.
        let (target_x, target_y) = (map.start_x.saturating_add(x.saturating_mul(100)), map.start_y.saturating_add(y.saturating_mul(100)));
        CommandOutcome { messages: vec![format!("You goto ( {}, {} )", target_x / 100, target_y / 100)], warp: Some(MapPlace { map_index: context.character.map_index(), x: target_x, y: target_y }.into()), ..CommandOutcome::default() }
    }
}

/// The other character of this name, when it is in the game here.
fn target_named(context: &CommandContext, name: &str) -> Option<EventCounterpart> {
    context.world.character_named(name, context.character.vid()).map(|(character_id, name)| EventCounterpart { character_id, name })
}

/// `/private <map index>`: opens a private copy of the map, empty of monsters, and teleports there (original
/// `do_private`).
struct OpenPrivateMap;

impl GameCommand for OpenPrivateMap {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::IMPLEMENTOR
    }

    fn usage(&self) -> &'static str {
        "Usage: private <map index>"
    }

    fn run(&self, _context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(map_index) = arguments.first().and_then(|map_index| map_index.parse::<i32>().ok()) else { return CommandOutcome::message(self.usage()) };
        CommandOutcome { private_map: Some(map_index), ..CommandOutcome::default() }
    }
}

/// `/dungeon_info create <boss> <0 or 1>`: what the dungeon window sends (original `CDungeonInfo::Command`). A line that
/// makes no sense is passed over without a word, like in the original.
struct DungeonInfo;

impl GameCommand for DungeonInfo {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: dungeon_info create <boss vnum> <1 for a test>"
    }

    fn run(&self, _context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let dungeon = match arguments {
            ["create", boss, test, ..] => boss.parse().ok().zip(test.parse::<u8>().ok()).map(|(boss_vnum, test)| DungeonCommand::Enter { boss_vnum, is_test: test != 0 }),
            _ => None,
        };
        CommandOutcome { dungeon, ..CommandOutcome::default() }
    }
}

/// `/warp <name>`: teleports to the place of a player who is in the game, into its private copy of a map too (original
/// `do_warp`).
struct WarpToPlayer;

impl GameCommand for WarpToPlayer {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::LOW_WIZARD
    }

    fn usage(&self) -> &'static str {
        "Usage: warp <character name>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(name) = arguments.first() else { return CommandOutcome::message(self.usage()) };
        match context.world.place_of_named(name, context.character.vid()) {
            Some(place) => CommandOutcome { warp: Some(place.into()), target: target_named(context, name), ..CommandOutcome::default() },
            None => CommandOutcome::message(format!("There is no one by the name of {name}.")),
        }
    }
}

/// `/stat <st|dx|ht|iq>`: spends a stat point on a stat (original `do_stat`; the plus buttons of the character window
/// send it).
struct SpendStatPoint;

impl GameCommand for SpendStatPoint {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: stat <st|dx|ht|iq>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        // Nothing to spend or already the highest: the original says nothing.
        match arguments.first().and_then(|stat| context.character.spend_stat_point(stat)) {
            Some(points) => CommandOutcome { packets: vec![points], ..CommandOutcome::default() },
            None => CommandOutcome::default(),
        }
    }
}

/// `/remove_affect <key>`: the player ended an effect of the list at the top left of the screen (the icon asks
/// "Do you want to remove this effect?"). `key` is the number the client's list uses for the effect.
struct RemoveAffect;

impl GameCommand for RemoveAffect {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: remove_affect <effect number>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(key) = arguments.first().and_then(|key| key.parse::<u32>().ok()) else { return CommandOutcome::default() };
        let packets = context.character.remove_affects_by_client_key(key);
        CommandOutcome { affects_changed: !packets.is_empty(), packets, ..CommandOutcome::default() }
    }
}

/// `/resetalldata [<character name>]`: turns a character (the own one, or another one in the game) back into a
/// new character: level, points, skills, gold, items, quests and place all start over. Meant for testing.
struct ResetAllData;

impl GameCommand for ResetAllData {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::IMPLEMENTOR
    }

    fn usage(&self) -> &'static str {
        "Usage: resetalldata [<character name>]"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let target = arguments.first().and_then(|name| target_named(context, name));
        CommandOutcome { reset_all_data: Some(arguments.first().map(|name| name.to_string())), target, ..CommandOutcome::default() }
    }
}

/// `/skillup <skill vnum>`: raises a skill by a skill point (original `do_skillup`; the skill button of the client
/// sends it).
struct SkillUp;

impl GameCommand for SkillUp {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: skillup <skill vnum>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(vnum) = arguments.first().and_then(|vnum| vnum.parse::<u32>().ok()) else { return CommandOutcome::default() };
        // A refused point changes nothing, and the original says nothing either.
        match context.character.skill_level_up(vnum, context.tables, &mut fastrand::Rng::new()) {
            Ok(packets) => CommandOutcome { packets, ..CommandOutcome::default() },
            Err(_) => CommandOutcome::default(),
        }
    }
}

/// `/setjob <group>`: takes a skill group (0 to 2) and clears the skills (original `do_set_skill_group`).
struct SetSkillGroup;

impl GameCommand for SetSkillGroup {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::IMPLEMENTOR
    }

    fn usage(&self) -> &'static str {
        "Usage: setjob <skill group 0-2>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let group = arguments.first().and_then(|group| group.parse::<u8>().ok()).unwrap_or(0);
        let packets = context.character.set_skill_group(group, context.tables);
        CommandOutcome { packets, messages: vec![format!("skill group to {group}.")], ..CommandOutcome::default() }
    }
}

/// `/setskillpoint <n>`: sets the skill points (original `do_set_skill_point`).
struct SetSkillPoint;

impl GameCommand for SetSkillPoint {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::IMPLEMENTOR
    }

    fn usage(&self) -> &'static str {
        "Usage: setskillpoint <points>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let points = arguments.first().and_then(|points| points.parse::<i16>().ok()).unwrap_or(0);
        CommandOutcome { packets: vec![context.character.set_skill_points(points)], ..CommandOutcome::default() }
    }
}

/// `/setskill <skill vnum> <level>`: sets the level of a skill (original `do_setskill`).
struct SetSkill;

impl GameCommand for SetSkill {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::LOW_WIZARD
    }

    fn usage(&self) -> &'static str {
        "Syntax: setskill <skill vnum> <level>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let (Some(vnum), Some(level)) = (arguments.first().and_then(|vnum| vnum.parse::<u32>().ok()), arguments.get(1).and_then(|level| level.parse::<u8>().ok())) else { return CommandOutcome::message(self.usage()) };
        if context.tables.is_none_or(|tables| !tables.skills.contains_key(&vnum)) {
            return CommandOutcome::message("No such a skill by that name.");
        }
        CommandOutcome { packets: vec![context.character.set_skill_level_for_gm(vnum, level)], ..CommandOutcome::default() }
    }
}

/// `/mob <vnum> [count]` (short `/m`): monsters of the vnum appear around the game master (original `do_mob`).
/// They do not come back when they are killed.
struct SummonMonster;

impl GameCommand for SummonMonster {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::HIGH_WIZARD
    }

    fn usage(&self) -> &'static str {
        "Usage: mob <mob vnum> [count]"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(vnum) = arguments.first().and_then(|vnum| vnum.parse::<u32>().ok()) else { return CommandOutcome::message(self.usage()) };
        if !context.tables.is_some_and(|tables| tables.mobs.contains_key(&vnum)) {
            return CommandOutcome::message(format!("#{vnum} mob not exist by that vnum."));
        }
        let count = arguments.get(1).and_then(|count| count.parse::<u32>().ok()).unwrap_or(1).clamp(1, MAX_SUMMONED_MONSTERS);
        CommandOutcome { summon: Some(MonsterSummon { vnum, count }), ..CommandOutcome::default() }
    }
}

/// `/restart_here` and `/restart_town`: what the dialog of a dead player sends (original `do_restart`). The
/// character gets full health back, either where it fell or in the town of its map. The death penalty
/// (experience loss) is not ported yet.
struct Restart {
    at_town: bool,
}

impl GameCommand for Restart {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: restart_here | restart_town"
    }

    fn run(&self, context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        let character = &mut *context.character;
        let close_window = chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, character.empire(), "CloseRestartWindow");
        // The dialog can also be closed by a living character: nothing else happens then.
        if !character.vitals.is_dead() {
            return CommandOutcome { packets: vec![close_window], ..CommandOutcome::default() };
        }
        // Not yet: tell how many seconds are left (original `[LS;516;<seconds>]`).
        let delay = if self.at_town { RESTART_TOWN_DELAY } else { RESTART_HERE_DELAY };
        if let Some(dead_for) = character.vitals.time_since_death().filter(|dead_for| *dead_for < delay) {
            let seconds_left = (delay - dead_for).as_secs_f32().ceil() as u32;
            return CommandOutcome::message(format!("[LS;516;{seconds_left}]"));
        }
        let hit_points = REVIVE_HIT_POINTS.min(character.vitals.snapshot().max_hit_points).max(1);
        character.vitals.revive(hit_points, REVIVE_PROTECTION);
        let packets = vec![close_window, character.hit_points_change_packet(hit_points, hit_points)];
        let mut warp = None;
        if self.at_town {
            let (x, y, _) = character.position();
            warp = context.regions.region_containing(x, y).map(|region| WarpPlace::shared(region.spawn.0, region.spawn.1));
        } else {
            // The character is shown again where it fell. Its own removal makes the client forget everything in
            // sight, so the world sends the neighbourhood again (`refresh_view`).
            let mut reappear = hyunasf_protocol::generated::game_to_client::CharacterDelete { header: hyunasf_protocol::generated::headers::game_to_client::CHARACTER_DEL, id: character.vid() }.to_wire_bytes();
            reappear.extend(character.appearance_packets());
            context.world.refresh_view(character.vid(), reappear);
        }
        CommandOutcome { packets, warp, revived: true, ..CommandOutcome::default() }
    }
}

/// `/clap`, `/dance1`, `/kiss <name>`...: the character shows an emotion (original `do_emotion`). Everybody who
/// sees it gets the command line their client plays the motion for.
struct ActEmotion {
    kind: &'static EmotionKind,
}

impl GameCommand for ActEmotion {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: <emotion> [player name]"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let character = &*context.character;
        let refuse = |refusal: EmotionRefusal| refusal.line().map_or_else(CommandOutcome::default, CommandOutcome::message);
        if character.is_riding() {
            return refuse(EmotionRefusal::OnAMount);
        }
        // Original `CHARACTER_CanEmotion`, as far as this service goes: wedding maps are not here yet.
        if context.emotions.is_mask_required && !emotions::EMOTION_MASK_ITEM_VNUMS.into_iter().any(|vnum| character.wears_unique_item(vnum)) {
            return refuse(EmotionRefusal::MaskNeeded);
        }
        let (x, y, _) = character.position();
        let actor = EmotionActor { vid: character.vid(), x, y, is_male: equipment::is_male(character.job_index()), is_riding: false };
        // A partner is whoever of that name the character sees; its sex is known once its connection told its race.
        let partner = arguments.first().and_then(|name| context.world.player_in_sight(actor.vid, name)).map(|seen| EmotionActor { vid: seen.vid, x: seen.x, y: seen.y, is_male: seen.race.is_some_and(equipment::is_male), is_riding: seen.is_riding });
        match emotions::act(self.kind, actor, partner, &context.emotions.consents) {
            Ok(line) => CommandOutcome { packets_around: vec![chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, &line)], ..CommandOutcome::default() },
            Err(refusal) => refuse(refusal),
        }
    }
}

/// `/emotion_allow <vid>`: the character lets the player with this VID show emotions for two with it (original
/// `do_emotion_allow`; the client sends it from the board of the player it has selected).
struct AllowEmotion;

impl GameCommand for AllowEmotion {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: emotion_allow <vid>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        // Like the original, a missing argument says nothing.
        if let Some(partner_vid) = arguments.first().and_then(|vid| vid.parse::<u32>().ok()) {
            context.emotions.consents.agree(context.character.vid(), partner_vid);
        }
        CommandOutcome::default()
    }
}

/// `/dragon_soul activate <0|1>`, `/dragon_soul deactivate`: a deck of dragon soul stones starts or stops (original
/// `do_dragon_soul`; the client's window sends it). Only the first letter of the word counts, as in the original.
struct DragonSoulDeck;

impl GameCommand for DragonSoulDeck {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: dragon_soul activate <deck> | deactivate"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(tables) = context.tables else { return CommandOutcome::default() };
        let change = match arguments.first().and_then(|word| word.chars().next()) {
            Some('a') => {
                // The original read whatever is no number as deck 0.
                let deck = arguments.get(1).and_then(|deck| deck.parse().ok()).unwrap_or(0);
                context.character.activate_deck(deck, tables)
            }
            Some('d') => context.character.deactivate_decks(tables),
            _ => return CommandOutcome::default(),
        };
        CommandOutcome { item_change: Some(change), ..CommandOutcome::default() }
    }
}

/// `/collect_special_items`: moves the books, stones, costumes and the like from the bag onto their special pages (HyunaSF's
/// own; the button of the special inventory window sends it).
struct CollectSpecialItems;

impl GameCommand for CollectSpecialItems {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: collect_special_items"
    }

    fn run(&self, context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        CommandOutcome { item_change: Some(context.character.collect_special_items(context.item_ids, context.tables)), ..CommandOutcome::default() }
    }
}

/// `/sort_extra_inventory <pages> <order>`: puts the items of the bag (pages 0) or of special pages in order (original
/// `do_sort_extra_inventory`; the "arrange automatically" button of the inventory window sends `0 0`).
struct SortInventory;

impl GameCommand for SortInventory {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: sort_extra_inventory <pages> <order>"
    }

    fn moves_items(&self) -> bool {
        true
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        // The original says nothing when one is missing. There is only one order.
        let [pages, order, ..] = arguments else { return CommandOutcome::default() };
        let (Ok(pages), Ok(inventory_sorting::SORT_BY_TYPE)) = (pages.parse::<u8>(), order.parse::<u8>()) else { return CommandOutcome::default() };
        let change = context.character.sort_inventory(inventory_sorting::cells_of_type(pages), Instant::now(), context.tables);
        CommandOutcome { item_change: Some(change), ..CommandOutcome::default() }
    }
}

/// `/ds_list`: the stones in the stone inventory with their cells and ids (original `do_ds_list`, open to everybody).
struct ListDragonSouls;

impl GameCommand for ListDragonSouls {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: ds_list"
    }

    fn run(&self, context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        let empire = context.character.empire();
        // The names go out as the bytes of the item table (windows-1254).
        let packets = context.character.stone_list(context.tables).iter().map(|line| chat::chat_packet_bytes(chat::CHAT_TYPE_INFO, 0, empire, line)).collect();
        CommandOutcome { packets, ..CommandOutcome::default() }
    }
}

/// `/ride`: gets off the mount, or on the one that walks beside the character, or on the first one it carries (original `do_ride`; the client sends it for
/// Ctrl+G). The horse of the stable, which the original rides first, is not in this service yet.
struct Ride;

impl GameCommand for Ride {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: ride"
    }

    fn run(&self, context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        let character = &mut *context.character;
        if character.vitals.is_dead() {
            return CommandOutcome::default();
        }
        let change = if character.is_riding() { Some(character.dismount(context.tables)) } else { character.ride_mount(context.tables) };
        match change {
            Some(change) => CommandOutcome { item_change: Some(change), ..CommandOutcome::default() },
            None => CommandOutcome::message(mounts::LOCALE_NOTHING_TO_RIDE),
        }
    }
}

/// `/unmount`: gets off the mount (original `do_unmount`); nothing happens on foot.
struct Unmount;

impl GameCommand for Unmount {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: unmount"
    }

    fn run(&self, context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        CommandOutcome { item_change: Some(context.character.dismount(context.tables)), ..CommandOutcome::default() }
    }
}

/// `/setblockmode <number>`: what the player refuses from others, as the options window sends it (original
/// `do_setblockmode`).
struct SetBlockMode;

impl GameCommand for SetBlockMode {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: setblockmode <number>"
    }

    fn run(&self, context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        let Some(bits) = arguments.first().and_then(|number| number.parse().ok()) else { return CommandOutcome::message(self.usage()) };
        BlockMode(bits).store_in(&mut context.character.quests);
        CommandOutcome { block_mode_changed: true, ..CommandOutcome::default() }
    }
}

/// `/ungroup`: the player leaves its party (original `do_ungroup`).
struct LeaveParty;

impl GameCommand for LeaveParty {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        "Usage: ungroup"
    }

    fn run(&self, _context: &mut CommandContext, _arguments: &[&str]) -> CommandOutcome {
        CommandOutcome { party: Some(PartyCommand::Leave), ..CommandOutcome::default() }
    }
}

/// `/party_request <vid>`, `/party_request_accept <vid>`, `/party_request_deny <vid>`: the client sends them for a
/// player who asks to be taken into a party (original `do_party_request` and its two answers).
struct PartyRequestCommand {
    usage: &'static str,
    request: fn(u32) -> PartyCommand,
}

impl GameCommand for PartyRequestCommand {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        self.usage
    }

    fn run(&self, _context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        // The original does nothing without a number.
        CommandOutcome { party: arguments.first().and_then(|vid| vid.parse().ok()).map(self.request), ..CommandOutcome::default() }
    }
}

/// The commands of the safebox and the mall (original `do_safebox_open`, `do_safebox_password`, `do_mall_open`, ...); the
/// windows of the client send them. A missing password is an empty one, which is refused like a wrong one.
struct UseStorage {
    usage: &'static str,
    request: fn(&[&str]) -> StorageRequest,
}

/// The word at `position` of the arguments, or an empty one.
fn word(arguments: &[&str], position: usize) -> String {
    arguments.get(position).copied().unwrap_or_default().to_string()
}

impl GameCommand for UseStorage {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        self.usage
    }

    fn run(&self, _context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        CommandOutcome { storage: Some((self.request)(arguments)), ..CommandOutcome::default() }
    }
}

/// The commands of the wardrobe (HyunaSF, [`crate::wardrobe`]); the window of the client sends them.
struct UseWardrobe {
    usage: &'static str,
    request: fn(&[&str]) -> Result<WardrobeCommand, WardrobeRefusal>,
}

impl GameCommand for UseWardrobe {
    fn minimum_level(&self) -> GmLevel {
        GmLevel::PLAYER
    }

    fn usage(&self) -> &'static str {
        self.usage
    }

    fn run(&self, _context: &mut CommandContext, arguments: &[&str]) -> CommandOutcome {
        CommandOutcome { wardrobe: Some((self.request)(arguments)), ..CommandOutcome::default() }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/commands.rs"]
mod tests;
