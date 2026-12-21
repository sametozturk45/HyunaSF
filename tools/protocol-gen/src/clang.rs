//! Runs clang over the legacy headers and extracts records, enums and layouts.
//!
//! The legacy server is built with `-m32` (FreeBSD i386), so `long` and pointers are
//! 4 bytes. We reproduce that ABI here and let the preprocessor resolve every
//! `#ifdef` from `CommonDefines.h`, which guarantees the generated types match the
//! feature set that is actually enabled.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::Value;

use crate::extensions::{self, HeaderExtension};
use crate::model::{EnumConstantModel, EnumModel, ExtractedHeaders, FieldModel, LayoutModel, RecordModel};

/// Stand-in for the server's `stdafx.h`, which would pull in the whole server.
const STUB_STDAFX: &str = r#"#pragma once
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <string>
#include <vector>
#include <map>
#include <set>
#include <list>
#include <deque>
#include <array>
#include <unordered_map>
#include "typedef.h"
#include "tables.h"
#include "building.h"
"#;

/// `header_extensions` are spliced into the private copy of the headers before clang runs (see `extensions.rs`).
pub fn extract(server_source_dir: &Path, work_dir: &Path, header_extensions: &[HeaderExtension]) -> Result<ExtractedHeaders> {
    let include_dir = prepare_include_dir(server_source_dir, work_dir)?;
    extensions::apply_to_include_directory(&include_dir, header_extensions).context("header extensions could not be applied")?;
    let probe = include_dir.join("probe.cpp");
    fs::write(&probe, "#include \"stdafx.h\"\n#include \"packet.h\"\n")?;

    let ast_json = run_clang(&include_dir, &probe, &["-ast-dump=json"])?;
    let layout_dump = run_clang(&include_dir, &probe, &["-fdump-record-layouts-complete"])?;

    let ast: Value = serde_json::from_slice(&ast_json).context("clang AST is not valid JSON")?;
    let mut headers = parse_ast(&ast, &include_dir)?;
    headers.layouts = parse_layouts(&String::from_utf8_lossy(&layout_dump));
    extensions::mark_extensions(&mut headers, header_extensions)?;
    Ok(headers)
}

fn prepare_include_dir(server_source_dir: &Path, work_dir: &Path) -> Result<PathBuf> {
    let include_dir = work_dir.join("inc");
    fs::create_dir_all(&include_dir)?;
    for entry in fs::read_dir(server_source_dir.join("common"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "h") {
            copy_file(&path, &include_dir.join(path.file_name().unwrap()))?;
        }
    }
    copy_file(&server_source_dir.join("game/src/packet.h"), &include_dir.join("packet.h"))?;
    copy_file(&server_source_dir.join("libthecore/include/typedef.h"), &include_dir.join("typedef.h"))?;
    fs::write(include_dir.join("stdafx.h"), STUB_STDAFX)?;
    Ok(include_dir)
}

/// Copies the content only: `fs::copy` would also carry a read-only mode over, and the header extensions rewrite
/// the copies.
fn copy_file(source: &Path, target: &Path) -> Result<()> {
    let content = fs::read(source).with_context(|| format!("cannot read {}", source.display()))?;
    fs::write(target, content).with_context(|| format!("cannot write {}", target.display()))
}

fn run_clang(include_dir: &Path, probe: &Path, extra_flags: &[&str]) -> Result<Vec<u8>> {
    let mut command = Command::new("clang++");
    command.args(["-m32", "-std=c++14", "-fsyntax-only", "-Wno-everything"]).arg(format!("-I{}", include_dir.display()));
    for flag in extra_flags {
        command.args(["-Xclang", flag]);
    }
    let output = command.arg(probe).output().context("failed to launch clang++ (is it installed?)")?;
    if !output.status.success() {
        bail!("clang++ failed:\n{}", String::from_utf8_lossy(&output.stderr));
    }
    Ok(output.stdout)
}

/// Clang's JSON AST only repeats `file` when it changes, so we track the current file
/// while walking the translation unit's top-level declarations.
/// Namespaces whose declarations are generated. Other namespaces (e.g. `ikashop`, the offline shop
/// system) belong to later slices and are added here when their port starts.
const INCLUDED_NAMESPACES: &[&str] = &["building"];

