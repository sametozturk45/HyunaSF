//! A player talks to an NPC of the original quest tree: chat menu, choices, answers (no network, a thread stands
//! in for the connection of the player).

use std::path::PathBuf;
use std::sync::{mpsc, Arc};

use hyunasf_game_service::player_character::PlayerCharacter;
use hyunasf_game_service::quest::engine::{QuestEngine, QuestPaths};
use hyunasf_game_service::quest::player_link::{PlayerAccess, PlayerLink, PlayerTask};
use hyunasf_game_service::quest::runtime::QuestRuntime;
use hyunasf_game_service::world::{PlayerProgress, World};
use hyunasf_protocol::generated::tables::{PlayerTable, QuestTable};
use hyunasf_protocol::wire::FixedCString;
use tokio::sync::mpsc::unbounded_channel;

const FISHER_VNUM: u32 = 9009;

fn locale_directory() -> Option<PathBuf> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/server/locale");
    directory.join("quest/questlib.lua").exists().then_some(directory)
}

/// A player with the given level and gold, served by a thread like a connection would.
struct FakePlayer {
    link: PlayerLink,
    sent: mpsc::Receiver<Vec<u8>>,
    thread: std::thread::JoinHandle<PlayerCharacter>,
}

impl FakePlayer {
    fn new(level: u8, gold: i32) -> Self {
        Self::with_quests(level, gold, &[])
    }

    fn with_quests(level: u8, gold: i32, rows: &[QuestTable]) -> Self {
        Self::with_table(PlayerTable { id: 7, level, gold, ..PlayerTable::default() }, rows)
    }

    fn with_table(table: PlayerTable, rows: &[QuestTable]) -> Self {
        Self::in_world(table, rows, Arc::default())
    }

    /// A player who can find the others of `world` (it does not have to be in there itself).
    fn in_world(table: PlayerTable, rows: &[QuestTable], world: Arc<World>) -> Self {
        let mut character = PlayerCharacter::new(1, table, 1);
        character.quests.load(rows);
        let (tasks, receiver) = unbounded_channel::<PlayerTask>();
        let (sender, sent) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut receiver = receiver;
            while let Some(task) = receiver.blocking_recv() {
                let mut access = PlayerAccess::new(&mut character, Default::default(), None, Default::default()).with_world(Arc::clone(&world));
                task(&mut access);
                for packet in access.packets {
                    let _ = sender.send(packet);
                }
            }
            character
        });
        Self { link: PlayerLink::new(7, tasks), sent, thread }
    }

    /// The text of the next dialogue page the client got.
    fn next_page(&self) -> String {
        // Posted packets are flushed by the next task; a round trip makes sure everything has arrived.
        self.link.run(|_| ());
        let packet = self.sent.try_recv().expect("a page was sent");
        let (skin, text) = (packet[3], &packet[6..]);
        format!("{skin}|{}", String::from_utf8_lossy(text))
    }

    fn finish(self) -> PlayerCharacter {
        drop(self.link);
        self.thread.join().unwrap()
    }
}

fn runtime() -> Option<QuestRuntime> {
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();
    let (engine, _) = QuestEngine::boot(&QuestPaths { locale_directory: locale_directory()? }).expect("the engine boots");
    Some(QuestRuntime::new(engine))
}

#[test]
fn clicking_the_fisher_offers_a_menu_and_a_choice_runs_its_script() {
    let Some(mut runtime) = runtime() else { return };
    let player = FakePlayer::new(10, 100);

    assert!(runtime.click(&player.link, 1, FISHER_VNUM, 0));
    let menu = player.next_page();
    println!("menu: {menu}");
    // Level 10 may start the fishing rod quest: its entry, the two entries of the fisher himself and the closing entry.
    assert!(menu.starts_with("1|[QUESTION 1;"), "{menu}");
    assert!(menu.contains("|3;") && menu.contains("|4;[LS;484]]"), "{menu}");

    // Entry 0 is the fishing rod quest: it asks yes or no.
    runtime.select(&player.link, 0);
    let question = player.next_page();
    println!("question: {question}");
    assert!(question.contains("[QUESTION 1;"), "{question}");

    // Yes, but with 100 gold the rod cannot be paid: the script says so and ends.
    runtime.select(&player.link, 0);
    let refusal = player.next_page();
    println!("refusal: {refusal}");
    assert!(refusal.ends_with("[DONE]"), "{refusal}");

    let character = player.finish();
    assert_eq!(character.gold(), 100);
    assert_eq!(character.quests.quest_state("buy_fishrod"), Some(0), "the player started the quest");
}

