//! Compares two compiled quest trees (`quest-compile diff`): which files only one side has, which differ, and whether a
//! difference is only white space (same words in the same order) or real.

use std::collections::BTreeMap;

use serde::Serialize;

/// How two files with the same path compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDifference {
    /// Only spaces / line breaks differ.
    WhiteSpaceOnly,
    /// The words differ.
    Content,
}

/// A differing file and the first line where the sides part (1-based, counted on the left side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DifferingFile {
    pub path: String,
    pub difference: FileDifference,
    pub first_differing_line: usize,
}

/// The result of comparing two trees.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TreeDifference {
    pub identical_count: usize,
    pub only_left: Vec<String>,
    pub only_right: Vec<String>,
    pub differing: Vec<DifferingFile>,
}

impl TreeDifference {
    /// No missing file and no content difference (white space differences are tolerated).
    pub fn is_equivalent(&self) -> bool {
        self.only_left.is_empty() && self.only_right.is_empty() && self.differing.iter().all(|file| file.difference == FileDifference::WhiteSpaceOnly)
    }

    /// Byte for byte the same.
    pub fn is_identical(&self) -> bool {
        self.only_left.is_empty() && self.only_right.is_empty() && self.differing.is_empty()
    }
}

/// Compares `left` with `right` (relative path -> content).
pub fn compare_trees(left: &BTreeMap<String, Vec<u8>>, right: &BTreeMap<String, Vec<u8>>) -> TreeDifference {
    let mut difference = TreeDifference::default();
    for (path, left_content) in left {
        match right.get(path) {
            None => difference.only_left.push(path.clone()),
            Some(right_content) if right_content == left_content => difference.identical_count += 1,
            Some(right_content) => difference.differing.push(DifferingFile {
                path: path.clone(),
                difference: if words(left_content).eq(words(right_content)) { FileDifference::WhiteSpaceOnly } else { FileDifference::Content },
                first_differing_line: first_differing_line(left_content, right_content),
            }),
        }
    }
    difference.only_right = right.keys().filter(|path| !left.contains_key(*path)).cloned().collect();
    difference
}

fn words(content: &[u8]) -> impl Iterator<Item = &[u8]> {
    content.split(u8::is_ascii_whitespace).filter(|word| !word.is_empty())
}

fn first_differing_line(left: &[u8], right: &[u8]) -> usize {
    let common_prefix = left.iter().zip(right).take_while(|(left, right)| left == right).count();
    1 + left[..common_prefix].iter().filter(|byte| **byte == b'\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        files.iter().map(|(path, content)| (path.to_string(), content.as_bytes().to_vec())).collect()
    }

    #[test]
    fn differences_are_classified() {
        let left = tree(&[("same", "a b"), ("space", "a  b\n"), ("other", "a\nb\nc"), ("left", "")]);
        let right = tree(&[("same", "a b"), ("space", "a b"), ("other", "a\nb\nd"), ("right", "")]);
        let difference = compare_trees(&left, &right);
        assert_eq!(difference.identical_count, 1);
        assert_eq!(difference.only_left, ["left"]);
        assert_eq!(difference.only_right, ["right"]);
        assert_eq!(
            difference.differing,
            vec![
                DifferingFile { path: "other".into(), difference: FileDifference::Content, first_differing_line: 3 },
                DifferingFile { path: "space".into(), difference: FileDifference::WhiteSpaceOnly, first_differing_line: 1 },
            ]
        );
        assert!(!difference.is_equivalent());
        assert!(compare_trees(&tree(&[("a", "x  y")]), &tree(&[("a", "x y")])).is_equivalent());
    }
}
