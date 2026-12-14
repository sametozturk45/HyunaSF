//! Decrypts one direction of a captured game connection (`packet-dump --shared-secret`).
//!
//! A connection starts in clear text: the handshake packets and the key agreement travel unencrypted. The packet that
//! switches a direction to the stream cipher (original `DESC::Packet` + `Cipher::Activate`, Rust
//! `src/game/src/connection.rs`) is
//!
//! * game -> client: `GC_KEY_AGREEMENT_COMPLETED`; the server activates its cipher right after sending it;
//! * client -> game: `CG_KEY_AGREEMENT`; the client sends nothing else until its cipher is active.
//!
//! Every byte after that packet is encrypted with the CTR keystream of `hyunasf-crypto`. The keys come from the
//! Diffie-Hellman shared secret of that connection, so a capture can only be read with that secret: it cannot be
//! derived from the captured bytes. Pure logic, no I/O.

use hyunasf_crypto::{Cipher, CipherRole};
use hyunasf_protocol::generated::headers::{client_to_game, game_to_client};
use thiserror::Error;

use super::catalog::{Direction, PacketEntry};
use super::dump::{FramingMode, RecordStatus, dump_packets};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StreamCipherError {
    #[error("ortak anahtar kullanılamadı: {0}")]
    SharedSecret(String),
    #[error("şifreli kısmın başı ({start}) girdinin dışında ({length} bayt)")]
    StartOutsideInput { start: usize, length: usize },
}

/// How the start of the encrypted part was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EncryptionStartSource {
    /// Right after the clear text packet that activates the cipher.
    AfterActivationPacket,
    /// Given by the user (`--encrypted-from`).
    Given,
    /// The activation packet was not found in clear text: the whole input is taken as encrypted.
    WholeInput,
}

/// Result of [`decrypt_stream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecryptedStream {
    /// The input with its encrypted part decrypted (the clear text prefix unchanged).
    pub bytes: Vec<u8>,
    /// Offset of the first encrypted byte.
    pub encrypted_from: usize,
    pub source: EncryptionStartSource,
}

/// The header of the clear text packet after which `direction` is encrypted.
pub fn activation_header(direction: Direction) -> u8 {
    match direction {
        Direction::GameToClient => game_to_client::KEY_AGREEMENT_COMPLETED,
        Direction::ClientToGame => client_to_game::KEY_AGREEMENT,
    }
}

/// The end offset of the activation packet, when the input starts with clear text packets that lead to it without a
/// framing problem. Encrypted bytes almost never frame cleanly up to that exact header, so a hit means clear text.
pub fn find_encryption_start(bytes: &[u8], catalog: &[PacketEntry], direction: Direction) -> Option<usize> {
    let wanted_header = activation_header(direction);
    let records = dump_packets(bytes, catalog, FramingMode::Stream);
    for (index, record) in records.iter().enumerate() {
        if record.status != RecordStatus::Complete {
            return None;
        }
        if record.header == wanted_header {
            return Some(records.get(index + 1).map_or(bytes.len(), |next| next.offset));
        }
    }
    None
}

