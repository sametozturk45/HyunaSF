//! Emotions: a character claps, dances, or kisses another one (original `cmd_emotion.cpp`: `do_emotion`,
//! `do_emotion_allow`, `CHARACTER_CanEmotion`).
//!
//! The client asks with a chat command (`/clap`, `/kiss <name>`). The server decides whether the emotion may be
//! shown and then tells everybody who sees the character with a command line of its own
//! (`clap <vid> <partner vid>`); the clients play the motion.
//!
//! Pure logic only: who may do what with whom, and the line that goes out. The command (`commands.rs`) looks the
//! partner up and the connection sends the line around.

use std::collections::HashSet;
use std::sync::Mutex;

/// Wearing one of these lets a character show emotions on a server that asks for a mask (original
/// `UNIQUE_ITEM_EMOTION_MASK`, `UNIQUE_ITEM_EMOTION_MASK2`).
pub const EMOTION_MASK_ITEM_VNUMS: [u32; 2] = [71011, 71033];

/// A partner has to stand at least this far away (original: "too near"), in the server's approximate distance.
const MINIMUM_PARTNER_DISTANCE: i32 = 10;
/// A partner farther away than this is out of reach.
const MAXIMUM_PARTNER_DISTANCE: i32 = 500;

/// Locale strings the client expands itself; the original sent exactly these.
const LOCALE_MASK_NEEDED: &str = "[LS;414]";
const LOCALE_PARTNER_NEEDED: &str = "[LS;436]";
const LOCALE_PARTNER_TOO_NEAR: &str = "[LS;448]";
const LOCALE_PARTNER_TOO_FAR: &str = "[LS;459]";
const LOCALE_SAME_SEX: &str = "[LS;470]";
const LOCALE_CONSENT_NEEDED: &str = "[LS;481]";
const LOCALE_ON_A_MOUNT: &str = "[LS;1043]";
const LOCALE_PARTNER_ON_A_MOUNT: &str = "[LS;1044]";

/// Whom an emotion is shown with (original flags `NEED_PC`, `OTHER_SEX_ONLY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmotionPartner {
    /// Shown alone.
    Nobody,
    /// Shown with another player, who has to agree.
    Player,
    /// The same, and the two have to be of different sexes.
    PlayerOfOtherSex,
}

/// One emotion of the original's table (`emotion_types`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmotionKind {
    /// The chat command that asks for the emotion, and the first word of the line the clients get.
    pub command: &'static str,
    pub partner: EmotionPartner,
}

const fn alone(command: &'static str) -> EmotionKind {
    EmotionKind { command, partner: EmotionPartner::Nobody }
}

/// Every emotion there is, in the original's order. The original also listened to Korean names of the same
/// commands; no client sends those.
pub const EMOTION_KINDS: [EmotionKind; 21] = [
    EmotionKind { command: "french_kiss", partner: EmotionPartner::PlayerOfOtherSex },
    EmotionKind { command: "kiss", partner: EmotionPartner::PlayerOfOtherSex },
    EmotionKind { command: "slap", partner: EmotionPartner::Player },
    alone("clap"),
    alone("cheer1"),
    alone("cheer2"),
    alone("dance1"),
    alone("dance2"),
    alone("dance3"),
    alone("dance4"),
    alone("dance5"),
    alone("dance6"),
    alone("congratulation"),
    alone("forgive"),
    alone("angry"),
    alone("attractive"),
    alone("sad"),
    alone("shy"),
    alone("cheerup"),
    alone("banter"),
    alone("joy"),
];

/// Somebody who takes part in an emotion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmotionActor {
    pub vid: u32,
    pub x: i32,
    pub y: i32,
    pub is_male: bool,
    /// Nobody shows an emotion on a mount, or with somebody who sits on one.
    pub is_riding: bool,
}

/// Why an emotion is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmotionRefusal {
    /// The server asks for an emotion mask and the character wears none.
    MaskNeeded,
    /// The emotion takes a partner and none was named (or the named one is not in sight).
    PartnerNeeded,
    PartnerTooNear,
    PartnerTooFar,
    SameSex,
    /// The partner has not agreed.
    ConsentNeeded,
    /// The character sits on a mount.
    OnAMount,
    PartnerOnAMount,
    /// Nothing is said (the character named itself).
    Silent,
}

