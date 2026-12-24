//! Classic theme generation: the uiscript dump -> the Rust client's theme files (`<screen>.ui` + `<screen>.css` +
//! `common.css`), used by `hyunasf-tools classic-theme`.
//!
//! What it does
//! ------------
//! `hyunasf-tools uiscript-dump` ([`crate::uiscript_dump`]) evaluates the original client's layout scripts into neutral JSON
//! (`build/uiscript-dump/`). This module turns every dumped screen into the two theme files the Rust client reads
//! (`docs/client/ui.md`, "Tema dosyaları"): the structure (`.ui`) and the style (`.css`). What the screens share goes
//! to `common.css`, which the client loads before every screen's own style file. The classic theme has to look like
//! the original client, so every part is placed absolutely and the ready made parts of the original (board, title
//! bar, thin board, slot bar, gauge ...) are rebuilt from the same pictures.
//!
//! Original counterpart
//! --------------------
//! A port of `tools/client-ui/generate-classic-theme.py`; the output is byte for byte the same apart from the
//! generator's name in the file headers. That script in turn follows `root/ui.py` (`PythonScriptLoader`, the part
//! classes) and the client source `EterPythonLib/PythonWindow.cpp` / `EterLib/GrpScreen.cpp` /
//! `PythonGridSlotWindow.cpp`.
//!
//! Rules
//! -----
//! * Source: `uiscript/` and `locale/common/ui/` dumps; a screen present in both comes from `locale/common/ui/`,
//!   unless the names table says which one the client opens.
//! * Kinds with behavior are only `text`, `button`, `slot`, `slots`, `tooltip`; everything else is a plain box with a
//!   readable kind name ([`rules`]).
//! * Ids are the original `name` in lower case with dashes ([`formatting::IdentifierRegistry`]); the names table
//!   ([`names`]) renames the screens and ids the screen logic relies on and adds the parts the scripts lack.
//! * Positions are absolute; expressions on the screen size become shares of the parent ([`screen_length`]).
//! * Whatever the theme format cannot express is still written as a plain box and counted in `_report.md`
//!   ([`report`]).
//!
//! Layout: [`python_values`] (the Python semantics the output depends on), [`screen_length`], [`formatting`],
//! [`rules`], [`pictures`], [`part`], [`translator`] (one screen), [`render`] (the files), [`names`], [`verify`]
//! (`interface_viewer`), [`report`]. This module reads the dump and runs the steps.

pub mod formatting;
pub mod names;
pub mod part;
pub mod pictures;
pub mod python_values;
pub mod render;
pub mod report;
pub mod rules;
pub mod screen_length;
pub mod translator;
pub mod verify;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

use self::names::{NameTable, NameTableError, apply_screen_names, count_helper_parts};
use self::part::Part;
use self::pictures::{PictureCatalogue, PictureSource, pictures_named_in, shared_rule_pictures};
use self::python_values::wildcard_matches;
use self::render::{CommonStylesheet, ScreenStyle, part_heading, render_structure, render_stylesheet};
use self::report::GenerationReport;
use self::rules::{pictures_in_rule_line, shared_rule};
use self::translator::ScreenTranslator;

/// How the generated files name their generator.
pub const GENERATOR_NAME: &str = "hyunasf-tools classic-theme";
/// The first line of every generated theme file carries this mark; a full run only removes files that have it.
pub const GENERATED_FILE_MARK: &str = "ÜRETİLMİŞ DOSYA";
pub const COMMON_STYLESHEET_NAME: &str = "common";
pub const COMMON_STYLESHEET_FILE_NAME: &str = "common.css";
pub const REPORT_FILE_NAME: &str = "_report.md";

/// A folder of the client's layout scripts the theme is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DumpSourceFolder {
    /// `uiscript/`: scripts the client opens by a fixed path.
    Uiscript,
    /// `locale/common/ui/`: scripts it opens through `uiScriptLocale.LOCALE_UISCRIPT_PATH`.
    LocaleCommon,
}

impl DumpSourceFolder {
    /// In order: a screen of a later folder replaces the one of an earlier folder.
    pub const ALL: [Self; 2] = [Self::Uiscript, Self::LocaleCommon];

    /// The scripts' folder in the client packs, which is also what the names table calls it.
    pub fn script_folder(self) -> &'static str {
        match self {
            Self::Uiscript => "uiscript",
            Self::LocaleCommon => "locale/common/ui",
        }
    }

    pub fn from_script_folder(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|folder| folder.script_folder() == name)
    }

    /// Where the dump keeps the scripts of this folder (those of `uiscript/` lie at its top).
    fn dump_folder(self, dump_folder: &Path) -> PathBuf {
        match self {
            Self::Uiscript => dump_folder.to_path_buf(),
            Self::LocaleCommon => dump_folder.join(self.script_folder()),
        }
    }
}

