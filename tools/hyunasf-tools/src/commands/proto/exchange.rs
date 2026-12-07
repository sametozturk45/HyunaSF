//! `proto export` (proto text -> JSON / CSV) and `proto import` (JSON / CSV -> proto text).
//!
//! Both are lossless (see [`crate::proto::exchange`]). `import` refuses to write into `extern/legacy` and runs the
//! server's loader on what it wrote, so a broken edit shows up immediately.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::{conf_directory, kind_argument, parsed_kind};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::proto_text::ProtoTextTable;
use crate::issues::{Issue, Severity};
use crate::output::Report;
use crate::proto::exchange::{ExchangeFormat, export_comma_separated, export_json};
use crate::proto::kind::ProtoKind;
use crate::proto::loader::{ensure_writable_target, read_proto_files, read_table};
use crate::proto::validation::{ProtoSources, loader_issues};

const AS_ARGUMENT: &str = "as";
const OUTPUT_ARGUMENT: &str = "output";
const INPUT_ARGUMENT: &str = "input";

/// Writes `content` to `path` after the legacy folder check, creating parent folders.
fn write_output(path: &Path, content: &[u8], context: &ToolContext) -> Result<()> {
    ensure_writable_target(path, &context.paths.repository_root().join("extern/legacy"))?;
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("{} yazılamadı", path.display()))
}

#[derive(Debug, Serialize)]
struct WrittenReport {
    output: String,
    rows: usize,
    kind: Option<ProtoKind>,
    /// Findings of the server's loader on the written file (import only).
    loader_findings: Vec<Issue>,
}

impl Report for WrittenReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{} satır yazıldı: {}", self.rows, self.output)?;
        if self.kind.is_some() {
            let count = |severity| self.loader_findings.iter().filter(|issue| issue.severity == severity).count();
            if count(Severity::Error) == 0 {
                writeln!(
                    output,
                    "sunucu yükleyicisi dosyayı kabul ediyor ({} uyarı, {} bilgi; ayrıntı: proto validate)",
                    count(Severity::Warning),
                    count(Severity::Info)
                )?;
            }
            for issue in self.loader_findings.iter().filter(|issue| issue.severity == Severity::Error) {
                writeln!(output, "  {}: {}: {}", issue.severity.label(), issue.location, issue.message)?;
            }
        }
        Ok(())
    }
}

pub struct ExportCommand;

impl ToolCommand for ExportCommand {
    fn name(&self) -> &'static str {
        "export"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Proto dosyasını JSON ya da CSV olarak dışa aktarır (kayıpsız; import ile geri çevrilir)")
            .arg(kind_argument(true))
            .arg(Arg::new(AS_ARGUMENT).long(AS_ARGUMENT).value_name("BİÇİM").value_parser(ExchangeFormat::NAMES).default_value("json").help("json ya da csv"))
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("DOSYA").help("Çıktı dosyası (varsayılan: standart çıktı)"))
            .arg(Arg::new(INPUT_ARGUMENT).long(INPUT_ARGUMENT).value_name("DOSYA").help("Okunacak proto dosyası (varsayılan: conf klasöründeki)"))
            .after_help(
                "Baytlar latin1 olarak metne çevrilir: İngilizce metin okunur, ITEM_NAME(K) içindeki Korece (EUC-KR) adlar bozuk görünür\n\
                 ama içe aktarınca bayt bayt geri gelir.\n\n\
                 Örnek:\n  hyunasf-tools proto export item --as csv -o ../build/item_proto.csv\n  hyunasf-tools proto export mob | jq '.rows[] | select(.TYPE == \"NPC\") | .VNUM'",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let kind = parsed_kind(arguments).expect("required argument");
        let table = match arguments.get_one::<String>(INPUT_ARGUMENT) {
            Some(input) => read_table(Path::new(input), Some(kind))?,
            None => ProtoTextTable::parse(kind.proto_file_name(), &read_proto_files(&conf_directory(arguments, context), kind)?.proto),
        };
        let format = ExchangeFormat::from_name(arguments.get_one::<String>(AS_ARGUMENT).expect("has a default")).expect("validated by clap");
        let content = match format {
            ExchangeFormat::Json => format!("{}\n", serde_json::to_string_pretty(&export_json(kind, &table))?),
            ExchangeFormat::CommaSeparated => export_comma_separated(&table),
        };
        match arguments.get_one::<String>(OUTPUT_ARGUMENT) {
            None => context.emit_raw(content.as_bytes())?,
            Some(output) => {
                write_output(Path::new(output), content.as_bytes(), context)?;
                context.emit(&WrittenReport { output: output.clone(), rows: table.rows.len(), kind: None, loader_findings: Vec::new() })?;
            }
        }
        Ok(CommandOutcome::Success)
    }
}

pub struct ImportCommand;

impl ToolCommand for ImportCommand {
    fn name(&self) -> &'static str {
        "import"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("JSON ya da CSV dosyasını proto metnine çevirir; yazdığı dosyayı sunucunun yükleyicisiyle denetler")
            .arg(Arg::new(INPUT_ARGUMENT).value_name("GİRDİ").required(true).help("export ile üretilmiş .json ya da .csv dosyası"))
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("DOSYA").required(true).help("Yazılacak proto dosyası (extern/legacy altına yazılmaz)"))
            .arg(kind_argument(false).long("kind").help("item veya mob (verilmezse başlıktan anlaşılır)"))
            .after_help("Yükleyici hata bulursa çıkış kodu 1'dir; dosya yine de yazılır.\n\nÖrnek:\n  hyunasf-tools proto import ../build/item_proto.csv -o ../build/item_proto.txt")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let input = PathBuf::from(arguments.get_one::<String>(INPUT_ARGUMENT).expect("required argument"));
        if ExchangeFormat::from_file_name(&input.to_string_lossy()).is_none() {
            bail!("{} .json ya da .csv olmalı", input.display());
        }
        let requested_kind = parsed_kind(arguments);
        let table = read_table(&input, requested_kind)?;
        let kind = requested_kind.or_else(|| ProtoKind::detect(&table.header));
        let output = arguments.get_one::<String>(OUTPUT_ARGUMENT).expect("required argument");
        let bytes = table.to_bytes();
        write_output(Path::new(output), &bytes, context)?;

        let loader_findings = match kind {
            Some(kind) => {
                // Real names make the loader's view complete; without them it still checks every column.
                let names = read_proto_files(&conf_directory(arguments, context), kind).map(|files| files.names).unwrap_or_default();
                loader_issues(&ProtoSources { kind, proto: &bytes, names: &names })
            }
            None => vec![Issue::new(Severity::Warning, output.as_str(), "tür anlaşılamadı (--kind item|mob); yükleyici denetimi atlandı")],
        };
        let has_errors = loader_findings.iter().any(|issue| issue.severity == Severity::Error);
        context.emit(&WrittenReport { output: output.clone(), rows: table.rows.len(), kind, loader_findings })?;
        Ok(if has_errors { CommandOutcome::ProblemsFound } else { CommandOutcome::Success })
    }
}
