//! Whether the channels of the login screen are open: the old client's `ServerStateChecker`.
//!
//! Different from the old client: it asks every core with a packet of its own (`CG_STATE_CHECKER`), which the server does
//! not answer. Here a channel is open when its core takes a connection and begins to talk; the connection is closed
//! again right away. How crowded a channel is cannot be told that way (the old client's screen does not show it either).

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hyunasf_client::transport::ServerConnection;

/// A core that has not said anything after this long counts as closed.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// What is known about a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelState {
    /// Asked, but there is no answer yet.
    #[default]
    Unknown,
    /// Its core answered after this long.
    Open { delay: Duration },
    Closed,
}

/// One round of asking: every channel is asked at the same time, on a thread of its own.
pub struct ChannelProbe {
    reports: Receiver<(usize, ChannelState)>,
}

impl ChannelProbe {
    /// Asks the cores at these ports of `host`. Nothing here waits for them.
    pub fn start(host: &str, ports: Vec<u16>) -> Result<Self> {
        let (sender, reports) = channel();
        let host = host.to_owned();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().context("kanal yoklaması başlatılamadı")?;
        std::thread::Builder::new()
            .name("channel-probe".to_owned())
            .spawn(move || {
                runtime.block_on(async {
                    let mut questions = tokio::task::JoinSet::new();
                    for (index, port) in ports.into_iter().enumerate() {
                        let host = host.clone();
                        questions.spawn(async move { (index, ask(&host, port).await) });
                    }
                    while let Some(answer) = questions.join_next().await {
                        // A question that failed to run, or a login screen that is gone: nobody is told.
                        if let Ok(report) = answer
                            && sender.send(report).is_err()
                        {
                            return;
                        }
                    }
                });
            })
            .context("kanal yoklaması başlatılamadı")?;
        Ok(Self { reports })
    }

    /// The next answer that already arrived (the index of the port and what was found), without waiting.
    pub fn poll(&self) -> Option<(usize, ChannelState)> {
        self.reports.try_recv().ok()
    }
}

/// Connects to a core and waits for the first packet of its handshake. A port alone proves nothing: the container
/// system takes connections for a core that is still starting.
async fn ask(host: &str, port: u16) -> ChannelState {
    let asked_at = Instant::now();
    let greeting = async { ServerConnection::connect((host, port)).await?.next_packet().await };
    match tokio::time::timeout(ANSWER_TIMEOUT, greeting).await {
        Ok(Ok(_)) => ChannelState::Open { delay: asked_at.elapsed() },
        Ok(Err(_)) | Err(_) => ChannelState::Closed,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/channel_status.rs"]
mod tests;
