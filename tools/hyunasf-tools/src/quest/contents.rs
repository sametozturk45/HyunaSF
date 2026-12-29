//! What happens in a quest, step by step, in a form a person can read: who says what, which answers the player has,
//! what is asked for and given, and where each branch leads. Read from the compiled tree (`quest/object/`), which is
//! what the server runs; nothing is executed. Pure: the texts behind the keys (`gameforge.<quest>.<key>`) come from a
//! [`QuestTextSource`].
//!
//! Only calls with a clear meaning become lines ([`QuestAction`]); bookkeeping (`setqf`, `char_log`, ...) is left out, the
//! script itself is there for that. A value the script computes is kept as code ([`TextPart::Code`]) or left open
//! (`None`), never guessed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use hyunasf_lua::{Spanned, Token};
use serde::Serialize;

use super::lua_syntax::{read_name_chain, token_is, tokenize_script, write_code};
use super::object_tree::{LabelledPartKind, QuestTree, ScriptPart, SourceFile};
use crate::formats::latin1::decode_latin1;

/// Arguments of a formatted text stand in for themselves as characters of the private use area while the client's text
/// is looked up, because the client's text decides where they go.
const ARGUMENT_MARK_START: u32 = 0xE000;
/// The line break of the client's texts.
const LINE_BREAK_MARK: &str = "[ENTER]";
/// Marks of the client's texts that change how a text appears, not what it says.
const APPEARANCE_MARKS: [&str; 4] = ["[DELAY", "[/DELAY", "[COLOR", "[/COLOR"];
/// The handlers of a step in the order a player meets them; other events follow by name.
const EVENT_ORDER: [&str; 12] = ["login", "levelup", "enter", "letter", "button", "info", "chat", "click", "target", "use", "take", "kill"];

/// The step of a finished quest.
const COMPLETED_STEP: &str = "__COMPLETE__";
/// The event of a place or character the quest marks on the map; what happens to it is in the menu file
/// (`__TARGET__.click`).
const TARGET_EVENT: &str = "target";

/// Where the texts come from.
pub struct QuestTextSource<'source> {
    /// The value the server has under a key (`gameforge.a.b` -> `[LC;27] `).
    pub value_of: &'source dyn Fn(&str) -> Option<String>,
    /// The client's text for the marks in a value (`[LC;27]` -> `Hello`).
    pub translate: &'source dyn Fn(&str) -> String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum TextPart {
    Text { text: String },
    ItemName { vnum: u32 },
    MobName { vnum: u32 },
    /// Computed while the quest runs.
    Code { code: String },
}

/// A text of a quest: the client's words with what the script fills in.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(transparent)]
pub struct QuestText {
    pub parts: Vec<TextPart>,
}

impl QuestText {
    /// The text with the names `item_name` and `mob_name` know.
    pub fn display(&self, item_name: &dyn Fn(u32) -> String, mob_name: &dyn Fn(u32) -> String) -> String {
        self.parts
            .iter()
            .map(|part| match part {
                TextPart::Text { text } => text.clone(),
                TextPart::ItemName { vnum } => item_name(*vnum),
                TextPart::MobName { vnum } => mob_name(*vnum),
                TextPart::Code { code } => format!("‹{code}›"),
            })
            .collect()
    }

    fn push(&mut self, part: TextPart) {
        match (self.parts.last_mut(), part) {
            (_, TextPart::Text { text }) if text.is_empty() => {}
            (Some(TextPart::Text { text: last }), TextPart::Text { text }) => last.push_str(&text),
            (_, part) => self.parts.push(part),
        }
    }
}

/// When a branch is taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "when", rename_all = "snake_case")]
pub enum BranchCondition {
    /// The player chose this answer.
    Answer { text: QuestText },
    Code { code: String },
    /// None of the branches before.
    Otherwise,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branch {
    pub condition: BranchCondition,
    pub actions: Vec<QuestAction>,
}

/// One thing a quest does. `None` stands for a value the script computes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuestAction {
    /// The heading of a dialog page, mostly the name of the speaker.
    Title { text: QuestText },
    Say { text: QuestText },
    /// A highlighted line: what was received, a hint.
    Highlight { text: QuestText },
    /// What follows is said by the player.
    PlayerSpeaks,
    /// The player chooses an answer; empty when the script builds the list.
    Choice { options: Vec<QuestText> },
    /// An entry in the player's list of quests.
    Letter { text: QuestText },
    /// A line in the chat or on the screen.
    Notice { text: QuestText },
    GiveItem { vnum: Option<u32>, count: Option<u32> },
    TakeItem { vnum: Option<u32>, count: Option<u32> },
    ChangeMoney { amount: Option<u64>, is_taken: bool },
    GiveExperience { amount: Option<u64> },
    Teleport,
    GoToStep { step: Option<String> },
    Branches { branches: Vec<Branch> },
}

