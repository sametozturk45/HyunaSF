//! Unit tests of `src/game/src/db_client.rs`; compiled into that module as its `tests` child.

use super::*;

#[tokio::test]
async fn answers_reach_only_the_connection_that_asked() {
    let (client, mut outbound) = DbClient::new();
    let (mut first, mut second) = (client.open_session(), client.open_session());
    assert_ne!(first.handle(), second.handle());

    first.send(9, Bytes::from_static(&[1]));
    let sent = outbound.recv().await.unwrap();
    assert_eq!((sent.header, sent.handle), (9, first.handle()));

    assert!(client.route(DbFrame { header: 3, handle: second.handle(), payload: Bytes::from_static(&[7]) }));
    assert_eq!(second.inbox.recv().await.unwrap().payload[..], [7]);
    assert!(first.inbox.try_recv().is_err());
    assert!(!client.route(DbFrame { header: 3, handle: 0, payload: Bytes::new() }), "broadcasts are not routed");
}

#[tokio::test]
async fn a_dropped_session_releases_its_handle() {
    let (client, _outbound) = DbClient::new();
    let session = client.open_session();
    let handle = session.handle();
    drop(session);
    assert!(!client.route(DbFrame { header: 1, handle, payload: Bytes::new() }));
}
