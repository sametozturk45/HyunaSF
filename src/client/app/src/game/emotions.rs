//! The emotions a character can show (pure): which there are, how the player asks for one and what the server's
//! answer means.
//!
//! This is the old client's `emotion.py` (`EMOTION_DICT`, `ICON_DICT`; the client is built with
//! `EMOTION_VERSION = 2`) and the emotion part of `CPythonNetworkStream::ServerCommand`
//! (`PythonNetworkStreamCommand.cpp`). The player asks with a chat command (`/clap`, `/kiss <name>`); when the
//! server agrees it tells everybody around with a command line of its own (`clap <vid> <partner vid>`), and each
//! client plays the motion on the character.
//!
//! An emotion is known by its number: the cell of the emotion page it lies in and what a quick slot points at.
//! The numbers from [`FIRST_EMOTION_FOR_TWO`] on are the emotions shown with another player.

use hyunasf_assets::formats::motion::motion_names::{MotionName, motion_name};

/// The first number of the emotions that are shown with another player (`slotIdx > 50`).
pub const FIRST_EMOTION_FOR_TWO: u8 = 51;

/// The text that tells the player to select somebody first (`locale_game.txt`).
pub const CHOOSE_PARTNER_TEXT_KEY: &str = "EMOTION_CHOOSE_ONE";

/// One emotion as the client lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emotion {
    /// The emotion's number (`EMOTION_*` of `emotion.py`).
    pub index: u8,
    /// The chat command that asks the server for it, without the slash; the server's command line starts with
    /// the same word.
    pub command: &'static str,
    /// The interface text with its name (`locale_game.txt`).
    pub name_text_key: &'static str,
    pub icon_path: &'static str,
}

impl Emotion {
    /// Whether the emotion is shown with another player.
    pub fn is_for_two(&self) -> bool {
        self.index >= FIRST_EMOTION_FOR_TWO
    }

    /// What the player's client sends to ask for the emotion: the command, and for an emotion for two the name
    /// of the selected player (`__ClickEmotionSlot`). `None` when an emotion for two has nobody to be shown with.
    pub fn chat_line(&self, partner_name: Option<&str>) -> Option<String> {
        match (self.is_for_two(), partner_name) {
            (false, _) => Some(format!("/{}", self.command)),
            (true, Some(partner_name)) => Some(format!("/{} {partner_name}", self.command)),
            (true, None) => None,
        }
    }
}

const fn emotion(index: u8, command: &'static str, name_text_key: &'static str, icon_path: &'static str) -> Emotion {
    Emotion { index, command, name_text_key, icon_path }
}

/// Every emotion the emotion page shows, by number.
pub const EMOTIONS: [Emotion; 21] = [
    emotion(1, "clap", "EMOTION_CLAP", "d:/ymir work/ui/game/windows/emotion_clap.sub"),
    emotion(2, "congratulation", "EMOTION_CONGRATULATION", "icon/action/congratulation.tga"),
    emotion(3, "forgive", "EMOTION_FORGIVE", "icon/action/forgive.tga"),
    emotion(4, "angry", "EMOTION_ANGRY", "icon/action/angry.tga"),
    emotion(5, "attractive", "EMOTION_ATTRACTIVE", "icon/action/attractive.tga"),
    emotion(6, "sad", "EMOTION_SAD", "icon/action/sad.tga"),
    emotion(7, "shy", "EMOTION_SHY", "icon/action/shy.tga"),
    emotion(8, "cheerup", "EMOTION_CHEERUP", "icon/action/cheerup.tga"),
    emotion(9, "banter", "EMOTION_BANTER", "icon/action/banter.tga"),
    emotion(10, "joy", "EMOTION_JOY", "icon/action/joy.tga"),
    emotion(11, "cheer1", "EMOTION_CHEERS_1", "d:/ymir work/ui/game/windows/emotion_cheers_1.sub"),
    emotion(12, "cheer2", "EMOTION_CHEERS_2", "d:/ymir work/ui/game/windows/emotion_cheers_2.sub"),
    emotion(13, "dance1", "EMOTION_DANCE_1", "icon/action/dance1.tga"),
    emotion(14, "dance2", "EMOTION_DANCE_2", "icon/action/dance2.tga"),
    emotion(15, "dance3", "EMOTION_DANCE_3", "icon/action/dance3.tga"),
    emotion(16, "dance4", "EMOTION_DANCE_4", "icon/action/dance4.tga"),
    emotion(17, "dance5", "EMOTION_DANCE_5", "icon/action/dance5.tga"),
    emotion(18, "dance6", "EMOTION_DANCE_6", "icon/action/dance6.tga"),
    // The old client's script names the kiss with the text of this key (`EMOTION_CLAP_KISS`).
    emotion(51, "kiss", "EMOTION_CLAP_KISS", "d:/ymir work/ui/game/windows/emotion_kiss.sub"),
    emotion(52, "french_kiss", "EMOTION_FRENCH_KISS", "d:/ymir work/ui/game/windows/emotion_french_kiss.sub"),
    emotion(53, "slap", "EMOTION_SLAP", "d:/ymir work/ui/game/windows/emotion_slap.sub"),
];

/// The emotion with the number `index`.
pub fn emotion_of(index: u8) -> Option<&'static Emotion> {
    EMOTIONS.iter().find(|emotion| emotion.index == index)
}

/// The motion a character plays for the emotion `command` it shows alone (`ServerCommand`); `None` for the
/// emotions for two and for a word that is no emotion.
fn motion_shown_alone(command: &str) -> Option<MotionName> {
    const FEELINGS: [&str; 9] = ["congratulation", "forgive", "angry", "attractive", "sad", "shy", "cheerup", "banter", "joy"];
    match command {
        "clap" => Some(motion_name::CLAP),
        "cheer1" => Some(motion_name::CHEERS_1),
        "cheer2" => Some(motion_name::CHEERS_2),
        "dig_motion" => Some(motion_name::DIG),
        _ => {
            let dance = command.strip_prefix("dance").and_then(|number| number.parse::<MotionName>().ok()).filter(|number| (1..=6).contains(number)).map(|number| motion_name::DANCE_1 + number - 1);
            let feeling = || FEELINGS.iter().zip(0..).find(|(feeling, _)| **feeling == command).map(|(_, offset)| motion_name::CONGRATULATION + offset);
            dance.or_else(feeling)
        }
    }
}

/// What a command line of the server says about emotions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownEmotion {
    /// The character `vid` plays this motion once.
    Alone { vid: u32, motion_name: MotionName },
    /// The character `vid` shows the emotion with the number `index` with `partner_vid`.
    ForTwo { index: u8, vid: u32, partner_vid: u32 },
}

/// Reads a command line of the server (`<word> <vid> <partner vid>`); `None` when it is about something else.
/// Like the old client, the words are compared without regard to case.
pub fn shown_emotion(command_line: &str) -> Option<ShownEmotion> {
    let mut words = command_line.split_whitespace();
    let command = words.next()?.to_ascii_lowercase();
    let vid = words.next()?.parse::<u32>().ok()?;
    if let Some(motion_name) = motion_shown_alone(&command) {
        return Some(ShownEmotion::Alone { vid, motion_name });
    }
    let emotion = EMOTIONS.iter().find(|emotion| emotion.is_for_two() && emotion.command == command)?;
    Some(ShownEmotion::ForTwo { index: emotion.index, vid, partner_vid: words.next()?.parse().ok()? })
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/emotions.rs"]
mod tests;
