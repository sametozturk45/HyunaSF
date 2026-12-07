//! Horse names: `GD_UPDATE_HORSE_NAME` and `GD_REQ_HORSE_NAME`.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::UpdateHorseName;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::error;

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};

/// `GD_UPDATE_HORSE_NAME`: stores the name and tells every *other* core about it.
pub struct UpdateHorseNameHandler;

impl FrameHandler for UpdateHorseNameHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let update = UpdateHorseName::decode(&mut &frame.payload[..])?;
            if let Err(error) = context.state.horse_names.replace(update.player_id, update.horse_name.as_bytes()).await {
                error!(player_id = update.player_id, %error, "storing the horse name failed");
            }
            // The original forwarded even when the write failed.
            let payload = Bytes::from(update.to_wire_bytes());
            context.state.peers.forward(db_to_game::UPDATE_HORSE_NAME, &payload, Some(context.peer.id()), 0);
            Ok(())
        })
    }
}

/// `GD_REQ_HORSE_NAME` (`u32 player_id`): answers with `DG_ACK_HORSE_NAME`; an unnamed horse has an empty name.
pub struct RequestHorseNameHandler;

impl FrameHandler for RequestHorseNameHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let player_id = u32::decode(&mut &frame.payload[..])?;
            let name = match context.state.horse_names.find(player_id).await {
                Ok(name) => name.unwrap_or_default(),
                Err(error) => {
                    error!(player_id, %error, "reading the horse name failed");
                    return Ok(());
                }
            };
            let answer = UpdateHorseName { player_id, horse_name: FixedCString::from_bytes(&name) };
            context.peer.send_packet(db_to_game::ACK_HORSE_NAME, 0, &answer);
            Ok(())
        })
    }
}
