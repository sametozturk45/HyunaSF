//! `quest-compile`: the Rust replacement of the original quest compiler (`pre_qc.py` + `qc`), see
//! [`crate::quest::compiler`].
//!
//! Sub commands (each a [`ToolCommand`]):
//! * `build` – compiles `quest_list` into an `object/` tree (default `build/quest-compile/object`);
//! * `check` – compiles in memory only: syntax errors, unknown states, undeclared functions; with `--compare` also
//!   compares the result with the committed `object/` tree;
//! * `diff`  – compares two compiled trees.

mod build;
mod check;
mod diff;

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::quest::compiler::lua_check::LuaSyntaxChecker;
use crate::quest::compiler::{CompileOutcome, CompileProblem, CompiledSourceSummary, compile_sources};
use crate::quest::loader::{read_quest_function_list, read_quest_list, read_quest_sources};

/// `--quest-dir`, shared by the sub commands.
const QUEST_DIRECTORY_ARGUMENT: &str = "quest-dir";
/// `--file`: compile only these `quest_list` entries.
const FILE_ARGUMENT: &str = "file";

pub struct QuestCompileCommand;

fn sub_commands() -> Vec<Box<dyn ToolCommand>> {
    vec![Box::new(build::BuildCommand), Box::new(check::CheckCommand), Box::new(diff::DiffCommand)]
}

impl ToolCommand for QuestCompileCommand {
    fn name(&self) -> &'static str {
        "quest-compile"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("Quest kaynaklarını (.quest) sunucunun yüklediği object/ ağacına derler (orijinal qc + pre_qc.py'nin Rust karşılığı)")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(
                Arg::new(QUEST_DIRECTORY_ARGUMENT)
                    .long(QUEST_DIRECTORY_ARGUMENT)
                    .global(true)
                    .value_name("KLASÖR")
                    .help("quest klasörü: quest_list, quest_functions ve kaynaklar (varsayılan: data/server/locale/quest)"),
            )
            .after_help(
                "Örnekler:\n  hyunasf-tools quest-compile check --compare\n  hyunasf-tools quest-compile build --clean\n  hyunasf-tools quest-compile build --file systems/warehouse.quest --output build/tmp/object\n  hyunasf-tools quest-compile diff build/quest-compile/object data/server/locale/quest/object",
            );
        sub_commands().iter().fold(command, |command, sub_command| command.subcommand(sub_command.definition()))
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (name, sub_arguments) = arguments.subcommand().expect("clap requires a sub command");
        let sub_commands = sub_commands();
        let sub_command = sub_commands.iter().find(|sub_command| sub_command.name() == name).expect("registered sub command");
        sub_command.run(sub_arguments, context)
    }
}

/// The `--file` argument of `build` and `check`.
fn file_argument() -> Arg {
    Arg::new(FILE_ARGUMENT)
        .long(FILE_ARGUMENT)
        .value_name("YOL")
        .action(ArgAction::Append)
        .help("Yalnız bu kaynağı derle (quest klasörüne göre yol, birden çok verilebilir; varsayılan: quest_list'in tamamı)")
}

fn quest_directory(arguments: &ArgMatches, context: &ToolContext) -> PathBuf {
    arguments.get_one::<String>(QUEST_DIRECTORY_ARGUMENT).map(PathBuf::from).unwrap_or_else(|| context.paths.quest_directory())
}

/// Reads the sources (`--file` or the whole `quest_list`) and compiles them with the server's Lua parser as syntax
/// checker. Returns the quest folder too.
fn compile_from_arguments(arguments: &ArgMatches, context: &ToolContext) -> Result<(PathBuf, CompileOutcome)> {
    let directory = quest_directory(arguments, context);
    if !directory.is_dir() {
        bail!("quest klasörü yok: {}", directory.display());
    }
    let list_paths: Vec<String> = match arguments.get_many::<String>(FILE_ARGUMENT) {
        Some(files) => files.cloned().collect(),
        None => read_quest_list(&directory)?.into_iter().map(|entry| entry.path).collect(),
    };
    let sources = read_quest_sources(&directory, &list_paths)?;
    // Without the list the "undeclared function" check is skipped, like `qc` without the file would report everything.
    let known_functions = read_quest_function_list(&directory).unwrap_or_else(|_| BTreeSet::new());
    let outcome = compile_sources(&sources, &LuaSyntaxChecker::new(), &known_functions);
    Ok((directory, outcome))
}

/// What `build` and `check` print: one line per compiled source and every problem.
#[derive(Debug, Serialize)]
struct CompileReport {
    quest_directory: String,
    /// Where the tree was written (`build` only).
    output_directory: Option<String>,
    file_count: usize,
    compiled: Vec<CompiledSourceSummary>,
    problems: Vec<CompileProblem>,
    error_count: usize,
    /// `check --compare`: the comparison with the committed tree.
    comparison: Option<diff::DiffReport>,
}

impl CompileReport {
    fn new(quest_directory: &std::path::Path, outcome: &CompileOutcome, output_directory: Option<String>) -> Self {
        Self {
            quest_directory: quest_directory.display().to_string(),
            output_directory,
            file_count: outcome.tree.files.len(),
            compiled: outcome.compiled.clone(),
            problems: outcome.problems.clone(),
            error_count: outcome.error_count(),
            comparison: None,
        }
    }

    fn outcome(&self) -> CommandOutcome {
        let comparison_failed = self.comparison.as_ref().is_some_and(|comparison| !comparison.difference.is_equivalent());
        if self.error_count > 0 || comparison_failed { CommandOutcome::ProblemsFound } else { CommandOutcome::Success }
    }
}

impl Report for CompileReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["kaynak", "quest", "state", "dosya", "define"]);
        for compiled in &self.compiled {
            table.add_row([
                compiled.list_path.clone(),
                compiled.quest_name.clone(),
                compiled.state_count.to_string(),
                compiled.file_count.to_string(),
                compiled.define_count.to_string(),
            ]);
        }
        table.write_to(output)?;
        if !self.problems.is_empty() {
            writeln!(output)?;
            let mut problems = TextTable::new(["seviye", "yer", "açıklama"]);
            for problem in &self.problems {
                let location = match problem.line {
                    Some(line) => format!("{}:{line}", problem.list_path),
                    None => problem.list_path.clone(),
                };
                problems.add_row([if problem.is_error { "hata" } else { "uyarı" }.to_string(), location, problem.message.clone()]);
            }
            problems.write_to(output)?;
        }
        writeln!(output)?;
        writeln!(
            output,
            "{} kaynak derlendi, {} dosya üretildi; {} hata, {} uyarı",
            self.compiled.len(),
            self.file_count,
            self.error_count,
            self.problems.len() - self.error_count
        )?;
        if let Some(directory) = &self.output_directory {
            writeln!(output, "çıktı: {directory}")?;
        }
        if let Some(comparison) = &self.comparison {
            writeln!(output)?;
            comparison.write_text(output)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_command_names_match_definitions() {
        for sub_command in sub_commands() {
            assert_eq!(sub_command.definition().get_name(), sub_command.name());
        }
        QuestCompileCommand.definition().debug_assert();
    }
}
