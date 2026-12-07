//! The kinds of events a quest script can react to (original `QUEST_*_EVENT`).
//!
//! The compiled quest tree keeps one directory per event under every NPC script folder; the directory names are the
//! ones listed here.

/// An event of the game a quest may listen to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum QuestEvent {
    Click,
    Kill,
    Timer,
    LevelUp,
    Login,
    Logout,
    Button,
    Info,
    Chat,
    AttributeIn,
    AttributeOut,
    ItemUse,
    ServerTimer,
    EnterState,
    LeaveState,
    Letter,
    ItemTake,
    Target,
    PartyKill,
    Unmount,
    ItemPick,
    SignatureUse,
    ItemInformer,
    Die,
    Boot,
    DragAndDrop,
}

impl QuestEvent {
    /// Every event, in the order of the original enumeration.
    pub const ALL: [QuestEvent; 26] = [
        QuestEvent::Click,
        QuestEvent::Kill,
        QuestEvent::Timer,
        QuestEvent::LevelUp,
        QuestEvent::Login,
        QuestEvent::Logout,
        QuestEvent::Button,
        QuestEvent::Info,
        QuestEvent::Chat,
        QuestEvent::AttributeIn,
        QuestEvent::AttributeOut,
        QuestEvent::ItemUse,
        QuestEvent::ServerTimer,
        QuestEvent::EnterState,
        QuestEvent::LeaveState,
        QuestEvent::Letter,
        QuestEvent::ItemTake,
        QuestEvent::Target,
        QuestEvent::PartyKill,
        QuestEvent::Unmount,
        QuestEvent::ItemPick,
        QuestEvent::SignatureUse,
        QuestEvent::ItemInformer,
        QuestEvent::Die,
        QuestEvent::Boot,
        QuestEvent::DragAndDrop,
    ];

    /// The name of the event's directory in the compiled quest tree (original `m_mapEventName`).
    pub const fn directory_name(self) -> &'static str {
        match self {
            QuestEvent::Click => "click",
            QuestEvent::Kill => "kill",
            QuestEvent::Timer => "timer",
            QuestEvent::LevelUp => "levelup",
            QuestEvent::Login => "login",
            QuestEvent::Logout => "logout",
            QuestEvent::Button => "button",
            QuestEvent::Info => "info",
            QuestEvent::Chat => "chat",
            QuestEvent::AttributeIn => "in",
            QuestEvent::AttributeOut => "out",
            QuestEvent::ItemUse => "use",
            QuestEvent::ServerTimer => "server_timer",
            QuestEvent::EnterState => "enter",
            QuestEvent::LeaveState => "leave",
            QuestEvent::Letter => "letter",
            QuestEvent::ItemTake => "take",
            QuestEvent::Target => "target",
            QuestEvent::PartyKill => "party_kill",
            QuestEvent::Unmount => "unmount",
            QuestEvent::ItemPick => "pick",
            QuestEvent::SignatureUse => "sig_use",
            QuestEvent::ItemInformer => "item_informer",
            QuestEvent::Die => "die",
            QuestEvent::Boot => "boot",
            QuestEvent::DragAndDrop => "dnd",
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/events.rs"]
mod tests;