#[test]
fn a_low_level_player_only_gets_the_plain_entries_and_the_closing_entry_ends_the_dialogue() {
    let Some(mut runtime) = runtime() else { return };
    let player = FakePlayer::new(1, 0);
    assert!(runtime.click(&player.link, 1, FISHER_VNUM, 0));
    let menu = player.next_page();
    println!("menu: {menu}");
    assert!(menu.contains("[QUESTION 1;") && menu.contains("|3;[LS;484]]"), "{menu}");
    // The last entry closes the window.
    runtime.select(&player.link, 2);
    assert!(player.next_page().ends_with("[DONE]"));
    player.finish();
}

#[test]
fn logging_in_with_a_running_quest_puts_its_letter_in_the_quest_list() {
    let Some(mut runtime) = runtime() else { return };
    // The player is in the state "notify_event" of the fishing rod quest (the number is the state hash of the state file).
    let row = QuestTable { pid: 7, name: FixedCString::from_text("buy_fishrod"), state: FixedCString::from_text("__status"), value: 433_615_558 };
    let player = FakePlayer::with_quests(10, 100, &[row]);

    runtime.login(&player.link);
    player.link.run(|_| ());
    let packets: Vec<Vec<u8>> = std::iter::from_fn(|| player.sent.try_recv().ok()).collect();
    let headers: Vec<u8> = packets.iter().map(|packet| packet[0]).collect();
    println!("headers: {headers:?}");
    // The letter script sends the button page (no window), then the quest list entry with begin flag and title.
    // The letter script of the fishing rod quest sends the button page (no window), then the list entry with the begin
    // flag and the title. Other quests that start at login add their own packets around it.
    let script = hyunasf_protocol::generated::headers::game_to_client::SCRIPT;
    let quest_info = hyunasf_protocol::generated::headers::game_to_client::QUEST_INFO;
    let info_position = headers.windows(2).position(|pair| pair == [script, quest_info]).expect("a button page followed by a quest list entry") + 1;
    assert_eq!(packets[info_position][7] & 0b11, 0b11, "begin flag and title are sent");
    player.finish();
}

#[test]
fn a_new_character_gets_its_starter_gift_once_and_stays_at_level_one() {
    let Some(mut runtime) = runtime() else { return };
    // A shaman (race 7) that was just created.
    let player = FakePlayer::with_table(PlayerTable { id: 7, level: 1, job: 7, ..PlayerTable::default() }, &[]);
    runtime.login(&player.link);
    let character = player.finish();
    assert_eq!(character.level_value(), 1, "the original starter quest would lift new characters to level 5, this server does not");
    assert_eq!(character.quests.flag("give_basic_weapon.basic_weapon"), 1, "and marks the gift as given, so it comes only once");
}

#[test]
fn killing_the_target_monster_counts_down_the_quest_and_logout_runs_its_scripts() {
    let Some(mut runtime) = runtime() else { return };
    let (state, quest_index) = {
        let registry = runtime.engine().registry();
        let quest = registry.quest_index("questscroll1").expect("the quest exists");
        (registry.state_index(quest, "kill_mob").expect("it has a kill_mob state"), quest)
    };
    let row = |flag: &str, value: i32| QuestTable { pid: 7, name: FixedCString::from_text("questscroll1"), state: FixedCString::from_text(flag), value };
    let player = FakePlayer::with_quests(30, 0, &[row("__status", state), row("target", 101), row("count", 5)]);

    runtime.kill(&player.link, 101);
    runtime.kill(&player.link, 202); // another monster: no count
    runtime.logout(&player.link);
    let character = player.finish();
    assert_eq!(character.quests.flag("questscroll1.count"), 4, "one kill of the target counted (quest {quest_index})");
}

