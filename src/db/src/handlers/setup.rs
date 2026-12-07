//! `GD_SETUP`: a game/auth core registers itself (port of `CClientManager::QUERY_SETUP`).
//!
//! * The auth core only claims the auth slot.
//! * A game channel core announces its channel, address and maps. The db answers with the
//!   locations of every other set-up core, tells all of them about the newcomer, and
//!   broadcasts the newcomer's P2P address so cores can link to each other.
//!
//! The original also replays login, party, guild, priv, event flag and marriage state to the
//! new core; those parts arrive with their slices through [`PeerLifecycleListener`].
//!
//! [`PeerLifecycleListener`]: crate::state::PeerLifecycleListener

use bytes::{BufMut, Bytes, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::db_to_game::P2P;
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::MapLocation;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::info;

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::peer::PeerInfo;

pub struct SetupHandler;

impl FrameHandler for SetupHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(handle_setup(context, frame))
    }
}

async fn handle_setup(context: &HandlerContext, frame: DbFrame) -> Result<(), HandlerError> {
    let setup = Setup::decode(&mut &frame.payload[..])?;
    let trailing = &frame.payload[Setup::WIRE_SIZE..];
    let (state, peer) = (&context.state, &context.peer);

    if setup.auth_server != 0 {
        info!(peer = peer.id(), "auth core registered");
        state.peers.set_auth_peer(peer.id());
        return Ok(());
    }

    peer.update_info(|info| {
        info.channel = setup.channel;
        info.public_ip = setup.public_ip.to_text_lossy();
        info.listen_port = setup.listen_port;
        info.p2p_port = setup.p2p_port;
        info.maps = setup.maps;
    });
    let new_location = map_location_of(&peer.info());

    // Every other core that is already set up learns about the newcomer, and the newcomer
    // gets all of their locations. Newest connection first, like the original peer list.
    let announcement = encode_map_locations(std::slice::from_ref(&new_location))?;
    let mut known_locations = Vec::new();
    let mut other_peers = Vec::new();
    for other in state.peers.newest_first() {
        if other.id() == peer.id() || !other.is_set_up() {
            continue;
        }
        known_locations.push(map_location_of(&other.info()));
        other.send_raw(db_to_game::MAP_LOCATIONS, 0, announcement.clone());
        other_peers.push(other);
    }
    known_locations.push(new_location);
    peer.send_raw(db_to_game::MAP_LOCATIONS, 0, encode_map_locations(&known_locations)?);
    info!(
        peer = peer.id(),
        channel = setup.channel,
        listen_port = setup.listen_port,
        p2p_port = setup.p2p_port,
        known_locations = known_locations.len(),
        "core set up"
    );

    let p2p_announcement = P2P { host: FixedCString::from_text(&peer.info().public_ip), port: setup.p2p_port, channel: setup.channel };
    for other in &other_peers {
        other.send_packet(db_to_game::P2P, 0, &p2p_announcement);
    }

    for listener in state.listeners() {
        listener.on_peer_setup(context, &setup, trailing).await?;
    }
    Ok(())
}

fn map_location_of(info: &PeerInfo) -> MapLocation {
    MapLocation { maps: info.maps, host: FixedCString::from_text(&info.public_ip), port: info.listen_port, channel: info.channel }
}

/// `DG_MAP_LOCATIONS` payload: `u8 count` followed by `count` map locations.
fn encode_map_locations(locations: &[MapLocation]) -> Result<Bytes, HandlerError> {
    let count = u8::try_from(locations.len()).map_err(|_| HandlerError::Protocol("more than 255 map locations".into()))?;
    let mut payload = BytesMut::with_capacity(1 + locations.len() * MapLocation::WIRE_SIZE);
    payload.put_u8(count);
    for location in locations {
        location.encode(&mut payload);
    }
    Ok(payload.freeze())
}
