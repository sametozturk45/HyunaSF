//! What the cores report on their own (HyunaSF messages, see `hyunasf_protocol::game_events`): their name, the events
//! for the log database, who is in the game, and the answers to orders of the management.

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::game_events::{LogRecord, PresenceChange, headers};
use hyunasf_protocol::management::CoreAnswer;
use hyunasf_protocol::management::headers::GAME_TO_DB_ORDER_ANSWER;
use hyunasf_protocol::message_codec::MessageCodec;
use tracing::warn;

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::game_log::{EventSource, LogRow};

pub fn register(registry: &mut HandlerRegistry) {
    registry.register(headers::GAME_TO_DB_CORE_NAME, CoreNameHandler);
    registry.register(headers::GAME_TO_DB_LOG, LogRecordsHandler);
    registry.register(headers::GAME_TO_DB_PRESENCE, PresenceHandler);
    registry.register(GAME_TO_DB_ORDER_ANSWER, OrderAnswerHandler);
}

struct CoreNameHandler;

impl FrameHandler for CoreNameHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let name = String::from_message_bytes(&frame.payload)?;
            context.peer.update_info(|info| info.core_name = name);
            Ok(())
        })
    }
}

/// The events go into the queue of the log writer; nothing here waits for the log database.
struct LogRecordsHandler;

impl FrameHandler for LogRecordsHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let log = &context.state.game_log;
            if !log.is_enabled() {
                return Ok(());
            }
            let info = context.peer.info();
            let source = EventSource { channel: info.channel, core_name: info.core_name };
            for record in Vec::<LogRecord>::from_message_bytes(&frame.payload)? {
                log.record(LogRow::from_record(source.clone(), record));
            }
            Ok(())
        })
    }
}

struct PresenceHandler;

impl FrameHandler for PresenceHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let change = PresenceChange::from_message_bytes(&frame.payload)?;
            let player_id = match &change {
                PresenceChange::InGame { character } => character.player_id,
                PresenceChange::Left { player_id } => *player_id,
            };
            if context.state.presence.apply(context.peer.id(), change) {
                super::party::announce_member(&context.state, player_id);
            }
            Ok(())
        })
    }
}

/// The handle of the frame is the number of the order.
struct OrderAnswerHandler;

impl FrameHandler for OrderAnswerHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let answer = CoreAnswer::from_message_bytes(&frame.payload)?;
            if !context.state.core_orders.complete(context.peer.id(), frame.handle, answer) {
                warn!(peer = context.peer.id(), order = frame.handle, "an order was answered that nobody waits for (any more)");
            }
            Ok(())
        })
    }
}
