//! Unit tests of `src/shared/common/src/config.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn parses_colon_flavour() {
    let config = LegacyConfig::parse("PORT: 30003\n# comment\nMAP_ALLOW: 1 21 41\nMAP_ALLOW: 3\n");
    assert_eq!(config.get_required::<u16>("PORT").unwrap(), 30003);
    assert_eq!(config.get_list::<u32>("MAP_ALLOW").unwrap(), vec![1, 21, 41, 3]);
}

#[test]
fn parses_equals_flavour_with_quotes() {
    let config = LegacyConfig::parse("SQL_PLAYER = \"db player mt2 secret 3306\"\nBIND_PORT = 30000\n");
    assert_eq!(config.get("SQL_PLAYER"), Some("db player mt2 secret 3306"));
    assert_eq!(config.get_required::<u16>("BIND_PORT").unwrap(), 30000);
}

#[test]
fn overrides_replace_every_previous_occurrence() {
    let config = LegacyConfig::parse("PORT: 1\nMAP_ALLOW: 1 2\nMAP_ALLOW: 3\nKEEP: yes\n").with_overrides([
        ("PORT".to_string(), "30203".to_string()),
        ("MAP_ALLOW".to_string(), " 61 62 ".to_string()),
        ("NEW_KEY".to_string(), "x".to_string()),
    ]);
    assert_eq!(config.get_required::<u16>("PORT").unwrap(), 30203);
    assert_eq!(config.get_list::<u32>("MAP_ALLOW").unwrap(), vec![61, 62]);
    assert_eq!(config.get("KEEP"), Some("yes"));
    assert_eq!(config.get("NEW_KEY"), Some("x"));
}

#[test]
fn sql_endpoint_orders_differ() {
    let game = SqlEndpoint::parse_game_order("PLAYER_SQL", "mariadb mt2 pw srv1_player 3306").unwrap();
    let db = SqlEndpoint::parse_db_order("SQL_PLAYER", "mariadb srv1_player mt2 pw 3306").unwrap();
    assert_eq!(game, db);
}

#[test]
fn missing_and_invalid_keys_are_reported() {
    let config = LegacyConfig::parse("PORT: abc");
    assert!(matches!(config.get_required::<u16>("PORT"), Err(ConfigError::InvalidValue { .. })));
    assert!(matches!(config.get_required::<u16>("NOPE"), Err(ConfigError::MissingKey(_))));
}
