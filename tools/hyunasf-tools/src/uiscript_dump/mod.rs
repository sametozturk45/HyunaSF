//! The uiscript dump: the original client's interface layout scripts (`uiscript/*.py`, `locale/common/ui/*.py`,
//! `locale/<xx>/ui/*.py`) evaluated once and written as neutral JSON, one file per script (used by `uiscript-dump`).
//!
//! The Rust port of `tools/client-ui/dump-uiscript.py`; the output files are the same byte for byte (only the
//! generator name in the report header differs). The client describes every window with a Python file that defines
//! a `window = {...}` dictionary; those files are code (`SCREEN_WIDTH - 176 - 200`, `uiScriptLocale.SOMETHING`,
//! `if app.ENABLE_...:`, helper functions). The Rust client does not embed Python, so the scripts run here in a
//! small interpreter ([`python`]) with stand-in modules:
//!
//! * `SCREEN_WIDTH` / `SCREEN_HEIGHT` stay symbolic; arithmetic on them is kept as an expression tree with its linear
//!   form (`SCREEN_WIDTH - 376` = "376 from the right edge").
//! * `uiScriptLocale.X` / `localeInfo.X` become `{"locale": "X", "module": ...}` (the key, not the text); path
//!   constants are resolved for the chosen locale.
//! * Attributes and calls of the C++ modules (`item`, `player`, `app`, `grp` ...) stay symbolic.
//! * A condition that contains a symbol is decided by `--define` values, then the feature flags read from the client
//!   source (`Locale_inc.h` + `PythonApplicationModule.cpp`), otherwise it is assumed true. Every such decision is in
//!   the report with its basis.
//! * Nothing in the dictionary is renamed, dropped or interpreted.
//!
//! Original counterpart in the client: `root/ui.py` `PythonScriptLoader.LoadScriptFile` and `root/utils.py`.
//!
//! Layout: [`source_text`] (encodings, Python 2 fixes), [`evaluation`] (one script), [`modules`] (stand-ins),
//! [`recorder`] (what happened), [`locale_catalogue`], [`client_flags`], [`serialize`] (JSON), [`report`]
//! (`_report.md` / `_index.json`), [`json_text`] (Python-identical JSON text). This file runs a whole dump.

pub mod client_flags;
pub mod evaluation;
pub mod json_text;
pub mod locale_catalogue;
pub mod modules;
pub mod python;
pub mod recorder;
pub mod report;
pub mod serialize;
pub mod source_text;
#[cfg(test)]
mod script_tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Context, Result, bail};

use self::client_flags::ClientFlagTable;
use self::evaluation::{EvaluationEnvironment, EvaluationError, HelperSource, ScriptEvaluation, ScriptEvaluator};
use self::json_text::JsonValue;
use self::locale_catalogue::{LOCALE_FILES, LocaleCatalogue, MODULE_SOURCES};
use self::python::symbolic::KnownValues;
use self::python::value::{Value, repr};
use self::recorder::{BASIS_ASSUMED, BASIS_OVERRIDE};
use self::report::{ReportOptions, RunSummary, build_report};
use self::serialize::DumpSerializer;
use self::source_text::{decode_source, parse_python2_source, strip_classes_before_first_function};
use crate::client_pack::PackCollection;
use crate::formats::glob_pattern::glob_matches;

pub const DUMP_FORMAT: &str = "hyunasf-uiscript-dump/1";
pub const INDEX_FILE_NAME: &str = "_index.json";
pub const REPORT_FILE_NAME: &str = "_report.md";
/// The client's helper module whose functions the scripts call.
pub const HELPER_MODULE_FILES: [(&str, &str); 1] = [("utils", "utils.py")];
/// Client source folder holding the flag files, relative to the repository.
pub const DEFAULT_CLIENT_SOURCE: &str = "extern/Source/Gelismis_Nidavelir2/Client Src/Client Src/Client/UserInterface";

/// Where the scripts come from: the client packs, or a folder of already extracted files.
pub trait ScriptSource {
    /// Pack paths matching a pattern (case-insensitive), without duplicates.
    fn list_paths(&self, pattern: &str) -> Vec<String>;
    /// Content of a file and the name of the pack it came from (`""` for a folder); `None` when missing.
    fn read(&self, path: &str) -> Option<(Vec<u8>, String)>;
    /// True when files come from packs (the index records the pack name).
    fn is_pack(&self) -> bool;
}

/// The client packs (client lookup order decides which copy of a path is read).
pub struct PackSource {
    collection: PackCollection,
}

