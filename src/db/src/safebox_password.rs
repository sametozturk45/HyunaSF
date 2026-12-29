//! The password of a safebox as it is stored. The original kept it readable; HyunaSF keeps a salted, stretched hash
//! (decision of the user, 2026-12-29), so that nobody reads the passwords out of the database or a copy of it.
//!
//! The column holds one of three things:
//! - nothing: never set, the default password applies (the original meaning);
//! - `pbkdf2-sha256$<iterations>$<salt>$<hash>`, salt and hash in hexadecimal digits;
//! - readable text of at most six characters: a row from before, or one written by hand. The service turns these into
//!   hashes when it starts (`handlers::safebox::protect_readable_passwords`).
//!
//! Computing a hash takes a noticeable time on purpose ([`ITERATIONS`]); async code does it on a blocking thread.

use hyunasf_crypto::error::CryptoError;
use hyunasf_crypto::sha256::{is_same_digest, pbkdf2_hmac_sha256, random_digest};

/// Password every safebox starts with; a row without a stored password accepts exactly this.
pub const DEFAULT_SAFEBOX_PASSWORD: &[u8] = b"000000";
/// What a stored hash starts with. No readable password does: they have six characters at most.
pub const HASH_START: &str = "pbkdf2-sha256$";
/// About 60 ms of computing. Every hash names its own number, so this one can grow without touching stored rows.
const ITERATIONS: u32 = 100_000;
const SALT_LENGTH: usize = 16;

/// The text to store for `password`; two hashes of the same password differ.
pub fn hash(password: &[u8]) -> Result<String, CryptoError> {
    Ok(hash_with(password, &random_digest()?[..SALT_LENGTH], ITERATIONS))
}

fn hash_with(password: &[u8], salt: &[u8], iterations: u32) -> String {
    let digest = pbkdf2_hmac_sha256(password, salt, iterations);
    format!("{HASH_START}{iterations}${}${}", hexadecimal(salt), hexadecimal(&digest))
}

/// Whether `typed` is the password that is stored. Upper and lower case differ.
pub fn matches(stored: &[u8], typed: &[u8]) -> bool {
    if stored.is_empty() {
        return typed == DEFAULT_SAFEBOX_PASSWORD;
    }
    match stored.strip_prefix(HASH_START.as_bytes()) {
        None => stored == typed,
        // A damaged hash opens for nobody.
        Some(hash) => read_hash(hash).is_some_and(|(iterations, salt, digest)| is_same_digest(&pbkdf2_hmac_sha256(typed, &salt, iterations), &digest)),
    }
}

/// `<iterations>$<salt>$<hash>`.
fn read_hash(text: &[u8]) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    let mut fields = std::str::from_utf8(text).ok()?.split('$');
    let (iterations, salt, digest) = (fields.next()?.parse().ok()?, fields.next()?, fields.next()?);
    Some((iterations, bytes_of(salt)?, bytes_of(digest)?))
}

fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn bytes_of(hexadecimal: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = hexadecimal.chars().map(|digit| digit.to_digit(16).map(|value| value as u8)).collect::<Option<_>>()?;
    let (pairs, rest) = digits.as_chunks::<2>();
    rest.is_empty().then(|| pairs.iter().map(|[high, low]| high << 4 | low).collect())
}

#[cfg(test)]
#[path = "../../../tests/unit/db/safebox_password.rs"]
mod tests;
