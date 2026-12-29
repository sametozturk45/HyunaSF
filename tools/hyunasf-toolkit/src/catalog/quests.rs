//! The quest page's model: every quest with the characters it talks to, its steps and the events it reacts to, and
//! how much of what the quests need the server already provides. Pure: built from the quest tree and usage table of
//! `hyunasf_tools::quest`.

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_tools::formats::quest_npc_list::QuestNpcList;
use hyunasf_tools::quest::contents::{QuestAction, QuestContents};
use hyunasf_tools::quest::loader::QuestSourceText;
use hyunasf_tools::quest::natives::{NativeCategory, NativeUsageTable};
use hyunasf_tools::quest::object_tree::QuestTree;

use super::query::fold_for_search;
use super::quest_words::plain_text;

/// A character or object a quest is attached to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestTarget {
    /// Folder name in the quest tree (a vnum, a `questnpc.txt` name or `notarget`).
    pub folder: String,
    pub vnum: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestSummary {
    pub name: String,
    /// Steps of the quest in the order of their numbers (`start` first).
    pub states: Vec<String>,
    pub targets: Vec<QuestTarget>,
    pub events: Vec<String>,
    pub script_count: usize,
    /// What the player sees of it first: its entry in the list of quests, or the line in a character's menu.
    pub subject: Option<String>,
    /// The name and every such text, folded for the search.
    pub search_text: String,
}

/// What the page of one quest shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestDetail {
    pub contents: QuestContents,
    /// Items the quest takes from the player, and items it gives.
    pub wanted_items: BTreeSet<u32>,
    pub given_items: BTreeSet<u32>,
    /// The author's file; `None` when no listed source defines the quest.
    pub source: Option<QuestSourceText>,
}

fn collect_items(actions: &[QuestAction], detail: &mut QuestDetail) {
    for action in actions {
        match action {
            QuestAction::GiveItem { vnum: Some(vnum), .. } => {
                detail.given_items.insert(*vnum);
            }
            QuestAction::TakeItem { vnum: Some(vnum), .. } => {
                detail.wanted_items.insert(*vnum);
            }
            QuestAction::Branches { branches } => branches.iter().for_each(|branch| collect_items(&branch.actions, detail)),
            _ => {}
        }
    }
}

impl QuestDetail {
    pub fn new(contents: QuestContents, source: Option<QuestSourceText>) -> Self {
        let mut detail = Self { source, ..Self::default() };
        contents.steps.iter().flat_map(|step| &step.handlers).for_each(|handler| collect_items(&handler.actions, &mut detail));
        detail.contents = contents;
        detail
    }

    /// The texts a player knows the quest by: list entries first, then menu lines.
    fn subjects(&self) -> Vec<String> {
        fn letters(actions: &[QuestAction], found: &mut Vec<String>) {
            for action in actions {
                match action {
                    QuestAction::Letter { text } => found.push(plain_text(text)),
                    QuestAction::Branches { branches } => branches.iter().for_each(|branch| letters(&branch.actions, found)),
                    _ => {}
                }
            }
        }
        let handlers = || self.contents.steps.iter().flat_map(|step| &step.handlers);
        let mut found = Vec::new();
        handlers().for_each(|handler| letters(&handler.actions, &mut found));
        found.extend(handlers().filter_map(|handler| handler.menu_text.as_ref()).map(plain_text));
        found
    }
}

/// Adds to the summaries what the contents tell. `details` is in the order of `quests`.
pub fn describe_quests(quests: &mut [QuestSummary], details: &[QuestDetail]) {
    for (quest, detail) in quests.iter_mut().zip(details) {
        let subjects = detail.subjects();
        // A text with a computed part says little by itself.
        quest.subject = subjects.iter().find(|subject| !subject.contains('‹')).map(|subject| subject.replace('\n', " "));
        quest.search_text = fold_for_search(&format!("{} {} {}", quest.name, quest.name.replace('_', " "), subjects.join(" ")));
        quest.states = detail.contents.steps.iter().map(|step| step.name.clone()).collect();
    }
}

