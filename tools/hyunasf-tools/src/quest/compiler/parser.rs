//! The quest compiler proper: a port of `parse()` in `game/src/quest/qc.cc`.
//!
//! `qc` does not build a syntax tree. It walks the token stream with a small state machine (`quest` -> `state` ->
//! `when` / `function`) and writes every `when` body back as text, token by token, separated by spaces, with a line break
//! wherever the lexer moved to a new line. This port follows the C code step by step (including its use of the
//! look-ahead token, which decides where line breaks go) so the output is byte for byte the same.
//!
//! What a body goes through:
//! * the argument of `set_state` / `setstate` / `newstate` is turned into a string (`set_state(use)` ->
//!   `set_state ( "use" )`) and must name a state of the quest;
//! * `when x.chat."text" or y.chat."text"` stores the same body under every listed event;
//! * a body with a `with` condition and without an argument becomes `if <condition> then <body> return end `, and
//!   bodies of the same event and state are joined;
//! * every called function name (`pc.getqf`, `say`) is collected, so callers can report names that neither the
//!   server (`quest_functions`) nor the quest itself defines.
//!
//! Syntax checks of conditions and bodies go through a [`SyntaxChecker`] (Strategy), so the pure compiler is tested
//! without a Lua parser and the command plugs in the server's own one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::lexer::{LexError, QcLexer, QcToken, Reserved};

/// Checks that generated Lua text parses (`check_syntax` in `qc.cc`).
pub trait SyntaxChecker {
    /// `Err` holds the parser's message.
    fn check(&self, source: &[u8], chunk_name: &str) -> Result<(), String>;
}

/// A checker that accepts everything (unit tests, or when only the output matters).
pub struct NoSyntaxCheck;

impl SyntaxChecker for NoSyntaxCheck {
    fn check(&self, _source: &[u8], _chunk_name: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A compile error with the line it was found on (as the lexer counted it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub line: u32,
    pub message: String,
}

impl fmt::Display for CompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.line, self.message)
    }
}

impl From<LexError> for CompileError {
    fn from(error: LexError) -> Self {
        Self { line: error.line, message: error.message }
    }
}

/// A `when` body that has an argument (`chat."text"`, `kill` of a target, ...): it gets its own `.script`, `.when` and
/// `.arg` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentScript {
    /// The `with` condition, empty when there is none.
    pub condition: Vec<u8>,
    /// The argument with its leading `.` (`.gameforge.warehouse._10_npcChat`).
    pub argument: Vec<u8>,
    pub script: Vec<u8>,
}

/// Everything `qc` learned from one source file; [`super::output_tree`] turns it into files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompiledQuest {
    pub quest_name: Vec<u8>,
    /// The quest level `with` condition (`quest x with <condition> begin`), empty when there is none.
    pub start_condition: Vec<u8>,
    /// Every declared state name, sorted like `std::set<std::string>`.
    pub state_names: BTreeSet<Vec<u8>>,
    /// The quest's `function`s as table fields (`,name= function (a,b)body`), in source order.
    pub functions_text: Vec<u8>,
    /// Bodies without an argument: event (`login`, `20001.click`) -> state -> joined script text.
    pub plain_scripts: BTreeMap<Vec<u8>, BTreeMap<Vec<u8>, Vec<u8>>>,
    /// Bodies with an argument: event -> state -> scripts in source order.
    pub argument_scripts: BTreeMap<Vec<u8>, BTreeMap<Vec<u8>, Vec<ArgumentScript>>>,
    /// `quest.function` names the quest defines.
    pub defined_functions: BTreeSet<String>,
    /// Names the bodies call (`say`, `pc.getqf`, `quest.function`).
    pub called_functions: BTreeSet<String>,
}

