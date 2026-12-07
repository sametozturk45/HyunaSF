//! Unified Diffie-Hellman (Crypto++ `DH2`) over the RFC 5114 1024-bit group with a
//! 160-bit prime order subgroup, byte-compatible with the original handshake.
//!
//! Each side owns a *static* and an *ephemeral* key pair. The wire blob is
//! `static_public (128 bytes) || ephemeral_public (128 bytes)` and the agreed value is
//! `peer_static^own_static || peer_ephemeral^own_ephemeral` (each 128 bytes, big-endian).

use std::sync::LazyLock;

use num_bigint::BigUint;
use thiserror::Error;

/// RFC 5114 section 2.1 group parameters (same constants as the original `cipher.cpp`).
const PRIME_HEX: &str = "B10B8F96A080E01DDE92DE5EAE5D54EC52C99FBCFB06A3C69A6A9DCA52D23B616073E28675A23D189838EF1E2EE652C013ECB4AEA906112324975C3CD49B83BFACCBDD7D90C4BD7098488E9C219A73724EFFD6FAE5644738FAA31A4FF55BCCC0A151AF5F0DC8B4BD45BF37DF365C1A65E68CFDA76D4DA708DF1FB2BC2E4A4371";
const GENERATOR_HEX: &str = "A4D1CBD5C3FD34126765A442EFB99905F8104DD258AC507FD6406CFF14266D31266FEA1E5C41564B777E690F5504F213160217B4B01B886A5E91547F9E2749F4D7FBD7D3B9A92EE1909D0D2263F80A76A6A24C087A091F531DBF0A0169B6A28AD662A4D18E73AFA32D779D5918D08BC8858F4DCEF97C2A24855E6EEB22B3B2E5";
const SUBGROUP_ORDER_HEX: &str = "F518AA8781A8DF278ABA4E7D64B7CB9D49462353";

/// Bytes of one group element on the wire (`p` is 1024 bits).
pub const PUBLIC_KEY_LENGTH: usize = 128;
/// Bytes of a private exponent (`q` is 160 bits).
pub const PRIVATE_KEY_LENGTH: usize = 20;
/// Key agreement blob exchanged in both directions: static + ephemeral public key.
pub const HANDSHAKE_DATA_LENGTH: usize = PUBLIC_KEY_LENGTH * 2;
/// Length of the shared secret fed into the cipher key derivation.
pub const AGREED_VALUE_LENGTH: usize = PUBLIC_KEY_LENGTH * 2;

struct GroupParameters {
    prime: BigUint,
    generator: BigUint,
    subgroup_order: BigUint,
}

static GROUP: LazyLock<GroupParameters> = LazyLock::new(|| GroupParameters {
    prime: BigUint::parse_bytes(PRIME_HEX.as_bytes(), 16).expect("valid prime constant"),
    generator: BigUint::parse_bytes(GENERATOR_HEX.as_bytes(), 16).expect("valid generator constant"),
    subgroup_order: BigUint::parse_bytes(SUBGROUP_ORDER_HEX.as_bytes(), 16).expect("valid subgroup order constant"),
});

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Dh2Error {
    #[error("handshake data must be {HANDSHAKE_DATA_LENGTH} bytes, got {0}")]
    InvalidHandshakeLength(usize),
    #[error("private key must be {PRIVATE_KEY_LENGTH} bytes in the range 1..q, got an invalid value")]
    InvalidPrivateKey,
    #[error("peer public key failed group validation")]
    InvalidPublicKey,
    #[error("system random number generator failed")]
    RandomnessUnavailable,
}

/// Static and ephemeral key pair of one handshake participant.
pub struct Dh2KeyPairs {
    static_private: BigUint,
    ephemeral_private: BigUint,
}

impl Dh2KeyPairs {
    /// Generates fresh random private exponents.
    pub fn generate() -> Result<Self, Dh2Error> {
        Ok(Self { static_private: random_private_exponent()?, ephemeral_private: random_private_exponent()? })
    }

