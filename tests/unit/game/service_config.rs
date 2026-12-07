//! Unit tests of `src/game/src/service_config.rs`; compiled into that module as its `tests` child.

use super::*;

const SHARED_CONFIG: &str = "DB_ADDR: db\nDB_PORT: 30000\nPROXY_IP: 127.0.0.1\nHOSTNAME: placeholder\nCHANNEL: 1\nPORT: 1\nP2P_PORT: 2\n";

fn overrides(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
}

#[test]
fn per_instance_values_come_from_overrides() {
    let config = LegacyConfig::parse(SHARED_CONFIG).with_overrides(overrides(&[
        ("HOSTNAME", "srv1-ch2-core1"),
        ("CHANNEL", "2"),
        ("PORT", "30201"),
        ("P2P_PORT", "30251"),
        ("MAP_ALLOW", "1 21 41"),
        ("PROXY_IP", "203.0.113.9"),
    ]));
    let parsed = GameServiceConfig::from_legacy(&config).unwrap();
    assert_eq!(parsed.role, ServiceRole::GameChannelCore);
    assert_eq!((parsed.channel, parsed.client_port, parsed.peer_port), (2, 30201, 30251));
    assert_eq!(parsed.allowed_maps, vec![1, 21, 41]);
    assert_eq!(parsed.public_ip, "203.0.113.9");
}

#[test]
fn auth_role_is_detected_from_the_config() {
    let config = LegacyConfig::parse(&format!("{SHARED_CONFIG}AUTH_SERVER: master\n"));
    assert_eq!(GameServiceConfig::from_legacy(&config).unwrap().role, ServiceRole::Auth);
}

#[test]
fn too_many_maps_are_rejected() {
    let maps = (1..=33).map(|map| map.to_string()).collect::<Vec<_>>().join(" ");
    let config = LegacyConfig::parse(SHARED_CONFIG).with_overrides(overrides(&[("MAP_ALLOW", &maps)]));
    assert!(GameServiceConfig::from_legacy(&config).is_err());
}
