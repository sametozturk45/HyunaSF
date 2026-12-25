use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("invalid key length {actual} for {algorithm} (expected {expected})")]
    InvalidKeyLength { algorithm: &'static str, expected: usize, actual: usize },
    #[error("invalid IV length {actual} (expected the block size {expected})")]
    InvalidIvLength { expected: usize, actual: usize },
    #[error("the operating system gave no random bytes")]
    RandomnessUnavailable,
}
