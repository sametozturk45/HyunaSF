//! Multiplexed access to the db service for many client connections.
//!
//! Every client connection (`DESC`) owns a handle. Requests to the db service carry it, the db service copies it
//! into the answer, and the link task routes the answer back to the connection that asked. Frames with handle 0
//! (broadcasts) are not routed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use hyunasf_protocol::db_frame::DbFrame;
use tokio::sync::mpsc;

type Route = mpsc::UnboundedSender<DbFrame>;

#[derive(Clone)]
pub struct DbClient {
    outbound: mpsc::UnboundedSender<DbFrame>,
    routes: Arc<Mutex<HashMap<u32, Route>>>,
    next_handle: Arc<AtomicU32>,
}

impl DbClient {
    /// The client and the receiver the link task drains to send frames to the db service.
    pub fn new() -> (Self, mpsc::UnboundedReceiver<DbFrame>) {
        let (outbound, receiver) = mpsc::unbounded_channel();
        (Self { outbound, routes: Arc::default(), next_handle: Arc::new(AtomicU32::new(1)) }, receiver)
    }

    /// Opens the conversation of one client connection.
    pub fn open_session(&self) -> DbSession {
        let handle = self.next_handle.fetch_add(1, Ordering::Relaxed).max(1);
        let (route, inbox) = mpsc::unbounded_channel();
        self.routes.lock().expect("db routes poisoned").insert(handle, route);
        DbSession { handle, inbox, client: self.clone() }
    }

    /// Hands an answer to the connection it belongs to; `false` when nobody waits for that handle.
    pub fn route(&self, frame: DbFrame) -> bool {
        if frame.handle == 0 {
            return false;
        }
        let route = self.routes.lock().expect("db routes poisoned").get(&frame.handle).cloned();
        route.is_some_and(|route| route.send(frame).is_ok())
    }

    /// Sends a frame that no connection waits an answer for (the handle is chosen by the caller).
    pub fn send_frame(&self, frame: DbFrame) {
        let _ = self.outbound.send(frame);
    }
}

/// The db conversation of one client connection; the handle is released when it is dropped.
pub struct DbSession {
    handle: u32,
    pub inbox: mpsc::UnboundedReceiver<DbFrame>,
    client: DbClient,
}

impl DbSession {
    pub fn handle(&self) -> u32 {
        self.handle
    }

    /// Sends a request under this connection's handle.
    pub fn send(&self, header: u8, payload: Bytes) {
        self.client.send_frame(DbFrame { header, handle: self.handle, payload });
    }
}

impl Drop for DbSession {
    fn drop(&mut self) {
        self.client.routes.lock().expect("db routes poisoned").remove(&self.handle);
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/db_client.rs"]
mod tests;
