//! Source generators (`generate <hedef>`): files of the repository that are derived from the original C++ source or
//! from the file tree, so they are never edited by hand. Rust ports of the old `tools/gen-*.py` scripts; each produces
//! byte for byte what its script produced (checked against the committed files by `generate <hedef> --check` and by
//! the integration test).
//!
//! Strategy pattern: every generator implements [`SourceGenerator`]; the command only decides where the text goes
//! (standard output, the target file, another file, or a comparison with the target).

pub mod client_packet_table;
pub mod experience_table;
pub mod tests_manifest;

use std::path::Path;

use anyhow::Result;

/// One generated file.
pub trait SourceGenerator {
    /// Sub command name (`experience-table`).
    fn name(&self) -> &'static str;

    /// One line help text (Turkish).
    fn description(&self) -> &'static str;

    /// Repository relative path of the file it regenerates.
    fn target(&self) -> &'static str;

    /// Reads the inputs below `repository_root` and returns the complete file content.
    fn generate(&self, repository_root: &Path) -> Result<String>;
}

/// Every generator, in the order `--help` lists them.
pub fn registry() -> Vec<Box<dyn SourceGenerator>> {
    vec![Box::new(experience_table::ExperienceTableGenerator), Box::new(client_packet_table::ClientPacketTableGenerator), Box::new(tests_manifest::TestsManifestGenerator)]
}

/// 1-based number of the first line where `left` and `right` differ (`None` when equal).
pub fn first_different_line(left: &str, right: &str) -> Option<usize> {
    if left == right {
        return None;
    }
    let mut left_lines = left.split_inclusive('\n');
    let mut right_lines = right.split_inclusive('\n');
    let mut line_number = 1;
    loop {
        match (left_lines.next(), right_lines.next()) {
            (Some(left_line), Some(right_line)) if left_line == right_line => line_number += 1,
            _ => return Some(line_number),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_different_line() {
        assert_eq!(first_different_line("a\nb\n", "a\nb\n"), None);
        assert_eq!(first_different_line("a\nb\n", "a\nc\n"), Some(2));
        assert_eq!(first_different_line("a\nb\n", "a\nb"), Some(2));
        assert_eq!(first_different_line("a\n", "a\nb\n"), Some(2));
    }

    #[test]
    fn generator_names_are_unique() {
        let mut names: Vec<&str> = registry().iter().map(|generator| generator.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), registry().len());
    }
}