impl PackSource {
    pub fn open(pack_directory: &Path) -> Result<Self> {
        Ok(Self { collection: PackCollection::open(pack_directory).with_context(|| format!("{} altındaki paketler açılamadı", pack_directory.display()))? })
    }
}

impl ScriptSource for PackSource {
    fn list_paths(&self, pattern: &str) -> Vec<String> {
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        for (_, archive) in self.collection.archives() {
            let Ok(archive) = archive else { continue };
            for entry in archive.entries() {
                if glob_matches(pattern, &entry.filename) && seen.insert(entry.filename.clone()) {
                    paths.push(entry.filename.clone());
                }
            }
        }
        paths
    }

    fn read(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let located = self.collection.find(path)?;
        let content = located.read().ok()?;
        Some((content, located.archive.name().to_string()))
    }

    fn is_pack(&self) -> bool {
        true
    }
}

/// Already extracted files in a folder (same relative paths as in the packs).
pub struct FolderSource {
    folder: PathBuf,
}

impl FolderSource {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }
}

fn walk_files(folder: &Path, relative: &str, paths: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if relative.is_empty() { name.clone() } else { format!("{relative}/{name}") };
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, &child, paths);
        } else {
            paths.push(child);
        }
    }
}

impl ScriptSource for FolderSource {
    fn list_paths(&self, pattern: &str) -> Vec<String> {
        let mut paths = Vec::new();
        walk_files(&self.folder, "", &mut paths);
        let pattern = pattern.to_lowercase();
        let mut matching: Vec<String> = paths.into_iter().filter(|path| crate::classic_theme::python_values::wildcard_matches(&path.to_lowercase(), &pattern)).collect();
        matching.sort();
        matching
    }

    fn read(&self, path: &str) -> Option<(Vec<u8>, String)> {
        std::fs::read(self.folder.join(path)).ok().map(|content| (content, String::new()))
    }

    fn is_pack(&self) -> bool {
        false
    }
}

/// A `--define NAME=VALUE` value: an integer (Python `int(text, 0)`), a float, or the text itself.
pub fn parse_define(text: &str) -> Result<(String, Value)> {
    let Some((name, value_text)) = text.split_once('=') else { bail!("AD=DEĞER biçiminde olmalı: {text}") };
    let trimmed = value_text.trim();
    let value = if let Some(integer) = parse_python_int_literal(trimmed) {
        Value::Integer(integer)
    } else if let Some(number) = parse_python_float_literal(trimmed) {
        Value::Float(number)
    } else {
        python::value::text(value_text)
    };
    Ok((name.trim().to_string(), value))
}

fn parse_python_int_literal(text: &str) -> Option<i64> {
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let lower = body.to_ascii_lowercase();
    let (radix, digits) = match lower.get(..2) {
        Some("0x") => (16, &lower[2..]),
        Some("0o") => (8, &lower[2..]),
        Some("0b") => (2, &lower[2..]),
        _ => {
            if lower.len() > 1 && lower.starts_with('0') && lower.chars().any(|character| character != '0' && character != '_') {
                return None;
            }
            (10, lower.as_str())
        }
    };
    let digits = digits.strip_prefix('_').filter(|_| radix != 10).unwrap_or(digits);
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    let value = i64::from_str_radix(&digits.replace('_', ""), radix).ok()?;
    Some(if negative { -value } else { value })
}

fn parse_python_float_literal(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let unsigned = lower.trim_start_matches(['+', '-']);
    if matches!(unsigned, "inf" | "infinity" | "nan") {
        return text.parse().ok().or(Some(if unsigned == "nan" { f64::NAN } else if lower.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }));
    }
    if unsigned.is_empty() || !unsigned.chars().all(|character| character.is_ascii_digit() || matches!(character, '.' | 'e' | '+' | '-' | '_')) {
        return None;
    }
    text.replace('_', "").parse().ok()
}

/// `uiscript/x.py` -> `x.json`; scripts from other folders keep their folder to avoid clashes.
pub fn output_relative_path(pack_path: &str) -> String {
    let stem = if pack_path.to_lowercase().ends_with(".py") { &pack_path[..pack_path.len() - 3] } else { pack_path };
    let stem = if stem.to_lowercase().starts_with("uiscript/") { &stem["uiscript/".len()..] } else { stem };
    format!("{stem}.json")
}

