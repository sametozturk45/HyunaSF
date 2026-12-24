//! `pack list [<pack>] [--filter <glob>]`: the files of one pack, or of every pack as the client resolves them.

use std::io::{self, Write};

use anyhow::Result;
use clap::{Arg, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::{open_collection, readable_size};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::glob_pattern::glob_matches;
use crate::output::{Report, TextTable};

const PACK_ARGUMENT: &str = "pack";
const FILTER_ARGUMENT: &str = "filter";
const LIMIT_ARGUMENT: &str = "limit";

#[derive(Debug, Serialize)]
struct ListedFile {
    path: String,
    pack: String,
    stored_bytes: u64,
    storage_type: &'static str,
    /// True when the client reads another copy of the same path, so it never reads this one. Which copy wins follows
    /// from the original client's file dictionary (`hash_table_order` in `hyunasf-assets`), not from the pack's place
    /// in `Index`: the winner can be in an earlier or in a later pack.
    overridden: bool,
}

#[derive(Debug, Serialize)]
struct ListReport {
    total: usize,
    files: Vec<ListedFile>,
}

impl Report for ListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["yol", "paket", "boyut", "saklama", ""]);
        for file in &self.files {
            table.add_row([file.path.clone(), file.pack.clone(), readable_size(file.stored_bytes), file.storage_type.to_string(), if file.overridden { "(başka paket öncelikli)".to_string() } else { String::new() }]);
        }
        table.write_to(output)?;
        if self.total > self.files.len() {
            writeln!(output, "... {} dosya daha (--limit)", self.total - self.files.len())?;
        }
        writeln!(output, "\n{} dosya", self.total)
    }
}

pub struct ListCommand;

impl ToolCommand for ListCommand {
    fn name(&self) -> &'static str {
        "list"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Bir paketin (ya da hepsinin) dosyalarını listeler")
            .arg(Arg::new(PACK_ARGUMENT).value_name("PAKET").help("Paket adı (ör. icon); verilmezse bütün paketler"))
            .arg(Arg::new(FILTER_ARGUMENT).long(FILTER_ARGUMENT).value_name("KALIP").help("Yol kalıbı: * herhangi bir dizi, ? tek karakter (ör. \"*.gr2\", \"icon/item/*\")"))
            .arg(Arg::new(LIMIT_ARGUMENT).long(LIMIT_ARGUMENT).value_name("SAYI").value_parser(value_parser!(usize)).help("En fazla bu kadar dosya göster"))
            .after_help("Yollar küçük harfe çevrilmiş saklanır; kalıp büyük/küçük harf ayırmaz.\n\nÖrnek:\n  hyunasf-tools pack list icon --limit 10\n  hyunasf-tools pack list --filter \"*item_list*\"")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let collection = open_collection(arguments, context)?;
        let filter = arguments.get_one::<String>(FILTER_ARGUMENT);
        let archives = match arguments.get_one::<String>(PACK_ARGUMENT) {
            Some(name) => vec![collection.archive(name)?],
            None => collection.archives().into_iter().filter_map(|(_, archive)| archive.ok()).collect(),
        };
        let mut files = Vec::new();
        for archive in archives {
            for entry in archive.entries() {
                if filter.is_none_or(|pattern| glob_matches(pattern, &entry.filename)) {
                    let overridden = collection.find(&entry.filename).is_some_and(|located| !std::ptr::eq(located.entry, entry));
                    files.push(ListedFile { path: entry.filename.clone(), pack: archive.name().to_string(), stored_bytes: entry.stored_size, storage_type: entry.storage_type.label(), overridden });
                }
            }
        }
        let total = files.len();
        files.truncate(arguments.get_one::<usize>(LIMIT_ARGUMENT).copied().unwrap_or(usize::MAX));
        context.emit(&ListReport { total, files })?;
        Ok(CommandOutcome::Success)
    }
}
