//! Boots the quest engine on the real compiled quest tree of the original server.

use std::path::PathBuf;

use hyunasf_game_service::quest::engine::{QuestEngine, QuestPaths};

fn locale_directory() -> Option<PathBuf> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extern/legacy/server/main/srv1/share/locale/english");
    directory.join("quest/questlib.lua").exists().then_some(directory)
}

#[test]
fn the_engine_boots_on_the_original_quest_tree() {
    let Some(locale_directory) = locale_directory() else { return };
    let (engine, report) = match QuestEngine::boot(&QuestPaths { locale_directory }) {
        Ok(booted) => booted,
        Err(error) => panic!("boot failed: {error}"),
    };
    println!("quests: {}, scripts: {}, npcs: {}", report.quest_count, report.script_count, engine.script_index().npc_count());
    for warning in report.warnings.iter().take(40) {
        println!("warning: {warning}");
    }
    assert_eq!(report.quest_count, 68, "one quest per state file");
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(engine.world_settings().goto_name_count() > 10 && engine.world_settings().map_music(1).is_some());
    assert!(engine.registry().quest_index("buy_fishrod").is_some());
}
