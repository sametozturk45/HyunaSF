//! SHACAL-2: the SHA-256 compression function used as a 256 bit block cipher.
//! The key plays the role of the message block (zero padded to 64 bytes) and the plaintext
//! is the chaining state; there is no final feed-forward addition.

use super::tables::SHACAL2_ROUND_CONSTANTS;
use super::{read_words_big_endian, require_key_length, write_words_big_endian};
use crate::block_cipher::BlockEncryptor;
use crate::error::CryptoError;

const ROUNDS: usize = 64;
/// The handshake always uses Crypto++'s default key length for SHACAL-2.
const KEY_LENGTH: usize = 16;

pub struct Shacal2Encryptor {
    /// Message schedule with the round constants already added (`W[t] + K[t]`).
    round_keys: [u32; ROUNDS],
}

fn big_sigma0(x: u32) -> u32 {
    x.rotate_right(2) ^ x.rotate_right(13) ^ x.rotate_right(22)
}
fn big_sigma1(x: u32) -> u32 {
    x.rotate_right(6) ^ x.rotate_right(11) ^ x.rotate_right(25)
}
fn small_sigma0(x: u32) -> u32 {
    x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3)
}
fn small_sigma1(x: u32) -> u32 {
    x.rotate_right(17) ^ x.rotate_right(19) ^ (x >> 10)
}
fn choose(x: u32, y: u32, z: u32) -> u32 {
    z ^ (x & (y ^ z))
}
fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) | (z & (x | y))
}

impl Shacal2Encryptor {
    pub fn new(key: &[u8]) -> Result<Self, CryptoError> {
        require_key_length("SHACAL-2", key, KEY_LENGTH)?;

        // Zero-padded key words, then the standard SHA-256 message expansion.
        let mut padded_key = [0u8; 64];
        padded_key[..key.len()].copy_from_slice(key);
        Ok(Self::from_message_block(&padded_key))
    }

    /// The cipher with a full block as its key: the compression function of SHA-256 ([`crate::sha256`]).
    pub(crate) fn from_message_block(block: &[u8; 64]) -> Self {
        let mut schedule = [0u32; ROUNDS];
        schedule[..16].copy_from_slice(&read_words_big_endian::<16>(block));
        for index in 16..ROUNDS {
            schedule[index] = schedule[index - 16]
                .wrapping_add(small_sigma0(schedule[index - 15]))
                .wrapping_add(schedule[index - 7])
                .wrapping_add(small_sigma1(schedule[index - 2]));
        }
        let round_keys = std::array::from_fn(|index| schedule[index].wrapping_add(SHACAL2_ROUND_CONSTANTS[index]));
        Self { round_keys }
    }
}

impl BlockEncryptor for Shacal2Encryptor {
    fn block_size(&self) -> usize {
        32
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = read_words_big_endian::<8>(block);
        for round_key in &self.round_keys {
            let temp1 = h.wrapping_add(big_sigma1(e)).wrapping_add(choose(e, f, g)).wrapping_add(*round_key);
            let temp2 = big_sigma0(a).wrapping_add(majority(a, b, c));
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        write_words_big_endian(block, &[a, b, c, d, e, f, g, h]);
    }
}