/// Something that starts a part of a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestHandler {
    /// Event folders (`chat`, `kill`, ...); several when they do the same. For the mark on the map with what happens to
    /// it: `target.click`, `target.die`, `target.arrive`.
    pub events: Vec<String>,
    /// Folders of the characters or items (a vnum, a `questnpc.txt` name or `notarget`).
    pub targets: Vec<String>,
    /// The line the player picks in the character's menu.
    pub menu_text: Option<QuestText>,
    /// What must hold for it to be offered.
    pub condition: Option<String>,
    pub actions: Vec<QuestAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestStep {
    pub name: String,
    pub handlers: Vec<QuestHandler>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct QuestContents {
    pub name: String,
    /// In the order a player walks through them (the tree does not keep the author's order).
    pub steps: Vec<QuestStep>,
    /// The scripts that could not be read, in words.
    pub problems: Vec<String>,
}

/// The files of one handler before reading.
#[derive(Default)]
struct HandlerSource<'files> {
    script: &'files [u8],
    condition: &'files [u8],
    menu_text: &'files [u8],
}

/// Reads every quest of the tree. `files` are the files `tree` was built from.
pub fn build_quest_contents(tree: &QuestTree, files: &[SourceFile], texts: &QuestTextSource<'_>) -> Vec<QuestContents> {
    let content_by_path: HashMap<&str, &[u8]> = files.iter().map(|file| (file.relative_path.as_str(), file.content.as_slice())).collect();
    // quest -> step -> (event, target, index) -> files
    type StepSources<'tree> = BTreeMap<(&'tree str, &'tree str, Option<u32>), HandlerSource<'tree>>;
    let mut sources: BTreeMap<&str, BTreeMap<&str, StepSources<'_>>> = BTreeMap::new();
    for (quest, table) in &tree.state_tables {
        let steps = sources.entry(quest).or_default();
        for state in table.states.keys() {
            steps.entry(state).or_default();
        }
    }
    for script in &tree.scripts {
        let Some(content) = content_by_path.get(script.relative_path.as_str()) else { continue };
        let step = sources.entry(&script.quest).or_default().entry(&script.state).or_default();
        let (index, kind) = match script.part {
            ScriptPart::Whole => (None, LabelledPartKind::Script),
            ScriptPart::Labelled { index, kind } => (Some(index), kind),
        };
        let handler = step.entry((&script.event, &script.npc, index)).or_default();
        match kind {
            LabelledPartKind::Script => handler.script = content,
            LabelledPartKind::When => handler.condition = content,
            LabelledPartKind::Arg => handler.menu_text = content,
        }
    }
    sources
        .into_iter()
        .map(|(quest, steps)| {
            let mut contents = QuestContents { name: quest.to_string(), ..QuestContents::default() };
            for (step, handlers) in steps {
                let handlers = merge_handlers(handlers).into_iter().map(|(events, targets, source)| read_handler(events, targets, &source, texts, &format!("{quest}.{step}"), &mut contents.problems)).collect();
                contents.steps.push(QuestStep { name: step.to_string(), handlers });
            }
            contents.steps = in_playing_order(contents.steps);
            contents
        })
        .collect()
}

/// The steps an action list leads to, in reading order.
fn collect_next_steps<'actions>(actions: &'actions [QuestAction], next: &mut Vec<&'actions str>) {
    for action in actions {
        match action {
            QuestAction::GoToStep { step: Some(step) } => next.push(step),
            QuestAction::Branches { branches } => branches.iter().for_each(|branch| collect_next_steps(&branch.actions, next)),
            _ => {}
        }
    }
}