impl CompiledQuest {
    /// Called names that neither `known_functions` (the server's `quest_functions`) nor the quest defines
    /// (`CheckUsedFunction`; the original only prints them).
    pub fn undeclared_functions(&self, known_functions: &BTreeSet<String>) -> Vec<String> {
        self.called_functions
            .iter()
            .filter(|name| !known_functions.contains(*name) && !self.defined_functions.contains(*name))
            .cloned()
            .collect()
    }
}

/// States of the walk (`parse_state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParseState {
    Start,
    Quest,
    QuestWithOrBegin,
    StateList,
    StateName,
    StateBegin,
    WhenListOrFunction,
    WhenName,
    WhenWithOrBegin,
    WhenBody,
    FunctionName,
    FunctionArgument,
    FunctionBody,
}

/// Compiles one (pre-processed) quest source.
pub fn compile_quest(source: &[u8], syntax_checker: &dyn SyntaxChecker) -> Result<CompiledQuest, CompileError> {
    QuestParser::new(source, syntax_checker).run()
}

/// The walk's working state (the local variables of `parse()`).
struct QuestParser<'source, 'checker> {
    lexer: QcLexer<'source>,
    syntax_checker: &'checker dyn SyntaxChecker,
    state: ParseState,
    nested: i32,
    output: CompiledQuest,
    current_state_name: Vec<u8>,
    current_when_name: Vec<u8>,
    current_when_condition: Vec<u8>,
    current_when_argument: Vec<u8>,
    /// Earlier names of a `when a or b or c` list.
    when_names_and_arguments: Vec<(Vec<u8>, Vec<u8>)>,
    current_function_name: Vec<u8>,
    current_function_arguments: Vec<u8>,
    /// Line -> state name of every `set_state` argument, checked at the end.
    used_state_names: BTreeMap<u32, Vec<u8>>,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

impl<'source, 'checker> QuestParser<'source, 'checker> {
    fn new(source: &'source [u8], syntax_checker: &'checker dyn SyntaxChecker) -> Self {
        Self {
            lexer: QcLexer::new(source),
            syntax_checker,
            state: ParseState::Start,
            nested: 0,
            output: CompiledQuest::default(),
            current_state_name: Vec::new(),
            current_when_name: Vec::new(),
            current_when_condition: Vec::new(),
            current_when_argument: Vec::new(),
            when_names_and_arguments: Vec::new(),
            current_function_name: Vec::new(),
            current_function_arguments: Vec::new(),
            used_state_names: BTreeMap::new(),
        }
    }

    fn error(&self, message: impl Into<String>) -> CompileError {
        CompileError { line: self.lexer.line_number, message: message.into() }
    }

    fn expect_nesting(&self, expected: i32) -> Result<(), CompileError> {
        if self.nested == expected { Ok(()) } else { Err(self.error(format!("assertion failure : nested=={expected}"))) }
    }

    /// Fails at the end of the input inside a construct (the original loops forever there).
    fn reject_end_of_stream(&self) -> Result<(), CompileError> {
        if self.lexer.token == QcToken::EndOfStream { Err(self.error("beklenmeyen dosya sonu (eksik 'end'?)")) } else { Ok(()) }
    }

    fn check_syntax(&self, source: &[u8], chunk_name: &[u8]) -> Result<(), CompileError> {
        self.syntax_checker
            .check(source, &text(chunk_name))
            .map_err(|message| self.error(format!("syntax error : {message}")))
    }

    fn run(mut self) -> Result<CompiledQuest, CompileError> {
        loop {
            self.lexer.next_token()?;
            if self.lexer.token == QcToken::EndOfStream {
                break;
            }
            match self.state {
                ParseState::Start => self.on_start()?,
                ParseState::Quest => self.on_quest_name()?,
                ParseState::QuestWithOrBegin => self.on_quest_with_or_begin()?,
                ParseState::StateList => self.on_state_list()?,
                ParseState::StateName => self.on_state_name()?,
                ParseState::StateBegin => self.on_state_begin()?,
                ParseState::WhenListOrFunction => self.on_when_list_or_function()?,
                ParseState::WhenName => self.on_when_name()?,
                ParseState::WhenWithOrBegin => self.on_when_with_or_begin()?,
                ParseState::WhenBody => self.on_when_body()?,
                ParseState::FunctionName => self.on_function_name(),
                ParseState::FunctionArgument => self.on_function_argument()?,
                ParseState::FunctionBody => self.on_function_body()?,
            }
        }
        self.expect_nesting(0)?;
        for (line, state_name) in &self.used_state_names {
            if !self.output.state_names.contains(state_name) {
                return Err(CompileError { line: *line, message: format!("state name not found : {}", text(state_name)) });
            }
        }
        Ok(self.output)
    }

