//! `pack extract <path-in-pack> -o <file>`: one file's decoded content.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::open_collection;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::Report;

const PATH_ARGUMENT: &str = "path";
const OUTPUT_ARGUMENT: &str = "output";
const PACK_ARGUMENT: &str = "pack";

#[derive(Debug, Serialize)]
struct ExtractReport {
    path: String,
    pack: String,
    bytes: usize,
    output: String,
}

impl Report for ExtractReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{} ({} paketi, {} bayt) -> {}", self.path, self.pack, self.bytes, self.output)
    }
}

/// Refuses to write into the read only reference material (`extern/`).
pub(crate) fn ensure_outside_external_directory(target: &Path, external_directory: &Path) -> Result<()> {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let target = absolute(target);
    let external = absolute(external_directory);
    let external = external.canonicalize().unwrap_or(external);
    // The file itself usually does not exist yet: resolve the nearest existing ancestor instead.
    let resolved_ancestor = target.ancestors().skip(1).find_map(|ancestor| ancestor.canonicalize().ok());
    if target.starts_with(&external) || resolved_ancestor.is_some_and(|ancestor| ancestor.starts_with(&external)) {
        bail!("{} extern/ altında; oraya yazılmaz (salt okunur kaynak), build/ altına yaz", target.display());
    }
    Ok(())
}

pub struct ExtractCommand;

impl ToolCommand for ExtractCommand {
    fn name(&self) -> &'static str {
        "extract"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paketlerdeki bir dosyayı çözüp diske yazar")
            .arg(Arg::new(PATH_ARGUMENT).value_name("YOL").required(true).help("Paket içindeki yol (ör. icon/item/00010.tga); büyük/küçük harf ayırmaz"))
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("DOSYA").required(true).help("Yazılacak dosya (extern/ altı olamaz)"))
            .arg(Arg::new(PACK_ARGUMENT).long(PACK_ARGUMENT).value_name("PAKET").help("Sadece bu paketten oku (verilmezse istemcinin arama sırası)"))
            .after_help("Örnek:\n  hyunasf-tools pack extract icon/item/00010.tga -o ../build/tmp/00010.tga")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let path = arguments.get_one::<String>(PATH_ARGUMENT).expect("required argument");
        let output = PathBuf::from(arguments.get_one::<String>(OUTPUT_ARGUMENT).expect("required argument"));
        ensure_outside_external_directory(&output, &context.paths.external_directory())?;

        let collection = open_collection(arguments, context)?;
        let (pack_name, content) = match arguments.get_one::<String>(PACK_ARGUMENT) {
            Some(pack_name) => {
                let archive = collection.archive(pack_name)?;
                let entry = archive.find(path).ok_or_else(|| anyhow!("'{path}' {pack_name} paketinde yok"))?;
                (archive.name().to_string(), archive.read(entry)?)
            }
            None => {
                let located = collection.find(path).ok_or_else(|| anyhow!("'{path}' hiçbir pakette yok"))?;
                (located.archive.name().to_string(), located.read()?)
            }
        };
        if let Some(parent) = output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
        }
        std::fs::write(&output, &content).with_context(|| format!("{} yazılamadı", output.display()))?;
        context.emit(&ExtractReport { path: path.to_lowercase(), pack: pack_name, bytes: content.len(), output: output.display().to_string() })?;
        Ok(CommandOutcome::Success)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_directory_is_protected() {
        let external = Path::new("/repository/extern");
        assert!(ensure_outside_external_directory(Path::new("/repository/extern/Source/a.tga"), external).is_err());
        assert!(ensure_outside_external_directory(Path::new("/repository/extern/new/deep/a.tga"), external).is_err());
        assert!(ensure_outside_external_directory(Path::new("/repository/build/a.tga"), external).is_ok());
    }
}