fn parse_ast(ast: &Value, include_dir: &Path) -> Result<ExtractedHeaders> {
    let include_prefix = include_dir.to_string_lossy().to_string();
    let mut headers = ExtractedHeaders::default();
    let mut current_file = String::new();
    visit_declarations(ast["inner"].as_array().context("AST has no top-level declarations")?, "", &include_prefix, &mut current_file, &mut headers)?;
    Ok(headers)
}

/// Walks a list of declarations, descending into namespaces (`namespace building { ... }` holds
/// `TLand`, `TObjectProto`, `TObject`). Struct tags are unique across namespaces in these headers,
/// so the namespace is not part of the generated name.
fn visit_declarations(declarations: &[Value], namespace: &str, include_prefix: &str, current_file: &mut String, headers: &mut ExtractedHeaders) -> Result<()> {
    for node in declarations {
        for location in [&node["loc"], &node["range"]["begin"]] {
            if let Some(file) = location["file"].as_str() {
                *current_file = file.to_string();
            }
        }
        if node["kind"] == "NamespaceDecl" {
            let name = node["name"].as_str().unwrap_or_default();
            if current_file.starts_with(include_prefix) && namespace.is_empty() && INCLUDED_NAMESPACES.contains(&name) {
                visit_declarations(node["inner"].as_array().map(Vec::as_slice).unwrap_or_default(), name, include_prefix, current_file, headers)?;
            }
            continue;
        }
        if node["kind"] == "TypedefDecl" {
            if let (Some(name), Some(target)) = (node["name"].as_str(), node["type"]["qualType"].as_str()) {
                // `building::SLand` -> `SLand`: namespaces are flattened.
                headers.typedefs.insert(name.to_string(), target.trim_start_matches("struct ").rsplit("::").next().unwrap_or(target).to_string());
            }
            continue;
        }
        if !current_file.starts_with(include_prefix) {
            continue;
        }
        match node["kind"].as_str() {
            Some("CXXRecordDecl") if node["completeDefinition"] == true && node["name"].is_string() => {
                let mut record = parse_record(node)?;
                record.namespace = (!namespace.is_empty()).then(|| namespace.to_string());
                headers.records.push(record);
            }
            Some("EnumDecl") => {
                let mut enumeration = parse_enum(node)?;
                enumeration.namespace = (!namespace.is_empty()).then(|| namespace.to_string());
                headers.enums.push(enumeration);
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_record(node: &Value) -> Result<RecordModel> {
    let tag_name = node["name"].as_str().unwrap().to_string();
    let base_tag = node["bases"][0]["type"]["qualType"].as_str().map(|name| name.trim_start_matches("struct ").to_string());
    let mut fields = Vec::new();
    for child in node["inner"].as_array().into_iter().flatten() {
        if child["kind"] != "FieldDecl" {
            continue;
        }
        if child["isBitfield"] == true {
            bail!("{tag_name}: bitfields are not supported");
        }
        let c_name = child["name"].as_str().context("unnamed field")?.to_string();
        // Prefer the desugared spelling so typedefs (BYTE, TItemPos, ...) are resolved.
        let type_spelling = child["type"]["desugaredQualType"].as_str().or(child["type"]["qualType"].as_str()).unwrap();
        let (base_type, dimensions) = split_array_type(type_spelling);
        fields.push(FieldModel { c_name, base_type, dimensions, extension_file: None });
    }
    // Packed structs carry a MaxFieldAlignmentAttr from `#pragma pack`.
    let packed = node["inner"].as_array().is_some_and(|children| children.iter().any(|child| child["kind"] == "MaxFieldAlignmentAttr"));
    Ok(RecordModel { tag_name, base_tag, fields, packed, namespace: None, extension_file: None })
}

/// `char[25]` -> (`char`, [25]); `struct SItemPos[5][2]` -> (`SItemPos`, [5, 2]).
fn split_array_type(spelling: &str) -> (String, Vec<usize>) {
    let dimension_pattern = Regex::new(r"\[(\d+)\]").unwrap();
    let dimensions = dimension_pattern.captures_iter(spelling).map(|captures| captures[1].parse().unwrap()).collect();
    let base = dimension_pattern.replace_all(spelling, "").trim().trim_start_matches("struct ").to_string();
    (base, dimensions)
}

fn parse_enum(node: &Value) -> Result<EnumModel> {
    let mut constants = Vec::new();
    let mut next_value: i64 = 0;
    for child in node["inner"].as_array().into_iter().flatten() {
        if child["kind"] != "EnumConstantDecl" {
            continue;
        }
        let name = child["name"].as_str().context("unnamed enumerator")?.to_string();
        // Enumerators without an initialiser continue counting; with an initialiser the
        // evaluated value must be found, otherwise we would silently emit wrong numbers.
        let value = match child["inner"].as_array().filter(|inner| !inner.is_empty()) {
            None => next_value,
            Some(initializer) => initializer
                .iter()
                .find_map(find_evaluated_value)
                .with_context(|| format!("enumerator {name}: initializer has no evaluated value"))?,
        };
        next_value = value + 1;
        constants.push(EnumConstantModel { name, value });
    }
    Ok(EnumModel { enum_name: node["name"].as_str().map(str::to_string), scoped: node["scopedEnumTag"].is_string(), namespace: None, constants })
}

/// The evaluated value sits on a `ConstantExpr`/literal that may be wrapped in implicit casts.
fn find_evaluated_value(expression: &Value) -> Option<i64> {
    if matches!(expression["kind"].as_str(), Some("ConstantExpr" | "IntegerLiteral" | "CharacterLiteral"))
        && let Some(value) = expression["value"].as_str().and_then(|text| text.parse::<i64>().ok())
    {
        return Some(value);
    }
    expression["inner"].as_array()?.iter().find_map(find_evaluated_value)
}

/// Independent cross-check: asks clang itself to confirm every generated constant with
/// `static_assert`. A wrong value aborts generation instead of shipping silently.
/// `constants` holds fully qualified C++ names (`EScoped::VALUE` for `enum class`).
pub fn verify_constants(work_dir: &Path, constants: &[(String, i64)]) -> Result<()> {
    let include_dir = work_dir.join("inc");
    let mut source = String::from("#include \"stdafx.h\"\n#include \"packet.h\"\n");
    for (name, value) in constants {
        source.push_str(&format!("static_assert((long long){name} == {value}LL, \"{name}\");\n"));
    }
    let check_file = include_dir.join("verify_constants.cpp");
    fs::write(&check_file, source)?;
    run_clang(&include_dir, &check_file, &[]).context("constant verification failed (a generated value disagrees with clang)")?;
    Ok(())
}

/// Parses `-fdump-record-layouts-complete` text. Only top-level fields (indent depth 1)
/// are recorded; nested struct members are indented deeper.
fn parse_layouts(dump: &str) -> std::collections::BTreeMap<String, LayoutModel> {
    let header = Regex::new(r"^\s+0 \| struct (?:\w+::)*(\w+)$").unwrap();
    let field = Regex::new(r"^\s*(\d+)(?::\d+-\d+)? \|   (\S.*?)\s(\w+)$").unwrap();
    let size = Regex::new(r"\[sizeof=(\d+),").unwrap();

    let mut layouts = std::collections::BTreeMap::new();
    let mut current: Option<(String, LayoutModel)> = None;
    for line in dump.lines() {
        if line.starts_with("*** Dumping AST Record Layout") {
            current = None;
            continue;
        }
        if let Some(captures) = header.captures(line) {
            current = Some((captures[1].to_string(), LayoutModel::default()));
            continue;
        }
        let Some((_, layout)) = current.as_mut() else { continue };
        if let Some(captures) = size.captures(line) {
            layout.size = captures[1].parse().unwrap();
            let (name, finished) = current.take().unwrap();
            layouts.insert(name, finished);
        } else if let Some(captures) = field.captures(line) {
            // Depth check: top-level members have exactly three spaces after the pipe.
            if !line.contains("(base)") {
                layout.field_offsets.insert(captures[3].to_string(), captures[1].parse().unwrap());
            }
        }
    }
    layouts
}
