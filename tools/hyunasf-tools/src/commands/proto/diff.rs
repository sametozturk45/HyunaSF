//! `proto diff`: differences between two proto files (proto text, JSON or CSV exports, mixed). Exit code 1 when they
//! differ, like `diff`.

use std::io::{self, Write};
use std::path::Path;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command, value_parser};
use serde::Serialize;

use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::proto::diff::{ProtoDiff, diff_tables};
use crate::proto::loader::read_table;

const BEFORE_ARGUMENT: &str = "before";
const AFTER_ARGUMENT: &str = "after";
const LIMIT_ARGUMENT: &str = "limit";

/// How many vnums of the added / removed lists the text output prints per line group.
const VNUMS_PER_LINE: usize = 12;

#[derive(Debug, Serialize)]
struct DiffReport {
    before: String,
    after: String,
    #[serde(flatten)]
    diff: ProtoDiff,
    /// Text output only: how many changed rows to print.
    #[serde(skip)]
    limit: usize,
}

fn write_vnum_list(output: &mut dyn Write, title: &str, vnums: &[String]) -> io::Result<()> {
    if vnums.is_empty() {
        return Ok(());
    }
    writeln!(output, "{title} ({}):", vnums.len())?;
    for chunk in vnums.chunks(VNUMS_PER_LINE) {
        writeln!(output, "  {}", chunk.join(" "))?;
    }
    Ok(())
}

impl Report for DiffReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let diff = &self.diff;
        if diff.is_empty() {
            return writeln!(output, "fark yok");
        }
        if !diff.columns_removed.is_empty() || !diff.columns_added.is_empty() {
            writeln!(output, "sütunlar: silinen [{}], eklenen [{}]", diff.columns_removed.join(", "), diff.columns_added.join(", "))?;
        }
        write_vnum_list(output, "silinen vnum", &diff.removed)?;
        write_vnum_list(output, "eklenen vnum", &diff.added)?;
        if !diff.changed.is_empty() {
            writeln!(output, "değişen vnum ({}):", diff.changed.len())?;
            let mut table = TextTable::new(["vnum", "sütun", "önce", "sonra"]);
            for row in diff.changed.iter().take(self.limit) {
                for change in &row.changes {
                    table.add_row([row.vnum.clone(), change.column.clone(), change.before.clone(), change.after.clone()]);
                }
            }
            table.write_to(output)?;
            if diff.changed.len() > self.limit {
                writeln!(output, "... {} değişen vnum daha (--limit)", diff.changed.len() - self.limit)?;
            }
        }
        Ok(())
    }
}

pub struct DiffCommand;

impl ToolCommand for DiffCommand {
    fn name(&self) -> &'static str {
        "diff"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("İki proto dosyasını vnum ve sütun adına göre karşılaştırır (proto metni, .json ya da .csv); fark varsa çıkış kodu 1")
            .arg(Arg::new(BEFORE_ARGUMENT).value_name("ÖNCE").required(true))
            .arg(Arg::new(AFTER_ARGUMENT).value_name("SONRA").required(true))
            .arg(
                Arg::new(LIMIT_ARGUMENT)
                    .long(LIMIT_ARGUMENT)
                    .value_name("SAYI")
                    .value_parser(value_parser!(usize))
                    .default_value("50")
                    .help("Metin çıktısında en fazla bu kadar değişen vnum göster"),
            )
            .after_help("Örnek:\n  hyunasf-tools proto diff ../extern/legacy/server/main/srv1/share/conf/item_proto.txt ../build/item_proto.txt")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let before = arguments.get_one::<String>(BEFORE_ARGUMENT).expect("required argument");
        let after = arguments.get_one::<String>(AFTER_ARGUMENT).expect("required argument");
        let diff = diff_tables(&read_table(Path::new(before), None)?, &read_table(Path::new(after), None)?);
        let outcome = if diff.is_empty() { CommandOutcome::Success } else { CommandOutcome::ProblemsFound };
        let limit = *arguments.get_one::<usize>(LIMIT_ARGUMENT).expect("has a default");
        context.emit(&DiffReport { before: before.clone(), after: after.clone(), diff, limit })?;
        Ok(outcome)
    }
}
