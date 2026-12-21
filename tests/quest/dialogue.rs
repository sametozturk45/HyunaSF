//! A player talks to an NPC of the original quest tree: chat menu, choices, answers (no network, a thread stands
//! in for the connection of the player).

use std::path::PathBuf;
use std::sync::mpsc;

use hyunasf_game_service::player_character::PlayerCharacter;
use hyunasf_game_service::quest::engine::{QuestEngine, QuestPaths};
use hyunasf_game_service::quest::player_link::{PlayerAccess, PlayerLink, PlayerTask};
use hyunasf_game_service::quest::runtime::QuestRuntime;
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
        let mut character = PlayerCharacter::new(1, table, 1);
        character.quests.load(rows);
        let (tasks, receiver) = unbounded_channel::<PlayerTask>();
        let (sender, sent) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut receiver = receiver;
            while let Some(task) = receiver.blocking_recv() {
                let mut access = PlayerAccess::new(&mut character, Default::default(), None, Default::default());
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
