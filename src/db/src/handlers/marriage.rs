//! Marriage and wedding packets (`GD_MARRIAGE_*`, `GD_WEDDING_*`, `GD_BREAK_MARRIAGE`), the wedding timer and the
//! replay of couples and running weddings to a registering core.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{MarriageAdd, MarriageRemove, MarriageUpdate, WeddingEnd, WeddingReady, WeddingRequest, WeddingStart};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::sync::watch;
use tracing::{debug, error, info};

use super::guild::{broadcast, unix_now};
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::marriage::aligned;
use crate::state::{DbState, PeerLifecycleListener};

const TIMER_INTERVAL: Duration = Duration::from_secs(1);

fn now_u32() -> u32 {
    u32::try_from(unix_now()).unwrap_or(u32::MAX)
}

/// Boot: reads the marriages (engagements are dropped).
pub async fn initialize_marriages(state: &DbState) -> Result<(), sqlx::Error> {
    let marriages = state.marriage_store.load_marriages().await?;
    info!(count = marriages.len(), "marriages loaded");
    state.marriages.lock().expect("marriages poisoned").load(marriages);
    Ok(())
}

/// Dissolves a couple (SQL row, memory, announcement). `false` when they are not together or the row is gone.
async fn dissolve(state: &DbState, pid1: u32, pid2: u32) -> bool {
    let check = state.marriages.lock().expect("marriages poisoned").check_couple(pid1, pid2).map(|_| ());
    if let Err(error) = check {
        error!(%error, "cannot break the marriage");
        return false;
    }
    let (low, high) = aligned(pid1, pid2);
    match state.marriage_store.delete(low, high).await {
        Ok(true) => {}
        Ok(false) => {
            error!(pid1, pid2, "cannot delete marriage");
            return false;
        }
        Err(error) => {
            error!(pid1, pid2, %error, "deleting the marriage failed");
            return false;
        }
    }
    state.marriages.lock().expect("marriages poisoned").remove(low, high);
    broadcast(state, db_to_game::MARRIAGE_REMOVE, &MarriageRemove { pid1: low, pid2: high }, None);
    true
}

/// `GD_MARRIAGE_ADD`: a new engagement.
pub struct MarriageAddHandler;

impl FrameHandler for MarriageAddHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = MarriageAdd::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            if let Err(error) = state.marriages.lock().expect("marriages poisoned").check_add(request.pid1, request.pid2) {
                error!(%error, "marriage add refused");
                return Ok(());
            }
            let (low, high) = aligned(request.pid1, request.pid2);
            let now = now_u32();
            match state.marriage_store.insert(low, high, now).await {
                Ok(true) => {}
                outcome => {
                    error!(pid1 = low, pid2 = high, ?outcome, "cannot insert marriage");
                    return Ok(());
                }
            }
            let marriage = state.marriages.lock().expect("marriages poisoned").add(request.pid1, request.pid2, &request.name1.to_text_lossy(), &request.name2.to_text_lossy(), now);
            let packet = MarriageAdd {
                pid1: marriage.pid1,
                pid2: marriage.pid2,
                t_marry_time: i32::try_from(marriage.time).unwrap_or(i32::MAX),
                name1: FixedCString::from_text(&marriage.name1),
                name2: FixedCString::from_text(&marriage.name2),
            };
            broadcast(state, db_to_game::MARRIAGE_ADD, &packet, None);
            Ok(())
        })
    }
}

/// `GD_MARRIAGE_UPDATE`: love points and engaged/married state of an existing couple.
pub struct MarriageUpdateHandler;

impl FrameHandler for MarriageUpdateHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = MarriageUpdate::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let changes = state.marriages.lock().expect("marriages poisoned").update_changes(request.pid1, request.pid2, request.love_point, request.married);
            match changes {
                Err(error) => {
                    error!(%error, "marriage update refused");
                    return Ok(());
                }
                // The original dropped updates that changed no row (nothing to store, nothing to announce).
                Ok(false) => {
                    debug!(pid1 = request.pid1, pid2 = request.pid2, "marriage update changes nothing");
                    return Ok(());
                }
                Ok(true) => {}
            }
            let (low, high) = aligned(request.pid1, request.pid2);
            match state.marriage_store.update(low, high, request.love_point, request.married).await {
                Ok(true) => {}
                outcome => {
                    debug!(pid1 = low, pid2 = high, ?outcome, "cannot update marriage");
                    return Ok(());
                }
            }
            let updated = state.marriages.lock().expect("marriages poisoned").update(low, high, request.love_point, request.married);
            if let Some(marriage) = updated {
                let packet = MarriageUpdate { pid1: low, pid2: high, love_point: marriage.love_point, married: marriage.is_married };
                broadcast(state, db_to_game::MARRIAGE_UPDATE, &packet, None);
            }
            Ok(())
        })
    }
}

/// `GD_MARRIAGE_REMOVE`.
pub struct MarriageRemoveHandler;

impl FrameHandler for MarriageRemoveHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = MarriageRemove::decode(&mut &frame.payload[..])?;
            dissolve(&context.state, request.pid1, request.pid2).await;
            Ok(())
        })
    }
}

/// `GD_BREAK_MARRIAGE` (two player ids): breaks an engagement the same way.
pub struct BreakMarriageHandler;

