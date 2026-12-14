//! The `define` pre-processor of the quest sources: a port of `quest/pre_qc.py` (the step that runs before `qc`).
//!
//! A quest file may start with definitions before its `quest` line:
//! ```text
//! define alchemist 20001
//! define group vnums [11, 12, 13]
//! quest dragon_soul_shop begin ...
//! ```
//! The definitions are removed and every later occurrence of a defined name is replaced: a plain definition by its value,
//! a group by a Lua table (`{11,12,13}`). Like the original:
//! * only whole tokens are replaced; a token ends at one of [`TOKEN_SEPARATORS`] (so `x.alchemist` is replaced, but
//!   `alchemist_2` and `alchemist:` are not);
//! * text between double quotes on the same line is left alone (single quotes are not recognised);
//! * comments are not skipped, but the lexer drops them anyway;
//! * names are replaced in definition order, so a value that is itself a later defined name is replaced again.
//!
//! Files without definitions are compiled byte for byte as they are. Files with definitions get the original's
//! newline translation (Python text mode: `\r\n` and `\r` become `\n`).
//!
//! Deviation: the original crashes (or writes a Python list) when a definition's value is an earlier defined name; here
//! the earlier definition's replacement text is used.

use std::fmt;

/// Characters that end a token for the replacement (`TOKEN_LIST` of `pre_qc.py`).
pub const TOKEN_SEPARATORS: &[u8] = b"\t, =[]{}-<>~!.()+*/\n\r";

/// Characters that separate the words of a `define` line.
const DEFINITION_SEPARATORS: &[u8] = b"\t, =[]\r\n";

/// A definition error, with the 1-based line of the source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreprocessError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for PreprocessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.line, self.message)
    }
}

/// One `define` with the text that replaces its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub name: Vec<u8>,
    pub replacement: Vec<u8>,
}

/// The result of pre-processing one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreprocessedSource {
    /// What the compiler reads.
    pub source: Vec<u8>,
    /// The definitions found, in order (empty when the file is used unchanged).
    pub definitions: Vec<Definition>,
    /// Lines the original reports as `Invalid syntax` and ignores (1-based).
    pub ignored_definition_lines: Vec<usize>,
}

/// Pre-processes one quest source file.
pub fn preprocess(source: &[u8]) -> Result<PreprocessedSource, PreprocessError> {
    let lines = split_lines(source);
    let (quest_line_index, definitions, ignored_definition_lines) = read_definitions(&lines)?;
    if definitions.is_empty() {
        return Ok(PreprocessedSource { source: source.to_vec(), definitions, ignored_definition_lines });
    }
    let translated = translate_newlines(source);
    let mut output = Vec::with_capacity(translated.len());
    for line in split_lines(&translated).into_iter().skip(quest_line_index) {
        replace_in_line(line, &definitions, &mut output);
    }
    Ok(PreprocessedSource { source: output, definitions, ignored_definition_lines })
}

/// Python `readlines`: lines with their line break kept.
fn split_lines(source: &[u8]) -> Vec<&[u8]> {
    source.split_inclusive(|byte| *byte == b'\n').collect()
}

/// Python's universal newline reading: `\r\n` and a lone `\r` become `\n`.
fn translate_newlines(source: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(source.len());
    let mut index = 0;
    while index < source.len() {
        match source[index] {
            b'\r' => {
                output.push(b'\n');
                if source.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
            }
            byte => output.push(byte),
        }
        index += 1;
    }
    output
}

/// Reads the definitions before the `quest` line (`MakeParameterTable`). Returns the index of the `quest` line, the
/// definitions and the ignored lines.
fn read_definitions(lines: &[&[u8]]) -> Result<(usize, Vec<Definition>, Vec<usize>), PreprocessError> {
    let mut definitions: Vec<Definition> = Vec::new();
    let mut ignored = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let line_number = index + 1;
        let without_comment = match find(line, b"--") {
            Some(comment_start) => &line[..comment_start],
            None => line,
        };
        let words = split_words(without_comment, DEFINITION_SEPARATORS);
        let Some(first) = words.first() else { continue };
        if *first == b"quest" {
            return Ok((index, definitions, ignored));
        }
        if *first != b"define" {
            continue;
        }
        let error = |message: &str| PreprocessError { line: line_number, message: message.to_string() };
        if words.get(1) == Some(&&b"group"[..]) {
            let name = words.get(2).ok_or_else(|| error("define group: ad eksik"))?;
            let values: Vec<Vec<u8>> = words[3..].iter().map(|value| resolve(value, &definitions)).collect();
            let mut replacement = b"{".to_vec();
            replacement.extend_from_slice(&values.join(&b","[..]));
            replacement.push(b'}');
            definitions.push(Definition { name: name.to_vec(), replacement });
        } else if words.len() > 5 {
            ignored.push(line_number);
        } else {
            let (Some(name), Some(value)) = (words.get(1), words.get(2)) else { return Err(error("define: ad ya da değer eksik")) };
            let replacement = resolve(value, &definitions);
            definitions.push(Definition { name: name.to_vec(), replacement });
        }
    }
    Err(PreprocessError { line: lines.len(), message: "dosyada 'quest' ile başlayan satır yok".into() })
}

