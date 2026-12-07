//! TEA (Tiny Encryption Algorithm), 32 rounds, 64 bit block, 128 bit key.
//! Crypto++ reads key and block words big-endian, which this port mirrors.

use super::{read_words_big_endian, require_key_length, write_words_big_endian};
use crate::block_cipher::BlockEncryptor;
use crate::error::CryptoError;

const DELTA: u32 = 0x9e37_79b9;
const ROUNDS: usize = 32;
const KEY_LENGTH: usize = 16;

pub struct TeaEncryptor {
    key_words: [u32; 4],
}

impl TeaEncryptor {
    pub fn new(key: &[u8]) -> Result<Self, CryptoError> {
        require_key_length("TEA", key, KEY_LENGTH)?;
        Ok(Self { key_words: read_words_big_endian(key) })
    }
}

impl BlockEncryptor for TeaEncryptor {
    fn block_size(&self) -> usize {
        8
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let [mut left, mut right] = read_words_big_endian::<2>(block);
        let [k0, k1, k2, k3] = self.key_words;
        let mut sum: u32 = 0;
        for _ in 0..ROUNDS {
            sum = sum.wrapping_add(DELTA);
            left = left.wrapping_add((right << 4).wrapping_add(k0) ^ right.wrapping_add(sum) ^ (right >> 5).wrapping_add(k1));
            right = right.wrapping_add((left << 4).wrapping_add(k2) ^ left.wrapping_add(sum) ^ (left >> 5).wrapping_add(k3));
        }
        write_words_big_endian(block, &[left, right]);
    }
}
