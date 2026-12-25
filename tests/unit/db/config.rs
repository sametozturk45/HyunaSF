//! Unit tests of `src/db/src/config.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn parses_the_shipped_db_conf() {
    let config = LegacyConfig::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/docker/config/db.conf")).unwrap();
    let parsed = DbServiceConfig::from_legacy(&config).unwrap();
    assert_eq!(parsed.bind_port, 30000);
    assert_eq!(parsed.player_database.database, "srv1_player");
    assert_eq!(parsed.player_database.host, "mariadb");
    assert_eq!(parsed.item_id_range, (100_000_000, 200_000_000));
    assert_eq!(parsed.player_id_start, 100);
    assert!(!parsed.proto_from_db);
    assert_eq!(parsed.charset, "latin1");
}

fn management_of(key: &str) -> Option<ManagementConfig> {
    let text = format!("{}\nMANAGEMENT_KEY = \"{key}\"\n", std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/docker/config/db.conf")).unwrap());
    let path = std::env::temp_dir().join(format!("hyunasf-db-conf-{}-{}", std::process::id(), key.len()));
    std::fs::write(&path, text).unwrap();
    let config = DbServiceConfig::from_legacy(&LegacyConfig::load(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    config.management
}

#[test]
fn the_management_channel_is_closed_without_a_real_key_and_local_by_default() {
    assert!(management_of("").is_none());
    assert!(management_of("short").is_none());
    let open = management_of(&"k".repeat(MINIMUM_KEY_LENGTH)).unwrap();
    assert!(open.bind_address.is_loopback());
    assert_eq!(open.port, MANAGEMENT_DEFAULT_PORT);
    assert!(!format!("{open:?}").contains("kkk"), "the key is never printed");
}
