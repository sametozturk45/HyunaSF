//! `quest-compile build`: compiles the sources and writes the `object/` tree. The default output is
//! `build/quest-compile/object`; the committed tree in `data/` is only written when it is named with `--output`.
//! Nothing is written when a source fails to compile.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::{CompileReport, compile_from_arguments, file_argument};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::quest::compiler::output_tree::QuestTree;
use crate::quest::loader::OBJECT_DIRECTORY;

const OUTPUT_ARGUMENT: &str = "output";
const CLEAN_ARGUMENT: &str = "clean";

pub struct BuildCommand;

/// `build/quest-compile/object` in the repository.
fn default_output_directory(context: &ToolContext) -> PathBuf {
    context.paths.repository_root().join("build/quest-compile").join(OBJECT_DIRECTORY)
}

/// Writes every file below `directory`, creating folders as needed.
fn write_tree(tree: &QuestTree, directory: &Path) -> Result<()> {
    for (relative_path, content) in &tree.files {
        let path = directory.join(relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
        }
        std::fs::write(&path, content).with_context(|| format!("{} yazılamadı", path.display()))?;
    }
    Ok(())
}

impl ToolCommand for BuildCommand {
    fn name(&self) -> &'static str {
        "build"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("quest_list'teki kaynakları derleyip object/ ağacını yazar (hata varsa hiçbir şey yazılmaz)")
            .arg(file_argument())
            .arg(
                Arg::new(OUTPUT_ARGUMENT)
                    .long(OUTPUT_ARGUMENT)
                    .short('o')
                    .value_name("KLASÖR")
                    .help("Çıktı klasörü (varsayılan: build/quest-compile/object)"),
            )
            .arg(
                Arg::new(CLEAN_ARGUMENT)
                    .long(CLEAN_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Yazmadan önce çıktı klasörünü sil (pre_qc.py gibi; eski quest'lerin dosyaları kalmaz)"),
            )
            .after_help("Örnek:\n  hyunasf-tools quest-compile build --clean\n  hyunasf-tools quest-compile build --file systems/warehouse.quest -o build/tmp/object")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (directory, outcome) = compile_from_arguments(arguments, context)?;
        let output_directory = arguments.get_one::<String>(OUTPUT_ARGUMENT).map(PathBuf::from).unwrap_or_else(|| default_output_directory(context));
        let written = outcome.error_count() == 0;
        if written {
            if arguments.get_flag(CLEAN_ARGUMENT) && output_directory.exists() {
                std::fs::remove_dir_all(&output_directory).with_context(|| format!("{} silinemedi", output_directory.display()))?;
            }
            write_tree(&outcome.tree, &output_directory)?;
        }
        let report = CompileReport::new(&directory, &outcome, written.then(|| output_directory.display().to_string()));
        context.emit(&report)?;
        Ok(report.outcome())
    }
}
