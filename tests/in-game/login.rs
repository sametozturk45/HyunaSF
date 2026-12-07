//! Logging in at the auth core (CG_LOGIN3) and at a channel core with the login key (CG_LOGIN2).

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn a_valid_login_registers_its_key_and_the_client_gets_it() {
    let (mut client, _task, mut requests) = connect_with(ServiceRole::Auth, Some(Arc::new(FakeAccounts))).await;
    complete_handshake(&mut client).await;
    client.send(&login3("  Known ", "secret")).await;

    // The db service receives the account data and the key; the client is told the same key.
    let registered = requests.recv().await.unwrap();
    assert_eq!((registered.id, registered.login.to_text_lossy().as_str(), registered.client_key, registered.bill_type), (77, "known", [1, 2, 3, 4], 2));
    assert_eq!(registered.premium_times[..7], [0, 1, 2, 3, 4, 5, 6]);
    let success = AuthSuccess::decode(&mut &client.read(6).await[..]).unwrap();
    assert_eq!((success.header, success.result, success.login_key), (game_to_client::AUTH_SUCCESS, 1, registered.login_key));
    assert!(success.login_key > 0);
}

#[tokio::test]
async fn logins_are_refused_with_the_original_status_texts() {
    let (mut client, _task, _requests) = connect_with(ServiceRole::Auth, Some(Arc::new(FakeAccounts))).await;
    complete_handshake(&mut client).await;
    for (login, password, expected) in [("x", "secret", "NOID"), ("bad login", "secret", "NOID"), ("nobody", "secret", "NOID"), ("known", "wrong", "WRONGPWD"), ("second", "wrong", "WRONGPWD"), ("banned", "secret", "BLOCK")] {
        client.send(&login3(login, password)).await;
        assert_eq!(failure_status(&mut client).await, expected, "login {login:?}");
    }
}

#[tokio::test]
async fn the_same_login_cannot_be_used_twice_at_once() {
    let (mut client, _task, mut requests) = connect_with(ServiceRole::Auth, Some(Arc::new(FakeAccounts))).await;
    complete_handshake(&mut client).await;
    client.send(&login3("known", "secret")).await;
    requests.recv().await.unwrap();
    client.read(6).await; // AUTH_SUCCESS
    client.send(&login3("KNOWN", "secret")).await;
    assert_eq!(failure_status(&mut client).await, "ALREADY");
}

#[tokio::test]
async fn a_login_by_key_leads_to_the_select_phase_with_the_character_list() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    assert_eq!(complete_handshake(&mut client).await, PHASE_LOGIN);
    client.send(&login2("  Hero ", 111)).await;

    // GC_EMPIRE, GC_PHASE(SELECT), GC_LOGIN_SUCCESS (new slot variant).
    let empire = Empire::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!((empire.header, empire.empire), (game_to_client::EMPIRE, 2));
    let phase = Phase::decode(&mut &client.read(2).await[..]).unwrap();
    assert_eq!(u32::from(phase.phase), PHASE_SELECT);
    let success = LoginSuccess::decode(&mut &client.read(<LoginSuccess as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(success.header, game_to_client::LOGIN_SUCCESS_NEWSLOT);
    let hero = &success.players[0];
    assert_eq!((hero.id, hero.name.to_text_lossy().as_str()), (900, "hero"));
    // The character stands on map 1, hosted by the core announced for it.
    assert_eq!((hero.addr, hero.port), (i32::from_le_bytes([10, 1, 2, 3]), 30003));
    assert_eq!(success.players[1].id, 0);
}

#[tokio::test]
async fn an_unknown_login_key_is_refused_with_noid() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    complete_handshake(&mut client).await;
    client.send(&login2("hero", 999)).await;
    assert_eq!(failure_status(&mut client).await, "NOID");
}

#[tokio::test]
async fn a_character_on_a_position_no_core_hosts_gets_no_address() {
    let (mut client, _task, _requests, _context) = connect_full(ServiceRole::GameChannelCore, None).await;
    complete_handshake(&mut client).await;
    client.send(&login2("faraway", 111)).await;
    client.read(2 + 2).await;
    let success = LoginSuccess::decode(&mut &client.read(<LoginSuccess as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    // Neither (9000, 9000) nor the empire-2 start position lies on a hosted map: nothing to connect to.
    assert_eq!((success.players[0].addr, success.players[0].port), (0, 0));
    assert_eq!((success.players[0].x, success.players[0].y), (55_700, 157_900), "the character was moved to its empire start");
}