    fn on_start(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(0)?;
        if !self.lexer.token.is_reserved(Reserved::Quest) {
            return Err(self.error("must start with 'quest'"));
        }
        self.state = ParseState::Quest;
        Ok(())
    }

    fn on_quest_name(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(0)?;
        let Some(name) = self.lexer.token.text() else { return Err(self.error("quest name must be given")) };
        self.output.quest_name = name.to_vec();
        self.state = ParseState::QuestWithOrBegin;
        Ok(())
    }

    /// After `with`: the tokens up to `begin`, separated by spaces.
    fn read_with_condition(&mut self) -> Result<Vec<u8>, CompileError> {
        self.lexer.next_token()?;
        let mut condition = self.lexer.token.to_bytes();
        self.lexer.next_token()?;
        while !self.lexer.token.is_reserved(Reserved::Do) {
            self.reject_end_of_stream()?;
            condition.push(b' ');
            self.lexer.token.write_to(&mut condition);
            self.lexer.next_token()?;
        }
        Ok(condition)
    }

    fn wrap_condition(condition: &[u8]) -> Vec<u8> {
        [&b"if "[..], condition, b" then end"].concat()
    }

    fn on_quest_with_or_begin(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(0)?;
        if self.lexer.token.is_reserved(Reserved::With) {
            let condition = self.read_with_condition()?;
            self.check_syntax(&Self::wrap_condition(&condition), &self.output.quest_name)?;
            self.output.start_condition = condition;
        }
        if !self.lexer.token.is_reserved(Reserved::Do) {
            return Err(self.error(format!("quest doesn't have begin-end clause. ({})", self.lexer.token)));
        }
        self.state = ParseState::StateList;
        self.nested += 1;
        Ok(())
    }

    fn on_state_list(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(1)?;
        if self.lexer.token.is_reserved(Reserved::State) {
            self.state = ParseState::StateName;
        } else if self.lexer.token.is_reserved(Reserved::End) {
            self.nested -= 1;
            self.state = ParseState::Start;
        } else {
            return Err(self.error("expecting 'state'"));
        }
        Ok(())
    }

    fn on_state_name(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(1)?;
        let Some(name) = self.lexer.token.text() else { return Err(self.error("state name must be given")) };
        self.current_state_name = name.to_vec();
        self.output.state_names.insert(name.to_vec());
        self.state = ParseState::StateBegin;
        Ok(())
    }

    fn on_state_begin(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(1)?;
        if !self.lexer.token.is_reserved(Reserved::Do) {
            return Err(self.error("state doesn't have begin-end clause."));
        }
        self.nested += 1;
        self.state = ParseState::WhenListOrFunction;
        Ok(())
    }

    fn on_when_list_or_function(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(2)?;
        match &self.lexer.token {
            QcToken::Reserved(Reserved::When) => {
                self.state = ParseState::WhenName;
                self.when_names_and_arguments.clear();
            }
            QcToken::Reserved(Reserved::End) => {
                self.nested -= 1;
                self.state = ParseState::StateList;
            }
            QcToken::Reserved(Reserved::Function) => self.state = ParseState::FunctionName,
            _ => return Err(self.error("expecting 'when' or 'function'")),
        }
        Ok(())
    }

