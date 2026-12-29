//! Passes on what players on different cores tell each other (HyunaSF messages, see `hyunasf_protocol::core_relay`).
//!
//! Nothing here touches the database or the log database: a message goes from one connection to another in memory. The
//! handler runs beside the ordinary frames of its core ([`ExecutionMode::Immediate`]), so a slow save holds no message up.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_common::game_text;
use hyunasf_protocol::core_relay::headers::{DB_TO_GAME_RELAY, GAME_TO_DB_RELAY};
use hyunasf_protocol::core_relay::{RelayDelivery, RelayRequest, ReturnAddress, WhisperRefusal};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::message_codec::{MessageCodec, Packed};

use crate::dispatch::{ExecutionMode, FrameHandler, HandlerContext, HandlerError, HandlerRegistry};

pub fn register(registry: &mut HandlerRegistry) {
    registry.register(GAME_TO_DB_RELAY, RelayHandler);
}

struct RelayHandler;

impl FrameHandler for RelayHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let state = &context.state;
            match RelayRequest::from_message_bytes(&frame.payload)? {
                RelayRequest::Whisper { whisper } => {
                    let Packed(target_name) = whisper.target_name;
                    let host = state.presence.find_by_name(&game_text::decode(target_name.as_bytes()));
                    // The core looked among its own players first: one that is reported there is just leaving or arriving.
                    let host = host.filter(|(core, _)| *core != context.peer.id()).and_then(|(core, _)| state.peers.find(core));
                    let sender = ReturnAddress { core: context.peer.id(), handle: frame.handle };
                    let is_passed_on = host.is_some_and(|host| host.send_raw(DB_TO_GAME_RELAY, 0, Bytes::from(RelayDelivery::Whisper { sender, whisper }.to_message_bytes())));
                    if !is_passed_on {
                        let refusal = RelayDelivery::WhisperRefused { target_name: Packed(target_name), refusal: WhisperRefusal::NotInGame };
                        context.peer.send_raw(DB_TO_GAME_RELAY, frame.handle, Bytes::from(refusal.to_message_bytes()));
                    }
                }
                RelayRequest::PartyChat { leader_id, packet } => {
                    let line = Bytes::from(RelayDelivery::PartyChat { leader_id, packet }.to_message_bytes());
                    state.peers.forward(DB_TO_GAME_RELAY, &line, Some(context.peer.id()), context.peer.info().channel);
                }
                RelayRequest::WhisperRefused { sender, target_name, refusal } => {
                    // A sender whose core is gone needs no answer.
                    if let Some(core) = state.peers.find(sender.core) {
                        core.send_raw(DB_TO_GAME_RELAY, sender.handle, Bytes::from(RelayDelivery::WhisperRefused { target_name, refusal }.to_message_bytes()));
                    }
                }
            }
            Ok(())
        })
    }

    fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Immediate
    }
}
