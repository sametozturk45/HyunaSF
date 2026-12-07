//! Regenerates `src/shared/protocol/src/generated` from the legacy server headers.
//!
//! Usage: `cargo run -p hyunasf-protocol-gen -- <legacy server Server dir> <output dir> <test output dir>`
//!
//! - `<output dir>`: receives the packet types, headers, constants and `mod.rs`
//!   (`src/shared/protocol/src/generated`).
//! - `<test output dir>`: receives `layout_tests.rs` and `golden_vectors.txt`
//!   (`tests/unit/shared/protocol/generated`). Source files carry no test code, so the generated
//!   `mod.rs` reaches the tests through a `#[path]` attribute relative to `<output dir>`.
//!
//! Requires `clang++` on PATH.

mod clang;
mod emit;
mod golden;
mod model;
mod naming;
mod output_paths;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [server_source_dir, output_dir, test_output_dir] = arguments.as_slice() else {
        bail!("usage: protocol-gen <legacy src/Server dir> <output dir> <test output dir>");
    };
    let work_dir = std::env::temp_dir().join("hyunasf-protocol-gen");
    std::fs::create_dir_all(&work_dir)?;

    let headers = clang::extract(&PathBuf::from(server_source_dir), &work_dir).context("header extraction failed")?;
    eprintln!("extracted {} records, {} enums, {} layouts", headers.records.len(), headers.enums.len(), headers.layouts.len());

    let mut verified_names = std::collections::HashSet::new();
    let constants: Vec<(String, i64)> = headers
        .enums
        .iter()
        .flat_map(|enumeration| {
            enumeration.constants.iter().map(move |constant| {
                let scope = match (&enumeration.enum_name, enumeration.scoped) {
                    (Some(enum_name), true) => format!("{enum_name}::"),
                    _ => String::new(),
                };
                let namespace = enumeration.namespace.as_ref().map(|name| format!("{name}::")).unwrap_or_default();
                (format!("{namespace}{scope}{}", constant.name), constant.value)
            })
        })
        .filter(|(qualified_name, _)| verified_names.insert(qualified_name.clone()))
        .collect();
    clang::verify_constants(&work_dir, &constants)?;
    eprintln!("verified {} constants against clang", constants.len());

    // Both directories must exist before they can be canonicalized for the `#[path]` computation.
    let output_dir = PathBuf::from(output_dir);
    let test_output_dir = PathBuf::from(test_output_dir);
    std::fs::create_dir_all(&output_dir)?;
    std::fs::create_dir_all(&test_output_dir)?;
    let resolved_output_dir = output_dir.canonicalize().context("cannot resolve the output dir")?;
    let resolved_test_output_dir = test_output_dir.canonicalize().context("cannot resolve the test output dir")?;
    let layout_tests_module_path =
        output_paths::module_path_attribute(&resolved_output_dir, &resolved_test_output_dir.join(emit::LAYOUT_TESTS_FILE_NAME))?;

    let generated = emit::generate(&headers, &work_dir, &layout_tests_module_path)?;
    for (file_name, content) in &generated.files {
        std::fs::write(output_dir.join(file_name), content)?;
    }
    for (file_name, content) in &generated.test_files {
        std::fs::write(test_output_dir.join(file_name), content)?;
        // Earlier generator versions wrote the tests next to the sources; a copy left there would
        // be unreferenced test code inside the source tree, so it is removed.
        let stale_path = output_dir.join(file_name);
        if resolved_output_dir != resolved_test_output_dir && stale_path.is_file() {
            std::fs::remove_file(&stale_path).with_context(|| format!("cannot remove stale {}", stale_path.display()))?;
            eprintln!("removed stale {}", stale_path.display());
        }
    }
    for warning in &generated.warnings {
        eprintln!("warning: {warning}");
    }
    eprintln!("wrote {} files to {}", generated.files.len(), output_dir.display());
    eprintln!("wrote {} test files to {}", generated.test_files.len(), test_output_dir.display());
    Ok(())
}
