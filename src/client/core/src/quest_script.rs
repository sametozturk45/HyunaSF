//! What a quest says to the played character (`GC_SCRIPT`): the page of a talk, written as text with `[TAG ...]`
//! markup between the letters.
//!
//! The packet is a small head (how the client shows the page: [`QuestScript::skin`]) and the page's text
//! (`CPythonNetworkStream::RecvScriptPacket`; the server writes it in `quest::runtime`). The text is in the
//! encoding of the server's locale files, so it is kept as bytes here; whoever shows it decodes it.
//!
//! [`parse_script`] splits a decoded page into what stands in it, in order: runs of letters and the commands of
//! the tags (the old client's `script::Group::Create`). A tag is `[NAME]` or `[NAME argument;value|argument;value]`;
//! a name that starts with `/` ends what the tag of that name began (`[DELAY value;30]...[/DELAY]`). What the
//! commands mean is not decided here.

use bytes::Buf;
use hyunasf_protocol::generated::common_packets::Script;
use hyunasf_protocol::wire::{WireCodec, WireError};
use thiserror::Error;

/// How the client shows a page (`QUEST_SKIN_*`; the numbers the quest library names `NOWINDOW`, `NORMAL`...).
pub mod skin {
    /// Nothing is shown: the page only carries commands (a quest letter, a map signal).
    pub const NO_WINDOW: u8 = 0;
    pub const NORMAL: u8 = 1;
    pub const CINEMATIC: u8 = 2;
    pub const SCROLL: u8 = 3;
}

/// One `GC_SCRIPT`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestScript {
    /// How the page is shown ([`skin`]).
    pub skin: u8,
    /// The page, in the encoding of the server's locale files.
    pub text: Vec<u8>,
}

impl QuestScript {
    /// Reads a whole packet, head included. The text ends at the length the head announces or where the packet
    /// ends, whichever is first.
    pub fn decode(mut input: &[u8]) -> Result<Self, WireError> {
        let head = Script::decode(&mut input)?;
        let text = &input[..usize::from(head.src_size).min(input.remaining())];
        // A NUL byte ends the text for the old client, which reads it as a C string.
        let text = text.split(|byte| *byte == 0).next().unwrap_or_default();
        Ok(Self { skin: head.skin, text: text.to_vec() })
    }
}

/// The most characters between the brackets of a tag, of an argument's name and of an argument's value (the
/// old client's buffers). A page that goes beyond one of them is refused as a whole.
const MAXIMUM_TAG_LENGTH: usize = 1024;
const MAXIMUM_ARGUMENT_NAME_LENGTH: usize = 32;
const MAXIMUM_ARGUMENT_VALUE_LENGTH: usize = 64;

/// Why a page cannot be read. The old client shows nothing of such a page.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptSyntaxError {
    #[error("a tag is not closed: [{0}")]
    UnclosedTag(String),
    #[error("a tag is longer than {MAXIMUM_TAG_LENGTH} characters")]
    TagTooLong,
    #[error("the tag {0} has an argument without a name")]
    MissingArgumentName(String),
    #[error("the tag {0} has an argument name longer than {MAXIMUM_ARGUMENT_NAME_LENGTH} characters")]
    ArgumentNameTooLong(String),
    #[error("the tag {0} has an argument value longer than {MAXIMUM_ARGUMENT_VALUE_LENGTH} characters")]
    ArgumentValueTooLong(String),
}

/// The command of one tag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScriptCommand {
    /// The tag's name without the `/` of an ending tag.
    pub name: String,
    /// The tag ends what the tag of the same name began (`[/DELAY]`).
    pub is_end: bool,
    /// The arguments in the order they are written: name and value.
    pub arguments: Vec<(String, String)>,
}

impl ScriptCommand {
    /// The value of the first argument called `name`; empty when the tag has none (`GetArgument`).
    pub fn argument(&self, name: &str) -> &str {
        self.arguments.iter().find(|(argument_name, _)| argument_name == name).map(|(_, value)| value.as_str()).unwrap_or_default()
    }

