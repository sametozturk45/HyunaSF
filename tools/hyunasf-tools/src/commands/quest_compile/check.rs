//! `quest-compile check`: compiles in memory without writing anything. Reports syntax errors (server's Lua parser),
//! `set_state` targets that are not states, invalid `define` lines and calls of functions that neither the server
//! (`quest_functions`) nor the quest defines. `--compare` also compares the result with the committed `object/` tree
//! (the verification of the compiler itself). Exits with code 1 on an error or a real difference.

use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::diff::{DiffReport, read_tree};
use super::{CompileReport, compile_from_arguments, file_argument};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::quest::compiler::tree_diff::compare_trees;
use crate::quest::loader::OBJECT_DIRECTORY;

const COMPARE_ARGUMENT: &str = "compare";

/// Paths listed per group in the comparison's text output.
const COMPARISON_LIST_LIMIT: usize = 30;

pub struct CheckCommand;

impl ToolCommand for CheckCommand {
    fn name(&self) -> &'static str {
        "check"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Kaynakları diske yazmadan derler ve hataları raporlar (hata varsa çıkış kodu 1)")
            .arg(file_argument())
            .arg(
                Arg::new(COMPARE_ARGUMENT)
                    .long(COMPARE_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Sonucu quest klasöründeki derlenmiş object/ ağacıyla karşılaştır"),
            )
            .after_help("Örnek:\n  hyunasf-tools quest-compile check\n  hyunasf-tools quest-compile check --compare --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (directory, outcome) = compile_from_arguments(arguments, context)?;
        let mut report = CompileReport::new(&directory, &outcome, None);
        if arguments.get_flag(COMPARE_ARGUMENT) {
            let committed_directory = directory.join(OBJECT_DIRECTORY);
            let difference = compare_trees(&outcome.tree.files, &read_tree(&committed_directory)?);
            report.comparison = Some(DiffReport::new("derlenen".into(), committed_directory.display().to_string(), difference, Some(COMPARISON_LIST_LIMIT)));
        }
        context.emit(&report)?;
        Ok(report.outcome())
    }
}
