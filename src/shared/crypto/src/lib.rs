//! Cryptography of the legacy packet channel, bit-compatible with the original
//! `cipher.cpp` (Crypto++ based) so the unmodified Win32 client can talk to the Rust server.
//!
//! Handshake summary:
//! 1. both sides run an unified Diffie-Hellman exchange ([`dh2`]);
//! 2. the shared secret selects two block ciphers and derives their keys/IVs ([`cipher`]);
//! 3. the whole TCP stream is then encrypted with those ciphers in CTR mode ([`ctr`]).

pub mod algorithm;
pub mod block_cipher;
pub mod cipher;
pub mod ciphers;
pub mod ctr;
pub mod dh2;
pub mod error;
pub mod sha256;

pub use cipher::{Cipher, CipherError, CipherRole, HandshakeOffer};
pub use error::CryptoError;
