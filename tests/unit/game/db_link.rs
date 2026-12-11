//! Unit tests of `src/game/src/db_link.rs`; compiled into that module as its `tests` child.

use super::*;

fn config(role: ServiceRole, maps: Vec<i32>) -> GameServiceConfig {
    GameServiceConfig {
        role,
        hostname: "srv1-ch2-core1".into(),
        channel: 2,
        client_port: 30201,
        peer_port: 30251,
        db_address: "db".into(),
        db_port: 30000,
        public_ip: "203.0.113.9".into(),
        allowed_maps: maps,
        account_sql: None,
        map_dir: "/data/maps".into(),
        group_dir: "/data/locale".into(),
        data_dir: "/data/game".into(),
        is_emotion_mask_required: false,
    }
}

#[test]
fn setup_frame_carries_the_core_identity() {
    let frame = build_setup_frame(&config(ServiceRole::GameChannelCore, vec![1, 21, 41]));
    assert_eq!(frame.header, game_to_db::SETUP);
    let setup = Setup::decode(&mut &frame.payload[..]).unwrap();
    assert_eq!((setup.channel, setup.listen_port, setup.p2p_port, setup.auth_server), (2, 30201, 30251, 0));
    assert_eq!(setup.public_ip.to_text_lossy(), "203.0.113.9");
    assert_eq!(&setup.maps[..4], &[1, 21, 41, 0]);
}

#[test]
fn auth_core_sets_the_auth_flag() {
    let frame = build_setup_frame(&config(ServiceRole::Auth, vec![]));
    assert_eq!(Setup::decode(&mut &frame.payload[..]).unwrap().auth_server, 1);
}
