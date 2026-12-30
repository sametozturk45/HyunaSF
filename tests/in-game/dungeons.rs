//! The dungeons of the dungeon window: `/dungeon_info create` opens a private map with monsters, the price is paid then,
//! and the fall of the boss or the end of the time sends everybody out.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::session::PlayedCharacter;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::combat::HitOutcome;
use hyunasf_game_service::connection::now_ms;
use hyunasf_game_service::dungeon_catalog::{DungeonCatalog, dungeon_spawns};
use hyunasf_game_service::management::OrderReply;
use hyunasf_game_service::map_instances::EMPTY_INSTANCE_LIFETIME_MS;
use hyunasf_game_service::motion_data::MotionCatalog;
use hyunasf_game_service::population::{SpawnCatalog, credit_kill};
use hyunasf_game_service::spawn_rules::{MobGroups, parse_spawn_file};
use hyunasf_game_service::world::PlayerEvent;
use hyunasf_game_service::world_population::{beat, load_dungeons};
use hyunasf_game_service::point_types::POINT_GOLD;
use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEARABLE_WEAPON};
use hyunasf_protocol::management::CharacterOrder;
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable, QuestTable};
use tokio::sync::mpsc::UnboundedReceiver;

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

const BOSS: u32 = 6191;
/// Asks for two of the items `neighbour` carries, and for a level nobody here has.
const HARD_BOSS: u32 = 6091;
/// Lies on a map of another core.
const FAR_BOSS: u32 = 1093;
const TICKET: u32 = 11;
const FIRST_COPY: i32 = 10_000;

fn dungeon(boss: u32, level: u32, map_index: i32, tickets: &str) -> String {
    format!(
        r#""{boss}": {{"name": "Nemere", "levelrange": [{level}, 1], "group": false, "cooldown": 3600, "ticket": {tickets}, "regen_file": "", "base_map_idx": 1, "base_x": 2000, "base_y": 3000,
        "map_idx": {map_index}, "x": 400, "y": 500, "dungeon_max_time": 600}}"#
    )
}

struct Dungeons {
    context: Arc<ServiceContext>,
    frames: UnboundedReceiver<DbFrame>,
}

impl Dungeons {
    /// `hero` is a game master, `neighbour` a player with three tickets.
    async fn open() -> Self {
        let (_client, context, frames) = connect_watching_the_db().await;
        // The ticket is a sword as well, so its owner can fight.
        let item = ItemTable { vnum: TICKET, size: 1, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
        let mut boss = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
        (boss.vnum, boss.max_hp, boss.level, boss.exp, boss.gold_min, boss.gold_max) = (BOSS, 1_000, 1, 50, 10, 10);
        let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
        context.tables.publish(BootTables { items: [(TICKET, item)].into(), mobs: [(BOSS, boss)].into(), admins: vec![admin], ..BootTables::default() });
        let catalog = SpawnCatalog { groups: MobGroups::default(), tables: context.tables.current().unwrap(), motions: MotionCatalog::default() };
        context.population.lock().unwrap().set_catalog(catalog);

        let text = format!("{{{}, {}, {}}}", dungeon(BOSS, 1, 1, "[[11, 2]]"), dungeon(HARD_BOSS, 75, 1, "[]"), dungeon(FAR_BOSS, 1, 66, "[]"));
        let (mut dungeons, problems) = DungeonCatalog::parse(&text);
        assert_eq!(problems, Vec::<String>::new());
        dungeons.set_spawns(BOSS, dungeon_spawns(parse_spawn_file("m 6 5 1 1 0 0 3600s 100 1 6191", (0, 0)).0));
        assert!(context.dungeons.set(dungeons).is_ok());
        Self { context, frames }
    }

    /// Enters the game with `gold` in the purse (the characters of the fake db are poor).
    async fn enter(&self, login: &str, gold: Option<u32>) -> CoreConnection {
        let (mut connection, character) = enter_game_as_core_with(&self.context, login).await;
        if let Some(gold) = gold {
            let reply = OrderReply::new(self.context.db.clone(), 1);
            let order = Box::new(CharacterOrder::SetMoney { gold: Some(gold), cheque: None });
            self.context.world.notify(character.vid, PlayerEvent::Management { order, reply });
            wait_for_event(&mut connection, |event| matches!(event, ServerEvent::PlayerPoints(points) if points.points[POINT_GOLD] == i64::from(gold)).then_some(())).await;
        }
        connection
    }

    /// Follows the warp the last command brought and returns where the player came into the world.
    async fn follow_warp(&self, mut connection: CoreConnection, login: &str) -> (CoreConnection, PlayedCharacter, (i32, i32, i32)) {
        wait_for_event(&mut connection, |event| matches!(event, ServerEvent::Warped { .. }).then_some(())).await;
        drop(connection);
        let (connection, character) = enter_game_as_core_with(&self.context, login).await;
        let entered = async {
            loop {
                if let Some(place) = self.context.world.place_of_player(character.vid) {
                    return (place.map_index, place.x, place.y);
                }
                tokio::task::yield_now().await;
            }
        };
        let place = tokio::time::timeout(std::time::Duration::from_secs(10), entered).await.expect("the player never came into the world");
        (connection, character, place)
    }

    /// The player beats the boss of the first dungeon with one hit. Returns whether it earned anything with that.
    fn beat_boss(&self, player_vid: u32) -> bool {
        let mut population = self.context.population.lock().unwrap();
        let boss = population.find_by_vnum(BOSS, FIRST_COPY).expect("the boss is not there");
        let report = population.hit(&self.context.world, boss, player_vid, &HitOutcome { damage: 1_000_000, ..HitOutcome::default() }, now_ms(), || self.context.next_vid()).unwrap();
        let kill = report.kill.expect("the boss stands");
        credit_kill(&self.context.world, &self.context.parties, &kill);
        !kill.damage_by_player.is_empty()
    }

    /// The quest flags stored so far; the last value of each.
    fn stored_flags(&mut self) -> std::collections::BTreeMap<String, i32> {
        let mut flags = std::collections::BTreeMap::new();
        while let Ok(frame) = self.frames.try_recv() {
            let mut rows = if frame.header == game_to_db::QUEST_SAVE { &frame.payload[..] } else { &[] };
            while !rows.is_empty() {
                let row = QuestTable::decode(&mut rows).unwrap();
                flags.insert(format!("{}.{}", row.name.to_text_lossy(), row.state.to_text_lossy()), row.value);
            }
        }
        flags
    }

    fn copies(&self) -> usize {
        self.context.map_instances.lock().unwrap().count_of(1)
    }
}

async fn say(connection: &mut CoreConnection, line: &str) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, line)).await.unwrap();
}

