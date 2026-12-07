//! `quest-inspect natives`: the functions quest scripts call, most used first, with the Rust server's status.
//!
//! The default view lists natives (`quest_functions`) and unknown names that are actually called; this is the work
//! list for the server agent (`--missing` keeps only the natives the server does not register yet).

use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::quest_directory;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::quest::lua_runtime::StandardLibrary;
use crate::quest::loader::{ScanFailure, analyse_scripts, read_library_scripts, read_object_tree, read_quest_function_list, server_functions};
use crate::quest::natives::{NativeCategory, NativeTotals, NativeUsage, build_native_usage};

const CATEGORY_ARGUMENT: &str = "category";
const MISSING_ARGUMENT: &str = "missing";
const UNUSED_ARGUMENT: &str = "include-unused";
const LIMIT_ARGUMENT: &str = "limit";

pub struct NativesCommand;

#[derive(Debug, Serialize)]
struct NativesReport {
    totals: NativeTotals,
    rows: Vec<NativeUsage>,
    /// Rows left out by `--limit`.
    omitted_rows: usize,
    scan_failures: Vec<ScanFailure>,
}

fn written_label(row: &NativeUsage) -> &'static str {
    match (row.category, row.written) {
        (NativeCategory::Native | NativeCategory::Unknown, Some(true)) => "yazıldı",
        (NativeCategory::Native, Some(false)) => "EKSİK",
        _ => "-",
    }
}

impl Report for NativesReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let totals = &self.totals;
        write!(
            output,
            "quest_functions: {} ad, sunucunun sağlaması gereken {} native (kalanı Lua ile tanımlı / standart), {} tanesi çağrılıyor",
            totals.quest_functions, totals.listed, totals.used
        )?;
        writeln!(
            output,
            "; sunucuda {} yazıldı, çağrılıp yazılmamış {} native ({} çağrı noktası)",
            totals.written, totals.used_and_missing, totals.missing_calls
        )?;
        writeln!(output)?;

        let mut table = TextTable::new(["#", "ad", "tür", "durum", "çağrı", "dosya", "quest", "örnek"]);
        for (index, row) in self.rows.iter().enumerate() {
            table.add_row([
                (index + 1).to_string(),
                row.name.clone(),
                row.category.name().to_string(),
                written_label(row).to_string(),
                row.calls.to_string(),
                row.files.to_string(),
                row.quests.to_string(),
                row.example.clone().unwrap_or_default(),
            ]);
        }
        table.write_to(output)?;
        if self.omitted_rows > 0 {
            writeln!(output, "... {} satır daha (--limit)", self.omitted_rows)?;
        }
        if !self.scan_failures.is_empty() {
            writeln!(output, "\nokunamayan {} script (sayıma dahil değil):", self.scan_failures.len())?;
            for failure in &self.scan_failures {
                writeln!(output, "  {}: {}", failure.path, failure.message)?;
            }
        }
        Ok(())
    }
}

impl ToolCommand for NativesCommand {
    fn name(&self) -> &'static str {
        "natives"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Scriptlerin çağırdığı fonksiyonları kullanım sıklığına göre listeler; sunucuda yazılmış/eksik olanları işaretler")
            .arg(
                Arg::new(CATEGORY_ARGUMENT)
                    .long(CATEGORY_ARGUMENT)
                    .value_name("TÜR")
                    .action(ArgAction::Append)
                    .value_parser(NativeCategory::NAMES)
                    .help("Gösterilecek türler (tekrarlanabilir; varsayılan: native ve unknown)"),
            )
            .arg(
                Arg::new(MISSING_ARGUMENT)
                    .long(MISSING_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Sadece sunucuda henüz yazılmamış native'ler"),
            )
            .arg(
                Arg::new(UNUSED_ARGUMENT)
                    .long(UNUSED_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Hiç çağrılmayan native'leri de listele"),
            )
            .arg(
                Arg::new(LIMIT_ARGUMENT)
                    .long(LIMIT_ARGUMENT)
                    .value_name("SAYI")
                    .value_parser(value_parser!(usize))
                    .help("En fazla bu kadar satır göster"),
            )
            .after_help(
                "Türler: native (quest_functions'ta, sunucu sağlamalı), library (questlib/libraries'de Lua ile tanımlı), quest_local\n\
                 (quest içinde tanımlı), standard (hyunasf-lua standart kütüphanesi sağlıyor), unknown (hiçbiri).\n\
                 'yazıldı' bilgisi sunucu crate'inin written_function_names() listesinden gelir.\n\n\
                 Örnek:\n  hyunasf-tools quest-inspect natives --missing --limit 30\n  hyunasf-tools quest-inspect natives --category unknown\n  hyunasf-tools quest-inspect natives --format json > natives.json",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let directory = quest_directory(arguments, context)?;
        let object_files = read_object_tree(&directory).context("quest ağacı okunamadı")?;
        let library_files = read_library_scripts(&directory)?;
        let listed_natives = read_quest_function_list(&directory)?;
        let server = server_functions();

        let (scripts, scan_failures) = analyse_scripts(&object_files, &library_files);
        let standard_library = StandardLibrary::new();
        let usage = build_native_usage(&scripts, &listed_natives, &server, &|name| standard_library.provides(name));

        let categories: Vec<NativeCategory> = match arguments.get_many::<String>(CATEGORY_ARGUMENT) {
            Some(names) => names.filter_map(|name| NativeCategory::from_name(name)).collect(),
            None => vec![NativeCategory::Native, NativeCategory::Unknown],
        };
        let only_missing = arguments.get_flag(MISSING_ARGUMENT);
        let include_unused = arguments.get_flag(UNUSED_ARGUMENT);
        let mut rows: Vec<NativeUsage> = usage
            .rows
            .into_iter()
            .filter(|row| categories.contains(&row.category))
            .filter(|row| include_unused || row.calls > 0)
            .filter(|row| !only_missing || (row.category == NativeCategory::Native && row.written == Some(false)))
            .collect();
        let limit = arguments.get_one::<usize>(LIMIT_ARGUMENT).copied().unwrap_or(usize::MAX);
        let omitted_rows = rows.len().saturating_sub(limit);
        rows.truncate(limit);

        context.emit(&NativesReport {
            totals: usage.totals,
            rows,
            omitted_rows,
            scan_failures,
        })?;
        Ok(CommandOutcome::Success)
    }
}