    /// `login`, `20001.chat."text"`, `kill`, `20001.target.click`, `button(...)`, `a or b`.
    fn on_when_name(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(2)?;
        match &self.lexer.token {
            QcToken::Number(number) => {
                // The lexer already ate the `.` after the number (`20001.`); `qc` puts it back as the look-ahead.
                self.current_when_name = (*number as u32).to_string().into_bytes();
                self.lexer.lookahead = QcToken::Character(b'.');
            }
            QcToken::Name(name) | QcToken::String(name) => {
                self.current_when_name = name.clone();
                self.lexer.read_lookahead()?;
            }
            _ => return Err(self.error("when name must be given")),
        }
        self.state = ParseState::WhenWithOrBegin;
        self.current_when_argument.clear();
        if self.lexer.lookahead.is_character(b'.') {
            self.lexer.next_token()?;
            self.current_when_name.push(b'.');
            self.lexer.next_token()?;
            let event = self.lexer.token.to_bytes();
            if event == b"target" {
                // `20001.target.click` -> event `target`, argument `.20001` + the rest.
                let mut argument = b".".to_vec();
                argument.extend_from_slice(&self.current_when_name[..self.current_when_name.len() - 1]);
                self.current_when_argument = argument;
                self.current_when_name = b"target".to_vec();
            } else {
                self.current_when_name.extend_from_slice(&event);
            }
            self.lexer.read_lookahead()?;
        }
        let argument = self.read_when_argument()?;
        self.current_when_argument.extend_from_slice(&argument);

        if self.lexer.lookahead.is_reserved(Reserved::Or) {
            self.state = ParseState::WhenName;
            self.when_names_and_arguments.push((self.current_when_name.clone(), self.current_when_argument.clone()));
            self.lexer.next_token()?;
        }
        Ok(())
    }

    /// The rest of a `when` name: `.a.b`, then (`ENABLE_WHEN_PARENTHESIS`) one `( ... )` group and one `[ ... ]`
    /// group followed by more `.x` parts. Tokens are written without spaces.
    fn read_when_argument(&mut self) -> Result<Vec<u8>, CompileError> {
        let mut argument = Vec::new();
        self.read_dotted_parts(&mut argument)?;
        if self.lexer.lookahead.is_character(b'(') {
            self.read_bracketed_group(b'(', b')', &mut argument)?;
        }
        if self.lexer.lookahead.is_character(b'[') {
            self.read_bracketed_group(b'[', b']', &mut argument)?;
            self.read_dotted_parts(&mut argument)?;
        }
        Ok(argument)
    }

    fn read_dotted_parts(&mut self, argument: &mut Vec<u8>) -> Result<(), CompileError> {
        while self.lexer.lookahead.is_character(b'.') {
            self.lexer.next_token()?;
            argument.push(b'.');
            self.lexer.next_token()?;
            self.lexer.token.write_to(argument);
            self.lexer.read_lookahead()?;
        }
        Ok(())
    }

    /// Copies tokens up to the matching `close`. Like the original the closing token itself is written by hand and then
    /// overwritten in the look-ahead slot, so it is never seen as a token.
    fn read_bracketed_group(&mut self, open: u8, close: u8, argument: &mut Vec<u8>) -> Result<(), CompileError> {
        let mut depth = 0;
        while !self.lexer.lookahead.is_character(close) || depth > 1 {
            if self.lexer.lookahead == QcToken::EndOfStream {
                return Err(self.error(format!("'{}' kapanmadan dosya bitti", close as char)));
            }
            if self.lexer.lookahead.is_character(open) {
                depth += 1;
            } else if self.lexer.lookahead.is_character(close) {
                depth -= 1;
            }
            self.lexer.next_token()?;
            self.lexer.token.write_to(argument);
            self.lexer.read_lookahead()?;
        }
        argument.push(close);
        self.lexer.read_lookahead()?;
        Ok(())
    }

