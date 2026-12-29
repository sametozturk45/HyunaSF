//! Messages from players on other cores, brought by the db service (`hyunasf_protocol::core_relay`; original
//! `CInputP2P::Relay`): whispers, the chat of parties, and where the members of a party are.

use bytes::Bytes;
use hyunasf_common::game_text;
use hyunasf_protocol::core_relay::headers::GAME_TO_DB_RELAY;
use hyunasf_protocol::core_relay::{RelayDelivery, RelayRequest};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use tracing::warn;

use crate::block_mode::BlockMode;
use crate::party::PlayerName;
use crate::party_link;
use crate::service_context::ServiceContext;
use crate::whisper;

/// Hands a message to the player on this core it is meant for; when it cannot arrive the sender learns why.
pub fn receive(context: &ServiceContext, frame: &DbFrame) {
    let (sender, whisper) = match RelayDelivery::from_message_bytes(&frame.payload) {
        Ok(RelayDelivery::Whisper { sender, whisper }) => (sender, whisper),
        // An answer for a connection that is gone.
        Ok(RelayDelivery::WhisperRefused { .. }) => return,
        Ok(RelayDelivery::PartyChat { leader_id, packet }) => return party_link::change(context, |parties| parties.deliver_to(leader_id, &packet)),
        Ok(RelayDelivery::PartyMemberPresence { player_id, name }) => {
            // The name came from a client, so its characters are those of the client.
            let name = name.map(|name| PlayerName::from_bytes(&game_text::encode(&name).unwrap_or_default()));
            return party_link::change(context, |parties| parties.set_name_elsewhere(player_id, name));
        }
        Err(error) => return warn!(%error, "a message from another core cannot be read"),
    };
    let Packed(target_name) = whisper.target_name;
    // No player of this core is the sender.
    let target = context.world.addressed_player(&target_name.to_text_lossy(), 0);
    // The sender's own refusal was checked on its core.
    match whisper::check_delivery(BlockMode::default(), target.map(|target| target.block_mode)) {
        Ok(()) => target.into_iter().for_each(|target| context.world.send_to(target.vid, whisper.packet.clone())),
        Err(refusal) => {
            let answer = RelayRequest::WhisperRefused { sender, target_name: Packed(target_name), refusal };
            context.db.send_frame(DbFrame { header: GAME_TO_DB_RELAY, handle: 0, payload: Bytes::from(answer.to_message_bytes()) });
        }
    }
}
