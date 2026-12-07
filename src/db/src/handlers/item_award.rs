//! Item awards: delivery into a safebox/mall while it loads, the gift icon announcements and
//! `GD_DELETE_AWARDID`.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{DeleteAwardID, ItemAwardInfromer};
use hyunasf_protocol::generated::constants::{MALL, SAFEBOX};
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::sync::watch;
use tracing::{debug, error, info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::item_award::{GiftNotice, ThreadRandom, prepare_award_item};
use crate::state::DbState;
use crate::storage_grid::OccupancyGrid;

/// The original re-read `item_award` every five seconds (`ENABLE_ITEMAWARD_REFRESH`).
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

fn unix_now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| u32::try_from(elapsed.as_secs()).unwrap_or(u32::MAX))
}

/// Tells every core that `login` has a gift waiting (`DG_ITEMAWARD_INFORMER`).
pub fn announce_gifts(state: &DbState, notices: &[GiftNotice]) {
    for notice in notices {
        let packet = ItemAwardInfromer { login: FixedCString::from_text(&notice.login), command: FixedCString::from_text(&notice.command), vnum: notice.vnum };
        state.peers.forward(db_to_game::ITEMAWARD_INFORMER, &Bytes::from(packet.to_wire_bytes()), None, 0);
    }
}

/// Puts every undelivered award of `login` into the open safebox (`mall == false`) or mall and appends the
/// created items to `items` (original `RESULT_SAFEBOX_LOAD`, second half).
///
/// Awards go to the first free slot that fits. Nothing is delivered when an existing item has an unknown
/// vnum (the grid cannot be built); delivery stops at the first award that does not fit, whose id cannot
/// be allocated or whose row cannot be inserted. `storage_size` is the purchased safebox size and
/// `account_id` owns the stored rows.
pub async fn deliver_awards(state: &DbState, login: &str, account_id: u32, storage_size: u8, mall: bool, items: &mut Vec<PlayerItem>) {
    let Some(boot) = state.boot_data() else { return };
    if boot.items.is_empty() {
        return;
    }
    // One delivery at a time, like the original single threaded loop: two loads of one account must not
    // hand out the same award twice.
    let _delivery = state.award_delivery.lock().await;
    let pending = state.item_awards.pending_for(login, mall);
    if pending.is_empty() {
        return;
    }

    let find_table = |vnum: u32| boot.items.iter().find(|table| table.vnum == vnum);
    let mut grid = OccupancyGrid::for_storage(storage_size);
    for item in items.iter() {
        let Some(table) = find_table(item.vnum) else {
            error!(login, vnum = item.vnum, "invalid item vnum in safebox, awards are not delivered");
            return;
        };
        grid.put(usize::from(item.pos), 1, usize::from(table.size));
    }

    let window = u8::try_from(if mall { MALL } else { SAFEBOX }).expect("window ids fit a byte");
    let now = unix_now();
    let mut random = ThreadRandom;
    let mut delivered = Vec::new();
    for award in pending {
        let Some(table) = find_table(award.vnum) else {
            error!(login, vnum = award.vnum, award_id = award.id, "invalid item vnum in item_award");
            continue;
        };
        let Some(position) = grid.find_blank(1, usize::from(table.size)) else { break };
        let Some(item_id) = state.own_item_ids.next_id() else {
            error!("UNIQUE ID OVERFLOW");
            break;
        };

        let prepared = prepare_award_item(&award, table, &boot.skills, now, &mut random);
        let mut item = PlayerItem {
            id: item_id,
            window,
            pos: u16::try_from(position).expect("storage positions fit 16 bits"),
            count: prepared.count,
            vnum: prepared.vnum,
            // The original left the owner empty for award items.
            owner: 0,
            ..PlayerItem::default()
        };
        for (slot, socket) in prepared.sockets.iter().enumerate() {
            item.sockets[slot] = *socket as i32;
        }
        item.attr = prepared.attributes;

        // The row is written with the account as owner; only the packet copy keeps owner 0.
        let stored = PlayerItem { owner: account_id, ..item.clone() };
        if let Err(error) = state.items.insert(&stored).await {
            error!(login, award_id = award.id, %error, "inserting the award item failed");
            break;
        }
        grid.put(position, 1, usize::from(table.size));
        debug!(login, award_id = award.id, item_id, "award delivered");
        delivered.push((award.id, item_id));
        items.push(item);
    }

    for (award_id, item_id) in delivered {
        state.item_awards.mark_taken(award_id);
        if let Err(error) = state.item_award_store.mark_taken(award_id, item_id).await {
            error!(award_id, item_id, %error, "stamping the delivered award failed");
        }
    }
}

/// `GD_DELETE_AWARDID`: the player dismissed the gift icon, so the award is forgotten (it stays in SQL).
pub struct DeleteAwardIdHandler;

impl FrameHandler for DeleteAwardIdHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = DeleteAwardID::decode(&mut &frame.payload[..])?;
            if context.state.item_awards.remove(request.id) {
                debug!(award_id = request.id, "award erased from the cache");
            } else {
                debug!(award_id = request.id, "DELETE_AWARDID: unknown award");
            }
            Ok(())
        })
    }
}

/// Reads new `item_award` rows now and then and announces new gifts (original periodic `RequestLoad`).
pub async fn run_item_award_refresh(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(REFRESH_INTERVAL);
    loop {
        tokio::select! {
            _ = interval.tick() => refresh_awards(&state).await,
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}

/// One refresh: loads rows above the highest known id and announces their gifts.
pub async fn refresh_awards(state: &DbState) {
    match state.item_award_store.load_after(state.item_awards.last_loaded_id()).await {
        Ok(rows) => {
            if !rows.is_empty() {
                info!(count = rows.len(), "item awards loaded");
            }
            let notices = state.item_awards.merge_loaded(rows);
            announce_gifts(state, &notices);
        }
        Err(error) => warn!(%error, "loading item awards failed"),
    }
}
