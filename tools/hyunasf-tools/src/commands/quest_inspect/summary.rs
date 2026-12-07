//! `quest-inspect summary`: counts over the compiled quest tree.

use std::collections::BTreeMap;
use std::io::{self, Write};

use anyhow::Result;
use clap::{ArgMatches, Command};
use serde::Serialize;

use super::load_tree;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::output::{Report, TextTable};
use crate::quest::loader::{read_quest_function_list, read_quest_npc_list};
use crate::quest::object_tree::{QuestTree, ScriptPart};

pub struct SummaryCommand;

#[derive(Debug, Serialize)]
struct SummaryReport {
    quest_directory: String,
    quests: usize,
    state_tables: usize,
    script_files: usize,
    whole_scripts: usize,
    labelled_script_files: usize,
    npc_folders: usize,
    numeric_npc_folders: usize,
    named_npc_folders: usize,
    begin_conditions: usize,
    tree_problems: usize,
    questnpc_entries: Option<usize>,
    quest_functions: Option<usize>,
    /// Event folder name -> number of script files.
    scripts_per_event: BTreeMap<String, usize>,
}

impl SummaryReport {
    fn build(quest_directory: String, tree: &QuestTree, questnpc_entries: Option<usize>, quest_functions: Option<usize>) -> Self {
        let npc_names = tree.npc_names();
        let numeric_npc_folders = npc_names.iter().filter(|name| name.bytes().all(|byte| byte.is_ascii_digit())).count();
        let mut scripts_per_event = BTreeMap::new();
        for script in &tree.scripts {
            *scripts_per_event.entry(script.event.clone()).or_insert(0) += 1;
        }
        let whole_scripts = tree.scripts.iter().filter(|script| script.part == ScriptPart::Whole).count();
        Self {
            quest_directory,
            quests: tree.quest_names().len(),
            state_tables: tree.state_tables.len(),
            script_files: tree.scripts.len(),
            whole_scripts,
            labelled_script_files: tree.scripts.len() - whole_scripts,
            npc_folders: npc_names.len(),
            numeric_npc_folders,
            named_npc_folders: npc_names.len() - numeric_npc_folders,
            begin_conditions: tree.begin_conditions.len(),
            tree_problems: tree.problems.len(),
            questnpc_entries,
            quest_functions,
            scripts_per_event,
        }
    }
}

fn optional_count(value: Option<usize>) -> String {
    value.map_or_else(|| "okunamadı".to_string(), |count| count.to_string())
}

impl Report for SummaryReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "quest klasörü      : {}", self.quest_directory)?;
        writeln!(output, "quest              : {} ({} state tablosu, {} başlangıç koşulu)", self.quests, self.state_tables, self.begin_conditions)?;
        writeln!(
            output,
            "script dosyası     : {} ({} düz, {} etiketli parça)",
            self.script_files, self.whole_scripts, self.labelled_script_files
        )?;
        writeln!(output, "NPC klasörü        : {} ({} vnum, {} isimli)", self.npc_folders, self.numeric_npc_folders, self.named_npc_folders)?;
        writeln!(output, "questnpc.txt kaydı : {}", optional_count(self.questnpc_entries))?;
        writeln!(output, "quest_functions    : {}", optional_count(self.quest_functions))?;
        writeln!(output, "hatalı dosya adı   : {}", self.tree_problems)?;
        writeln!(output)?;
        let mut events: Vec<(&String, &usize)> = self.scripts_per_event.iter().collect();
        events.sort_by(|left, right| right.1.cmp(left.1).then_with(|| left.0.cmp(right.0)));
        let mut table = TextTable::new(["olay", "script"]);
        for (event, count) in events {
            table.add_row([event.clone(), count.to_string()]);
        }
        table.write_to(output)
    }
}

impl ToolCommand for SummaryCommand {
    fn name(&self) -> &'static str {
        "summary"
    }

    fn definition(&self) -> Command {
        Command::new(self.name()).about("Quest, state, script, NPC klasörü ve olay sayılarını özetler")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (directory, tree) = load_tree(arguments, context)?;
        let questnpc_entries = read_quest_npc_list(&directory).ok().map(|list| list.entries.len());
        let quest_functions = read_quest_function_list(&directory).ok().map(|names| names.len());
        context.emit(&SummaryReport::build(directory.display().to_string(), &tree, questnpc_entries, quest_functions))?;
        Ok(CommandOutcome::Success)
    }
}
