//! Party packets (`GD_PARTY_*`): the db mirrors party membership per channel and relays every change to
//! the other cores of that channel. Failures are only logged, like in the original.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{PartyAdd, PartyCreate, PartyDelete, PartyRemove, PartySetMemberLevel, PartyStateChange};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::generated::game_to_db::Setup;
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::party::PartyError;
use crate::state::PeerLifecycleListener;

/// Logs a refused change; the original did not answer the sender either.
fn log_refusal(action: &str, result: Result<(), PartyError>) -> bool {
    match result {
        Ok(()) => true,
        Err(error) => {
            warn!(action, %error, "party change refused");
            false
        }
    }
}

/// Relays a packet to the other cores of the sender's channel.
fn relay_to_channel_others(context: &HandlerContext, header: u8, packet: &impl WireCodec) {
    let channel = context.peer.info().channel;
    context.state.peers.forward(header, &Bytes::from(packet.to_wire_bytes()), Some(context.peer.id()), channel);
}

/// Defines one party handler: decode, apply to the registry, relay on success.
macro_rules! party_handler {
    ($handler:ident, $packet:ty, $header:expr, $action:literal, |$registry:ident, $channel:ident, $request:ident| $apply:expr, relay = $relay:ident) => {
        pub struct $handler;

        impl FrameHandler for $handler {
            fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
                Box::pin(async move {
                    let $request = <$packet>::decode(&mut &frame.payload[..])?;
                    let $channel = context.peer.info().channel;
                    let applied = {
                        let mut $registry = context.state.parties.lock().expect("parties poisoned");
                        log_refusal($action, $apply)
                    };
                    if applied {
                        debug!(action = $action, "party change applied");
                        $relay(context, $header, &$request);
                    }
                    Ok(())
                })
            }
        }
    };
}

/// Relays to the sender's channel including the sender (only the level update did this in the original).
fn relay_to_channel_all(context: &HandlerContext, header: u8, packet: &impl WireCodec) {
    let channel = context.peer.info().channel;
    context.state.peers.forward(header, &Bytes::from(packet.to_wire_bytes()), None, channel);
}

party_handler!(PartyCreateHandler, PartyCreate, db_to_game::PARTY_CREATE, "create", |registry, channel, request| registry.create(channel, request.leader_pid), relay = relay_to_channel_others);
party_handler!(PartyDeleteHandler, PartyDelete, db_to_game::PARTY_DELETE, "delete", |registry, channel, request| registry.delete(channel, request.leader_pid), relay = relay_to_channel_others);
party_handler!(PartyAddHandler, PartyAdd, db_to_game::PARTY_ADD, "add", |registry, channel, request| registry.add_member(channel, request.leader_pid, request.pid), relay = relay_to_channel_others);
party_handler!(PartyRemoveHandler, PartyRemove, db_to_game::PARTY_REMOVE, "remove", |registry, channel, request| registry.remove_member(channel, request.leader_pid, request.pid), relay = relay_to_channel_others);
party_handler!(
    PartyStateChangeHandler,
    PartyStateChange,
    db_to_game::PARTY_STATE_CHANGE,
    "state change",
    |registry, channel, request| registry.change_state(channel, request.leader_pid, request.pid, request.role, request.flag != 0),
    relay = relay_to_channel_others
);
party_handler!(
    PartySetMemberLevelHandler,
    PartySetMemberLevel,
    db_to_game::PARTY_SET_MEMBER_LEVEL,
    "set member level",
    |registry, channel, request| registry.set_member_level(channel, request.leader_pid, request.pid, request.level),
    relay = relay_to_channel_all
);

/// Registers all party handlers.
pub fn register(registry: &mut crate::dispatch::HandlerRegistry) {
    registry.register(game_to_db::PARTY_CREATE, PartyCreateHandler);
    registry.register(game_to_db::PARTY_DELETE, PartyDeleteHandler);
    registry.register(game_to_db::PARTY_ADD, PartyAddHandler);
    registry.register(game_to_db::PARTY_REMOVE, PartyRemoveHandler);
    registry.register(game_to_db::PARTY_STATE_CHANGE, PartyStateChangeHandler);
    registry.register(game_to_db::PARTY_SET_MEMBER_LEVEL, PartySetMemberLevelHandler);
}

/// Replays the parties of a core's channel to it when it registers (original `SendPartyOnSetup`):
/// per party a create, then per member an add (with its role) and a level update.
pub struct PartySetupListener;

impl PeerLifecycleListener for PartySetupListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, _setup: &'a Setup, _trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let parties = context.state.parties.lock().expect("parties poisoned").snapshot(context.peer.info().channel);
            for party in parties {
                context.peer.send_packet(db_to_game::PARTY_CREATE, 0, &PartyCreate { leader_pid: party.leader });
                for (player, member) in party.members {
                    context.peer.send_packet(db_to_game::PARTY_ADD, 0, &PartyAdd { leader_pid: party.leader, pid: player, state: member.role });
                    context.peer.send_packet(db_to_game::PARTY_SET_MEMBER_LEVEL, 0, &PartySetMemberLevel { leader_pid: party.leader, pid: player, level: member.level });
                }
            }
            Ok(())
        })
    }
}
