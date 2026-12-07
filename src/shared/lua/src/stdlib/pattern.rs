//! Lua patterns (a port of the matcher of the reference `lstrlib.c`): classes, sets, quantifiers, captures, `%b`, `%f`.

const MAX_CAPTURES: usize = 32;
/// Recursion limit of the matcher (the reference uses 200 C levels).
const MAX_MATCH_DEPTH: usize = 200;
const ESCAPE: u8 = b'%';

/// A capture: a text range, or (for `()`) the position it stands at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    Range { start: usize, end: usize },
    Position(usize),
}

enum CaptureState {
    Open,
    Position,
    Closed(usize),
}

pub struct Matcher<'a> {
    source: &'a [u8],
    pattern: &'a [u8],
    captures: Vec<(usize, CaptureState)>,
    depth: usize,
}

type MatchResult = Result<Option<usize>, String>;

impl<'a> Matcher<'a> {
    pub fn new(source: &'a [u8], pattern: &'a [u8]) -> Self {
        Matcher { source, pattern, captures: Vec::new(), depth: 0 }
    }

    /// Tries to match the pattern starting at `start`; returns the end of the match.
    pub fn match_at(&mut self, start: usize, pattern_start: usize) -> MatchResult {
        self.captures.clear();
        self.depth = 0;
        self.do_match(start, pattern_start)
    }

    /// The captures of the last match; the whole match if the pattern has none and `whole` is given.
    pub fn captures(&self, whole: Option<(usize, usize)>) -> Result<Vec<Capture>, String> {
        if self.captures.is_empty() {
            return Ok(whole.map(|(start, end)| vec![Capture::Range { start, end }]).unwrap_or_default());
        }
        self.captures
            .iter()
            .map(|(start, state)| match state {
                CaptureState::Closed(length) => Ok(Capture::Range { start: *start, end: start + length }),
                CaptureState::Position => Ok(Capture::Position(*start)),
                CaptureState::Open => Err("unfinished capture".to_string()),
            })
            .collect()
    }

    pub fn capture_count(&self) -> usize {
        self.captures.len()
    }

    fn class_end(&self, mut position: usize) -> Result<usize, String> {
        let Some(&first) = self.pattern.get(position) else { return Err("malformed pattern (ends with '%')".into()) };
        position += 1;
        if first == ESCAPE {
            if position >= self.pattern.len() {
                return Err("malformed pattern (ends with '%')".into());
            }
            return Ok(position + 1);
        }
        if first == b'[' {
            if self.pattern.get(position) == Some(&b'^') {
                position += 1;
            }
            // Look for the `]`; the first character is part of the set even if it is a `]`.
            loop {
                if position >= self.pattern.len() {
                    return Err("malformed pattern (missing ']')".into());
                }
                let current = self.pattern[position];
                position += 1;
                if current == ESCAPE {
                    position += 1;
                }
                if self.pattern.get(position) == Some(&b']') {
                    return Ok(position + 1);
                }
                if position >= self.pattern.len() {
                    return Err("malformed pattern (missing ']')".into());
                }
            }
        }
        Ok(position)
    }

    fn single_match(&self, source_position: usize, pattern_position: usize, class_end: usize) -> bool {
        let Some(&character) = self.source.get(source_position) else { return false };
        match self.pattern[pattern_position] {
            b'.' => true,
            ESCAPE => class_matches(character, self.pattern[pattern_position + 1]),
            b'[' => self.set_matches(character, pattern_position, class_end - 1),
            literal => literal == character,
        }
    }

    /// `set_start` is at the `[`, `set_end` at the closing `]`.
    fn set_matches(&self, character: u8, set_start: usize, set_end: usize) -> bool {
        let mut position = set_start + 1;
        let negated = self.pattern[position] == b'^';
        if negated {
            position += 1;
        }
        while position < set_end {
            let current = self.pattern[position];
            if current == ESCAPE {
                position += 1;
                if class_matches(character, self.pattern[position]) {
                    return !negated;
                }
            } else if self.pattern.get(position + 1) == Some(&b'-') && position + 2 < set_end {
                if current <= character && character <= self.pattern[position + 2] {
                    return !negated;
                }
                position += 2;
            } else if current == character {
                return !negated;
            }
            position += 1;
        }
        negated
    }

