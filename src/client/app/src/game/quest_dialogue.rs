//! A page of a quest's talk as the player sees it (pure): the lines of text, what the player can answer with,
//! and what the page asks of the client besides.
//!
//! This is what the old client's `CPythonEventManager::ProcessEventSet` and `uiquest.py` make of the commands of
//! a page ([`hyunasf_client::quest_script`]), with one difference in kind: the old client writes a page letter by
//! letter while the player watches; here a page is read in one go and shown whole (`[DELAY]`, `[SLEEP]` and
//! `[WAIT]` mean nothing).
//!
//! * **Lines.** Letters fill the line that is being written; `[ENTER]` ends it, and so does the letter that
//!   makes it [`LINE_LENGTH`] long (in the middle of a word, as in the old client: quest writers break their
//!   lines themselves). A line has one color: the one that was set when its last letter was written.
//! * **Answers.** `[NEXT]`, `[DONE]` and `[CONFIRM_WAIT]` give the page a button; `[QUESTION]` gives it the
//!   entries of a choice; `[INPUT]` asks for a text. What the server is told when the player answers is worked
//!   out here ([`DialoguePage::replies_to`]).
//! * **Besides.** A page without a window (`setskin(NOWINDOW)`) only carries commands for other parts of the
//!   client ([`DialogueEffect`]: the letter of a quest).

use hyunasf_assets::formats::server_texts::{mark_number, replace_marks};
use hyunasf_client::quest_script::{ScriptCommand, ScriptPiece, skin};
use hyunasf_client::session::QUEST_NEXT_ANSWER;

/// How many letters fit on a line of a page, and on a line of the narrow scroll skin (`SetRestrictedCount`).
pub const LINE_LENGTH: usize = 60;
pub const SCROLL_LINE_LENGTH: usize = 36;
/// The most letters the text a quest asks for can have (the old window's input).
pub const MAXIMUM_INPUT_LENGTH: usize = 30;

/// The color of a line nobody colored, and the color the name of an item is written in (`[ITEM]`).
pub const PLAIN_LINE_COLOR: [u8; 3] = [255, 255, 255];
const ITEM_NAME_COLOR: [u8; 3] = [255, 51, 51];

/// The names a page writes by number (`[ITEM value;27001]`, `[MOB value;101]`), in the client's language.
pub trait DialogueNames {
    fn item_name(&self, vnum: u32) -> Option<String>;
    fn monster_name(&self, vnum: u32) -> Option<String>;
}

/// The marks the server writes names by number with, anywhere in a text (`CPythonLocale::FormatString`).
const ITEM_NAME_MARK: &str = "[IN;";
const MONSTER_NAME_MARK: &str = "[MN;";

/// `text` with the names it writes by number written out (`[IN;27001]`, `[MN;101]`); a number the client's
/// tables do not have stays as it is.
pub fn write_out_names(text: &str, names: &dyn DialogueNames) -> String {
    let with_monsters = replace_marks(text, MONSTER_NAME_MARK, &|fields| names.monster_name(mark_number(fields)?));
    replace_marks(&with_monsters, ITEM_NAME_MARK, &|fields| names.item_name(mark_number(fields)?))
}

/// One line of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueLine {
    pub text: String,
    /// Red, green, blue.
    pub color: [u8; 3],
    /// The line stands in the middle of the window instead of at its left edge.
    pub is_centered: bool,
}

/// The button under the text of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogueButton {
    /// The talk goes on with another page.
    Next,
    /// The talk is over (or waits for the text the page asks for).
    Done,
    /// Somebody else is asked something meanwhile; the button calls that off.
    Cancel,
}

/// What a page asks of the client besides showing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogueEffect {
    /// The quest the server knows by `index` gets a letter the player can click (`[QUESTBUTTON]`).
    QuestLetterShown { index: u32, name: String },
    /// The letter of that quest goes away (`[QUESTBUTTON_CLOSE]`).
    QuestLetterHidden { index: u32 },
    /// The player is to choose an item of the inventory (`[SELECT_ITEM]`).
    ItemChoiceAsked,
}

/// How the player answers a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogueAnswer {
    /// A click on the button under the text, or the Enter key.
    Button,
    /// A click on this entry of the choice, counted from zero.
    Choice(usize),
    /// The window was closed (the Escape key, the close button).
    Close,
}

/// What the server is told about an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogueReply {
    /// `CG_SCRIPT_ANSWER` with this number.
    ScriptAnswer(u8),
    /// `CG_QUEST_INPUT_STRING` with this text.
    Text(String),
}

