//! Login name handling shared by the db and game services.

/// `LOGIN_MAX_LEN`: login names are truncated to this many bytes.
const LOGIN_MAX_LENGTH: usize = 30;

/// Normalises a login like the original `trim_and_lower`: leading whitespace is skipped, the
/// text is lower-cased (ASCII only) and cut to `LOGIN_MAX_LENGTH` bytes, trailing whitespace
/// is removed.
pub fn normalize_login(raw: &str) -> String {
    let mut lowered = raw.trim_start_matches(|character: char| character.is_ascii_whitespace()).to_ascii_lowercase();
    // Cut at the byte limit without splitting a multi-byte character.
    let mut cut = lowered.len().min(LOGIN_MAX_LENGTH);
    while !lowered.is_char_boundary(cut) {
        cut -= 1;
    }
    lowered.truncate(cut);
    lowered.trim_end_matches(|character: char| character.is_ascii_whitespace()).to_string()
}

/// Original `FN_IS_VALID_LOGIN_STRING`: at least two characters, letters and digits only.
pub fn is_valid_login(login: &str) -> bool {
    login.len() >= 2 && login.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/common/login.rs"]
mod tests;
