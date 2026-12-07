//! Client side of the connection handshake: clock synchronisation and the key agreement.
//!
//! Server flow (see `docs/architecture/crypto.md`): `GC_PHASE(HANDSHAKE)`, `GC_HANDSHAKE` (clock probe),
//! `GC_KEY_AGREEMENT`, `GC_KEY_AGREEMENT_COMPLETED` (clear text), then everything is encrypted.

use hyunasf_crypto::CipherRole;
use hyunasf_protocol::generated::client_to_game::Handshake as ClientHandshake;
use hyunasf_protocol::generated::common_packets::{KeyAgreement, KeyAgreementCompleted};
use hyunasf_protocol::generated::game_to_client::{Handshake as ServerHandshake, Phase};
use hyunasf_protocol::generated::headers::{client_to_game, game_to_client};
use hyunasf_protocol::wire::WireCodec;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::error::{ClientError, ClientResult};
use crate::transport::ServerConnection;

/// Result of a finished handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandshakeOutcome {
    /// Server time (ms) the last clock probe carried, corrected by its delta (original `m_dwChangeServerTime`).
    pub server_time: u32,
}

/// Runs the handshake until the cipher is active. The next packet on the connection (encrypted) is the server's
/// first `GC_PHASE` after the handshake.
pub async fn perform_handshake<S: AsyncRead + AsyncWrite + Unpin>(connection: &mut ServerConnection<S>) -> ClientResult<HandshakeOutcome> {
    let mut server_time = 0;
    // The server's key offer, kept until the completion packet says the cipher may start.
    let mut pending_offer: Option<KeyAgreement> = None;

    loop {
        let packet = connection.next_packet().await?;
        match packet[0] {
            game_to_client::PHASE => {
                // Only the first phase announcement (HANDSHAKE) arrives in clear text; nothing to do with it.
                Phase::decode(&mut &packet[..])?;
            }
            game_to_client::HANDSHAKE => {
                let probe = ServerHandshake::decode(&mut &packet[..])?;
                // Original `RecvHandshakePacket`: echo the probe with the server time advanced by twice the delta.
                server_time = probe.time.wrapping_add_signed(probe.delta);
                // Known difference: the client source answers with header `TIME_SYNC` (0xfc), but the Rust server only
                // handles `HANDSHAKE` (0xff) here and drops 0xfc, so 0xff is used (it is what the server accepts).
                let echo = ClientHandshake { header: client_to_game::HANDSHAKE, handshake: probe.handshake, time: probe.time.wrapping_add_signed(probe.delta).wrapping_add_signed(probe.delta), delta: 0 };
                connection.send(&echo.to_wire_bytes()).await?;
            }
            game_to_client::KEY_AGREEMENT => {
                let offer = KeyAgreement::decode(&mut &packet[..])?;
                let own_offer = connection.cipher_mut().prepare()?;
                let mut answer = KeyAgreement { header: client_to_game::KEY_AGREEMENT, agreed_length: own_offer.agreed_length, data_length: own_offer.data.len() as u16, data: [0; 256] };
                answer.data[..own_offer.data.len()].copy_from_slice(&own_offer.data);
                connection.send(&answer.to_wire_bytes()).await?;
                pending_offer = Some(offer);
            }
            game_to_client::KEY_AGREEMENT_COMPLETED => {
                KeyAgreementCompleted::decode(&mut &packet[..])?;
                let offer = pending_offer.take().ok_or(ClientError::UnexpectedPacket { header: packet[0], phase: "handshake" })?;
                let data_length = usize::from(offer.data_length).min(offer.data.len());
                connection.activate_cipher(CipherRole::Client, usize::from(offer.agreed_length), &offer.data[..data_length])?;
                return Ok(HandshakeOutcome { server_time });
            }
            header => {
                return Err(ClientError::UnexpectedPacket { header, phase: "handshake" });
            }
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ServerConnection<S> {
    /// Convenience for [`perform_handshake`].
    pub async fn handshake(&mut self) -> ClientResult<HandshakeOutcome> {
        perform_handshake(self).await
    }
}
