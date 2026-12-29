//! Unit tests of `src/shared/crypto/src/sha256.rs`; compiled into that module as its `tests` child.

use super::*;

fn hexadecimal(digest: &Digest) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Test messages of FIPS 180-4 (and lengths around the padding border).
#[test]
fn the_hash_matches_the_published_examples() {
    assert_eq!(hexadecimal(&sha256(&[])), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hexadecimal(&sha256(&[b"abc"])), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(hexadecimal(&sha256(&[b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"])), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(hexadecimal(&sha256(&[&[b'a'; 1_000_000]])), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn the_parts_of_a_message_are_hashed_as_one() {
    assert_eq!(sha256(&[b"a", b"", b"bc"]), sha256(&[b"abc"]));
}

/// Test cases 1, 2 and 6 of RFC 4231.
#[test]
fn the_authentication_code_matches_the_published_examples() {
    assert_eq!(hexadecimal(&hmac_sha256(&[0x0b; 20], &[b"Hi There"])), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    assert_eq!(hexadecimal(&hmac_sha256(b"Jefe", &[b"what do ya want ", b"for nothing?"])), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    assert_eq!(hexadecimal(&hmac_sha256(&[0xaa; 131], &[b"Test Using Larger Than Block-Size Key - Hash Key First"])), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
}

/// The PBKDF2-HMAC-SHA-256 results of the RFC 6070 inputs, cut to the first block.
#[test]
fn the_stretched_password_matches_the_published_examples() {
    assert_eq!(hexadecimal(&pbkdf2_hmac_sha256(b"password", b"salt", 1)), "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
    assert_eq!(hexadecimal(&pbkdf2_hmac_sha256(b"password", b"salt", 2)), "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43");
    assert_eq!(hexadecimal(&pbkdf2_hmac_sha256(b"password", b"salt", 4096)), "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a");
}

#[test]
fn codes_are_the_same_only_when_every_byte_is() {
    let code = sha256(&[b"abc"]);
    let mut other = code;
    assert!(is_same_digest(&code, &other));
    other[31] ^= 1;
    assert!(!is_same_digest(&code, &other));
}

#[test]
fn random_numbers_do_not_repeat() {
    assert_ne!(random_digest().unwrap(), random_digest().unwrap());
}
