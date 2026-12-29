//! The file I/O of the friendly pages: reads the proto files, the quest tree and runs the checks through the
//! `hyunasf_tools` library, and hands back the pure models of this module. Everything here blocks; the interface
//! calls it from background threads.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::formats::proto_text::ProtoTextTable;
use hyunasf_tools::client_pack::PackCollection;
use hyunasf_tools::issues::Issue;
use hyunasf_tools::localization::{LanguageCode, LocalizedNames};
use hyunasf_tools::proto::browse::DisplayNames;
use hyunasf_tools::proto::kind::ProtoKind;
use hyunasf_tools::proto::loader::read_proto_files;
use hyunasf_tools::proto::validation::{ProtoSources, validate_proto};
use hyunasf_tools::quest::consistency::check_consistency;
use hyunasf_tools::quest::contents::{QuestContents, build_quest_contents};
use hyunasf_tools::quest::loader::{analyse_scripts, read_library_scripts, read_object_tree, read_quest_function_list, read_quest_npc_list, read_quest_source_texts, server_functions};
use hyunasf_tools::quest::lua_runtime::StandardLibrary;
use hyunasf_tools::quest::natives::build_native_usage;
use hyunasf_tools::quest::object_tree::QuestTree;
use hyunasf_tools::quest::texts::QuestTexts;

use super::checks::{CheckSection, CheckSummary};
use super::quests::{QuestDetail, QuestOverview, build_function_progress, build_quest_summaries, describe_quests};
use super::localized::{localize_items, localize_mobs};
use super::records::{ItemRecord, MobRecord, build_item_records, build_mob_records};

/// Items and mobs of the server data.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub items: Vec<ItemRecord>,
    pub mobs: Vec<MobRecord>,
    /// The client's names in every language; `None` when the client packs are not there.
    pub names: Option<Arc<LocalizedNames>>,
    /// The language the records' names are in.
    pub language: LanguageCode,
}

impl Default for Catalog {
    fn default() -> Self {
        Self { items: Vec::new(), mobs: Vec::new(), names: None, language: LanguageCode::Tr }
    }
}

impl Catalog {
    pub fn item(&self, vnum: u32) -> Option<&ItemRecord> {
        self.items.iter().find(|item| (item.vnum..=item.vnum_end).contains(&vnum))
    }

    pub fn mob(&self, vnum: u32) -> Option<&MobRecord> {
        self.mobs.iter().find(|mob| mob.vnum == vnum)
    }

    /// The same catalog with its names in `language`.
    pub fn with_language(&self, language: LanguageCode) -> Self {
        let mut catalog = self.clone();
        catalog.language = language;
        if let Some(names) = &self.names {
            localize_items(&mut catalog.items, names, language);
            localize_mobs(&mut catalog.mobs, names, language);
        }
        catalog
    }
}

fn read_tables(conf_directory: &Path, kind: ProtoKind) -> Result<(ProtoTextTable, DisplayNames)> {
    let files = read_proto_files(conf_directory, kind)?;
    let table = ProtoTextTable::parse(kind.proto_file_name(), &files.proto);
    let names = DisplayNames::from_table(&ProtoTextTable::parse(kind.names_file_name(), &files.names));
    Ok((table, names))
}

/// Reads the client's name tables; `None` when the packs are missing.
fn load_localized_names(paths: &DataPaths) -> Option<Arc<LocalizedNames>> {
    let packs = PackCollection::open(&paths.client_pack_directory()).ok()?;
    let names = LocalizedNames::load(&packs);
    (!names.available_languages().is_empty()).then(|| Arc::new(names))
}

pub fn load_catalog(paths: &DataPaths, language: LanguageCode) -> Result<Catalog> {
    let conf_directory = paths.conf_directory();
    let (item_table, item_names) = read_tables(&conf_directory, ProtoKind::Item).context("eşya verileri okunamadı")?;
    let (mob_table, mob_names) = read_tables(&conf_directory, ProtoKind::Mob).context("canavar verileri okunamadı")?;
    let mut catalog = Catalog { items: build_item_records(&item_table, &item_names), mobs: build_mob_records(&mob_table, &mob_names), names: load_localized_names(paths), language };
    if let Some(names) = catalog.names.clone() {
        localize_items(&mut catalog.items, &names, language);
        localize_mobs(&mut catalog.mobs, &names, language);
    }
    Ok(catalog)
}

