//! HyunaSF additions to the legacy C++ headers ("header extensions").
//!
//! The packet types are generated from the original headers, which cannot be edited (they live in `extern/`, which
//! is never written to). Fields the port adds on purpose (e.g. the rolled random bonuses of an item, see
//! `docs/plans/apply-random.md`) are described in extension files under `tools/protocol-gen/extensions/` and spliced
//! into the generator's private *copy* of the headers before clang runs. Clang then lays the added fields out like
//! any other member, so the three verification layers (layout, constants, golden memory images) cover them too.
//! The original has no counterpart.
//!
//! File format (`*.txt`, read in file name order; ASCII only):
//!
//! ```text
//! # Comment lines start with '#' (so a body cannot hold preprocessor lines).
//! [declare after TPlayerItemAttribute]
//! typedef struct SPlayerItemApplyRandom
//! {
//!     BYTE    bType;
//! } TPlayerItemApplyRandom;
//!
//! [fields SPlayerItem after aAttr]
//!     TPlayerItemApplyRandom  aApplyRandom[ITEM_APPLY_MAX_NUM];
//! ```
//!
//! - `[declare after <struct tag>]`: C++ declarations inserted after the definition of `<struct tag>` (after the
//!   line holding its closing `};`). They inherit the `#pragma pack` in force there.
//! - `[fields <struct tag> after <field>]`: member declarations, one per line, inserted after the line declaring
//!   `<field>` inside the definition of `<struct tag>`.
//!
//! Every target must be defined exactly once in the copied headers and every anchor field must occur exactly once in
//! it; anything else stops the generator. After clang has run, [`mark_extensions`] checks that each addition really
//! reached the extracted model (an inactive `#ifdef` branch would otherwise drop it silently) and tags it, so the
//! emitted Rust says the item is an extension and where it is defined.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use regex::Regex;

use crate::model::ExtractedHeaders;

/// Where the repository keeps its extension files, relative to the repository root.
pub const EXTENSION_DIRECTORY: &str = "tools/protocol-gen/extensions";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionTarget {
    /// New declarations after the definition of the named struct.
    DeclareAfter { struct_tag: String },
    /// New members after `anchor_field` inside the named struct.
    FieldsAfter { struct_tag: String, anchor_field: String },
}

/// One `[...]` section of an extension file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderExtension {
    pub target: ExtensionTarget,
    /// C++ lines of the section, without trailing blank lines.
    pub body: Vec<String>,
    /// `<file name>:<line of the section header>`, for messages.
    pub location: String,
    /// The extension file's name, shown in the generated doc comments.
    pub file_name: String,
}

impl HeaderExtension {
    /// Struct tags a `declare` section defines (`struct SPlayerItemApplyRandom`), or the members a `fields` section adds.
    pub fn declared_names(&self) -> Result<Vec<String>> {
        match &self.target {
            ExtensionTarget::DeclareAfter { .. } => {
                let pattern = Regex::new(r"\bstruct\s+(\w+)").unwrap();
                Ok(self.body.iter().flat_map(|line| pattern.captures_iter(line).map(|captures| captures[1].to_string()).collect::<Vec<_>>()).collect())
            }
            ExtensionTarget::FieldsAfter { .. } => {
                let pattern = Regex::new(r"^\s*[\w:]+(?:\s+[\w:]+)*\s*\*?\s+(\w+)\s*(?:\[[^\]]*\]\s*)*;\s*(?://.*)?$").unwrap();
                let mut names = Vec::new();
                for line in self.body.iter().filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with("//")) {
                    let captures = pattern.captures(line).with_context(|| format!("{}: `{}` is not a single member declaration (one member per line)", self.location, line.trim()))?;
                    names.push(captures[1].to_string());
                }
                Ok(names)
            }
        }
    }

    fn struct_tag(&self) -> &str {
        match &self.target {
            ExtensionTarget::DeclareAfter { struct_tag } | ExtensionTarget::FieldsAfter { struct_tag, .. } => struct_tag,
        }
    }
}

