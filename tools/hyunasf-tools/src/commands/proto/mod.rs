//! `proto`: item / mob proto tools. Sub commands (each a [`ToolCommand`]):
//! * `list`, `search`, `show` – browse rows with their display names;
//! * `validate` – the server loader's verdict plus row level checks (exit code 1 on errors);
//! * `export`, `import` – lossless JSON / CSV exchange;
//! * `diff` – differences between two files (proto text, JSON or CSV);
//! * `db-diff` – the files against the `item_proto` / `mob_proto` database tables.

mod browse;
mod database;
mod diff;
mod exchange;
mod validate;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command};

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::proto::kind::ProtoKind;

/// Name of the `--conf-dir` argument shared by the sub commands.
const CONF_DIRECTORY_ARGUMENT: &str = "conf-dir";
/// Name of the positional kind argument.
const KIND_ARGUMENT: &str = "kind";

pub struct ProtoCommand;

fn sub_commands() -> Vec<Box<dyn ToolCommand>> {
    vec![
        Box::new(browse::ListCommand),
        Box::new(browse::SearchCommand),
        Box::new(browse::ShowCommand),
        Box::new(validate::ValidateCommand),
        Box::new(exchange::ExportCommand),
        Box::new(exchange::ImportCommand),
        Box::new(diff::DiffCommand),
        Box::new(database::DatabaseDiffCommand),
    ]
}

impl ToolCommand for ProtoCommand {
    fn name(&self) -> &'static str {
        "proto"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("item_proto / mob_proto araçları: listeleme, arama, doğrulama, JSON/CSV dışa-içe aktarma, fark")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(
                Arg::new(CONF_DIRECTORY_ARGUMENT)
                    .long(CONF_DIRECTORY_ARGUMENT)
                    .global(true)
                    .value_name("KLASÖR")
                    .help("Proto dosyalarının klasörü (varsayılan: extern/legacy/server/main/srv1/share/conf)"),
            )
            .after_help(
                "Örnekler:\n  hyunasf-tools proto search item sword\n  hyunasf-tools proto show mob 101\n  hyunasf-tools proto validate\n  hyunasf-tools proto export item --as csv --output ../build/item_proto.csv",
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

/// `--conf-dir` or the default inside the repository.
fn conf_directory(arguments: &ArgMatches, context: &ToolContext) -> PathBuf {
    arguments.get_one::<String>(CONF_DIRECTORY_ARGUMENT).map(PathBuf::from).unwrap_or_else(|| context.paths.conf_directory())
}

/// The positional `item|mob` argument.
fn kind_argument(required: bool) -> Arg {
    Arg::new(KIND_ARGUMENT).value_name("TÜR").required(required).value_parser(ProtoKind::NAMES).help("item veya mob")
}

/// The parsed kind argument (`None` when optional and absent).
fn parsed_kind(arguments: &ArgMatches) -> Option<ProtoKind> {
    arguments.get_one::<String>(KIND_ARGUMENT).and_then(|name| ProtoKind::from_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_command_names_match_definitions() {
        for sub_command in sub_commands() {
            assert_eq!(sub_command.definition().get_name(), sub_command.name());
        }
        ProtoCommand.definition().debug_assert();
    }
}
