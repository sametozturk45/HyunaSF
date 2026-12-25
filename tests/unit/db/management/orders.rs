//! Unit tests of `src/db/src/management/orders.rs`; compiled into that module as its `tests` child.

use super::*;
use std::sync::Arc;

use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::management::CharacterOrder;
use tokio::sync::mpsc::UnboundedReceiver;

fn core() -> (Arc<PeerHandle>, UnboundedReceiver<DbFrame>) {
    let (peer, frames) = PeerHandle::new(([127, 0, 0, 1], 1).into());
    (Arc::new(peer), frames)
}

fn kick() -> CoreOrder {
    CoreOrder::ToCharacter { player_id: 7, order: CharacterOrder::Kick }
}

fn send(orders: &Arc<CoreOrders>, peer: &Arc<PeerHandle>) -> tokio::task::JoinHandle<Result<CoreAnswer, ManagementFailure>> {
    let (orders, peer) = (Arc::clone(orders), Arc::clone(peer));
    tokio::spawn(async move { orders.send(&peer, &kick()).await })
}

#[tokio::test]
async fn every_order_gets_its_own_answer() {
    let (orders, (peer, mut frames)) = (Arc::new(CoreOrders::default()), core());
    let first = send(&orders, &peer);
    let first_frame = frames.recv().await.unwrap();
    let second = send(&orders, &peer);
    let second_frame = frames.recv().await.unwrap();
    assert_eq!(first_frame.header, DB_TO_GAME_ORDER);
    assert_eq!(CoreOrder::from_message_bytes(&first_frame.payload).unwrap(), kick());

    assert!(orders.complete(peer.id(), second_frame.handle, CoreAnswer::Announced { reached: 3 }));
    assert!(orders.complete(peer.id(), first_frame.handle, CoreAnswer::Failed { failure: ManagementFailure::NotInGame }));
    assert_eq!(second.await.unwrap(), Ok(CoreAnswer::Announced { reached: 3 }));
    assert_eq!(first.await.unwrap(), Err(ManagementFailure::NotInGame));
    assert!(!orders.complete(peer.id(), first_frame.handle, CoreAnswer::Kicked), "it was answered already");
}

#[tokio::test]
async fn another_core_cannot_answer() {
    let (orders, (peer, mut frames), (stranger, _)) = (Arc::new(CoreOrders::default()), core(), core());
    let sent = send(&orders, &peer);
    let number = frames.recv().await.unwrap().handle;
    assert!(!orders.complete(stranger.id(), number, CoreAnswer::Kicked));
    assert!(orders.complete(peer.id(), number, CoreAnswer::Kicked));
    assert_eq!(sent.await.unwrap(), Ok(CoreAnswer::Kicked));
}

#[tokio::test(start_paused = true)]
async fn silence_and_a_lost_core_leave_the_outcome_open() {
    let (orders, (peer, mut frames)) = (Arc::new(CoreOrders::default()), core());
    assert_eq!(send(&orders, &peer).await.unwrap(), Err(ManagementFailure::OutcomeUnknown));
    let late = frames.recv().await.unwrap().handle;
    assert!(!orders.complete(peer.id(), late, CoreAnswer::Kicked), "nobody waits any more");

    let sent = send(&orders, &peer);
    frames.recv().await.unwrap();
    orders.forget_peer(peer.id());
    assert_eq!(sent.await.unwrap(), Err(ManagementFailure::OutcomeUnknown));

    // This one never got the order.
    drop(frames);
    assert_eq!(orders.send(&peer, &kick()).await, Err(ManagementFailure::NoGameCore));
    assert!(orders.lock().is_empty());
}
