//! Item packets: `GD_ITEM_SAVE`, `GD_ITEM_DESTROY`, `GD_ITEM_FLUSH`.
//!
//! None of them has a reply; SQL failures are logged and dropped like in the original.

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, error};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::repository::item::is_directly_persisted_window;

/// `GD_ITEM_SAVE`: safebox/mall style windows are written at once, everything else goes through the cache.
pub struct ItemSaveHandler;

impl FrameHandler for ItemSaveHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let item = PlayerItem::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            if is_directly_persisted_window(item.window) {
                let _writing = state.cache.use_stored_characters().await;
                // A stale cached copy would later overwrite the direct write, so drop it first.
                state.cache.evict_item(item.id);
                if let Err(error) = state.items.save(&item).await {
                    error!(item_id = item.id, %error, "direct item save failed");
                }
            } else {
                debug!(item_id = item.id, owner = item.owner, vnum = item.vnum, "item save -> cache");
                state.cache.put_item(item).await;
            }
            Ok(())
        })
    }
}

/// `GD_ITEM_DESTROY` (`u32 item_id`, `u32 player_id`): deletes the row at once.
pub struct ItemDestroyHandler;

impl FrameHandler for ItemDestroyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let input = &mut &frame.payload[..];
            let item_id = u32::decode(input)?;
            let player_id = u32::decode(input)?;
            debug!(item_id, player_id, "item destroy");
            context.state.cache.destroy_item(item_id).await;
            Ok(())
        })
    }
}

/// `GD_ITEM_FLUSH` (`u32 item_id`): writes the cached item now.
pub struct ItemFlushHandler;

impl FrameHandler for ItemFlushHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let item_id = u32::decode(&mut &frame.payload[..])?;
            context.state.cache.flush_item(item_id).await;
            Ok(())
        })
    }
}
