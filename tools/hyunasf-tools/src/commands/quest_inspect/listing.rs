//! `quest-inspect quests` and `quest-inspect npcs`: the tree seen per quest and per NPC folder.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

use anyhow::{Result, bail};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::{join_limited, load_tree};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::quest_npc_list::QuestNpcList;
use crate::output::{Report, TextTable};
use crate::quest::consistency::is_npc_folder_loaded;
use crate::quest::loader::read_quest_npc_list;
use crate::quest::object_tree::QuestTree;

/// Name of the optional positional filter argument.
const NAME_ARGUMENT: &str = "name";

/// Where a quest hooks in: one `<npc>/<event>` folder and the states handled there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestTrigger {
    pub npc: String,
    pub event: String,
    pub states: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestRow {
    pub name: String,
    pub has_state_table: bool,
    pub has_begin_condition: bool,
    /// State names ordered by their number (`start` first).
    pub states: Vec<String>,
    pub helper_functions: Vec<String>,
    pub triggers: Vec<QuestTrigger>,
}

/// `(quest, npc, event)`: one folder a quest hooks into.
type TriggerKey<'a> = (&'a str, &'a str, &'a str);

/// States handled and files found under one trigger folder.
type TriggerContent<'a> = (BTreeSet<&'a str>, Vec<String>);

/// One row per quest, sorted by name.
pub fn build_quest_rows(tree: &QuestTree) -> Vec<QuestRow> {
    let mut triggers: BTreeMap<TriggerKey<'_>, TriggerContent<'_>> = BTreeMap::new();
    for script in &tree.scripts {
        let entry = triggers.entry((&script.quest, &script.npc, &script.event)).or_default();
        entry.0.insert(&script.state);
        entry.1.push(script.relative_path.clone());
    }
    tree.quest_names()
        .into_iter()
        .map(|quest| {
            let table = tree.state_tables.get(quest);
            let mut states: Vec<(&String, &i64)> = table.map(|table| table.states.iter().collect()).unwrap_or_default();
            states.sort_by(|left, right| (left.0 != "start").cmp(&(right.0 != "start")).then_with(|| left.0.cmp(right.0)));
            QuestRow {
                name: quest.to_string(),
                has_state_table: table.is_some(),
                has_begin_condition: tree.begin_conditions.contains(quest),
                states: states.into_iter().map(|(name, _)| name.clone()).collect(),
                helper_functions: table.map(|table| table.functions.clone()).unwrap_or_default(),
                triggers: triggers
                    .range((quest, "", "")..)
                    .take_while(|((trigger_quest, _, _), _)| *trigger_quest == quest)
                    .map(|((_, npc, event), (states, files))| QuestTrigger {
                        npc: (*npc).to_string(),
                        event: (*event).to_string(),
                        states: states.iter().map(|state| (*state).to_string()).collect(),
                        files: files.clone(),
                    })
                    .collect(),
            }
        })
        .collect()
}

#[derive(Debug, Serialize)]
struct QuestListReport {
    quests: Vec<QuestRow>,
    /// Set when a single quest was asked for: print its details.
    #[serde(skip)]
    detailed: bool,
}

impl Report for QuestListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        if self.detailed {
            for quest in &self.quests {
                writeln!(output, "quest        : {}", quest.name)?;
                writeln!(output, "state tablosu: {}", if quest.has_state_table { "var" } else { "YOK" })?;
                writeln!(output, "başl. koşulu : {}", if quest.has_begin_condition { "var" } else { "yok" })?;
                writeln!(output, "state'ler    : {}", quest.states.join(", "))?;
                if !quest.helper_functions.is_empty() {
                    writeln!(output, "yardımcılar  : {}", quest.helper_functions.join(", "))?;
                }
                for trigger in &quest.triggers {
                    writeln!(output, "  {}/{} [{}]", trigger.npc, trigger.event, trigger.states.join(", "))?;
                    for file in &trigger.files {
                        writeln!(output, "    object/{file}")?;
                    }
                }
            }
            return Ok(());
        }
        let mut table = TextTable::new(["quest", "state", "NPC/olay", "dosya"]);
        for quest in &self.quests {
            let hooks: Vec<String> = quest.triggers.iter().map(|trigger| format!("{}/{}", trigger.npc, trigger.event)).collect();
            let file_count: usize = quest.triggers.iter().map(|trigger| trigger.files.len()).sum();
            table.add_row([quest.name.clone(), quest.states.len().to_string(), join_limited(&hooks, 3), file_count.to_string()]);
        }
        table.write_to(output)?;
        writeln!(output, "\n{} quest", self.quests.len())
    }
}

pub struct QuestListCommand;

