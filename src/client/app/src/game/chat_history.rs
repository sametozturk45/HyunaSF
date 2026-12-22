//! The lines the player sent in the chat, for the arrow keys of the chat input (pure): the up arrow brings back the
//! line sent before the one shown, the down arrow the one after it, and past the newest the line being typed returns.
//!
//! The history lives only as long as the player stays in one place: a warp and a new session start it empty
//! (user decision, 2026-12-18). The old client's chat line (`uichat.py`, `lastSentenceStack`) keeps a similar list
//! of about 32 lines; the limit below, not repeating a line and bringing back the half typed one are this client's own.

/// How many sent lines are kept; the oldest is forgotten first.
pub const MAXIMUM_REMEMBERED_LINES: usize = 50;

/// The sent lines and where the arrow keys are among them.
#[derive(Debug, Default)]
pub struct ChatHistory {
    /// Oldest first.
    sent_lines: Vec<String>,
    /// While browsing: the index of the shown line in `sent_lines` and the line that was being typed before.
    browsing: Option<(usize, String)>,
}

impl ChatHistory {
    /// Remembers a line that was sent and stops browsing. Blank lines are not remembered, and a line that repeats
    /// the newest one is kept once (pressing up should not show the same line twice in a row).
    pub fn remember(&mut self, line: &str) {
        self.browsing = None;
        if line.trim().is_empty() || self.sent_lines.last().is_some_and(|newest| newest == line) {
            return;
        }
        self.sent_lines.push(line.to_string());
        if self.sent_lines.len() > MAXIMUM_REMEMBERED_LINES {
            self.sent_lines.remove(0);
        }
    }

    /// The line to show after the up arrow, while `typed` is in the input; `None` when there is nothing older.
    pub fn older(&mut self, typed: &str) -> Option<String> {
        let index = match &self.browsing {
            None => self.sent_lines.len().checked_sub(1)?,
            Some((index, _)) => index.checked_sub(1)?,
        };
        let draft = self.browsing.take().map_or_else(|| typed.to_string(), |(_, draft)| draft);
        self.browsing = Some((index, draft));
        Some(self.sent_lines[index].clone())
    }

    /// The line to show after the down arrow: the next newer one, or past the newest the line typed before
    /// browsing began; `None` when not browsing.
    pub fn newer(&mut self) -> Option<String> {
        let (index, draft) = self.browsing.take()?;
        if index + 1 < self.sent_lines.len() {
            self.browsing = Some((index + 1, draft));
            Some(self.sent_lines[index + 1].clone())
        } else {
            Some(draft)
        }
    }

    /// The chat input closed without sending: the next up arrow starts from the newest line again.
    pub fn stop_browsing(&mut self) {
        self.browsing = None;
    }

    /// Forgets every line (a warp, a new session).
    pub fn clear(&mut self) {
        self.sent_lines.clear();
        self.browsing = None;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/chat_history.rs"]
mod tests;