/// A page of a quest's talk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DialoguePage {
    /// How the server wants the page shown (`hyunasf_client::quest_script::skin`).
    pub skin: u8,
    pub lines: Vec<DialogueLine>,
    pub button: Option<DialogueButton>,
    /// The entries of the choice the page offers, in their order.
    pub choices: Vec<String>,
    /// The page asks for a text.
    pub asks_text: bool,
    /// The size the page wants its window to have (`[WINDOW_SIZE]`), in pixels of the old client.
    pub window_size: Option<(u32, u32)>,
    pub effects: Vec<DialogueEffect>,
    /// The names of the commands of the page this client does not act on (pictures, camera moves, fades...), each
    /// once, in the order they came.
    pub ignored_commands: Vec<String>,
}

/// The page while it is being read.
struct PageWriter<'names> {
    page: DialoguePage,
    names: &'names dyn DialogueNames,
    line_length: usize,
    /// The line that is being written: its letters, how many they are, its color.
    text: String,
    letter_count: usize,
    line_color: [u8; 3],
    is_line_centered: bool,
    /// The color letters are written in from now on (`[COLOR]`, `[COLOR256]`).
    pen_color: [u8; 3],
    /// Every line from now on is centered (`[TEXT_HORIZONTAL_ALIGN_CENTER]`).
    is_centering: bool,
}

/// A color channel a tag gives as a share of one (`[COLOR r;1.0]`).
fn channel_of_share(share: &str) -> u8 {
    (share.trim().parse::<f32>().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8
}

impl PageWriter<'_> {
    /// Ends the line that is being written and begins the next one (`__InsertLine`).
    fn end_line(&mut self) {
        let text = std::mem::take(&mut self.text);
        self.page.lines.push(DialogueLine { text, color: self.line_color, is_centered: self.is_line_centered });
        (self.letter_count, self.line_color, self.is_line_centered) = (0, PLAIN_LINE_COLOR, self.is_centering);
    }

    /// Writes `text` onto the line in `color`; a line that is full ends.
    fn write(&mut self, text: &str, color: [u8; 3]) {
        self.text.push_str(text);
        self.line_color = color;
        self.letter_count += text.chars().count();
        if self.letter_count >= self.line_length {
            self.end_line();
        }
    }

    fn ignore(&mut self, command: &ScriptCommand) {
        if !self.page.ignored_commands.contains(&command.name) {
            self.page.ignored_commands.push(command.name.clone());
        }
    }

    fn act_on(&mut self, command: &ScriptCommand) {
        let number = |name: &str| u32::try_from(command.integer(name)).unwrap_or_default();
        match (command.name.as_str(), command.is_end) {
            ("ENTER", _) => self.end_line(),
            ("COLOR", false) => self.pen_color = ["r", "g", "b"].map(|channel| channel_of_share(command.argument(channel))),
            ("COLOR256", false) => self.pen_color = ["r", "g", "b"].map(|channel| command.integer(channel).clamp(0, 255) as u8),
            ("COLOR" | "COLOR256", true) => self.pen_color = PLAIN_LINE_COLOR,
            // The old client writes a page letter by letter and these pace it; here the page is shown whole.
            ("DELAY" | "SLEEP" | "WAIT", _) => {}
            ("NEXT", _) => self.page.button = Some(DialogueButton::Next),
            ("DONE", _) => self.page.button = Some(DialogueButton::Done),
            ("CONFIRM_WAIT", _) => self.page.button = Some(DialogueButton::Cancel),
            ("CLEAR" | "CLEAR_TEXT", _) => {
                self.page.lines.clear();
                self.text.clear();
                (self.letter_count, self.line_color, self.is_line_centered) = (0, PLAIN_LINE_COLOR, self.is_centering);
            }
            ("QUESTION", _) if !command.arguments.is_empty() => self.page.choices = command.arguments.iter().map(|(_, entry)| entry.clone()).collect(),
            ("INPUT", _) => {
                self.end_line();
                (self.page.asks_text, self.page.button) = (true, Some(DialogueButton::Done));
            }
            ("ITEM", _) => {
                if let Some(name) = self.names.item_name(number("value")) {
                    self.write(&name, ITEM_NAME_COLOR);
                }
            }
            ("MOB", _) => {
                if let Some(name) = self.names.monster_name(number("value")) {
                    self.write(&name, self.line_color);
                }
            }
            ("TEXT_HORIZONTAL_ALIGN_CENTER", _) => (self.is_centering, self.is_line_centered) = (true, true),
            ("WINDOW_SIZE", _) => self.page.window_size = Some((number("width"), number("height"))),
            // The picture is not shown yet; what is written under it is (`OnInsertImage`).
            ("INSERT_IMAGE", _) => {
                self.ignore(command);
                let title = command.argument("title");
                if !title.is_empty() {
                    if !self.text.is_empty() {
                        self.end_line();
                    }
                    self.page.lines.push(DialogueLine { text: title.to_owned(), color: PLAIN_LINE_COLOR, is_centered: true });
                }
            }
            ("QUESTBUTTON", _) => self.page.effects.push(DialogueEffect::QuestLetterShown { index: number("idx"), name: command.argument("name").to_owned() }),
            ("QUESTBUTTON_CLOSE", _) => self.page.effects.push(DialogueEffect::QuestLetterHidden { index: number("idx") }),
            ("SELECT_ITEM", _) => self.page.effects.push(DialogueEffect::ItemChoiceAsked),
            _ => self.ignore(command),
        }
    }
}

