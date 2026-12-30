//! Unit tests of `src/game/src/quest/api/mod.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_written_functions_are_listed_with_their_namespaces() {
    let names = written_function_names();
    for expected in ["say", "pc.getqf", "q.yield", "npc.open_shop", "get_locale_base_path"] {
        assert!(names.iter().any(|name| name == expected), "{expected} is missing from {names:?}");
    }
    assert!(names.windows(2).all(|pair| pair[0] <= pair[1]), "sorted");
}

type Parties = std::sync::Arc<std::sync::Mutex<crate::party::PartyRegistry>>;

/// Runs a script for player 7, who is in the game with everybody `parties` tells of, and returns what it returns as text.
fn answer_of(script: &str, parties: &Parties) -> Vec<String> {
    answer_in_world(script, parties, &Default::default())
}

fn answer_in_world(script: &str, parties: &Parties, world: &std::sync::Arc<crate::world::World>) -> Vec<String> {
    use super::super::player_link::{PlayerAccess, PlayerLink, PlayerTask};
    let (tasks, mut receiver) = tokio::sync::mpsc::unbounded_channel::<PlayerTask>();
    let (parties, world) = (std::sync::Arc::clone(parties), std::sync::Arc::clone(world));
    let connection = std::thread::spawn(move || {
        let table = hyunasf_protocol::generated::tables::PlayerTable { id: 7, x: 1000, y: 1000, map_index: 1, ..Default::default() };
        let mut character = crate::player_character::PlayerCharacter::new(70, table, 1);
        let region = crate::map_regions::MapRegion { index: 1, name: "a1".into(), start_x: 0, start_y: 0, end_x: 5000, end_y: 5000, spawn: (0, 0) };
        let regions = std::sync::Arc::new(crate::map_regions::MapRegions::new(vec![region]));
        while let Some(task) = receiver.blocking_recv() {
            task(&mut PlayerAccess::new(&mut character, Default::default(), None, std::sync::Arc::clone(&regions)).with_parties(std::sync::Arc::clone(&parties)).with_world(std::sync::Arc::clone(&world)));
        }
    });
    let lua = Lua::new();
    let context = Rc::new(RefCell::new(QuestContext::new()));
    context.borrow_mut().link = Some(PlayerLink::new(7, tasks));
    party::register(&lua, &context);
    let chunk = lua.load(script.as_bytes(), "party").unwrap();
    let values = lua.call(&chunk, Vec::new()).unwrap();
    // The connection ends when nobody can reach it any more.
    context.borrow_mut().link = None;
    connection.join().unwrap();
    values.iter().map(|value| match value {
        Value::Bool(flag) => flag.to_string(),
        other => String::from_utf8_lossy(&other.to_text().unwrap_or_default()).into_owned(),
    }).collect()
}

const PARTY_QUESTIONS: &str = "return party.is_party(), party.is_leader(), party.get_leader_pid(), party.get_near_count(), party.get_min_level(), party.get_max_level(), party.get_member_pids()";

#[test]
fn scripts_learn_that_there_is_no_party() {
    let parties = Default::default();
    assert_eq!(answer_of(PARTY_QUESTIONS, &parties), ["false", "false", "-1", "0", "1", "1"], "and no member at the end");
    assert_eq!(answer_of("party.setf('stage', 3) return party.getf('stage')", &parties), ["0"]);
}

/// Player 5 leads player 7, who is near, and player 9, who is on another map. The VID is ten times the number.
fn a_party_of_three() -> Parties {
    use crate::party::Candidate;
    let member = |player_id: u32, level: u8, map_index: i32| Candidate { vid: player_id * 10, player_id, name: hyunasf_protocol::wire::FixedCString::from_text("somebody"), empire: 1, level, hit_points_percent: 100, map_index, x: 1000, y: 1000, ..Candidate::default() };
    let parties = Parties::default();
    let leader = member(5, 40, 1);
    for guest in [member(7, 30, 1), member(9, 50, 2)] {
        let mut registry = parties.lock().unwrap();
        registry.invite(&leader, &guest, 0);
        registry.answer_invitation(&guest, Some(&leader), true, 1);
        registry.beat(&leader, Default::default(), false, 1_000_000);
    }
    parties
}

#[test]
fn scripts_learn_who_is_in_the_party() {
    let parties = a_party_of_three();
    assert_eq!(answer_of(PARTY_QUESTIONS, &parties), ["true", "false", "5", "2", "30", "50", "5", "7"], "the member on the other map is not listed");
    assert_eq!(answer_of("party.setf('stage', 3) return party.getf('stage'), party.getf('other')", &parties), ["3", "0"]);
}

#[test]
fn a_script_speaks_to_the_whole_party_and_to_nobody_else() {
    let world: std::sync::Arc<crate::world::World> = Default::default();
    // Far apart, so that nobody gets anything but the lines.
    let mut players: Vec<_> = [50, 70, 90, 110].into_iter().map(|vid| world.join(vid, "somebody", vid as i32, 0, 0, Vec::new())).collect();
    answer_in_world("party.chat('ready ', 'now') party.syschat('go')", &a_party_of_three(), &world);
    let expected = [crate::chat::chat_packet(crate::chat::CHAT_TYPE_TALKING, 0, 0, "ready now"), crate::chat::chat_packet(crate::chat::CHAT_TYPE_INFO, 0, 0, "go")];
    let heard: Vec<Vec<Vec<u8>>> = players.iter_mut().map(|(_, inbox)| std::iter::from_fn(|| inbox.try_recv().ok()).collect()).collect();
    assert_eq!(heard, [expected.to_vec(), expected.to_vec(), expected.to_vec(), vec![]]);
}

#[test]
fn the_storekeeper_lets_the_client_ask_for_the_password_and_sells_the_safebox() {
    use super::super::player_link::{ConnectionRequest, PlayerAccess, PlayerLink, PlayerTask};
    let (tasks, mut receiver) = tokio::sync::mpsc::unbounded_channel::<PlayerTask>();
    let connection = std::thread::spawn(move || {
        let mut character = crate::player_character::PlayerCharacter::new(70, Default::default(), 1);
        let (mut packets, mut sizes) = (Vec::new(), Vec::new());
        while let Some(task) = receiver.blocking_recv() {
            let mut access = PlayerAccess::new(&mut character, Default::default(), None, Default::default());
            task(&mut access);
            packets.extend(access.packets);
            sizes.extend(access.requests.into_iter().filter_map(|request| if let ConnectionRequest::SetSafeboxSize { size } = request { Some(size) } else { None }));
        }
        (packets, sizes)
    });
    let lua = Lua::new();
    let context = Rc::new(RefCell::new(QuestContext::new()));
    context.borrow_mut().link = Some(PlayerLink::new(7, tasks));
    world::register(&lua, &context);
    let chunk = lua.load(b"game.open_safebox() game.open_mall() game.set_safebox_level(1)", "storage").unwrap();
    lua.call(&chunk, Vec::new()).unwrap();
    context.borrow_mut().link = None;
    let command = |text| crate::chat::chat_packet(crate::chat::CHAT_TYPE_COMMAND, 0, 0, text);
    assert_eq!(connection.join().unwrap(), (vec![command("ShowMeSafeboxPassword"), command("ShowMeMallPassword")], vec![1]));
}
