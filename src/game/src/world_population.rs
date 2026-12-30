//! Brings the world to life: once the db service delivered the mob tables, every map of this core is filled
//! with its monsters and NPCs, and a tick loop keeps the wandering ones moving.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::game_events::LogRecord;
use hyunasf_protocol::game_events::headers::GAME_TO_DB_LOG;
use hyunasf_protocol::message_codec::MessageCodec;
use tracing::{info, warn};

use crate::connection::now_ms;
use crate::motion_data::MotionCatalog;
use crate::chat::{self, CHAT_TYPE_NOTICE};
use crate::drop_tables::DropTables;
use crate::dungeon_catalog::{DUNGEON_FILE_NAME, DungeonCatalog, dungeon_spawns};
use crate::dungeon_runs::DungeonStep;
use crate::map_regions::MapRegions;
use crate::treasure_chests::{TREASURE_CHESTS_FILE_NAME, TreasureChests};
use crate::population::SpawnCatalog;
use crate::spawn_planner::plan_spawns;
use crate::event_log;
use crate::service_context::ServiceContext;
use crate::spawn_rules::{MobGroups, SpawnRule, parse_spawn_file};
use crate::world::{PlayerEvent, PlayerSnapshot};

/// The spawn files of a map folder, in the order the original loaded them.
const SPAWN_FILES: [&str; 4] = ["regen.txt", "npc.txt", "boss.txt", "stone.txt"];
/// How often the world beats: monsters think this often (fights need a finer beat than wandering did).
pub const WORLD_TICK: Duration = Duration::from_millis(100);

/// Reads a text file of the original data (latin1 in places); a missing file is simply empty.
async fn read_text(path: &Path) -> String {
    tokio::fs::read(path).await.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

/// Reads a file of the original data as text where every byte is one character (the files are in an Asian code
/// page; names are compared as bytes later, numbers and tabs read as usual).
async fn read_latin1(path: &Path) -> String {
    tokio::fs::read(path).await.map(|bytes| bytes.iter().map(|byte| char::from(*byte)).collect()).unwrap_or_default()
}

/// Finds the item a field of the group files names: a vnum or the item's original name.
fn item_resolver(tables: &crate::boot_tables::BootTables) -> impl Fn(&str) -> Option<u32> + '_ {
    let by_name: std::collections::HashMap<Vec<u8>, u32> = tables.items.values().map(|item| (item.name.as_bytes().to_vec(), item.vnum)).collect();
    move |field: &str| {
        if let Some(vnum) = field.parse::<u32>().ok().filter(|vnum| tables.item(*vnum).is_some()) {
            return Some(vnum);
        }
        let bytes: Vec<u8> = field.chars().map(|character| character as u32 as u8).collect();
        by_name.get(&bytes).copied()
    }
}

/// Reads what the chests hold (`special_item_group.txt`).
async fn load_treasure_chests(group_dir: &Path, tables: &crate::boot_tables::BootTables) -> TreasureChests {
    let text = read_latin1(&group_dir.join(TREASURE_CHESTS_FILE_NAME)).await;
    let (chests, problems) = TreasureChests::parse(&text, &item_resolver(tables));
    for problem in problems {
        warn!(problem, "a row of the treasure chests is left out");
    }
    chests
}

/// Reads the drop data (`mob_drop_item.txt`, `etc_drop_item.txt`).
async fn load_drop_tables(group_dir: &Path, tables: &crate::boot_tables::BootTables) -> DropTables {
    let (mob_drops, etc_drops) = (read_latin1(&group_dir.join("mob_drop_item.txt")).await, read_latin1(&group_dir.join("etc_drop_item.txt")).await);
    let resolve = item_resolver(tables);
    let (drops, skipped) = DropTables::parse(&mob_drops, &etc_drops, &resolve);
    if !skipped.is_empty() {
        warn!(count = skipped.len(), "drop lines name items that do not exist, they are skipped");
    }
    drops
}