impl DialoguePage {
    /// Reads the page the server sent with `skin` from its `pieces`.
    pub fn read(skin: u8, pieces: &[ScriptPiece], names: &dyn DialogueNames) -> Self {
        let line_length = if skin == skin::SCROLL { SCROLL_LINE_LENGTH } else { LINE_LENGTH };
        let mut writer = PageWriter { page: Self { skin, ..Self::default() }, names, line_length, text: String::new(), letter_count: 0, line_color: PLAIN_LINE_COLOR, is_line_centered: false, pen_color: PLAIN_LINE_COLOR, is_centering: false };
        for piece in pieces {
            match piece {
                // Letter by letter: a line ends with the letter that fills it.
                ScriptPiece::Letters(letters) => {
                    let mut buffer = [0u8; 4];
                    for letter in letters.chars() {
                        writer.write(letter.encode_utf8(&mut buffer), writer.pen_color);
                    }
                }
                ScriptPiece::Command(command) => writer.act_on(command),
            }
        }
        // What stands on the line that never ended is shown, too.
        if !writer.text.is_empty() {
            writer.end_line();
        }
        writer.page
    }

    /// Whether the page is something to show: it has a skin with a window, and something to read or to answer.
    pub fn opens_window(&self) -> bool {
        self.skin != skin::NO_WINDOW && (!self.lines.is_empty() || self.button.is_some() || !self.choices.is_empty() || self.asks_text)
    }

    /// What the server is told when the player answers the page with `answer`, having typed `typed_text` (only
    /// asked of a page that asks for a text). The window closes with every answer (`uiquest.py`: the button's
    /// events, `ClickAnswerEvent`, `OnPressEscapeKey`, `ClearDestroy`).
    pub fn replies_to(&self, answer: DialogueAnswer, typed_text: &str) -> Vec<DialogueReply> {
        // Closing the window presses its button; without a button it takes the last entry of the choice, which
        // quest writers make the one that ends the talk.
        let answer = match (answer, self.button, self.choices.len()) {
            (DialogueAnswer::Close, Some(_), _) => DialogueAnswer::Button,
            (DialogueAnswer::Close, None, choice_count @ 1..) => DialogueAnswer::Choice(choice_count - 1),
            (answer, ..) => answer,
        };
        let script_answer = match (answer, self.button) {
            (DialogueAnswer::Choice(choice), _) if choice < self.choices.len() => u8::try_from(choice).ok().filter(|choice| *choice < QUEST_NEXT_ANSWER),
            (DialogueAnswer::Button, Some(DialogueButton::Next | DialogueButton::Cancel)) => Some(QUEST_NEXT_ANSWER),
            _ => None,
        };
        // The text goes out whenever the window of a page that asked for one closes, whatever closed it.
        let text = self.asks_text.then(|| DialogueReply::Text(typed_text.chars().take(MAXIMUM_INPUT_LENGTH).collect()));
        script_answer.map(DialogueReply::ScriptAnswer).into_iter().chain(text).collect()
    }

    /// The page in one line, for runs without a window: its lines, then what it can be answered with.
    pub fn summary(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).filter(|text| !text.trim().is_empty()).collect();
        let mut parts = vec![lines.join(" / ")];
        if !self.choices.is_empty() {
            parts.push(format!("seçenekler: {}", self.choices.join(" | ")));
        }
        if self.asks_text {
            parts.push("metin istiyor".to_owned());
        }
        match self.button {
            Some(DialogueButton::Next) => parts.push("[ileri]".to_owned()),
            Some(DialogueButton::Done) => parts.push("[tamam]".to_owned()),
            Some(DialogueButton::Cancel) => parts.push("[iptal]".to_owned()),
            None => {}
        }
        parts.retain(|part| !part.is_empty());
        parts.join(" · ")
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/quest_dialogue.rs"]
mod tests;
