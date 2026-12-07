//! Handshake-level tests: key derivation (`Cipher::SetUp`), Diffie-Hellman agreement and
//! public key validation, checked against vectors from the original C++ implementation.

use hyunasf_crypto::dh2::{AGREED_VALUE_LENGTH, Dh2Error, Dh2KeyPairs, HANDSHAKE_DATA_LENGTH, PUBLIC_KEY_LENGTH};
use hyunasf_crypto::{Cipher, CipherError, CipherRole};

const VECTORS: &str = include_str!("vectors/cipher_vectors.txt");

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
}

fn vector_lines<'a>(kind: &'a str) -> impl Iterator<Item = Vec<&'static str>> + 'a {
    VECTORS.lines().map(|line| line.split(' ').collect::<Vec<_>>()).filter(move |fields| fields[0] == kind)
}

#[test]
fn key_derivation_matches_original_set_up() {
    let mut checked = 0;
    for fields in vector_lines("SETUP") {
        let role = if fields[1] == "1" { CipherRole::Client } else { CipherRole::Server };
        let secret = decode_hex(fields[2]);
        let (expected_encoder, expected_decoder) = (decode_hex(fields[3]), decode_hex(fields[4]));

        let mut cipher = Cipher::from_shared_secret(role, &secret).unwrap();
        // Encrypting / decrypting zeros exposes the raw keystream of each direction.
        let mut encoder_stream = vec![0u8; expected_encoder.len()];
        let mut decoder_stream = vec![0u8; expected_decoder.len()];
        cipher.encrypt(&mut encoder_stream);
        cipher.decrypt(&mut decoder_stream);
        assert_eq!(encoder_stream, expected_encoder, "encoder keystream ({role:?}) for secret {}", fields[2]);
        assert_eq!(decoder_stream, expected_decoder, "decoder keystream ({role:?}) for secret {}", fields[2]);
        checked += 1;
    }
    assert_eq!(checked, 240);
}

#[test]
fn diffie_hellman_matches_crypto_plus_plus() {
    let mut checked = 0;
    for fields in vector_lines("DH").filter(|fields| fields[1] == "agreement") {
        let [a_static, a_ephemeral, b_static, b_ephemeral] = [2, 3, 4, 5].map(|index| decode_hex(fields[index]));
        let expected_a_public = [decode_hex(fields[6]), decode_hex(fields[7])].concat();
        let expected_b_public = [decode_hex(fields[8]), decode_hex(fields[9])].concat();
        let expected_agreed = decode_hex(fields[10]);

        let party_a = Dh2KeyPairs::from_private_keys(&a_static, &a_ephemeral).unwrap();
        let party_b = Dh2KeyPairs::from_private_keys(&b_static, &b_ephemeral).unwrap();
        assert_eq!(party_a.public_blob().to_vec(), expected_a_public, "party A public blob");
        assert_eq!(party_b.public_blob().to_vec(), expected_b_public, "party B public blob");
        assert_eq!(party_a.agree(&expected_b_public).unwrap().to_vec(), expected_agreed, "A agrees with B");
        assert_eq!(party_b.agree(&expected_a_public).unwrap().to_vec(), expected_agreed, "B agrees with A");
        checked += 1;
    }
    assert_eq!(checked, 6);
}

#[test]
fn hostile_public_keys_are_rejected_like_the_original() {
    let honest = Dh2KeyPairs::from_private_keys(&[0x42; 20], &[0x17; 20]).unwrap();
    let good_blob = Dh2KeyPairs::from_private_keys(&[0x21; 20], &[0x33; 20]).unwrap().public_blob();
    let good_element = &good_blob[PUBLIC_KEY_LENGTH..];
    assert!(honest.agree(&good_blob).is_ok(), "sanity: an honest peer is accepted");

    let p = hex_to_element("B10B8F96A080E01DDE92DE5EAE5D54EC52C99FBCFB06A3C69A6A9DCA52D23B616073E28675A23D189838EF1E2EE652C013ECB4AEA906112324975C3CD49B83BFACCBDD7D90C4BD7098488E9C219A73724EFFD6FAE5644738FAA31A4FF55BCCC0A151AF5F0DC8B4BD45BF37DF365C1A65E68CFDA76D4DA708DF1FB2BC2E4A4371");
    let hostile_elements = [
        ("zero", element_from_small(0)),
        ("one", element_from_small(1)),
        ("two_not_in_subgroup", element_from_small(2)),
        ("p", p),
    ];
    // Every hostile label the original rejected must be rejected here, in either slot.
    let rejected_by_original: Vec<&str> = vector_lines("DH").filter(|f| f[1] == "hostile" && f[3] == "reject").map(|f| f[2]).collect();
    for (label, hostile) in &hostile_elements {
        assert!(rejected_by_original.contains(label), "oracle should list {label} as rejected");
        let in_static_slot = [hostile.as_slice(), good_element].concat();
        let in_ephemeral_slot = [good_element, hostile.as_slice()].concat();
        assert_eq!(honest.agree(&in_static_slot), Err(Dh2Error::InvalidPublicKey), "{label} in static slot");
        assert_eq!(honest.agree(&in_ephemeral_slot), Err(Dh2Error::InvalidPublicKey), "{label} in ephemeral slot");
    }
    assert_eq!(honest.agree(&good_blob[..HANDSHAKE_DATA_LENGTH - 1]), Err(Dh2Error::InvalidHandshakeLength(HANDSHAKE_DATA_LENGTH - 1)));
}

