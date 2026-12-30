//! Unit tests of `src/client/app/src/game/server_list.rs`; compiled into that module as its `tests` child.

use super::*;

const LIST: &str = "# servers\nname = Test\nhost = example\nauth-port = 1\nchannel = 1 10 First channel\nchannel = 2   20   Second\n";

#[test]
fn the_built_in_list_names_the_local_development_server() {
    let servers = ServerList::built_in();
    assert_eq!(servers.address_of(0), Some(ServerAddress { host: "127.0.0.1".into(), auth_port: 30001, channel_port: 30003 }));
    assert_eq!(servers.channels.iter().map(|channel| (channel.number, channel.port)).collect::<Vec<_>>(), [(1, 30003), (2, 30201)]);
}

#[test]
fn a_list_names_its_channels_by_number_port_and_name() {
    let servers = ServerList::parse(LIST).unwrap();
    assert_eq!((servers.server_name.as_str(), servers.host.as_str(), servers.auth_port), ("Test", "example", 1));
    assert_eq!(servers.channels, [Channel { number: 1, name: "First channel".into(), port: 10 }, Channel { number: 2, name: "Second".into(), port: 20 }]);
    assert_eq!((servers.index_of(2), servers.index_of(3), servers.address_of(2)), (Some(1), None, None));
}

#[test]
fn a_mistake_in_the_list_is_told() {
    let without = |start: &str| LIST.lines().filter(|line| !line.starts_with(start)).collect::<Vec<_>>().join("\n");
    for broken in [without("name"), without("host"), without("auth-port"), without("channel"), format!("{LIST}colour = red\n"), format!("{LIST}channel = 3 30\n"), format!("{LIST}channel = 1 30 Again\n"), format!("{LIST}just words\n")] {
        assert!(ServerList::parse(&broken).is_err(), "{broken}");
    }
}

#[test]
fn the_command_line_wins_over_the_list() {
    let mut servers = ServerList::parse(LIST).unwrap();
    assert_eq!(servers.apply(&AddressOverrides::default()), None);
    assert_eq!(servers, ServerList::parse(LIST).unwrap());
    assert_eq!(servers.apply(&AddressOverrides { host: Some("other".into()), auth_port: Some(5), channel_port: Some(20) }), Some(1), "the channel with that port");
    assert_eq!(servers.address_of(1), Some(ServerAddress { host: "other".into(), auth_port: 5, channel_port: 20 }));
    assert_eq!(servers.apply(&AddressOverrides { channel_port: Some(77), ..AddressOverrides::default() }), Some(2), "a channel of its own");
    assert_eq!(servers.address_of(2).unwrap().channel_port, 77);
}
