//! `map-info <HARİTA>`: a summary of one map folder below `locale/map/` (by folder name or map index): its index
//! entries, `Setting.txt` values and size, town positions, spawn rules per file and type, the mobs and groups it spawns
//! (with names), and the findings of the map checks for that folder.

use std::io::{self, Write};

use anyhow::{Result, bail};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::data_check::loader::{read_map_folder, read_map_folders};
use crate::data_check::maps::{MapCheck, MapSummary, parse_map_index, summarize_map};
use crate::data_check::{DataCheck, DataReferences, DataSet};
use crate::formats::latin1::decode_latin1;
use crate::game_data::{load_item_catalog, load_mob_catalog};
use crate::issues::{Issue, sort_issues};
use crate::proto::kind::ProtoKind;
use crate::proto::loader::read_proto_files;
use crate::output::{Report, TextTable};

const MAP_ARGUMENT: &str = "map";

pub struct MapInfoCommand;

#[derive(Debug, Serialize)]
struct MapInfoReport {
    summary: MapSummary,
    /// Mob vnum -> name of every spawned mob (and group leader); empty names when unknown.
    monster_names: Vec<(u32, String)>,
    issues: Vec<Issue>,
}

impl Report for MapInfoReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let summary = &self.summary;
        writeln!(output, "harita          : {}", summary.folder)?;
        let indices: Vec<String> = summary.map_indices.iter().map(ToString::to_string).collect();
        writeln!(output, "harita numarası : {}", if indices.is_empty() { "index'te yok".to_string() } else { indices.join(", ") })?;
        match &summary.settings {
            Some(settings) => {
                let (width, height) = summary.size_in_meters.unwrap_or_default();
                writeln!(output, "boyut           : {} x {} blok, CellScale {} ({width} x {height} m)", settings.width, settings.height, settings.cell_scale)?;
                writeln!(output, "taban konumu    : {}, {}", settings.base_x, settings.base_y)?;
            }
            None => writeln!(output, "Setting.txt     : yok")?,
        }
        let towns: Vec<String> = summary.town_positions.iter().map(|(x, y)| format!("({x}, {y})")).collect();
        writeln!(output, "şehir konumları : {}", if towns.is_empty() { "yok".to_string() } else { towns.join(" ") })?;
        for (name, size) in &summary.binary_files {
            writeln!(output, "{name:<16}: {size} bayt")?;
        }
        if !summary.other_files.is_empty() {
            writeln!(output, "diğer dosyalar  : {}", summary.other_files.join(", "))?;
        }
        writeln!(output)?;
        let mut rules = TextTable::new(["dosya", "m", "g", "r", "e", "s"]);
        for (file, counts) in &summary.rules_per_file {
            let count = |kind: &str| counts.get(kind).copied().unwrap_or(0).to_string();
            rules.add_row([file.clone(), count("m"), count("g"), count("r"), count("e"), count("s")]);
        }
        rules.write_to(output)?;
        writeln!(output)?;
        writeln!(output, "canavar ({}), grup ({}), grup grubu ({})", summary.monster_vnums.len(), summary.group_vnums.len(), summary.group_group_vnums.len())?;
        let mut monsters = TextTable::new(["vnum", "ad"]);
        for (vnum, name) in &self.monster_names {
            monsters.add_row([vnum.to_string(), name.clone()]);
        }
        monsters.write_to(output)?;
        if !self.issues.is_empty() {
            writeln!(output)?;
            let mut issues = TextTable::new(["seviye", "konum", "açıklama"]);
            for issue in &self.issues {
                issues.add_row([issue.severity.label().to_string(), issue.location.clone(), issue.message.clone()]);
            }
            issues.write_to(output)?;
        }
        Ok(())
    }
}

/// Mob vnum -> name from `mob_proto.txt` + `mob_names.txt` (empty when the tables cannot be read).
fn mob_names(conf_directory: &std::path::Path) -> std::collections::BTreeMap<u32, String> {
    let Ok(files) = read_proto_files(conf_directory, ProtoKind::Mob) else { return Default::default() };
    let Ok(loaded) = hyunasf_proto::mob_proto::load_mob_proto(&files.proto, &files.names) else { return Default::default() };
    loaded.mobs.iter().map(|mob| (mob.vnum, decode_latin1(mob.locale_name.as_bytes()))).collect()
}

impl ToolCommand for MapInfoCommand {
    fn name(&self) -> &'static str {
        "map-info"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Bir haritanın özeti: ayarlar, boyut, şehir konumu, spawn kuralları, doğan canavarlar ve harita bulguları")
            .arg(Arg::new(MAP_ARGUMENT).required(true).value_name("HARİTA").help("map/ altındaki klasör adı ya da index'teki harita numarası"))
            .after_help("Örnekler:\n  hyunasf-tools map-info metin2_map_a1\n  hyunasf-tools map-info 1 --format json")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let wanted = arguments.get_one::<String>(MAP_ARGUMENT).expect("required");
        let map_directory = context.paths.locale_directory().join("map");
        let index_text = std::fs::read(map_directory.join("index")).map(|bytes| decode_latin1(&bytes)).unwrap_or_default();
        let (entries, _) = parse_map_index(&index_text);
        let folder_name = match wanted.parse::<i32>() {
            Ok(map_index) => match entries.iter().find(|entry| entry.map_index == map_index) {
                Some(entry) => entry.folder.clone(),
                None => bail!("index'te {map_index} numaralı harita yok"),
            },
            Err(_) => wanted.clone(),
        };
        let folder_path = map_directory.join(&folder_name);
        if !folder_path.is_dir() {
            bail!("harita klasörü yok: {}", folder_path.display());
        }
        let folder = read_map_folder(&folder_path)?;
        let summary = summarize_map(&folder, &entries);

        // The checks of this folder: run the map check over all folders (overlaps need them) and keep this one's.
        let conf = context.paths.conf_directory();
        let locale = context.paths.locale_directory();
        let text = |file: &str| std::fs::read(locale.join(file)).map(|bytes| decode_latin1(&bytes)).unwrap_or_default();
        let references = DataReferences::new(load_item_catalog(&conf).unwrap_or_default(), load_mob_catalog(&conf).unwrap_or_default(), &text("group.txt"), &text("group_group.txt"));
        let data = DataSet { map_index: Some(index_text), maps: read_map_folders(&map_directory)?, references, ..DataSet::default() };
        let folder_prefix = format!("map/{folder_name}");
        let line_numbers: Vec<String> = entries.iter().filter(|entry| entry.folder == folder_name).map(|entry| format!("map/index:{}", entry.line)).collect();
        let mut issues: Vec<Issue> = MapCheck
            .check(&data)
            .into_iter()
            .filter(|issue| issue.location == folder_prefix || issue.location.starts_with(&format!("{folder_prefix}/")) || line_numbers.contains(&issue.location))
            .collect();
        sort_issues(&mut issues);

        let names = mob_names(&conf);
        let monster_names = summary.monster_vnums.iter().map(|vnum| (*vnum, names.get(vnum).cloned().unwrap_or_default())).collect();
        context.emit(&MapInfoReport { summary, monster_names, issues })?;
        Ok(CommandOutcome::Success)
    }
}
