//! `protocol-gen [--write]`: regenerates the protocol crate's packet types from the legacy C++ headers with
//! `tools/protocol-gen` (used as a library, nothing copied) and compares them with the committed files, or writes them.
//!
//! Without options the command only checks: it generates in memory and lists, per file, whether the committed copy
//! is up to date (exit code 1 when not). `--write` replaces the files. The targets are the shared protocol crate
//! (`src/shared/protocol/src/generated`) and the root test tree (`tests/unit/shared/protocol/generated`), which belong
//! to the server side, so the tool writes there only on request. Same role as the old
//! `cargo run -p hyunasf-protocol-gen -- <src/Server> <output> <test output>` call, which still works.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use hyunasf_protocol_gen::{GenerationPaths, generate_protocol, write_protocol};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::generators::first_different_line;
use crate::output::{Report, TextTable};

const WRITE_ARGUMENT: &str = "write";

pub struct ProtocolGenCommand;

/// How one generated file relates to the committed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileStatus {
    UpToDate,
    /// The committed file differs (first different line in [`FileComparison::first_different_line`]).
    Different,
    /// The generator produces the file, but it is not committed.
    Missing,
    /// A file in the generated folder that the generator no longer produces (left over, should be deleted).
    NotGenerated,
    /// Written by `--write`.
    Written,
}

impl FileStatus {
    fn label(self) -> &'static str {
        match self {
            Self::UpToDate => "güncel",
            Self::Different => "farklı",
            Self::Missing => "yok",
            Self::NotGenerated => "artık üretilmiyor",
            Self::Written => "yazıldı",
        }
    }

    fn is_problem(self) -> bool {
        !matches!(self, Self::UpToDate | Self::Written)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileComparison {
    /// Repository relative path.
    pub path: String,
    pub status: FileStatus,
    pub first_different_line: Option<usize>,
}

#[derive(Debug, Serialize)]
struct ProtocolGenReport {
    records: usize,
    enums: usize,
    layouts: usize,
    verified_constants: usize,
    files: Vec<FileComparison>,
    warnings: Vec<String>,
}

impl Report for ProtocolGenReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "clang: {} yapı, {} enum, {} yerleşim; {} sabit doğrulandı", self.records, self.enums, self.layouts, self.verified_constants)?;
        let mut table = TextTable::new(["dosya", "durum", "ilk farklı satır"]);
        for file in &self.files {
            table.add_row([file.path.clone(), file.status.label().to_string(), file.first_different_line.map(|line| line.to_string()).unwrap_or_default()]);
        }
        table.write_to(output)?;
        for warning in &self.warnings {
            writeln!(output, "uyarı: {warning}")?;
        }
        let problems = self.files.iter().filter(|file| file.status.is_problem()).count();
        if problems > 0 {
            writeln!(output, "\n{problems} dosya güncel değil (yenilemek için: hyunasf-tools protocol-gen --write)")?;
        }
        Ok(())
    }
}

/// Compares the generated files of one folder with what the folder holds (`committed`: file name -> content). Pure:
/// the caller reads the folder. Result is sorted by file name; `folder` is the repository relative folder path.
pub fn compare_folder(folder: &str, generated: &BTreeMap<String, String>, committed: &BTreeMap<String, String>) -> Vec<FileComparison> {
    let mut file_names: Vec<&String> = generated.keys().chain(committed.keys()).collect();
    file_names.sort();
    file_names.dedup();
    file_names
        .into_iter()
        .map(|file_name| {
            let (status, first_different_line) = match (generated.get(file_name), committed.get(file_name)) {
                (Some(new_content), Some(old_content)) => match first_different_line(old_content, new_content) {
                    None => (FileStatus::UpToDate, None),
                    line => (FileStatus::Different, line),
                },
                (Some(_), None) => (FileStatus::Missing, None),
                _ => (FileStatus::NotGenerated, None),
            };
            FileComparison { path: format!("{folder}/{file_name}"), status, first_different_line }
        })
        .collect()
}

/// The files of `directory` (not recursive), file name -> content. A missing folder is empty.
fn read_folder(directory: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Ok(files);
    };
    for entry in entries {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let content = std::fs::read_to_string(&path).with_context(|| format!("{} okunamadı", path.display()))?;
        files.insert(path.file_name().unwrap_or_default().to_string_lossy().into_owned(), content);
    }
    Ok(files)
}

