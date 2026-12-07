//! Per-connection packet cipher, the Rust counterpart of the original `Cipher` class.
//!
//! Lifecycle (server side, `CipherRole::Server`):
//! 1. [`Cipher::prepare`] generates keys and returns the blob for `GC_KEY_AGREEMENT`;
//! 2. the client answers with its own blob (`CG_KEY_AGREEMENT`);
//! 3. [`Cipher::activate`] derives the shared secret and switches to encrypted mode.
//!
//! From then on every byte of the stream goes through [`Cipher::encrypt`] / [`Cipher::decrypt`].

use thiserror::Error;

use crate::algorithm::{BlockCipherAlgorithm, KEY_LENGTH};
use crate::ctr::CtrKeystream;
use crate::dh2::{AGREED_VALUE_LENGTH, Dh2Error, Dh2KeyPairs, HANDSHAKE_DATA_LENGTH};
use crate::error::CryptoError;

/// Which end of the connection this cipher belongs to. The two ends use the two derived
/// ciphers in opposite directions (the original called this `polarity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherRole {
    /// Original `polarity == false` (the game/auth server).
    Server,
    /// Original `polarity == true` (the game client).
    Client,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CipherError {
    #[error("cipher is already prepared or active")]
    AlreadyInitialised,
    #[error("key agreement was not prepared")]
    NotPrepared,
    #[error("agreed value length {0} does not match the expected {AGREED_VALUE_LENGTH}")]
    AgreedLengthMismatch(usize),
    #[error("shared secret of {0} bytes is too short for key derivation")]
    SharedSecretTooShort(usize),
    #[error(transparent)]
    KeyAgreement(#[from] Dh2Error),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

/// Data for the `GC_KEY_AGREEMENT` packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeOffer {
    /// Value of the packet's `wAgreedLength` field.
    pub agreed_length: u16,
    /// Value of the packet's `data` field (`wDataLength` bytes are meaningful).
    pub data: [u8; HANDSHAKE_DATA_LENGTH],
}

struct ActiveCipher {
    encoder: CtrKeystream,
    decoder: CtrKeystream,
}

enum CipherState {
    Idle,
    Prepared(Dh2KeyPairs),
    Active(ActiveCipher),
}

pub struct Cipher {
    state: CipherState,
}

impl Default for Cipher {
    fn default() -> Self {
        Self::new()
    }
}

impl Cipher {
    pub fn new() -> Self {
        Self { state: CipherState::Idle }
    }

    pub fn is_prepared(&self) -> bool {
        matches!(self.state, CipherState::Prepared(_))
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state, CipherState::Active(_))
    }

    /// Generates this side's key material (original `Cipher::Prepare`).
    pub fn prepare(&mut self) -> Result<HandshakeOffer, CipherError> {
        if !matches!(self.state, CipherState::Idle) {
            return Err(CipherError::AlreadyInitialised);
        }
        let key_pairs = Dh2KeyPairs::generate()?;
        let offer = HandshakeOffer { agreed_length: AGREED_VALUE_LENGTH as u16, data: key_pairs.public_blob() };
        self.state = CipherState::Prepared(key_pairs);
        Ok(offer)
    }

    /// Completes the handshake with the peer's data (original `Cipher::Activate`).
    /// On any failure the prepared key material is discarded, like the original did.
    pub fn activate(&mut self, role: CipherRole, agreed_length: usize, peer_data: &[u8]) -> Result<(), CipherError> {
        let key_pairs = match std::mem::replace(&mut self.state, CipherState::Idle) {
            CipherState::Prepared(key_pairs) => key_pairs,
            other => {
                self.state = other;
                return Err(CipherError::NotPrepared);
            }
        };
        if agreed_length != AGREED_VALUE_LENGTH {
            return Err(CipherError::AgreedLengthMismatch(agreed_length));
        }
        let shared_secret = key_pairs.agree(peer_data)?;
        self.state = CipherState::Active(derive_active_cipher(role, &shared_secret)?);
        Ok(())
    }

    /// Test/interop entry point: activates directly from a known shared secret.
    pub fn from_shared_secret(role: CipherRole, shared_secret: &[u8]) -> Result<Self, CipherError> {
        Ok(Self { state: CipherState::Active(derive_active_cipher(role, shared_secret)?) })
    }

    /// Encrypts outgoing stream bytes in place. A no-op until the cipher is active, because
    /// the handshake packets themselves travel in clear text.
    pub fn encrypt(&mut self, data: &mut [u8]) {
        if let CipherState::Active(active) = &mut self.state {
            active.encoder.apply(data);
        }
    }

    /// Decrypts incoming stream bytes in place (no-op until active).
    pub fn decrypt(&mut self, data: &mut [u8]) {
        if let CipherState::Active(active) = &mut self.state {
            active.decoder.apply(data);
        }
    }
}

/// Port of `Cipher::SetUp`: the shared secret picks two algorithms and supplies their keys
/// and IVs. Both ends derive the same two ciphers and swap them by role.
fn derive_active_cipher(role: CipherRole, shared: &[u8]) -> Result<ActiveCipher, CipherError> {
    if shared.len() < 2 {
        return Err(CipherError::SharedSecretTooShort(shared.len()));
    }
    // The first two secret bytes index into the secret to pick the algorithm hints.
    let hint_zero = shared[usize::from(shared[0]) % shared.len()];
    let hint_one = shared[usize::from(shared[1]) % shared.len()];
    let algorithm_zero = BlockCipherAlgorithm::from_hint(hint_zero);
    let algorithm_one = BlockCipherAlgorithm::from_hint(hint_one);

    let (key_length_zero, iv_length_zero) = (KEY_LENGTH, algorithm_zero.block_size());
    let (key_length_one, iv_length_one) = (KEY_LENGTH, algorithm_one.block_size());
    if shared.len() < key_length_zero.max(iv_length_zero).max(key_length_one).max(iv_length_one) {
        return Err(CipherError::SharedSecretTooShort(shared.len()));
    }

    // Key 0 is the head of the secret; key 1 follows it. IVs are taken from the tail.
    let key_zero = &shared[..key_length_zero];
    let key_one_offset = key_length_zero.min(shared.len() - key_length_one);
    let key_one = &shared[key_one_offset..key_one_offset + key_length_one];

    let iv_zero_offset = shared.len() - iv_length_zero;
    let iv_zero = &shared[iv_zero_offset..];
    let iv_one_offset = iv_zero_offset.saturating_sub(iv_length_one);
    let iv_one = &shared[iv_one_offset..iv_one_offset + iv_length_one];

    let stream_zero = || -> Result<CtrKeystream, CryptoError> { CtrKeystream::new(algorithm_zero.create_encryptor(key_zero)?, iv_zero) };
    let stream_one = || -> Result<CtrKeystream, CryptoError> { CtrKeystream::new(algorithm_one.create_encryptor(key_one)?, iv_one) };

    // Server: encrypt with cipher 0, decrypt with cipher 1. Client: mirrored.
    let (encoder, decoder) = match role {
        CipherRole::Server => (stream_zero()?, stream_one()?),
        CipherRole::Client => (stream_one()?, stream_zero()?),
    };
    Ok(ActiveCipher { encoder, decoder })
}
