//! Regenerates `src/shared/protocol/src/generated` from the legacy server headers.
//!
//! Usage: `cargo run -p hyunasf-protocol-gen -- <legacy server Server dir> <output dir> <test output dir>`
//! (the same as `hyunasf-tools protocol-gen --write`, which fills in the repository's folders).
//!
//! - `<output dir>`: receives the packet types, headers, constants and `mod.rs`
//!   (`src/shared/protocol/src/generated`).
//! - `<test output dir>`: receives `layout_tests.rs` and `golden_vectors.txt`
//!   (`tests/unit/shared/protocol/generated`). Source files carry no test code, so the generated
//!   `mod.rs` reaches the tests through a `#[path]` attribute relative to `<output dir>`.
//!
//! Requires `clang++` on PATH. The work itself is in the library (`lib.rs`).

use std::path::PathBuf;

use anyhow::{Result, bail};
use hyunasf_protocol_gen::{GenerationPaths, generate_protocol, write_protocol};

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [server_source_dir, output_dir, test_output_dir] = arguments.as_slice() else {
        bail!("usage: protocol-gen <legacy src/Server dir> <output dir> <test output dir>");
    };
    let paths = GenerationPaths {
        server_source_directory: PathBuf::from(server_source_dir),
        output_directory: PathBuf::from(output_dir),
        test_output_directory: PathBuf::from(test_output_dir),
        // The extension files belong to this crate: `tools/protocol-gen/extensions`.
        extension_directory: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/extensions")),
        work_directory: std::env::temp_dir().join("hyunasf-protocol-gen"),
    };
    std::fs::create_dir_all(&paths.output_directory)?;
    std::fs::create_dir_all(&paths.test_output_directory)?;

    let generated = generate_protocol(&paths)?;
    eprintln!("extracted {} records, {} enums, {} layouts", generated.record_count, generated.enum_count, generated.layout_count);
    eprintln!("verified {} constants against clang", generated.verified_constant_count);
    eprintln!("applied {} header extension sections", generated.extension_count);
    for removed in write_protocol(&paths, &generated)? {
        eprintln!("removed stale {}", removed.display());
    }
    for warning in &generated.warnings {
        eprintln!("warning: {warning}");
    }
    eprintln!("wrote {} files to {}", generated.source_files.len(), paths.output_directory.display());
    eprintln!("wrote {} test files to {}", generated.test_files.len(), paths.test_output_directory.display());
    Ok(())
}
