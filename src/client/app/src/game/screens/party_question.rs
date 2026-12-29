//! The two questions about parties: "do you join the party of this player?" and, for a leader, "do you take this player
//! in?" (`game.py` `RecvPartyInviteQuestion`, `__PartyRequestQuestion`).
//!
//! There is one dialog for both. A question that comes while another one is open takes its place, and the older one is
//! answered with no. The server forgets either after [`ANSWER_SECONDS`], so the dialog closes by itself then (the old
//! client leaves it open, and an answer after that does nothing).

use anyhow::Result;
use hyunasf_ui::InterfaceEvent;

use super::ThemedScreen;
use super::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use crate::game::party::ANSWER_SECONDS;
use crate::interface_host::InterfaceHost;

/// What the player is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedAboutParty {
    /// Join the party of the player `leader_vid`.
    Invitation { leader_vid: u32 },
    /// Take the player `vid` into the own party.
    WishToJoin { vid: u32 },
}

impl AskedAboutParty {
    /// What stands behind the other player's name in the question.
    fn text_key(self) -> &'static str {
        match self {
            Self::Invitation { .. } => "PARTY_DO_YOU_JOIN",
            Self::WishToJoin { .. } => "PARTY_DO_YOU_ACCEPT",
        }
    }
}

/// The player's answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyAnswer {
    pub asked: AskedAboutParty,
    pub is_accepted: bool,
}

pub struct PartyQuestion {
    dialog: DialogScreen,
    /// What is asked right now, and until when (scene clock) the server waits for the answer.
    asked: Option<(AskedAboutParty, f64)>,
}

impl PartyQuestion {
    /// Reads the dialog from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        Ok(Self { dialog: DialogScreen::open(host, &QUESTION)?, asked: None })
    }

    /// Asks about the player `name`. Returns the answer to the question that was open before, if it was another one.
    pub fn ask(&mut self, host: &mut InterfaceHost, asked: AskedAboutParty, name: &str, now: f64) -> Option<PartyAnswer> {
        let replaced = self.asked.replace((asked, now + ANSWER_SECONDS)).filter(|(replaced, _)| *replaced != asked);
        let text = host.texts().get(asked.text_key()).unwrap_or(asked.text_key());
        // The texts begin with a space of their own.
        let message = format!("{name} {}", text.trim_start());
        self.dialog.ask(host, message);
        replaced.map(|(asked, _)| PartyAnswer { asked, is_accepted: false })
    }

    /// Takes the question back once nobody waits for its answer any more; called every frame.
    pub fn update(&mut self, host: &mut InterfaceHost, now: f64) {
        if self.asked.is_some_and(|(_, until)| now >= until) {
            self.withdraw(host);
        }
    }

    /// Closes the question without an answer.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.asked = None;
        self.dialog.close(host);
    }

    /// The answer the user gave with `event`; events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<PartyAnswer> {
        let answer = self.dialog.handle_event(host, event)?;
        let (asked, _) = self.asked.take()?;
        Some(PartyAnswer { asked, is_accepted: answer == DialogAnswer::Accept })
    }

    /// The question as it stands there; `None` while nothing is asked.
    pub fn message(&self) -> Option<&str> {
        self.asked.map(|_| self.dialog.message())
    }
}

impl ThemedScreen for PartyQuestion {
    fn refresh(&self, host: &mut InterfaceHost) {
        self.dialog.refresh(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/party_question.rs"]
mod tests;