/// Parses one extension file. Pure: `file_name` is only used in messages.
pub fn parse_extension_file(file_name: &str, text: &str) -> Result<Vec<HeaderExtension>> {
    if !text.is_ascii() {
        bail!("{file_name}: extension files must be ASCII (the headers are not UTF-8)");
    }
    let declare = Regex::new(r"^\[declare after (\w+)\]$").unwrap();
    let fields = Regex::new(r"^\[fields (\w+) after (\w+)\]$").unwrap();
    let mut extensions: Vec<HeaderExtension> = Vec::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw_line.trim_end();
        if line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let location = format!("{file_name}:{line_number}");
            let target = if let Some(captures) = declare.captures(line) {
                ExtensionTarget::DeclareAfter { struct_tag: captures[1].to_string() }
            } else if let Some(captures) = fields.captures(line) {
                ExtensionTarget::FieldsAfter { struct_tag: captures[1].to_string(), anchor_field: captures[2].to_string() }
            } else {
                bail!("{location}: unknown section `{line}` (expected `[declare after <struct>]` or `[fields <struct> after <field>]`)");
            };
            extensions.push(HeaderExtension { target, body: Vec::new(), location, file_name: file_name.to_string() });
            continue;
        }
        match extensions.last_mut() {
            Some(extension) => extension.body.push(line.to_string()),
            None if line.trim().is_empty() => {}
            None => bail!("{file_name}:{line_number}: text before the first `[...]` section"),
        }
    }
    for extension in &mut extensions {
        while extension.body.first().is_some_and(|line| line.trim().is_empty()) {
            extension.body.remove(0);
        }
        while extension.body.last().is_some_and(|line| line.trim().is_empty()) {
            extension.body.pop();
        }
        if extension.body.is_empty() {
            bail!("{}: empty section", extension.location);
        }
        if extension.declared_names()?.is_empty() {
            bail!("{}: the section declares nothing", extension.location);
        }
    }
    Ok(extensions)
}

/// Reads every `*.txt` file of `directory` in file name order. A missing folder means "no extensions".
pub fn load_extensions(directory: &Path) -> Result<Vec<HeaderExtension>> {
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<_> = fs::read_dir(directory)
        .with_context(|| format!("cannot read {}", directory.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "txt"));
    paths.sort();
    let mut extensions = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        extensions.extend(parse_extension_file(&file_name, &text)?);
    }
    Ok(extensions)
}

/// Byte range of the definition of `struct <tag> { ... }`: (start of `struct`, index just after the closing brace).
fn find_definitions(text: &str, struct_tag: &str) -> Vec<(usize, usize)> {
    let pattern = Regex::new(&format!(r"\bstruct\s+{}\s*\{{", regex::escape(struct_tag))).unwrap();
    pattern
        .find_iter(text)
        .filter_map(|found| {
            let mut depth = 0usize;
            for (offset, character) in text[found.end() - 1..].char_indices() {
                match character {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((found.start(), found.end() - 1 + offset + 1));
                        }
                    }
                    _ => {}
                }
            }
            None
        })
        .collect()
}

/// Index just after the end of the line holding `index` (after its `\n`, or the end of the text).
fn end_of_line(text: &str, index: usize) -> usize {
    text[index..].find('\n').map_or(text.len(), |offset| index + offset + 1)
}

/// Splices the extensions that target a struct defined in `text` into it. Pure. Returns the new text and, per
/// extension (same order as `extensions`), whether it was applied here. A target defined twice, or an anchor field
/// that is missing or repeated, is an error.
pub fn apply_to_header(header_name: &str, text: &str, extensions: &[HeaderExtension]) -> Result<(String, Vec<bool>)> {
    let line_ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = text.to_string();
    let mut applied = Vec::with_capacity(extensions.len());
    for extension in extensions {
        let definitions = find_definitions(&text, extension.struct_tag());
        let (start, end) = match definitions.as_slice() {
            [] => {
                applied.push(false);
                continue;
            }
            [single] => *single,
            _ => bail!("{}: struct {} is defined {} times in {header_name}", extension.location, extension.struct_tag(), definitions.len()),
        };
        let insert_at = match &extension.target {
            // After the line with the closing `}` (it carries the typedef name and `;`).
            ExtensionTarget::DeclareAfter { .. } => end_of_line(&text, end - 1),
            ExtensionTarget::FieldsAfter { anchor_field, .. } => {
                let anchor = Regex::new(&format!(r"\b{}\s*(?:\[[^\]]*\]\s*)*;", regex::escape(anchor_field))).unwrap();
                let matches: Vec<_> = anchor.find_iter(&text[start..end]).collect();
                match matches.as_slice() {
                    [found] => end_of_line(&text, start + found.start()),
                    [] => bail!("{}: struct {} in {header_name} has no field {anchor_field}", extension.location, extension.struct_tag()),
                    _ => bail!("{}: field {anchor_field} occurs {} times in struct {}", extension.location, matches.len(), extension.struct_tag()),
                }
            }
        };
        let mut insertion = String::new();
        if !text[..insert_at].ends_with('\n') {
            insertion.push_str(line_ending);
        }
        insertion.push_str(&format!("// HyunaSF header extension ({}){line_ending}", extension.location));
        for line in &extension.body {
            insertion.push_str(line);
            insertion.push_str(line_ending);
        }
        text.insert_str(insert_at, &insertion);
        applied.push(true);
    }
    Ok((text, applied))
}

