//! `proto validate`: checks the proto and name files (see [`crate::proto::validation`]). Exit code 1 on errors.

use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::{conf_directory, kind_argument, parsed_kind};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::issues::IssueReport;
use crate::proto::kind::ProtoKind;
use crate::proto::loader::read_proto_files;
use crate::proto::validation::{ProtoSources, validate_proto};

const ALL_ARGUMENT: &str = "all";

pub struct ValidateCommand;

impl ToolCommand for ValidateCommand {
    fn name(&self) -> &'static str {
        "validate"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Proto ve isim dosyalarını denetler: sunucu yükleyicisinin kararı, tekrarlanan/çakışan vnum, eksik isim (hata varsa çıkış kodu 1)")
            .arg(kind_argument(false))
            .arg(
                Arg::new(ALL_ARGUMENT)
                    .long(ALL_ARGUMENT)
                    .action(ArgAction::SetTrue)
                    .help("Bilgi seviyesindeki notları da göster (proto'da olmayan isim kaydı gibi)"),
            )
            .after_help("TÜR verilmezse item ve mob birlikte denetlenir.\n\nÖrnek:\n  hyunasf-tools proto validate\n  hyunasf-tools proto validate mob --all --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let kinds = parsed_kind(arguments).map_or_else(|| ProtoKind::ALL.to_vec(), |kind| vec![kind]);
        let directory = conf_directory(arguments, context);
        let mut issues = Vec::new();
        for kind in kinds {
            let files = read_proto_files(&directory, kind)?;
            issues.extend(validate_proto(&ProtoSources { kind, proto: &files.proto, names: &files.names }));
        }
        let report = IssueReport::new(issues, arguments.get_flag(ALL_ARGUMENT));
        context.emit(&report)?;
        Ok(report.outcome())
    }
}