impl ToolCommand for QuestListCommand {
    fn name(&self) -> &'static str {
        "quests"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Quest'leri, state'lerini ve bağlandıkları NPC/olay klasörlerini listeler")
            .arg(Arg::new(NAME_ARGUMENT).value_name("QUEST").help("Sadece bu quest'i ayrıntılı göster"))
            .after_help("Örnek:\n  hyunasf-tools quest-inspect quests\n  hyunasf-tools quest-inspect quests oxevent_manager")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (_, tree) = load_tree(arguments, context)?;
        let mut quests = build_quest_rows(&tree);
        let filter = arguments.get_one::<String>(NAME_ARGUMENT);
        if let Some(name) = filter {
            quests.retain(|quest| &quest.name == name);
            if quests.is_empty() {
                bail!("'{name}' adında quest yok");
            }
        }
        context.emit(&QuestListReport { quests, detailed: filter.is_some() })?;
        Ok(CommandOutcome::Success)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NpcRow {
    pub folder: String,
    /// The folder's vnum: its own name when numeric, otherwise from `questnpc.txt`.
    pub vnum: Option<u32>,
    /// Whether the server opens the folder.
    pub loaded: bool,
    pub events: Vec<String>,
    pub quests: Vec<String>,
    pub files: usize,
}

/// One row per NPC folder holding scripts, sorted by folder name.
pub fn build_npc_rows(tree: &QuestTree, npc_list: &QuestNpcList) -> Vec<NpcRow> {
    let questnpc_names: BTreeSet<&str> = npc_list.entries.iter().map(|entry| entry.name.as_str()).collect();
    // Later records win, as in the server's name -> vnum map.
    let vnum_by_name: BTreeMap<&str, u32> = npc_list.entries.iter().map(|entry| (entry.name.as_str(), entry.vnum)).collect();
    let mut rows: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>, usize)> = BTreeMap::new();
    for script in &tree.scripts {
        let row = rows.entry(&script.npc).or_default();
        row.0.insert(&script.event);
        row.1.insert(&script.quest);
        row.2 += 1;
    }
    rows.into_iter()
        .map(|(folder, (events, quests, files))| NpcRow {
            folder: folder.to_string(),
            vnum: folder.parse().ok().or_else(|| vnum_by_name.get(folder).copied()),
            loaded: is_npc_folder_loaded(folder, &questnpc_names),
            events: events.into_iter().map(String::from).collect(),
            quests: quests.into_iter().map(String::from).collect(),
            files,
        })
        .collect()
}

#[derive(Debug, Serialize)]
struct NpcListReport {
    npcs: Vec<NpcRow>,
}

impl Report for NpcListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["klasör", "vnum", "yüklenir", "olaylar", "quest'ler", "dosya"]);
        for npc in &self.npcs {
            table.add_row([
                npc.folder.clone(),
                npc.vnum.map(|vnum| vnum.to_string()).unwrap_or_else(|| "-".into()),
                if npc.loaded { "evet".into() } else { "HAYIR".to_string() },
                join_limited(&npc.events, 4),
                join_limited(&npc.quests, 3),
                npc.files.to_string(),
            ]);
        }
        table.write_to(output)?;
        let unloaded = self.npcs.iter().filter(|npc| !npc.loaded).count();
        writeln!(output, "\n{} NPC klasörü, {unloaded} tanesi sunucu tarafından yüklenmiyor", self.npcs.len())
    }
}

pub struct NpcListCommand;

impl ToolCommand for NpcListCommand {
    fn name(&self) -> &'static str {
        "npcs"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("NPC klasörlerini, vnum'larını, sunucunun yükleyip yüklemediğini ve bağlı quest'leri listeler")
            .arg(Arg::new(NAME_ARGUMENT).value_name("KLASÖR").help("Sadece bu NPC klasörünü göster (isim veya vnum)"))
            .after_help("Örnek:\n  hyunasf-tools quest-inspect npcs\n  hyunasf-tools quest-inspect npcs 20011")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (directory, tree) = load_tree(arguments, context)?;
        let npc_list = read_quest_npc_list(&directory)?;
        let mut npcs = build_npc_rows(&tree, &npc_list);
        if let Some(name) = arguments.get_one::<String>(NAME_ARGUMENT) {
            npcs.retain(|npc| &npc.folder == name || npc.vnum.is_some_and(|vnum| vnum.to_string() == *name));
            if npcs.is_empty() {
                bail!("'{name}' adında / vnum'unda NPC klasörü yok");
            }
        }
        context.emit(&NpcListReport { npcs })?;
        Ok(CommandOutcome::Success)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quest::object_tree::SourceFile;

    fn sample_tree() -> QuestTree {
        let files = [
            ("state/q", r#"q={["start"]=0,["b_state"]=2,["a_state"]=1}"#),
            ("guard/chat/q.start.0.when", ""),
            ("guard/chat/q.start.0.script", ""),
            ("20011/click/q.a_state", ""),
            ("pc/dead/other.start", ""),
        ];
        let files: Vec<SourceFile> =
            files.iter().map(|(path, content)| SourceFile { relative_path: (*path).into(), content: content.as_bytes().to_vec() }).collect();
        QuestTree::build(&files)
    }

    #[test]
    fn quest_rows_group_triggers() {
        let rows = build_quest_rows(&sample_tree());
        assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["other", "q"]);
        let quest = &rows[1];
        assert_eq!(quest.states, ["start", "a_state", "b_state"]);
        assert_eq!(quest.triggers.len(), 2);
        assert_eq!(quest.triggers[1].npc, "guard");
        assert_eq!(quest.triggers[1].files.len(), 2);
        assert!(!rows[0].has_state_table);
    }

    #[test]
    fn npc_rows_know_vnums_and_loading() {
        let rows = build_npc_rows(&sample_tree(), &QuestNpcList::parse("9001 guard\n"));
        let summary: Vec<(&str, Option<u32>, bool)> = rows.iter().map(|row| (row.folder.as_str(), row.vnum, row.loaded)).collect();
        assert_eq!(summary, [("20011", Some(20011), true), ("guard", Some(9001), true), ("pc", None, false)]);
    }
}
