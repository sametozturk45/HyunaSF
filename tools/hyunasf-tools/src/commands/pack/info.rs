//! `pack info`: the packs listed in `pack/Index`, in the order of that list, with file counts and sizes.

use std::collections::BTreeMap;
use std::io::{self, Write};

use anyhow::Result;
use clap::{ArgMatches, Command};
use serde::Serialize;

use super::{open_collection, readable_size};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};

#[derive(Debug, Serialize)]
struct PackSummary {
    name: String,
    /// Position in `Index` (1 = registered first). It does not say which pack wins a path that is in several packs
    /// (see `pack list`); the field keeps its name because scripts and the ToolKit read it.
    priority: usize,
    files: usize,
    /// Size of the data file on disk.
    data_file_bytes: u64,
    /// Files per storage type label.
    storage_types: BTreeMap<String, usize>,
    /// Why the pack could not be opened, when it could not.
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct InfoReport {
    directory: String,
    pack_count: usize,
    file_count: usize,
    distinct_path_count: usize,
    data_bytes: u64,
    packs: Vec<PackSummary>,
}

impl Report for InfoReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "paket klasörü : {}", self.directory)?;
        writeln!(output, "paket         : {}", self.pack_count)?;
        writeln!(output, "dosya         : {} ({} farklı yol)", self.file_count, self.distinct_path_count)?;
        writeln!(output, "veri          : {}\n", readable_size(self.data_bytes))?;
        let mut table = TextTable::new(["sıra", "paket", "dosya", "boyut", "saklama türleri"]);
        for pack in &self.packs {
            let storage = match &pack.error {
                Some(error) => format!("AÇILAMADI: {error}"),
                None => pack.storage_types.iter().map(|(label, count)| format!("{label}: {count}")).collect::<Vec<_>>().join(", "),
            };
            table.add_row([pack.priority.to_string(), pack.name.clone(), pack.files.to_string(), readable_size(pack.data_file_bytes), storage]);
        }
        table.write_to(output)
    }
}

pub struct InfoCommand;

impl ToolCommand for InfoCommand {
    fn name(&self) -> &'static str {
        "info"
    }

    fn definition(&self) -> Command {
        Command::new(self.name()).about("Paketleri Index'teki sırayla, dosya sayısı ve boyutlarıyla gösterir")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let collection = open_collection(arguments, context)?;
        let mut packs = Vec::new();
        let mut any_failed = false;
        for (position, (name, archive)) in collection.archives().into_iter().enumerate() {
            let mut summary = PackSummary { name: name.to_string(), priority: position + 1, files: 0, data_file_bytes: 0, storage_types: BTreeMap::new(), error: None };
            match archive {
                Ok(archive) => {
                    summary.files = archive.entries().len();
                    summary.data_file_bytes = archive.data_size().unwrap_or(0);
                    for entry in archive.entries() {
                        *summary.storage_types.entry(entry.storage_type.label().to_string()).or_default() += 1;
                    }
                }
                Err(error) => {
                    any_failed = true;
                    summary.error = Some(format!("{error:#}"));
                }
            }
            packs.push(summary);
        }
        context.emit(&InfoReport {
            directory: collection.directory().display().to_string(),
            pack_count: packs.len(),
            file_count: packs.iter().map(|pack| pack.files).sum(),
            distinct_path_count: collection.distinct_path_count(),
            data_bytes: packs.iter().map(|pack| pack.data_file_bytes).sum(),
            packs,
        })?;
        Ok(if any_failed { CommandOutcome::ProblemsFound } else { CommandOutcome::Success })
    }
}
