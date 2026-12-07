//! MARS (IBM AES finalist) including IBM's August 1999 key-setup "tweak", which is the
//! variant Crypto++ implements. 128 bit block, little-endian words.

use super::tables::MARS_SBOX;
use super::{read_words_little_endian, require_key_length, write_words_little_endian};
use crate::block_cipher::BlockEncryptor;
use crate::error::CryptoError;

const KEY_LENGTH: usize = 16;
const EXPANDED_KEY_WORDS: usize = 40;

fn sbox_full(value: u32) -> u32 {
    MARS_SBOX[(value & 0x1FF) as usize]
}
fn sbox_low(value: u32) -> u32 {
    MARS_SBOX[(value & 0xFF) as usize]
}
fn sbox_high(value: u32) -> u32 {
    MARS_SBOX[((value & 0xFF) + 256) as usize]
}
/// Rotate left by the low five bits of `amount` (Crypto++ `rotlMod`).
fn rotate_left_by(value: u32, amount: u32) -> u32 {
    value.rotate_left(amount & 31)
}

pub struct MarsEncryptor {
    expanded_key: [u32; EXPANDED_KEY_WORDS],
}

impl MarsEncryptor {
    pub fn new(key: &[u8]) -> Result<Self, CryptoError> {
        require_key_length("MARS", key, KEY_LENGTH)?;
        let key_words = KEY_LENGTH / 4;

        // T[] starts as the key (little-endian) followed by the key length in words.
        let mut temp = [0u32; 15];
        temp[..key_words].copy_from_slice(&read_words_little_endian::<4>(key));
        temp[key_words] = key_words as u32;

        let mut expanded_key = [0u32; EXPANDED_KEY_WORDS];
        for iteration in 0..4u32 {
            // Linear transformation.
            for index in 0..15 {
                let mixed = (temp[(index + 8) % 15] ^ temp[(index + 13) % 15]).rotate_left(3);
                temp[index] ^= mixed ^ (4 * index as u32 + iteration);
            }
            // Four rounds of stirring.
            for _ in 0..4 {
                for index in 0..15 {
                    let lookup = MARS_SBOX[(temp[(index + 14) % 15] % 512) as usize];
                    temp[index] = temp[index].wrapping_add(lookup).rotate_left(9);
                }
            }
            // Ten key words per iteration.
            for index in 0..10 {
                expanded_key[10 * iteration as usize + index] = temp[4 * index % 15];
            }
        }

        // Fix the multiplication key words so they have no long runs of equal bits.
        for index in (5..37).step_by(2) {
            let mut word = expanded_key[index] | 3;
            let mut mask = (!word ^ (word << 1)) & (!word ^ (word >> 1)) & 0x7FFF_FFFE;
            mask &= mask >> 1;
            mask &= mask >> 2;
            mask &= mask >> 4;
            mask |= mask << 1;
            mask |= mask << 2;
            mask |= mask << 4;
            mask &= 0x7FFF_FFFC;
            word ^= rotate_left_by(MARS_SBOX[265 + (expanded_key[index] & 3) as usize], expanded_key[index - 1]) & mask;
            expanded_key[index] = word;
        }
        Ok(Self { expanded_key })
    }
}

impl BlockEncryptor for MarsEncryptor {
    fn block_size(&self) -> usize {
        16
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let key = &self.expanded_key;
        let [mut a, mut b, mut c, mut d] = read_words_little_endian::<4>(block);

        a = a.wrapping_add(key[0]);
        b = b.wrapping_add(key[1]);
        c = c.wrapping_add(key[2]);
        d = d.wrapping_add(key[3]);

        // Forward mixing (8 rounds).
        for round in 0..8 {
            b = (b ^ sbox_low(a)).wrapping_add(sbox_high(a >> 8));
            c = c.wrapping_add(sbox_low(a >> 16));
            a = a.rotate_right(24);
            d ^= sbox_high(a);
            if round % 4 == 0 {
                a = a.wrapping_add(d);
            }
            if round % 4 == 1 {
                a = a.wrapping_add(b);
            }
            let temp = a;
            a = b;
            b = c;
            c = d;
            d = temp;
        }

        // Keyed core transformation (16 rounds).
        for round in 0..16 {
            let temp = a.rotate_left(13);
            let r = temp.wrapping_mul(key[2 * round + 5]).rotate_left(10);
            let m = a.wrapping_add(key[2 * round + 4]);
            let l = rotate_left_by(sbox_full(m) ^ r.rotate_right(5) ^ r, r);
            c = c.wrapping_add(rotate_left_by(m, r.rotate_right(5)));
            if round < 8 {
                b = b.wrapping_add(l);
                d ^= r;
            } else {
                d = d.wrapping_add(l);
                b ^= r;
            }
            a = b;
            b = c;
            c = d;
            d = temp;
        }

        // Backwards mixing (8 rounds).
        for round in 0..8 {
            if round % 4 == 2 {
                a = a.wrapping_sub(d);
            }
            if round % 4 == 3 {
                a = a.wrapping_sub(b);
            }
            b ^= sbox_high(a);
            c = c.wrapping_sub(sbox_low(a >> 24));
            let temp = a.rotate_left(24);
            d = d.wrapping_sub(sbox_high(a >> 16)) ^ sbox_low(temp);
            a = b;
            b = c;
            c = d;
            d = temp;
        }

        a = a.wrapping_sub(key[36]);
        b = b.wrapping_sub(key[37]);
        c = c.wrapping_sub(key[38]);
        d = d.wrapping_sub(key[39]);

        write_words_little_endian(block, &[a, b, c, d]);
    }
}
