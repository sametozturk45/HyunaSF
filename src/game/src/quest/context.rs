//! What the quest functions need to know about the script that is running right now (original `CQuestManager`
//! "current" members): who the player is, the dialogue text being built, the skin of the window.

use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};

use super::player_link::PlayerLink;
use super::quest_info::QuestPresentation;
use super::targets::TargetKind;
use super::timers::TimerRequest;
use super::registry::QuestRegistry;

/// How the client shows a dialogue (original `QUEST_SKIN_*`).
pub const SKIN_NO_WINDOW: i32 = 0;
pub const SKIN_NORMAL: i32 = 1;

/// The item a quest script of an item event talks about (original `CQuestManager::SetCurrentItem`): what the player
/// used, took to an NPC or picked up. A copy of its data; `item.remove()` and friends act on the real item by its place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestItem {
    pub vnum: u32,
    pub count: u32,
    /// Where the item lies in the carried inventory (cell); `None` when it is not carried (a just picked up stack may have merged).
    pub cell: Option<u16>,
    pub sockets: [i32; 6],
    /// Values, type and size from the item table.
    pub values: [i32; 6],
    pub kind: u8,
    pub sub_type: u8,
    pub size: u8,
    pub name: String,
}

impl QuestItem {
    /// The snapshot of a carried item, with what the item table says about it.
    pub fn from_item(item: &PlayerItem, proto: Option<&ItemTable>) -> Self {
        Self {
            vnum: item.vnum,
            count: item.count,
            cell: (item.window == crate::inventory::WINDOW_INVENTORY).then_some(item.pos),
            sockets: item.sockets,
            values: proto.map_or([0; 6], |proto| proto.values),
            kind: proto.map_or(0, |proto| proto.kind),
            sub_type: proto.map_or(0, |proto| proto.sub_type),
            size: proto.map_or(1, |proto| proto.size),
            name: proto.map(|proto| proto.locale_name.to_text_lossy()).unwrap_or_default(),
        }
    }
}

/// What a script asked of the target book (applied when its turn ends).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetRequest {
    Create { quest_name: String, name: String, kind: TargetKind, map_index: i32, description: String, visible: bool },
    Delete { quest_name: String, name: Option<String> },
}

#[derive(Default)]
pub struct QuestContext {
    /// Targets the running script created or deleted.
    pub target_requests: Vec<TargetRequest>,
    /// The item of the running item event.
    pub item: Option<QuestItem>,
    /// The quests and their states.
    pub registry: QuestRegistry,
    /// The player the running script serves.
    pub link: Option<PlayerLink>,
    /// The text of the dialogue page being built (`say`, `raw_script`); sent when the script waits or ends.
    pub script: Vec<u8>,
    pub skin: i32,
    /// Pages are dropped instead of sent (scripts that run without anybody to talk to, like login scripts).
    pub suppress_pages: bool,
    /// `q.no_send()` asked to drop the page being built.
    pub no_send: bool,
    /// The quest whose script runs, and the state number it is in (`q.setstate` changes it).
    pub current_quest: String,
    pub current_state: i32,
    /// The NPC the player clicked: its vnum and empire (`npc.get_race`, `npc.empire`).
    pub npc_vid: u32,
    pub npc_vnum: u32,
    pub npc_empire: u8,
    /// What the running quest shows in the quest list (the runtime swaps it in and out per quest).
    pub presentation: QuestPresentation,
    /// Timers the running script set or cleared; the runtime applies them when the turn ends.
    pub timer_requests: Vec<TimerRequest>,
    /// State changes of other quests the running script asked for (`set_quest_state`, original
    /// `PC::AddQuestStateChange`): (quest name, state number). They are done when the script ends.
    pub state_changes: Vec<(String, i32)>,
    /// The running script failed.
    pub error: bool,
}

impl QuestContext {
    pub fn new() -> Self {
        Self { skin: SKIN_NORMAL, ..Self::default() }
    }

    /// Forgets the page after it was sent (original `ClearScript`).
    pub fn clear_script(&mut self) {
        self.script.clear();
        self.skin = SKIN_NORMAL;
    }
}
