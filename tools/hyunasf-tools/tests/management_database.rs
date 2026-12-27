//! The management tools against a real MariaDB with the project's seed data. Writes, so it only runs against the
//! throw-away container of `tools/test-db.sh` (or one like it) named by `HYUNASF_TEST_DB_PORT`; without the variable the
//! tests pass without doing anything.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hyunasf_common::config::SqlEndpoint;
use hyunasf_db_service::config::DbServiceConfig;
use hyunasf_db_service::database::DatabasePools;
use hyunasf_db_service::game_log::{GameLog, QUEUE_LENGTH, run_writer};
use hyunasf_db_service::repository::game_log::GameLogRepository;
use hyunasf_db_service::state::DbState;
use hyunasf_management::requests::{ItemBonus, ItemGift, ManagementFailure};
use hyunasf_management::session::{MINIMUM_KEY_LENGTH, ManagementKey, Operator, ToolKind};
use hyunasf_protocol::item_id_space::TOOL_ITEM_IDS;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::management::audit;
use hyunasf_tools::management::biologist::{BiologistChange, BiologistProgress};
use hyunasf_tools::management::changes::{CashChange, ChangeMode, ChangeService, Route};
use hyunasf_tools::management::channel::{Channel, ChannelError, ChannelSettings, ClosedReason};
use hyunasf_tools::management::database::{DatabaseAddress, ManagementDatabase, with_database, with_log_database};
use hyunasf_tools::management::event_logs::entry_text;
use hyunasf_tools::management::game_logs::{CharacterFilter, LogEntry, LogFilter, LogSource, log_overview};
use hyunasf_tools::management::items::ItemPlace;
use hyunasf_tools::management::placement::ItemEdit;
use hyunasf_tools::management::players::{CharacterDetail, STATUS_BLOCKED, STATUS_OPEN, count_population, find_character, list_characters, list_game_masters, list_rates, load_character};
use hyunasf_tools::management::presence::PresenceBook;
use hyunasf_tools::management::stack::StackSnapshot;

/// The compose stack's database; a test must never write there.
const LIVE_PORT: u16 = 3306;

/// Held by the tests that make items: the tool takes the next free item number, and the tests share one table.
static ITEM_NUMBERS: Mutex<()> = Mutex::new(());

fn hold_item_numbers() -> MutexGuard<'static, ()> {
    // A failed test says nothing about the numbers.
    ITEM_NUMBERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn test_port() -> Option<u16> {
    let port: u16 = std::env::var("HYUNASF_TEST_DB_PORT").ok()?.parse().expect("HYUNASF_TEST_DB_PORT is a port");
    assert_ne!(port, LIVE_PORT, "the test database, not the running game's");
    Some(port)
}

/// The test database; `log_schema` is where the new log database is looked for.
fn test_address(log_schema: &str) -> Option<DatabaseAddress> {
    let port = test_port()?;
    let directory = std::env::temp_dir().join(format!("hyunasf-tools-management-{}-{log_schema}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let config_file = directory.join("db.conf");
    let line = |key: &str, schema: &str| format!("{key} = \"mariadb {schema} mt2 mt2 3306\"\n");
    let content = [line("SQL_ACCOUNT", "srv1_account"), line("SQL_COMMON", "srv1_common"), line("SQL_PLAYER", "srv1_player"), line("SQL_LOG", "srv1_log"), line("SQL_GAME_LOG", log_schema), "LOCALE = \"latin1\"\nTABLE_POSTFIX = \"\"\n".to_string()].concat();
    std::fs::write(&config_file, content).unwrap();
    Some(DatabaseAddress { config_file, host: "127.0.0.1".to_string(), port })
}

fn repository() -> DataPaths {
    DataPaths::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn offline() -> StackSnapshot {
    stack(PresenceBook::stopped())
}

fn unknown() -> StackSnapshot {
    stack(PresenceBook::unknown())
}

/// The operator is named after the character of the test, so its rows in the log are found again.
fn service(address: &DatabaseAddress, channel: Option<u16>, name: &str, stack: fn() -> StackSnapshot) -> ChangeService {
    let key = channel.map(|_| ManagementKey::from_text(&"k".repeat(MINIMUM_KEY_LENGTH)).unwrap()).ok_or(ClosedReason::NoKey);
    let settings = ChannelSettings { port: channel.unwrap_or(0), key, operator: Operator { name: name.to_string(), tool: ToolKind::Toolkit } };
    ChangeService::new(repository(), address.clone(), settings, stack)
}

fn load(address: &DatabaseAddress, id: u32) -> CharacterDetail {
    with_database(address, async |database| load_character(database, &offline(), id).await).unwrap()
}

fn sword() -> ItemGift {
    ItemGift { vnum: 19, count: 1, bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }]), stones: vec![] }
}