#[test]
fn giving_an_item_to_the_fisher_runs_his_take_script_with_that_item() {
    use hyunasf_game_service::quest::context::QuestItem;
    let Some(mut runtime) = runtime() else { return };
    let player = FakePlayer::new(10, 0);
    // An item the fisher does not take (below the fishing rods): he says so and the dialogue ends.
    runtime.take_item(&player.link, 1, FISHER_VNUM, QuestItem { vnum: 100, count: 1, ..QuestItem::default() });
    let page = player.next_page();
    println!("take: {page}");
    assert!(page.ends_with("[DONE]"), "{page}");
    player.finish();
}

#[test]
fn the_charm_changes_the_sex_after_the_player_agreed() {
    use hyunasf_game_service::quest::context::QuestItem;
    const CHARM: u32 = 71_048;
    let Some(mut runtime) = runtime() else { return };
    // The race is that of a warrior: 0 the man, 4 the woman. The second answer is "no".
    for (race, answer, expected) in [(0, 0, 4), (4, 0, 0), (0, 1, 0)] {
        let player = FakePlayer::with_table(PlayerTable { id: 7, level: 50, job: race, ..PlayerTable::default() }, &[]);
        runtime.use_item(&player.link, QuestItem { vnum: CHARM, count: 1, ..QuestItem::default() });
        drain_packets(&player);
        runtime.resume(&player.link);
        let question = player.next_page();
        assert!(question.contains("Dikkat!") && question.contains("[QUESTION "), "{question}");
        runtime.select(&player.link, answer);
        let last = player.next_page();
        assert!(last.ends_with("[DONE]"), "{last}");
        assert_eq!(player.finish().job_index(), expected);
    }

    let beginner = FakePlayer::with_table(PlayerTable { id: 7, level: 49, ..PlayerTable::default() }, &[]);
    runtime.use_item(&beginner.link, QuestItem { vnum: CHARM, count: 1, ..QuestItem::default() });
    assert!(beginner.next_page().ends_with("[DONE]"));
    assert_eq!(beginner.finish().job_index(), 0);
}

#[test]
fn the_patrol_reward_finishes_the_quest_although_it_names_a_quest_the_tree_does_not_have() {
    let Some(mut runtime) = runtime() else { return };
    let (quest_index, reward, complete) = {
        let registry = runtime.engine().registry();
        let quest = registry.quest_index("patrol_townaround").expect("the quest exists");
        (quest, registry.state_index(quest, "reward").unwrap(), registry.state_index(quest, "__COMPLETE__").unwrap())
    };
    let row = QuestTable { pid: 7, name: FixedCString::from_text("patrol_townaround"), state: FixedCString::from_text("__status"), value: reward };
    let player = FakePlayer::with_quests(1, 0, &[row]);
    // The quest button of the reward state: a reward page, then `set_quest_state("levelup", "run")` (no such quest:
    // only logged, as in the original) and the quest is complete.
    runtime.button(&player.link, quest_index);
    let page = player.next_page();
    println!("reward: {page}");
    let character = player.finish();
    assert_eq!(character.quests.quest_state("patrol_townaround"), Some(complete));
    assert_eq!(character.quests.flag("levelup.__status"), 0);
}

