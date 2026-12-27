//! The sub commands of `hyunasf-tools`.
//!
//! Every tool implements [`ToolCommand`]: it describes its own command line ([`ToolCommand::definition`]) and runs with
//! the parsed arguments plus the shared [`ToolContext`]. [`registry`] lists all of them; `main` builds the command line
//! from the registry, so adding a tool means writing a module and one line in [`registry`].

mod classic_theme;
mod data_check;
pub mod game_data;
mod generate;
mod manage;
mod map_info;
mod pack;
mod packet_dump;
mod packet_table;
mod proto;
mod protocol_gen;
mod quest_compile;
mod quest_inspect;
mod uiscript_dump;
mod version;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command};

use crate::context::{GLOBAL_FORMAT_ARGUMENT, GLOBAL_REPOSITORY_ARGUMENT, OutputFormat, ToolContext};

/// How a command ended when it did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandOutcome {
    /// Nothing to report (exit code 0).
    Success,
    /// The command ran, but found problems in the data it checked (exit code 1).
    ProblemsFound,
}

/// One sub command of the program.
pub trait ToolCommand {
    /// The sub command name (`quest-inspect`).
    fn name(&self) -> &'static str;

    /// The clap definition (help text, arguments, nested sub commands). It must be named [`ToolCommand::name`].
    fn definition(&self) -> Command;

    /// Runs the command with its parsed arguments.
    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome>;
}

/// Every command of the program, in the order `--help` lists them.
pub fn registry() -> Vec<Box<dyn ToolCommand>> {
    vec![Box::new(version::VersionCommand), Box::new(quest_inspect::QuestInspectCommand), Box::new(quest_compile::QuestCompileCommand), Box::new(proto::ProtoCommand), Box::new(pack::PackCommand), Box::new(game_data::GameDataCommand), Box::new(manage::ManageCommand), Box::new(data_check::DataCheckCommand), Box::new(map_info::MapInfoCommand), Box::new(packet_table::PacketTableCommand), Box::new(packet_dump::PacketDumpCommand), Box::new(generate::GenerateCommand), Box::new(protocol_gen::ProtocolGenCommand), Box::new(uiscript_dump::UiscriptDumpCommand), Box::new(classic_theme::ClassicThemeCommand)]
}

/// The full command line: global arguments plus one sub command per registered tool.
pub fn build_command_line(registry: &[Box<dyn ToolCommand>]) -> Command {
    let root = Command::new("hyunasf-tools")
        .about("HyunaSF geliştirme araçları: quest ağacı denetimi, proto ve veri dosyası araçları")
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(
            Arg::new(GLOBAL_FORMAT_ARGUMENT)
                .long("format")
                .global(true)
                .value_name("BİÇİM")
                .value_parser(OutputFormat::NAMES)
                .help("Çıktı biçimi: insan için 'text' (varsayılan), betikler için 'json'"),
        )
        .arg(
            Arg::new(GLOBAL_REPOSITORY_ARGUMENT)
                .long("repository")
                .global(true)
                .value_name("KLASÖR")
                .help("HyunaSF deposunun kökü (varsayılan: bulunulan klasörden yukarı doğru aranır)"),
        );
    registry.iter().fold(root, |command_line, command| command_line.subcommand(command.definition()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_is_consistent() {
        let registry = registry();
        build_command_line(&registry).debug_assert();
        for command in &registry {
            assert_eq!(command.definition().get_name(), command.name());
        }
    }

    #[test]
    fn command_names_are_unique() {
        let registry = registry();
        let mut names: Vec<_> = registry.iter().map(|command| command.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), registry.len());
    }

    #[test]
    fn global_format_is_accepted_after_the_sub_command() {
        let matches = build_command_line(&registry()).try_get_matches_from(["hyunasf-tools", "version", "--format", "json"]).unwrap();
        assert_eq!(matches.get_one::<String>(GLOBAL_FORMAT_ARGUMENT).map(String::as_str), Some("json"));
    }
}
