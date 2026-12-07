//! My shop price lists: `GD_MYSHOP_PRICELIST_UPDATE` and `GD_MYSHOP_PRICELIST_REQ`.

use bytes::{BufMut, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::MyshopPricelistHeader;
use hyunasf_protocol::generated::constants::SHOP_PRICELIST_MAX_NUM;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::{ItemPriceInfo, ItemPriceListTable};
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, error, warn};

use crate::cache::price_list::entries_of;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};

/// Makes sure the owner's list is cached, reading it from SQL when needed. `None` on a SQL failure.
async fn ensure_cached(context: &HandlerContext, owner_id: u32) -> Option<()> {
    let state = &context.state;
    if state.cache.peek_price_list(owner_id).is_some() {
        return Some(());
    }
    match state.price_lists.load(owner_id).await {
        Ok(entries) => {
            state.cache.insert_loaded_price_list(owner_id, &entries);
            Some(())
        }
        Err(error) => {
            error!(owner_id, %error, "loading the price list failed");
            None
        }
    }
}

/// `GD_MYSHOP_PRICELIST_UPDATE`: merges new prices into the owner's list (loaded from SQL on a cache miss).
pub struct PriceListUpdateHandler;

impl FrameHandler for PriceListUpdateHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let update = ItemPriceListTable::decode(&mut &frame.payload[..])?;
            if u32::from(update.count) > SHOP_PRICELIST_MAX_NUM {
                warn!(owner_id = update.owner_id, count = update.count, "price list count overflow");
                return Ok(());
            }
            if ensure_cached(context, update.owner_id).await.is_none() {
                return Ok(());
            }
            debug!(owner_id = update.owner_id, count = update.count, "price list update");
            context.state.cache.update_price_list(update.owner_id, entries_of(&update));
            Ok(())
        })
    }
}

/// `GD_MYSHOP_PRICELIST_REQ` (`u32 owner_id`): answers with the list header and its entries.
pub struct PriceListRequestHandler;

impl FrameHandler for PriceListRequestHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let owner_id = u32::decode(&mut &frame.payload[..])?;
            if ensure_cached(context, owner_id).await.is_none() {
                return Ok(());
            }
            let Some(table) = context.state.cache.peek_price_list(owner_id) else { return Ok(()) };
            let entries: &[ItemPriceInfo] = entries_of(&table);

            let mut payload = BytesMut::with_capacity(MyshopPricelistHeader::WIRE_SIZE + entries.len() * ItemPriceInfo::WIRE_SIZE);
            payload.put_slice(&MyshopPricelistHeader { owner_id, count: table.count }.to_wire_bytes());
            for entry in entries {
                payload.put_slice(&entry.to_wire_bytes());
            }
            context.peer.send_raw(db_to_game::MYSHOP_PRICELIST_RES, frame.handle, payload.freeze());
            Ok(())
        })
    }
}
