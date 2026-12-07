//! `proto db-diff`: compares the proto files with the `item_proto` / `mob_proto` tables of the database
//! (see [`crate::proto::database`]). Exit code 1 when they differ.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command, value_parser};
use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;
use serde::Serialize;

use super::{conf_directory, kind_argument, parsed_kind};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::proto::database::{ColumnSpec, DatabaseDiff, RecordsByVnum, compare_records, file_records, item_columns, mob_columns};
use crate::proto::database_client::{DatabaseTarget, fetch_records};
use crate::proto::kind::ProtoKind;
use crate::proto::loader::read_proto_files;

const CONFIG_ARGUMENT: &str = "db-config";
const HOST_ARGUMENT: &str = "database-host";
const PORT_ARGUMENT: &str = "database-port";
const LIMIT_ARGUMENT: &str = "limit";

/// Where the compose stack publishes MariaDB on the host.
const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: &str = "3306";

#[derive(Debug, Serialize)]
struct KindComparison {
    kind: ProtoKind,
    table: String,
    #[serde(flatten)]
    diff: DatabaseDiff,
}

#[derive(Debug, Serialize)]
struct DatabaseDiffReport {
    /// `user@host:port/database` (no password).
    database: String,
    comparisons: Vec<KindComparison>,
    #[serde(skip)]
    limit: usize,
}

fn vnum_list(vnums: &[u32], limit: usize) -> String {
    let shown: Vec<String> = vnums.iter().take(limit).map(u32::to_string).collect();
    match vnums.len().checked_sub(limit) {
        Some(hidden) if hidden > 0 && shown.is_empty() => format!("(+{hidden})"),
        Some(hidden) if hidden > 0 => format!("{} ... (+{hidden})", shown.join(" ")),
        _ => shown.join(" "),
    }
}

impl Report for DatabaseDiffReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "veritabanı: {}", self.database)?;
        for comparison in &self.comparisons {
            let diff = &comparison.diff;
            writeln!(output, "\n== {} ({} dosya satırı, {} tablo satırı)", comparison.table, diff.file_rows, diff.database_rows)?;
            if diff.is_empty() {
                writeln!(output, "fark yok")?;
                continue;
            }
            if !diff.missing_in_database.is_empty() {
                writeln!(output, "tabloda olmayan vnum ({}): {}", diff.missing_in_database.len(), vnum_list(&diff.missing_in_database, self.limit))?;
            }
            if !diff.missing_in_file.is_empty() {
                writeln!(output, "dosyada olmayan vnum ({}): {}", diff.missing_in_file.len(), vnum_list(&diff.missing_in_file, self.limit))?;
            }
            if !diff.changed.is_empty() {
                let mut columns: Vec<(&&str, &usize)> = diff.changed_columns.iter().collect();
                columns.sort_by(|left, right| right.1.cmp(left.1).then_with(|| left.0.cmp(right.0)));
                let summary: Vec<String> = columns.iter().map(|(column, count)| format!("{column} ({count})")).collect();
                writeln!(output, "farklı satır: {}; sütunlar: {}", diff.changed.len(), summary.join(", "))?;
                let mut table = TextTable::new(["vnum", "sütun", "dosya", "tablo"]);
                for row in diff.changed.iter().take(self.limit) {
                    for cell in &row.cells {
                        table.add_row([row.vnum.to_string(), cell.column.to_string(), cell.file.clone(), cell.database.clone()]);
                    }
                }
                table.write_to(output)?;
                if diff.changed.len() > self.limit {
                    writeln!(output, "... {} farklı satır daha (--limit)", diff.changed.len() - self.limit)?;
                }
            }
        }
        Ok(())
    }
}

pub struct DatabaseDiffCommand;

