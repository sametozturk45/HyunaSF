//! Event flags: `GD_SET_EVENT_FLAG` and the replay to freshly set-up cores.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::SetEventFlag;
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{debug, error};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::event_flags::FlagChange;
use crate::state::PeerLifecycleListener;

/// `GD_SET_EVENT_FLAG`: every core is told first; then the flag is remembered and persisted when it changed.
pub struct SetEventFlagHandler;

impl FrameHandler for SetEventFlagHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let flag = SetEventFlag::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            // The original forwards to all cores, including the sender.
            state.peers.forward(db_to_game::SET_EVENT_FLAG, &Bytes::from(flag.to_wire_bytes()), None, 0);

            let name = flag.flag_name.to_text_lossy();
            match state.event_flags.set(&name, flag.value) {
                FlagChange::Changed => {
                    debug!(%name, value = flag.value, "event flag changed");
                    if let Err(error) = state.quests.save_event_flag(&name, flag.value).await {
                        error!(%name, %error, "storing the event flag failed");
                    }
                }
                FlagChange::Unchanged | FlagChange::Transient => {}
            }
            Ok(())
        })
    }
}

/// Replays all known flags to a core that just registered (original `SendEventFlagsOnSetup`).
pub struct EventFlagSetupListener;

impl PeerLifecycleListener for EventFlagSetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            for (name, value) in context.state.event_flags.snapshot() {
                let flag = SetEventFlag { flag_name: FixedCString::from_text(&name), value };
                context.peer.send_packet(db_to_game::SET_EVENT_FLAG, 0, &flag);
            }
            Ok(())
        })
    }
}