    fn on_when_with_or_begin(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(2)?;
        self.current_when_condition.clear();
        if self.lexer.token.is_reserved(Reserved::With) {
            let condition = self.read_with_condition()?;
            let chunk_name = [&self.current_state_name[..], &condition].concat();
            self.check_syntax(&Self::wrap_condition(&condition), &chunk_name)?;
            self.current_when_condition = condition;
        }
        if !self.lexer.token.is_reserved(Reserved::Do) {
            return Err(self.error(format!("when doesn't have begin-end clause. ({})", self.lexer.token)));
        }
        self.state = ParseState::WhenBody;
        self.nested += 1;
        Ok(())
    }

    /// Counts block openers and `end`s (`for` is not counted: its `do` is).
    fn track_nesting(&mut self) {
        match &self.lexer.token {
            QcToken::Reserved(Reserved::Do | Reserved::If | Reserved::Function) => self.nested += 1,
            QcToken::Reserved(Reserved::End) => self.nested -= 1,
            _ => {}
        }
    }

    fn on_when_body(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(3)?;
        let mut script = Vec::new();
        let mut calls = CallTracker::new(&self.lexer.token);
        let mut state_check = 0;
        loop {
            self.reject_end_of_stream()?;
            self.track_nesting();
            calls.observe(&mut self.lexer, &mut self.output.called_functions)?;

            if state_check > 0 {
                state_check -= 1;
                if state_check == 0 && let Some(state_name) = self.lexer.token.text().map(<[u8]>::to_vec) {
                    self.used_state_names.insert(self.lexer.line_number, state_name.clone());
                    self.lexer.token = QcToken::String(state_name);
                }
            }
            if matches!(&self.lexer.token, QcToken::Name(name) if matches!(name.as_slice(), b"set_state" | b"newstate" | b"setstate")) {
                state_check = 2;
            }
            if self.nested == 2 {
                break;
            }
            self.lexer.token.write_to(&mut script);
            script.push(b' ');
            calls.previous = self.lexer.token.clone();
            self.lexer.next_token()?;
            if self.lexer.line_number != self.lexer.last_line {
                script.push(b'\n');
            }
        }

        let chunk_name = [&self.current_state_name[..], &self.current_when_condition].concat();
        self.check_syntax(&script, &chunk_name)?;
        self.store_when_body(&script);
        self.state = ParseState::WhenListOrFunction;
        Ok(())
    }

    /// Stores the body under the current event and every earlier event of an `or` list (in the original's order:
    /// the last name first, then the earlier ones from the first on).
    fn store_when_body(&mut self, script: &[u8]) {
        self.when_names_and_arguments.reverse();
        loop {
            let state_name = self.current_state_name.clone();
            if self.current_when_argument.is_empty() {
                let joined = self.output.plain_scripts.entry(self.current_when_name.clone()).or_default().entry(state_name).or_default();
                if self.current_when_condition.is_empty() {
                    joined.extend_from_slice(script);
                } else {
                    joined.extend_from_slice(b"if ");
                    joined.extend_from_slice(&self.current_when_condition);
                    joined.extend_from_slice(b" then ");
                    joined.extend_from_slice(script);
                    joined.extend_from_slice(b" return end ");
                }
            } else {
                self.output.argument_scripts.entry(self.current_when_name.clone()).or_default().entry(state_name).or_default().push(ArgumentScript {
                    condition: self.current_when_condition.clone(),
                    argument: self.current_when_argument.clone(),
                    script: script.to_vec(),
                });
            }
            let Some((name, argument)) = self.when_names_and_arguments.pop() else { break };
            self.current_when_name = name;
            self.current_when_argument = argument;
        }
    }

    fn on_function_name(&mut self) {
        // Anything but a name is skipped silently, like the original.
        if let QcToken::Name(name) = &self.lexer.token {
            self.current_function_name = name.clone();
            let mut qualified = self.output.quest_name.clone();
            qualified.push(b'.');
            qualified.extend_from_slice(name);
            self.output.defined_functions.insert(text(&qualified));
            self.state = ParseState::FunctionArgument;
        }
    }

