//! Unit tests of `src/client/app/src/game/network.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn refusals_are_explained() {
    assert_eq!(describe_refusal("WRONGPWD"), "şifre yanlış (WRONGPWD)");
    assert_eq!(describe_refusal("ALREADY"), "bu hesap şu an başka bir yerde oyunda (ALREADY)");
    assert_eq!(describe_refusal("???"), "sunucu girişi reddetti (???)");
}

#[test]
fn a_warp_names_its_host_or_keeps_the_current_one() {
    assert_eq!(warp_host(i32::from_le_bytes([127, 0, 0, 1]), "example"), "127.0.0.1");
    assert_eq!(warp_host(i32::from_le_bytes([192, 168, 1, 20]), "example"), "192.168.1.20");
    assert_eq!(warp_host(0, "example"), "example");
}

#[test]
fn the_default_address_is_the_local_development_server() {
    let address = ServerAddress::default();
    assert_eq!((address.host.as_str(), address.auth_port, address.channel_port), ("127.0.0.1", 30001, 30003));
}
