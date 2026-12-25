//! Orders to the game cores and the wait for their answers.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use bytes::Bytes;
use hyunasf_protocol::management::headers::DB_TO_GAME_ORDER;
use hyunasf_protocol::management::{CoreAnswer, CoreOrder, ManagementFailure};
use hyunasf_protocol::message_codec::MessageCodec;
use tokio::sync::oneshot;

use crate::peer::{PeerHandle, PeerId};

/// How long a core may take. An order is carried out between two packets of a character, so this is generous.
const ANSWER_PATIENCE: Duration = Duration::from_secs(5);

struct PendingOrder {
    peer: PeerId,
    answer: oneshot::Sender<CoreAnswer>,
}

#[derive(Default)]
pub struct CoreOrders {
    pending: Mutex<HashMap<u32, PendingOrder>>,
    last_number: AtomicU32,
}

impl CoreOrders {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u32, PendingOrder>> {
        self.pending.lock().expect("core orders poisoned")
    }

    /// Sends an order and waits for the answer; an answer that is a failure is returned as one. No answer means that
    /// nobody knows whether the core carried it out.
    pub async fn send(&self, peer: &PeerHandle, order: &CoreOrder) -> Result<CoreAnswer, ManagementFailure> {
        let number = self.last_number.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let (sender, answer) = oneshot::channel();
        self.lock().insert(number, PendingOrder { peer: peer.id(), answer: sender });
        if !peer.send_raw(DB_TO_GAME_ORDER, number, Bytes::from(order.to_message_bytes())) {
            self.lock().remove(&number);
            return Err(ManagementFailure::NoGameCore);
        }
        let answered = tokio::time::timeout(ANSWER_PATIENCE, answer).await;
        self.lock().remove(&number);
        match answered {
            Ok(Ok(CoreAnswer::Failed { failure })) => Err(failure),
            Ok(Ok(answer)) => Ok(answer),
            // Too late, or the core is gone.
            Ok(Err(_)) | Err(_) => Err(ManagementFailure::OutcomeUnknown),
        }
    }

    /// Takes the answer of a core; `false` when no order of that number waits for this core.
    pub fn complete(&self, peer: PeerId, number: u32, answer: CoreAnswer) -> bool {
        let mut pending = self.lock();
        if pending.get(&number).is_none_or(|order| order.peer != peer) {
            return false;
        }
        pending.remove(&number).is_some_and(|order| order.answer.send(answer).is_ok())
    }

    /// The core is gone: nobody waits for it any longer.
    pub fn forget_peer(&self, peer: PeerId) {
        self.lock().retain(|_, order| order.peer != peer);
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/management/orders.rs"]
mod tests;