/// Reads `group.txt` and `group_group.txt`.
pub async fn load_groups(group_dir: &Path) -> MobGroups {
    let mut groups = MobGroups::default();
    groups.parse_groups(&read_text(&group_dir.join("group.txt")).await);
    groups.parse_group_groups(&read_text(&group_dir.join("group_group.txt")).await);
    groups
}

/// The rules of all spawn files of one map folder.
async fn load_map_rules(map_dir: &Path, map_name: &str, map_base: (i32, i32)) -> Vec<SpawnRule> {
    let mut rules = Vec::new();
    for file in SPAWN_FILES {
        let (file_rules, skipped) = parse_spawn_file(&read_text(&map_dir.join(map_name).join(file)).await, map_base);
        for line in skipped {
            warn!(map = map_name, file, line, "cannot read the spawn line, it is skipped");
        }
        rules.extend(file_rules);
    }
    rules
}

/// Reads the dungeons and their monsters.
pub async fn load_dungeons(group_dir: &Path, data_dir: &Path, regions: &MapRegions) -> DungeonCatalog {
    let (mut catalog, problems) = DungeonCatalog::parse(&read_text(&group_dir.join(DUNGEON_FILE_NAME)).await);
    for problem in problems {
        warn!(problem, "a dungeon is left out");
    }
    let spawn_files: Vec<(u32, i32, String)> = catalog.dungeons().map(|dungeon| (dungeon.boss_vnum, dungeon.entrance.map_index, dungeon.spawn_file.clone())).collect();
    for (boss_vnum, map_index, file) in spawn_files {
        let Some(region) = regions.region(map_index) else {
            warn!(boss_vnum, map_index, "the map of the dungeon has no region, it stays empty");
            continue;
        };
        let (rules, skipped) = parse_spawn_file(&read_text(&data_dir.join(&file)).await, (region.start_x, region.start_y));
        for line in skipped {
            warn!(file, line, "cannot read the spawn line of a dungeon, it is skipped");
        }
        if !rules.iter().any(|rule| rule.vnum == boss_vnum) {
            warn!(boss_vnum, file, "the monsters of the dungeon do not have its boss: it only ends with its time");
        }
        catalog.set_spawns(boss_vnum, dungeon_spawns(rules));
    }
    catalog
}

/// Spawns everything and then ticks forever; meant to run as a task next to the listeners.
pub async fn run_population(context: Arc<ServiceContext>, map_dir: std::path::PathBuf, group_dir: std::path::PathBuf, data_dir: std::path::PathBuf, allowed_maps: Vec<i32>) {
    let tables = context.tables.wait_for_tables().await;
    let groups = load_groups(&group_dir).await;
    info!(groups = groups.group_count(), "mob groups loaded");

    let mut random = fastrand::Rng::new();
    for map_index in allowed_maps {
        let Some(region) = context.regions.region(map_index) else {
            warn!(map_index, "the map has no region, nothing spawns there");
            continue;
        };
        let rules = load_map_rules(&map_dir, &region.name, (region.start_x, region.start_y)).await;
        let (planned, unknown) = plan_spawns(&rules, &groups, &tables.mobs, &mut random);
        if !unknown.is_empty() {
            warn!(map = %region.name, ?unknown, "spawn rules name vnums that do not exist");
        }
        context.population.lock().expect("population poisoned").spawn_map(&context.world, map_index, &planned, &tables.mobs, now_ms(), || context.next_vid());
        info!(map = %region.name, spawned = planned.len(), "map populated");
    }
    // Real running speeds and attack times from the motion data (a blocking read at boot).
    let mobs = tables.mobs.clone();
    let motion_dir = data_dir.clone();
    let (motions, without_run_motion) = tokio::task::spawn_blocking(move || MotionCatalog::load(&motion_dir, &mobs)).await.unwrap_or_default();
    info!(motions = motions.len(), without_run_motion, "motion data loaded");
    context.population.lock().expect("population poisoned").set_catalog(SpawnCatalog { groups: groups.clone(), tables: Arc::clone(&tables), motions });
    let drops = load_drop_tables(&group_dir, &tables).await;
    info!(empty = drops.is_empty(), "drop tables loaded");
    let _ = context.drop_tables.set(drops);
    let chests = load_treasure_chests(&group_dir, &tables).await;
    info!(chests = chests.len(), "treasure chests loaded");
    let _ = context.treasure_chests.set(chests);
    let dungeons = load_dungeons(&group_dir, &data_dir, &context.regions).await;
    info!(dungeons = dungeons.dungeons().count(), "dungeons loaded");
    let _ = context.dungeons.set(dungeons);
    info!(total = context.population.lock().expect("population poisoned").len(), "the world is populated");

    let mut ticker = tokio::time::interval(WORLD_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        beat(&context, now_ms());
    }
}

