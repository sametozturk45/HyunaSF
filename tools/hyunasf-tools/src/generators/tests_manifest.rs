//! `generate tests-manifest`: the `[[test]]` entries of `tests/Cargo.toml` from the files under `tests/`. Rust port of
//! the former `tools/gen-tests-manifest.py`; the output is byte for byte the script's.
//!
//! Cargo only finds test files directly in `tests/`, so every file in the subfolders is listed with its path. Folders
//! named `common` hold shared helpers, and `unit/` holds the unit tests the crates under `src/` compile into their own
//! modules (`#[path]`): neither are test binaries. Everything before the marker comment and from `[dev-dependencies]`
//! on is kept as it is.

use std::path::Path;

use anyhow::{Context, Result, bail};

use super::SourceGenerator;

/// The comment that starts the generated part (also its first line).
const ENTRIES_MARKER: &str = "# The test files live in subfolders";
/// The generated part ends where this section starts.
const DEV_DEPENDENCIES_SECTION: &str = "[dev-dependencies]";
/// Folder (directly under `tests/`) of the unit tests, which are no test binaries of this package.
const UNIT_TESTS_FOLDER: &str = "unit";
/// Folder name (anywhere) of shared helpers.
const COMMON_FOLDER: &str = "common";

/// One `[[test]]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestEntry {
    pub name: String,
    /// Path relative to `tests/`, `/` separated.
    pub path: String,
}

/// The entries for `test_files` (paths relative to `tests/`, as components). The order is the sorted order of the
/// paths compared component by component, like the script's `sorted(Path.rglob(...))`.
pub fn test_entries(test_files: &[Vec<String>]) -> Vec<TestEntry> {
    let mut files: Vec<&Vec<String>> = test_files.iter().filter(|parts| parts.last().is_some_and(|file| file.ends_with(".rs"))).collect();
    files.sort();
    files
        .into_iter()
        .filter(|parts| !parts.iter().any(|part| part == COMMON_FOLDER) && parts[0] != UNIT_TESTS_FOLDER)
        .map(|parts| {
            let (file, folders) = parts.split_last().expect("not empty");
            let stem = file.strip_suffix(".rs").expect("filtered");
            let name = folders.iter().map(String::as_str).chain([stem]).collect::<Vec<_>>().join("_").replace('-', "_");
            TestEntry { name, path: parts.join("/") }
        })
        .collect()
}

/// The new manifest: `current` with its generated part replaced by `entries`.
pub fn render_tests_manifest(current: &str, entries: &[TestEntry]) -> Result<String> {
    let Some(marker) = current.find(ENTRIES_MARKER) else { bail!("tests/Cargo.toml içinde '{ENTRIES_MARKER}' satırı yok") };
    let Some(section) = current.find(DEV_DEPENDENCIES_SECTION) else { bail!("tests/Cargo.toml içinde {DEV_DEPENDENCIES_SECTION} yok") };
    let mut output = String::from(&current[..marker]);
    output.push_str("# The test files live in subfolders, so every one is listed here with its path (`hyunasf-tools generate tests-manifest`).\n");
    for entry in entries {
        output.push_str(&format!("[[test]]\nname = \"{}\"\npath = \"{}\"\n\n", entry.name, entry.path));
    }
    output.push_str(&current[section..]);
    Ok(output)
}

/// Every file below `directory`, as components relative to `root`.
fn collect_files(root: &Path, directory: &Path, files: &mut Vec<Vec<String>>) -> Result<()> {
    for item in std::fs::read_dir(directory).with_context(|| format!("{} okunamadı", directory.display()))? {
        let path = item?.path();
        if path.is_dir() {
            collect_files(root, &path, files)?;
        } else {
            let relative = path.strip_prefix(root).expect("below root");
            files.push(relative.components().map(|component| component.as_os_str().to_string_lossy().into_owned()).collect());
        }
    }
    Ok(())
}

pub struct TestsManifestGenerator;

impl SourceGenerator for TestsManifestGenerator {
    fn name(&self) -> &'static str {
        "tests-manifest"
    }

    fn description(&self) -> &'static str {
        "tests/ altındaki test dosyaları -> tests/Cargo.toml [[test]] girdileri (test dosyası ekleyip silince)"
    }

    fn target(&self) -> &'static str {
        "tests/Cargo.toml"
    }

    fn generate(&self, repository_root: &Path) -> Result<String> {
        let tests_directory = repository_root.join("tests");
        let manifest_path = tests_directory.join("Cargo.toml");
        let current = std::fs::read_to_string(&manifest_path).with_context(|| format!("{} okunamadı", manifest_path.display()))?;
        let mut files = Vec::new();
        collect_files(&tests_directory, &tests_directory, &mut files)?;
        render_tests_manifest(&current, &test_entries(&files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(path: &str) -> Vec<String> {
        path.split('/').map(String::from).collect()
    }

    #[test]
    fn lists_subfolder_tests_without_helpers_and_unit_tests() {
        let files: Vec<Vec<String>> = ["player/level-up.rs", "database/boot.rs", "database/common/mod.rs", "unit/game/x.rs", "Cargo.toml", "a-b/x.rs", "a/x.rs"].iter().map(|path| parts(path)).collect();
        let entries = test_entries(&files);
        let paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        // Component order: "a" sorts before "a-b" (a plain string sort would put "a-b/x.rs" first).
        assert_eq!(paths, ["a/x.rs", "a-b/x.rs", "database/boot.rs", "player/level-up.rs"]);
        assert_eq!(entries[1].name, "a_b_x");
        assert_eq!(entries[3].name, "player_level_up");
    }

    #[test]
    fn replaces_only_the_generated_part() {
        let current = "[package]\nname = \"t\"\n\n# The test files live in subfolders, old\n[[test]]\nname = \"old\"\npath = \"old.rs\"\n\n[dev-dependencies]\nx = 1\n";
        let entries = [TestEntry { name: "a_x".to_string(), path: "a/x.rs".to_string() }];
        let text = render_tests_manifest(current, &entries).unwrap();
        assert!(text.starts_with("[package]\nname = \"t\"\n\n# The test files live in subfolders, so every one"));
        assert!(text.ends_with("[[test]]\nname = \"a_x\"\npath = \"a/x.rs\"\n\n[dev-dependencies]\nx = 1\n"));
        assert!(!text.contains("old.rs"));
        assert!(render_tests_manifest("[package]\n", &entries).is_err());
    }
}
