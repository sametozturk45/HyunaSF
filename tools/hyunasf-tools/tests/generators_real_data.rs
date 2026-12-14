//! `generate`: the Rust ports of the old `tools/gen-*.py` scripts must reproduce the committed generated files byte
//! for byte. Skipped silently when the original C++ source (`extern/legacy`) is not there.

use std::path::{Path, PathBuf};

use hyunasf_tools::generators::{SourceGenerator, first_different_line, registry};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repository root")
}

fn generator(name: &str) -> Box<dyn SourceGenerator> {
    registry().into_iter().find(|generator| generator.name() == name).expect("registered")
}

/// Generates `name` and compares it with its committed target.
fn assert_reproduces_committed_file(name: &str, required_input: &str) {
    let root = repository_root();
    if !root.join(required_input).exists() {
        return;
    }
    let generator = generator(name);
    let generated = generator.generate(&root).unwrap();
    let committed = std::fs::read_to_string(root.join(generator.target())).unwrap();
    assert_eq!(first_different_line(&committed, &generated), None, "{} differs from `generate {name}`", generator.target());
}

#[test]
fn experience_table_matches_the_committed_file() {
    assert_reproduces_committed_file("experience-table", "extern/legacy/server/src/Server/game/src/constants.cpp");
}

#[test]
fn client_packet_table_matches_the_committed_file() {
    assert_reproduces_committed_file("client-packet-table", "extern/legacy/server/src/Server/game/src/packet_info.cpp");
}

/// The test manifest changes whenever someone adds a test file, so only its shape is checked here (an exact compare
/// would fail other people's work in progress); `generate tests-manifest --check` gives the exact answer.
#[test]
fn tests_manifest_keeps_the_hand_written_parts() {
    let root = repository_root();
    let generated = generator("tests-manifest").generate(&root).unwrap();
    let committed = std::fs::read_to_string(root.join("tests/Cargo.toml")).unwrap();
    let marker = "# The test files live in subfolders";
    assert_eq!(generated[..generated.find(marker).unwrap()], committed[..committed.find(marker).unwrap()]);
    assert!(generated.ends_with(&committed[committed.find("[dev-dependencies]").unwrap()..]));
    assert!(generated.matches("[[test]]").count() > 10);
    assert!(!generated.contains("path = \"unit/") && !generated.contains("/common/"));
}
