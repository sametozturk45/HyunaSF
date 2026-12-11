//! `pack split -o <folder>`: writes the packs in the form the repository keeps them: the pack list, every listed
//! pack's index, and its data file cut into parts small enough for a git host (see
//! [`crate::client_pack::data_file`]). The client reads the result as it is; nothing has to be joined again.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::extract::ensure_outside_external_directory;
use super::{open_collection, readable_size};
use crate::client_pack::archive::{DATA_FILE_EXTENSION, INDEX_FILE_EXTENSION};
use crate::client_pack::collection::PACK_LIST_FILE_NAME;
use crate::client_pack::data_file::{DEFAULT_DATA_PART_SIZE, split_data_file};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::Report;

const OUTPUT_ARGUMENT: &str = "output";
const PART_SIZE_ARGUMENT: &str = "part-size-mb";

const BYTES_PER_MEBIBYTE: u64 = 1024 * 1024;

#[derive(Debug, Serialize)]
struct SplitPack {
    name: String,
    data_file_bytes: u64,
    parts: usize,
}

#[derive(Debug, Serialize)]
struct SplitReport {
    source: String,
    output: String,
    part_size_bytes: u64,
    packs: Vec<SplitPack>,
}

impl Report for SplitReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        for pack in &self.packs {
            writeln!(output, "{:<28} {:>10}  {} dosya", pack.name, readable_size(pack.data_file_bytes), pack.parts)?;
        }
        let total_bytes: u64 = self.packs.iter().map(|pack| pack.data_file_bytes).sum();
        let total_parts: usize = self.packs.iter().map(|pack| pack.parts).sum();
        writeln!(output, "{} paket, {} veri, {} veri dosyası (parça en çok {}) -> {}", self.packs.len(), readable_size(total_bytes), total_parts, readable_size(self.part_size_bytes), self.output)
    }
}

fn copy_file(source: &Path, target: &Path) -> Result<()> {
    std::fs::copy(source, target).with_context(|| format!("{} -> {} kopyalanamadı", source.display(), target.display()))?;
    Ok(())
}

pub struct SplitCommand;

impl ToolCommand for SplitCommand {
    fn name(&self) -> &'static str {
        "split"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Paketleri depoda tutulan biçimde yazar: büyük veri dosyaları parçalara bölünür (client parçaları doğrudan okur)")
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("KLASÖR").required(true).help("Yazılacak paket klasörü (boş olmalı; extern/ altı olamaz)"))
            .arg(
                Arg::new(PART_SIZE_ARGUMENT)
                    .long(PART_SIZE_ARGUMENT)
                    .value_name("MB")
                    .value_parser(value_parser!(u64).range(1..))
                    .help(format!("Bir parçanın en büyük boyutu, MiB (varsayılan: {})", DEFAULT_DATA_PART_SIZE / BYTES_PER_MEBIBYTE)),
            )
            .after_help("Örnek:\n  hyunasf-tools pack split --pack-dir \"../extern/Source/Gelismis_Nidavelir2/Client/Client/pack\" -o ../data/client/pack")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let output = PathBuf::from(arguments.get_one::<String>(OUTPUT_ARGUMENT).expect("required argument"));
        ensure_outside_external_directory(&output.join(PACK_LIST_FILE_NAME), &context.paths.external_directory())?;
        let part_size = arguments.get_one::<u64>(PART_SIZE_ARGUMENT).map(|mebibytes| mebibytes * BYTES_PER_MEBIBYTE).unwrap_or(DEFAULT_DATA_PART_SIZE);

        let collection = open_collection(arguments, context)?;
        let source = collection.directory();
        std::fs::create_dir_all(&output).with_context(|| format!("{} oluşturulamadı", output.display()))?;
        if std::fs::read_dir(&output).with_context(|| format!("{} okunamadı", output.display()))?.next().is_some() {
            bail!("{} boş değil; eski parçalar yenilerine karışmasın diye boş bir klasöre yazılır", output.display());
        }

        copy_file(&source.join(PACK_LIST_FILE_NAME), &output.join(PACK_LIST_FILE_NAME))?;
        let mut packs = Vec::new();
        for name in collection.pack_names() {
            let index_file_name = format!("{name}.{INDEX_FILE_EXTENSION}");
            let data_file_name = format!("{name}.{DATA_FILE_EXTENSION}");
            copy_file(&source.join(&index_file_name), &output.join(&index_file_name))?;
            let data_file_bytes = collection.archive(name)?.data_size()?;
            let parts = split_data_file(&source.join(&data_file_name), &output.join(&data_file_name), part_size)?;
            packs.push(SplitPack { name: name.clone(), data_file_bytes, parts });
        }
        context.emit(&SplitReport { source: source.display().to_string(), output: output.display().to_string(), part_size_bytes: part_size, packs })?;
        Ok(CommandOutcome::Success)
    }
}
