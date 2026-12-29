//! The relation index against the real server data (and the database when it answers). Skipped silently when the
//! data is not in the repository; the database part is skipped when the database is unreachable.

use hyunasf_tools::context::DataPaths;
use hyunasf_tools::game_data::GameDataIndex;
use hyunasf_tools::game_data::chests::ChestChoice;
use hyunasf_tools::game_data::database::{DatabaseTables, attribute_set_of};

fn load() -> Option<(DataPaths, GameDataIndex)> {
    let paths = DataPaths::built_in();
    if !paths.locale_directory().join("mob_drop_item.txt").is_file() {
        return None;
    }
    let index = GameDataIndex::load(&paths);
    Some((paths, index))
}

#[test]
fn files_are_indexed_with_plausible_relations() {
    let Some((_, index)) = load() else { return };
    assert!(index.load_problems().is_empty(), "{:?}", index.load_problems());
    assert!(index.items.len() > 10_000 && index.mobs.len() > 2_000);
    assert!(index.drops.row_count() > 3_000);
    assert!(index.drops.unknown_items.is_empty(), "{:?}", index.drops.unknown_items);
    // Every chance is a percentage.
    for mob in index.mobs.iter() {
        for drop in index.drops.of_mob(mob.vnum) {
            assert!(drop.chance_percent > 0.0 && drop.chance_percent <= 100.0, "{drop:?}");
        }
    }
    // The orc chief drops something and spawns somewhere.
    assert!(!index.drops.of_mob(691).is_empty());
    assert!(!index.spawns.of_mob(691).is_empty());
    assert!(index.spawns.map_count() > 50);
    let (groups, recipes, blends, fishing) = index.file_counts();
    assert!(groups > 200 && recipes > 20 && blends > 0 && fishing > 0);
    assert!(!index.chest_item_vnums().is_empty());
    assert!(!index.chest_content_item_vnums().is_empty());
    assert!(!index.craftable_item_vnums().is_empty());
    assert!(!index.quest_item_vnums().is_empty());
    // Both directions agree.
    let dropped = *index.droppable_item_vnums().iter().next().unwrap();
    let source = index.drops.of_item(dropped)[0];
    assert!(index.drops.of_mob(source.mob_vnum).iter().any(|drop| drop.item_vnum == dropped));
}

#[test]
fn every_chest_has_chances_that_add_up() {
    let Some((_, index)) = load() else { return };
    assert!(index.chests.len() > 200, "{}", index.chests.len());
    for chest in index.chests.iter() {
        assert!(!chest.rows.is_empty(), "{chest:?}");
        assert!(chest.rows.iter().all(|row| row.chance_percent > 0.0 && row.chance_percent <= 100.0), "{chest:?}");
        if chest.choice == ChestChoice::OneRow {
            let total: f64 = chest.rows.iter().map(|row| row.chance_percent).sum();
            assert!((total - 100.0).abs() < 1e-6, "{}: {total}", chest.vnum);
        }
    }
    // The box that needs a key is not opened by the server yet; an armor whose number an old group carries is no chest.
    assert!(!index.chests.get(50012).unwrap().is_opened_by_server);
    assert!(index.chests.get(10000).is_none() && !index.groups_numbered(10000).is_empty());
}

#[test]
fn database_relations_follow_the_item_proto() {
    let Some((paths, index)) = load() else { return };
    let Ok(database) = DatabaseTables::load(&paths) else { return };
    assert!(!database.source.contains(' '));
    // Sword+0 .. Sword+9: nine steps, whichever grade is asked.
    let chain = database.refine_chain(&index.items, 15);
    assert_eq!(chain.len(), 9);
    assert_eq!((chain[0].from_vnum, chain[8].to_vnum), (10, 19));
    assert!(chain.iter().all(|step| step.recipe.is_some()));
    let sword = index.items.get(19).unwrap();
    assert_eq!(attribute_set_of(sword), Some("weapon"));
    let bonuses = database.possible_bonuses("weapon");
    assert!(bonuses.iter().any(|bonus| !bonus.rare) && bonuses.iter().any(|bonus| bonus.rare));
    assert!(!database.sold_item_vnums().is_empty());
    let material = database.refine_material_vnums().next().unwrap();
    assert!(!database.upgrades_using(&index.items, material).is_empty() || database.refine_material_vnums().count() > 1);
}
