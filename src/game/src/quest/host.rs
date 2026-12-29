//! The quest engine on a thread of its own, and the handle the connections use to reach it.
//!
//! The Lua state is single threaded, like the single state of the original server, so exactly one thread owns the
//! engine. Connections never touch it: they send a command (a click, an answer) and the quest thread runs it,
//! talking back to the player through the `PlayerLink` of the command.

use std::sync::mpsc;
use std::thread;

use tracing::{error, info};

use super::context::QuestItem;
use super::engine::{BootReport, QuestBootError, QuestEngine, QuestPaths};
use super::player_link::{ConnectionRequest, PlayerLink};
use super::runtime::QuestRuntime;

/// The stack of the quest thread: the Lua evaluator recurses (a quest script may call functions deep), so it gets
/// far more room than the default of a thread.
const QUEST_THREAD_STACK_BYTES: usize = 64 * 1024 * 1024;

/// What a connection asks of the quest thread.
pub enum QuestCommand {
    /// The player clicked an NPC (or a monster, or an item) the quests know by vnum.
    Click { link: PlayerLink, npc_vid: u32, npc_vnum: u32, npc_empire: u8 },
    /// The player clicked another player; a quest may have sent it there.
    ClickPlayer { link: PlayerLink, player_vid: u32, race: u32 },
    /// The player picked an entry of a choice (counted from 0).
    Select { link: PlayerLink, selection: usize },
    /// The player pressed "next".
    Resume { link: PlayerLink },
    /// The player typed a text.
    Input { link: PlayerLink, text: String },
    /// The player chose an item of the inventory.
    SelectItem { link: PlayerLink, cell: u32 },
    /// The player entered the game.
    Login { link: PlayerLink },
    /// The player clicked the letter of a quest in the quest list.
    Button { link: PlayerLink, quest_index: u32 },
    /// The player clicked a quest of the quest list to read about it.
    Info { link: PlayerLink, quest_index: u32 },
    /// The player killed a monster of this race.
    Kill { link: PlayerLink, monster_vnum: u32 },
    /// Somebody of the party the player leads (or the player itself without a party) killed a monster of this race.
    PartyKill { link: PlayerLink, monster_vnum: u32 },
    /// The player used a quest item (double click).
    UseItem { link: PlayerLink, item: QuestItem },
    /// The player gave an item to an NPC.
    TakeItem { link: PlayerLink, npc_vid: u32, npc_vnum: u32, item: QuestItem },
    /// The player picked an item up from the ground.
    PickItem { link: PlayerLink, item: QuestItem },
    /// The player reached a new level.
    LevelUp { link: PlayerLink },
    /// The player is leaving: the logout scripts run, then `done` tells the connection it may close (it has to serve
    /// the quest functions meanwhile).
    Logout { link: PlayerLink, done: tokio::sync::oneshot::Sender<()> },
    /// The player left the game.
    Disconnect { player_id: u32 },
}

/// The way to the quest thread. Cheap to clone; the thread ends when the last handle is gone.
#[derive(Clone)]
pub struct QuestHost {
    commands: mpsc::Sender<QuestCommand>,
}

impl QuestHost {
    /// Boots the engine on a new thread. Returns once the engine is up (or failed to boot).
    pub fn start(paths: QuestPaths) -> Result<(Self, BootReport), QuestBootError> {
        let (commands, received) = mpsc::channel::<QuestCommand>();
        let (booted, boot_result) = mpsc::channel();
        thread::Builder::new()
            .name("quests".into())
            .stack_size(QUEST_THREAD_STACK_BYTES)
            .spawn(move || {
                let runtime = match QuestEngine::boot(&paths) {
                    Ok((engine, report)) => {
                        let _ = booted.send(Ok(report));
                        QuestRuntime::new(engine)
                    }
                    Err(error) => {
                        let _ = booted.send(Err(error));
                        return;
                    }
                };
                serve(runtime, received);
            })
            .expect("the quest thread starts");
        // The thread always answers before it does anything else.
        let report = boot_result.recv().expect("the quest thread reports its boot")?;
        Ok((Self { commands }, report))
    }

    /// Sends a command; quietly dropped when the quest thread is gone (quests are then simply not available).
    pub fn send(&self, command: QuestCommand) {
        if self.commands.send(command).is_err() {
            error!("the quest thread is gone");
        }
    }
}

/// The loop of the quest thread.
fn serve(mut runtime: QuestRuntime, commands: mpsc::Receiver<QuestCommand>) {
    info!("quest thread running");
    loop {
        // Sleep until a command comes or a timer is due, whichever is first.
        let received = match runtime.wait_until_next_timer() {
            Some(wait) => commands.recv_timeout(wait),
            None => commands.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        let command = match received {
            Ok(command) => command,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runtime.fire_due_timers())).is_err() {
                    error!("a quest timer panicked");
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // Timers that came due while commands kept arriving still run on time.
        if runtime.wait_until_next_timer() == Some(std::time::Duration::ZERO) {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runtime.fire_due_timers()));
        }
        // A bug in one script or function must not take the quests of everybody down: the command is dropped, the thread goes on.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match command {
            QuestCommand::Click { link, npc_vid, npc_vnum, npc_empire } => {
                let handled = runtime.click(&link, npc_vid, npc_vnum, npc_empire);
                info!(player = link.player_id(), npc_vnum, handled, "quest click");
                // No quest took the click: what the character does on its own (a shopkeeper opens its shop) happens now.
                if !handled {
                    link.post(move |access| access.requests.push(ConnectionRequest::UnhandledClick { vid: npc_vid, npc_vnum }));
                }
            }
            QuestCommand::ClickPlayer { link, player_vid, race } => {
                let handled = runtime.click_player(&link, player_vid, race);
                info!(player = link.player_id(), player_vid, handled, "quest click on a player");
            }
            QuestCommand::Select { link, selection } => runtime.select(&link, selection),
            QuestCommand::Resume { link } => runtime.resume(&link),
            QuestCommand::Input { link, text } => runtime.input(&link, &text),
            QuestCommand::SelectItem { link, cell } => runtime.select_item(&link, cell),
            QuestCommand::Login { link } => runtime.login(&link),
            QuestCommand::Button { link, quest_index } => runtime.button(&link, quest_index),
            QuestCommand::Info { link, quest_index } => runtime.info(&link, quest_index),
            QuestCommand::Kill { link, monster_vnum } => runtime.kill(&link, monster_vnum),
            QuestCommand::PartyKill { link, monster_vnum } => runtime.party_kill(&link, monster_vnum),
            QuestCommand::UseItem { link, item } => runtime.use_item(&link, item),
            QuestCommand::TakeItem { link, npc_vid, npc_vnum, item } => runtime.take_item(&link, npc_vid, npc_vnum, item),
            QuestCommand::PickItem { link, item } => runtime.pick_item(&link, item),
            QuestCommand::LevelUp { link } => runtime.level_up(&link),
            QuestCommand::Logout { link, done } => {
                runtime.logout(&link);
                let _ = done.send(());
            }
            QuestCommand::Disconnect { player_id } => runtime.disconnect(player_id),
        }));
        if result.is_err() {
            error!("a quest command panicked and was dropped");
        }
    }
    info!("quest thread stopped");
}
