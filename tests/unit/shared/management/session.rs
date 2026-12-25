//! Unit tests of `src/shared/management/src/session.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::management::{ManagementRequest, ManagementResponse};
use tokio::io::{DuplexStream, duplex};

fn key(letter: char) -> ManagementKey {
    ManagementKey::from_text(&letter.to_string().repeat(MINIMUM_KEY_LENGTH)).unwrap()
}

fn operator() -> Operator {
    Operator { name: "Ayşe".into(), tool: ToolKind::Tools }
}

async fn greeted() -> (Session<DuplexStream>, Session<DuplexStream>) {
    let (near, far) = duplex(64 * 1024);
    let (secret, somebody) = (key('a'), operator());
    let (client, server) = tokio::join!(greet_server(near, &secret, &somebody), greet_client(far, &secret));
    let (server, who) = server.unwrap();
    assert_eq!(who, operator());
    (client.unwrap(), server)
}

#[test]
fn a_short_key_is_no_key_and_no_key_is_printed() {
    assert!(ManagementKey::from_text("").is_none());
    assert!(ManagementKey::from_text(&"a".repeat(MINIMUM_KEY_LENGTH - 1)).is_none());
    assert!(ManagementKey::from_text(&format!("{}   ", "a".repeat(MINIMUM_KEY_LENGTH - 1))).is_none(), "spaces do not count");
    assert_eq!(format!("{:?}", key('a')), "ManagementKey(..)");
}

#[tokio::test]
async fn both_sides_with_the_same_key_understand_each_other() {
    let (mut client, mut server) = greeted().await;
    for _ in 0..3 {
        client.send(&ManagementRequest::Kick { player_id: 7 }).await.unwrap();
        assert_eq!(server.receive().await.unwrap(), Some(ManagementRequest::Kick { player_id: 7 }));
        server.send(&ManagementResponse::Kicked).await.unwrap();
        assert_eq!(client.receive().await.unwrap(), Some(ManagementResponse::Kicked));
    }
    drop(client);
    assert_eq!(server.receive::<ManagementRequest>().await.unwrap(), None);
}

#[tokio::test]
async fn another_key_is_noticed_by_both_sides() {
    let (near, far) = duplex(4096);
    let (one, other, somebody) = (key('a'), key('b'), operator());
    let server = async move { greet_client(far, &other).await.map(|_| ()) };
    let (client, server) = tokio::join!(greet_server(near, &one, &somebody), server);
    assert!(matches!(client.map(|_| ()), Err(SessionError::WrongKey)));
    assert!(matches!(server, Err(SessionError::WrongKey)));
}

/// Somebody who listens on the port and pretends to be the server does not have the key either.
#[tokio::test]
async fn a_server_without_the_key_is_not_believed() {
    let (near, mut far) = duplex(4096);
    let impostor = async {
        write_block(&mut far, &ServerGreeting { version: PROTOCOL_VERSION, number: [1; 32] }.to_message_bytes()).await.unwrap();
        read_block(&mut far, 1024).await.unwrap();
        write_block(&mut far, &[2; 32]).await.unwrap();
    };
    let (secret, somebody) = (key('a'), operator());
    let (client, ()) = tokio::join!(greet_server(near, &secret, &somebody), impostor);
    assert!(matches!(client.map(|_| ()), Err(SessionError::WrongKey)));
}

#[tokio::test]
async fn changed_repeated_and_returned_messages_are_refused() {
    // The bytes of the first and the second message of a client.
    async fn recorded() -> (Session<DuplexStream>, Session<DuplexStream>, Vec<u8>, Vec<u8>) {
        let (mut client, mut server) = greeted().await;
        client.send(&ManagementRequest::Kick { player_id: 7 }).await.unwrap();
        let first = read_block(&mut server.stream, 1024).await.unwrap().unwrap();
        client.send(&ManagementRequest::Kick { player_id: 8 }).await.unwrap();
        let second = read_block(&mut server.stream, 1024).await.unwrap().unwrap();
        (client, server, first, second)
    }

    let (mut client, mut server, mut first, _) = recorded().await;
    first[1] ^= 1;
    write_block(&mut client.stream, &first).await.unwrap();
    assert!(matches!(server.receive::<ManagementRequest>().await, Err(SessionError::Forged)));

    let (mut client, mut server, first, _) = recorded().await;
    write_block(&mut client.stream, &first).await.unwrap();
    assert!(server.receive::<ManagementRequest>().await.unwrap().is_some());
    write_block(&mut client.stream, &first).await.unwrap();
    assert!(matches!(server.receive::<ManagementRequest>().await, Err(SessionError::Forged)), "repeated");

    let (mut client, mut server, _, second) = recorded().await;
    write_block(&mut client.stream, &second).await.unwrap();
    assert!(matches!(server.receive::<ManagementRequest>().await, Err(SessionError::Forged)), "the first one is missing");

    let (mut client, mut server, first, _) = recorded().await;
    write_block(&mut server.stream, &first).await.unwrap();
    assert!(matches!(client.receive::<ManagementRequest>().await, Err(SessionError::Forged)), "its own message came back");
}

#[tokio::test]
async fn nobody_gets_the_server_to_reserve_memory_before_the_greeting() {
    let (mut near, far) = duplex(4096);
    near.write_all(&u32::MAX.to_le_bytes()).await.unwrap();
    assert!(matches!(greet_client(far, &key('a')).await.map(|_| ()), Err(SessionError::TooLong(_))));
}

#[tokio::test]
async fn another_version_is_told_apart_from_a_wrong_key() {
    let (mut near, far) = duplex(4096);
    write_block(&mut near, &2u16.to_le_bytes()).await.unwrap();
    assert!(matches!(greet_client(far, &key('a')).await.map(|_| ()), Err(SessionError::OtherVersion { theirs: 2 })));
}

#[tokio::test]
async fn the_operator_has_a_name() {
    for name in [String::new(), "  ".into(), "a".repeat(65), "iki\nsatır".into()] {
        let (near, _far) = duplex(4096);
        assert!(matches!(greet_server(near, &key('a'), &Operator { name, tool: ToolKind::Tools }).await.map(|_| ()), Err(SessionError::BadOperatorName)));
    }
}
