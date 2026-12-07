//! `proto list`, `proto search`, `proto show`: browsing a proto file with display names from its name file.

use std::io::{self, Write};

use anyhow::{Result, bail};
use clap::{Arg, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::{conf_directory, kind_argument, parsed_kind};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::latin1::decode_latin1;
use crate::formats::proto_text::{ProtoTextTable, VnumRange};
use crate::output::{Report, TextTable};
use crate::proto::browse::{DisplayNames, ProtoEntry, SearchQuery, build_entries, find_row};
use crate::proto::kind::{ProtoKind, VNUM_COLUMN};
use crate::proto::loader::read_proto_files;

const TYPE_ARGUMENT: &str = "type";
const LIMIT_ARGUMENT: &str = "limit";
const QUERY_ARGUMENT: &str = "query";
const VNUM_ARGUMENT: &str = "vnum";

/// Reads the kind's files and builds the browse view.
fn load(arguments: &ArgMatches, context: &ToolContext, kind: ProtoKind) -> Result<(ProtoTextTable, DisplayNames)> {
    let files = read_proto_files(&conf_directory(arguments, context), kind)?;
    let table = ProtoTextTable::parse(kind.proto_file_name(), &files.proto);
    let names = DisplayNames::from_table(&ProtoTextTable::parse(kind.names_file_name(), &files.names));
    Ok((table, names))
}

fn limit_argument() -> Arg {
    Arg::new(LIMIT_ARGUMENT).long(LIMIT_ARGUMENT).value_name("SAYI").value_parser(value_parser!(usize)).help("En fazla bu kadar satır göster")
}

#[derive(Debug, Serialize)]
struct EntryListReport {
    kind: ProtoKind,
    summary_columns: Vec<&'static str>,
    total: usize,
    entries: Vec<ProtoEntry>,
}

impl EntryListReport {
    fn new(kind: ProtoKind, mut entries: Vec<ProtoEntry>, limit: Option<usize>) -> Self {
        let total = entries.len();
        entries.truncate(limit.unwrap_or(usize::MAX));
        Self { kind, summary_columns: kind.summary_columns().to_vec(), total, entries }
    }
}

impl Report for EntryListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["vnum".to_string(), "isim".to_string()].into_iter().chain(self.summary_columns.iter().map(|column| column.to_lowercase())));
        for entry in &self.entries {
            let name = if entry.display_name.is_empty() { format!("(isim yok; iç ad: {})", entry.internal_name) } else { entry.display_name.clone() };
            table.add_row([entry.vnum.clone(), name].into_iter().chain(entry.summary.iter().cloned()));
        }
        table.write_to(output)?;
        if self.total > self.entries.len() {
            writeln!(output, "... {} satır daha (--limit)", self.total - self.entries.len())?;
        }
        writeln!(output, "\n{} kayıt", self.total)
    }
}

pub struct ListCommand;

impl ToolCommand for ListCommand {
    fn name(&self) -> &'static str {
        "list"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Proto satırlarını vnum, isim ve özet sütunlarıyla listeler")
            .arg(kind_argument(true))
            .arg(Arg::new(TYPE_ARGUMENT).long(TYPE_ARGUMENT).value_name("TİP").help("Sadece bu tip (item: ITEM_TYPE, mob: TYPE; ör. ITEM_WEAPON, NPC)"))
            .arg(limit_argument())
            .after_help("Örnek:\n  hyunasf-tools proto list item --type ITEM_WEAPON --limit 20\n  hyunasf-tools proto list mob --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let kind = parsed_kind(arguments).expect("required argument");
        let (table, names) = load(arguments, context, kind)?;
        let mut entries = build_entries(kind, &table, &names);
        if let Some(wanted_type) = arguments.get_one::<String>(TYPE_ARGUMENT) {
            entries.retain(|entry| entry.type_name.eq_ignore_ascii_case(wanted_type));
        }
        context.emit(&EntryListReport::new(kind, entries, arguments.get_one::<usize>(LIMIT_ARGUMENT).copied()))?;
        Ok(CommandOutcome::Success)
    }
}

pub struct SearchCommand;

impl ToolCommand for SearchCommand {
    fn name(&self) -> &'static str {
        "search"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Vnum, vnum aralığı (100-200) veya isim parçasıyla (büyük/küçük harf duyarsız) arar")
            .arg(kind_argument(true))
            .arg(Arg::new(QUERY_ARGUMENT).value_name("İFADE").required(true).help("vnum, 'başlangıç-bitiş' ya da isim parçası"))
            .arg(limit_argument())
            .after_help("Örnek:\n  hyunasf-tools proto search item \"sword+\"\n  hyunasf-tools proto search mob 101-110\n  hyunasf-tools proto search item 110050")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let kind = parsed_kind(arguments).expect("required argument");
        let query = SearchQuery::parse(arguments.get_one::<String>(QUERY_ARGUMENT).expect("required argument"));
        let (table, names) = load(arguments, context, kind)?;
        let entries = build_entries(kind, &table, &names).into_iter().filter(|entry| query.matches(entry)).collect();
        context.emit(&EntryListReport::new(kind, entries, arguments.get_one::<usize>(LIMIT_ARGUMENT).copied()))?;
        Ok(CommandOutcome::Success)
    }
}

#[derive(Debug, Serialize)]
struct CellValue {
    column: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct ShowReport {
    kind: ProtoKind,
    vnum: String,
    line: usize,
    display_name: Option<String>,
    cells: Vec<CellValue>,
}

impl Report for ShowReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{} {} (satır {})", self.kind.proto_file_name(), self.vnum, self.line)?;
        writeln!(output, "isim: {}", self.display_name.as_deref().unwrap_or("(isim dosyasında yok)"))?;
        writeln!(output)?;
        let mut table = TextTable::new(["sütun", "değer"]);
        for cell in &self.cells {
            table.add_row([cell.column.clone(), cell.value.clone()]);
        }
        table.write_to(output)
    }
}

pub struct ShowCommand;

impl ToolCommand for ShowCommand {
    fn name(&self) -> &'static str {
        "show"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Bir vnum'un bütün sütunlarını gösterir (item aralıklarının içindeki vnum'lar da bulunur)")
            .arg(kind_argument(true))
            .arg(Arg::new(VNUM_ARGUMENT).value_name("VNUM").required(true).value_parser(value_parser!(u32)))
            .after_help("Örnek:\n  hyunasf-tools proto show item 19\n  hyunasf-tools proto show mob 101 --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let kind = parsed_kind(arguments).expect("required argument");
        let vnum = *arguments.get_one::<u32>(VNUM_ARGUMENT).expect("required argument");
        let (table, names) = load(arguments, context, kind)?;
        let Some(row) = find_row(&table, vnum) else { bail!("{} içinde vnum {vnum} yok", kind.proto_file_name()) };
        let range = VnumRange::parse(row.field(VNUM_COLUMN));
        let cells = table
            .column_keys()
            .into_iter()
            .enumerate()
            .filter(|(column, key)| !(key.starts_with("COLUMN_") && row.field(*column).is_empty()))
            .map(|(column, key)| CellValue { column: key, value: decode_latin1(row.field(column)) })
            .collect();
        context.emit(&ShowReport {
            kind,
            vnum: range.map_or_else(|| vnum.to_string(), |range| range.to_string()),
            line: row.line,
            display_name: range.and_then(|range| names.get(range.start)).map(String::from),
            cells,
        })?;
        Ok(CommandOutcome::Success)
    }
}