/// Applies `extensions` to every `.h` file of `include_directory` (the generator's private copy of the headers).
/// Each extension must land in exactly one file.
pub fn apply_to_include_directory(include_directory: &Path, extensions: &[HeaderExtension]) -> Result<()> {
    if extensions.is_empty() {
        return Ok(());
    }
    let mut header_paths: Vec<_> = fs::read_dir(include_directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    header_paths.retain(|path| path.extension().is_some_and(|extension| extension == "h"));
    header_paths.sort();
    let mut applied_in: Vec<Vec<String>> = vec![Vec::new(); extensions.len()];
    for path in header_paths {
        // The headers are single-byte code pages, not UTF-8: map bytes to chars one to one and back.
        let original_bytes = fs::read(&path)?;
        let original: String = original_bytes.iter().map(|&byte| byte as char).collect();
        let header_name = path.file_name().unwrap().to_string_lossy().to_string();
        let (patched, applied) = apply_to_header(&header_name, &original, extensions)?;
        for (index, was_applied) in applied.into_iter().enumerate() {
            if was_applied {
                applied_in[index].push(header_name.clone());
            }
        }
        if patched != original {
            fs::write(&path, patched.chars().map(|character| character as u8).collect::<Vec<u8>>())?;
        }
    }
    for (extension, headers) in extensions.iter().zip(&applied_in) {
        match headers.as_slice() {
            [_] => {}
            [] => bail!("{}: struct {} is not defined in the legacy headers", extension.location, extension.struct_tag()),
            _ => bail!("{}: struct {} is defined in several headers ({})", extension.location, extension.struct_tag(), headers.join(", ")),
        }
    }
    Ok(())
}

/// Checks that every extension reached the extracted model and tags the added records and fields with the
/// extension file they come from. A section dropped by an inactive `#ifdef` branch is an error.
pub fn mark_extensions(headers: &mut ExtractedHeaders, extensions: &[HeaderExtension]) -> Result<()> {
    for extension in extensions {
        let names = extension.declared_names()?;
        match &extension.target {
            ExtensionTarget::DeclareAfter { .. } => {
                for name in &names {
                    let record = headers.records.iter_mut().find(|record| record.tag_name == *name);
                    let Some(record) = record else { bail!("{}: struct {name} did not reach clang's output (inactive #ifdef?)", extension.location) };
                    record.extension_file = Some(extension.file_name.clone());
                }
            }
            ExtensionTarget::FieldsAfter { struct_tag, anchor_field } => {
                let record = headers.records.iter_mut().find(|record| record.tag_name == *struct_tag);
                let Some(record) = record else { bail!("{}: struct {struct_tag} did not reach clang's output", extension.location) };
                let Some(anchor_index) = record.fields.iter().position(|field| field.c_name == *anchor_field) else {
                    bail!("{}: field {anchor_field} of {struct_tag} did not reach clang's output (inactive #ifdef?)", extension.location)
                };
                for (offset, name) in names.iter().enumerate() {
                    match record.fields.get_mut(anchor_index + 1 + offset) {
                        Some(field) if field.c_name == *name => field.extension_file = Some(extension.file_name.clone()),
                        _ => bail!("{}: field {name} is not right after {anchor_field} in clang's view of {struct_tag}", extension.location),
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "# comment\n[declare after TAttribute]\ntypedef struct SExtra\n{\n\tBYTE\tbType;\n} TExtra;\n\n[fields SItem after aAttr]\n\tTExtra\taExtra[3];\n\tshort\tsMore;\n";

    #[test]
    fn sections_are_parsed_with_their_targets_and_bodies() {
        let extensions = parse_extension_file("example.txt", EXAMPLE).unwrap();
        assert_eq!(extensions.len(), 2);
        assert_eq!(extensions[0].target, ExtensionTarget::DeclareAfter { struct_tag: "TAttribute".into() });
        assert_eq!(extensions[0].location, "example.txt:2");
        assert_eq!(extensions[0].declared_names().unwrap(), ["SExtra"]);
        assert_eq!(extensions[1].target, ExtensionTarget::FieldsAfter { struct_tag: "SItem".into(), anchor_field: "aAttr".into() });
        assert_eq!(extensions[1].declared_names().unwrap(), ["aExtra", "sMore"]);
    }

    #[test]
    fn malformed_files_are_rejected() {
        assert!(parse_extension_file("a.txt", "int x;\n").is_err(), "text before a section");
        assert!(parse_extension_file("a.txt", "[patch Foo]\nint x;\n").is_err(), "unknown section");
        assert!(parse_extension_file("a.txt", "[fields Foo after bar]\n\n").is_err(), "empty section");
        assert!(parse_extension_file("a.txt", "[fields Foo after bar]\nint x; int y;\n").is_err(), "two members on one line");
        assert!(parse_extension_file("a.txt", "[fields Foo after bar]\nint \u{e7};\n").is_err(), "non-ASCII");
    }

    const HEADER: &str = "typedef struct TAttribute\r\n{\r\n\tBYTE\tbType;\r\n} TAttribute;\r\n\r\nstruct SItem\r\n{\r\n\tDWORD\tvnum;\r\n\tTAttribute aAttr[7];\r\n\tDWORD\tlook;\r\n};\r\n";

    #[test]
    fn declarations_and_fields_are_spliced_in_with_the_header_line_endings() {
        let extensions = parse_extension_file("example.txt", EXAMPLE).unwrap();
        let (patched, applied) = apply_to_header("tables.h", HEADER, &extensions).unwrap();
        assert_eq!(applied, [true, true]);
        let expected = "typedef struct TAttribute\r\n{\r\n\tBYTE\tbType;\r\n} TAttribute;\r\n\
            // HyunaSF header extension (example.txt:2)\r\ntypedef struct SExtra\r\n{\r\n\tBYTE\tbType;\r\n} TExtra;\r\n\
            \r\nstruct SItem\r\n{\r\n\tDWORD\tvnum;\r\n\tTAttribute aAttr[7];\r\n\
            // HyunaSF header extension (example.txt:8)\r\n\tTExtra\taExtra[3];\r\n\tshort\tsMore;\r\n\tDWORD\tlook;\r\n};\r\n";
        assert_eq!(patched, expected);
    }

    #[test]
    fn a_header_without_the_target_is_left_alone() {
        let extensions = parse_extension_file("a.txt", "[fields SOther after aAttr]\nint x;\n").unwrap();
        let (patched, applied) = apply_to_header("tables.h", HEADER, &extensions).unwrap();
        assert_eq!((patched.as_str(), applied.as_slice()), (HEADER, [false].as_slice()));
    }

    #[test]
    fn a_missing_or_repeated_anchor_and_a_doubly_defined_target_are_errors() {
        let missing = parse_extension_file("a.txt", "[fields SItem after aNothing]\nint x;\n").unwrap();
        assert!(apply_to_header("tables.h", HEADER, &missing).is_err());
        let repeated = "struct SItem\n{\n#ifdef A\n\tint aAttr;\n#else\n\tshort aAttr;\n#endif\n};\n";
        let extension = parse_extension_file("a.txt", "[fields SItem after aAttr]\nint x;\n").unwrap();
        assert!(apply_to_header("tables.h", repeated, &extension).is_err());
        let twice = format!("{HEADER}{HEADER}");
        assert!(apply_to_header("tables.h", &twice, &extension).is_err());
    }

    #[test]
    fn the_committed_extension_files_parse() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("extensions");
        let extensions = load_extensions(&directory).unwrap();
        let random_bonus_targets: Vec<&str> = extensions.iter().filter(|extension| extension.file_name == "item_apply_random.txt").map(HeaderExtension::struct_tag).collect();
        assert_eq!(
            random_bonus_targets,
            ["TPlayerItemAttribute", "SPlayerItem", "SIShopData", "TPacketGCItemDelDeprecated", "packet_item_set", "packet_item_update", "SEquipmentItemSet", "TSwitchbotUpdateItem"]
        );
    }

    #[test]
    fn an_anchor_inside_a_nested_name_is_not_mistaken_for_the_field() {
        let header = "struct SItem\n{\n\tint aAttrCount;\n\tint aAttr;\n};\n";
        let extension = parse_extension_file("a.txt", "[fields SItem after aAttr]\nint x;\n").unwrap();
        let (patched, _) = apply_to_header("tables.h", header, &extension).unwrap();
        assert!(patched.contains("\tint aAttr;\n// HyunaSF header extension (a.txt:1)\nint x;\n};"));
    }
}
