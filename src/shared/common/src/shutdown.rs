//! Graceful shutdown: resolves on SIGINT or SIGTERM (docker stop sends SIGTERM).

use tokio::signal::unix::{SignalKind, signal};

pub async fn wait_for_shutdown_signal() {
    let mut terminate = signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");
    let mut interrupt = signal(SignalKind::interrupt()).expect("failed to install SIGINT handler");
    tokio::select! {
        _ = terminate.recv() => {},
        _ = interrupt.recv() => {},
    }
}
