//! The block cipher the client uses for encrypted pack content: XTEA style rounds (32 rounds, 64 bit blocks, 128 bit
//! key) over little endian words. Corresponds to `EterBase/tea.cpp` (`tea_code`, `tea_decode`, `tea_encrypt`,
//! `tea_decrypt`). Only whole blocks are processed, exactly like the original.

const ROUNDS: u32 = 32;
const DELTA: u32 = 0x9E37_79B9;
/// Bytes per cipher block.
pub const BLOCK_SIZE: usize = 8;

/// A 128 bit key as four little endian words.
pub type Key = [u32; 4];

fn decode_block(mut first: u32, mut second: u32, key: &Key) -> (u32, u32) {
    let mut sum = DELTA.wrapping_mul(ROUNDS);
    for _ in 0..ROUNDS {
        second = second.wrapping_sub((((first << 4) ^ (first >> 5)).wrapping_add(first)) ^ (sum.wrapping_add(key[((sum >> 11) & 3) as usize])));
        sum = sum.wrapping_sub(DELTA);
        first = first.wrapping_sub((((second << 4) ^ (second >> 5)).wrapping_add(second)) ^ (sum.wrapping_add(key[(sum & 3) as usize])));
    }
    (first, second)
}

fn encode_block(mut first: u32, mut second: u32, key: &Key) -> (u32, u32) {
    let mut sum = 0u32;
    for _ in 0..ROUNDS {
        first = first.wrapping_add((((second << 4) ^ (second >> 5)).wrapping_add(second)) ^ (sum.wrapping_add(key[(sum & 3) as usize])));
        sum = sum.wrapping_add(DELTA);
        second = second.wrapping_add((((first << 4) ^ (first >> 5)).wrapping_add(first)) ^ (sum.wrapping_add(key[((sum >> 11) & 3) as usize])));
    }
    (first, second)
}

fn transform(data: &mut [u8], key: &Key, block_function: fn(u32, u32, &Key) -> (u32, u32)) {
    for block in data.as_chunks_mut::<BLOCK_SIZE>().0 {
        let first = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
        let second = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        let (first, second) = block_function(first, second, key);
        block[..4].copy_from_slice(&first.to_le_bytes());
        block[4..].copy_from_slice(&second.to_le_bytes());
    }
}

/// Decrypts every whole block of `data` in place; a trailing partial block is left untouched.
pub fn decrypt_in_place(data: &mut [u8], key: &Key) {
    transform(data, key, decode_block);
}

/// Encrypts every whole block of `data` in place; a trailing partial block is left untouched.
pub fn encrypt_in_place(data: &mut [u8], key: &Key) {
    transform(data, key, encode_block);
}

/// `size` rounded up to whole blocks (the original's `resize`).
pub fn padded_size(size: usize) -> usize {
    size.div_ceil(BLOCK_SIZE) * BLOCK_SIZE
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/tiny_encryption.rs"]
mod tests;