impl FrameHandler for BreakMarriageHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = MarriageRemove::decode(&mut &frame.payload[..])?;
            info!(pid1 = request.pid1, pid2 = request.pid2, "breaking off a marriage engagement");
            dissolve(&context.state, request.pid1, request.pid2).await;
            Ok(())
        })
    }
}

/// `GD_WEDDING_REQUEST`: relayed to every core.
pub struct WeddingRequestHandler;

impl FrameHandler for WeddingRequestHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = WeddingRequest::decode(&mut &frame.payload[..])?;
            broadcast(&context.state, db_to_game::WEDDING_REQUEST, &request, None);
            Ok(())
        })
    }
}

/// `GD_WEDDING_READY`: relayed to every core; the wedding starts five seconds later.
pub struct WeddingReadyHandler;

impl FrameHandler for WeddingReadyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = WeddingReady::decode(&mut &frame.payload[..])?;
            broadcast(&context.state, db_to_game::WEDDING_READY, &request, None);
            context.state.weddings.lock().expect("weddings poisoned").ready(now_u32(), request.map_index, request.pid1, request.pid2);
            Ok(())
        })
    }
}

/// `GD_WEDDING_END`: a core ends a running wedding.
pub struct WeddingEndHandler;

impl FrameHandler for WeddingEndHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = WeddingEnd::decode(&mut &frame.payload[..])?;
            let ended = context.state.weddings.lock().expect("weddings poisoned").end_running(request.pid1, request.pid2);
            match ended {
                Some(wedding) => broadcast(&context.state, db_to_game::WEDDING_END, &WeddingEnd { pid1: wedding.pid1, pid2: wedding.pid2 }, None),
                None => error!(pid1 = request.pid1, pid2 = request.pid2, "try to end wedding that is not running"),
            }
            Ok(())
        })
    }
}

/// Registers the marriage handlers.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::MARRIAGE_ADD, MarriageAddHandler);
    registry.register(game_to_db::MARRIAGE_UPDATE, MarriageUpdateHandler);
    registry.register(game_to_db::MARRIAGE_REMOVE, MarriageRemoveHandler);
    registry.register(game_to_db::BREAK_MARRIAGE, BreakMarriageHandler);
    registry.register(game_to_db::WEDDING_REQUEST, WeddingRequestHandler);
    registry.register(game_to_db::WEDDING_READY, WeddingReadyHandler);
    registry.register(game_to_db::WEDDING_END, WeddingEndHandler);
}

/// One timer pass (original `marriage::CManager::Update`): weddings that ran an hour end, and an engagement
/// whose wedding ended without a marriage is dissolved; then weddings that are due start.
pub async fn run_marriage_timers_once(state: &DbState) {
    let now = now_u32();
    let ended = state.weddings.lock().expect("weddings poisoned").take_due_ends(now);
    for wedding in ended {
        broadcast(state, db_to_game::WEDDING_END, &WeddingEnd { pid1: wedding.pid1, pid2: wedding.pid2 }, None);
        let engaged = state.marriages.lock().expect("marriages poisoned").get(wedding.pid1).filter(|marriage| marriage.is_married == 0).map(|marriage| (marriage.pid1, marriage.pid2));
        if let Some((pid1, pid2)) = engaged {
            dissolve(state, pid1, pid2).await;
        }
    }
    let started = state.weddings.lock().expect("weddings poisoned").take_due_starts(now);
    for wedding in started {
        broadcast(state, db_to_game::WEDDING_START, &WeddingStart { pid1: wedding.pid1, pid2: wedding.pid2 }, None);
    }
}

/// Once per second.
pub async fn run_marriage_timers(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(TIMER_INTERVAL);
    loop {
        tokio::select! {
            _ = interval.tick() => run_marriage_timers_once(&state).await,
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}

/// Replays every couple and every running wedding to a core that just registered (original `OnSetup`).
pub struct MarriageSetupListener;

impl PeerLifecycleListener for MarriageSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let marriages = context.state.marriages.lock().expect("marriages poisoned").all();
            for marriage in marriages {
                let add = MarriageAdd {
                    pid1: marriage.pid1,
                    pid2: marriage.pid2,
                    t_marry_time: i32::try_from(marriage.time).unwrap_or(i32::MAX),
                    name1: FixedCString::from_text(&marriage.name1),
                    name2: FixedCString::from_text(&marriage.name2),
                };
                context.peer.send_packet(db_to_game::MARRIAGE_ADD, 0, &add);
                context.peer.send_packet(db_to_game::MARRIAGE_UPDATE, 0, &MarriageUpdate { pid1: marriage.pid1, pid2: marriage.pid2, love_point: marriage.love_point, married: marriage.is_married });
            }
            let weddings = context.state.weddings.lock().expect("weddings poisoned").running();
            for wedding in weddings {
                context.peer.send_packet(db_to_game::WEDDING_READY, 0, &WeddingReady { pid1: wedding.pid1, pid2: wedding.pid2, map_index: wedding.map_index });
                context.peer.send_packet(db_to_game::WEDDING_START, 0, &WeddingStart { pid1: wedding.pid1, pid2: wedding.pid2 });
            }
            Ok(())
        })
    }
}
