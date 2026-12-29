//! Brings the world to life: once the db service delivered the mob tables, every map of this core is filled
//! with its monsters and NPCs, and a tick loop keeps the wandering ones moving.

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
use crate::drop_tables::DropTables;
use crate::treasure_chests::{TREASURE_CHESTS_FILE_NAME, TreasureChests};
use crate::population::SpawnCatalog;
use crate::spawn_planner::plan_spawns;
use crate::event_log;
use crate::service_context::ServiceContext;
use crate::spawn_rules::{MobGroups, SpawnRule, parse_spawn_file};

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
    let data_dir = data_dir.clone();
    let (motions, without_run_motion) = tokio::task::spawn_blocking(move || MotionCatalog::load(&data_dir, &mobs)).await.unwrap_or_default();
    info!(motions = motions.len(), without_run_motion, "motion data loaded");
    context.population.lock().expect("population poisoned").set_catalog(SpawnCatalog { groups: groups.clone(), tables: Arc::clone(&tables), motions });
    let drops = load_drop_tables(&group_dir, &tables).await;
    info!(empty = drops.is_empty(), "drop tables loaded");
    let _ = context.drop_tables.set(drops);
    let chests = load_treasure_chests(&group_dir, &tables).await;
    info!(chests = chests.len(), "treasure chests loaded");
    let _ = context.treasure_chests.set(chests);
    info!(total = context.population.lock().expect("population poisoned").len(), "the world is populated");

    let mut ticker = tokio::time::interval(WORLD_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        let players = context.world.player_snapshots();
        context.population.lock().expect("population poisoned").tick(&context.world, now_ms(), || context.next_vid(), &players);
        let vanished = context.ground_items.lock().expect("ground items poisoned").tick(&context.world, now_ms());
        let now = event_log::unix_milliseconds();
        let records: Vec<LogRecord> = vanished.iter().filter_map(|item| event_log::vanished_from_ground(item, now)).map(|event| LogRecord::Event { event }).collect();
        if !records.is_empty() {
            context.db.send_frame(DbFrame { header: GAME_TO_DB_LOG, handle: 0, payload: Bytes::from(records.to_message_bytes()) });
        }
    }
}