fn element_from_small(value: u8) -> Vec<u8> {
    let mut element = vec![0u8; PUBLIC_KEY_LENGTH];
    element[PUBLIC_KEY_LENGTH - 1] = value;
    element
}

fn hex_to_element(hex: &str) -> Vec<u8> {
    let bytes = decode_hex(hex);
    let mut element = vec![0u8; PUBLIC_KEY_LENGTH - bytes.len()];
    element.extend(bytes);
    element
}

#[test]
fn full_handshake_between_two_rust_endpoints_round_trips_a_stream() {
    let mut server = Cipher::new();
    let mut client = Cipher::new();
    let server_offer = server.prepare().unwrap();
    let client_offer = client.prepare().unwrap();
    assert_eq!(server_offer.agreed_length as usize, AGREED_VALUE_LENGTH);

    // Before activation the stream passes through untouched (handshake packets are clear text).
    let mut clear = *b"clear";
    server.encrypt(&mut clear);
    assert_eq!(&clear, b"clear");

    server.activate(CipherRole::Server, client_offer.agreed_length as usize, &client_offer.data).unwrap();
    client.activate(CipherRole::Client, server_offer.agreed_length as usize, &server_offer.data).unwrap();
    assert!(server.is_active() && client.is_active());

    // Both directions, sent in uneven pieces like TCP segments.
    let message: Vec<u8> = (0..1000u32).map(|value| (value * 7) as u8).collect();
    transfer(&message, &mut server, &mut client);
    transfer(&message, &mut client, &mut server);
}

/// Encrypts `message` with `sender` in 37 byte pieces and decrypts it with `receiver` in 91 byte pieces.
fn transfer(message: &[u8], sender: &mut Cipher, receiver: &mut Cipher) {
    let mut wire = message.to_vec();
    for chunk in wire.chunks_mut(37) {
        sender.encrypt(chunk);
    }
    assert_ne!(wire, message, "ciphertext must differ from plaintext");
    for chunk in wire.chunks_mut(91) {
        receiver.decrypt(chunk);
    }
    assert_eq!(wire, message);
}

#[test]
fn state_machine_rejects_misuse_and_resets_on_failure() {
    let mut cipher = Cipher::new();
    let peer = Dh2KeyPairs::generate().unwrap().public_blob();
    assert_eq!(cipher.activate(CipherRole::Server, AGREED_VALUE_LENGTH, &peer), Err(CipherError::NotPrepared));

    cipher.prepare().unwrap();
    assert_eq!(cipher.prepare(), Err(CipherError::AlreadyInitialised));

    // A bad agreed length aborts the handshake and discards the prepared keys (original behaviour).
    assert_eq!(cipher.activate(CipherRole::Server, 255, &peer), Err(CipherError::AgreedLengthMismatch(255)));
    assert!(!cipher.is_prepared() && !cipher.is_active());
    assert_eq!(cipher.activate(CipherRole::Server, AGREED_VALUE_LENGTH, &peer), Err(CipherError::NotPrepared));

    // Garbage peer data is a key agreement failure, also resetting the state.
    cipher.prepare().unwrap();
    let result = cipher.activate(CipherRole::Server, AGREED_VALUE_LENGTH, &[0u8; HANDSHAKE_DATA_LENGTH]);
    assert!(matches!(result, Err(CipherError::KeyAgreement(Dh2Error::InvalidPublicKey))));
    assert!(!cipher.is_prepared());
}
