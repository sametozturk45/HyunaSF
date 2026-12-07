//! Boot packets: `GD_BOOT`, `GD_RELOAD_PROTO` and the spare item id range request
//! (port of `QUERY_BOOT`, `QUERY_RELOAD_PROTO` and `CPeer::SendSpareItemIDRange`).

use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::game_to_db::Boot;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::ItemIDRangeTable;
use hyunasf_protocol::wire::WireCodec;
use tracing::{error, info, warn};

use crate::boot::BootData;
use crate::boot_packet::{BootPacketContext, encode_boot_packet, encode_reload_proto_packet};
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::item_id_range::is_set;
use crate::peer::PeerHandle;
use crate::state::{DbState, PeerLifecycleListener};

/// `GD_BOOT`: a game core asks for all tables and its item id ranges.
pub struct BootHandler;

impl FrameHandler for BootHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = Boot::decode(&mut &frame.payload[..])?;
            let (state, peer) = (&context.state, &context.peer);
            let data = state.boot_data().ok_or_else(|| HandlerError::Protocol("GD_BOOT received before the boot tables were loaded".into()))?;

            // GM tables are read per request: the admin list depends on the asking core's address. A failed
            // read leaves the lists empty, as in the original.
            let requester_ip = request.ip.to_text_lossy();
            let gm_hosts = state.boot_tables.load_gm_hosts().await.unwrap_or_else(|error| {
                warn!(%error, "gm hosts could not be read");
                Vec::new()
            });
            let admins = state.boot_tables.load_admins(&requester_ip).await.unwrap_or_else(|error| {
                warn!(%error, "gm list could not be read");
                Vec::new()
            });

            let in_use = state.item_ranges_in_use();
            let working = state.item_ids.acquire(&in_use);
            let spare = state.item_ids.acquire(&in_use);
            peer.set_item_ranges(working.clone(), spare.clone());

            let (monarch, monarch_candidates) = {
                let book = state.monarchy.lock().expect("monarchy poisoned");
                (book.info().clone(), book.candidates().to_vec())
            };
            let (lands, objects) = {
                let book = state.buildings.lock().expect("buildings poisoned");
                (book.lands().to_vec(), book.objects())
            };
            let packet = encode_boot_packet(
                &data,
                &BootPacketContext { unix_time: current_unix_time(), item_range: working, spare_item_range: spare, gm_hosts: &gm_hosts, admins: &admins, monarch, monarch_candidates, lands, objects },
            )
            .map_err(|error| HandlerError::Protocol(error.to_string()))?;
            info!(peer = peer.id(), ip = %requester_ip, bytes = packet.len(), "boot packet sent");
            peer.send_raw(db_to_game::BOOT, 0, packet);
            Ok(())
        })
    }
}

/// The original's `time_t` is 4 bytes: saturate instead of wrapping after 2038.
fn current_unix_time() -> i32 {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    i32::try_from(seconds).unwrap_or(i32::MAX)
}

/// `GD_RELOAD_PROTO`: reloads every boot table and pushes skills, banwords, items and mobs to all cores.
pub struct ReloadProtoHandler;

impl FrameHandler for ReloadProtoHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, _frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let state = &context.state;
            // A failed reload keeps the running tables, like the original (which only logged).
            let data = match BootData::load(&state.boot_tables, &state.config.proto_dir).await {
                Ok(data) => data,
                Err(error) => {
                    error!(%error, "proto reload failed, keeping the current tables");
                    return Ok(());
                }
            };
            let packet = encode_reload_proto_packet(&data).map_err(|error| HandlerError::Protocol(error.to_string()))?;
            state.set_boot_data(data);

            let mut notified = 0;
            for peer in state.peers.newest_first().iter().filter(|peer| peer.is_set_up()) {
                peer.send_raw(db_to_game::RELOAD_PROTO, 0, packet.clone());
                notified += 1;
            }
            info!(cores = notified, bytes = packet.len(), "protos reloaded");
            Ok(())
        })
    }
}

/// `GD_REQ_SPARE_ITEM_ID_RANGE`: the core used up its range; it continues with the spare and receives a new spare.
pub struct SpareItemIdRangeHandler;

impl FrameHandler for SpareItemIdRangeHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, _frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let (state, peer) = (&context.state, &context.peer);
            let (_, spare) = peer.item_ranges();

            let reply = if is_set(&spare) {
                // The old spare becomes the working range; ask for a replacement spare.
                let mut in_use = state.item_ranges_in_use();
                in_use.retain(|range| range != &spare);
                let replacement = state.item_ids.acquire(&in_use);
                if is_set(&replacement) {
                    peer.set_item_ranges(spare, replacement.clone());
                    replacement
                } else {
                    warn!(peer = peer.id(), "no spare item id range left");
                    peer.set_item_ranges(spare, ItemIDRangeTable::default());
                    ItemIDRangeTable::default()
                }
            } else {
                spare
            };
            peer.send_packet(db_to_game::ACK_SPARE_ITEM_ID_RANGE, 0, &reply);
            Ok(())
        })
    }
}

/// Returns a core's item id ranges to the pool when it disconnects (`CPeer::OnClose`).
/// DEVIATION: the original returned only the working range and lost the spare until the next db restart.
pub struct ItemRangeReturnListener;

impl PeerLifecycleListener for ItemRangeReturnListener {
    fn on_peer_disconnected<'a>(&'a self, state: &'a DbState, peer: &'a PeerHandle) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let (working, spare) = peer.take_item_ranges();
            for range in [working, spare] {
                if let Err(error) = state.item_ids.give_back(&range).await {
                    error!(%error, "could not return an item id range");
                }
            }
        })
    }
}
