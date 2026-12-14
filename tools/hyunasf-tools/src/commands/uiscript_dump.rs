//! `uiscript-dump`: the original client's layout scripts -> one neutral JSON file per script, plus `_report.md` and
//! `_index.json`. See [`crate::uiscript_dump`].
//!
//! The Rust counterpart of `tools/client-ui/dump-uiscript.py` (same options except `--tools-binary`, which is no
//! longer needed: the packs are read directly). The output goes to `build/uiscript-dump/` by default; `extern/` is
//! never written.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::Report;
use crate::uiscript_dump::{DEFAULT_CLIENT_SOURCE, DumpOptions, FolderSource, PackSource, ScriptSource, parse_define, run_dump};

const OUTPUT_ARGUMENT: &str = "output";
const INCLUDE_ARGUMENT: &str = "include";
const LOCALE_ARGUMENT: &str = "locale";
const DEFINE_ARGUMENT: &str = "define";
const CLIENT_SOURCE_ARGUMENT: &str = "client-source";
const NO_CLIENT_SOURCE_ARGUMENT: &str = "no-client-source";
const PACK_DIRECTORY_ARGUMENT: &str = "pack-dir";
const SOURCE_DIRECTORY_ARGUMENT: &str = "source-dir";
const KEEP_SOURCES_ARGUMENT: &str = "keep-sources";
const QUIET_ARGUMENT: &str = "quiet";

pub struct UiscriptDumpCommand;

#[derive(Debug, Serialize)]
struct FailedScript {
    path: String,
    error_type: String,
    message: String,
    line: u32,
}

/// The summary printed after a run.
#[derive(Debug, Serialize)]
struct DumpSummary {
    total: usize,
    evaluated: usize,
    failed: Vec<FailedScript>,
    output: String,
    report: String,
    #[serde(skip)]
    quiet: bool,
}

impl Report for DumpSummary {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        if self.quiet {
            return Ok(());
        }
        writeln!(output, "{} betik: {} değerlendirildi, {} değerlendirilemedi", self.total, self.evaluated, self.failed.len())?;
        for failure in &self.failed {
            writeln!(output, "  değerlendirilemedi: {}: {}: {}", failure.path, failure.error_type, failure.message)?;
        }
        writeln!(output, "döküm: {}", self.output)?;
        writeln!(output, "rapor: {}", self.report)
    }
}

fn is_inside(path: &Path, folder: &Path) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    absolute(path).starts_with(absolute(folder))
}

