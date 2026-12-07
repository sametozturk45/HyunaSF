//! Priv packets: `GD_REQUEST_GUILD_PRIV`, `GD_REQUEST_EMPIRE_PRIV`, `GD_REQUEST_CHARACTER_PRIV`, the replay on
//! core setup, startup restore and the expiry timer.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{GiveCharacterPriv, GiveEmpirePriv, GiveGuildPriv};
use hyunasf_protocol::generated::db_to_game::{ChangeCharacterPriv, ChangeEmpirePriv, ChangeGuildPriv};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::watch;
use tracing::{info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::peer::PeerHandle;
use crate::priv_manager::PrivChange;
use crate::repository::priv_settings::PrivTarget;
use crate::state::{DbState, PeerLifecycleListener};

/// Original `CPrivManager::Update` pulse.
const EXPIRY_INTERVAL: Duration = Duration::from_secs(1);

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

/// Wire form of a change; `log` tells the core whether to write the log line (only one core should).
fn encode_change(change: &PrivChange, log: bool) -> (u8, Bytes) {
    let log = u8::from(log);
    match *change {
        PrivChange::Guild { guild_id, kind, value, end_time } => {
            (db_to_game::CHANGE_GUILD_PRIV, Bytes::from(ChangeGuildPriv { kind, value, guild_id, log, end_time_sec: end_time as i32 }.to_wire_bytes()))
        }
        PrivChange::Empire { empire, kind, value, end_time } => {
            (db_to_game::CHANGE_EMPIRE_PRIV, Bytes::from(ChangeEmpirePriv { kind, value, empire, log, end_time_sec: end_time as i32 }.to_wire_bytes()))
        }
        PrivChange::Character { player_id, kind, value } => {
            (db_to_game::CHANGE_CHARACTER_PRIV, Bytes::from(ChangeCharacterPriv { kind, value, pid: player_id, log }.to_wire_bytes()))
        }
    }
}

/// Original `for_each_peer` broadcast: every connected peer, newest first; only the first one is asked to log.
pub fn broadcast_priv_change(state: &DbState, change: &PrivChange) {
    for (index, peer) in state.peers.newest_first().iter().enumerate() {
        let (header, payload) = encode_change(change, index == 0);
        peer.send_raw(header, 0, payload);
    }
}

/// Remembers a grant in `priv_settings` so it survives a restart; failures are only logged.
async fn remember(state: &DbState, target: PrivTarget, id: u32, kind: u8, value: i32, duration_seconds: i64) {
    if let Err(error) = state.priv_settings.store(target, id, kind, value, duration_seconds).await {
        warn!(?target, id, %error, "storing the priv setting failed");
    }
}

fn announce(state: &DbState, change: Option<PrivChange>) {
    if let Some(change) = change {
        info!(?change, "priv granted");
        broadcast_priv_change(state, &change);
    }
}

pub struct GuildPrivHandler;

impl FrameHandler for GuildPrivHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GiveGuildPriv::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let duration = i64::from(request.duration_sec);
            let change = state.privs.lock().expect("privs poisoned").add_guild(request.guild_id, request.kind, request.value, duration, unix_now());
            announce(state, change);
            remember(state, PrivTarget::Guild, request.guild_id, request.kind, request.value, duration).await;
            Ok(())
        })
    }
}

pub struct EmpirePrivHandler;

impl FrameHandler for EmpirePrivHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GiveEmpirePriv::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let duration = i64::from(request.duration_sec);
            let change = state.privs.lock().expect("privs poisoned").add_empire(request.empire, request.kind, request.value, duration, unix_now());
            announce(state, change);
            remember(state, PrivTarget::Empire, u32::from(request.empire), request.kind, request.value, duration).await;
            Ok(())
        })
    }
}

pub struct CharacterPrivHandler;

impl FrameHandler for CharacterPrivHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = GiveCharacterPriv::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let change = state.privs.lock().expect("privs poisoned").add_character(request.pid, request.kind, request.value, unix_now());
            announce(state, change);
            remember(state, PrivTarget::Player, request.pid, request.kind, request.value, 0).await;
            Ok(())
        })
    }
}

/// Replays all active privs to a core that just registered (original `SendPrivOnSetup`; each packet asks for logging).
pub struct PrivSetupListener;

impl PeerLifecycleListener for PrivSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let active = context.state.privs.lock().expect("privs poisoned").active();
            send_all(&context.peer, &active);
            Ok(())
        })
    }
}

fn send_all(peer: &PeerHandle, changes: &[PrivChange]) {
    for change in changes {
        let (header, payload) = encode_change(change, true);
        peer.send_raw(header, 0, payload);
    }
}

/// Original `__InitializeDefaultPriv`: drops expired rows and restores the others. Failures only warn
/// (the original ignored a failed restore too).
pub async fn restore_privs(state: &DbState) {
    match state.priv_settings.remove_expired().await {
        Ok(removed) => info!(removed, "removed expired priv settings"),
        Err(error) => warn!(%error, "cleaning old priv settings failed"),
    }
    let stored = match state.priv_settings.load_all().await {
        Ok(stored) => stored,
        Err(error) => {
            warn!(%error, "loading priv settings failed");
            return;
        }
    };
    let now = unix_now();
    let mut privs = state.privs.lock().expect("privs poisoned");
    for row in &stored {
        let remaining = (row.end_time - now).max(0);
        let change = match row.target {
            PrivTarget::Empire => privs.add_empire(row.id as u8, row.kind, row.value, remaining, now),
            PrivTarget::Guild if row.id != 0 => privs.add_guild(row.id, row.kind, row.value, remaining, now),
            PrivTarget::Player if row.id != 0 => privs.add_character(row.id, row.kind, row.value, now),
            _ => None,
        };
        info!(?change, "priv setting restored");
    }
}

/// Ends privs whose time ran out and tells every core (original `CPrivManager::Update`, once per second).
pub async fn run_priv_expiry(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(EXPIRY_INTERVAL);
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let ended = state.privs.lock().expect("privs poisoned").expire(unix_now());
                for change in &ended {
                    broadcast_priv_change(&state, change);
                }
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}
