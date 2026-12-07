//! The 13 block ciphers the legacy handshake can select from, in the exact order of the
//! original `BlockCipherAlgorithm` enum (the order matters: it is indexed by key material).

use cipher::consts::{U16, U20};

use crate::block_cipher::{BlockEncryptor, RustCryptoEncryptor};
use crate::ciphers::{mars::MarsEncryptor, seed::SeedEncryptor, shacal2::Shacal2Encryptor, tea::TeaEncryptor};
use crate::error::CryptoError;

/// Number of selectable algorithms including the leading "default" slot (`kMaxAlgorithms`).
pub const ALGORITHM_SELECTOR_COUNT: u8 = 14;

/// Every algorithm uses a 16 byte key in this protocol (Crypto++ `DEFAULT_KEYLENGTH`).
pub const KEY_LENGTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockCipherAlgorithm {
    Twofish,
    Rc6,
    Mars,
    Serpent,
    Cast256,
    Idea,
    TripleDesEde2,
    Camellia,
    Seed,
    Rc5,
    Blowfish,
    Tea,
    Shacal2,
}

impl BlockCipherAlgorithm {
    /// Maps key-derived bytes to an algorithm like `BlockCipherAlgorithm::Pick`:
    /// slot 0 is the "default" (Twofish), giving it two chances out of 14.
    pub fn from_hint(hint: u8) -> Self {
        match hint % ALGORITHM_SELECTOR_COUNT {
            0 | 3 => Self::Twofish,
            1 => Self::Rc6,
            2 => Self::Mars,
            4 => Self::Serpent,
            5 => Self::Cast256,
            6 => Self::Idea,
            7 => Self::TripleDesEde2,
            8 => Self::Camellia,
            9 => Self::Seed,
            10 => Self::Rc5,
            11 => Self::Blowfish,
            12 => Self::Tea,
            _ => Self::Shacal2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Twofish => "Twofish",
            Self::Rc6 => "RC6",
            Self::Mars => "MARS",
            Self::Serpent => "Serpent",
            Self::Cast256 => "CAST-256",
            Self::Idea => "IDEA",
            Self::TripleDesEde2 => "3DES-EDE2",
            Self::Camellia => "Camellia",
            Self::Seed => "SEED",
            Self::Rc5 => "RC5",
            Self::Blowfish => "Blowfish",
            Self::Tea => "TEA",
            Self::Shacal2 => "SHACAL-2",
        }
    }

    /// Block size in bytes; also the IV length used by the handshake.
    pub fn block_size(self) -> usize {
        match self {
            Self::Idea | Self::TripleDesEde2 | Self::Rc5 | Self::Blowfish | Self::Tea => 8,
            Self::Shacal2 => 32,
            _ => 16,
        }
    }

    pub fn create_encryptor(self, key: &[u8]) -> Result<Box<dyn BlockEncryptor>, CryptoError> {
        let name = self.name();
        Ok(match self {
            Self::Twofish => Box::new(RustCryptoEncryptor::<twofish::Twofish>::new(name, key)?),
            Self::Rc6 => Box::new(RustCryptoEncryptor::<rc6::RC6<u32, U20, U16>>::new(name, key)?),
            Self::Mars => Box::new(MarsEncryptor::new(key)?),
            Self::Serpent => Box::new(RustCryptoEncryptor::<serpent::Serpent>::new(name, key)?),
            Self::Cast256 => Box::new(RustCryptoEncryptor::<cast6::Cast6>::new(name, key)?),
            Self::Idea => Box::new(RustCryptoEncryptor::<idea::Idea>::new(name, key)?),
            Self::TripleDesEde2 => Box::new(RustCryptoEncryptor::<des::TdesEde2>::new(name, key)?),
            Self::Camellia => Box::new(RustCryptoEncryptor::<camellia::Camellia128>::new(name, key)?),
            Self::Seed => Box::new(SeedEncryptor::new(key)?),
            Self::Rc5 => Box::new(RustCryptoEncryptor::<rc5::RC5<u32, U16, U16>>::new(name, key)?),
            Self::Blowfish => Box::new(RustCryptoEncryptor::<blowfish::Blowfish>::new(name, key)?),
            Self::Tea => Box::new(TeaEncryptor::new(key)?),
            Self::Shacal2 => Box::new(Shacal2Encryptor::new(key)?),
        })
    }
}