/// Options of one dump run.
pub struct DumpOptions {
    pub output_folder: PathBuf,
    pub include_patterns: Vec<String>,
    pub locale: String,
    /// `--define` values in the order given (a later value of the same name wins).
    pub overrides: Vec<(String, Value)>,
    /// The client source folder for the flag values; `None` = do not read flags.
    pub client_source: Option<PathBuf>,
    pub repository_root: PathBuf,
    /// Copy every file read into this folder (`--keep-sources`).
    pub keep_sources: Option<PathBuf>,
}

/// What a run produced.
pub struct DumpOutcome {
    pub summary: RunSummary,
    pub report_path: PathBuf,
}

/// Python `repr` of a `--define` value for the report.
fn define_repr(value: &Value) -> String {
    repr(value)
}

fn define_json(value: &Value) -> JsonValue {
    match value {
        Value::Integer(number) => JsonValue::Integer(*number),
        Value::Float(number) => JsonValue::Float(*number),
        other => JsonValue::text(python::value::plain_str(other)),
    }
}

/// Loads locale keys, helper modules and known values for a run.
fn build_environment(source: &dyn ScriptSource, options: &DumpOptions, flag_table: Option<&ClientFlagTable>, overrides: &BTreeMap<String, Value>, kept: &mut Vec<(String, Vec<u8>)>) -> EvaluationEnvironment {
    let mut known_values: KnownValues = flag_table.map(ClientFlagTable::known_values).unwrap_or_default();
    let undefined_flags = flag_table.map(ClientFlagTable::undefined_names).unwrap_or_default();
    for (name, value) in overrides {
        known_values.insert(name.clone(), (value.clone(), BASIS_OVERRIDE));
    }
    // Unknown means "assume true", same as every other symbolic condition.
    let use_common_locale_folder = known_values.get("app.ENABLE_LOCALE_COMMON").map_or((Value::Integer(1), BASIS_ASSUMED), |entry| entry.clone()).0;
    let use_common_locale_folder = match use_common_locale_folder {
        Value::Integer(number) => number != 0,
        Value::Float(number) => number != 0.0,
        Value::Text(text) => !text.is_empty(),
        Value::Bool(flag) => flag,
        _ => true,
    };
    let mut catalogue = LocaleCatalogue::new(&options.locale, use_common_locale_folder);
    for (template, module) in LOCALE_FILES {
        let pack_path = template.replace("{locale}", &options.locale);
        match source.read(&pack_path) {
            Some((content, _)) => {
                catalogue.add_locale_file(&pack_path, module, &content);
                kept.push((pack_path, content));
            }
            None => catalogue.missing_files.push(pack_path),
        }
    }
    for (module, file_name) in MODULE_SOURCES {
        if let Some((content, _)) = source.read(file_name) {
            catalogue.add_module_source(module, &decode_source(&content).0);
            kept.push((file_name.to_string(), content));
        }
    }
    let mut helper_sources = HashMap::new();
    for (module, file_name) in HELPER_MODULE_FILES {
        if let Some((content, _)) = source.read(file_name) {
            let helper_text = strip_classes_before_first_function(&decode_source(&content).0);
            kept.push((file_name.to_string(), content));
            if let Ok(parsed) = parse_python2_source(&helper_text) {
                helper_sources.insert(module.to_string(), HelperSource { statements: parsed.statements, source: Rc::from(parsed.source.as_str()) });
            }
        }
    }
    let registered_flags = flag_table.map(ClientFlagTable::registered_names);
    EvaluationEnvironment { locale_catalogue: Rc::new(catalogue), known_values, undefined_flags, helper_sources, registered_flags }
}

