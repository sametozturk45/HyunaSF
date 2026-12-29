//! The game/auth core's connection to the db service.

use std::time::Duration;

use anyhow::{Result, bail};
use bytes::{Buf, Bytes};
use futures::{SinkExt, StreamExt};
use hyunasf_protocol::core_relay::headers::DB_TO_GAME_RELAY;
use hyunasf_protocol::db_frame::{DbFrame, DbFrameCodec};
use hyunasf_protocol::game_events::headers::GAME_TO_DB_CORE_NAME;
use hyunasf_protocol::generated::db_to_game::P2P;
use hyunasf_protocol::generated::game_to_db::{Boot, Setup};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::tables::MapLocation;
use hyunasf_protocol::management::headers::DB_TO_GAME_ORDER;
use hyunasf_protocol::message_codec::MessageCodec;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::net::TcpStream;
use tokio_util::codec::Framed;
use tracing::{info, warn};

use crate::boot_tables::{BootTableStore, BootTables};
use crate::item_ids::ItemIdAllocator;
use crate::map_locations::MapLocations;
use crate::party_link;
use crate::service_config::{GameServiceConfig, ServiceRole};
use crate::service_context::ServiceContext;

const CONNECT_RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_CONNECT_ATTEMPTS: u32 = 30;

/// Connects to the db service, retrying while it is still starting.
pub async fn connect_with_retry(address: &str, port: u16) -> Result<TcpStream> {
    let mut attempt = 1;
    loop {
        match TcpStream::connect((address, port)).await {
            Ok(stream) => return Ok(stream),
            Err(error) if attempt < MAX_CONNECT_ATTEMPTS => {
                warn!(attempt, %error, "db service not reachable yet, retrying");
                attempt += 1;
                tokio::time::sleep(CONNECT_RETRY_DELAY).await;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// `GD_SETUP`: announces this core (channel, addresses, maps) to the db service.
pub fn build_setup_frame(config: &GameServiceConfig) -> DbFrame {
    let mut setup = Setup {
        public_ip: FixedCString::from_text(&config.public_ip),
        channel: config.channel,
        listen_port: config.client_port,
        p2p_port: config.peer_port,
        auth_server: u8::from(config.role == ServiceRole::Auth),
        ..Setup::default()
    };
    for (slot, map) in setup.maps.iter_mut().zip(&config.allowed_maps) {
        *slot = *map;
    }
    DbFrame { header: game_to_db::SETUP, handle: 0, payload: Bytes::from(setup.to_wire_bytes()) }
}

/// Registers this core and then follows the db service's announcements until the link drops.
/// Orders of a management tool are carried out here too ([`crate::management::receive_order`]).
/// Returning (always with an error) lets the container restart policy rebuild the link.
pub async fn run_db_link(stream: TcpStream, config: &GameServiceConfig, context: &ServiceContext, mut outbound: tokio::sync::mpsc::UnboundedReceiver<DbFrame>) -> Result<()> {
    let mut link = Framed::new(stream, DbFrameCodec);
    link.send(build_setup_frame(config)).await?;
    info!(channel = config.channel, hostname = %config.hostname, "sent GD_SETUP to the db service");

    // The name of this core, for the log database and the management (the original protocol has no place for it).
    link.send(DbFrame { header: GAME_TO_DB_CORE_NAME, handle: 0, payload: Bytes::from(config.hostname.to_message_bytes()) }).await?;

    // Channel cores then ask for the tables and their item id ranges; the auth core needs neither.
    if config.role == ServiceRole::GameChannelCore {
        let boot = Boot { ip: FixedCString::from_text(&config.public_ip), ..Boot::default() };
        link.send(DbFrame { header: game_to_db::BOOT, handle: 0, payload: Bytes::from(boot.to_wire_bytes()) }).await?;
        info!("sent GD_BOOT to the db service");
    }

    loop {
        tokio::select! {
            incoming = link.next() => {
                let Some(frame) = incoming else { bail!("db service closed the connection") };
                let frame = frame?;
                // The handle of an order is the number of the order, not one of a connection here.
                if frame.header == DB_TO_GAME_ORDER {
                    crate::management::receive_order(context, &frame);
                    continue;
                }
                // Under a handle it is an answer for a connection and goes the way of the others.
                if frame.header == DB_TO_GAME_RELAY && frame.handle == 0 {
                    crate::core_relay::receive(context, &frame);
                    continue;
                }
                if party_link::receive_announcement(context, &frame) {
                    continue;
                }
                // Answers go back to the connection that asked; everything else is an announcement.
                if !context.db.route(frame.clone()) {
                    handle_announcement(&frame, &context.locations, &context.tables, &context.item_ids)?;
                }
            }
            Some(request) = outbound.recv() => link.send(request).await?,
        }
    }
}

/// Announcements of the db service (frames nobody asked for): map locations feed the location table, the rest is
/// logged until the phases that need it are ported. An item table the random bonus table does not cover is an
/// error: the core stops with the reason instead of running with items that roll nothing.
fn handle_announcement(frame: &DbFrame, locations: &MapLocations, tables: &BootTableStore, item_ids: &ItemIdAllocator) -> Result<()> {
    match frame.header {
        db_to_game::MAP_LOCATIONS => {
            let mut payload = &frame.payload[..];
            if payload.is_empty() {
                return Ok(());
            }
            let count = payload.get_u8();
            for _ in 0..count {
                match MapLocation::decode(&mut payload) {
                    Ok(location) => {
                        info!(channel = location.channel, host = %location.host.to_text_lossy(), port = location.port, "map location announced");
                        locations.insert(&location);
                    }
                    Err(error) => {
                        warn!(%error, "truncated DG_MAP_LOCATIONS");
                        return Ok(());
                    }
                }
            }
        }
        db_to_game::P2P => match P2P::decode(&mut &frame.payload[..]) {
            Ok(p2p) => info!(channel = p2p.channel, host = %p2p.host.to_text_lossy(), port = p2p.port, "p2p peer announced"),
            Err(error) => warn!(%error, "malformed DG_P2P"),
        },
        db_to_game::BOOT => match BootTables::decode(&frame.payload) {
            Ok(decoded) => {
                info!(items = decoded.item_count(), mobs = decoded.mob_names.len(), banned_words = decoded.banned_words.len(), admins = decoded.admins.len(), skills = decoded.skills.len(), refines = decoded.refines.len(), "boot tables received");
                let completed = tables.complete(decoded)?;
                if let Some(range) = &completed.item_id_range {
                    item_ids.set_range(range);
                }
                tables.publish(completed);
            }
            Err(error) => warn!(%error, "DG_BOOT refused"),
        },
        other => info!(header = other, length = frame.payload.len(), "db packet ignored (not ported yet)"),
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/unit/game/db_link.rs"]
mod tests;
