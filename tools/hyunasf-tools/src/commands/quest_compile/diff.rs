//! `quest-compile diff <SOL> <SAĞ>`: compares two compiled `object/` trees file by file (see
//! [`crate::quest::compiler::tree_diff`]). Exits with code 1 when they are not equivalent (white space differences
//! are tolerated, but listed).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::quest::compiler::tree_diff::{FileDifference, TreeDifference, compare_trees};
use crate::quest::loader::read_directory_files;

const LEFT_ARGUMENT: &str = "left";
const RIGHT_ARGUMENT: &str = "right";
const ALL_ARGUMENT: &str = "all";

/// How many paths per list the text output shows without `--all`.
const DEFAULT_LIST_LIMIT: usize = 30;

pub struct DiffCommand;

/// Reads a tree into relative path -> content.
pub fn read_tree(directory: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    if !directory.is_dir() {
        bail!("klasör yok: {}", directory.display());
    }
    Ok(read_directory_files(directory)?.into_iter().map(|file| (file.relative_path, file.content)).collect())
}

/// The comparison with the names of both sides.
#[derive(Debug, Serialize)]
pub struct DiffReport {
    pub left: String,
    pub right: String,
    pub difference: TreeDifference,
    /// Text output limit per list (`None`: everything).
    #[serde(skip)]
    pub list_limit: Option<usize>,
}

impl DiffReport {
    pub fn new(left: String, right: String, difference: TreeDifference, list_limit: Option<usize>) -> Self {
        Self { left, right, difference, list_limit }
    }

    fn write_paths(&self, output: &mut dyn Write, title: &str, paths: &[String]) -> io::Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        writeln!(output, "{title} ({}):", paths.len())?;
        let shown = self.list_limit.unwrap_or(usize::MAX);
        for path in paths.iter().take(shown) {
            writeln!(output, "  {path}")?;
        }
        if paths.len() > shown {
            writeln!(output, "  ... +{} (hepsi için --all)", paths.len() - shown)?;
        }
        Ok(())
    }
}

impl Report for DiffReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let difference = &self.difference;
        writeln!(output, "sol: {}", self.left)?;
        writeln!(output, "sağ: {}", self.right)?;
        self.write_paths(output, "yalnız solda", &difference.only_left)?;
        self.write_paths(output, "yalnız sağda", &difference.only_right)?;
        if !difference.differing.is_empty() {
            let mut table = TextTable::new(["dosya", "fark", "ilk farklı satır"]);
            let shown = self.list_limit.unwrap_or(usize::MAX);
            for file in difference.differing.iter().take(shown) {
                let kind = match file.difference {
                    FileDifference::WhiteSpaceOnly => "yalnız boşluk",
                    FileDifference::Content => "içerik",
                };
                table.add_row([file.path.clone(), kind.to_string(), file.first_differing_line.to_string()]);
            }
            table.write_to(output)?;
            if difference.differing.len() > shown {
                writeln!(output, "... +{} (hepsi için --all)", difference.differing.len() - shown)?;
            }
        }
        let verdict = if difference.is_identical() {
            "bayt bayt aynı"
        } else if difference.is_equivalent() {
            "yalnız boşluk farkı var"
        } else {
            "FARKLI"
        };
        writeln!(
            output,
            "sonuç: {verdict} ({} aynı, {} farklı, {} yalnız solda, {} yalnız sağda)",
            difference.identical_count,
            difference.differing.len(),
            difference.only_left.len(),
            difference.only_right.len()
        )
    }
}

impl ToolCommand for DiffCommand {
    fn name(&self) -> &'static str {
        "diff"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("İki derlenmiş quest ağacını (object/) dosya dosya karşılaştırır (eşdeğer değilse çıkış kodu 1)")
            .arg(Arg::new(LEFT_ARGUMENT).required(true).value_name("SOL").help("birinci object/ klasörü"))
            .arg(Arg::new(RIGHT_ARGUMENT).required(true).value_name("SAĞ").help("ikinci object/ klasörü"))
            .arg(Arg::new(ALL_ARGUMENT).long(ALL_ARGUMENT).action(ArgAction::SetTrue).help("Listeleri kısaltmadan göster"))
            .after_help("Örnek:\n  hyunasf-tools quest-compile diff build/quest-compile/object data/server/locale/quest/object")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let left = arguments.get_one::<String>(LEFT_ARGUMENT).expect("required");
        let right = arguments.get_one::<String>(RIGHT_ARGUMENT).expect("required");
        let difference = compare_trees(&read_tree(Path::new(left))?, &read_tree(Path::new(right))?);
        let limit = if arguments.get_flag(ALL_ARGUMENT) { None } else { Some(DEFAULT_LIST_LIMIT) };
        let equivalent = difference.is_equivalent();
        context.emit(&DiffReport::new(left.clone(), right.clone(), difference, limit))?;
        Ok(if equivalent { CommandOutcome::Success } else { CommandOutcome::ProblemsFound })
    }
}