async fn next_line(connection: &mut CoreConnection, kind: u8) -> String {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == kind => Some(message.text),
        _ => None,
    })
    .await
}

/// Asks for a dungeon and returns what is said after "Request sent.".
async fn ask(connection: &mut CoreConnection, line: &str) -> String {
    say(connection, line).await;
    assert_eq!(next_line(connection, chat::CHAT_TYPE_INFO).await, "[LS;4095]");
    next_line(connection, chat::CHAT_TYPE_INFO).await
}

#[tokio::test]
async fn a_visit_is_paid_ends_with_the_boss_and_leads_to_the_exit_of_the_dungeon() {
    let mut dungeons = Dungeons::open().await;
    let mut neighbour = dungeons.enter(NEIGHBOUR_NAME, Some(250_007)).await;
    dungeons.stored_flags();
    say(&mut neighbour, &format!("/dungeon_info create {BOSS} 0")).await;
    let (mut neighbour, character, place) = dungeons.follow_warp(neighbour, NEIGHBOUR_NAME).await;
    assert_eq!(place, (FIRST_COPY, 400, 500));

    // The purse, two of the three tickets and the time of the next visit were stored on the way.
    let (mut gold, mut tickets, mut cooldown) = (None, None, None);
    while let Ok(frame) = dungeons.frames.try_recv() {
        match frame.header {
            game_to_db::PLAYER_SAVE => gold = Some(PlayerTable::decode(&mut &frame.payload[..]).unwrap().gold),
            game_to_db::ITEM_SAVE => tickets = Some(PlayerItem::decode(&mut &frame.payload[..]).unwrap().count),
            game_to_db::QUEST_SAVE => cooldown = Some(QuestTable::decode(&mut &frame.payload[..]).unwrap()),
            _ => {}
        }
    }
    assert_eq!((gold, tickets), (Some(7), Some(1)));
    let cooldown = cooldown.expect("no time of the next visit");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i32;
    assert_eq!(cooldown.state.to_text_lossy(), format!("{BOSS}_cooldown"));
    assert!((now + 3_590..=now + 3_600).contains(&cooldown.value), "{} is not an hour after {now}", cooldown.value);

    let start = now_ms();
    assert!(dungeons.beat_boss(character.vid));
    beat(&dungeons.context, start.wrapping_add(42_000));
    assert_eq!(next_line(&mut neighbour, chat::CHAT_TYPE_NOTICE).await, "Dungeon clear. Exit in 15 seconds.");
    beat(&dungeons.context, start.wrapping_add(42_000 + 14_999));
    say(&mut neighbour, "still here").await;
    next_line(&mut neighbour, chat::CHAT_TYPE_TALKING).await;
    assert!(dungeons.context.world.place_of_player(character.vid).is_some());
    beat(&dungeons.context, start.wrapping_add(42_000 + 15_000));
    let (_neighbour, _, place) = dungeons.follow_warp(neighbour, NEIGHBOUR_NAME).await;
    assert_eq!(place, (1, 2_000, 3_000), "it comes out where the dungeon says, not where it went in");
    let flags = dungeons.stored_flags();
    assert_eq!(flags.get("dungeon.6191_completed"), Some(&1));
    assert!((41..=43).contains(flags.get("dungeon.6191_fastest").unwrap()), "{flags:?}");
}

