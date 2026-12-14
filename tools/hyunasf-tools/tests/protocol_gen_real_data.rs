//! `protocol-gen`: generating the packet types from the original C++ headers must reproduce the committed files of the
//! protocol crate and its layout tests byte for byte. Skipped silently when the original source (`extern/legacy`) or
//! `clang++` is not there.

use std::path::{Path, PathBuf};
use std::process::Command;

use hyunasf_protocol_gen::{GenerationPaths, generate_protocol};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repository root")
}

fn clang_is_available() -> bool {
    Command::new("clang++").arg("--version").output().is_ok_and(|output| output.status.success())
}

#[test]
fn generated_protocol_matches_the_committed_files() {
    let root = repository_root();
    let mut paths = GenerationPaths::for_repository(&root);
    if !paths.server_source_directory.join("game/src/packet.h").exists() || !paths.output_directory.exists() || !clang_is_available() {
        return;
    }
    // A scratch folder of its own, so a parallel `protocol-gen` run cannot overwrite the probes mid-test.
    paths.work_directory = std::env::temp_dir().join(format!("hyunasf-protocol-gen-test-{}", std::process::id()));
    let generated = generate_protocol(&paths).unwrap();
    let _ = std::fs::remove_dir_all(&paths.work_directory);

    assert!(generated.source_files.contains_key("mod.rs") && generated.source_files.contains_key("headers.rs"));
    for (directory, files) in [(&paths.output_directory, &generated.source_files), (&paths.test_output_directory, &generated.test_files)] {
        for (file_name, content) in files {
            let committed = std::fs::read_to_string(directory.join(file_name)).unwrap_or_default();
            assert!(committed == *content, "{} differs from `hyunasf-tools protocol-gen` (refresh with --write)", directory.join(file_name).display());
        }
    }
}
