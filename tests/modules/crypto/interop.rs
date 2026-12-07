//! Live interop with the original C++ cipher (run via `tools/crypto-oracle/interop.sh`).
//! The C++ side is the game client, the Rust `Cipher` is the server, and both generate
//! random keys, so this exercises the complete real-world handshake and stream encryption.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use hyunasf_crypto::{Cipher, CipherRole};

fn decode_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
#[ignore = "needs the C++ oracle binary: run tools/crypto-oracle/interop.sh"]
fn rust_server_talks_to_original_cpp_client() {
    let oracle = std::env::var("HYUNASF_CIPHER_ORACLE").expect("HYUNASF_CIPHER_ORACLE must point to the oracle binary");
    // Repeat to cover many random key pairs (and therefore many algorithm combinations).
    for round in 0..40 {
        let mut child = Command::new(&oracle).arg("interop").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut to_cpp = child.stdin.take().unwrap();
        let mut from_cpp = BufReader::new(child.stdout.take().unwrap());
        let mut read_field = |expected_tag: &str| -> Vec<u8> {
            let mut line = String::new();
            from_cpp.read_line(&mut line).unwrap();
            let (tag, value) = line.trim().split_once(' ').expect("tag and value");
            assert_eq!(tag, expected_tag);
            decode_hex(value)
        };

        // Handshake: C++ client offer -> Rust server offer.
        let client_blob = read_field("CLIENT_BLOB");
        let mut server = Cipher::new();
        let offer = server.prepare().unwrap();
        writeln!(to_cpp, "SERVER_BLOB {}", encode_hex(&offer.data)).unwrap();
        to_cpp.flush().unwrap();
        server.activate(CipherRole::Server, offer.agreed_length as usize, &client_blob).unwrap();

        // Client -> server: the Rust server must decrypt what the C++ client encrypted.
        let mut ciphertext = read_field("CIPHERTEXT");
        server.decrypt(&mut ciphertext);
        let expected: Vec<u8> = (0..300usize).map(|index| (index * 13 + 5) as u8).collect();
        assert_eq!(ciphertext, expected, "round {round}: C++ client -> Rust server");

        // Server -> client: the C++ client must decrypt what the Rust server encrypted.
        let reply: Vec<u8> = (0..500usize).map(|index| (index * 31 + round) as u8).collect();
        let mut wire = reply.clone();
        server.encrypt(&mut wire);
        writeln!(to_cpp, "CIPHERTEXT2 {}", encode_hex(&wire)).unwrap();
        to_cpp.flush().unwrap();
        assert_eq!(read_field("PLAINTEXT"), reply, "round {round}: Rust server -> C++ client");
        assert!(child.wait().unwrap().success());
    }
}
