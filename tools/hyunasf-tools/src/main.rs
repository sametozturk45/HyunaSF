//! Entry point of `hyunasf-tools`: builds the command line from the command registry, resolves the shared context
//! (data location, output format) and runs the chosen command.
//!
//! Exit codes: 0 success, 1 the command found problems in the data (for example `quest-inspect check`), 2 error.

use std::process::ExitCode;

use anyhow::Result;
use hyunasf_tools::commands::{self, CommandOutcome};
use hyunasf_tools::context::{GLOBAL_FORMAT_ARGUMENT, GLOBAL_REPOSITORY_ARGUMENT, ToolContext};

fn main() -> ExitCode {
    match run() {
        Ok(CommandOutcome::Success) => ExitCode::SUCCESS,
        Ok(CommandOutcome::ProblemsFound) => ExitCode::from(1),
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hata: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<CommandOutcome> {
    let registry = commands::registry();
    let matches = commands::build_command_line(&registry).get_matches();
    let (command_name, command_arguments) = matches.subcommand().expect("clap requires a sub command");
    let command = registry
        .iter()
        .find(|command| command.name() == command_name)
        .expect("clap only accepts registered sub commands");

    let context = ToolContext::from_global_arguments(
        matches.get_one::<String>(GLOBAL_FORMAT_ARGUMENT).map(String::as_str),
        matches.get_one::<String>(GLOBAL_REPOSITORY_ARGUMENT).map(String::as_str),
    )?;
    command.run(command_arguments, &context)
}

/// Printing into a closed pipe (`hyunasf-tools ... | head`) is not an error worth reporting.
fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|io_error| io_error.kind() == std::io::ErrorKind::BrokenPipe)
}