    fn on_function_argument(&mut self) -> Result<(), CompileError> {
        if !self.lexer.token.is_character(b'(') {
            return Err(self.error("assertion failure : t.token == '('"));
        }
        self.lexer.next_token()?;
        let mut arguments = b"(".to_vec();
        if !self.lexer.token.is_character(b')') {
            loop {
                let QcToken::Name(name) = &self.lexer.token else {
                    return Err(self.error(format!(
                        "invalud argument name {} for function {}",
                        self.lexer.token,
                        text(&self.current_function_name)
                    )));
                };
                arguments.extend_from_slice(name);
                self.lexer.next_token()?;
                if !self.lexer.token.is_character(b')') {
                    arguments.push(b',');
                }
                if !self.lexer.test_next(b',')? {
                    break;
                }
            }
        }
        arguments.push(b')');
        self.current_function_arguments = arguments;
        self.state = ParseState::FunctionBody;
        self.nested += 1;
        Ok(())
    }

    fn on_function_body(&mut self) -> Result<(), CompileError> {
        self.expect_nesting(3)?;
        let mut body = Vec::new();
        let mut calls = CallTracker::new(&self.lexer.token);
        while self.nested >= 3 {
            self.reject_end_of_stream()?;
            self.track_nesting();
            calls.observe(&mut self.lexer, &mut self.output.called_functions)?;
            // Unlike a `when` body the closing `end` is part of the text.
            self.lexer.token.write_to(&mut body);
            body.push(b' ');
            if self.nested == 2 {
                break;
            }
            calls.previous = self.lexer.token.clone();
            self.lexer.next_token()?;
            if self.lexer.line_number != self.lexer.last_line {
                body.push(b'\n');
            }
        }
        self.state = ParseState::WhenListOrFunction;
        let functions = &mut self.output.functions_text;
        functions.push(b',');
        functions.extend_from_slice(&self.current_function_name);
        functions.extend_from_slice(b"= function ");
        functions.extend_from_slice(&self.current_function_arguments);
        functions.extend_from_slice(&body);
        Ok(())
    }
}

/// Collects called function names inside a body (the `callname` / `registered` / `prev` logic of `qc.cc`). Reading
/// the look-ahead token here moves the lexer's line counter, which changes where line breaks are written, so this runs
/// even when nobody needs the names.
struct CallTracker {
    previous: QcToken,
    pending_dotted_name: Option<String>,
    registered: bool,
}

impl CallTracker {
    fn new(first_token: &QcToken) -> Self {
        // `qc` replaces a leading `.` with any other token so `.x(` is not taken for a call of `.`.
        let previous = if first_token.is_character(b'.') { QcToken::Reserved(Reserved::Do) } else { first_token.clone() };
        Self { previous, pending_dotted_name: None, registered: false }
    }

