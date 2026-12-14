//! `packet-dump` / `packet-table` end to end: the commands run through the same registry and context as the binary,
//! on packets built by the game server's own packet functions (not by the tool), and their JSON output is checked.

use hyunasf_game_service::{chat, combat};
use hyunasf_tools::commands::{CommandOutcome, build_command_line, registry};
use hyunasf_tools::context::ToolContext;
use hyunasf_tools::output::OutputSink;
use hyunasf_tools::packets::hex_text::format_hex;
use serde_json::Value;

/// Runs `hyunasf-tools <arguments> --format json` and returns the outcome and the parsed JSON.
fn run_json(arguments: &[&str]) -> (CommandOutcome, Value) {
    let registry = registry();
    let command_line: Vec<&str> = ["hyunasf-tools"].into_iter().chain(arguments.iter().copied()).collect();
    let matches = build_command_line(&registry).try_get_matches_from(command_line).unwrap();
    let (name, command_arguments) = matches.subcommand().unwrap();
    let command = registry.iter().find(|command| command.name() == name).unwrap();
    let sink = OutputSink::memory();
    let context = ToolContext::from_global_arguments(Some("json"), None).unwrap().with_output_sink(sink.clone());
    let outcome = command.run(command_arguments, &context).unwrap();
    let captured = sink.take_captured().unwrap();
    (outcome, serde_json::from_slice(&captured.json).unwrap())
}

fn field<'a>(packet: &'a Value, name: &str) -> &'a str {
    packet["fields"].as_array().unwrap().iter().find(|field| field["name"] == name).unwrap_or_else(|| panic!("no {name} in {packet}"))["value"].as_str().unwrap()
}

#[test]
fn dumps_a_stream_the_game_server_sends() {
    let mut stream = chat::chat_packet(1, 42, 2, "merhaba");
    stream.extend(combat::damage_info_packet(42, 1500));
    stream.extend(combat::hit_points_change_packet(42, -1500, 300));
    stream.extend(combat::dead_packet(42));
    let hex = format_hex(&stream);

    let (outcome, report) = run_json(&["packet-dump", "-d", "gc", &hex]);
    assert_eq!(outcome, CommandOutcome::Success, "{report:#}");
    assert_eq!(report["input_bytes"], stream.len());
    let packets = report["packets"].as_array().unwrap();
    let names: Vec<&str> = packets.iter().map(|packet| packet["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Chat", "DamageInfo", "PlayerPointChange", "Dead"]);
    assert!(packets.iter().all(|packet| packet["status"] == "complete"), "{report:#}");

    assert_eq!(field(&packets[0], "id"), "42");
    assert_eq!(packets[0]["extra"], format_hex(b"merhaba"));
    assert_eq!(field(&packets[1], "damage"), "1500");
    assert_eq!(field(&packets[2], "amount"), "-1500");
    assert_eq!(field(&packets[2], "value"), "300");
    assert_eq!(field(&packets[3], "vid"), "42");
}

#[test]
fn a_cut_off_stream_reports_problems() {
    let packet = combat::dead_packet(7);
    let (outcome, report) = run_json(&["packet-dump", "-d", "server", &format_hex(&packet[..2])]);
    assert_eq!(outcome, CommandOutcome::ProblemsFound);
    assert_eq!(report["packets"][0]["status"]["truncated"]["needed"], packet.len());
}

#[test]
fn the_table_lists_both_directions() {
    let (_, client) = run_json(&["packet-table", "cg", "login"]);
    assert_eq!(client["direction"], "client-to-game");
    assert!(client["packets"].as_array().unwrap().iter().any(|packet| packet["name"] == "Login" && packet["decoded_as"] == "client_to_game::Login"));

    let (_, server) = run_json(&["packet-table", "gc", "4"]);
    assert_eq!(server["packets"][0]["name"], "Chat");
    assert_eq!(server["packets"][0]["length"]["kind"], "size-u16");
}

/// A captured game -> client direction: the clear completion packet, then packets encrypted with the connection's
/// cipher. With the shared secret (from a file) the dump decrypts and decodes them.
#[test]
fn dumps_an_encrypted_capture_with_the_shared_secret() {
    use hyunasf_crypto::{Cipher, CipherRole};
    use hyunasf_protocol::generated::common_packets::KeyAgreementCompleted;
    use hyunasf_protocol::generated::headers::game_to_client;
    use hyunasf_protocol::wire::WireCodec;

    let shared_secret: Vec<u8> = (0..hyunasf_crypto::dh2::AGREED_VALUE_LENGTH).map(|index| (index * 101 + 7) as u8).collect();
    let mut server_cipher = Cipher::from_shared_secret(CipherRole::Server, &shared_secret).unwrap();
    let mut encrypted = combat::damage_info_packet(42, 1500);
    encrypted.extend(combat::dead_packet(42));
    server_cipher.encrypt(&mut encrypted);
    let mut capture = KeyAgreementCompleted { header: game_to_client::KEY_AGREEMENT_COMPLETED, data: [0; 3] }.to_wire_bytes();
    let clear_length = capture.len();
    capture.extend(encrypted);

    let secret_file = std::env::temp_dir().join(format!("hyunasf-packet-dump-secret-{}.txt", std::process::id()));
    std::fs::write(&secret_file, format_hex(&shared_secret)).unwrap();
    let (outcome, report) = run_json(&["packet-dump", "-d", "gc", "--shared-secret-file", secret_file.to_str().unwrap(), &format_hex(&capture)]);
    let _ = std::fs::remove_file(&secret_file);

    assert_eq!(outcome, CommandOutcome::Success, "{report:#}");
    assert_eq!(report["decryption"]["encrypted_from"], clear_length);
    assert_eq!(report["decryption"]["source"], "after-activation-packet");
    let names: Vec<&str> = report["packets"].as_array().unwrap().iter().map(|packet| packet["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["KeyAgreementCompleted", "DamageInfo", "Dead"]);
    assert_eq!(field(&report["packets"][1], "damage"), "1500");
}