fn entries(address: &DatabaseAddress, table: &str, filter: &LogFilter) -> Vec<LogEntry> {
    LogSource::by_name(table).unwrap().read(address, filter).unwrap()
}

fn stack(presence: PresenceBook) -> StackSnapshot {
    StackSnapshot { presence, ..StackSnapshot::unread() }
}

/// A character of the test's own, so the tests do not depend on the seed's players.
async fn create_character(database: &ManagementDatabase, name: &str) -> u32 {
    let account = format!("INSERT INTO {} (login, password) VALUES (?, '')", database.account_table("account"));
    let account_id = sqlx::query(&account).bind(name).execute(&database.pool).await.unwrap().last_insert_id();
    let player = format!("INSERT INTO {} (account_id, name, job, level, gold, cheque) VALUES (?, ?, 2, 30, 1000, 5)", database.player_table("player"));
    sqlx::query(&player).bind(account_id).bind(name).execute(&database.pool).await.unwrap().last_insert_id() as u32
}

#[test]
fn with_a_closed_channel_the_database_is_changed() {
    let Some(address) = test_address("hyn_log") else { return };
    let _held = hold_item_numbers();
    let name = format!("tool{}", std::process::id());
    let id = with_database(&address, async |database| {
        let id = create_character(database, &name).await;
        assert_eq!(find_character(database, &name).await?, id);
        assert_eq!(find_character(database, &id.to_string()).await?, id);
        assert!(find_character(database, "nobody is called this").await.is_err());
        assert!(list_characters(database, &offline()).await?.iter().any(|character| character.name == name && character.login == name && !character.is_blocked()));
        Ok(id)
    })
    .unwrap();
    let away = service(&address, None, &name, offline);
    let perhaps_playing = service(&address, None, &name, unknown);

    // A gift: previewed, then made, also while nobody knows whether the character is in the game.
    assert_eq!(perhaps_playing.give_item(id, &sword(), ChangeMode::Preview).unwrap().item_id, 0);
    assert!(load(&address, id).items.is_empty());
    let first = perhaps_playing.give_item(id, &sword(), ChangeMode::Apply).unwrap();
    assert!(first.route == Route::Database && first.note.contains("MANAGEMENT_KEY"), "the user learns that the channel is closed: {}", first.note);
    let potions = away.give_item(id, &ItemGift { vnum: 27001, count: 200, ..ItemGift::default() }, ChangeMode::Apply).unwrap();
    assert!(TOOL_ITEM_IDS.contains(&first.item_id) && potions.item_id == first.item_id + 1);
    let detail = load(&address, id);
    assert_eq!((detail.summary.gold, detail.summary.cheque, detail.summary.race, detail.summary.level), (1000, 5, 2, 30));
    let (first, potions) = (first.item.unwrap(), potions.item.unwrap());
    assert_eq!(detail.items, [first.clone(), potions.clone()], "what the report said is what the table holds");
    assert_eq!((first.place, first.cell, potions.cell, potions.count), (ItemPlace::Inventory, 0, 1, 200));

    // Existing rows are only touched when the account is known to be away.
    let refused = perhaps_playing.remove_item(id, first.id, ChangeMode::Apply).unwrap_err();
    assert!(format!("{refused:#}").contains("Yönetim kanalı kapalı"));
    assert!(perhaps_playing.set_money(id, Some(1), None, ChangeMode::Apply).is_err());
    assert!(away.remove_item(id, 1, ChangeMode::Apply).is_err(), "somebody else's item");
    away.remove_item(id, first.id, ChangeMode::Preview).unwrap();
    away.remove_item(id, first.id, ChangeMode::Apply).unwrap();
    away.set_money(id, Some(77), None, ChangeMode::Preview).unwrap();
    assert_eq!(load(&address, id).summary.gold, 1000);
    let change = away.set_money(id, Some(77), None, ChangeMode::Apply).unwrap();
    assert_eq!((change.old_gold, change.new_gold, change.new_cheque), (1000, 77, 5));
    assert!(away.set_money(id, Some(3_000_000_000), None, ChangeMode::Apply).is_err());
    perhaps_playing.set_account_blocked(id, true, ChangeMode::Apply).unwrap();
    let detail = load(&address, id);
    assert_eq!((detail.items.len(), detail.summary.gold, detail.summary.cheque, detail.summary.account_status.as_str()), (1, 77, 5, STATUS_BLOCKED));
    perhaps_playing.set_account_blocked(id, false, ChangeMode::Apply).unwrap();
    assert_eq!(load(&address, id).summary.account_status, STATUS_OPEN);

    // Only the running server can do these.
    for error in [away.kick(id, ChangeMode::Apply).map(|_| ()).unwrap_err(), away.announce("Merhaba", ChangeMode::Apply).map(|_| ()).unwrap_err()] {
        assert_eq!(error.downcast_ref::<ChannelError>(), Some(&ChannelError::Closed(ClosedReason::NoKey)));
    }

    // Every change is on record in the new log database, the refused ones too, and nothing in the old one.
    let about = LogFilter { character: Some(CharacterFilter { id, name: name.clone() }), limit: 50, ..LogFilter::default() };
    let notes = entries(&address, "management_action", &about);
    let mut actions: Vec<(&str, bool)> = notes.iter().map(|note| (note.action.as_str(), note.is_success.unwrap())).collect();
    actions.sort_unstable();
    let expected = [(audit::ACCOUNT_STATUS, true), (audit::ACCOUNT_STATUS, true), (audit::GIVE_ITEM, true), (audit::GIVE_ITEM, true), (audit::REMOVE_ITEM, false), (audit::REMOVE_ITEM, false), (audit::REMOVE_ITEM, true), (audit::SET_MONEY, false), (audit::SET_MONEY, true)];
    assert_eq!(actions, expected);
    assert!(notes.iter().all(|note| note.operator.as_deref() == Some(name.as_str())));
    let money = notes.iter().find(|note| note.action == audit::SET_MONEY && note.is_success == Some(true)).unwrap();
    assert_eq!((money.gold_change, money.cheque_change, money.character.as_str()), (Some(-923), None, name.as_str()));
    assert!(entries(&address, "log", &about).iter().all(|note| !note.action.starts_with(audit::OLD_TABLE_PREFIX)));
}

