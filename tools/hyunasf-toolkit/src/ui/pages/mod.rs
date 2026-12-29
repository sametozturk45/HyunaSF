//! The pages of the application. Each page owns its view state and draws itself from the shared data; what it wants
//! from the rest of the application it returns as a [`PageEvent`].

pub mod advanced;
pub mod checks;
pub mod home;
pub mod items;
pub mod logs;
pub mod mobs;
pub mod players;
pub mod quest_detail;
pub mod quests;
pub mod server;

use super::navigation::Page;

/// What a page asks the application to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageEvent {
    OpenPage(Page),
    /// Open the detail view of an item.
    OpenItem(u32),
    /// Open the detail view of a mob.
    OpenMob(u32),
    /// Open the page of a quest.
    OpenQuest(String),
    /// Open the page of a character.
    OpenPlayer(u32),
    /// Open the "give an item" window with this item chosen.
    GiveItem(u32),
    /// Open the window that writes an announcement.
    WriteAnnouncement,
    /// Show a 3D model in the viewer.
    ShowModel { title: String, model_path: String },
    /// Start (or restart) the data checks.
    RunChecks,
    /// Try to read the database tables again.
    RetryDatabase,
}
