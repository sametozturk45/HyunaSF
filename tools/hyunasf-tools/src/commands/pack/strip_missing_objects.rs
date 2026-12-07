//! `pack strip-missing-objects -o <folder>`: writes the `areadata.txt` files of the maps without the placed objects
//! whose model or tree exists in no pack, laid out like a pack folder. `tools/install-client-map-pack.sh` packs the
//! folder and lists the pack first, so that its files win over the originals.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::extract::ensure_outside_external_directory;
use super::pack_directory;
use crate::client_assets::missing_objects::{DeadPropertyIndex, strip_dead_objects};
use crate::client_pack::PackCollection;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::Report;
use hyunasf_assets::formats::terrain::property::ObjectProperty;

const OUTPUT_ARGUMENT: &str = "output";
const EXCEPT_PACK_ARGUMENT: &str = "except-pack";
/// Where the property files are, and the file of a map block that lists its placed objects.
const PROPERTY_DIRECTORY: &str = "property/";
const AREA_FILE_SUFFIX: &str = "/areadata.txt";
/// Pack paths of the `ymir work` tree start with the drive the artists used; a pack folder has no drive.
const DRIVE_PREFIX: &str = "d:/";

/// What was removed from one map.
#[derive(Debug, Serialize)]
struct MapReport {
    map: String,
    changed_files: usize,
    removed_objects: usize,
}

#[derive(Debug, Serialize)]
struct StripReport {
    output: String,
    property_files: usize,
    dead_property_crcs: usize,
    area_files: usize,
    changed_files: usize,
    removed_objects: usize,
    maps: Vec<MapReport>,
    /// Missing file -> how many placements named it.
    missing_files: BTreeMap<String, usize>,
}

impl Report for StripReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "{} özellik dosyası okundu; {} numaranın gösterdiği model / ağaç hiçbir pakette yok", self.property_files, self.dead_property_crcs)?;
        writeln!(output, "{} areadata.txt dosyasından {} tanesi değişti, {} yerleşim çıkarıldı -> {}", self.area_files, self.changed_files, self.removed_objects, self.output)?;
        for map in &self.maps {
            writeln!(output, "  {:<40} {:>4} dosya {:>6} yerleşim", map.map, map.changed_files, map.removed_objects)?;
        }
        writeln!(output, "eksik dosyalar ({}):", self.missing_files.len())?;
        for (file, placements) in &self.missing_files {
            writeln!(output, "  {placements:>6} x {file}")?;
        }
        Ok(())
    }
}

pub struct StripMissingObjectsCommand;

impl StripMissingObjectsCommand {
    /// Every property file of every pack, duplicates included: a CRC is dead only when all of them are.
    fn dead_properties(collection: &PackCollection) -> (DeadPropertyIndex, usize) {
        let (mut index, mut property_files) = (DeadPropertyIndex::default(), 0);
        for (_, archive) in collection.archives() {
            let Ok(archive) = archive else { continue };
            for entry in archive.entries().iter().filter(|entry| entry.filename.replace('\\', "/").to_lowercase().starts_with(PROPERTY_DIRECTORY)) {
                if let Some(property) = archive.read(entry).ok().and_then(|data| ObjectProperty::parse(&data).ok()) {
                    index.add(&property, |file| collection.contains(file));
                    property_files += 1;
                }
            }
        }
        (index, property_files)
    }

    /// The distinct `areadata.txt` paths of the packs, sorted.
    fn area_file_paths(collection: &PackCollection) -> Vec<String> {
        let mut paths: Vec<String> = collection.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| entry.filename.replace('\\', "/").to_lowercase())).filter(|path| path.ends_with(AREA_FILE_SUFFIX)).collect();
        paths.sort();
        paths.dedup();
        paths
    }
}

impl ToolCommand for StripMissingObjectsCommand {
    fn name(&self) -> &'static str {
        "strip-missing-objects"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Haritaların areadata.txt dosyalarını, modeli / ağacı hiçbir pakette olmayan yerleşimler çıkarılmış olarak yazar")
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("KLASÖR").required(true).help("Değişen dosyaların paket düzeninde yazılacağı klasör (extern/ altı olamaz)"))
            .arg(Arg::new(EXCEPT_PACK_ARGUMENT).long(EXCEPT_PACK_ARGUMENT).value_name("PAKET").action(ArgAction::Append).help("Okunmayacak paket (bu komutun önceki çıktısından yapılmış paket; birden çok verilebilir)"))
            .after_help("Örnek:\n  hyunasf-tools pack strip-missing-objects -o ../build/tmp/hyunasf_maps --except-pack hyunasf_maps")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let output = PathBuf::from(arguments.get_one::<String>(OUTPUT_ARGUMENT).expect("required argument"));
        ensure_outside_external_directory(&output.join("x"), &context.paths.external_directory())?;
        let excepted: Vec<&String> = arguments.get_many::<String>(EXCEPT_PACK_ARGUMENT).map(Iterator::collect).unwrap_or_default();
        let directory = pack_directory(arguments, context);
        let listed = PackCollection::open(&directory)?;
        // Without the excepted packs the originals are read, however often the result was installed.
        let pack_names = listed.pack_names().iter().filter(|name| !excepted.iter().any(|excepted| excepted.eq_ignore_ascii_case(name))).cloned().collect();
        let collection = PackCollection::with_pack_names(&directory, pack_names);

        let (dead_properties, property_files) = Self::dead_properties(&collection);
        let area_paths = Self::area_file_paths(&collection);
        let mut report = StripReport { output: output.display().to_string(), property_files, dead_property_crcs: dead_properties.dead_count(), area_files: area_paths.len(), changed_files: 0, removed_objects: 0, maps: Vec::new(), missing_files: BTreeMap::new() };
        let mut maps: BTreeMap<String, MapReport> = BTreeMap::new();
        for path in &area_paths {
            let area_data = collection.read(path)?;
            let Some(stripped) = strip_dead_objects(&area_data, |crc| dead_properties.missing_file_of(crc).is_some()) else { continue };
            let target = output.join(path.strip_prefix(DRIVE_PREFIX).unwrap_or(path));
            let parent = target.parent().expect("an area file lies in a block folder");
            std::fs::create_dir_all(parent).with_context(|| format!("{} oluşturulamadı", parent.display()))?;
            std::fs::write(&target, &stripped.content).with_context(|| format!("{} yazılamadı", target.display()))?;

            let map_name = path.split('/').next().unwrap_or_default().to_owned();
            let map = maps.entry(map_name.clone()).or_insert(MapReport { map: map_name, changed_files: 0, removed_objects: 0 });
            map.changed_files += 1;
            map.removed_objects += stripped.removed_crcs.len();
            report.changed_files += 1;
            report.removed_objects += stripped.removed_crcs.len();
            for crc in stripped.removed_crcs {
                let file = dead_properties.missing_file_of(crc).unwrap_or_default().replace('\\', "/").to_lowercase();
                *report.missing_files.entry(file).or_default() += 1;
            }
        }
        report.maps = maps.into_values().collect();
        context.emit(&report)?;
        Ok(CommandOutcome::Success)
    }
}
