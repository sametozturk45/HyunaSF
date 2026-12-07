//! Boot tables against the seeded MariaDB. Every loader is cross-checked with an independent
//! `COUNT(*)` and, where the mapping is non-trivial, with a direct SQL read of the same row.
//! Run with `tools/test-db.sh`.

mod common;

use std::path::PathBuf;

use hyunasf_db_service::boot::BootData;
use hyunasf_db_service::repository::boot::parse_material_pairs;
use hyunasf_protocol::generated::constants::{
    ATTRIBUTE_SET_ACCE, ATTRIBUTE_SET_COSTUME_BODY, ATTRIBUTE_SET_GLOVE, ATTRIBUTE_SET_SHINE, ATTRIBUTE_SET_WEAPON,
};
use sqlx::{MySqlPool, Row};

use common::start_server_with_database;

async fn count(pool: &MySqlPool, sql: &str) -> usize {
    sqlx::query_scalar::<_, i64>(sql).fetch_one(pool).await.unwrap() as usize
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn simple_tables_load_every_row() {
    let server = start_server_with_database().await;
    let (repository, pool) = (&server.state.boot_tables, &server.state.pools.player);

    assert_eq!(repository.load_banword_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM banword").await);
    assert_eq!(repository.load_land_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM land WHERE enable = 'YES'").await);
    assert_eq!(repository.load_object_proto_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM object_proto").await);
    assert_eq!(repository.load_object_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM object").await);
    assert_eq!(repository.load_refine_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM refine_proto").await);
    assert_eq!(repository.load_skill_table().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM skill_proto").await);
    assert_eq!(repository.load_biolog_missions().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM biolog_missions").await);
    assert_eq!(repository.load_biolog_rewards().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM biolog_rewards").await);
    assert_eq!(repository.load_biolog_monsters().await.unwrap().len(), count(pool, "SELECT COUNT(*) FROM biolog_monsters").await);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn shops_are_grouped_with_their_items_in_vnum_order() {
    let server = start_server_with_database().await;
    let pool = &server.state.pools.player;
    let shops = server.state.boot_tables.load_shop_table().await.unwrap();

    assert_eq!(shops.len(), count(pool, "SELECT COUNT(*) FROM shop").await);
    assert!(shops.windows(2).all(|pair| pair[0].vnum < pair[1].vnum), "shops come ordered by vnum, one entry each");
    for shop in &shops {
        let expected = count(pool, &format!("SELECT COUNT(*) FROM shop_item WHERE shop_vnum = {}", shop.vnum)).await;
        assert_eq!(shop.item_count as usize, expected, "item count of shop {}", shop.vnum);
        let items = &shop.items[..shop.item_count as usize];
        assert!(items.windows(2).all(|pair| pair[0].vnum <= pair[1].vnum), "items of shop {} are ordered by vnum", shop.vnum);
    }
    // The first shop's npc comes straight from the `shop` row.
    let npc: i64 = sqlx::query_scalar("SELECT CAST(npc_vnum AS SIGNED) FROM shop WHERE vnum = ?").bind(shops[0].vnum).fetch_one(pool).await.unwrap();
    assert_eq!(i64::from(shops[0].npc_vnum), npc);
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn refine_materials_end_at_the_first_empty_slot() {
    let server = start_server_with_database().await;
    let refines = server.state.boot_tables.load_refine_table().await.unwrap();
    assert!(!refines.is_empty());
    for refine in &refines {
        let count = refine.material_count as usize;
        assert!(count <= 5);
        assert!(refine.materials[..count].iter().all(|material| material.vnum != 0), "refine {}: materials before the end marker are set", refine.id);
        if count < 5 {
            assert_eq!(refine.materials[count].vnum, 0, "refine {}: the list ends at an empty vnum", refine.id);
        }
    }
    assert!(refines.iter().any(|refine| refine.material_count > 0), "the seed has refines with materials");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn skills_carry_text_and_enum_columns() {
    let server = start_server_with_database().await;
    let pool = &server.state.pools.player;
    let skills = server.state.boot_tables.load_skill_table().await.unwrap();
    assert!(skills.windows(2).all(|pair| pair[0].vnum < pair[1].vnum), "ordered by vnum");

    let first = &skills[0];
    let row = sqlx::query("SELECT szName, CAST(szPointOn AS CHAR), CAST(setFlag+0 AS SIGNED), CAST(eSkillType+0 AS SIGNED) FROM skill_proto ORDER BY dwVnum LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(first.name.as_bytes(), row.get::<Vec<u8>, _>(0).as_slice());
    assert_eq!(first.point_on.as_bytes(), row.get::<Vec<u8>, _>(1).as_slice(), "an ENUM column arrives as its text");
    // A SET column arrives as its bit mask; rows without flags are NULL in SQL and 0 here.
    assert_eq!(i64::from(first.flag), row.get::<Option<i64>, _>(2).unwrap_or(0));
    assert_eq!(i64::from(first.skill_attr_type), row.get::<i64, _>(3), "eSkillType is the ENUM ordinal");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn item_attribute_tables_map_columns_to_attribute_sets() {
    let server = start_server_with_database().await;
    let pool = &server.state.pools.player;
    let repository = &server.state.boot_tables;

    let attrs = repository.load_item_attr_table().await.unwrap();
    assert_eq!(attrs.len(), count(pool, "SELECT COUNT(*) FROM item_attr").await);
    let row = sqlx::query("SELECT CAST(apply AS CHAR), CAST(apply+0 AS SIGNED), CAST(prob AS SIGNED), CAST(lv3 AS SIGNED), CAST(weapon AS SIGNED), CAST(glove AS SIGNED) FROM item_attr ORDER BY apply LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(attrs[0].apply.as_bytes(), row.get::<Vec<u8>, _>(0).as_slice());
    assert_eq!(i64::from(attrs[0].apply_index), row.get::<i64, _>(1), "apply+0 is the ENUM ordinal (1-based)");
    assert_eq!(i64::from(attrs[0].prob), row.get::<i64, _>(2));
    assert_eq!(i64::from(attrs[0].values[2]), row.get::<i64, _>(3), "lv3 is the third value");
    assert_eq!(i64::from(attrs[0].max_level_by_set[ATTRIBUTE_SET_WEAPON as usize]), row.get::<i64, _>(4));
    assert_eq!(i64::from(attrs[0].max_level_by_set[ATTRIBUTE_SET_GLOVE as usize]), row.get::<i64, _>(5));

    let rares = repository.load_item_rare_table().await.unwrap();
    assert_eq!(rares.len(), count(pool, "SELECT COUNT(*) FROM item_attr_rare").await);
    let row = sqlx::query("SELECT CAST(costume_body AS SIGNED) FROM item_attr_rare ORDER BY apply LIMIT 1").fetch_one(pool).await.unwrap();
    assert_eq!(i64::from(rares[0].max_level_by_set[ATTRIBUTE_SET_COSTUME_BODY as usize]), row.get::<i64, _>(0));

    let costumes = repository.load_item_attr_costume_table().await.unwrap();
    assert_eq!(costumes.len(), count(pool, "SELECT COUNT(*) FROM item_attr_costumes").await);
    let row = sqlx::query("SELECT CAST(costume_acce AS SIGNED), CAST(costume_shine AS SIGNED), CAST(`type`+0 AS SIGNED) FROM item_attr_costumes ORDER BY apply LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(i64::from(costumes[0].max_level_by_set[ATTRIBUTE_SET_ACCE as usize]), row.get::<i64, _>(0));
    assert_eq!(i64::from(costumes[0].max_level_by_set[ATTRIBUTE_SET_SHINE as usize]), row.get::<i64, _>(1));
    assert_eq!(i64::from(costumes[0].type_index), row.get::<i64, _>(2));
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn object_protos_parse_materials_and_place_the_npc() {
    let server = start_server_with_database().await;
    let pool = &server.state.pools.player;
    let protos = server.state.boot_tables.load_object_proto_table().await.unwrap();

    let rows = sqlx::query("SELECT CAST(vnum AS SIGNED), materials, CAST(reg_2 AS SIGNED), CAST(reg_4 AS SIGNED) FROM object_proto ORDER BY vnum").fetch_all(pool).await.unwrap();
    assert_eq!(protos.len(), rows.len());
    for (proto, row) in protos.iter().zip(&rows) {
        assert_eq!(i64::from(proto.vnum), row.get::<i64, _>(0));
        let expected = parse_material_pairs(&row.get::<Vec<u8>, _>(1));
        for (slot, (item_vnum, material_count)) in expected.iter().take(5).enumerate() {
            assert_eq!((proto.materials[slot].item_vnum, proto.materials[slot].count), (*item_vnum as u32, *material_count as u32), "vnum {}", proto.vnum);
        }
        let region_extent = row.get::<i64, _>(2).max(row.get::<i64, _>(3)) as i32;
        assert_eq!((proto.npcx, proto.npcy), (0, region_extent + 300), "the building NPC stands 300 units behind the region");
    }
    assert!(protos.iter().any(|proto| proto.materials[0].item_vnum != 0), "the seed has buildings with materials");
}

#[tokio::test]
#[ignore = "needs MariaDB: run tools/test-db.sh"]
async fn boot_data_loads_everything_including_the_proto_files() {
    let server = start_server_with_database().await;
    let proto_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extern/legacy/server/main/srv1/share/conf");
    let data = BootData::load(&server.state.boot_tables, &proto_dir).await.expect("the seeded database and shipped protos load");

    assert_eq!((data.items.len(), data.mobs.len()), (11_627, 2_945));
    assert!(!data.shops.is_empty() && !data.skills.is_empty() && !data.item_attrs.is_empty());
    assert_eq!((data.biolog_missions.len(), data.biolog_rewards.len(), data.biolog_monsters.len()), (10, 10, 5));
    assert!(!data.warnings.is_empty(), "the shipped proto files contain values the original ignored silently");
}
