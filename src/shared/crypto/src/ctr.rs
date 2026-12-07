//! CTR mode exactly as Crypto++ implements it: the counter is the whole cipher block,
//! incremented as a big-endian integer (carry runs through every byte), and the keystream
//! carries over between calls so a TCP stream can be processed in arbitrary chunks.

use crate::block_cipher::BlockEncryptor;
use crate::error::CryptoError;

pub struct CtrKeystream {
    encryptor: Box<dyn BlockEncryptor>,
    counter: Vec<u8>,
    keystream_block: Vec<u8>,
    /// Number of keystream bytes of the current block already consumed.
    used_bytes: usize,
}

impl CtrKeystream {
    pub fn new(encryptor: Box<dyn BlockEncryptor>, iv: &[u8]) -> Result<Self, CryptoError> {
        let block_size = encryptor.block_size();
        if iv.len() != block_size {
            return Err(CryptoError::InvalidIvLength { expected: block_size, actual: iv.len() });
        }
        Ok(Self {
            encryptor,
            counter: iv.to_vec(),
            keystream_block: vec![0; block_size],
            // Start "exhausted" so the first byte triggers generation of block 0.
            used_bytes: block_size,
        })
    }

    /// XORs the keystream into `data`. Encryption and decryption are the same operation.
    pub fn apply(&mut self, data: &mut [u8]) {
        for byte in data {
            if self.used_bytes == self.keystream_block.len() {
                self.refill_keystream_block();
            }
            *byte ^= self.keystream_block[self.used_bytes];
            self.used_bytes += 1;
        }
    }

    fn refill_keystream_block(&mut self) {
        self.keystream_block.copy_from_slice(&self.counter);
        self.encryptor.encrypt_block(&mut self.keystream_block);
        self.used_bytes = 0;
        // Big-endian increment with carry across the entire block.
        for counter_byte in self.counter.iter_mut().rev() {
            let (incremented, overflowed) = counter_byte.overflowing_add(1);
            *counter_byte = incremented;
            if !overflowed {
                break;
            }
        }
    }
}
