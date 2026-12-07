//! Event manager: `GD_EVENT_MANAGER` (reload, end an event), the per-second clock that switches events on and off
//! and the calendar replay to a registering core.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::constants::{EVENT_MANAGER_REMOVE_EVENT, EVENT_MANAGER_UPDATE};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::watch;
use tracing::{debug, error, warn};

use super::guild::unix_now;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::event_manager::EventCalendar;
use crate::state::{DbState, PeerLifecycleListener};

/// Longest gap (seconds) the clock makes up for after a stall; older seconds are skipped.
const MAX_CATCH_UP_SECONDS: i64 = 10;

/// Rebuilds the calendar from SQL and, when `announce` is set, sends it to every core (original
/// `InitializeEventManager`; `requested_by_operator` marks a reload an operator asked for).
pub async fn initialize_events(state: &DbState, announce: bool, requested_by_operator: bool) {
    let rows = state.event_store.load_events().await.unwrap_or_else(|error| {
        warn!(%error, "reading the event table failed");
        Vec::new()
    });
    let calendar = EventCalendar::build(rows, unix_now());
    let payload = calendar.encode_load(requested_by_operator);
    *state.events.lock().expect("events poisoned") = calendar;
    if announce {
        state.peers.forward(db_to_game::EVENT_MANAGER, &payload, None, 0);
    }
}

/// Tells every core about events that switched on or off.
fn announce_status_changes(state: &DbState, changed: &[hyunasf_protocol::generated::tables::Event]) {
    for event in changed {
        state.peers.forward(db_to_game::EVENT_MANAGER, &EventCalendar::encode_status(event), None, 0);
    }
}

/// `GD_EVENT_MANAGER`: `UPDATE` reloads the calendar, `REMOVE_EVENT` (`u32 id`) ends an event right now.
pub struct EventManagerHandler;

impl FrameHandler for EventManagerHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let sub = u32::from(u8::decode(&mut input)?);
            let state = &context.state;
            match sub {
                EVENT_MANAGER_UPDATE => initialize_events(state, true, true).await,
                EVENT_MANAGER_REMOVE_EVENT => {
                    let id = u32::decode(&mut input)?;
                    let now = unix_now();
                    let changed = {
                        let mut calendar = state.events.lock().expect("events poisoned");
                        if !calendar.end_now(id, now) {
                            debug!(id, "REMOVE_EVENT: unknown event");
                            return Ok(());
                        }
                        // The original ran the clock right away, so an event that was running switches off now.
                        calendar.tick(now)
                    };
                    // Stored before the announcement so that cores reacting to it already find the new end in SQL.
                    if let Err(error) = state.event_store.end_now(id).await {
                        error!(id, %error, "storing the end of the event failed");
                    }
                    announce_status_changes(state, &changed);
                }
                other => debug!(sub = other, "unhandled event manager sub packet"),
            }
            Ok(())
        })
    }
}

/// Registers the event manager handler.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::EVENT_MANAGER, EventManagerHandler);
}

/// One second of the event clock (original `UpdateEventManager`): the first second of a month rebuilds the
/// calendar, any other second switches events whose start or end it is.
pub async fn run_event_clock_second(state: &DbState, now: i64) {
    if EventCalendar::is_month_rollover(now) {
        initialize_events(state, true, true).await;
        return;
    }
    let changed = state.events.lock().expect("events poisoned").tick(now);
    announce_status_changes(state, &changed);
}

/// The clock: ticks once per second and makes up for seconds a stall skipped, so no start or end time is missed.
pub async fn run_event_clock(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(Duration::from_millis(250));
    let mut last_second = unix_now();
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let now = unix_now();
                for second in (last_second + 1).max(now - MAX_CATCH_UP_SECONDS)..=now {
                    run_event_clock_second(&state, second).await;
                }
                last_second = last_second.max(now);
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}

/// Sends the calendar to a core that just registered (original `SendEventData(peer)`).
pub struct EventSetupListener;

impl PeerLifecycleListener for EventSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let payload = context.state.events.lock().expect("events poisoned").encode_load(false);
            context.peer.send_raw(db_to_game::EVENT_MANAGER, 0, payload);
            Ok(())
        })
    }
}
