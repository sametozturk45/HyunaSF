//! `header -> handler` registry (Command pattern) and the per-frame handler context.

use std::collections::HashMap;
use std::sync::Arc;

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::wire::WireError;
use thiserror::Error;
use tracing::{debug, error, warn};

use crate::peer::PeerHandle;
use crate::state::DbState;

#[derive(Debug, Error)]
pub enum HandlerError {
    #[error("malformed packet: {0}")]
    MalformedPacket(#[from] WireError),
    #[error("malformed message: {0}")]
    MalformedMessage(#[from] hyunasf_protocol::message_codec::MessageError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("{0}")]
    Protocol(String),
}

/// Everything a handler needs about the request it serves.
#[derive(Clone)]
pub struct HandlerContext {
    pub state: Arc<DbState>,
    pub peer: Arc<PeerHandle>,
}

/// How the session loop runs a handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExecutionMode {
    /// The peer's next frame waits until this handler finished. Preserves the ordering the
    /// original single-threaded loop gave (e.g. `PLAYER_SAVE` followed by `PLAYER_LOAD`).
    #[default]
    Sequential,
    /// Pure read handlers may run concurrently with later frames of the same peer.
    Concurrent,
    /// Runs at once, before frames of the same peer that still wait for the database, and in order with the other
    /// immediate ones. Only for handlers that wait for nothing: the peer's connection is not read meanwhile.
    Immediate,
}

pub trait FrameHandler: Send + Sync {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>>;

    fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Sequential
    }
}

#[derive(Default)]
pub struct HandlerRegistry {
    handlers: HashMap<u8, Arc<dyn FrameHandler>>,
}

impl HandlerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the handler of `header`. Registering a header twice is a programming error.
    pub fn register(&mut self, header: u8, handler: impl FrameHandler + 'static) {
        let previous = self.handlers.insert(header, Arc::new(handler));
        assert!(previous.is_none(), "header {header} registered twice");
    }

    pub fn is_registered(&self, header: u8) -> bool {
        self.handlers.contains_key(&header)
    }

    /// Whether frames of this header go ahead of the waiting ones ([`ExecutionMode::Immediate`]).
    pub fn is_immediate(&self, header: u8) -> bool {
        self.handlers.get(&header).is_some_and(|handler| handler.execution_mode() == ExecutionMode::Immediate)
    }

    /// Runs the handler of `frame.header`. Failures are logged and never close the connection:
    /// frames are length delimited, so one bad packet cannot desynchronise the stream.
    pub async fn dispatch(&self, context: &HandlerContext, frame: DbFrame) {
        let header = frame.header;
        let Some(handler) = self.handlers.get(&header) else {
            warn!(peer = context.peer.id(), header, "no handler registered for packet");
            return;
        };
        debug!(peer = context.peer.id(), header, handle = frame.handle, length = frame.payload.len(), "dispatching frame");

        match handler.execution_mode() {
            ExecutionMode::Sequential | ExecutionMode::Immediate => log_failure(header, handler.handle(context, frame).await),
            ExecutionMode::Concurrent => {
                let (handler, context) = (Arc::clone(handler), context.clone());
                tokio::spawn(async move { log_failure(header, handler.handle(&context, frame).await) });
            }
        }
    }
}

fn log_failure(header: u8, result: Result<(), HandlerError>) {
    if let Err(failure) = result {
        error!(header, %failure, "packet handler failed");
    }
}
