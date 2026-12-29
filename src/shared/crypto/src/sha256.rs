//! SHA-256, HMAC-SHA-256 and PBKDF2-HMAC-SHA-256 (FIPS 180-4, RFC 2104, RFC 8018), for what HyunaSF adds itself: the
//! proof of the shared key on the management channel (`hyunasf-management`) and the stored passwords of the safeboxes
//! (`hyunasf-db-service`). The game protocol does not use them.
//!
//! The compression function is the block cipher SHACAL-2, which this crate has already ([`crate::ciphers::shacal2`]):
//! the message block is the key, the chaining state the plaintext, and the state is added to the result.

use crate::block_cipher::BlockEncryptor;
use crate::ciphers::shacal2::Shacal2Encryptor;

/// Bytes of a hash and of a message authentication code.
pub const DIGEST_LENGTH: usize = 32;
const BLOCK_LENGTH: usize = 64;

pub type Digest = [u8; DIGEST_LENGTH];

const INITIAL_STATE: [u32; 8] = [0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19];

fn compress(state: &mut [u32; 8], block: &[u8; BLOCK_LENGTH]) {
    let mut encrypted = [0u8; DIGEST_LENGTH];
    for (bytes, word) in encrypted.as_chunks_mut::<4>().0.iter_mut().zip(state.iter()) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    Shacal2Encryptor::from_message_block(block).encrypt_block(&mut encrypted);
    for (word, bytes) in state.iter_mut().zip(encrypted.as_chunks::<4>().0) {
        *word = word.wrapping_add(u32::from_be_bytes(*bytes));
    }
}

/// The hash of `parts` as one message.
pub fn sha256(parts: &[&[u8]]) -> Digest {
    let mut message = parts.concat();
    let bit_length = (message.len() as u64) * 8;
    message.push(0x80);
    while message.len() % BLOCK_LENGTH != BLOCK_LENGTH - 8 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());

    let mut state = INITIAL_STATE;
    for block in message.as_chunks::<BLOCK_LENGTH>().0 {
        compress(&mut state, block);
    }
    let mut digest = [0u8; DIGEST_LENGTH];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// The authentication code of `parts` (as one message) under `key`.
pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> Digest {
    let mut padded_key = [0u8; BLOCK_LENGTH];
    if key.len() > BLOCK_LENGTH {
        padded_key[..DIGEST_LENGTH].copy_from_slice(&sha256(&[key]));
    } else {
        padded_key[..key.len()].copy_from_slice(key);
    }
    let inner_key = padded_key.map(|byte| byte ^ 0x36);
    let outer_key = padded_key.map(|byte| byte ^ 0x5c);
    let mut message = vec![&inner_key[..]];
    message.extend_from_slice(parts);
    sha256(&[&outer_key, &sha256(&message)])
}

/// Stretches a password into a key of one digest (PBKDF2 with HMAC-SHA-256, first block): every guess at the password
/// costs `iterations` codes. The work is all computation; an async caller runs it on a blocking thread.
pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> Digest {
    const FIRST_BLOCK: [u8; 4] = 1u32.to_be_bytes();
    let mut code = hmac_sha256(password, &[salt, &FIRST_BLOCK]);
    let mut key = code;
    for _ in 1..iterations {
        code = hmac_sha256(password, &[&code]);
        for (byte, addition) in key.iter_mut().zip(code) {
            *byte ^= addition;
        }
    }
    key
}

/// Compares two codes in a time that does not depend on where they differ.
pub fn is_same_digest(first: &Digest, second: &[u8]) -> bool {
    if second.len() != first.len() {
        return false;
    }
    first.iter().zip(second).fold(0, |difference, (a, b)| difference | (a ^ b)) == 0
}

/// Random bytes of the operating system, for the numbers that are used once.
pub fn random_digest() -> Result<Digest, crate::error::CryptoError> {
    let mut bytes = [0u8; DIGEST_LENGTH];
    getrandom::fill(&mut bytes).map_err(|_| crate::error::CryptoError::RandomnessUnavailable)?;
    Ok(bytes)
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/crypto/sha256.rs"]
mod tests;