/// The JSON document written for one evaluated script.
fn build_document(pack_path: &str, pack_name: &str, evaluation: &ScriptEvaluation, catalogue: &LocaleCatalogue) -> JsonValue {
    let window = evaluation.window.as_ref().expect("documents are built for evaluated scripts");
    let mut recorder = evaluation.recorder.borrow_mut();
    let window = DumpSerializer::new(&mut recorder).serialize(window);
    let locale_keys = recorder
        .locale_counts
        .iter()
        .map(|((module, key), count)| {
            let mut entry = vec![("module".to_string(), JsonValue::text(module)), ("key".to_string(), JsonValue::text(key)), ("count".to_string(), JsonValue::Integer(i64::from(*count)))];
            entry.extend(catalogue.key_status(module, key).json_fields());
            JsonValue::Object(entry)
        })
        .collect();
    JsonValue::object([
        ("format", JsonValue::text(DUMP_FORMAT)),
        (
            "source",
            JsonValue::object([
                ("path", JsonValue::text(pack_path)),
                ("pack", JsonValue::text(pack_name)),
                ("encoding", JsonValue::optional_text(evaluation.source_encoding)),
                ("python2_fixes", JsonValue::Array(evaluation.python2_fixes.iter().map(|fix| JsonValue::text(*fix)).collect())),
            ]),
        ),
        ("window", window),
        ("branches", JsonValue::Array(recorder.branches.iter().map(recorder::BranchRecord::to_json).collect())),
        ("loose_decisions", JsonValue::Array(recorder.loose_decisions.iter().map(recorder::Decision::full_json).collect())),
        ("modules", JsonValue::Array(recorder.module_names().into_iter().map(JsonValue::Text).collect())),
        ("symbols", JsonValue::Array(recorder.symbol_counts.keys().map(JsonValue::text).collect())),
        ("locale_keys", JsonValue::Array(locale_keys)),
        ("path_constants", JsonValue::Object(recorder.path_constants.iter().map(|(name, value)| (name.clone(), JsonValue::text(value))).collect())),
        ("module_assignments", JsonValue::Array(recorder.module_assignments.iter().map(recorder::ModuleAssignment::to_json).collect())),
        ("warnings", JsonValue::Array(recorder.warnings.iter().map(recorder::Warning::to_json).collect())),
    ])
}

fn write_json(path: &Path, data: &JsonValue) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
    }
    std::fs::write(path, data.to_python_json() + "\n").with_context(|| format!("{} yazılamadı", path.display()))
}

/// Deletes dump files a previous run wrote for scripts that are no longer produced.
fn remove_stale_outputs(output_folder: &Path, current_outputs: &HashSet<String>) {
    let Ok(text) = std::fs::read_to_string(output_folder.join(INDEX_FILE_NAME)) else { return };
    let Ok(previous) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    for entry in previous.get("files").and_then(serde_json::Value::as_array).into_iter().flatten() {
        let Some(relative) = entry.get("output").and_then(serde_json::Value::as_str) else { continue };
        if relative.is_empty() || current_outputs.contains(relative) || Path::new(relative).is_absolute() || relative.contains("..") {
            continue;
        }
        let stale = output_folder.join(relative);
        if stale.is_file() {
            let _ = std::fs::remove_file(stale);
        }
    }
}

/// The default script patterns for a locale.
pub fn default_patterns(locale: &str) -> Vec<String> {
    vec!["uiscript/*.py".to_string(), "locale/common/ui/*.py".to_string(), format!("locale/{locale}/ui/*.py")]
}

