//! Running a command of the command line program inside this process, through the library, and collecting what it
//! would have printed.
//!
//! The tokens are parsed by the program's own clap definition and dispatched through its registry, exactly like its
//! `main` does; the only difference is the output sink (memory instead of the standard output), which hands back the
//! text and the JSON form of the result from one run. This module blocks until the command ends: the caller runs it
//! on a background thread.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use hyunasf_tools::commands::{self, CommandOutcome};
use hyunasf_tools::context::{DataPaths, GLOBAL_FORMAT_ARGUMENT, GLOBAL_REPOSITORY_ARGUMENT, ToolContext};
use hyunasf_tools::output::{CapturedOutput, OutputSink};

use crate::command_model::CommandTree;

/// How a run ended, with the exit code the command line program would have returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    /// Exit code 0.
    Success,
    /// The command ran and found problems in the data (exit code 1).
    ProblemsFound,
    /// The command could not do its work (exit code 2).
    Failed,
}

/// Everything one run produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub status: RunStatus,
    /// The error and its causes, outermost first; empty unless the run failed.
    pub error_chain: Vec<String>,
    /// The human readable output.
    pub text: String,
    /// The JSON output (empty when the command printed no report).
    pub json: String,
    /// Content the command wrote as is instead of a report (`proto export` to the standard output).
    pub raw: String,
    pub duration: Duration,
}

/// The command tree of the command line program, with the arguments this application sets itself left out.
pub fn command_tree() -> CommandTree {
    let registry = commands::registry();
    CommandTree::from_command_line(&commands::build_command_line(&registry), &[GLOBAL_FORMAT_ARGUMENT, GLOBAL_REPOSITORY_ARGUMENT])
}

/// The repository root the commands will use for `repository_override` (`None`: found from the current directory, or
/// the one built into the program), and whether the original data is there.
pub fn resolve_repository(repository_override: Option<&str>) -> (std::path::PathBuf, bool) {
    let paths = match repository_override {
        Some(root) => DataPaths::new(root),
        None => std::env::current_dir().ok().and_then(|directory| DataPaths::discover(&directory)).unwrap_or_else(DataPaths::built_in),
    };
    let found = paths.legacy_server_directory().is_dir();
    (paths.repository_root().to_path_buf(), found)
}

/// Runs the command described by `tokens` (the arguments after the program name) and returns what it printed.
/// Never panics and never prints: a panic inside a command is reported as a failed run.
pub fn run_command(tokens: &[String], repository_override: Option<&str>) -> RunOutput {
    let started = Instant::now();
    let sink = OutputSink::memory();
    let result = catch_unwind(AssertUnwindSafe(|| execute(tokens, repository_override, &sink)))
        .unwrap_or_else(|panic| Err(anyhow!("komut beklenmedik biçimde durdu (panic): {}", panic_message(panic.as_ref()))));
    let captured = sink.take_captured().unwrap_or_default();
    let (status, error_chain) = match result {
        Ok(CommandOutcome::Success) => (RunStatus::Success, Vec::new()),
        Ok(CommandOutcome::ProblemsFound) => (RunStatus::ProblemsFound, Vec::new()),
        Err(error) => (RunStatus::Failed, error.chain().map(ToString::to_string).collect()),
    };
    let CapturedOutput { text, json, raw } = captured;
    RunOutput {
        status,
        error_chain,
        text: String::from_utf8_lossy(&text).into_owned(),
        json: String::from_utf8_lossy(&json).into_owned(),
        raw: String::from_utf8_lossy(&raw).into_owned(),
        duration: started.elapsed(),
    }
}

/// The same steps as the command line program's `main`: parse, find the command in the registry, run it.
fn execute(tokens: &[String], repository_override: Option<&str>, sink: &OutputSink) -> Result<CommandOutcome> {
    let registry = commands::registry();
    let command_line = commands::build_command_line(&registry);
    let program = command_line.get_name().to_string();
    let matches = command_line
        .try_get_matches_from(std::iter::once(&program).chain(tokens))
        .map_err(|error| anyhow!("{}", error.to_string().trim_end()))
        .context("argümanlar kabul edilmedi")?;
    let (command_name, command_arguments) = matches.subcommand().context("komut seçilmedi")?;
    let command = registry.iter().find(|command| command.name() == command_name).with_context(|| format!("'{command_name}' komutu kayıtlı değil"))?;
    let context = ToolContext::from_global_arguments(None, repository_override)?.with_output_sink(sink.clone());
    command.run(command_arguments, &context)
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    panic.downcast_ref::<&str>().map(|message| message.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "bilinmeyen neden".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|argument| argument.to_string()).collect()
    }

    #[test]
    fn real_command_tree_is_read_from_the_registry() {
        let tree = command_tree();
        assert_eq!(tree.program, "hyunasf-tools");
        let registered: Vec<&str> = commands::registry().iter().map(|command| command.name()).collect();
        let shown: Vec<&str> = tree.commands.iter().map(|command| command.name()).collect();
        assert_eq!(shown, registered, "every registered command is shown, in order");
        for command in &tree.commands {
            assert!(command.argument(GLOBAL_FORMAT_ARGUMENT).is_none() && command.argument(GLOBAL_REPOSITORY_ARGUMENT).is_none());
        }
    }

    #[test]
    fn version_runs_in_process_and_is_captured_in_both_forms() {
        let output = run_command(&tokens(&["version"]), None);
        assert_eq!(output.status, RunStatus::Success, "{:?}", output.error_chain);
        assert!(output.text.starts_with("hyunasf-tools "), "{}", output.text);
        let json: serde_json::Value = serde_json::from_str(&output.json).unwrap();
        assert_eq!(json["program"], "hyunasf-tools");
        assert!(output.raw.is_empty() && output.error_chain.is_empty());
    }

    #[test]
    fn rejected_arguments_are_a_failed_run() {
        let output = run_command(&tokens(&["version", "--no-such-option"]), None);
        assert_eq!(output.status, RunStatus::Failed);
        assert_eq!(output.error_chain[0], "argümanlar kabul edilmedi");
        assert!(output.error_chain[1].contains("--no-such-option"), "{:?}", output.error_chain);
        assert!(output.text.is_empty() && output.json.is_empty());
    }

    #[test]
    fn missing_command_and_bad_repository_are_failed_runs() {
        assert_eq!(run_command(&[], None).status, RunStatus::Failed);
        let output = run_command(&tokens(&["version"]), Some("/no/such/repository"));
        assert_eq!(output.status, RunStatus::Failed);
        assert!(output.error_chain[0].contains("/no/such/repository"), "{:?}", output.error_chain);
    }

    #[test]
    fn repository_is_resolved_like_the_command_line_program() {
        let (root, found) = resolve_repository(Some("/no/such/repository"));
        assert_eq!((root.to_str(), found), (Some("/no/such/repository"), false));
        let (automatic_root, _) = resolve_repository(None);
        assert!(automatic_root.is_absolute());
    }
}
