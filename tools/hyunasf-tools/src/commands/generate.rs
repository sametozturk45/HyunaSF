//! `generate <hedef> [--check | --write | --output DOSYA]`: regenerates a derived source file of the repository (see
//! [`crate::generators`]). Without options the text goes to the standard output; `--check` compares it with the
//! committed file (exit code 1 when different), `--write` replaces the committed file, `--output` writes elsewhere.
//!
//! The targets live in other owners' folders (`src/game`, `tests/`), so the tool never writes there on its own: only
//! `--write` does, on request.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::generators::{SourceGenerator, first_different_line, registry};
use crate::output::Report;

const CHECK_ARGUMENT: &str = "check";
const WRITE_ARGUMENT: &str = "write";
const OUTPUT_ARGUMENT: &str = "output";

pub struct GenerateCommand;

/// Result of `--check` / `--write` / `--output`.
#[derive(Debug, Serialize)]
struct GenerateReport {
    generator: &'static str,
    target: String,
    /// `up-to-date`, `different`, `missing`, `written`.
    status: &'static str,
    /// First line that differs from the target (`--check`).
    first_different_line: Option<usize>,
    lines: usize,
}

impl Report for GenerateReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        match self.status {
            "up-to-date" => writeln!(output, "{}: güncel ({} satır, üretilen çıktı ile aynı)", self.target, self.lines),
            "different" => writeln!(output, "{}: farklı, ilk farklı satır {} (yenilemek için: generate {} --write)", self.target, self.first_different_line.unwrap_or(0), self.generator),
            "missing" => writeln!(output, "{}: dosya yok", self.target),
            _ => writeln!(output, "{} yazıldı ({} satır)", self.target, self.lines),
        }
    }
}

/// The clap definition of one generator's sub command.
fn generator_definition(generator: &dyn SourceGenerator) -> Command {
    Command::new(generator.name())
        .about(generator.description())
        .after_help(format!("Hedef dosya: {}", generator.target()))
        .arg(Arg::new(CHECK_ARGUMENT).long(CHECK_ARGUMENT).action(ArgAction::SetTrue).help("Hedef dosyayla karşılaştır; farklıysa çıkış kodu 1"))
        .arg(Arg::new(WRITE_ARGUMENT).long(WRITE_ARGUMENT).action(ArgAction::SetTrue).conflicts_with(CHECK_ARGUMENT).help("Hedef dosyanın üzerine yaz"))
        .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("DOSYA").conflicts_with_all([CHECK_ARGUMENT, WRITE_ARGUMENT]).help("Başka bir dosyaya yaz"))
}

impl ToolCommand for GenerateCommand {
    fn name(&self) -> &'static str {
        "generate"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("Orijinal C++ kaynağından / dosya ağacından türetilen kaynak dosyalarını üretir (eski tools/gen-*.py betiklerinin karşılığı)")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .after_help("Örnekler:\n  hyunasf-tools generate experience-table --check\n  hyunasf-tools generate client-packet-table > /tmp/table.rs\n  hyunasf-tools generate tests-manifest --write");
        registry().iter().fold(command, |command, generator| command.subcommand(generator_definition(generator.as_ref())))
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (name, sub_arguments) = arguments.subcommand().expect("clap requires a sub command");
        let generators = registry();
        let generator = generators.iter().find(|generator| generator.name() == name).expect("registered generator");
        let repository_root = context.paths.repository_root();
        let content = generator.generate(repository_root)?;
        let lines = content.lines().count();
        let target_path = repository_root.join(generator.target());

        let destination: Option<PathBuf> = if sub_arguments.get_flag(WRITE_ARGUMENT) {
            Some(target_path.clone())
        } else {
            sub_arguments.get_one::<String>(OUTPUT_ARGUMENT).map(PathBuf::from)
        };
        if let Some(path) = destination {
            std::fs::write(&path, &content).with_context(|| format!("{} yazılamadı", path.display()))?;
            context.emit(&GenerateReport { generator: generator.name(), target: path.display().to_string(), status: "written", first_different_line: None, lines })?;
            return Ok(CommandOutcome::Success);
        }
        if !sub_arguments.get_flag(CHECK_ARGUMENT) {
            context.emit_raw(content.as_bytes())?;
            return Ok(CommandOutcome::Success);
        }

        let target = generator.target().to_string();
        let Ok(committed) = std::fs::read_to_string(&target_path) else {
            context.emit(&GenerateReport { generator: generator.name(), target, status: "missing", first_different_line: None, lines })?;
            return Ok(CommandOutcome::ProblemsFound);
        };
        let difference = first_different_line(&committed, &content);
        let status = if difference.is_none() { "up-to-date" } else { "different" };
        context.emit(&GenerateReport { generator: generator.name(), target, status, first_different_line: difference, lines })?;
        Ok(if difference.is_none() { CommandOutcome::Success } else { CommandOutcome::ProblemsFound })
    }
}