#[test]
fn items_cash_and_the_biologist_can_be_edited() {
    let Some(address) = test_address("hyn_log") else { return };
    let _held = hold_item_numbers();
    let channel = start_db_service(address.port);
    let name = format!("edit{}", std::process::id());
    let id = with_database(&address, async |database| Ok(create_character(database, &name).await)).unwrap();
    let away = service(&address, None, &name, offline);
    let sword_id = away.give_item(id, &sword(), ChangeMode::Apply).unwrap().item_id;
    let potion_id = away.give_item(id, &ItemGift { vnum: 27001, count: 5, ..ItemGift::default() }, ChangeMode::Apply).unwrap().item_id;
    let item = |item_id: u32| load(&address, id).items.into_iter().find(|item| item.id == item_id).unwrap();
    let count = |count: u32| ItemEdit { count: Some(count), ..ItemEdit::default() };

    // An item: previewed, changed (with the channel open too), and nothing else of its row moves.
    let before = item(potion_id);
    assert_eq!(away.edit_item(id, potion_id, &count(150), ChangeMode::Preview).unwrap().count, 150);
    assert_eq!(item(potion_id), before);
    let with_channel = service(&address, Some(channel), &name, offline);
    let edited = with_channel.edit_item(id, potion_id, &count(150), ChangeMode::Apply).unwrap();
    assert_eq!((edited.route, item(potion_id).count, item(potion_id).cell), (Route::Database, 150, before.cell));
    let old_sword = item(sword_id);
    away.edit_item(id, sword_id, &ItemEdit { bonuses: Some(vec![ItemBonus { kind: 1, value: 500 }, ItemBonus { kind: 2, value: -80 }]), ..ItemEdit::default() }, ChangeMode::Apply).unwrap();
    let new_sword = item(sword_id);
    assert_eq!(new_sword.bonuses.iter().map(|bonus| (bonus.apply.as_str(), bonus.value)).collect::<Vec<_>>(), [("APPLY_MAX_HP", 500), ("APPLY_MAX_SP", -80)]);
    assert_eq!((new_sword.sockets, new_sword.cell, new_sword.count), (old_sword.sockets, old_sword.cell, 1));
    assert!(away.edit_item(id, sword_id, &count(2), ChangeMode::Apply).is_err(), "a sword does not stack");
    assert!(away.edit_item(id, 1, &count(2), ChangeMode::Apply).is_err(), "somebody else's item");

    // EP: at any time, never below zero.
    let perhaps_playing = service(&address, None, &name, unknown);
    assert_eq!(perhaps_playing.change_cash(id, CashChange::Add(500), ChangeMode::Preview).unwrap().new_cash, 500);
    assert_eq!(load(&address, id).cash, 0);
    perhaps_playing.change_cash(id, CashChange::Add(500), ChangeMode::Apply).unwrap();
    let changed = perhaps_playing.change_cash(id, CashChange::Add(-120), ChangeMode::Apply).unwrap();
    assert_eq!((changed.old_cash, changed.new_cash, load(&address, id).cash), (500, 380, 380));
    assert!(perhaps_playing.change_cash(id, CashChange::Add(-381), ChangeMode::Apply).is_err());

    // The biologist.
    assert!(!load(&address, id).biologist_missions.is_empty());
    let change = BiologistChange { mission: Some(2), collected: Some(3), end_wait: false };
    away.set_biologist(id, &change, ChangeMode::Preview).unwrap();
    assert_eq!(load(&address, id).biologist.mission, 0);
    let changed = with_channel.set_biologist(id, &change, ChangeMode::Apply).unwrap();
    assert_eq!((changed.new, load(&address, id).biologist), (BiologistProgress { mission: 2, collected: 3, ready_at: 0 }, changed.new));

    // Existing rows of a character that may be in the game are left alone.
    assert!(perhaps_playing.edit_item(id, potion_id, &count(1), ChangeMode::Apply).is_err());
    assert!(perhaps_playing.set_biologist(id, &BiologistChange { mission: Some(0), ..change }, ChangeMode::Apply).is_err());
    assert_eq!((item(potion_id).count, load(&address, id).biologist.mission), (150, 2));

    let about = LogFilter { character: Some(CharacterFilter { id, name: name.clone() }), limit: 50, ..LogFilter::default() };
    let notes = entries(&address, "management_action", &about);
    let done = |action: &str, is_success: bool| notes.iter().filter(|note| note.action == action && note.is_success == Some(is_success)).count();
    assert_eq!((done(audit::EDIT_ITEM, true), done(audit::CHANGE_CASH, true), done(audit::SET_BIOLOGIST, true)), (2, 2, 1));
    assert_eq!((done(audit::EDIT_ITEM, false), done(audit::CHANGE_CASH, false), done(audit::SET_BIOLOGIST, false)), (3, 1, 1));
}