/// `start` and what it leads to, then the steps nothing leads to with theirs, then the rest; a finished quest
/// (`__COMPLETE__`) comes last.
fn in_playing_order(steps: Vec<QuestStep>) -> Vec<QuestStep> {
    let next_steps: BTreeMap<&str, Vec<&str>> = steps
        .iter()
        .map(|step| {
            let mut next = Vec::new();
            step.handlers.iter().for_each(|handler| collect_next_steps(&handler.actions, &mut next));
            next.retain(|name| *name != step.name);
            (step.name.as_str(), next)
        })
        .collect();
    let is_led_to = |name: &str| next_steps.values().any(|next| next.contains(&name));
    let mut beginnings: Vec<&str> = next_steps.keys().copied().collect();
    beginnings.sort_by_key(|name| (*name != "start", is_led_to(name)));
    let mut ordered: Vec<&str> = Vec::new();
    for beginning in beginnings {
        let mut waiting = std::collections::VecDeque::from([beginning]);
        while let Some(name) = waiting.pop_front() {
            if next_steps.contains_key(name) && !ordered.contains(&name) {
                ordered.push(name);
                waiting.extend(&next_steps[name]);
            }
        }
    }
    ordered.sort_by_key(|name| *name == COMPLETED_STEP);
    let places: HashMap<String, usize> = ordered.into_iter().enumerate().map(|(place, name)| (name.to_string(), place)).collect();
    let mut steps = steps;
    steps.sort_by_key(|step| places[&step.name]);
    steps
}

type MergedHandler<'files> = (Vec<String>, Vec<String>, HandlerSource<'files>);

/// One entry per different script: first the characters that share it, then the events that share it for the same
/// characters (`when button or info`).
fn merge_handlers<'files>(handlers: BTreeMap<(&str, &str, Option<u32>), HandlerSource<'files>>) -> Vec<MergedHandler<'files>> {
    let event_rank = |event: &str| EVENT_ORDER.iter().position(|known| *known == event).unwrap_or(EVENT_ORDER.len());
    type Files<'files> = (&'files [u8], &'files [u8], &'files [u8]);
    let mut targets_of: BTreeMap<(usize, &str, Option<u32>, Files<'files>), BTreeSet<&str>> = BTreeMap::new();
    for ((event, target, index), source) in handlers {
        targets_of.entry((event_rank(event), event, index, (source.menu_text, source.condition, source.script))).or_default().insert(target);
    }
    let mut merged: Vec<(Vec<&str>, BTreeSet<&str>, Files<'files>)> = Vec::new();
    for ((_, event, _, files), targets) in targets_of {
        match merged.iter_mut().find(|(events, known_targets, known_files)| *known_files == files && *known_targets == targets && !events.contains(&event)) {
            Some((events, ..)) => events.push(event),
            None => merged.push((vec![event], targets, files)),
        }
    }
    let owned = |names: &mut dyn Iterator<Item = &str>| names.map(str::to_string).collect::<Vec<String>>();
    merged.into_iter().map(|(events, targets, (menu_text, condition, script))| (owned(&mut events.into_iter()), owned(&mut targets.into_iter()), HandlerSource { script, condition, menu_text })).collect()
}

fn read_handler(events: Vec<String>, targets: Vec<String>, source: &HandlerSource<'_>, texts: &QuestTextSource<'_>, place: &str, problems: &mut Vec<String>) -> QuestHandler {
    let mut tokens_of = |content: &[u8]| {
        tokenize_script(content, place).unwrap_or_else(|message| {
            problems.push(message);
            Vec::new()
        })
    };
    let script = tokens_of(source.script);
    let condition = tokens_of(source.condition);
    let menu_text = tokens_of(source.menu_text);
    let condition = write_code(condition.iter().map(|spanned| &spanned.token).filter(|token| !matches!(token, Token::Return | Token::Semicolon)));
    let menu_text = without_end(&menu_text);
    let (events, menu_text) = match menu_text {
        [.., Spanned { token: Token::Dot, .. }, Spanned { token: Token::Name(happening), .. }] if events == [TARGET_EVENT] => (vec![format!("{TARGET_EVENT}.{happening}")], QuestText::default()),
        _ => (events, read_text(menu_text, texts)),
    };
    QuestHandler {
        events,
        targets,
        menu_text: (!menu_text.parts.is_empty()).then_some(menu_text),
        condition: (!condition.is_empty()).then_some(condition),
        actions: ScriptReader { tokens: without_end(&script), position: 0, answers: HashMap::new(), texts }.read_script(),
    }
}

fn without_end(tokens: &[Spanned]) -> &[Spanned] {
    match tokens.split_last() {
        Some((last, rest)) if last.token == Token::Eof => rest,
        _ => tokens,
    }
}

/// The arguments of a call whose `(` is at `open`, and the position after its `)`.
fn call_arguments(tokens: &[Spanned], open: usize) -> (Vec<&[Spanned]>, usize) {
    let mut arguments = Vec::new();
    let mut depth = 0_usize;
    let mut start = open + 1;
    for (position, spanned) in tokens.iter().enumerate().skip(open) {
        match spanned.token {
            Token::LeftParen | Token::LeftBrace | Token::LeftBracket => depth += 1,
            Token::RightParen | Token::RightBrace | Token::RightBracket => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if position > start {
                        arguments.push(&tokens[start..position]);
                    }
                    return (arguments, position + 1);
                }
            }
            Token::Comma if depth == 1 => {
                arguments.push(&tokens[start..position]);
                start = position + 1;
            }
            _ => {}
        }
    }
    (arguments, tokens.len())
}