/// Runs a whole dump: every matching script -> `<output>/<name>.json`, `_report.md`, `_index.json`.
pub fn run_dump(source: &dyn ScriptSource, options: &DumpOptions) -> Result<DumpOutcome> {
    let flag_table = options.client_source.as_deref().and_then(ClientFlagTable::from_source_folder);
    // A later `--define` of the same name replaces the value but keeps the first position (a Python dictionary).
    let mut ordered_overrides: Vec<(String, Value)> = Vec::new();
    for (name, value) in &options.overrides {
        match ordered_overrides.iter_mut().find(|(existing, _)| existing == name) {
            Some((_, existing)) => *existing = value.clone(),
            None => ordered_overrides.push((name.clone(), value.clone())),
        }
    }
    let overrides: BTreeMap<String, Value> = ordered_overrides.iter().cloned().collect();
    let patterns = if options.include_patterns.is_empty() { default_patterns(&options.locale) } else { options.include_patterns.clone() };
    let mut pack_paths: Vec<String> = Vec::new();
    for pattern in &patterns {
        for path in source.list_paths(pattern) {
            if !pack_paths.contains(&path) {
                pack_paths.push(path);
            }
        }
    }
    let mut kept = Vec::new();
    let environment = build_environment(source, options, flag_table.as_ref(), &overrides, &mut kept);
    if pack_paths.is_empty() {
        bail!("kalıplara uyan betik yok: {}", patterns.join(", "));
    }
    pack_paths.sort();

    let evaluator = ScriptEvaluator::new(&environment);
    let mut summary = RunSummary::default();
    let mut documents: Vec<(String, JsonValue)> = Vec::new();
    for pack_path in &pack_paths {
        let Some((content, pack_name)) = source.read(pack_path) else {
            let evaluation = ScriptEvaluation::failed(EvaluationError { type_name: "PackToolError".to_string(), message: format!("'{pack_path}' hiçbir pakette yok"), line: 0 });
            summary.add(pack_path, "", &evaluation, None, None);
            continue;
        };
        kept.push((pack_path.clone(), content.clone()));
        let evaluation = evaluator.evaluate(&content);
        let pack_name = if source.is_pack() { pack_name } else { String::new() };
        let document = evaluation.error.is_none().then(|| build_document(pack_path, &pack_name, &evaluation, &environment.locale_catalogue));
        let output = document.as_ref().map(|_| output_relative_path(pack_path));
        summary.add(pack_path, &pack_name, &evaluation, output.clone(), document.as_ref());
        if let (Some(output), Some(document)) = (output, document) {
            documents.push((output, document));
        }
    }

    if let Some(keep_folder) = &options.keep_sources {
        for (path, content) in &kept {
            let target = keep_folder.join(path.replace(':', "_"));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
            }
            std::fs::write(&target, content).with_context(|| format!("{} yazılamadı", target.display()))?;
        }
    }

    let output_folder = &options.output_folder;
    std::fs::create_dir_all(output_folder).with_context(|| format!("{} oluşturulamadı", output_folder.display()))?;
    remove_stale_outputs(output_folder, &documents.iter().map(|(output, _)| output.clone()).collect());
    for (relative, document) in &documents {
        write_json(&output_folder.join(relative), document)?;
    }

    let client_source_label = flag_table.as_ref().and(options.client_source.as_ref()).map(|folder| relative_label(folder, &options.repository_root));
    let report_options = ReportOptions {
        overrides: overrides.iter().map(|(name, value)| (name.clone(), define_repr(value))).collect(),
        client_source_label: client_source_label.clone(),
        flag_counts: flag_table.as_ref().map_or((0, 0), |table| (table.values.len(), table.undefined.len())),
        helper_modules: {
            let mut names: Vec<String> = environment.helper_sources.keys().cloned().collect();
            names.sort();
            names
        },
        locale_catalogue: &environment.locale_catalogue,
    };
    let report_path = output_folder.join(REPORT_FILE_NAME);
    std::fs::write(&report_path, build_report(&summary, &report_options) + "\n").with_context(|| format!("{} yazılamadı", report_path.display()))?;
    let index = JsonValue::object([
        ("format", JsonValue::text(DUMP_FORMAT)),
        ("locale", JsonValue::text(&options.locale)),
        ("counts", summary.counts_json()),
        ("flag_source", JsonValue::optional_text(client_source_label.as_deref())),
        ("overrides", JsonValue::Object(ordered_overrides.iter().map(|(name, value)| (name.clone(), define_json(value))).collect())),
        ("path_constants", JsonValue::Object(summary.path_constants.iter().map(|(name, value)| (name.clone(), JsonValue::text(value))).collect())),
        ("types", RunSummary::index_counts(&summary.type_counts)),
        ("keys", RunSummary::index_counts(&summary.key_counts)),
        ("symbols", RunSummary::index_counts(&summary.symbol_counts)),
        ("files", JsonValue::Array(summary.files.iter().map(report::FileEntry::to_json).collect())),
    ]);
    write_json(&output_folder.join(INDEX_FILE_NAME), &index)?;
    Ok(DumpOutcome { summary, report_path })
}

/// `os.path.relpath(folder, repository_root)` for a folder inside the repository.
fn relative_label(folder: &Path, repository_root: &Path) -> String {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let (folder, root) = (absolute(folder), absolute(repository_root));
    folder.strip_prefix(&root).map_or_else(|_| folder.display().to_string(), |relative| relative.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_paths() {
        assert_eq!(output_relative_path("uiscript/inventorywindow.py"), "inventorywindow.json");
        assert_eq!(output_relative_path("locale/common/ui/x.py"), "locale/common/ui/x.json");
    }

    #[test]
    fn define_values() {
        assert!(matches!(parse_define("app.ENABLE_X=0").unwrap(), (name, Value::Integer(0)) if name == "app.ENABLE_X"));
        assert!(matches!(parse_define("SCREEN_WIDTH=0x320").unwrap().1, Value::Integer(800)));
        assert!(matches!(parse_define("SCALE=1.5").unwrap().1, Value::Float(value) if value == 1.5));
        assert!(matches!(parse_define("NAME=abc").unwrap().1, Value::Text(text) if &*text == "abc"));
        assert!(parse_define("NOVALUE").is_err());
    }
}
