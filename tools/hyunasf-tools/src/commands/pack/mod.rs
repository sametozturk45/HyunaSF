//! `pack`: the game client's asset packs (`pack/*.nid` + `*.nidx`). Sub commands (each a [`ToolCommand`]):
//! * `info` – the packs of the client with file counts and sizes;
//! * `list` – the files of one pack or of all packs, optionally filtered with a glob;
//! * `extract` – one file's decoded content written to disk;
//! * `model` – what the Granny reader finds in a `.gr2` file;
//! * `strip-missing-objects` – the maps' area files without the placed objects whose model exists in no pack;
//! * `split` – the packs in the form the repository keeps them (large data files cut into parts).

mod extract;
mod info;
mod list;
mod model;
mod split;
mod strip_missing_objects;

// Shared with the other commands that write files (`classic-theme`).
pub(crate) use extract::ensure_outside_external_directory;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command};

use super::{CommandOutcome, ToolCommand};
use crate::client_pack::PackCollection;
use crate::context::ToolContext;

/// Name of the `--pack-dir` argument shared by the sub commands.
const PACK_DIRECTORY_ARGUMENT: &str = "pack-dir";

pub struct PackCommand;

fn sub_commands() -> Vec<Box<dyn ToolCommand>> {
    vec![Box::new(info::InfoCommand), Box::new(list::ListCommand), Box::new(extract::ExtractCommand), Box::new(model::ModelCommand), Box::new(strip_missing_objects::StripMissingObjectsCommand), Box::new(split::SplitCommand)]
}

impl ToolCommand for PackCommand {
    fn name(&self) -> &'static str {
        "pack"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("İstemci paketleri (pack/*.nid + *.nidx): paketleri ve içindeki dosyaları listeler, dosya çıkarır")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(
                Arg::new(PACK_DIRECTORY_ARGUMENT)
                    .long(PACK_DIRECTORY_ARGUMENT)
                    .global(true)
                    .value_name("KLASÖR")
                    .help("Paket klasörü (varsayılan: data/client/pack)"),
            )
            .after_help(
                "Örnekler:\n  hyunasf-tools pack info\n  hyunasf-tools pack list icon --filter \"*.tga\" --limit 20\n  hyunasf-tools pack extract locale/tr/item_list.txt -o ../build/item_list.txt",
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

/// `--pack-dir` or the default inside the repository.
fn pack_directory(arguments: &ArgMatches, context: &ToolContext) -> PathBuf {
    arguments.get_one::<String>(PACK_DIRECTORY_ARGUMENT).map(PathBuf::from).unwrap_or_else(|| context.paths.client_pack_directory())
}

/// Opens the pack collection the arguments point at.
fn open_collection(arguments: &ArgMatches, context: &ToolContext) -> Result<PackCollection> {
    PackCollection::open(&pack_directory(arguments, context))
}

/// `1,5 MB` style size for the text output.
fn readable_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]).replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_command_names_match_definitions() {
        for sub_command in sub_commands() {
            assert_eq!(sub_command.definition().get_name(), sub_command.name());
        }
        PackCommand.definition().debug_assert();
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(readable_size(512), "512 B");
        assert_eq!(readable_size(1536), "1,5 KB");
        assert_eq!(readable_size(5 * 1024 * 1024 * 1024), "5,0 GB");
    }
}
