//! Path arithmetic between the two output directories of the generator.
//!
//! The generated sources go into the protocol crate (`src/shared/protocol/src/generated`) while
//! the generated tests go into the root `tests/` tree (`tests/unit/shared/protocol/generated`),
//! because source files carry no test code. The generated `mod.rs` links the two with a
//! `#[path = "..."]` attribute, which rustc resolves relative to the directory of `mod.rs`.
//! This module computes that relative path. Pure logic, no file system access.

use std::path::{Component, Path};

use anyhow::{Result, bail};

/// Returns the `#[path]` attribute value that leads from a module file inside
/// `module_directory` to `target_file`.
///
/// Both paths must be absolute and free of `.`/`..` components (canonicalized), otherwise the
/// shared prefix cannot be determined reliably. The result always uses `/` separators, which
/// rustc accepts on every platform.
pub fn module_path_attribute(module_directory: &Path, target_file: &Path) -> Result<String> {
    for path in [module_directory, target_file] {
        let is_plain = path.components().all(|component| matches!(component, Component::RootDir | Component::Prefix(_) | Component::Normal(_)));
        if !path.is_absolute() || !is_plain {
            bail!("{} must be an absolute path without `.` or `..` components", path.display());
        }
    }

    let module_components: Vec<Component> = module_directory.components().collect();
    let target_components: Vec<Component> = target_file.components().collect();
    let shared_length = module_components.iter().zip(&target_components).take_while(|(left, right)| left == right).count();
    if shared_length == 0 {
        bail!("{} and {} share no common root", module_directory.display(), target_file.display());
    }

    let mut segments: Vec<String> = vec!["..".to_string(); module_components.len() - shared_length];
    for component in &target_components[shared_length..] {
        let Some(segment) = component.as_os_str().to_str() else {
            bail!("{} is not valid UTF-8", target_file.display());
        };
        segments.push(segment.to_string());
    }
    if segments.is_empty() {
        bail!("{} is not a file below or beside {}", target_file.display(), module_directory.display());
    }
    Ok(segments.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climbs_from_the_protocol_crate_to_the_root_tests_tree() {
        let attribute = module_path_attribute(
            Path::new("/project/src/shared/protocol/src/generated"),
            Path::new("/project/tests/unit/shared/protocol/generated/layout_tests.rs"),
        )
        .unwrap();
        assert_eq!(attribute, "../../../../../tests/unit/shared/protocol/generated/layout_tests.rs");
    }

    #[test]
    fn same_directory_needs_only_the_file_name() {
        let attribute = module_path_attribute(Path::new("/project/generated"), Path::new("/project/generated/layout_tests.rs")).unwrap();
        assert_eq!(attribute, "layout_tests.rs");
    }

    #[test]
    fn descends_into_a_child_directory() {
        let attribute = module_path_attribute(Path::new("/project/generated"), Path::new("/project/generated/tests/layout_tests.rs")).unwrap();
        assert_eq!(attribute, "tests/layout_tests.rs");
    }

    #[test]
    fn rejects_relative_and_unnormalized_paths() {
        assert!(module_path_attribute(Path::new("generated"), Path::new("/project/layout_tests.rs")).is_err());
        assert!(module_path_attribute(Path::new("/project/generated"), Path::new("/project/generated/../layout_tests.rs")).is_err());
    }

    #[test]
    fn rejects_a_target_that_is_the_module_directory_itself() {
        assert!(module_path_attribute(Path::new("/project/generated"), Path::new("/project/generated")).is_err());
    }
}