#[test]
fn a_skill_reset_moves_the_skill_group_quest_back_to_its_run_state_when_the_script_ends() {
    use hyunasf_game_service::quest::context::QuestItem;
    let Some(mut runtime) = runtime() else { return };
    let run = {
        let registry = runtime.engine().registry();
        let quest = registry.quest_index("skill_group").expect("the quest exists");
        registry.state_index(quest, "run").unwrap()
    };
    // A level 40 warrior of the first skill group with a skill reset scroll; the skill group quest is done.
    let complete = QuestTable { pid: 7, name: FixedCString::from_text("skill_group"), state: FixedCString::from_text("__status"), value: 668_443_392 };
    let player = FakePlayer::with_table(PlayerTable { id: 7, level: 40, skill_group: 1, ..PlayerTable::default() }, &[complete]);
    runtime.use_item(&player.link, QuestItem { vnum: 71100, count: 1, ..QuestItem::default() });
    let question = player.next_page();
    println!("question: {question}");
    assert!(question.contains("[QUESTION "), "{question}");
    runtime.select(&player.link, 0);
    let character = player.finish();
    assert_eq!(character.quests.quest_state("skill_group"), Some(run), "set_quest_state moved the other quest");
}

/// The packets the player got since the last look, by header.
fn drain_packets(player: &FakePlayer) -> Vec<Vec<u8>> {
    player.link.run(|_| ());
    std::iter::from_fn(|| player.sent.try_recv().ok()).collect()
}

/// The soldier of the first warrior group in the first empire.
const WARRIOR_SOLDIER: u32 = 20_300;
const SENIOR_VID: u32 = 50;

/// The menu entries of the soldier, by the number of their text in the client.
const SENIOR_ENTRY: &str = "[LC;1250]";
const SKILL_GROUP_ENTRY: &str = "[LC;8086]";

/// The player clicks the soldier and picks the entry with this text.
fn talk_to_the_soldier(runtime: &mut QuestRuntime, player: &FakePlayer, entry: &str) {
    drain_packets(player);
    assert!(runtime.click(&player.link, 2, WARRIOR_SOLDIER, 1));
    let menu = player.next_page();
    let choice = menu.split('|').skip(1).position(|label| label.contains(entry)).unwrap_or_else(|| panic!("no {entry} in {menu}"));
    runtime.select(&player.link, choice);
}

/// A level 1 warrior without a skill group takes the "find your senior" quest from the soldier.
fn take_the_senior_quest(runtime: &mut QuestRuntime, world: &Arc<World>) -> FakePlayer {
    let player = FakePlayer::in_world(PlayerTable { id: 7, level: 1, ..PlayerTable::default() }, &[], Arc::clone(world));
    talk_to_the_soldier(runtime, &player, SENIOR_ENTRY);
    runtime.resume(&player.link);
    player
}

fn senior_state(runtime: &QuestRuntime, player: &FakePlayer) -> String {
    let state = player.link.run(|access| access.character.quests.quest_state("find_senior_soldier")).unwrap().unwrap_or(0);
    let registry = runtime.engine().registry();
    let quest = registry.quest_index("find_senior_soldier").unwrap();
    ["start", "find", "failure", "reward"].into_iter().find(|name| registry.state_index(quest, name) == Some(state)).unwrap_or("?").to_string()
}

#[test]
fn a_newcomer_finds_a_senior_of_the_class_and_gets_a_timed_bonus() {
    use hyunasf_protocol::generated::headers::game_to_client;
    let Some(mut runtime) = runtime() else { return };
    let world: Arc<World> = Arc::default();
    let (_senior, _inbox) = world.join(SENIOR_VID, "Senior", 0, 300, 400, Vec::new());
    world.attach_race(SENIOR_VID, 0);
    world.update_progress(SENIOR_VID, PlayerProgress { level: 30, skill_group: 1 });

    let player = take_the_senior_quest(&mut runtime, &world);
    assert_eq!(senior_state(&runtime, &player), "find");
    std::thread::sleep(runtime.wait_until_next_timer().unwrap_or_default());
    runtime.fire_due_timers();
    let packets = drain_packets(&player);
    assert!(packets.iter().any(|packet| packet[0] == game_to_client::TARGET_CREATE), "an arrow on the senior");
    assert!(packets.iter().any(|packet| packet[0] == game_to_client::TARGET_UPDATE && packet[5..9] == 300i32.to_le_bytes()), "it shows where the senior stands");

    // Somebody else is no use; the senior is.
    assert!(!runtime.click_player(&player.link, SENIOR_VID + 1, 0));
    assert!(runtime.click_player(&player.link, SENIOR_VID, 0));
    assert_eq!(senior_state(&runtime, &player), "reward");
    assert!(drain_packets(&player).iter().any(|packet| packet[0] == game_to_client::TARGET_DELETE), "the arrow is gone");

    let quest = runtime.engine().registry().quest_index("find_senior_soldier").unwrap();
    runtime.button(&player.link, quest);
    assert!(drain_packets(&player).iter().any(|packet| packet[0] == game_to_client::AFFECT_ADD), "the reward is a timed bonus");
    assert_eq!(senior_state(&runtime, &player), "start");
    assert!(player.finish().has_affect(hyunasf_game_service::affects::AFFECT_QUEST));
}

