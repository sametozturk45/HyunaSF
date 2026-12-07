//! Minimal block cipher abstraction. CTR mode only ever needs the *encrypt* direction,
//! which is why ciphers without a decrypt implementation (MARS, SEED, ...) are fine here.

use cipher::{Block, BlockCipherEncrypt, BlockSizeUser, KeyInit};

use crate::error::CryptoError;

/// A keyed block cipher that can encrypt single blocks in place.
pub trait BlockEncryptor: Send {
    fn block_size(&self) -> usize;

    /// Encrypts exactly one block (`block.len() == self.block_size()`).
    fn encrypt_block(&self, block: &mut [u8]);
}

/// Adapter for every cipher implementing the RustCrypto traits.
pub struct RustCryptoEncryptor<C> {
    cipher: C,
}

impl<C> RustCryptoEncryptor<C>
where
    C: BlockCipherEncrypt + KeyInit,
{
    pub fn new(algorithm: &'static str, key: &[u8]) -> Result<Self, CryptoError> {
        let cipher = C::new_from_slice(key).map_err(|_| CryptoError::InvalidKeyLength {
            algorithm,
            expected: <C as cipher::KeySizeUser>::key_size(),
            actual: key.len(),
        })?;
        Ok(Self { cipher })
    }
}

impl<C> BlockEncryptor for RustCryptoEncryptor<C>
where
    C: BlockCipherEncrypt + BlockSizeUser + Send,
{
    fn block_size(&self) -> usize {
        C::block_size()
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        let typed_block: &mut Block<C> = block.try_into().expect("caller passes exactly one block");
        self.cipher.encrypt_block(typed_block);
    }
}
