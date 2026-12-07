//! Accept loop and per-peer session tasks.

use std::net::SocketAddr;
use std::sync::Arc;

use futures::{SinkExt, StreamExt};
use hyunasf_protocol::db_frame::{DbFrame, DbFrameCodec};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_util::codec::{FramedRead, FramedWrite};
use tracing::{info, warn};

use crate::dispatch::{HandlerContext, HandlerRegistry};
use crate::peer::PeerHandle;
use crate::state::DbState;

pub struct DbServer {
    state: Arc<DbState>,
    registry: Arc<HandlerRegistry>,
}

impl DbServer {
    pub fn new(state: Arc<DbState>, registry: HandlerRegistry) -> Self {
        Self { state, registry: Arc::new(registry) }
    }

    /// Accepts peers until the task is cancelled.
    pub async fn run(&self, listener: TcpListener) {
        loop {
            match listener.accept().await {
                Ok((stream, address)) => {
                    tokio::spawn(run_session(stream, address, Arc::clone(&self.state), Arc::clone(&self.registry)));
                }
                Err(error) => warn!(%error, "accept failed"),
            }
        }
    }
}

async fn run_session(stream: TcpStream, address: SocketAddr, state: Arc<DbState>, registry: Arc<HandlerRegistry>) {
    let (read_half, write_half) = stream.into_split();
    let (peer, outbound) = PeerHandle::new(address);
    let peer = Arc::new(peer);
    state.peers.add(Arc::clone(&peer));
    info!(peer = peer.id(), %address, "peer connected");

    let writer = tokio::spawn(write_frames(FramedWrite::new(write_half, DbFrameCodec), outbound));

    // Frames of one peer are processed in order; see `ExecutionMode`.
    let context = HandlerContext { state: Arc::clone(&state), peer: Arc::clone(&peer) };
    let mut frames = FramedRead::new(read_half, DbFrameCodec);
    while let Some(result) = frames.next().await {
        match result {
            Ok(frame) => registry.dispatch(&context, frame).await,
            Err(error) => {
                warn!(peer = peer.id(), %error, "protocol error, closing peer");
                break;
            }
        }
    }

    state.peers.remove(peer.id());
    for listener in state.listeners() {
        listener.on_peer_disconnected(&state, &peer).await;
    }
    info!(peer = peer.id(), %address, "peer disconnected");
    // Dropping the last handle closes the outbound queue, which ends the writer task.
    drop(context);
    drop(peer);
    let _ = writer.await;
}

async fn write_frames(
    mut sink: FramedWrite<tokio::net::tcp::OwnedWriteHalf, DbFrameCodec>,
    mut outbound: mpsc::UnboundedReceiver<DbFrame>,
) {
    while let Some(frame) = outbound.recv().await {
        if let Err(error) = sink.send(frame).await {
            warn!(%error, "failed to write frame, closing writer");
            break;
        }
    }
}