/// Screen name -> dump file. A screen in both folders comes from `locale/common/ui/`, unless the names table says which
/// one the client opens (`source`); a table that asks for a file the dump lacks is a [`NameTableError`].
/// `include_patterns`: exact names or wildcards to keep (empty: all).
pub fn collect_dump_files(dump_folder: &Path, name_table: &NameTable, include_patterns: &[String]) -> Result<BTreeMap<String, PathBuf>, NameTableError> {
    let mut screens = BTreeMap::new();
    for source_folder in DumpSourceFolder::ALL {
        let folder = source_folder.dump_folder(dump_folder);
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut file_names: Vec<String> = entries.filter_map(|entry| entry.ok()).filter_map(|entry| entry.file_name().into_string().ok()).collect();
        file_names.sort();
        for file_name in file_names {
            let Some(screen_name) = file_name.strip_suffix(".json").filter(|_| !file_name.starts_with('_')) else {
                continue;
            };
            if !include_patterns.is_empty() && !include_patterns.iter().any(|pattern| wildcard_matches(screen_name, pattern)) {
                continue;
            }
            let path = folder.join(&file_name);
            if path.is_file() {
                screens.insert(screen_name.to_string(), path);
            }
        }
    }
    for (screen_name, path) in &mut screens {
        let Some(source_folder) = name_table.for_screen(screen_name).source_folder else {
            continue;
        };
        *path = source_folder.dump_folder(dump_folder).join(format!("{screen_name}.json"));
        if !path.is_file() {
            return Err(NameTableError(format!("{screen_name}: `source` klasöründe dökümü yok: {}", source_folder.script_folder())));
        }
    }
    Ok(screens)
}

/// Whether `--include` selects a screen, by its dump name or by the name its files get.
pub fn is_included(dump_name: &str, screen_name: &str, include_patterns: &[String]) -> bool {
    include_patterns.is_empty() || include_patterns.iter().any(|pattern| wildcard_matches(dump_name, pattern) || wildcard_matches(screen_name, pattern))
}

/// Removes generated theme files of an earlier run that this (full) run did not write. Returns their names.
pub fn remove_stale_files(output_folder: &Path, written_file_names: &BTreeSet<String>) -> Result<Vec<String>> {
    let mut file_names: Vec<String> = std::fs::read_dir(output_folder)
        .with_context(|| format!("{} okunamadı", output_folder.display()))?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    file_names.sort();
    let mut removed = Vec::new();
    for file_name in file_names {
        if written_file_names.contains(&file_name) || !(file_name.ends_with(".ui") || file_name.ends_with(".css")) {
            continue;
        }
        let path = output_folder.join(&file_name);
        let Ok(content) = std::fs::read(&path) else {
            continue;
        };
        let first_line = String::from_utf8_lossy(&content).lines().next().unwrap_or_default().to_string();
        if first_line.contains(GENERATED_FILE_MARK) {
            std::fs::remove_file(&path).with_context(|| format!("{} silinemedi", path.display()))?;
            removed.push(file_name);
        }
    }
    Ok(removed)
}

/// What [`generate`] needs besides the dump files.
pub struct GenerationInput<'a> {
    pub output_folder: &'a Path,
    pub name_table: &'a NameTable,
    /// `--include` patterns (empty: every screen is written and stale files are removed).
    pub include_patterns: &'a [String],
    /// Where unknown picture sizes are read from (`None`: only what the catalogue already knows).
    pub picture_source: Option<&'a dyn PictureSource>,
}

/// One translated screen, before writing.
struct TranslatedScreen {
    screen_name: String,
    root: Part,
    style: ScreenStyle,
    source_path: String,
    included: bool,
}

/// Adds what one screen found to the run's report.
fn merge_findings(report: &mut GenerationReport, findings: GenerationReport) {
    for (target, other) in [
        (&mut report.source_types, &findings.source_types),
        (&mut report.unsupported_types, &findings.unsupported_types),
        (&mut report.unsupported_features, &findings.unsupported_features),
        (&mut report.ignored_keys, &findings.ignored_keys),
        (&mut report.skipped_types, &findings.skipped_types),
        (&mut report.inexact_positions, &findings.inexact_positions),
        (&mut report.reference_fallbacks, &findings.reference_fallbacks),
        (&mut report.missing_pictures, &findings.missing_pictures),
        (&mut report.blanked_texts, &findings.blanked_texts),
        (&mut report.notes, &findings.notes),
    ] {
        target.merge(other);
    }
    report.renamed_identifiers.extend(findings.renamed_identifiers);
    report.unnamed_identifiers.extend(findings.unnamed_identifiers);
}

