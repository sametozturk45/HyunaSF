//! `data-check`: validates the locale data files (drops, groups, chests, shops, crafting, fishing, server texts,
//! `translate.lua`, maps) with `file:line` findings. The rules live in [`crate::data_check`]; this command picks the
//! checks, loads their files and prints the shared [`IssueReport`]. Exits with code 1 when an error is found.

use std::io::{self, Write};

use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};
use clap::builder::PossibleValuesParser;
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::data_check::loader::load_data_set;
use crate::data_check::{DataCheck, registry, run_checks};
use crate::issues::IssueReport;
use crate::output::{Report, TextTable};

const CHECK_ARGUMENT: &str = "check";
const ALL_ARGUMENT: &str = "all";
const LIST_ARGUMENT: &str = "list";

pub struct DataCheckCommand;

/// `--list`: the checks with their files.
#[derive(Debug, Serialize)]
struct CheckListReport {
    checks: Vec<CheckDescription>,
}

#[derive(Debug, Serialize)]
struct CheckDescription {
    name: &'static str,
    description: &'static str,
    files: Vec<&'static str>,
}

impl Report for CheckListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["denetim", "açıklama"]);
        for check in &self.checks {
            table.add_row([check.name.to_string(), check.description.to_string()]);
        }
        table.write_to(output)
    }
}

fn selected_checks(arguments: &ArgMatches) -> Vec<Box<dyn DataCheck>> {
    let names: Vec<&String> = arguments.get_many::<String>(CHECK_ARGUMENT).map(Iterator::collect).unwrap_or_default();
    registry().into_iter().filter(|check| names.is_empty() || names.iter().any(|name| *name == check.name())).collect()
}

impl ToolCommand for DataCheckCommand {
    fn name(&self) -> &'static str {
        "data-check"
    }

    fn definition(&self) -> Command {
        let names: Vec<&'static str> = registry().iter().map(|check| check.name()).collect();
        Command::new(self.name())
            .about("Sunucu veri dosyalarını (drop, grup, sandık, dükkan, cube, balık, metinler, translate.lua, haritalar) satır numarasıyla denetler")
            .arg(
                Arg::new(CHECK_ARGUMENT)
                    .value_name("DENETİM")
                    .action(ArgAction::Append)
                    .value_parser(PossibleValuesParser::new(names))
                    .help("Çalıştırılacak denetimler (varsayılan: hepsi; liste için --list)"),
            )
            .arg(Arg::new(ALL_ARGUMENT).long(ALL_ARGUMENT).action(ArgAction::SetTrue).help("Bilgi seviyesindeki notları da göster"))
            .arg(Arg::new(LIST_ARGUMENT).long(LIST_ARGUMENT).action(ArgAction::SetTrue).help("Denetimleri ve okudukları dosyaları listele"))
            .after_help("Örnekler:\n  hyunasf-tools data-check\n  hyunasf-tools data-check drops groups --all\n  hyunasf-tools data-check maps --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let checks = selected_checks(arguments);
        if arguments.get_flag(LIST_ARGUMENT) {
            let checks = checks
                .iter()
                .map(|check| CheckDescription { name: check.name(), description: check.description(), files: check.locale_files().to_vec() })
                .collect();
            context.emit(&CheckListReport { checks })?;
            return Ok(CommandOutcome::Success);
        }
        let (data, mut issues) = load_data_set(&context.paths, &checks)?;
        issues.extend(run_checks(&checks, &data));
        let report = IssueReport::new(issues, arguments.get_flag(ALL_ARGUMENT));
        context.emit(&report)?;
        Ok(report.outcome())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_can_be_selected_by_name() {
        let matches = DataCheckCommand.definition().try_get_matches_from(["data-check", "drops", "maps"]).unwrap();
        let names: Vec<&str> = selected_checks(&matches).iter().map(|check| check.name()).collect();
        assert_eq!(names, ["drops", "maps"]);
        assert!(DataCheckCommand.definition().try_get_matches_from(["data-check", "nope"]).is_err());
    }
}