    fn do_match(&mut self, mut source_position: usize, mut pattern_position: usize) -> MatchResult {
        self.depth += 1;
        if self.depth > MAX_MATCH_DEPTH {
            return Err("pattern too complex".into());
        }
        let result = loop {
            if pattern_position >= self.pattern.len() {
                break Ok(Some(source_position));
            }
            match self.pattern[pattern_position] {
                b'(' => {
                    break if self.pattern.get(pattern_position + 1) == Some(&b')') {
                        self.start_capture(source_position, pattern_position + 2, CaptureState::Position)
                    } else {
                        self.start_capture(source_position, pattern_position + 1, CaptureState::Open)
                    };
                }
                b')' => break self.end_capture(source_position, pattern_position + 1),
                b'$' if pattern_position + 1 == self.pattern.len() => {
                    break Ok((source_position == self.source.len()).then_some(source_position));
                }
                ESCAPE => match self.pattern.get(pattern_position + 1) {
                    Some(b'b') => match self.match_balance(source_position, pattern_position + 2)? {
                        Some(end) => {
                            source_position = end;
                            pattern_position += 4;
                            continue;
                        }
                        None => break Ok(None),
                    },
                    Some(b'f') => {
                        pattern_position += 2;
                        if self.pattern.get(pattern_position) != Some(&b'[') {
                            break Err("missing '[' after '%f' in pattern".into());
                        }
                        let class_end = self.class_end(pattern_position)?;
                        let previous = if source_position == 0 { 0 } else { self.source[source_position - 1] };
                        let current = self.source.get(source_position).copied().unwrap_or(0);
                        if !self.set_matches(previous, pattern_position, class_end - 1) && self.set_matches(current, pattern_position, class_end - 1) {
                            pattern_position = class_end;
                            continue;
                        }
                        break Ok(None);
                    }
                    Some(digit @ b'0'..=b'9') => match self.match_back_reference(source_position, *digit)? {
                        Some(end) => {
                            source_position = end;
                            pattern_position += 2;
                            continue;
                        }
                        None => break Ok(None),
                    },
                    _ => {}
                },
                _ => {}
            }
            // A single character class, possibly with a quantifier.
            let class_end = self.class_end(pattern_position)?;
            let quantifier = self.pattern.get(class_end).copied();
            match quantifier {
                Some(b'?') => {
                    if self.single_match(source_position, pattern_position, class_end)
                        && let Some(end) = self.do_match(source_position + 1, class_end + 1)? {
                            break Ok(Some(end));
                        }
                    pattern_position = class_end + 1;
                }
                Some(b'+') => {
                    break if self.single_match(source_position, pattern_position, class_end) { self.max_expand(source_position + 1, pattern_position, class_end) } else { Ok(None) };
                }
                Some(b'*') => break self.max_expand(source_position, pattern_position, class_end),
                Some(b'-') => break self.min_expand(source_position, pattern_position, class_end),
                _ => {
                    if !self.single_match(source_position, pattern_position, class_end) {
                        break Ok(None);
                    }
                    source_position += 1;
                    pattern_position = class_end;
                }
            }
        };
        self.depth -= 1;
        result
    }

    fn max_expand(&mut self, source_position: usize, pattern_position: usize, class_end: usize) -> MatchResult {
        let mut count = 0;
        while self.single_match(source_position + count, pattern_position, class_end) {
            count += 1;
        }
        // Take as many as possible, give back one at a time.
        loop {
            if let Some(end) = self.do_match(source_position + count, class_end + 1)? {
                return Ok(Some(end));
            }
            if count == 0 {
                return Ok(None);
            }
            count -= 1;
        }
    }

    fn min_expand(&mut self, mut source_position: usize, pattern_position: usize, class_end: usize) -> MatchResult {
        loop {
            if let Some(end) = self.do_match(source_position, class_end + 1)? {
                return Ok(Some(end));
            }
            if self.single_match(source_position, pattern_position, class_end) {
                source_position += 1;
            } else {
                return Ok(None);
            }
        }
    }

    fn start_capture(&mut self, source_position: usize, pattern_position: usize, state: CaptureState) -> MatchResult {
        if self.captures.len() >= MAX_CAPTURES {
            return Err("too many captures".into());
        }
        self.captures.push((source_position, state));
        let result = self.do_match(source_position, pattern_position)?;
        if result.is_none() {
            self.captures.pop();
        }
        Ok(result)
    }

    fn end_capture(&mut self, source_position: usize, pattern_position: usize) -> MatchResult {
        let Some(index) = self.captures.iter().rposition(|(_, state)| matches!(state, CaptureState::Open)) else { return Err("invalid pattern capture".into()) };
        let start = self.captures[index].0;
        self.captures[index].1 = CaptureState::Closed(source_position - start);
        let result = self.do_match(source_position, pattern_position)?;
        if result.is_none() {
            self.captures[index].1 = CaptureState::Open;
        }
        Ok(result)
    }

    fn match_balance(&self, source_position: usize, pattern_position: usize) -> MatchResult {
        let (Some(&open), Some(&close)) = (self.pattern.get(pattern_position), self.pattern.get(pattern_position + 1)) else { return Err("unbalanced pattern".into()) };
        if self.source.get(source_position) != Some(&open) {
            return Ok(None);
        }
        let mut depth = 1;
        let mut position = source_position + 1;
        while let Some(&character) = self.source.get(position) {
            if character == close {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(position + 1));
                }
            } else if character == open {
                depth += 1;
            }
            position += 1;
        }
        Ok(None)
    }

    fn match_back_reference(&self, source_position: usize, digit: u8) -> MatchResult {
        let index = usize::from(digit - b'1');
        let Some((start, CaptureState::Closed(length))) = self.captures.get(index) else { return Err("invalid capture index".into()) };
        let captured = &self.source[*start..start + length];
        if self.source.len() - source_position >= *length && &self.source[source_position..source_position + length] == captured {
            Ok(Some(source_position + length))
        } else {
            Ok(None)
        }
    }
}

/// `%a`, `%d`...; an upper case class is the complement; any other character stands for itself.
fn class_matches(character: u8, class: u8) -> bool {
    let matches = match class.to_ascii_lowercase() {
        b'a' => character.is_ascii_alphabetic(),
        b'c' => character.is_ascii_control(),
        b'd' => character.is_ascii_digit(),
        b'l' => character.is_ascii_lowercase(),
        b'p' => character.is_ascii_punctuation(),
        b's' => matches!(character, b' ' | b'\t' | b'\n' | b'\r' | 11 | 12),
        b'u' => character.is_ascii_uppercase(),
        b'w' => character.is_ascii_alphanumeric(),
        b'x' => character.is_ascii_hexdigit(),
        b'z' => character == 0,
        _ => return class == character,
    };
    if class.is_ascii_uppercase() { !matches } else { matches }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/pattern.rs"]
mod tests;