/// Translates the dumped screens and writes the theme. Returns the file names of the screens written.
///
/// Every screen of `dump_files` is translated, because `common.css` depends on all of them; the include patterns only
/// limit which screens are written and reported. A names table that does not fit fails before anything is written
/// (the error is a [`names::NameTableError`]).
pub fn generate(dump_files: &BTreeMap<String, PathBuf>, pictures: &mut PictureCatalogue, input: &GenerationInput, report: &mut GenerationReport) -> Result<Vec<String>> {
    let mut windows: Vec<(String, Value, String)> = Vec::new();
    let mut unreadable = Vec::new();
    for (dump_name, dump_path) in dump_files {
        let text = std::fs::read_to_string(dump_path).with_context(|| format!("{} okunamadı", dump_path.display()))?;
        let dump: Value = serde_json::from_str(&text).with_context(|| format!("{} JSON değil", dump_path.display()))?;
        let Some(window) = dump.get("window").filter(|window| window.is_object()) else {
            unreadable.push(dump_name.clone());
            continue;
        };
        let file_name = dump_path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let source_path = dump.get("source").and_then(|source| source.get("path")).and_then(Value::as_str).map_or(file_name, str::to_string);
        windows.push((dump_name.clone(), window.clone(), source_path));
    }
    let dump_names: Vec<String> = dump_files.keys().cloned().collect();
    let screen_names: BTreeMap<String, String> = input.name_table.screen_names(&dump_names)?.into_iter().collect();
    for dump_name in &unreadable {
        if is_included(dump_name, &screen_names[dump_name], input.include_patterns) {
            report.failed_screens.push((dump_name.clone(), "dökümde `window` sözlüğü yok".to_string()));
        }
    }
    let mut named_pictures = shared_rule_pictures();
    for (_, window, _) in &windows {
        pictures_named_in(window, &mut named_pictures);
    }
    if let Some(source) = input.picture_source {
        pictures.load(&named_pictures, source)?;
    }

    let mut translated: Vec<TranslatedScreen> = Vec::new();
    for (dump_name, window, source_path) in &windows {
        let screen_name = screen_names[dump_name].clone();
        let included = is_included(dump_name, &screen_name, input.include_patterns);
        let mut translator = ScreenTranslator::new(dump_name, pictures);
        let mut root = translator.translate(window);
        let mut style = translator.take_style();
        let screen_names_entry = input.name_table.for_screen(dump_name);
        let table_identifiers = apply_screen_names(&mut root, &mut style, &screen_names_entry, dump_name)?;
        for key in &style.used_shared_rules {
            for line in &shared_rule(key).lines {
                for path in pictures_in_rule_line(line) {
                    translator.picture_size(Some(path));
                }
            }
        }
        // A screen that is not written still decides what is common; what it reports is dropped.
        if included {
            merge_findings(report, std::mem::take(&mut translator.findings));
            if screen_name != *dump_name {
                report.renamed_screens.push((dump_name.clone(), screen_name.clone()));
            }
            report.table_identifiers.extend(table_identifiers.into_iter().map(|(old, new)| (screen_name.clone(), old, new)));
            report.additional_parts.extend(
                screen_names_entry.additional_parts.iter().map(|addition| (screen_name.clone(), addition.parent.clone(), part_heading(&addition.part()))),
            );
        }
        translated.push(TranslatedScreen { screen_name, root, style, source_path: source_path.clone(), included });
    }

    let common = CommonStylesheet::from_screens(translated.iter().map(|screen| (screen.screen_name.as_str(), &screen.style)));
    std::fs::create_dir_all(input.output_folder).with_context(|| format!("{} oluşturulamadı", input.output_folder.display()))?;
    let write = |file_name: &str, content: &str| {
        let path = input.output_folder.join(file_name);
        std::fs::write(&path, content).with_context(|| format!("{} yazılamadı", path.display()))
    };
    let mut written_file_names: BTreeSet<String> = [COMMON_STYLESHEET_FILE_NAME.to_string(), REPORT_FILE_NAME.to_string()].into();
    write(COMMON_STYLESHEET_FILE_NAME, &common.render())?;
    for screen in translated.iter().filter(|screen| screen.included) {
        write(&format!("{}.ui", screen.screen_name), &render_structure(&screen.root, &screen.screen_name, &screen.source_path))?;
        write(&format!("{}.css", screen.screen_name), &render_stylesheet(&screen.root, &screen.style, &screen.screen_name, &screen.source_path, &common))?;
        written_file_names.insert(format!("{}.ui", screen.screen_name));
        written_file_names.insert(format!("{}.css", screen.screen_name));
        count_helper_parts(&screen.root, &mut report.helper_parts);
        report.screens.push(screen.screen_name.clone());
    }
    report.common = Some(common);
    if input.include_patterns.is_empty() {
        remove_stale_files(input.output_folder, &written_file_names)?;
    }
    Ok(report.screens.clone())
}