/// Reads the quests with their texts in `language`.
pub fn load_quest_overview(paths: &DataPaths, language: LanguageCode) -> Result<QuestOverview> {
    let directory = paths.quest_directory();
    let object_files = read_object_tree(&directory).context("görev dosyaları okunamadı")?;
    let tree = QuestTree::build(&object_files);
    let npc_list = read_quest_npc_list(&directory)?;
    let library_files = read_library_scripts(&directory)?;
    let listed_natives = read_quest_function_list(&directory)?;
    let (scripts, _scan_failures) = analyse_scripts(&object_files, &library_files);
    let standard_library = StandardLibrary::new();
    let usage = build_native_usage(&scripts, &listed_natives, &server_functions(), &|name| standard_library.provides(name));
    let texts = QuestTexts::load(paths, language);
    let mut contents: BTreeMap<String, QuestContents> = texts.with_source(|source| build_quest_contents(&tree, &object_files, source)).into_iter().map(|contents| (contents.name.clone(), contents)).collect();
    let mut sources = read_quest_source_texts(&directory).unwrap_or_default();
    let mut quests = build_quest_summaries(&tree, &npc_list);
    let details: Vec<QuestDetail> = quests.iter().map(|quest| QuestDetail::new(contents.remove(&quest.name).unwrap_or_default(), sources.remove(&quest.name))).collect();
    describe_quests(&mut quests, &details);
    Ok(QuestOverview { quests, details, text_problems: texts.problems, functions: build_function_progress(&usage) })
}

fn proto_issues(paths: &DataPaths, kind: ProtoKind) -> Result<Vec<Issue>> {
    let files = read_proto_files(&paths.conf_directory(), kind)?;
    Ok(validate_proto(&ProtoSources { kind, proto: &files.proto, names: &files.names }))
}

fn quest_issues(paths: &DataPaths) -> Result<Vec<Issue>> {
    let directory = paths.quest_directory();
    let tree = QuestTree::build(&read_object_tree(&directory).context("görev dosyaları okunamadı")?);
    Ok(check_consistency(&tree, &read_quest_npc_list(&directory)?))
}

/// Findings of the `data-check` checks selected by `wanted` (by name), with the problems of loading their files.
fn data_file_issues(paths: &DataPaths, wanted: &dyn Fn(&str) -> bool) -> Result<Vec<Issue>> {
    let checks: Vec<_> = hyunasf_tools::data_check::registry().into_iter().filter(|check| wanted(check.name())).collect();
    let (data, mut issues) = hyunasf_tools::data_check::loader::load_data_set(paths, &checks)?;
    issues.extend(hyunasf_tools::data_check::run_checks(&checks, &data));
    Ok(issues)
}

/// Runs every check (the same ones as `proto validate`, `quest-inspect check` and `data-check`).
pub fn run_checks(paths: &DataPaths) -> CheckSummary {
    let section = |title: &str, description: &str, issues: Result<Vec<Issue>>| match issues {
        Ok(issues) => CheckSection::new(title, description, &issues),
        Err(error) => CheckSection::failed(title, description, format!("{error:#}")),
    };
    CheckSummary {
        sections: vec![
            section("Eşya verileri", "Eşya tablosu sunucunun kendi okuyucusuyla yüklenir; tekrarlanan numaralar ve eksik isimler aranır.", proto_issues(paths, ProtoKind::Item)),
            section("Canavar verileri", "Canavar tablosu sunucunun kendi okuyucusuyla yüklenir; tanınmayan özellikler ve eksik isimler aranır.", proto_issues(paths, ProtoKind::Mob)),
            section("Görevler", "Görev dosyalarının sunucunun yükleme kurallarına uyup uymadığına bakılır.", quest_issues(paths)),
            section(
                "Veri dosyaları",
                "Düşürme, grup, sandık, dükkan, üretim, balık ve metin dosyaları satır satır okunur; olmayan eşya ve canavarlar aranır.",
                data_file_issues(paths, &|name| name != "maps"),
            ),
            section("Haritalar", "Harita listesi, ayar dosyaları ve canavar doğma kuralları denetlenir; doğamayacak canavarlar aranır.", data_file_issues(paths, &|name| name == "maps")),
        ],
    }
}