    /// Deterministic construction from big-endian private exponents (used by tests/vectors).
    pub fn from_private_keys(static_private: &[u8], ephemeral_private: &[u8]) -> Result<Self, Dh2Error> {
        Ok(Self { static_private: parse_private_exponent(static_private)?, ephemeral_private: parse_private_exponent(ephemeral_private)? })
    }

    /// `static_public || ephemeral_public`, to be sent to the peer.
    pub fn public_blob(&self) -> [u8; HANDSHAKE_DATA_LENGTH] {
        let mut blob = [0u8; HANDSHAKE_DATA_LENGTH];
        blob[..PUBLIC_KEY_LENGTH].copy_from_slice(&encode_element(&public_key(&self.static_private)));
        blob[PUBLIC_KEY_LENGTH..].copy_from_slice(&encode_element(&public_key(&self.ephemeral_private)));
        blob
    }

    /// Computes the shared secret from the peer's blob after validating both public keys.
    pub fn agree(&self, peer_blob: &[u8]) -> Result<[u8; AGREED_VALUE_LENGTH], Dh2Error> {
        if peer_blob.len() != HANDSHAKE_DATA_LENGTH {
            return Err(Dh2Error::InvalidHandshakeLength(peer_blob.len()));
        }
        let peer_static = decode_validated_element(&peer_blob[..PUBLIC_KEY_LENGTH])?;
        let peer_ephemeral = decode_validated_element(&peer_blob[PUBLIC_KEY_LENGTH..])?;

        let mut agreed = [0u8; AGREED_VALUE_LENGTH];
        agreed[..PUBLIC_KEY_LENGTH].copy_from_slice(&encode_element(&peer_static.modpow(&self.static_private, &GROUP.prime)));
        agreed[PUBLIC_KEY_LENGTH..].copy_from_slice(&encode_element(&peer_ephemeral.modpow(&self.ephemeral_private, &GROUP.prime)));
        Ok(agreed)
    }
}

fn public_key(private_exponent: &BigUint) -> BigUint {
    GROUP.generator.modpow(private_exponent, &GROUP.prime)
}

/// Fixed-width big-endian encoding, left padded with zeros.
fn encode_element(element: &BigUint) -> [u8; PUBLIC_KEY_LENGTH] {
    let bytes = element.to_bytes_be();
    let mut encoded = [0u8; PUBLIC_KEY_LENGTH];
    encoded[PUBLIC_KEY_LENGTH - bytes.len()..].copy_from_slice(&bytes);
    encoded
}

/// Rejects everything outside the prime-order subgroup: `2 <= y <= p-2` and `y^q mod p == 1`.
/// This also blocks small-subgroup confinement attacks.
fn decode_validated_element(bytes: &[u8]) -> Result<BigUint, Dh2Error> {
    let element = BigUint::from_bytes_be(bytes);
    let upper_bound = &GROUP.prime - 1u32;
    let in_range = element > BigUint::from(1u32) && element < upper_bound;
    if !in_range || element.modpow(&GROUP.subgroup_order, &GROUP.prime) != BigUint::from(1u32) {
        return Err(Dh2Error::InvalidPublicKey);
    }
    Ok(element)
}

fn parse_private_exponent(bytes: &[u8]) -> Result<BigUint, Dh2Error> {
    let exponent = BigUint::from_bytes_be(bytes);
    if bytes.len() != PRIVATE_KEY_LENGTH || exponent == BigUint::from(0u32) || exponent >= GROUP.subgroup_order {
        return Err(Dh2Error::InvalidPrivateKey);
    }
    Ok(exponent)
}

/// Uniform private exponent in `1..q` via rejection sampling on 160-bit random values.
fn random_private_exponent() -> Result<BigUint, Dh2Error> {
    loop {
        let mut bytes = [0u8; PRIVATE_KEY_LENGTH];
        getrandom::fill(&mut bytes).map_err(|_| Dh2Error::RandomnessUnavailable)?;
        if let Ok(exponent) = parse_private_exponent(&bytes) {
            return Ok(exponent);
        }
    }
}