/// A function the quests call that the server does not provide yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFunction {
    pub name: String,
    pub calls: usize,
    pub quests: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FunctionProgress {
    /// Server functions the quests actually call.
    pub needed: usize,
    /// Of those, the ones the server provides.
    pub ready: usize,
    /// The rest, most called first.
    pub missing: Vec<MissingFunction>,
}

impl FunctionProgress {
    /// 0.0 ..= 1.0; 1.0 when nothing is needed.
    pub fn fraction(&self) -> f32 {
        if self.needed == 0 { 1.0 } else { self.ready as f32 / self.needed as f32 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestOverview {
    pub quests: Vec<QuestSummary>,
    /// One per quest, in the same order.
    pub details: Vec<QuestDetail>,
    /// Sources of the texts that could not be read, in words.
    pub text_problems: Vec<String>,
    pub functions: FunctionProgress,
}

/// Readable name of a quest event folder.
pub fn event_label(event: &str) -> String {
    let label = match event {
        "click" => "Tıklama",
        "chat" => "Konuşma",
        "kill" => "Öldürme",
        "use" => "Eşya kullanma",
        "login" => "Oyuna giriş",
        "logout" => "Oyundan çıkış",
        "levelup" => "Seviye atlama",
        "timer" => "Zamanlayıcı",
        "server_timer" => "Sunucu zamanlayıcısı",
        "letter" => "Görev mektubu",
        "button" => "Görev düğmesi",
        "info" => "Görev bilgisi",
        "enter" => "Duruma giriş",
        "leave" => "Durumdan çıkış",
        "take" => "Eşya verme",
        "target" => "Hedef",
        "target.click" => "İşaretli hedefe tıklama",
        "target.die" => "İşaretli hedefin ölmesi",
        "target.arrive" => "İşaretli yere varma",
        "party_kill" => "Grupla öldürme",
        "unmount" => "Binekten inme",
        "pick" => "Yerden alma",
        "sig_use" => "Özel kullanım",
        "item_informer" => "Eşya bilgisi",
        other => return other.to_string(),
    };
    label.to_string()
}

pub fn build_quest_summaries(tree: &QuestTree, npc_list: &QuestNpcList) -> Vec<QuestSummary> {
    let vnum_by_name: BTreeMap<&str, u32> = npc_list.entries.iter().map(|entry| (entry.name.as_str(), entry.vnum)).collect();
    #[derive(Default)]
    struct Collected {
        targets: BTreeSet<QuestTarget>,
        events: BTreeSet<String>,
        script_count: usize,
    }
    let mut collected: BTreeMap<&str, Collected> = tree.state_tables.keys().map(|quest| (quest.as_str(), Collected::default())).collect();
    for script in &tree.scripts {
        let quest = collected.entry(script.quest.as_str()).or_default();
        let vnum = script.npc.parse().ok().or_else(|| vnum_by_name.get(script.npc.as_str()).copied());
        quest.targets.insert(QuestTarget { folder: script.npc.clone(), vnum });
        quest.events.insert(script.event.clone());
        quest.script_count += 1;
    }
    collected
        .into_iter()
        .map(|(name, quest)| {
            let mut states: Vec<(&String, &i64)> = tree.state_tables.get(name).map(|table| table.states.iter().collect()).unwrap_or_default();
            // `start` is 0; the others are hashes, so the alphabet is the only stable order after it.
            states.sort_by_key(|(state, number)| (**number != 0, (*state).clone()));
            QuestSummary {
                name: name.to_string(),
                states: states.into_iter().map(|(state, _)| state.clone()).collect(),
                targets: quest.targets.into_iter().collect(),
                events: quest.events.into_iter().collect(),
                script_count: quest.script_count,
                subject: None,
                search_text: fold_for_search(name),
            }
        })
        .collect()
}

pub fn build_function_progress(usage: &NativeUsageTable) -> FunctionProgress {
    let needed_rows = || usage.rows.iter().filter(|row| row.category == NativeCategory::Native && row.calls > 0);
    let mut missing: Vec<MissingFunction> = needed_rows().filter(|row| row.written == Some(false)).map(|row| MissingFunction { name: row.name.clone(), calls: row.calls, quests: row.quests }).collect();
    missing.sort_by(|left, right| right.calls.cmp(&left.calls).then_with(|| left.name.cmp(&right.name)));
    let needed = needed_rows().count();
    FunctionProgress { needed, ready: needed - missing.len(), missing }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::quest::natives::NativeUsage;
    use hyunasf_tools::quest::object_tree::SourceFile;

    fn file(path: &str, content: &str) -> SourceFile {
        SourceFile { relative_path: path.to_string(), content: content.as_bytes().to_vec() }
    }

    #[test]
    fn quests_collect_targets_events_and_states() {
        let tree = QuestTree::build(&[
            file("state/ring", "ring={[\"start\"]=0,[\"kill\"]=77,[\"done\"]=5}"),
            file("394/kill/ring.kill", "say('x')"),
            file("9006/chat/ring.start.1.script", "say('y')"),
            file("guard/click/ring.start", "say('z')"),
        ]);
        let npc_list = QuestNpcList::parse("11000\tguard\n");
        let quests = build_quest_summaries(&tree, &npc_list);
        assert_eq!(quests.len(), 1);
        let ring = &quests[0];
        assert_eq!(ring.states, ["start", "done", "kill"]);
        assert_eq!(ring.events, ["chat", "click", "kill"]);
        assert_eq!(ring.script_count, 3);
        assert!(ring.targets.contains(&QuestTarget { folder: "guard".to_string(), vnum: Some(11000) }));
        assert!(ring.targets.contains(&QuestTarget { folder: "394".to_string(), vnum: Some(394) }));
    }

    #[test]
    fn a_quest_is_described_by_what_the_player_sees() {
        let files = [
            file("state/ring", "ring={[\"start\"]=0,[\"go\"]=5}"),
            file("9006/chat/ring.start.0.arg", "\"Yüzük\""),
            file("9006/chat/ring.start.0.script", "pc . remove_item ( 30032 , 1 ) set_state ( \"go\" )"),
            file("notarget/letter/ring.go", "send_letter ( count .. \"x\" ) if a then send_letter ( \"Isigi bul\" ) pc . give_item2 ( 27001 , 5 ) end"),
        ];
        let tree = QuestTree::build(&files);
        let mut quests = build_quest_summaries(&tree, &QuestNpcList::default());
        let source = hyunasf_tools::quest::contents::QuestTextSource { value_of: &|_| None, translate: &|line| line.to_string() };
        let details: Vec<QuestDetail> = hyunasf_tools::quest::contents::build_quest_contents(&tree, &files, &source).into_iter().map(|contents| QuestDetail::new(contents, None)).collect();
        describe_quests(&mut quests, &details);
        assert_eq!(quests[0].subject.as_deref(), Some("Isigi bul"));
        assert!(quests[0].search_text.contains("isigi bul"));
        assert_eq!((details[0].wanted_items.clone(), details[0].given_items.clone()), (BTreeSet::from([30032]), BTreeSet::from([27001])));
    }

    #[test]
    fn progress_counts_only_called_server_functions() {
        let row = |name: &str, category: NativeCategory, written: Option<bool>, calls: usize| NativeUsage { name: name.to_string(), category, written, calls, files: 1, quests: 2, example: None };
        let usage = NativeUsageTable {
            rows: vec![
                row("pc.give", NativeCategory::Native, Some(true), 10),
                row("target.pos", NativeCategory::Native, Some(false), 226),
                row("char_log", NativeCategory::Native, Some(false), 100),
                row("never.called", NativeCategory::Native, Some(false), 0),
                row("say_title", NativeCategory::Library, None, 500),
            ],
            ..NativeUsageTable::default()
        };
        let progress = build_function_progress(&usage);
        assert_eq!((progress.needed, progress.ready), (3, 1));
        assert_eq!(progress.missing[0], MissingFunction { name: "target.pos".to_string(), calls: 226, quests: 2 });
        assert!((progress.fraction() - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(FunctionProgress::default().fraction(), 1.0);
        assert_eq!(event_label("kill"), "Öldürme");
        assert_eq!(event_label("custom"), "custom");
    }
}
