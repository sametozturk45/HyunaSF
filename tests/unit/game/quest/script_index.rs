//! Unit tests of `src/game/src/quest/script_index.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn file_names_are_taken_apart() {
    assert_eq!(parse_script_file_name("fisher.start"), Ok(ScriptFileName { quest_name: "fisher", state_name: "start", argument_part: None }));
    assert_eq!(
        parse_script_file_name("buy_fishrod.play_event.1.when"),
        Ok(ScriptFileName { quest_name: "buy_fishrod", state_name: "play_event", argument_part: Some((1, ScriptPart::When)) })
    );
    assert_eq!(parse_script_file_name("fisher"), Err(ScriptFileNameError::MissingState));
    assert_eq!(parse_script_file_name("a.b.x.script"), Err(ScriptFileNameError::BadIndex));
    assert_eq!(parse_script_file_name("a.b.0.what"), Err(ScriptFileNameError::BadPart));
    assert_eq!(parse_script_file_name("a.b.0.script.more"), Err(ScriptFileNameError::BadPart));
}

#[test]
fn the_npc_list_skips_numbers_and_blank_names() {
    let list = parse_npc_list("9009 fisher\n  20001   alchemist  \n1 2\n5\n\n");
    assert_eq!(list, vec![(9009, "fisher".to_string()), (20001, "alchemist".to_string())]);
}

#[test]
fn scripts_are_filed_under_quest_state_and_event() {
    let directory = std::env::temp_dir().join(format!("hyunasf-quest-index-{}", std::process::id()));
    let chat = directory.join("object/fisher/chat");
    fs::create_dir_all(&chat).unwrap();
    fs::write(directory.join("questnpc.txt"), "9009 fisher\n").unwrap();
    fs::write(chat.join("fisher.start.0.script"), "say('hi')").unwrap();
    fs::write(chat.join("fisher.start.0.when"), "return true").unwrap();
    fs::write(chat.join("fisher.start.0.arg"), "Talk\nsecond line").unwrap();
    fs::write(chat.join("ghost.start.0.script"), "").unwrap();

    let mut registry = QuestRegistry::default();
    let fisher = registry.register_quest("fisher");
    registry.register_state(fisher, "start", 0);
    let index = QuestScriptIndex::load(&directory, &registry).unwrap();
    let npc = index.npc(9009).expect("the NPC of the list");
    assert!(npc.has_chat());
    let scripts = npc.argument_scripts(QuestEvent::Chat, fisher, 0);
    assert_eq!(scripts, [ArgumentScript { when_condition: "return true".into(), argument: "Talk".into(), script: "say('hi')".into() }]);
    assert_eq!(index.vnum_of_script_name("fisher"), Some(9009));
    assert_eq!(index.warnings.len(), 1, "the file of an unknown quest is reported: {:?}", index.warnings);
    fs::remove_dir_all(&directory).unwrap();
}