    fn observe(&mut self, lexer: &mut QcLexer<'_>, called_functions: &mut BTreeSet<String>) -> Result<(), LexError> {
        if let Some(dotted_name) = self.pending_dotted_name.take() {
            lexer.read_lookahead()?;
            if lexer.lookahead.is_character(b'(') {
                called_functions.insert(dotted_name);
                self.registered = true;
            }
        } else if lexer.token.is_character(b'(') {
            if !self.registered && let QcToken::Name(name) = &self.previous {
                called_functions.insert(text(name));
            }
            self.registered = false;
        }
        if lexer.token.is_character(b'.') {
            lexer.read_lookahead()?;
            self.pending_dotted_name = Some(format!("{}.{}", self.previous, lexer.lookahead));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(source: &str) -> CompiledQuest {
        compile_quest(source.as_bytes(), &NoSyntaxCheck).unwrap()
    }

    fn plain(quest: &CompiledQuest, event: &str, state: &str) -> String {
        text(&quest.plain_scripts[event.as_bytes()][state.as_bytes()])
    }

    #[test]
    fn bodies_are_written_token_by_token() {
        let quest = compile("quest q begin\n state start begin\n  when login begin\n   if pc.gold < 500 then\n    say(\"x\")\n   end\n  end\n end\nend\n");
        assert_eq!(quest.quest_name, b"q");
        assert_eq!(plain(&quest, "login", "start"), "if pc . gold < 500 then \nsay ( \"x\" ) \nend \n");
    }

    #[test]
    fn set_state_arguments_become_strings() {
        let quest = compile("quest q begin state start begin when login begin set_state(other) end end state other begin end end");
        assert_eq!(plain(&quest, "login", "start"), "set_state ( \"other\" ) ");
        let error = compile_quest(b"quest q begin state start begin when login begin\nset_state(missing) end end end", &NoSyntaxCheck).unwrap_err();
        assert_eq!(error.message, "state name not found : missing");
        assert_eq!(error.line, 2);
    }

    #[test]
    fn chat_arguments_and_or_lists() {
        let quest = compile("quest q begin state start begin when 20001.chat.\"Hi\" or 20002.chat.gameforge.x._1 with pc.level > 5 begin say(1) end end end");
        let first = &quest.argument_scripts[&b"20001.chat"[..]][&b"start"[..]][0];
        assert_eq!(first.argument, b".\"Hi\"");
        assert_eq!(first.condition, b"pc . level > 5");
        assert_eq!(first.script, b"say ( 1 ) ");
        assert_eq!(quest.argument_scripts[&b"20002.chat"[..]][&b"start"[..]][0].argument, b".gameforge.x._1");
    }

    #[test]
    fn target_events_move_the_npc_into_the_argument() {
        let quest = compile("quest q begin state start begin when 20001.target.click begin end end end");
        assert_eq!(quest.argument_scripts[&b"target"[..]][&b"start"[..]][0].argument, b".20001.click");
    }

    #[test]
    fn conditions_wrap_plain_bodies_and_join() {
        let quest = compile("quest q begin state start begin when login with a begin x() end when login begin y() end end end");
        assert_eq!(plain(&quest, "login", "start"), "if a then x ( )  return end y ( ) ");
    }

    #[test]
    fn functions_keep_their_end() {
        let quest = compile("quest q begin state start begin function f(a, b) return a end when login begin q.f(1) end end end");
        assert_eq!(text(&quest.functions_text), ",f= function (a,b)return a end ");
        assert!(quest.defined_functions.contains("q.f"));
        assert!(quest.called_functions.contains("q.f"));
        let known = BTreeSet::from(["say".to_string()]);
        assert!(quest.undeclared_functions(&known).is_empty());
    }

    #[test]
    fn called_functions_are_collected() {
        let quest = compile("quest q begin state start begin when login begin say(pc.getqf(\"x\")) local t = pc.level end end end");
        assert_eq!(quest.called_functions, BTreeSet::from(["say".to_string(), "pc.getqf".to_string()]));
        let known = BTreeSet::from(["say".to_string()]);
        assert_eq!(quest.undeclared_functions(&known), vec!["pc.getqf".to_string()]);
    }

    #[test]
    fn structural_errors_are_reported() {
        assert_eq!(compile_quest(b"state x", &NoSyntaxCheck).unwrap_err().message, "must start with 'quest'");
        assert!(compile_quest(b"quest q begin state start begin when login begin x()", &NoSyntaxCheck).is_err());
        assert_eq!(compile_quest(b"quest q begin when", &NoSyntaxCheck).unwrap_err().message, "expecting 'state'");
    }

    #[test]
    fn syntax_checker_errors_stop_the_compile() {
        struct Rejecting;
        impl SyntaxChecker for Rejecting {
            fn check(&self, _source: &[u8], _chunk_name: &str) -> Result<(), String> {
                Err("bad".into())
            }
        }
        let error = compile_quest(b"quest q begin state start begin when login begin end end end", &Rejecting).unwrap_err();
        assert_eq!(error.message, "syntax error : bad");
    }
}