#[tokio::test]
async fn whoever_may_not_go_in_reads_why_and_pays_nothing() {
    let dungeons = Dungeons::open().await;
    let mut poor = dungeons.enter(NEIGHBOUR_NAME, None).await;
    assert_eq!(ask(&mut poor, &format!("/dungeon_info create {BOSS} 0")).await, "[LS;4099]");
    say(&mut poor, &format!("/dungeon_info create {BOSS} 0")).await;
    assert_eq!(next_line(&mut poor, chat::CHAT_TYPE_INFO).await, "[LS;4097;5]", "not twice in five seconds");
    drop(poor);

    let mut weak = dungeons.enter(NEIGHBOUR_NAME, Some(300_000)).await;
    assert_eq!(ask(&mut weak, &format!("/dungeon_info create {HARD_BOSS} 0")).await, "[LS;4087;75;99]");
    drop(weak);

    assert_eq!(dungeons.copies(), 0);
}

#[tokio::test]
async fn the_dungeon_of_another_core_is_refused_before_anything_is_paid() {
    let mut dungeons = Dungeons::open().await;
    let mut other_core = hyunasf_protocol::generated::tables::MapLocation { channel: 1, host: FixedCString::from_text("10.1.2.3"), port: 30005, ..Default::default() };
    other_core.maps[0] = 66;
    dungeons.context.locations.insert(&other_core);
    let mut neighbour = dungeons.enter(NEIGHBOUR_NAME, Some(300_000)).await;
    assert_eq!(ask(&mut neighbour, &format!("/dungeon_info create {FAR_BOSS} 0")).await, "This dungeon cannot be opened from here.");
    drop(neighbour);
    let stored = async {
        loop {
            let frame = dungeons.frames.recv().await.unwrap();
            if frame.header == game_to_db::LOGOUT {
                return;
            }
            if frame.header == game_to_db::PLAYER_SAVE {
                assert_eq!(PlayerTable::decode(&mut &frame.payload[..]).unwrap().gold, 300_000);
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), stored).await.expect("the player never left");
}

#[tokio::test]
async fn only_game_masters_try_a_dungeon_out() {
    let dungeons = Dungeons::open().await;
    let mut neighbour = dungeons.enter(NEIGHBOUR_NAME, Some(300_000)).await;
    say(&mut neighbour, &format!("/dungeon_info create {BOSS} 1")).await;
    assert_eq!(next_line(&mut neighbour, chat::CHAT_TYPE_INFO).await, "There is no such command.");
    assert_eq!(dungeons.copies(), 0);
}

#[tokio::test]
async fn when_the_time_is_up_the_monsters_vanish_and_the_visit_is_over() {
    let dungeons = Dungeons::open().await;
    let mut neighbour = dungeons.enter(NEIGHBOUR_NAME, Some(250_000)).await;
    say(&mut neighbour, &format!("/dungeon_info create {BOSS} 0")).await;
    let (mut neighbour, _, _) = dungeons.follow_warp(neighbour, NEIGHBOUR_NAME).await;
    let start = now_ms();
    assert!(dungeons.context.population.lock().unwrap().find_by_vnum(BOSS, FIRST_COPY).is_some());
    beat(&dungeons.context, start.wrapping_add(600_000));
    assert_eq!(next_line(&mut neighbour, chat::CHAT_TYPE_NOTICE).await, "Dungeon max time is done. You will sended to outside in 5sec.");
    assert!(dungeons.context.population.lock().unwrap().is_empty());
    beat(&dungeons.context, start.wrapping_add(610_000));
    let (_neighbour, _, place) = dungeons.follow_warp(neighbour, NEIGHBOUR_NAME).await;
    assert_eq!(place, (1, 2_000, 3_000));

    // Nobody comes back: nothing of the visit is left.
    beat(&dungeons.context, start.wrapping_add(611_000));
    beat(&dungeons.context, start.wrapping_add(611_000 + EMPTY_INSTANCE_LIFETIME_MS));
    assert_eq!((dungeons.copies(), dungeons.context.dungeon_runs.lock().unwrap().run_in(FIRST_COPY)), (0, None));
}

#[tokio::test]
async fn whoever_leaves_the_game_inside_wakes_up_at_the_exit_of_the_dungeon() {
    let mut dungeons = Dungeons::open().await;
    let mut neighbour = dungeons.enter(NEIGHBOUR_NAME, Some(250_000)).await;
    say(&mut neighbour, &format!("/dungeon_info create {BOSS} 0")).await;
    let (neighbour, _, _) = dungeons.follow_warp(neighbour, NEIGHBOUR_NAME).await;
    drop(neighbour);
    let stored = async {
        loop {
            let frame = dungeons.frames.recv().await.unwrap();
            if frame.header == game_to_db::PLAYER_SAVE {
                let table = PlayerTable::decode(&mut &frame.payload[..]).unwrap();
                if table.map_index == 1 && table.x == 2_000 {
                    return table.y;
                }
            }
        }
    };
    assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(10), stored).await.expect("the exit was never stored"), 3_000);
}