/// Decrypts the encrypted part of `bytes`. `start` overrides the detection of where it begins.
pub fn decrypt_stream(bytes: &[u8], direction: Direction, catalog: &[PacketEntry], shared_secret: &[u8], start: Option<usize>) -> Result<DecryptedStream, StreamCipherError> {
    // The reader of a direction uses the receiving side's decoder: the client decrypts what the game sends.
    let role = match direction {
        Direction::GameToClient => CipherRole::Client,
        Direction::ClientToGame => CipherRole::Server,
    };
    let mut cipher = Cipher::from_shared_secret(role, shared_secret).map_err(|error| StreamCipherError::SharedSecret(error.to_string()))?;
    let (encrypted_from, source) = match start {
        Some(offset) => (offset, EncryptionStartSource::Given),
        None => match find_encryption_start(bytes, catalog, direction) {
            Some(offset) => (offset, EncryptionStartSource::AfterActivationPacket),
            None => (0, EncryptionStartSource::WholeInput),
        },
    };
    if encrypted_from > bytes.len() {
        return Err(StreamCipherError::StartOutsideInput { start: encrypted_from, length: bytes.len() });
    }
    let mut decrypted = bytes.to_vec();
    cipher.decrypt(&mut decrypted[encrypted_from..]);
    Ok(DecryptedStream { bytes: decrypted, encrypted_from, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::catalog::packet_catalog;
    use hyunasf_protocol::generated::common_packets::{KeyAgreement, KeyAgreementCompleted};
    use hyunasf_protocol::generated::game_to_client::CharacterDelete;
    use hyunasf_protocol::wire::WireCodec;

    /// Any secret of the agreed length works for the keystream (both ends derive the same ciphers from it).
    fn shared_secret() -> Vec<u8> {
        (0..hyunasf_crypto::dh2::AGREED_VALUE_LENGTH).map(|index| (index * 37 + 11) as u8).collect()
    }

    /// What the sender puts on the wire: `clear` as is, then `plain` encrypted by the sender's encoder.
    fn capture(sender: CipherRole, clear: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut encryptor = Cipher::from_shared_secret(sender, &shared_secret()).unwrap();
        let mut encrypted = plain.to_vec();
        encryptor.encrypt(&mut encrypted);
        [clear, &encrypted].concat()
    }

    #[test]
    fn decrypts_what_the_game_sends_after_the_completion_packet() {
        let clear = KeyAgreementCompleted { header: game_to_client::KEY_AGREEMENT_COMPLETED, data: [0; 3] }.to_wire_bytes();
        let plain = [CharacterDelete { header: game_to_client::CHARACTER_DEL, id: 7 }.to_wire_bytes(), CharacterDelete { header: game_to_client::CHARACTER_DEL, id: 8 }.to_wire_bytes()].concat();
        let wire = capture(CipherRole::Server, &clear, &plain);
        let catalog = packet_catalog(Direction::GameToClient);

        let result = decrypt_stream(&wire, Direction::GameToClient, &catalog, &shared_secret(), None).unwrap();
        assert_eq!(result.source, EncryptionStartSource::AfterActivationPacket);
        assert_eq!(result.encrypted_from, clear.len());
        assert_eq!(result.bytes, [clear, plain].concat());
    }

    #[test]
    fn decrypts_what_the_client_sends_after_its_key_agreement() {
        let clear = KeyAgreement { header: client_to_game::KEY_AGREEMENT, agreed_length: 256, data_length: 256, data: [3; 256] }.to_wire_bytes();
        let plain = b"\x06\x01\x02\x03 any client bytes".to_vec();
        let wire = capture(CipherRole::Client, &clear, &plain);
        let catalog = packet_catalog(Direction::ClientToGame);

        let result = decrypt_stream(&wire, Direction::ClientToGame, &catalog, &shared_secret(), None).unwrap();
        assert_eq!(result.encrypted_from, clear.len());
        assert_eq!(&result.bytes[clear.len()..], &plain[..]);
    }

    #[test]
    fn input_without_the_clear_handshake_is_decrypted_whole() {
        let plain = CharacterDelete { header: game_to_client::CHARACTER_DEL, id: 9 }.to_wire_bytes();
        let wire = capture(CipherRole::Server, &[], &plain);
        let catalog = packet_catalog(Direction::GameToClient);
        let result = decrypt_stream(&wire, Direction::GameToClient, &catalog, &shared_secret(), None).unwrap();
        assert_eq!(result.source, EncryptionStartSource::WholeInput);
        assert_eq!(result.bytes, plain);
    }

    #[test]
    fn a_given_start_wins_and_is_checked() {
        let wire = capture(CipherRole::Server, b"\x01\x02", b"\x03");
        let catalog = packet_catalog(Direction::GameToClient);
        let result = decrypt_stream(&wire, Direction::GameToClient, &catalog, &shared_secret(), Some(2)).unwrap();
        assert_eq!((result.bytes, result.source), (b"\x01\x02\x03".to_vec(), EncryptionStartSource::Given));
        assert_eq!(
            decrypt_stream(&wire, Direction::GameToClient, &catalog, &shared_secret(), Some(9)),
            Err(StreamCipherError::StartOutsideInput { start: 9, length: 3 })
        );
    }

    #[test]
    fn a_short_secret_is_rejected() {
        let catalog = packet_catalog(Direction::GameToClient);
        assert!(matches!(decrypt_stream(&[1], Direction::GameToClient, &catalog, &[1], None), Err(StreamCipherError::SharedSecret(_))));
    }
}
