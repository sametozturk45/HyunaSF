//! Unit tests of `src/client/app/src/game/chat_history.rs`; compiled into that module as its `tests` child.

use super::*;

fn history_of(lines: &[&str]) -> ChatHistory {
    let mut history = ChatHistory::default();
    for line in lines {
        history.remember(line);
    }
    history
}

#[test]
fn each_up_arrow_goes_one_sent_line_further_back_and_stops_at_the_oldest() {
    let mut history = history_of(&["first", "second", "third"]);
    assert_eq!(history.older(""), Some("third".to_string()));
    assert_eq!(history.older("third"), Some("second".to_string()));
    assert_eq!(history.older("second"), Some("first".to_string()));
    assert_eq!(history.older("first"), None);
}

#[test]
fn the_down_arrow_comes_forward_and_past_the_newest_gives_back_the_typed_line() {
    let mut history = history_of(&["first", "second"]);
    assert_eq!(history.older("half typed"), Some("second".to_string()));
    assert_eq!(history.older("second"), Some("first".to_string()));
    assert_eq!(history.newer(), Some("second".to_string()));
    assert_eq!(history.newer(), Some("half typed".to_string()));
    assert_eq!(history.newer(), None);
}

#[test]
fn nothing_comes_back_before_anything_was_sent() {
    let mut history = ChatHistory::default();
    assert_eq!(history.older("typed"), None);
    assert_eq!(history.newer(), None);
}

#[test]
fn sending_starts_the_next_browse_from_the_newest_line() {
    let mut history = history_of(&["first", "second"]);
    history.older("");
    history.older("second");
    history.remember("third");
    assert_eq!(history.older(""), Some("third".to_string()));
}

#[test]
fn closing_the_input_starts_the_next_browse_from_the_newest_line() {
    let mut history = history_of(&["first", "second"]);
    history.older("");
    history.older("second");
    history.stop_browsing();
    assert_eq!(history.older(""), Some("second".to_string()));
}

#[test]
fn blank_lines_and_a_repeat_of_the_newest_line_are_not_remembered_twice() {
    let mut history = history_of(&["hello", "  ", "", "hello", "bye", "hello"]);
    assert_eq!(history.older(""), Some("hello".to_string()));
    assert_eq!(history.older("hello"), Some("bye".to_string()));
    assert_eq!(history.older("bye"), Some("hello".to_string()));
    assert_eq!(history.older("hello"), None);
}

#[test]
fn only_the_newest_lines_are_kept() {
    let lines: Vec<String> = (0..MAXIMUM_REMEMBERED_LINES + 5).map(|number| format!("line {number}")).collect();
    let mut history = ChatHistory::default();
    for line in &lines {
        history.remember(line);
    }
    let mut oldest = None;
    while let Some(line) = history.older("") {
        oldest = Some(line);
    }
    assert_eq!(oldest, Some("line 5".to_string()));
}

#[test]
fn clearing_forgets_every_line() {
    let mut history = history_of(&["first", "second"]);
    history.older("");
    history.clear();
    assert_eq!(history.older(""), None);
    assert_eq!(history.newer(), None);
}
