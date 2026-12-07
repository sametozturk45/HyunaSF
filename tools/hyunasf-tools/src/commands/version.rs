//! `version`: prints the program version and where it found the data (handy to check the setup).

use std::io::{self, Write};

use anyhow::Result;
use clap::{ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::Report;

pub struct VersionCommand;

#[derive(Serialize)]
struct VersionReport {
    program: &'static str,
    version: &'static str,
    repository_root: String,
    legacy_data_found: bool,
}

impl Report for VersionReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{} {}", self.program, self.version)?;
        let data_state = if self.legacy_data_found { "bulundu" } else { "BULUNAMADI" };
        writeln!(output, "depo kökü: {} (orijinal veri {data_state})", self.repository_root)
    }
}

impl ToolCommand for VersionCommand {
    fn name(&self) -> &'static str {
        "version"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Sürümü ve kullanılan depo kökünü gösterir")
            .after_help("Örnek:\n  hyunasf-tools version\n  hyunasf-tools version --format json")
    }

    fn run(&self, _arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        context.emit(&VersionReport {
            program: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            repository_root: context.paths.repository_root().display().to_string(),
            legacy_data_found: context.paths.legacy_server_directory().is_dir(),
        })?;
        Ok(CommandOutcome::Success)
    }
}