    /// The argument `name` as a whole number the way C's `atoi` reads it: leading blanks, a sign, then digits up
    /// to the first other character; zero when there are none.
    pub fn integer(&self, name: &str) -> i32 {
        let text = self.argument(name).trim_start();
        let (is_negative, digits) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let magnitude = digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |number, digit| (number * 10 + i64::from(digit - b'0')).min(i64::from(u32::MAX)));
        (if is_negative { -magnitude } else { magnitude }).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }
}

/// One thing that stands in a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptPiece {
    /// Letters that follow each other without a tag between them.
    Letters(String),
    Command(ScriptCommand),
}

/// Splits a page into its letters and commands, in order. Line breaks of the text itself mean nothing (a line of
/// the page ends with `[ENTER]`).
pub fn parse_script(text: &str) -> Result<Vec<ScriptPiece>, ScriptSyntaxError> {
    let mut pieces: Vec<ScriptPiece> = Vec::new();
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        let after = &rest[character.len_utf8()..];
        match character {
            '[' => {
                let Some(length) = after.find(']') else { return Err(ScriptSyntaxError::UnclosedTag(after.to_owned())) };
                pieces.push(ScriptPiece::Command(parse_tag(&after[..length])?));
                rest = &after[length + 1..];
                continue;
            }
            '\r' | '\n' => {}
            letter => match pieces.last_mut() {
                Some(ScriptPiece::Letters(letters)) => letters.push(letter),
                _ => pieces.push(ScriptPiece::Letters(letter.to_string())),
            },
        }
        rest = after;
    }
    Ok(pieces)
}

/// The command of the tag with `content` between its brackets: the name is what stands before the first blank,
/// the arguments are the rest.
fn parse_tag(content: &str) -> Result<ScriptCommand, ScriptSyntaxError> {
    if content.chars().count() >= MAXIMUM_TAG_LENGTH {
        return Err(ScriptSyntaxError::TagTooLong);
    }
    let content = content.trim();
    let (written_name, arguments) = match content.split_once(' ') {
        Some((name, arguments)) => (name, arguments.trim_start()),
        None => (content, ""),
    };
    let (name, is_end) = match written_name.strip_prefix('/') {
        Some(name) => (name, true),
        None => (written_name, false),
    };
    Ok(ScriptCommand { name: name.to_owned(), is_end, arguments: parse_arguments(name, arguments)? })
}

/// The arguments of a tag: `name;value` pairs separated by `|` (the old client's `Group::GetArg`). Blanks before
/// a name and at the end of a name or a value are dropped. The last pair counts only when it has both a name and
/// a value; a pair before a `|` may have an empty value.
fn parse_arguments(tag_name: &str, written: &str) -> Result<Vec<(String, String)>, ScriptSyntaxError> {
    let mut arguments = Vec::new();
    let (mut name, mut value, mut is_value) = (String::new(), String::new(), false);
    let mut finish = |name: &mut String, value: &mut String| arguments.push((std::mem::take(name).trim_end().to_owned(), std::mem::take(value).trim_end().to_owned()));
    for character in written.chars() {
        match character {
            '|' => {
                if name.is_empty() {
                    return Err(ScriptSyntaxError::MissingArgumentName(tag_name.to_owned()));
                }
                finish(&mut name, &mut value);
                is_value = false;
            }
            ';' => is_value = true,
            blank if !is_value && name.is_empty() && blank.is_whitespace() => {}
            '\r' | '\n' => {}
            letter if is_value => {
                if value.chars().count() >= MAXIMUM_ARGUMENT_VALUE_LENGTH {
                    return Err(ScriptSyntaxError::ArgumentValueTooLong(tag_name.to_owned()));
                }
                value.push(letter);
            }
            letter => {
                if name.chars().count() >= MAXIMUM_ARGUMENT_NAME_LENGTH {
                    return Err(ScriptSyntaxError::ArgumentNameTooLong(tag_name.to_owned()));
                }
                name.push(letter);
            }
        }
    }
    if !name.is_empty() && !value.is_empty() {
        finish(&mut name, &mut value);
    }
    Ok(arguments)
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/core/quest_script.rs"]
mod tests;