#[test]
fn without_the_new_log_database_changes_are_noted_in_the_old_one() {
    let Some(address) = test_address("hyn_log_that_is_not_there") else { return };
    let _held = hold_item_numbers();
    let name = format!("old{}", std::process::id());
    let id = with_database(&address, async |database| Ok(create_character(database, &name).await)).unwrap();
    let changes = service(&address, None, &name, offline);
    let given = changes.give_item(id, &sword(), ChangeMode::Apply).unwrap();
    changes.remove_item(id, 1, ChangeMode::Apply).unwrap_err();
    let about = LogFilter { character: Some(CharacterFilter { id, name }), text: "toolkit_".to_string(), limit: 50, ..LogFilter::default() };
    let notes = entries(&address, "log", &about);
    assert_eq!(notes.iter().map(|note| (note.action.as_str(), note.vnum)).collect::<Vec<_>>(), [("TOOLKIT_GIVE_ITEM", given.vnum)]);

    // The new logs say what is missing; the old ones stay readable.
    let error = LogSource::by_name("game_event").unwrap().read(&address, &LogFilter::default()).unwrap_err();
    assert!(format!("{error:#}").contains("40_hyn_log.sh"), "{error:#}");
    let overview = log_overview(&address).unwrap();
    assert!(overview.problem.unwrap().contains("kurulu değil"));
    assert_eq!(overview.tables.iter().filter(|table| table.rows.is_none()).count(), 3);
}