impl EmotionRefusal {
    /// The information line the character reads, if any.
    pub fn line(self) -> Option<&'static str> {
        match self {
            Self::MaskNeeded => Some(LOCALE_MASK_NEEDED),
            Self::PartnerNeeded => Some(LOCALE_PARTNER_NEEDED),
            Self::PartnerTooNear => Some(LOCALE_PARTNER_TOO_NEAR),
            Self::PartnerTooFar => Some(LOCALE_PARTNER_TOO_FAR),
            Self::SameSex => Some(LOCALE_SAME_SEX),
            Self::ConsentNeeded => Some(LOCALE_CONSENT_NEEDED),
            Self::OnAMount => Some(LOCALE_ON_A_MOUNT),
            Self::PartnerOnAMount => Some(LOCALE_PARTNER_ON_A_MOUNT),
            Self::Silent => None,
        }
    }
}

/// Who agreed to be shown emotions by whom (original `s_emotion_set`): pairs of the one who agrees and the one
/// agreed to, by VID. Like the original's, a pair stays until the core restarts; a VID is never handed out twice,
/// so a pair can not come to mean somebody else.
#[derive(Debug, Default)]
pub struct EmotionConsents {
    pairs: Mutex<HashSet<(u32, u32)>>,
}

impl EmotionConsents {
    /// `agreeing_vid` lets `partner_vid` show emotions with it (original `do_emotion_allow`).
    pub fn agree(&self, agreeing_vid: u32, partner_vid: u32) {
        self.pairs.lock().expect("emotion consents poisoned").insert((agreeing_vid, partner_vid));
    }

    pub fn has_agreed(&self, agreeing_vid: u32, partner_vid: u32) -> bool {
        self.pairs.lock().expect("emotion consents poisoned").contains(&(agreeing_vid, partner_vid))
    }
}

/// What this core knows about emotions besides the table: its rule about masks and who agreed with whom.
#[derive(Debug, Default)]
pub struct EmotionStage {
    /// Emotions take an emotion mask (original `emotion_mask_require`).
    pub is_mask_required: bool,
    pub consents: EmotionConsents,
}

impl EmotionStage {
    pub fn new(is_mask_required: bool) -> Self {
        Self { is_mask_required, consents: EmotionConsents::default() }
    }
}

/// The emotion the chat command `command` asks for.
pub fn emotion_kind(command: &str) -> Option<&'static EmotionKind> {
    EMOTION_KINDS.iter().find(|kind| kind.command == command)
}

/// The original's cheap distance (`DISTANCE_APPROX`): close to the real one, without a square root.
pub fn approximate_distance(delta_x: i32, delta_y: i32) -> i32 {
    let (delta_x, delta_y) = (i64::from(delta_x).abs(), i64::from(delta_y).abs());
    let (shorter, longer) = (delta_x.min(delta_y), delta_x.max(delta_y));
    let mut approximation = longer * 1007 + shorter * 441;
    if longer < shorter << 4 {
        approximation -= longer * 40;
    }
    ((approximation + 512) >> 10) as i32
}

/// Decides whether `actor` may show `kind`, with `partner` when one was named and is in sight (original
/// `do_emotion` after the mask check). Returns the command line for the clients of everybody who sees the actor.
///
/// A partner is looked at whatever the emotion: it has to stand neither too near nor too far, and an emotion
/// that takes a partner needs the partner's consent, which the actor then gives back. The original also let a
/// married couple do without consent; marriage is not in this service yet.
pub fn act(kind: &EmotionKind, actor: EmotionActor, partner: Option<EmotionActor>, consents: &EmotionConsents) -> Result<String, EmotionRefusal> {
    let needs_partner = kind.partner != EmotionPartner::Nobody;
    if needs_partner && partner.is_none() {
        return Err(EmotionRefusal::PartnerNeeded);
    }
    if let Some(partner) = partner {
        if partner.vid == actor.vid {
            return Err(EmotionRefusal::Silent);
        }
        if partner.is_riding {
            return Err(EmotionRefusal::PartnerOnAMount);
        }
        let distance = approximate_distance(actor.x - partner.x, actor.y - partner.y);
        if distance < MINIMUM_PARTNER_DISTANCE {
            return Err(EmotionRefusal::PartnerTooNear);
        }
        if distance > MAXIMUM_PARTNER_DISTANCE {
            return Err(EmotionRefusal::PartnerTooFar);
        }
        if kind.partner == EmotionPartner::PlayerOfOtherSex && actor.is_male == partner.is_male {
            return Err(EmotionRefusal::SameSex);
        }
        if needs_partner {
            if !consents.has_agreed(partner.vid, actor.vid) {
                return Err(EmotionRefusal::ConsentNeeded);
            }
            consents.agree(actor.vid, partner.vid);
        }
    }
    Ok(format!("{} {} {}", kind.command, actor.vid, partner.map_or(0, |partner| partner.vid)))
}

#[cfg(test)]
#[path = "../../../tests/unit/game/emotions.rs"]
mod tests;