/// Ends the visits whose boss fell or whose time is up. What the players have to do goes to their connections.
fn run_dungeons(context: &ServiceContext, now_ms: u32, players: &[PlayerSnapshot]) {
    let fallen = context.population.lock().expect("population poisoned").take_fallen();
    let steps: Vec<DungeonStep> = {
        let mut runs = context.dungeon_runs.lock().expect("dungeon runs poisoned");
        let mut steps: Vec<DungeonStep> = fallen.iter().flat_map(|monster| runs.monster_fell(monster.map_index, monster.vnum, now_ms)).collect();
        steps.extend(runs.tick(now_ms));
        steps
    };
    for step in steps {
        let inside = |instance: i32| players.iter().filter(move |player| player.map_index == instance).map(|player| player.vid);
        match step {
            DungeonStep::Announce { instance, notice } => {
                info!(instance, notice, "dungeon");
                inside(instance).for_each(|vid| context.world.send_to(vid, chat::chat_packet(CHAT_TYPE_NOTICE, 0, 0, notice)));
            }
            DungeonStep::RecordCompletion { instance, boss_vnum, seconds } => inside(instance).for_each(|vid| context.world.notify(vid, PlayerEvent::DungeonCleared { boss_vnum, seconds })),
            DungeonStep::RemoveMonsters { instance } => {
                context.population.lock().expect("population poisoned").clear_map(&context.world, instance);
            }
            DungeonStep::SendEverybodyOut { instance } => inside(instance).for_each(|vid| context.world.notify(vid, PlayerEvent::LeaveInstance { instance })),
        }
    }
}

/// One beat of the world: monsters act, dungeons end, what lies on the ground too long vanishes and private maps nobody is in any more
/// are cleared away.
pub fn beat(context: &ServiceContext, now_ms: u32) {
    let players = context.world.player_snapshots();
    context.population.lock().expect("population poisoned").tick(&context.world, now_ms, || context.next_vid(), &players);
    run_dungeons(context, now_ms, &players);
    let mut vanished = context.ground_items.lock().expect("ground items poisoned").tick(&context.world, now_ms);
    let occupied: HashSet<i32> = players.iter().map(|player| player.map_index).collect();
    let closed = context.map_instances.lock().expect("map instances poisoned").tick(now_ms, &occupied);
    for instance in closed {
        let monsters = context.population.lock().expect("population poisoned").forget_map(&context.world, instance);
        context.dungeon_runs.lock().expect("dungeon runs poisoned").forget(instance);
        let items = context.ground_items.lock().expect("ground items poisoned").clear_map(&context.world, instance);
        info!(instance, monsters, items = items.len(), "an empty private map was cleared away");
        vanished.extend(items);
    }
    let now = event_log::unix_milliseconds();
    let records: Vec<LogRecord> = vanished.iter().filter_map(|item| event_log::vanished_from_ground(item, now)).map(|event| LogRecord::Event { event }).collect();
    if !records.is_empty() {
        context.db.send_frame(DbFrame { header: GAME_TO_DB_LOG, handle: 0, payload: Bytes::from(records.to_message_bytes()) });
    }
}
