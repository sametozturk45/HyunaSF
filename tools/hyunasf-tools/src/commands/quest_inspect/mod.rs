//! `quest-inspect`: looks into the compiled quest tree (`quest/object/`) without running it.
//!
//! Sub commands (each one is itself a [`ToolCommand`], so dispatching reuses the same trait):
//! * `summary`  – counts of quests, scripts, NPC folders and events;
//! * `quests`   – every quest with its states and the NPC / event folders it hooks into;
//! * `npcs`     – every NPC folder, its vnum, whether the server loads it and its quests;
//! * `show`     – what happens in one quest, step by step, with the texts the player sees;
//! * `check`    – consistency of the tree with `questnpc.txt` and the server's loading rules;
//! * `natives`  – functions the scripts call, by use count, with the Rust server's written / missing status.

mod check;
mod listing;
mod natives;
mod show;
mod summary;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgMatches, Command};

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::quest::loader::{OBJECT_DIRECTORY, read_object_tree};
use crate::quest::object_tree::QuestTree;

/// Name of the `--quest-dir` argument shared by the sub commands.
const QUEST_DIRECTORY_ARGUMENT: &str = "quest-dir";

pub struct QuestInspectCommand;

fn sub_commands() -> Vec<Box<dyn ToolCommand>> {
    vec![
        Box::new(summary::SummaryCommand),
        Box::new(listing::QuestListCommand),
        Box::new(listing::NpcListCommand),
        Box::new(show::ShowCommand),
        Box::new(check::CheckCommand),
        Box::new(natives::NativesCommand),
    ]
}

impl ToolCommand for QuestInspectCommand {
    fn name(&self) -> &'static str {
        "quest-inspect"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("Derlenmiş quest ağacını (quest/object) inceler: quest/NPC listesi, tutarlılık, eksik native raporu")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(
                Arg::new(QUEST_DIRECTORY_ARGUMENT)
                    .long(QUEST_DIRECTORY_ARGUMENT)
                    .global(true)
                    .value_name("KLASÖR")
                    .help("quest klasörü (varsayılan: data/server/locale/quest)"),
            )
            .after_help(
                "Örnekler:\n  hyunasf-tools quest-inspect summary\n  hyunasf-tools quest-inspect natives --missing --limit 30\n  hyunasf-tools quest-inspect check --format json",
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

/// The quest folder: `--quest-dir` or the default inside the repository. Fails when it has no `object/` tree.
fn quest_directory(arguments: &ArgMatches, context: &ToolContext) -> Result<PathBuf> {
    let directory = arguments
        .get_one::<String>(QUEST_DIRECTORY_ARGUMENT)
        .map(PathBuf::from)
        .unwrap_or_else(|| context.paths.quest_directory());
    if !directory.join(OBJECT_DIRECTORY).is_dir() {
        bail!("{} altında derlenmiş quest ağacı ({OBJECT_DIRECTORY}/) yok", directory.display());
    }
    Ok(directory)
}

/// Reads and parses `object/`.
fn load_tree(arguments: &ArgMatches, context: &ToolContext) -> Result<(PathBuf, QuestTree)> {
    let directory = quest_directory(arguments, context)?;
    let files = read_object_tree(&directory).context("quest ağacı okunamadı")?;
    Ok((directory, QuestTree::build(&files)))
}

/// Joins names for a table cell, shortening long lists (`a, b, c +4`).
fn join_limited(names: &[String], limit: usize) -> String {
    let shown = names.iter().take(limit).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > limit { format!("{shown} +{}", names.len() - limit) } else { shown }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_command_names_match_definitions() {
        for sub_command in sub_commands() {
            assert_eq!(sub_command.definition().get_name(), sub_command.name());
        }
        QuestInspectCommand.definition().debug_assert();
    }

    #[test]
    fn long_lists_are_shortened() {
        let names: Vec<String> = ["a", "b", "c", "d"].into_iter().map(String::from).collect();
        assert_eq!(join_limited(&names, 2), "a, b +2");
        assert_eq!(join_limited(&names, 4), "a, b, c, d");
    }
}
