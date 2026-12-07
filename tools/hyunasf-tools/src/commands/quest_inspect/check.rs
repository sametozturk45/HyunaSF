//! `quest-inspect check`: consistency of the compiled tree with `questnpc.txt` and the server's loading rules
//! (see [`crate::quest::consistency`]). Exits with code 1 when an error is found, so it can guard a build.

use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::load_tree;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::issues::IssueReport;
use crate::quest::consistency::check_consistency;
use crate::quest::loader::read_quest_npc_list;

const ALL_ARGUMENT: &str = "all";

pub struct CheckCommand;

impl ToolCommand for CheckCommand {
    fn name(&self) -> &'static str {
        "check"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Quest ağacının questnpc.txt ve sunucunun yükleme kurallarıyla tutarlılığını denetler (hata varsa çıkış kodu 1)")
            .arg(
                Arg::new(ALL_ARGUMENT)
                    .long(ALL_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Bilgi seviyesindeki notları da göster (scriptsiz questnpc kaydı gibi)"),
            )
            .after_help("Örnek:\n  hyunasf-tools quest-inspect check\n  hyunasf-tools quest-inspect check --all --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (directory, tree) = load_tree(arguments, context)?;
        let npc_list = read_quest_npc_list(&directory)?;
        let report = IssueReport::new(check_consistency(&tree, &npc_list), arguments.get_flag(ALL_ARGUMENT));
        context.emit(&report)?;
        Ok(report.outcome())
    }
}
