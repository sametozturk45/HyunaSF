//! Channel status reports: `GD_UPDATE_CHANNELSTATUS` and `GD_REQUEST_CHANNELSTATUS`.

use bytes::{BufMut, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::ChannelStatus;
use hyunasf_protocol::wire::WireCodec;

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};

/// `GD_UPDATE_CHANNELSTATUS`: remembers the status of one channel port.
pub struct UpdateChannelStatusHandler;

impl FrameHandler for UpdateChannelStatusHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let report = ChannelStatus::decode(&mut &frame.payload[..])?;
            context.state.channel_status.update(report.port, report.status);
            Ok(())
        })
    }
}

/// `GD_REQUEST_CHANNELSTATUS`: answers with `i32 count` followed by `(port, status)` entries.
pub struct RequestChannelStatusHandler;

impl FrameHandler for RequestChannelStatusHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let statuses = context.state.channel_status.snapshot();
            let mut payload = BytesMut::with_capacity(4 + statuses.len() * ChannelStatus::WIRE_SIZE);
            payload.put_i32_le(i32::try_from(statuses.len()).expect("a handful of channels"));
            for (port, status) in statuses {
                payload.put_slice(&ChannelStatus { port, status }.to_wire_bytes());
            }
            context.peer.send_raw(db_to_game::RESPOND_CHANNELSTATUS, frame.handle, payload.freeze());
            Ok(())
        })
    }
}
