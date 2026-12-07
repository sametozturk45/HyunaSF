//! CTR known-answer tests: every algorithm must reproduce the ciphertext the original
//! Crypto++ based `cipher.cpp` produced (vectors from `tools/crypto-oracle`).

use hyunasf_crypto::algorithm::BlockCipherAlgorithm;
use hyunasf_crypto::ctr::CtrKeystream;

const VECTORS: &str = include_str!("vectors/cipher_vectors.txt");

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
}

/// Odd chunk sizes prove the keystream position survives across calls, as TCP reads require.
const CHUNK_SIZES: [usize; 6] = [1, 3, 7, 16, 31, 64];

fn check_selector(selector: u8) {
    let algorithm = BlockCipherAlgorithm::from_hint(selector);
    let mut checked = 0;

    for line in VECTORS.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        match fields[0] {
            "ALGO" if fields[1].parse::<u8>().unwrap() == selector => {
                assert_eq!(fields[3].parse::<usize>().unwrap(), algorithm.block_size(), "block size of {}", algorithm.name());
                assert_eq!(fields[4].parse::<usize>().unwrap(), hyunasf_crypto::algorithm::KEY_LENGTH);
            }
            "CTR" if fields[1].parse::<u8>().unwrap() == selector => {
                let (key, iv, plaintext, expected) = (decode_hex(fields[2]), decode_hex(fields[3]), decode_hex(fields[4]), decode_hex(fields[5]));

                // One shot.
                let mut keystream = CtrKeystream::new(algorithm.create_encryptor(&key).unwrap(), &iv).unwrap();
                let mut data = plaintext.clone();
                keystream.apply(&mut data);
                assert_eq!(data, expected, "{} one-shot ciphertext", algorithm.name());

                // Chunked, with a fresh keystream.
                let mut keystream = CtrKeystream::new(algorithm.create_encryptor(&key).unwrap(), &iv).unwrap();
                let mut data = plaintext.clone();
                let (mut position, mut chunk_index) = (0, 0);
                while position < data.len() {
                    let end = (position + CHUNK_SIZES[chunk_index % CHUNK_SIZES.len()]).min(data.len());
                    keystream.apply(&mut data[position..end]);
                    position = end;
                    chunk_index += 1;
                }
                assert_eq!(data, expected, "{} chunked ciphertext", algorithm.name());
                checked += 1;
            }
            _ => {}
        }
    }
    assert_eq!(checked, 3, "expected 3 CTR vectors for selector {selector}");
}

macro_rules! selector_tests {
    ($($name:ident = $selector:expr),+ $(,)?) => { $( #[test] fn $name() { check_selector($selector); } )+ };
}

selector_tests! {
    selector_00_default_twofish = 0,
    selector_01_rc6 = 1,
    selector_02_mars = 2,
    selector_03_twofish = 3,
    selector_04_serpent = 4,
    selector_05_cast256 = 5,
    selector_06_idea = 6,
    selector_07_triple_des_ede2 = 7,
    selector_08_camellia = 8,
    selector_09_seed = 9,
    selector_10_rc5 = 10,
    selector_11_blowfish = 11,
    selector_12_tea = 12,
    selector_13_shacal2 = 13,
}