/// The real db service with an open channel, in a runtime of its own; returns the port of the channel. No game core is
/// connected, so it can change stored characters but make no item.
fn start_db_service(port: u16) -> u16 {
    let endpoint = move |database: &str| SqlEndpoint { host: "127.0.0.1".into(), port, user: "mt2".into(), password: "mt2".into(), database: database.into() };
    let mut config = DbServiceConfig::for_tests();
    config.account_database = endpoint("srv1_account");
    config.common_database = endpoint("srv1_common");
    config.player_database = endpoint("srv1_player");
    config.log_database = endpoint("srv1_log");
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async move {
            let pools = DatabasePools::connect(&config).await.unwrap();
            let (game_log, rows) = GameLog::new(QUEUE_LENGTH);
            let (_stop, stopped) = tokio::sync::watch::channel(false);
            tokio::spawn(run_writer(game_log.clone(), rows, Arc::new(GameLogRepository::new(&endpoint("hyn_log"))), stopped));
            let state = Arc::new(DbState::new(config, pools).with_game_log(game_log));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            sender.send(listener.local_addr().unwrap().port()).unwrap();
            hyunasf_db_service::management::server::run(state, listener, ManagementKey::from_text(&"k".repeat(MINIMUM_KEY_LENGTH)).unwrap()).await;
        });
    });
    receiver.recv().unwrap()
}