/// A literal number, also one in quotes (`"00053"`) or with a minus.
fn literal_number(tokens: &[Spanned]) -> Option<f64> {
    match tokens {
        [Spanned { token: Token::Number(number), .. }] => Some(*number),
        [Spanned { token: Token::Minus, .. }, rest @ ..] => literal_number(rest).map(|number| -number),
        [Spanned { token: Token::Str(text), .. }] => std::str::from_utf8(text).ok()?.trim().parse().ok(),
        _ => None,
    }
}

fn literal_count(tokens: &[Spanned]) -> Option<u32> {
    literal_number(tokens).filter(|number| *number >= 0.0 && number.fract() == 0.0 && *number <= f64::from(u32::MAX)).map(|number| number as u32)
}

fn code_of(tokens: &[Spanned]) -> String {
    write_code(tokens.iter().map(|spanned| &spanned.token))
}

/// The client's words without the marks for line breaks and appearance.
fn clean_text(text: &str) -> String {
    let mut text = text.replace(LINE_BREAK_MARK, "\n");
    for mark in APPEARANCE_MARKS {
        while let Some(start) = text.find(mark) {
            let Some(end) = text[start..].find(']') else { break };
            text.replace_range(start..=start + end, "");
        }
    }
    text
}

/// What a text argument says: pieces joined with `..`, each a key, a quoted text, a name or something computed.
fn read_text(tokens: &[Spanned], texts: &QuestTextSource<'_>) -> QuestText {
    let mut text = QuestText::default();
    let mut depth = 0_usize;
    let mut start = 0;
    for (position, spanned) in tokens.iter().enumerate() {
        match spanned.token {
            Token::LeftParen | Token::LeftBrace | Token::LeftBracket => depth += 1,
            Token::RightParen | Token::RightBrace | Token::RightBracket => depth = depth.saturating_sub(1),
            Token::Concat if depth == 0 => {
                read_text_piece(&tokens[start..position], texts, &mut text);
                start = position + 1;
            }
            _ => {}
        }
    }
    read_text_piece(&tokens[start..], texts, &mut text);
    // The values of the server's table end with a blank.
    if let Some(TextPart::Text { text: last }) = text.parts.last_mut() {
        last.truncate(last.trim_end().len());
        if last.is_empty() {
            text.parts.pop();
        }
    }
    text
}

/// The unformatted value of a piece: what the server has under a key, or a quoted text.
fn raw_text(tokens: &[Spanned], texts: &QuestTextSource<'_>) -> Option<String> {
    match tokens {
        [Spanned { token: Token::Str(text), .. }] => Some(decode_latin1(text)),
        [Spanned { token: Token::Name(_), .. }, ..] => match read_name_chain(tokens, 0) {
            Some((chain, last)) if last + 1 == tokens.len() => (texts.value_of)(&chain),
            _ => None,
        },
        _ => None,
    }
}

fn read_text_piece(tokens: &[Spanned], texts: &QuestTextSource<'_>, text: &mut QuestText) {
    if tokens.is_empty() {
        return;
    }
    if let Some(raw) = raw_text(tokens, texts) {
        text.push(TextPart::Text { text: clean_text(&(texts.translate)(&raw)) });
        return;
    }
    if let [Spanned { token: Token::Number(_), .. }] = tokens {
        text.push(TextPart::Text { text: code_of(tokens) });
        return;
    }
    if matches!(tokens[0].token, Token::Name(_))
        && let Some((chain, last)) = read_name_chain(tokens, 0)
        && token_is(tokens, last + 1, &Token::LeftParen)
        && let (arguments, end) = call_arguments(tokens, last + 1)
        && end == tokens.len()
    {
        let vnum = arguments.first().and_then(|argument| literal_count(argument));
        match (chain.as_str(), vnum) {
            ("item_name", Some(vnum)) => return text.push(TextPart::ItemName { vnum }),
            ("mob_name", Some(vnum)) => return text.push(TextPart::MobName { vnum }),
            ("color" | "color256", _) => return,
            ("string.format", _) => {
                if let Some((template, values)) = arguments.split_first()
                    && let Some(raw) = raw_text(template, texts)
                {
                    return read_formatted_text(&raw, values, texts, text);
                }
            }
            _ => {}
        }
    }
    text.push(TextPart::Code { code: code_of(tokens) });
}

