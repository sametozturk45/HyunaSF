//! Minimal glob matching for filtering pack paths: `*` matches any run of characters (including `/`), `?` matches one
//! character, everything else matches itself. Matching is ASCII case insensitive because pack paths are.

/// True when the whole of `text` matches `pattern`.
pub fn glob_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().map(|character| character.to_ascii_lowercase()).collect();
    let text: Vec<char> = text.chars().map(|character| character.to_ascii_lowercase()).collect();
    let (mut pattern_position, mut text_position) = (0, 0);
    // Where to resume when a mismatch follows a `*`: (pattern position after the star, text position it consumed up to).
    let mut resume: Option<(usize, usize)> = None;
    while text_position < text.len() {
        match pattern.get(pattern_position) {
            Some('*') => {
                resume = Some((pattern_position + 1, text_position));
                pattern_position += 1;
            }
            Some(&expected) if expected == '?' || expected == text[text_position] => {
                pattern_position += 1;
                text_position += 1;
            }
            _ => match resume {
                Some((after_star, consumed)) => {
                    resume = Some((after_star, consumed + 1));
                    pattern_position = after_star;
                    text_position = consumed + 1;
                }
                None => return false,
            },
        }
    }
    pattern[pattern_position..].iter().all(|character| *character == '*')
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/glob_pattern.rs"]
mod tests;
