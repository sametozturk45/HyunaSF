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
