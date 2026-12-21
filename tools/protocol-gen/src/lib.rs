//! Generates the protocol crate's packet types (`src/shared/protocol/src/generated`) and their layout tests
//! (`tests/unit/shared/protocol/generated`) from the legacy server headers.
//!
//! The library side of `hyunasf-protocol-gen`: [`generate_protocol`] runs clang and builds every file in memory,
//! [`write_protocol`] puts them on disk. Keeping the two apart lets `hyunasf-tools protocol-gen --check` compare the
//! result with the committed files without touching them. The original has no counterpart: the legacy server's packet
//! structs live in `game/src/packet.h` and `common/tables.h`, which this generator mirrors.
//!
//! Requires `clang++` on PATH (it is run as a separate program; nothing is linked).

mod clang;
mod emit;
mod extensions;
mod golden;
mod model;
mod naming;
mod output_paths;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub use emit::{GOLDEN_VECTORS_FILE_NAME, LAYOUT_TESTS_FILE_NAME};
pub use extensions::EXTENSION_DIRECTORY;

/// Where the generator reads and writes.
#[derive(Debug, Clone)]
pub struct GenerationPaths {
    /// The legacy server's `src/Server` folder (holds `common/`, `game/src/packet.h`, `libthecore/`).
    pub server_source_directory: PathBuf,
    /// Receives the packet types, headers, constants and `mod.rs` (`src/shared/protocol/src/generated`).
    pub output_directory: PathBuf,
    /// Receives `layout_tests.rs` and `golden_vectors.txt` (`tests/unit/shared/protocol/generated`).
    pub test_output_directory: PathBuf,
    /// HyunaSF additions to the legacy headers (`tools/protocol-gen/extensions/*.txt`, see `extensions.rs`). A missing
    /// folder means no additions.
    pub extension_directory: PathBuf,
    /// Scratch folder for the stub headers and the compiled C++ probes.
    pub work_directory: PathBuf,
}

impl GenerationPaths {
    /// The repository's standard layout below `repository_root`; the scratch folder is in the system temp folder.
    pub fn for_repository(repository_root: &Path) -> Self {
        Self {
            server_source_directory: repository_root.join("extern/legacy/server/src/Server"),
            output_directory: repository_root.join("src/shared/protocol/src/generated"),
            test_output_directory: repository_root.join("tests/unit/shared/protocol/generated"),
            extension_directory: repository_root.join(EXTENSION_DIRECTORY),
            work_directory: std::env::temp_dir().join("hyunasf-protocol-gen"),
        }
    }
}

/// Everything one generator run produced, still in memory.
#[derive(Debug, Default)]
pub struct GeneratedProtocol {
    /// File name -> content for [`GenerationPaths::output_directory`].
    pub source_files: BTreeMap<String, String>,
    /// File name -> content for [`GenerationPaths::test_output_directory`].
    pub test_files: BTreeMap<String, String>,
    /// Things the generator skipped or could not place; shown to the user, never fatal.
    pub warnings: Vec<String>,
    pub record_count: usize,
    pub enum_count: usize,
    pub layout_count: usize,
    /// Enum constants whose values clang confirmed.
    pub verified_constant_count: usize,
    /// Sections of the header extension files that were spliced in.
    pub extension_count: usize,
}

/// Runs clang over the legacy headers and builds every generated file in memory. Both output folders must exist,
/// because the generated `mod.rs` reaches the test folder through a relative `#[path]` computed from them.
pub fn generate_protocol(paths: &GenerationPaths) -> Result<GeneratedProtocol> {
    std::fs::create_dir_all(&paths.work_directory).with_context(|| format!("cannot create {}", paths.work_directory.display()))?;
    let header_extensions = extensions::load_extensions(&paths.extension_directory)?;
    let headers = clang::extract(&paths.server_source_directory, &paths.work_directory, &header_extensions).context("header extraction failed")?;

    let constants = qualified_constants(&headers);
    clang::verify_constants(&paths.work_directory, &constants)?;

    let resolved_output_directory = canonical(&paths.output_directory)?;
    let resolved_test_output_directory = canonical(&paths.test_output_directory)?;
    let layout_tests_module_path =
        output_paths::module_path_attribute(&resolved_output_directory, &resolved_test_output_directory.join(LAYOUT_TESTS_FILE_NAME))?;

    let generated = emit::generate(&headers, &paths.work_directory, &layout_tests_module_path)?;
    Ok(GeneratedProtocol {
        source_files: generated.files,
        test_files: generated.test_files,
        warnings: generated.warnings,
        record_count: headers.records.len(),
        enum_count: headers.enums.len(),
        layout_count: headers.layouts.len(),
        verified_constant_count: constants.len(),
        extension_count: header_extensions.len(),
    })
}

/// Writes a [`generate_protocol`] result into the folders of `paths`. A test file left next to the sources by an
/// earlier generator version would be unreferenced test code in the source tree, so it is removed; the removed paths
/// are returned.
pub fn write_protocol(paths: &GenerationPaths, generated: &GeneratedProtocol) -> Result<Vec<PathBuf>> {
    for (file_name, content) in &generated.source_files {
        let path = paths.output_directory.join(file_name);
        std::fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))?;
    }
    let separate_test_directory = canonical(&paths.output_directory)? != canonical(&paths.test_output_directory)?;
    let mut removed = Vec::new();
    for (file_name, content) in &generated.test_files {
        let path = paths.test_output_directory.join(file_name);
        std::fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))?;
        let stale_path = paths.output_directory.join(file_name);
        if separate_test_directory && stale_path.is_file() {
            std::fs::remove_file(&stale_path).with_context(|| format!("cannot remove stale {}", stale_path.display()))?;
            removed.push(stale_path);
        }
    }
    Ok(removed)
}

/// Every enum constant with its C++ qualified name (`namespace::Enum::NAME` for scoped enums), first spelling only.
fn qualified_constants(headers: &model::ExtractedHeaders) -> Vec<(String, i64)> {
    let mut seen_names = HashSet::new();
    headers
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
        .filter(|(qualified_name, _)| seen_names.insert(qualified_name.clone()))
        .collect()
}

fn canonical(path: &Path) -> Result<PathBuf> {
    path.canonicalize().with_context(|| format!("cannot resolve {} (the folder must exist)", path.display()))
}
