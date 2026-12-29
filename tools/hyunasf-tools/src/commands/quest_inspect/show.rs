//! `quest-inspect show`: what happens in one quest, step by step ([`crate::quest::contents`]).

use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::{Arg, ArgMatches, Command};
use serde::Serialize;

use super::quest_directory;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::localization::LanguageCode;
use crate::output::Report;
use crate::quest::contents::{BranchCondition, QuestAction, QuestContents, QuestText, build_quest_contents};
use crate::quest::loader::read_object_tree;
use crate::quest::object_tree::QuestTree;
use crate::quest::texts::QuestTexts;

const NAME_ARGUMENT: &str = "name";
const LANGUAGE_ARGUMENT: &str = "language";
const INDENTATION: &str = "    ";

pub struct ShowCommand;

#[derive(Serialize)]
struct ShowReport {
    quest: QuestContents,
    /// Text sources that could not be read.
    text_problems: Vec<String>,
}

fn words(text: &QuestText) -> String {
    text.display(&|vnum| format!("[eşya {vnum}]"), &|vnum| format!("[canavar {vnum}]"))
}

fn number(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "?".to_string(), |value| value.to_string())
}

fn write_actions(output: &mut dyn Write, actions: &[QuestAction], depth: usize) -> io::Result<()> {
    let indentation = INDENTATION.repeat(depth);
    for action in actions {
        let text = match action {
            QuestAction::Title { text } => format!("## {}", words(text)),
            QuestAction::Say { text } => words(text),
            QuestAction::Highlight { text } => format!("* {}", words(text)),
            QuestAction::PlayerSpeaks => "(oyuncu konuşur)".to_string(),
            QuestAction::Choice { options } if options.is_empty() => "seçenekler: betik hazırlıyor".to_string(),
            QuestAction::Choice { options } => format!("seçenekler: {}", options.iter().map(words).collect::<Vec<_>>().join(" / ")),
            QuestAction::Letter { text } => format!("görev mektubu: {}", words(text)),
            QuestAction::Notice { text } => format!("duyuru: {}", words(text)),
            QuestAction::GiveItem { vnum, count } => format!("+ eşya {} x{}", number(*vnum), number(*count)),
            QuestAction::TakeItem { vnum, count } => format!("- eşya {} x{}", number(*vnum), number(*count)),
            QuestAction::ChangeMoney { amount, is_taken } => format!("{} {} Yang", if *is_taken { '-' } else { '+' }, number(*amount)),
            QuestAction::GiveExperience { amount } => format!("+ {} tecrübe", number(*amount)),
            QuestAction::Teleport => "ışınlanır".to_string(),
            QuestAction::GoToStep { step } => format!("=> adım: {}", number(step.as_ref())),
            QuestAction::Branches { branches } => {
                for branch in branches {
                    let condition = match &branch.condition {
                        BranchCondition::Answer { text } => format!("\"{}\" seçilirse:", words(text)),
                        BranchCondition::Code { code } => format!("eğer {code}:"),
                        BranchCondition::Otherwise => "değilse:".to_string(),
                    };
                    writeln!(output, "{indentation}{condition}")?;
                    write_actions(output, &branch.actions, depth + 1)?;
                }
                continue;
            }
        };
        writeln!(output, "{indentation}{}", text.replace('\n', &format!("\n{indentation}")))?;
    }
    Ok(())
}

impl Report for ShowReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "quest {}", self.quest.name)?;
        for step in &self.quest.steps {
            writeln!(output, "\nadım {}", step.name)?;
            for handler in &step.handlers {
                writeln!(output, "\n  [{}] {}", handler.events.join(", "), handler.targets.join(", "))?;
                if let Some(text) = &handler.menu_text {
                    writeln!(output, "  menü: {}", words(text))?;
                }
                if let Some(condition) = &handler.condition {
                    writeln!(output, "  koşul: {condition}")?;
                }
                write_actions(output, &handler.actions, 1)?;
            }
        }
        for problem in self.quest.problems.iter().chain(&self.text_problems) {
            writeln!(output, "\nokunamadı: {problem}")?;
        }
        Ok(())
    }
}

impl ToolCommand for ShowCommand {
    fn name(&self) -> &'static str {
        "show"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Bir quest'in içini adım adım gösterir: konuşmalar, seçenekler, istenen ve verilen eşyalar")
            .arg(Arg::new(NAME_ARGUMENT).value_name("QUEST").required(true).help("Quest adı (liste: quest-inspect quests)"))
            .arg(Arg::new(LANGUAGE_ARGUMENT).long(LANGUAGE_ARGUMENT).value_name("DİL").default_value("tr").value_parser(LanguageCode::ALL.map(LanguageCode::code)).help("Metinlerin dili"))
            .after_help("Örnek:\n  hyunasf-tools quest-inspect show find_squareguard\n  hyunasf-tools quest-inspect show pony_buy --language en\n\n‹…› betiğin oyun sırasında hesapladığı değerdir. Kayıt tutma gibi işler gösterilmez.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let name = arguments.get_one::<String>(NAME_ARGUMENT).context("quest adı gerekli")?;
        let language = arguments.get_one::<String>(LANGUAGE_ARGUMENT).and_then(|code| LanguageCode::from_code(code)).context("dil bilinmiyor")?;
        let files = read_object_tree(&quest_directory(arguments, context)?).context("quest ağacı okunamadı")?;
        let texts = QuestTexts::load(&context.paths, language);
        let quests = texts.with_source(|source| build_quest_contents(&QuestTree::build(&files), &files, source));
        let quest = quests.into_iter().find(|quest| &quest.name == name).with_context(|| format!("'{name}' adında quest yok"))?;
        context.emit(&ShowReport { quest, text_problems: texts.problems })?;
        Ok(CommandOutcome::Success)
    }
}
