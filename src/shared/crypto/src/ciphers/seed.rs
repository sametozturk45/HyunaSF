//! SEED (KISA), 128 bit block, 128 bit key, 16 round Feistel network.

use super::tables::{SEED_KEY_CONSTANTS, SEED_S0, SEED_S1};
use super::{read_words_big_endian, require_key_length, write_words_big_endian};
use crate::block_cipher::BlockEncryptor;
use crate::error::CryptoError;

const ROUNDS: usize = 16;
const KEY_LENGTH: usize = 16;

/// The SEED `G` function: four S-box lookups spread over the word with fixed bit masks.
fn g_function(word: u32) -> u32 {
    let spread = |table: &[u8; 256], byte: u32, mask: u32| (u32::from(table[byte as usize & 0xFF]).wrapping_mul(0x0101_0101)) & mask;
    spread(&SEED_S0, word, 0x3FCF_F3FC)
        ^ spread(&SEED_S1, word >> 8, 0xFC3F_CFF3)
        ^ spread(&SEED_S0, word >> 16, 0xF3FC_3FCF)
        ^ spread(&SEED_S1, word >> 24, 0xCFF3_FC3F)
}

pub struct SeedEncryptor {
    round_keys: [u32; ROUNDS * 2],
}

impl SeedEncryptor {
    pub fn new(key: &[u8]) -> Result<Self, CryptoError> {
        require_key_length("SEED", key, KEY_LENGTH)?;
        let mut key_high = u64::from_be_bytes(key[..8].try_into().unwrap());
        let mut key_low = u64::from_be_bytes(key[8..].try_into().unwrap());

        let mut round_keys = [0u32; ROUNDS * 2];
        for (round, constant) in SEED_KEY_CONSTANTS.iter().enumerate() {
            let (high_a, low_a) = ((key_high >> 32) as u32, key_high as u32);
            let (high_b, low_b) = ((key_low >> 32) as u32, key_low as u32);
            round_keys[2 * round] = g_function(high_a.wrapping_add(high_b).wrapping_sub(*constant));
            round_keys[2 * round + 1] = g_function(low_a.wrapping_sub(low_b).wrapping_add(*constant));
            if round % 2 == 1 {
                key_low = key_low.rotate_left(8);
            } else {
                key_high = key_high.rotate_right(8);
            }
        }
        Ok(Self { round_keys })
    }

    /// One Feistel half-round: mixes `(first, second)` through the round keys and returns
    /// the two words that are folded into the other half.
    fn feistel(&self, first: u32, second: u32, key_index: usize) -> (u32, u32) {
        let mut t0 = first ^ self.round_keys[key_index];
        let mut t1 = second ^ self.round_keys[key_index + 1] ^ t0;
        t1 = g_function(t1);
        t0 = t0.wrapping_add(t1);
        t0 = g_function(t0);
        t1 = t1.wrapping_add(t0);
        t1 = g_function(t1);
        (t0, t1)
    }
}

impl BlockEncryptor for SeedEncryptor {
    fn block_size(&self) -> usize {
        16
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let [mut left0, mut left1, mut right0, mut right1] = read_words_big_endian::<4>(block);
        for round in (0..ROUNDS).step_by(2) {
            let (t0, t1) = self.feistel(right0, right1, 2 * round);
            left0 ^= t0.wrapping_add(t1);
            left1 ^= t1;

            let (t0, t1) = self.feistel(left0, left1, 2 * round + 2);
            right0 ^= t0.wrapping_add(t1);
            right1 ^= t1;
        }
        // Output halves are swapped relative to the input.
        write_words_big_endian(block, &[right0, right1, left0, left1]);
    }
}