/// The value itself, or the replacement of an earlier definition with that name.
fn resolve(value: &[u8], definitions: &[Definition]) -> Vec<u8> {
    definitions.iter().find(|definition| definition.name == value).map(|definition| definition.replacement.clone()).unwrap_or_else(|| value.to_vec())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// Non-empty words between separators (`my_split`).
fn split_words<'line>(line: &'line [u8], separators: &[u8]) -> Vec<&'line [u8]> {
    line.split(|byte| separators.contains(byte)).filter(|word| !word.is_empty()).collect()
}

/// Replaces defined names in one line outside double quoted text (`Replace`).
fn replace_in_line(line: &[u8], definitions: &[Definition], output: &mut Vec<u8>) {
    for (segment, quoted) in split_by_quotes(line) {
        if quoted {
            output.extend_from_slice(segment);
            continue;
        }
        let mut tokens: Vec<Vec<u8>> = split_tokens(segment).into_iter().map(<[u8]>::to_vec).collect();
        for definition in definitions {
            for token in tokens.iter_mut().filter(|token| **token == definition.name) {
                token.clone_from(&definition.replacement);
            }
        }
        for token in tokens {
            output.extend_from_slice(&token);
        }
    }
}

/// Splits a line into unquoted and double quoted parts (`split_by_quat`). The quote state starts closed on every line.
/// The original's escape check looks at the *last* character of the line instead of the next one (a bug); kept.
fn split_by_quotes(line: &[u8]) -> Vec<(&[u8], bool)> {
    let mut segments = Vec::new();
    let mut segment_start = 0;
    let mut inside_quotes = false;
    let mut index = 0;
    while index < line.len() {
        let byte = line[index];
        if byte == b'"' {
            if inside_quotes {
                segments.push((&line[segment_start..=index], true));
                segment_start = index + 1;
            } else {
                if index > segment_start {
                    segments.push((&line[segment_start..index], false));
                }
                segment_start = index;
            }
            inside_quotes = !inside_quotes;
        } else if byte == b'\\' && index + 1 < line.len() && line.last() == Some(&b'"') {
            index += 1;
        }
        index += 1;
    }
    if segment_start < line.len() {
        // An unclosed quote keeps the rest of the line as quoted text.
        segments.push((&line[segment_start..], line[segment_start] == b'"'));
    }
    segments
}

/// Splits text into separator characters and the runs between them (`my_split_with_seps` with [`TOKEN_SEPARATORS`]).
fn split_tokens(text: &[u8]) -> Vec<&[u8]> {
    let mut tokens = Vec::new();
    let mut run_start = 0;
    for (index, byte) in text.iter().enumerate() {
        if TOKEN_SEPARATORS.contains(byte) {
            if index > run_start {
                tokens.push(&text[run_start..index]);
            }
            tokens.push(&text[index..=index]);
            run_start = index + 1;
        }
    }
    if run_start < text.len() {
        tokens.push(&text[run_start..]);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preprocessed_text(source: &str) -> String {
        String::from_utf8(preprocess(source.as_bytes()).unwrap().source).unwrap()
    }

    #[test]
    fn files_without_definitions_are_unchanged() {
        let source = b"quest a begin\r\n\tstate start begin end\r\nend";
        let result = preprocess(source).unwrap();
        assert_eq!(result.source, source);
        assert!(result.definitions.is_empty());
    }

    #[test]
    fn definitions_are_removed_and_replaced() {
        let source = "define alchemist 20001\ndefine shop 13\nquest q begin\n when alchemist.chat.\"alchemist\" begin npc.open_shop(shop) alchemist_2(x.alchemist) end\nend\n";
        assert_eq!(
            preprocessed_text(source),
            "quest q begin\n when 20001.chat.\"alchemist\" begin npc.open_shop(13) alchemist_2(x.20001) end\nend\n"
        );
    }

    #[test]
    fn groups_become_tables_and_values_resolve() {
        let source = "define base 7\ndefine group items [1, base, 3]\ndefine copy = base\nquest q begin\nlocal t = items\nlocal c = copy\nend";
        assert_eq!(preprocessed_text(source), "quest q begin\nlocal t = {1,7,3}\nlocal c = 7\nend");
    }

    #[test]
    fn comments_after_definitions_are_ignored() {
        let result = preprocess(b"define x 1 -- one\ndefine a b c d e f\nquest q begin x end").unwrap();
        assert_eq!(result.definitions, vec![Definition { name: b"x".to_vec(), replacement: b"1".to_vec() }]);
        assert_eq!(result.ignored_definition_lines, vec![2]);
        assert_eq!(result.source, b"quest q begin 1 end");
    }

    #[test]
    fn newlines_are_translated_when_definitions_exist() {
        assert_eq!(preprocessed_text("define x 1\r\nquest q\r\nbegin x\rend"), "quest q\nbegin 1\nend");
    }

    #[test]
    fn a_file_without_quest_is_an_error() {
        assert!(preprocess(b"define x 1\n").is_err());
    }

    #[test]
    fn quotes_split_lines() {
        assert_eq!(split_by_quotes(b"a \"b\" c"), vec![(&b"a "[..], false), (&b"\"b\""[..], true), (&b" c"[..], false)]);
        assert_eq!(split_by_quotes(b"a \"open"), vec![(&b"a "[..], false), (&b"\"open"[..], true)]);
        assert_eq!(split_tokens(b"a.b(c)"), vec![&b"a"[..], b".", b"b", b"(", b"c", b")"]);
    }
}