/// Loads the file side and reads the table side of one kind.
fn compare_kind(kind: ProtoKind, files: &crate::proto::loader::ProtoFiles, target: &DatabaseTarget) -> Result<KindComparison> {
    fn compare<T>(columns: &[ColumnSpec<T>], file: RecordsByVnum, target: &DatabaseTarget, table: &str) -> Result<DatabaseDiff> {
        let database = fetch_records(target, table, columns)?;
        Ok(compare_records(columns, &file, &database))
    }
    let table = match kind {
        ProtoKind::Item => "item_proto",
        ProtoKind::Mob => "mob_proto",
    };
    let diff = match kind {
        ProtoKind::Item => {
            let items = load_item_proto(&ItemProtoSources { proto: &files.proto, names: &files.names, language_names: &[] })?.items;
            let columns = item_columns();
            compare(&columns, file_records(&columns, &items, |item| item.vnum), target, table)?
        }
        ProtoKind::Mob => {
            let mobs = load_mob_proto(&files.proto, &files.names)?.mobs;
            let columns = mob_columns();
            compare(&columns, file_records(&columns, &mobs, |mob| mob.vnum), target, table)?
        }
    };
    Ok(KindComparison { kind, table: target.table_name(table), diff })
}

impl ToolCommand for DatabaseDiffCommand {
    fn name(&self) -> &'static str {
        "db-diff"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Proto dosyalarını veritabanındaki item_proto / mob_proto tablolarıyla karşılaştırır (fark varsa çıkış kodu 1)")
            .arg(kind_argument(false))
            .arg(Arg::new(CONFIG_ARGUMENT).long(CONFIG_ARGUMENT).value_name("DOSYA").help("db servisinin config dosyası (varsayılan: tools/docker/config/db.conf)"))
            .arg(Arg::new(HOST_ARGUMENT).long(HOST_ARGUMENT).value_name("HOST").default_value(DEFAULT_HOST).help("config'teki host yerine kullanılacak adres"))
            .arg(Arg::new(PORT_ARGUMENT).long(PORT_ARGUMENT).value_name("PORT").value_parser(value_parser!(u16)).default_value(DEFAULT_PORT))
            .arg(
                Arg::new(LIMIT_ARGUMENT)
                    .long(LIMIT_ARGUMENT)
                    .value_name("SAYI")
                    .value_parser(value_parser!(usize))
                    .default_value("30")
                    .help("Metin çıktısında en fazla bu kadar vnum / farklı satır göster"),
            )
            .after_help(
                "Bağlantı: config'teki SQL_PLAYER (kullanıcı, parola, veritabanı), LOCALE ve TABLE_POSTFIX; host/port bu makinedeki\n\
                 yayın adresiyle değiştirilir. Parola hiçbir çıktıda yer almaz. Tablo değerleri `sütun+0` ile okunur (orijinal\n\
                 MIRROR2DB her değeri sayı olarak yazar), dosya tarafı sunucunun yükleyicisinden gelir.\n\n\
                 Örnek:\n  hyunasf-tools proto db-diff\n  hyunasf-tools proto db-diff mob --format json",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let config_path = arguments
            .get_one::<String>(CONFIG_ARGUMENT)
            .map(PathBuf::from)
            .unwrap_or_else(|| context.paths.database_config_file());
        let host = arguments.get_one::<String>(HOST_ARGUMENT).expect("has a default");
        let port = *arguments.get_one::<u16>(PORT_ARGUMENT).expect("has a default");
        let target = DatabaseTarget::from_config(&config_path, host, port)?;

        let kinds = parsed_kind(arguments).map_or_else(|| ProtoKind::ALL.to_vec(), |kind| vec![kind]);
        let directory = conf_directory(arguments, context);
        let mut comparisons = Vec::new();
        for kind in kinds {
            comparisons.push(compare_kind(kind, &read_proto_files(&directory, kind)?, &target)?);
        }
        let differs = comparisons.iter().any(|comparison| !comparison.diff.is_empty());
        let limit = *arguments.get_one::<usize>(LIMIT_ARGUMENT).expect("has a default");
        context.emit(&DatabaseDiffReport { database: target.describe(), comparisons, limit })?;
        Ok(if differs { CommandOutcome::ProblemsFound } else { CommandOutcome::Success })
    }
}