impl ToolCommand for UiscriptDumpCommand {
    fn name(&self) -> &'static str {
        "uiscript-dump"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Orijinal client'ın arayüz yerleşim betiklerini (uiscript/*.py) bir kez değerlendirip dosya başına nötr bir JSON dökümü yazar (dump-uiscript.py'nin karşılığı)")
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("KLASÖR").help("Çıktı klasörü (varsayılan: build/uiscript-dump)"))
            .arg(Arg::new(INCLUDE_ARGUMENT).long(INCLUDE_ARGUMENT).value_name("KALIP").action(ArgAction::Append).help(
                "Paket yolu kalıbı; birden çok verilebilir (varsayılan: uiscript/*.py, locale/common/ui/*.py, locale/<dil>/ui/*.py)",
            ))
            .arg(Arg::new(LOCALE_ARGUMENT).long(LOCALE_ARGUMENT).value_name("DİL").default_value("tr").help("Dil klasörü"))
            .arg(Arg::new(DEFINE_ARGUMENT).long(DEFINE_ARGUMENT).value_name("AD=DEĞER").action(ArgAction::Append).help(
                "Koşullarda kullanılacak bilinen değer (ör. app.ENABLE_X=0, SCREEN_WIDTH=800). Yalnız koşulları etkiler; dökümdeki ifadeler sembolik kalır",
            ))
            .arg(Arg::new(CLIENT_SOURCE_ARGUMENT).long(CLIENT_SOURCE_ARGUMENT).value_name("KLASÖR").help(
                "Client'ın UserInterface kaynak klasörü (bayrak değerleri için; salt okunur). Varsayılan: extern/Source/Gelismis_Nidavelir2/Client Src/Client Src/Client/UserInterface",
            ))
            .arg(Arg::new(NO_CLIENT_SOURCE_ARGUMENT).long(NO_CLIENT_SOURCE_ARGUMENT).action(ArgAction::SetTrue).help("Bayrakları client kaynağından okuma; bütün sembolik koşulları doğru say"))
            .arg(Arg::new(PACK_DIRECTORY_ARGUMENT).long(PACK_DIRECTORY_ARGUMENT).value_name("KLASÖR").help("Paket klasörü (varsayılan: data/client/pack)"))
            .arg(Arg::new(SOURCE_DIRECTORY_ARGUMENT).long(SOURCE_DIRECTORY_ARGUMENT).value_name("KLASÖR").help("Paketler yerine önceden çıkarılmış dosyaları kullan (paketteki yollarla aynı düzen)"))
            .arg(Arg::new(KEEP_SOURCES_ARGUMENT).long(KEEP_SOURCES_ARGUMENT).value_name("KLASÖR").help("Okunan betikleri ve dil dosyalarını bu klasöre de yaz"))
            .arg(Arg::new(QUIET_ARGUMENT).long(QUIET_ARGUMENT).action(ArgAction::SetTrue).help("Özet satırlarını yazma"))
            .after_help(concat!(
                "Örnekler:\n",
                "  hyunasf-tools uiscript-dump\n",
                "  hyunasf-tools uiscript-dump --include \"uiscript/inventory*.py\" -o ../build/tmp/dump\n",
                "  hyunasf-tools uiscript-dump --define app.ENABLE_WOLFMAN_CHARACTER=0 --define SCREEN_WIDTH=800\n\n",
                "Betikler Python kodudur; araç içindeki küçük bir Python yorumlayıcısı onları sembolik değerlerle çalıştırır\n",
                "(Python kurulumu gerekmez). Ayrıntı: docs/setup/tools.md (uiscript-dump)."
            ))
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let repository_root = context.paths.repository_root().to_path_buf();
        let output_folder = arguments.get_one::<String>(OUTPUT_ARGUMENT).map_or_else(|| repository_root.join("build/uiscript-dump"), PathBuf::from);
        if is_inside(&output_folder, &context.paths.external_directory()) {
            bail!("çıktı klasörü extern/ altında olamaz");
        }
        let overrides = arguments.get_many::<String>(DEFINE_ARGUMENT).into_iter().flatten().map(|text| parse_define(text)).collect::<Result<Vec<_>>>()?;
        let client_source = if arguments.get_flag(NO_CLIENT_SOURCE_ARGUMENT) {
            None
        } else {
            Some(arguments.get_one::<String>(CLIENT_SOURCE_ARGUMENT).map_or_else(|| repository_root.join(DEFAULT_CLIENT_SOURCE), PathBuf::from))
        };
        let source: Box<dyn ScriptSource> = match arguments.get_one::<String>(SOURCE_DIRECTORY_ARGUMENT) {
            Some(folder) => Box::new(FolderSource::new(folder)),
            None => {
                let pack_directory = arguments.get_one::<String>(PACK_DIRECTORY_ARGUMENT).map_or_else(|| context.paths.client_pack_directory(), PathBuf::from);
                Box::new(PackSource::open(&pack_directory)?)
            }
        };
        let options = DumpOptions {
            output_folder: output_folder.clone(),
            include_patterns: arguments.get_many::<String>(INCLUDE_ARGUMENT).map(|values| values.cloned().collect()).unwrap_or_default(),
            locale: arguments.get_one::<String>(LOCALE_ARGUMENT).cloned().unwrap_or_else(|| "tr".to_string()),
            overrides,
            client_source,
            repository_root,
            keep_sources: arguments.get_one::<String>(KEEP_SOURCES_ARGUMENT).map(PathBuf::from),
        };
        let outcome = run_dump(source.as_ref(), &options)?;
        let (total, evaluated, _) = outcome.summary.counts();
        let failed: Vec<FailedScript> = outcome
            .summary
            .files
            .iter()
            .filter_map(|entry| entry.error.as_ref().map(|(error_type, message, line)| FailedScript { path: entry.path.clone(), error_type: error_type.clone(), message: message.clone(), line: *line }))
            .collect();
        context.emit(&DumpSummary {
            total,
            evaluated,
            failed,
            output: std::path::absolute(&output_folder).unwrap_or(output_folder).display().to_string(),
            report: std::path::absolute(&outcome.report_path).unwrap_or(outcome.report_path).display().to_string(),
            quiet: arguments.get_flag(QUIET_ARGUMENT),
        })?;
        // A script that cannot be evaluated is reported, not fatal (the original exited with 0 as well).
        Ok(CommandOutcome::Success)
    }
}