/// `string.format(raw, values...)`, then the client's text for the result.
fn read_formatted_text(raw: &str, values: &[&[Spanned]], texts: &QuestTextSource<'_>, text: &mut QuestText) {
    let mark_of = |position: usize| u32::try_from(position).ok().and_then(|position| char::from_u32(ARGUMENT_MARK_START + position));
    let mut marked = String::new();
    let mut used = 0;
    let mut characters = raw.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '%' {
            marked.push(character);
        } else if characters.next_if_eq(&'%').is_some() {
            marked.push('%');
        } else {
            while characters.next_if(|next| next.is_ascii_digit() || matches!(next, '.' | '-' | '+' | ' ')).is_some() {}
            characters.next();
            marked.extend(mark_of(used));
            used += 1;
        }
    }
    let mut words = String::new();
    for character in clean_text(&(texts.translate)(&marked)).chars() {
        match (0..used).find(|position| mark_of(*position) == Some(character)) {
            Some(position) => {
                text.push(TextPart::Text { text: std::mem::take(&mut words) });
                if let Some(value) = values.get(position) {
                    read_text_piece(value, texts, text);
                }
            }
            None => words.push(character),
        }
    }
    text.push(TextPart::Text { text: words });
}

/// Walks the tokens of one script.
struct ScriptReader<'script> {
    tokens: &'script [Spanned],
    position: usize,
    /// Variables that hold the number of a chosen answer, with the answers.
    answers: HashMap<String, Vec<QuestText>>,
    texts: &'script QuestTextSource<'script>,
}