#[tokio::test]
async fn the_hardest_hit_against_the_boss_is_kept() {
    let mut dungeons = Dungeons::open().await;
    let mut hero = dungeons.enter("hero", None).await;
    say(&mut hero, &format!("/dungeon_info create {BOSS} 1")).await;
    let (mut hero, _, _) = dungeons.follow_warp(hero, "hero").await;
    let boss = dungeons.context.population.lock().unwrap().find_by_vnum(BOSS, FIRST_COPY).unwrap();
    hero.send(&item_use(1, 6)).await.unwrap();
    let attack = hyunasf_protocol::generated::client_to_game::Attack { header: client_to_game::ATTACK, vid: boss, ..Default::default() };
    hero.send(&attack.to_wire_bytes()).await.unwrap();
    let damage = wait_for_event(&mut hero, |event| match event {
        ServerEvent::Damaged { vid, damage, .. } if vid == boss => Some(damage),
        _ => None,
    })
    .await;
    assert!(damage > 0);
    drop(hero);
    let stored = async {
        loop {
            if let Some(kept) = dungeons.stored_flags().get("dungeon.6191_damage") {
                return *kept;
            }
            tokio::task::yield_now().await;
        }
    };
    assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(10), stored).await.expect("the hit was never stored"), damage);
}

#[tokio::test]
async fn a_test_costs_a_game_master_nothing_and_brings_nothing() {
    let mut dungeons = Dungeons::open().await;
    let mut hero = dungeons.enter("hero", None).await;
    say(&mut hero, &format!("/dungeon_info create {BOSS} 1")).await;
    let (mut hero, character, place) = dungeons.follow_warp(hero, "hero").await;
    assert_eq!(place, (FIRST_COPY, 400, 500));
    assert_eq!(next_line(&mut hero, chat::CHAT_TYPE_NOTICE).await, "This is a test dungeon.");
    let start = now_ms();
    assert!(!dungeons.beat_boss(character.vid), "no experience and no drops");
    beat(&dungeons.context, start);
    assert_eq!(next_line(&mut hero, chat::CHAT_TYPE_NOTICE).await, "Test dungeon not has drop! You will send out in 5 sec.");
    beat(&dungeons.context, start.wrapping_add(5_000));
    let (_hero, _, place) = dungeons.follow_warp(hero, "hero").await;
    assert_eq!(place, (1, 2_000, 3_000));
    assert!(dungeons.stored_flags().keys().all(|flag| !flag.starts_with("dungeon.")), "a test leaves no record");
}

/// Every dungeon of the real data can be opened as far as the files go: it has its boss, and its monsters exist.
#[tokio::test]
async fn the_dungeons_of_the_real_data_are_complete() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/server");
    let regions = hyunasf_game_service::map_regions::MapRegions::load(&data.join("locale/map")).unwrap();
    let dungeons = load_dungeons(&data.join("locale"), &data.join("game"), &regions).await;
    let found: Vec<u32> = dungeons.dungeons().map(|dungeon| dungeon.boss_vnum).collect();
    assert_eq!(found, [1093, 2092, 2493, 2598, 6091, 6191, 8516]);
    for dungeon in dungeons.dungeons() {
        let spawns = dungeons.spawns_of(dungeon.boss_vnum);
        assert_eq!(spawns.iter().filter(|rule| rule.vnum == dungeon.boss_vnum).count(), 1, "{}", dungeon.name);
        assert!(spawns.iter().all(|rule| rule.respawn_seconds == 0));
        for place in [dungeon.entrance, dungeon.exit] {
            assert_eq!(regions.map_index_at(place.x, place.y), place.map_index, "{}", dungeon.name);
        }
    }
}