#[test]
fn the_senior_quest_fails_without_a_senior_and_ends_when_the_senior_leaves() {
    let Some(mut runtime) = runtime() else { return };
    let world: Arc<World> = Arc::default();
    // The right class, but of the other skill group.
    let (stranger, _inbox) = world.join(SENIOR_VID, "Stranger", 0, 0, 0, Vec::new());
    world.attach_race(SENIOR_VID, 0);
    world.update_progress(SENIOR_VID, PlayerProgress { level: 30, skill_group: 2 });
    let player = take_the_senior_quest(&mut runtime, &world);
    assert_eq!(senior_state(&runtime, &player), "failure");
    player.finish();

    world.update_progress(SENIOR_VID, PlayerProgress { level: 30, skill_group: 1 });
    let player = take_the_senior_quest(&mut runtime, &world);
    assert_eq!(senior_state(&runtime, &player), "find");
    drop(stranger);
    std::thread::sleep(runtime.wait_until_next_timer().unwrap_or_default());
    runtime.fire_due_timers();
    assert_eq!(senior_state(&runtime, &player), "start", "the target left the game");
    player.finish();
}

#[test]
fn the_skill_master_of_the_class_teaches_a_level_five_warrior_his_group() {
    let Some(mut runtime) = runtime() else { return };
    let quest = runtime.engine().registry().quest_index("skill_group").expect("the quest exists");
    let run = runtime.engine().registry().state_index(quest, "run").unwrap();
    let player = FakePlayer::with_table(PlayerTable { id: 7, level: 5, ..PlayerTable::default() }, &[]);
    runtime.login(&player.link);
    assert_eq!(player.link.run(|access| access.character.quests.quest_state("skill_group")).unwrap(), Some(run), "level 5 without a group starts it");

    talk_to_the_soldier(&mut runtime, &player, SKILL_GROUP_ENTRY);
    assert!(player.next_page().contains("[QUESTION "), "he asks before he teaches");
    runtime.select(&player.link, 0);
    let character = player.finish();
    assert_eq!(character.skill_group_index(), 1);
    assert_eq!(character.table().skill_point, 4, "the skill points of level 5");
    assert_eq!(character.quests.quest_state("skill_group"), Some(0), "the quest is over");
}

/// The horse exam of the stable boy, begun: a leader or a lone player hunts a hundred monsters of race 2105.
fn player_in_the_horse_exam(runtime: &QuestRuntime) -> FakePlayer {
    let state = {
        let registry = runtime.engine().registry();
        registry.state_index(registry.quest_index("horse_upgrade").expect("the quest exists"), "test").expect("it has a test state")
    };
    let row = |flag: &str, value: i32| QuestTable { pid: 7, name: FixedCString::from_text("horse_upgrade"), state: FixedCString::from_text(flag), value };
    FakePlayer::with_quests(40, 0, &[row("__status", state), row("kill_count", 5), row("limit_time", i32::MAX)])
}

