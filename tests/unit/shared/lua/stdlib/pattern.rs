//! Unit tests of `src/shared/lua/src/stdlib/pattern.rs`; compiled into that module as its `tests` child.

use super::*;

/// First match as (start, end, captures as text).
fn find(source: &str, pattern: &str) -> Option<(usize, usize, Vec<String>)> {
    let source = source.as_bytes();
    let pattern_bytes = pattern.as_bytes();
    let anchored = pattern_bytes.first() == Some(&b'^');
    let mut matcher = Matcher::new(source, pattern_bytes);
    for start in 0..=source.len() {
        if let Some(end) = matcher.match_at(start, usize::from(anchored)).unwrap() {
            let captures = matcher
                .captures(None)
                .unwrap()
                .iter()
                .map(|capture| match capture {
                    Capture::Range { start, end } => String::from_utf8_lossy(&source[*start..*end]).into_owned(),
                    Capture::Position(position) => position.to_string(),
                })
                .collect();
            return Some((start, end, captures));
        }
        if anchored {
            break;
        }
    }
    None
}

#[test]
fn literals_classes_and_quantifiers() {
    assert_eq!(find("hello world", "wor"), Some((6, 9, vec![])));
    assert_eq!(find("abc123def", "%d+"), Some((3, 6, vec![])));
    assert_eq!(find("  trim  ", "^%s*(.-)%s*$"), Some((0, 8, vec!["trim".into()])));
    assert_eq!(find("aaa", "a-b"), None);
    assert_eq!(find("color colour", "colou?r"), Some((0, 5, vec![])));
    assert_eq!(find("x = 10", "(%w+)%s*=%s*(%d+)"), Some((0, 6, vec!["x".into(), "10".into()])));
}

#[test]
fn sets_anchors_balance_and_frontier() {
    assert_eq!(find("a-b", "[a%-]+"), Some((0, 2, vec![])));
    assert_eq!(find("hello", "[^l]+"), Some((0, 2, vec![])));
    assert_eq!(find("f(a(b)c) d", "%b()"), Some((1, 8, vec![])));
    assert_eq!(find("THE (quick) fox", "%f[%a]%a+%f[%A]"), Some((0, 3, vec![])));
    assert_eq!(find("abc", "^b"), None);
    assert_eq!(find("abc", "c$"), Some((2, 3, vec![])));
    assert_eq!(find("hello hello", "(h%a+) %1"), Some((0, 11, vec!["hello".into()])));
    assert_eq!(find("abc", "()b()"), Some((1, 2, vec!["1".into(), "2".into()])));
}

#[test]
fn malformed_patterns_are_errors() {
    let mut matcher = Matcher::new(b"abc", b"[a");
    assert!(matcher.match_at(0, 0).is_err());
    let mut matcher = Matcher::new(b"abc", b"%");
    assert!(matcher.match_at(0, 0).is_err());
}