impl ScriptReader<'_> {
    fn read_script(mut self) -> Vec<QuestAction> {
        let mut actions = Vec::new();
        while self.position < self.tokens.len() {
            actions.extend(self.read_block());
            // A block ends at a word that closes it; at the outermost level there is nothing to close.
            self.position += 1;
        }
        actions
    }

    fn current(&self) -> Option<&Token> {
        self.tokens.get(self.position).map(|spanned| &spanned.token)
    }

    /// Reads up to the word that closes the block (not past it).
    fn read_block(&mut self) -> Vec<QuestAction> {
        let answers_outside = self.answers.clone();
        let mut actions = Vec::new();
        while let Some(token) = self.current() {
            match token {
                Token::End | Token::Else | Token::ElseIf | Token::Until => break,
                Token::If => self.read_branches(&mut actions),
                Token::For | Token::While => {
                    while self.current().is_some_and(|token| *token != Token::Do) {
                        self.position += 1;
                    }
                    self.read_closed_block(&mut actions);
                }
                Token::Do | Token::Repeat => self.read_closed_block(&mut actions),
                Token::Function => {
                    while self.current().is_some_and(|token| *token != Token::RightParen) {
                        self.position += 1;
                    }
                    self.read_closed_block(&mut actions);
                }
                Token::Name(_) => self.read_name(&mut actions),
                _ => self.position += 1,
            }
        }
        self.answers = answers_outside;
        actions
    }

    /// From the word before a block to the one after its end.
    fn read_closed_block(&mut self, actions: &mut Vec<QuestAction>) {
        self.position += 1;
        actions.extend(self.read_block());
        self.position += 1;
    }

    fn read_branches(&mut self, actions: &mut Vec<QuestAction>) {
        let mut branches = Vec::new();
        loop {
            let is_otherwise = self.current() == Some(&Token::Else);
            self.position += 1;
            let condition = if is_otherwise { BranchCondition::Otherwise } else { self.read_condition(actions) };
            branches.push(Branch { condition, actions: self.read_block() });
            if !matches!(self.current(), Some(Token::Else | Token::ElseIf)) {
                break;
            }
        }
        self.position += 1;
        if branches.iter().any(|branch| !branch.actions.is_empty()) {
            actions.push(QuestAction::Branches { branches });
        }
    }

    /// Reads up to and past `then`. A question asked inside the condition is added to `actions`.
    fn read_condition(&mut self, actions: &mut Vec<QuestAction>) -> BranchCondition {
        let start = self.position;
        while self.current().is_some_and(|token| *token != Token::Then) {
            self.position += 1;
        }
        let tokens = &self.tokens[start..self.position.min(self.tokens.len())];
        self.position += 1;
        let answer = |options: &[QuestText], number: f64| options.get((number as usize).checked_sub(1)?).cloned();
        let known = match tokens {
            [Spanned { token: Token::Number(number), .. }, Spanned { token: Token::Equal, .. }, Spanned { token: Token::Name(name), .. }]
            | [Spanned { token: Token::Name(name), .. }, Spanned { token: Token::Equal, .. }, Spanned { token: Token::Number(number), .. }] => self.answers.get(name).and_then(|options| answer(options, *number)),
            [Spanned { token: Token::Name(name), .. }, Spanned { token: Token::LeftParen, .. }, ..] if name == "select" => {
                let (arguments, end) = call_arguments(tokens, 1);
                let options: Vec<QuestText> = arguments.iter().map(|argument| read_text(argument, self.texts)).collect();
                let chosen = match &tokens[end..] {
                    [Spanned { token: Token::Equal, .. }, Spanned { token: Token::Number(number), .. }] => answer(&options, *number),
                    _ => None,
                };
                actions.push(QuestAction::Choice { options });
                chosen
            }
            _ => None,
        };
        match known {
            Some(text) => BranchCondition::Answer { text },
            None => BranchCondition::Code { code: code_of(tokens) },
        }
    }

    /// A name: a call with a meaning becomes an action.
    fn read_name(&mut self, actions: &mut Vec<QuestAction>) {
        let start = self.position;
        let Some((chain, last)) = read_name_chain(self.tokens, start) else {
            self.position += 1;
            return;
        };
        self.position = last + 1;
        if token_is(self.tokens, last + 1, &Token::Assign) {
            self.answers.remove(&chain);
            return;
        }
        if !token_is(self.tokens, last + 1, &Token::LeftParen) {
            return;
        }
        let (arguments, end) = call_arguments(self.tokens, last + 1);
        let Some(action) = self.action_of(&chain, &arguments) else {
            // Nothing known by itself; its arguments may hold functions and calls.
            return;
        };
        if let QuestAction::Choice { options } = &action
            && start >= 2
            && self.tokens[start - 1].token == Token::Assign
            && let Token::Name(variable) = &self.tokens[start - 2].token
        {
            self.answers.insert(variable.clone(), options.clone());
        }
        actions.push(action);
        self.position = end;
    }

    fn action_of(&self, chain: &str, arguments: &[&[Spanned]]) -> Option<QuestAction> {
        let text = || arguments.first().map(|argument| read_text(argument, self.texts)).filter(|text| !text.parts.is_empty());
        let number = |position: usize| arguments.get(position).and_then(|argument| literal_number(argument));
        let vnum = || arguments.first().and_then(|argument| literal_count(argument));
        let count = || arguments.get(1).map_or(Some(1), |argument| literal_count(argument));
        Some(match chain {
            "say_title" => QuestAction::Title { text: text()? },
            "say" => QuestAction::Say { text: text()? },
            "say_reward" => QuestAction::Highlight { text: text()? },
            "say_item" => QuestAction::Highlight { text: text()? },
            "say_pc_name" => QuestAction::PlayerSpeaks,
            "select" => QuestAction::Choice { options: arguments.iter().map(|argument| read_text(argument, self.texts)).collect() },
            "select_table" => QuestAction::Choice { options: Vec::new() },
            "send_letter" | "makequestbutton" => QuestAction::Letter { text: text()? },
            "chat" | "syschat" | "notice" | "notice_multiline" | "notice_all" | "d.notice" => QuestAction::Notice { text: text()? },
            "pc.give_item" | "pc.give_item2" => QuestAction::GiveItem { vnum: vnum(), count: count() },
            "pc.remove_item" | "pc.removeitem" => QuestAction::TakeItem { vnum: vnum(), count: count() },
            "pc.changemoney" | "pc.change_money" | "pc.changegold" | "pc.change_gold" => {
                let is_taken = arguments.first()?.first()?.token == Token::Minus;
                QuestAction::ChangeMoney { amount: number(0).map(|amount| amount.abs() as u64), is_taken }
            }
            "pc.give_exp" | "pc.give_exp2" => QuestAction::GiveExperience { amount: number(0).map(|amount| amount.abs() as u64) },
            "pc.warp" | "pc.warp_local" => QuestAction::Teleport,
            "setstate" | "set_state" | "newstate" | "q.setstate" => QuestAction::GoToStep {
                step: match arguments.first()? {
                    [Spanned { token: Token::Str(name), .. }] => Some(decode_latin1(name)),
                    _ => None,
                },
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_of(key: &str) -> Option<String> {
        let value = match key {
            "gameforge.q.menu" => "[LC;1] ",
            "gameforge.q.hello" => "[LC;2] ",
            "gameforge.q.yes" => "[LC;3] ",
            "gameforge.q.no" => "[LC;4] ",
            "gameforge.q.count" => "[LC;5;%s;%d] ",
            _ => return None,
        };
        Some(value.to_string())
    }

    fn translate(line: &str) -> String {
        let line = line.replace("[LC;1]", "Yardım et").replace("[LC;2]", "Merhaba![ENTER]Nasılsın?").replace("[LC;3]", "Evet").replace("[LC;4]", "Hayır");
        match line.strip_prefix("[LC;5;").and_then(|rest| rest.split_once(']')) {
            // The client's text puts the arguments the other way round.
            Some((fields, _)) => fields.split_once(';').map(|(first, second)| format!("{second} tane {first} getir")).unwrap(),
            None => line,
        }
    }

    fn quest(files: &[(&str, &str)]) -> QuestContents {
        let files: Vec<SourceFile> = files.iter().map(|(path, content)| SourceFile { relative_path: (*path).to_string(), content: content.as_bytes().to_vec() }).collect();
        let mut contents = build_quest_contents(&QuestTree::build(&files), &files, &QuestTextSource { value_of: &value_of, translate: &translate });
        assert_eq!(contents.len(), 1);
        contents.remove(0)
    }

    fn actions(script: &str) -> Vec<QuestAction> {
        quest(&[("state/q", "q={[\"start\"]=0}"), ("notarget/login/q.start", script)]).steps.remove(0).handlers.remove(0).actions
    }

    fn text(words: &str) -> QuestText {
        QuestText { parts: vec![TextPart::Text { text: words.to_string() }] }
    }

    #[test]
    fn a_dialog_keeps_its_answers_and_where_they_lead() {
        let read = actions(
            "say_title ( \"Bekçi\" ) say ( gameforge . q . hello ) local s = select ( gameforge . q . yes , gameforge . q . no ) \
             if 1 == s then pc . give_item2 ( \"00053\" , 2 ) q . setstate ( \"next\" ) elseif s == 2 then say_pc_name ( ) else char_log ( 0 ) end",
        );
        assert_eq!(read[1], QuestAction::Say { text: text("Merhaba!\nNasılsın?") });
        assert_eq!(read[2], QuestAction::Choice { options: vec![text("Evet"), text("Hayır")] });
        let QuestAction::Branches { branches } = &read[3] else { panic!("{read:?}") };
        assert_eq!(branches[0].condition, BranchCondition::Answer { text: text("Evet") });
        assert_eq!(branches[0].actions, [QuestAction::GiveItem { vnum: Some(53), count: Some(2) }, QuestAction::GoToStep { step: Some("next".to_string()) }]);
        assert_eq!((&branches[1].condition, &branches[1].actions), (&BranchCondition::Answer { text: text("Hayır") }, &vec![QuestAction::PlayerSpeaks]));
        assert_eq!((&branches[2].condition, branches[2].actions.len()), (&BranchCondition::Otherwise, 0));
    }

    #[test]
    fn a_question_inside_a_condition_is_understood() {
        let read = actions("if select ( gameforge . q . yes , gameforge . q . no ) == 2 then return end if select ( \"a\" ) == 1 then say ( \"b\" ) end");
        assert_eq!(read.len(), 3, "{read:?}");
        assert_eq!(read[0], QuestAction::Choice { options: vec![text("Evet"), text("Hayır")] });
        assert_eq!(read[2], QuestAction::Branches { branches: vec![Branch { condition: BranchCondition::Answer { text: text("a") }, actions: vec![QuestAction::Say { text: text("b") }] }] });
    }

    #[test]
    fn filled_in_texts_follow_the_clients_order() {
        let read = actions("say ( string . format ( gameforge . q . count , item_name ( 19 ) , pc . getqf ( \"n\" ) + 1 ) )");
        let QuestAction::Say { text } = &read[0] else { panic!("{read:?}") };
        assert_eq!(text.display(&|vnum| format!("eşya {vnum}"), &|_| String::new()), "‹pc.getqf(\"n\") + 1› tane eşya 19 getir");
        assert_eq!(actions("say ( \"a\" .. mob_name ( 101 ) .. unknown . key )")[0], QuestAction::Say { text: QuestText { parts: vec![TextPart::Text { text: "a".into() }, TextPart::MobName { vnum: 101 }, TextPart::Code { code: "unknown.key".into() }] } });
    }

    #[test]
    fn computed_amounts_are_left_open_and_loops_are_looked_into() {
        let read = actions("for i = 1 , 3 do pc . changegold ( - cost ) end while x do pc . change_money ( 500 ) end local f = { function ( ) pc . give_item2 ( reward ) end } pc . changemoney ( - 3e+06 ) end say ( \"son\" )");
        assert_eq!(
            read,
            [
                QuestAction::ChangeMoney { amount: None, is_taken: true },
                QuestAction::ChangeMoney { amount: Some(500), is_taken: false },
                QuestAction::GiveItem { vnum: None, count: Some(1) },
                QuestAction::ChangeMoney { amount: Some(3_000_000), is_taken: true },
                // An `end` too many does not stop the reading.
                QuestAction::Say { text: text("son") },
            ]
        );
    }

    #[test]
    fn the_same_script_is_shown_once_for_its_characters_and_events() {
        let contents = quest(&[
            ("state/q", "q={[\"start\"]=0,[\"done\"]=7,[\"a\"]=5}"),
            ("9006/chat/q.start.0.script", "say ( \"x\" )"),
            ("9006/chat/q.start.0.when", "return pc . get_level ( ) >= 5"),
            ("9006/chat/q.start.0.arg", "gameforge.q.menu"),
            ("9007/chat/q.start.0.script", "say ( \"x\" )"),
            ("9007/chat/q.start.0.when", "return pc . get_level ( ) >= 5"),
            ("9007/chat/q.start.0.arg", "gameforge.q.menu"),
            ("notarget/info/q.start", "say ( \"y\" )"),
            ("notarget/button/q.start", "say ( \"y\" )"),
        ]);
        assert_eq!(contents.steps.iter().map(|step| step.name.as_str()).collect::<Vec<_>>(), ["start", "a", "done"]);
        let handlers = &contents.steps[0].handlers;
        assert_eq!(handlers.len(), 2, "{handlers:#?}");
        assert_eq!((handlers[0].events.as_slice(), handlers[0].targets.as_slice()), (&["button".to_string(), "info".to_string()][..], &["notarget".to_string()][..]));
        assert_eq!(handlers[1].targets, ["9006", "9007"]);
        assert_eq!((handlers[1].menu_text.as_ref(), handlers[1].condition.as_deref()), (Some(&text("Yardım et")), Some("pc.get_level() >= 5")));
    }

    #[test]
    fn steps_follow_the_way_through_the_quest() {
        let contents = quest(&[
            ("state/q", "q={[\"start\"]=0,[\"__COMPLETE__\"]=1,[\"a\"]=2,[\"run\"]=3,[\"z\"]=4}"),
            ("notarget/login/q.run", "setstate ( \"z\" )"),
            ("notarget/target/q.z.0.arg", "__TARGET__.click"),
            ("notarget/target/q.z.0.script", "if x then set_state ( \"__COMPLETE__\" ) else set_state ( \"a\" ) end"),
        ]);
        assert_eq!(contents.steps.iter().map(|step| step.name.as_str()).collect::<Vec<_>>(), ["start", "run", "z", "a", "__COMPLETE__"]);
        let handler = &contents.steps[2].handlers[0];
        assert_eq!((handler.events.as_slice(), &handler.menu_text), (&["target.click".to_string()][..], &None));
    }

    #[test]
    fn an_unreadable_script_is_a_problem_and_marks_are_removed() {
        assert_eq!(quest(&[("notarget/login/q.start", "say ( \"open")]).problems.len(), 1);
        assert_eq!(clean_text("[COLOR r;1]a[/COLOR][ENTER][Kişisel][DELAY"), "a\n[Kişisel][DELAY");
    }
}