fn relative(repository_root: &Path, path: &Path) -> String {
    path.strip_prefix(repository_root).unwrap_or(path).display().to_string()
}

impl ToolCommand for ProtocolGenCommand {
    fn name(&self) -> &'static str {
        "protocol-gen"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paket tiplerini orijinal C++ başlıklarından (clang ile) üretir ve depodakiyle karşılaştırır; --write ile yazar")
            .arg(Arg::new(WRITE_ARGUMENT).long(WRITE_ARGUMENT).action(ArgAction::SetTrue).help("Üretilen dosyaları hedef klasörlere yaz (varsayılan: yalnız karşılaştır)"))
            .after_help(
                "Girdi: extern/legacy/server/src/Server (common/*.h, game/src/packet.h)\n\
                 Hedefler: src/shared/protocol/src/generated, tests/unit/shared/protocol/generated\n\
                 Gerekli: PATH'te clang++ (ayrı program olarak çalıştırılır)\n\n\
                 Örnekler:\n  hyunasf-tools protocol-gen                 # depodaki dosyalar güncel mi? (değilse çıkış kodu 1)\n  hyunasf-tools protocol-gen --write         # yeniden üret ve yaz",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let repository_root = context.paths.repository_root();
        let paths = GenerationPaths::for_repository(repository_root);
        std::fs::create_dir_all(&paths.output_directory)?;
        std::fs::create_dir_all(&paths.test_output_directory)?;
        let generated = generate_protocol(&paths).context("paket tipleri üretilemedi")?;

        let output_folder = relative(repository_root, &paths.output_directory);
        let test_folder = relative(repository_root, &paths.test_output_directory);
        let mut files = compare_folder(&output_folder, &generated.source_files, &read_folder(&paths.output_directory)?);
        files.extend(compare_folder(&test_folder, &generated.test_files, &read_folder(&paths.test_output_directory)?));

        if arguments.get_flag(WRITE_ARGUMENT) {
            let removed = write_protocol(&paths, &generated)?;
            for file in &mut files {
                if matches!(file.status, FileStatus::Different | FileStatus::Missing) {
                    file.status = FileStatus::Written;
                    file.first_different_line = None;
                }
            }
            files.extend(removed.iter().map(|path| FileComparison { path: relative(repository_root, path), status: FileStatus::NotGenerated, first_different_line: None }));
        }

        let outcome = if files.iter().any(|file| file.status.is_problem()) { CommandOutcome::ProblemsFound } else { CommandOutcome::Success };
        context.emit(&ProtocolGenReport {
            records: generated.record_count,
            enums: generated.enum_count,
            layouts: generated.layout_count,
            verified_constants: generated.verified_constant_count,
            files,
            warnings: generated.warnings,
        })?;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries.iter().map(|(name, content)| (name.to_string(), content.to_string())).collect()
    }

    #[test]
    fn classifies_every_file_of_both_sides() {
        let generated = files(&[("a.rs", "x\n"), ("b.rs", "x\ny\n"), ("c.rs", "new\n")]);
        let committed = files(&[("a.rs", "x\n"), ("b.rs", "x\nz\n"), ("old.rs", "stale\n")]);
        let result = compare_folder("gen", &generated, &committed);
        let summary: Vec<(&str, FileStatus, Option<usize>)> = result.iter().map(|file| (file.path.as_str(), file.status, file.first_different_line)).collect();
        assert_eq!(
            summary,
            vec![
                ("gen/a.rs", FileStatus::UpToDate, None),
                ("gen/b.rs", FileStatus::Different, Some(2)),
                ("gen/c.rs", FileStatus::Missing, None),
                ("gen/old.rs", FileStatus::NotGenerated, None),
            ]
        );
    }

    #[test]
    fn only_up_to_date_and_written_files_are_fine() {
        assert!(!FileStatus::UpToDate.is_problem());
        assert!(!FileStatus::Written.is_problem());
        assert!(FileStatus::Different.is_problem());
        assert!(FileStatus::Missing.is_problem());
        assert!(FileStatus::NotGenerated.is_problem());
    }
}