#[test]
fn a_kill_of_the_party_counts_for_the_quest_that_listens_to_it() {
    let Some(mut runtime) = runtime() else { return };
    let player = player_in_the_horse_exam(&runtime);
    runtime.party_kill(&player.link, 2105);
    runtime.party_kill(&player.link, 101); // another monster
    runtime.kill(&player.link, 2105); // the own kill comes as a party kill of its own
    assert_eq!(player.finish().quests.flag("horse_upgrade.kill_count"), 6);
}

#[test]
fn a_leader_in_a_dialogue_misses_the_kill_and_keeps_the_dialogue() {
    let Some(mut runtime) = runtime() else { return };
    let player = player_in_the_horse_exam(&runtime);
    assert!(runtime.click(&player.link, 1, FISHER_VNUM, 0));
    let menu = player.next_page();
    runtime.party_kill(&player.link, 2105);
    // The last entry of the menu still closes the window.
    runtime.select(&player.link, menu.matches('|').count() - 1);
    assert!(player.next_page().ends_with("[DONE]"));
    assert_eq!(player.finish().quests.flag("horse_upgrade.kill_count"), 5);
}

const STOREKEEPER: u32 = 9005;

#[test]
fn the_storekeeper_opens_the_mall_and_the_safebox_of_somebody_who_has_one() {
    use hyunasf_game_service::chat::{CHAT_TYPE_COMMAND, chat_packet};
    let Some(mut runtime) = runtime() else { return };
    let quest = runtime.engine().registry().quest_index("stash").expect("the quest exists");
    let bought = runtime.engine().registry().state_index(quest, "use").unwrap();
    let row = |flag: &str, value: i32| QuestTable { pid: 7, name: FixedCString::from_text("stash"), state: FixedCString::from_text(flag), value };
    // The introductions were read three times already.
    let rows = [row("__status", bought), row("open_count", 3), row("open_item_storage_count", 3)];
    let mut opened = Vec::new();
    for choice in 0..2 {
        let player = FakePlayer::with_quests(30, 0, &rows);
        assert!(runtime.click(&player.link, 3, STOREKEEPER, 0));
        println!("menu: {}", player.next_page());
        runtime.select(&player.link, choice);
        opened.extend(drain_packets(&player).into_iter().filter(|packet| ["ShowMeSafeboxPassword", "ShowMeMallPassword"].iter().any(|command| *packet == chat_packet(CHAT_TYPE_COMMAND, 0, 0, command))));
        player.finish();
    }
    assert_eq!(opened.len(), 2, "one storage for each entry");
    assert_ne!(opened[0], opened[1]);
}

/// Clicks through to the offer of the storekeeper; what is said then is the last text.
fn ask_for_a_safebox(runtime: &mut QuestRuntime, gold: i32) -> (FakePlayer, String) {
    let player = FakePlayer::new(30, gold);
    assert!(runtime.click(&player.link, 3, STOREKEEPER, 0));
    runtime.select(&player.link, 0);
    drain_packets(&player);
    runtime.resume(&player.link);
    let said = drain_packets(&player).iter().map(|packet| String::from_utf8_lossy(packet).into_owned()).collect();
    (player, said)
}

#[test]
fn the_storekeeper_sells_the_safebox_for_five_hundred_yang() {
    let Some(mut runtime) = runtime() else { return };
    let quest = runtime.engine().registry().quest_index("stash").expect("the quest exists");
    let bought = runtime.engine().registry().state_index(quest, "use").unwrap();

    let (player, offer) = ask_for_a_safebox(&mut runtime, 1_000);
    assert!(offer.contains("[QUESTION "), "{offer}");
    runtime.select(&player.link, 0);
    let character = player.finish();
    assert_eq!((character.gold(), character.quests.quest_state("stash")), (500, Some(bought)));

    let (player, refusal) = ask_for_a_safebox(&mut runtime, 499);
    assert!(!refusal.contains("[QUESTION "), "{refusal}");
    assert_eq!(player.finish().gold(), 499);
}