#[test]
fn with_an_open_channel_the_running_server_makes_the_change() {
    let Some(address) = test_address("hyn_log") else { return };
    let _held = hold_item_numbers();
    let channel = start_db_service(address.port);
    let name = format!("chan{}", std::process::id());
    let id = with_database(&address, async |database| Ok(create_character(database, &name).await)).unwrap();
    // An item to take away, from before the channel was open.
    let given = service(&address, None, &format!("{name}-before"), offline).give_item(id, &sword(), ChangeMode::Apply).unwrap();

    // Whether the account plays is not known to the tool; the server knows.
    let changes = service(&address, Some(channel), &name, unknown);
    let preview = changes.set_money(id, Some(50), None, ChangeMode::Preview).unwrap();
    assert_eq!((preview.route, preview.old_gold, preview.new_gold), (Route::Channel, 1000, 50));
    assert_eq!(load(&address, id).summary.gold, 1000, "a preview changes nothing");
    let change = changes.set_money(id, Some(50), None, ChangeMode::Apply).unwrap();
    assert_eq!((change.route, change.old_gold, change.new_gold, change.new_cheque), (Route::Channel, 1000, 50, 5));
    assert_eq!(load(&address, id).summary.gold, 50);
    let removed = changes.remove_item(id, given.item_id, ChangeMode::Apply).unwrap();
    assert_eq!((removed.route, removed.vnum, removed.item.map(|item| item.id)), (Route::Channel, 19, Some(given.item_id)));
    assert!(load(&address, id).items.is_empty());

    // What the server refuses is not done around it.
    let refusals = [
        changes.give_item(id, &sword(), ChangeMode::Apply).map(|_| ()).unwrap_err(),
        changes.remove_item(id, given.item_id, ChangeMode::Apply).map(|_| ()).unwrap_err(),
        changes.kick(id, ChangeMode::Apply).map(|_| ()).unwrap_err(),
        changes.announce("Bakım başlıyor", ChangeMode::Apply).map(|_| ()).unwrap_err(),
    ];
    let expected = [ManagementFailure::NoGameCore, ManagementFailure::ItemNotFound, ManagementFailure::NotInGame, ManagementFailure::NoGameCore];
    for (error, failure) in refusals.iter().zip(expected) {
        assert_eq!(error.downcast_ref::<ChannelError>(), Some(&ChannelError::Refused(failure)));
    }
    assert!(load(&address, id).items.is_empty(), "no gift was written into the database instead");
    assert!(changes.announce("雪", ChangeMode::Preview).is_err(), "the client has no such letter");

    // Another key: the channel is there, so nothing goes around it either.
    let stranger = ChannelSettings { port: channel, key: Ok(ManagementKey::from_text(&"x".repeat(MINIMUM_KEY_LENGTH)).unwrap()), operator: Operator { name: name.clone(), tool: ToolKind::Tools } };
    let error = ChangeService::new(repository(), address.clone(), stranger.clone(), offline).set_money(id, Some(1), None, ChangeMode::Apply).unwrap_err();
    assert!(matches!(error.downcast_ref::<ChannelError>(), Some(ChannelError::Unusable(_))), "{error:#}");
    assert_eq!(load(&address, id).summary.gold, 50);
    let mut open = Channel::open(&ChannelSettings { key: Ok(ManagementKey::from_text(&"k".repeat(MINIMUM_KEY_LENGTH)).unwrap()), ..stranger }).unwrap();
    assert!(open.characters().unwrap().is_empty() && open.characters().unwrap().is_empty(), "one connection answers again and again");

    // The server records what went through the channel, once; the tool does not add to it.
    let by_us = LogFilter { text: name.clone(), days: Some(1), limit: 50, ..LogFilter::default() };
    let mut rows = Vec::new();
    for _ in 0..100 {
        rows = entries(&address, "management_action", &by_us);
        if rows.iter().filter(|row| row.operator.as_deref() == Some(&name)).count() >= 7 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let mut actions: Vec<(&str, bool)> = rows.iter().filter(|row| row.operator.as_deref() == Some(&name)).map(|row| (row.action.as_str(), row.is_success.unwrap())).collect();
    actions.sort_unstable();
    assert_eq!(actions, [("ANNOUNCE", false), ("GIVE_ITEM", false), ("KICK", false), ("LIST_CHARACTERS", true), ("REMOVE_ITEM", false), ("REMOVE_ITEM", true), ("SET_MONEY", true)]);
    let kick = rows.iter().find(|row| row.action == "KICK").unwrap();
    assert!(entry_text(kick, |vnum| vnum.to_string()).starts_with("Reddedildi · Karakter oyunda değil."));
}

#[test]
fn the_events_of_the_server_are_read() {
    let Some(address) = test_address("hyn_log") else { return };
    let id = 3_000_000_000 + std::process::id();
    with_log_database(&address, async |database| {
        let event = "INSERT INTO game_event (event_date, event_type, character_id, character_name, channel, item_vnum, item_count, gold_change, counterpart_vnum) VALUES (UTC_TIMESTAMP(3) - INTERVAL ? DAY, ?, ?, 'ŞahinGöz', 1, 27001, 5, -300, 9003)";
        for (days, kind) in [(0_u32, "NPC_SHOP_BUY"), (1, "ITEM_DROP"), (30, "NPC_SHOP_BUY")] {
            sqlx::query(event).bind(days).bind(kind).bind(id).execute(&database.pool).await?;
        }
        sqlx::query("INSERT INTO chat_message (chat_type, character_id, character_name, message) VALUES ('TALK', ?, 'ŞahinGöz', '50%_ığdır')").bind(id).execute(&database.pool).await?;
        Ok(())
    })
    .unwrap();
    let about = LogFilter { character: Some(CharacterFilter { id, name: "ŞahinGöz".to_string() }), limit: 10, ..LogFilter::default() };
    let events = entries(&address, "game_event", &about);
    assert_eq!(events.iter().map(|event| event.action.as_str()).collect::<Vec<_>>(), ["NPC_SHOP_BUY", "ITEM_DROP", "NPC_SHOP_BUY"], "newest first");
    let expected = LogEntry { time: events[0].time.clone(), character_id: id, character: "ŞahinGöz".to_string(), action: "NPC_SHOP_BUY".to_string(), vnum: 27001, count: Some(5), gold_change: Some(-300), counterpart_vnum: Some(9003), channel: Some(1), ..LogEntry::default() };
    assert_eq!(events[0], expected);
    assert_eq!(events[0].time.len(), "2026-12-24 10:00:00".len());
    let count = |filter: LogFilter| entries(&address, "game_event", &filter).len();
    assert_eq!(count(LogFilter { kind: Some("NPC_SHOP_BUY".to_string()), ..about.clone() }), 2);
    assert_eq!(count(LogFilter { kind: Some("NPC_SHOP_BUY".to_string()), days: Some(7), ..about.clone() }), 1);
    assert_eq!(count(LogFilter { text: "şahin".to_string(), ..about.clone() }), 3);
    assert_eq!(count(LogFilter { limit: 1, ..about.clone() }), 1);
    let said = |text: &str| entries(&address, "chat_message", &LogFilter { text: text.to_string(), ..about.clone() }).into_iter().map(|entry| entry.detail).collect::<Vec<_>>();
    assert_eq!(said("%_IĞ"), ["50%_ığdır"], "wildcards are literal, letters fold as in Turkish");
    assert!(said("5%ı").is_empty());
}

#[test]
fn every_overview_can_be_read() {
    let Some(address) = test_address("hyn_log") else { return };
    let filter = LogFilter { character: Some(CharacterFilter { id: 1, name: "ş'%".to_string() }), text: "ğ_%\\".to_string(), limit: 5, ..LogFilter::default() };
    for source in LogSource::all() {
        source.read(&address, &filter).unwrap();
        source.read(&address, &LogFilter { limit: 5, ..LogFilter::default() }).unwrap();
    }
    let overview = log_overview(&address).unwrap();
    assert!(overview.problem.is_none() && overview.tables.len() == LogSource::all().count() && overview.tables.iter().all(|table| table.rows.is_some()));
    with_database(&address, async |database| {
        count_population(database).await?;
        list_game_masters(database).await?;
        list_rates(database).await?;
        Ok(())
    })
    .unwrap();
}
