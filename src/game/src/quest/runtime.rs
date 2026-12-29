//! Runs quest scripts for the players and talks to them (original `CQuestManager`: `Click`, `Select`, `Resume`,
//! `Input`, `ExecuteQuestScript`, `RunState`, `SendScript`).
//!
//! A script runs as a Lua thread. It may suspend itself with `select`, `wait`, `input`...: the runtime then sends
//! the dialogue page built so far and keeps the thread until the player answers. Each player has at most one
//! running script.
//!
//! This runtime is single threaded (it owns the Lua state); the connections reach it through `QuestHost`.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use hyunasf_lua::{format_number, LuaThread, ResumeOutcome, Value};
use hyunasf_protocol::generated::common_packets::Script;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, warn};

use super::context::{QuestItem, TargetRequest, SKIN_NORMAL, SKIN_NO_WINDOW};
use super::engine::{describe_error, QuestEngine};
use super::events::QuestEvent;
use super::player_link::PlayerLink;
use super::quest_info::QuestPresentation;
use super::targets::{self, TargetBook, TargetKind, ARRIVE_DISTANCE_UNITS};
use super::timers::{TimerQueue, TimerRequest};
use super::registry::START_STATE_INDEX;
use super::script_index::{NpcScripts, NO_TARGET_VNUM};
use crate::chat;

/// How often the targets of the quests are checked (original: about every half second to five seconds by distance).
const TARGET_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// Race numbers below this are player races, not monsters or NPCs (original `MAIN_RACE_MAX_NUM`).
const PLAYER_RACE_COUNT: u32 = 9;
/// The quest name the original gives the chat menu (it is not a real quest, so it has no progress).
const CHAT_MENU_QUEST_NAME: &str = "QUEST_CHAT_TEMP_QUEST";
/// The last entry of a chat menu: "close" (locale string 484).
const CHAT_MENU_CLOSE_LABEL: &str = "[LS;484]";
/// Told to a player whose quests have not arrived from the db service yet.
const QUESTS_NOT_LOADED_LINE: &str = "[LS;772]";

/// What a suspended script waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suspension {
    /// A choice of entries; the number of entries (a chat menu has one more, the closing entry).
    Select { entries: usize },
    /// The player has to press "next".
    Pause,
    /// The player types a text.
    Input,
    /// The player picks an item of the inventory.
    SelectItem,
}

/// One entry of a chat menu: the script that runs when the player picks it.
struct ChatChoice {
    quest_name: String,
    state: i32,
    script: String,
}

/// A script that has started and not finished.
struct RunningQuest {
    /// The Lua thread; a chat menu has none (it is only a list of choices).
    thread: Option<Rc<LuaThread>>,
    suspension: Suspension,
    quest_name: String,
    /// The state when the script started, and the state it asked for with `setstate`.
    initial_state: i32,
    current_state: i32,
    chat_choices: Vec<ChatChoice>,
    /// What the quest shows in the quest list; it changes while the script runs.
    presentation: QuestPresentation,
    /// Other quests the script moved to another state (`set_quest_state`); done when the script ends.
    state_changes: Vec<(String, i32)>,
}

#[derive(Default)]
struct DialogueSession {
    running: Option<RunningQuest>,
    /// What the client shows of each quest the player ran a script of.
    presentations: HashMap<String, QuestPresentation>,
    /// The player answered something since the page was last sent (original `GetAndResetDoneFlag`).
    answered: bool,
}

pub struct QuestRuntime {
    engine: QuestEngine,
    sessions: HashMap<u32, DialogueSession>,
    timers: TimerQueue,
    targets: TargetBook,
    /// When the targets are checked next (once a second while there are any).
    next_target_check: std::time::Instant,
}

impl QuestRuntime {
    pub fn new(engine: QuestEngine) -> Self {
        Self { engine, sessions: HashMap::new(), timers: TimerQueue::default(), targets: TargetBook::default(), next_target_check: std::time::Instant::now() }
    }

    pub fn engine(&self) -> &QuestEngine {
        &self.engine
    }

    /// The player clicked a character that quests attach to (original `CQuestManager::Click`). Returns whether a script ran.
    pub fn click(&mut self, link: &PlayerLink, npc_vid: u32, npc_vnum: u32, npc_empire: u8) -> bool {
        {
            let mut context = self.engine.context().borrow_mut();
            context.npc_vid = npc_vid;
            context.npc_vnum = npc_vnum;
            context.npc_empire = npc_empire;
        }
        let mut session = self.take_session(link);
        let handled = self.click_in_session(&mut session, link, npc_vid, npc_vnum);
        self.end_turn(link, session);
        handled
    }

    /// The player clicked another player (original `CHARACTER::OnClick` for a player): only a quest that sent it to that
    /// player answers. Without one nothing happens, a dialogue that is open stays open.
    pub fn click_player(&mut self, link: &PlayerLink, player_vid: u32, race: u32) -> bool {
        let Some((quest_name, target_name)) = self.targets.find_by_character(link.player_id(), player_vid).map(|(quest, name)| (quest.to_string(), name.to_string())) else { return false };
        {
            let mut context = self.engine.context().borrow_mut();
            context.npc_vid = player_vid;
            context.npc_vnum = race;
            context.npc_empire = 0;
        }
        let mut session = self.take_session(link);
        // A new click replaces a dialogue the player abandoned, like a click on an NPC.
        session.running = None;
        let handled = self.target_event_in_session(&mut session, link, &quest_name, &target_name, "click");
        self.end_turn(link, session);
        handled
    }

    /// `CG_SCRIPT_ANSWER`: the player picked an entry (counted from 0), original `CQuestManager::Select`.
    pub fn select(&mut self, link: &PlayerLink, selection: usize) {
        let mut session = self.take_session(link);
        self.select_in_session(&mut session, link, selection);
        self.end_turn(link, session);
    }

    /// The player pressed "next" (`CG_SCRIPT_BUTTON` / answer for a pause), original `CQuestManager::Resume`.
    pub fn resume(&mut self, link: &PlayerLink) {
        self.answer(link, Suspension::Pause, Vec::new());
    }

    /// `CG_QUEST_INPUT_STRING`.
    pub fn input(&mut self, link: &PlayerLink, text: &str) {
        self.answer(link, Suspension::Input, vec![Value::string(text)]);
    }

    /// `CG_SCRIPT_SELECT_ITEM`: the cell of the chosen item.
    pub fn select_item(&mut self, link: &PlayerLink, cell: u32) {
        self.answer(link, Suspension::SelectItem, vec![Value::Number(f64::from(cell))]);
    }

    /// The player entered the game (original `CQuestManager::Login`): the quests that listen to logins run, and the
    /// quests the player is in show their letters in the quest list again.
    pub fn login(&mut self, link: &PlayerLink) {
        let mut session = self.take_session(link);
        if let (Some((true, states)), Some(npc)) = (self.player_states(link), self.engine.script_index().npc(NO_TARGET_VNUM)) {
            self.receive_all(&mut session, link, npc, QuestEvent::Login, &states, true);
            self.receive_all(&mut session, link, npc, QuestEvent::Letter, &states, false);
        }
        self.end_turn(link, session);
    }

    /// The player killed a monster (original `CQuestManager::Kill`): the scripts of that monster race run, then the
    /// scripts of every quest that listens to any kill.
    pub fn kill(&mut self, link: &PlayerLink, monster_vnum: u32) {
        let session = self.take_session(link);
        self.run_kill_event(link, session, monster_vnum, QuestEvent::Kill);
    }

    /// The same for the `party_kill` scripts, which run for the leader of the party of whoever killed the monster. The
    /// leader may be talking to somebody meanwhile: the kill is then lost to its quests (original `PC::IsRunning`).
    pub fn party_kill(&mut self, link: &PlayerLink, monster_vnum: u32) {
        let session = self.take_session(link);
        if session.running.is_some() {
            debug!(player = link.player_id(), monster_vnum, "a dialogue is running: the quests do not hear of the kill of the party");
            self.end_turn(link, session);
            return;
        }
        self.run_kill_event(link, session, monster_vnum, QuestEvent::PartyKill);
    }

    fn run_kill_event(&mut self, link: &PlayerLink, mut session: DialogueSession, monster_vnum: u32, event: QuestEvent) {
        {
            let mut context = self.engine.context().borrow_mut();
            context.npc_vid = 0;
            context.npc_vnum = monster_vnum;
        }
        if let Some((true, states)) = self.player_states(link) {
            // Numbers below the number of player races are not monsters (original `MAIN_RACE_MAX_NUM`).
            if let (true, Some(npc)) = (monster_vnum >= PLAYER_RACE_COUNT, self.engine.script_index().npc(monster_vnum)) {
                self.handle_event(&mut session, link, npc, event, &states);
            }
            if let Some(npc) = self.engine.script_index().npc(NO_TARGET_VNUM) {
                self.receive_all(&mut session, link, npc, event, &states, false);
            }
        }
        self.end_turn(link, session);
    }

    /// The player used a quest item (original `CQuestManager::UseItem`): the scripts of that item run.
    pub fn use_item(&mut self, link: &PlayerLink, item: QuestItem) {
        let script_vnum = item.vnum;
        self.run_item_event(link, script_vnum, QuestEvent::ItemUse, item);
    }

    /// The player gave an item to an NPC (original `CQuestManager::TakeItem`): the `take` scripts of the NPC run.
    pub fn take_item(&mut self, link: &PlayerLink, npc_vid: u32, npc_vnum: u32, item: QuestItem) {
        {
            let mut context = self.engine.context().borrow_mut();
            context.npc_vid = npc_vid;
            context.npc_vnum = npc_vnum;
        }
        self.run_item_event(link, npc_vnum, QuestEvent::ItemTake, item);
    }

    /// The player picked an item up from the ground (original `CQuestManager::PickupItem`).
    pub fn pick_item(&mut self, link: &PlayerLink, item: QuestItem) {
        let script_vnum = item.vnum;
        self.run_item_event(link, script_vnum, QuestEvent::ItemPick, item);
    }

    /// Runs the scripts of `event` of the script folder `script_vnum` with `item` as the item of the event.
    fn run_item_event(&mut self, link: &PlayerLink, script_vnum: u32, event: QuestEvent, item: QuestItem) {
        let mut session = self.take_session(link);
        self.engine.context().borrow_mut().item = Some(item);
        if let (Some((true, states)), Some(npc)) = (self.player_states(link), self.engine.script_index().npc(script_vnum)) {
            self.handle_event(&mut session, link, npc, event, &states);
        }
        self.end_turn(link, session);
    }

    /// The player reached a new level (original `CQuestManager::LevelUp`).
    pub fn level_up(&mut self, link: &PlayerLink) {
        self.run_no_target_event(link, QuestEvent::LevelUp);
    }

    /// The player is leaving the game (original `CQuestManager::Logout`).
    pub fn logout(&mut self, link: &PlayerLink) {
        self.run_no_target_event(link, QuestEvent::Logout);
    }

    /// Runs the scripts without a target that listen to `event`, for the quests the player is in (or could start).
    fn run_no_target_event(&mut self, link: &PlayerLink, event: QuestEvent) {
        let mut session = self.take_session(link);
        if let (Some((true, states)), Some(npc)) = (self.player_states(link), self.engine.script_index().npc(NO_TARGET_VNUM)) {
            self.receive_all(&mut session, link, npc, event, &states, false);
        }
        self.end_turn(link, session);
    }

    /// `CG_SCRIPT_BUTTON`: the player clicked the letter of a quest in the quest list (original `CQuestManager::Button`).
    pub fn button(&mut self, link: &PlayerLink, quest_index: u32) {
        let mut session = self.take_session(link);
        if session.running.take().is_some() {
            debug!(player = link.player_id(), "a button click replaces the running dialogue");
        }
        // The registry borrow must end before a script runs (scripts borrow the same context).
        let quest_name = self.engine.registry().quest_name(quest_index).map(str::to_string);
        if let (Some((true, states)), Some(quest_name)) = (self.player_states(link), quest_name) {
            // A quest the player is not in can still be started from its button (state 0).
            let state = states.get(&quest_name).copied().unwrap_or(START_STATE_INDEX);
            let script = self.engine.script_index().npc(NO_TARGET_VNUM).and_then(|npc| npc.plain_script(QuestEvent::Button, quest_index, state)).map(str::to_string);
            if let Some(script) = script {
                self.execute(&mut session, link, &quest_name, state, &script);
            }
        }
        self.end_turn(link, session);
    }

    /// `CG_SCRIPT_BUTTON` with the info bit: the player clicked a quest of the quest list and wants to read about
    /// it (original `CQuestManager::QuestInfo` + `NPC::OnInfo`). Unlike a click on a quest's letter this never
    /// replaces a dialogue that is still running, and only a quest the player is in answers.
    pub fn info(&mut self, link: &PlayerLink, quest_index: u32) {
        let mut session = self.take_session(link);
        if session.running.is_some() {
            debug!(player = link.player_id(), "a dialogue is running: the quest info has to wait");
            self.end_turn(link, session);
            return;
        }
        // The registry borrow must end before a script runs (scripts borrow the same context).
        let quest_name = self.engine.registry().quest_name(quest_index).map(str::to_string);
        if let (Some((true, states)), Some(quest_name)) = (self.player_states(link), quest_name) {
            match states.get(&quest_name).copied() {
                Some(state) => self.run_event_script(&mut session, link, QuestEvent::Info, &quest_name, state),
                None => warn!(player = link.player_id(), quest_index, "quest info of a quest the player is not in"),
            }
        }
        self.end_turn(link, session);
    }

    /// The player left the game: whatever was running for them is dropped.
    pub fn disconnect(&mut self, player_id: u32) {
        self.sessions.remove(&player_id);
        self.timers.clear_player(player_id);
        self.targets.clear_player(player_id);
    }

    /// How long the quest thread may sleep before a timer is due; `None` when there is no timer.
    pub fn wait_until_next_timer(&self) -> Option<std::time::Duration> {
        let now = std::time::Instant::now();
        let target_wait = (!self.targets.is_empty()).then(|| self.next_target_check.saturating_duration_since(now));
        match (self.timers.wait_until_next(now), target_wait) {
            (Some(timer), Some(target)) => Some(timer.min(target)),
            (timer, target) => timer.or(target),
        }
    }

    /// Runs the timers that came due (original `quest_timer_event`): the `timer` scripts of their quests.
    pub fn fire_due_timers(&mut self) {
        let now = std::time::Instant::now();
        if !self.targets.is_empty() && now >= self.next_target_check {
            self.next_target_check = now + TARGET_CHECK_INTERVAL;
            self.check_targets();
        }
        for due in self.timers.take_due(now) {
            let mut session = self.take_session(&due.link);
            if session.running.is_some() {
                // The player is in a dialogue: the timer waits a moment.
                self.timers.retry_later(&due, now);
                self.end_turn(&due.link, session);
                continue;
            }
            match self.player_states(&due.link) {
                None => self.timers.clear_player(due.player_id),
                Some((true, states)) => {
                    if let Some(npc) = self.engine.script_index().npc(due.script_vnum) {
                        self.handle_event(&mut session, &due.link, npc, QuestEvent::Timer, &states);
                    }
                }
                Some((false, _)) => {}
            }
            self.end_turn(&due.link, session);
        }
    }

    fn take_session(&mut self, link: &PlayerLink) -> DialogueSession {
        {
            // A turn that was cut short by a panic must not leave its settings behind.
            let mut context = self.engine.context().borrow_mut();
            context.link = Some(link.clone());
            context.suppress_pages = false;
            context.script.clear();
        }
        self.sessions.remove(&link.player_id()).unwrap_or_default()
    }

    /// Keeps the session and lets go of the player: between two turns nothing refers to the player's connection.
    fn end_turn(&mut self, link: &PlayerLink, session: DialogueSession) {
        {
            let mut context = self.engine.context().borrow_mut();
            context.link = None;
            context.suppress_pages = false;
            context.item = None;
        }
        self.apply_timer_requests(link);
        self.apply_target_requests(link);
        self.sessions.insert(link.player_id(), session);
    }

    /// Applies the targets the scripts of this turn created or deleted, and tells the client.
    fn apply_target_requests(&mut self, link: &PlayerLink) {
        let requests = std::mem::take(&mut self.engine.context().borrow_mut().target_requests);
        for request in requests {
            let packets = match request {
                TargetRequest::Create { quest_name, name, kind, map_index, description, visible } => self.targets.create(link.clone(), &quest_name, &name, kind, map_index, &description, visible),
                TargetRequest::Delete { quest_name, name } => self.targets.delete(link.player_id(), &quest_name, name.as_deref()),
            };
            for packet in packets {
                link.send_packet(packet);
            }
        }
        self.next_target_check = std::time::Instant::now();
    }

    /// Once a second: the arrows follow their characters, arriving fires `arrive`, a vanished character fires `die`
    /// (original `target_event`).
    fn check_targets(&mut self) {
        struct Observation {
            id: i32,
            player_id: u32,
            quest_name: String,
            name: String,
            link: PlayerLink,
            reached: bool,
            gone: bool,
            moved_to: Option<(i32, i32)>,
        }
        let mut observations = Vec::new();
        for target in self.targets.targets_mut() {
            let kind = target.kind;
            let map_index = target.map_index;
            let observed = target.link.run(move |access| {
                let (x, y, _) = access.character.position();
                if access.regions.map_index_at(x, y) != map_index {
                    return None;
                }
                let place = match kind {
                    TargetKind::Position { x, y } => Some((x, y)),
                    TargetKind::Character { vid } => access.character_position(vid).filter(|(_, _, map)| *map == map_index).map(|(x, y, _)| (x, y)),
                };
                Some((place, (x, y)))
            });
            match observed {
                // The player is gone: its targets end with the connection (`disconnect` clears them).
                None => {}
                // On another map the target waits.
                Some(None) => {}
                Some(Some((Some(place), player))) => {
                    let moved = target.last_sent_position != Some(place);
                    if moved {
                        target.last_sent_position = Some(place);
                    }
                    observations.push(Observation {
                        id: target.id,
                        player_id: target.player_id,
                        quest_name: target.quest_name.clone(),
                        name: target.name.clone(),
                        link: target.link.clone(),
                        reached: crate::mob_ai::distance(player, place) <= ARRIVE_DISTANCE_UNITS,
                        gone: false,
                        moved_to: (moved && target.visible).then_some(place),
                    });
                }
                Some(Some((None, _))) => observations.push(Observation { id: target.id, player_id: target.player_id, quest_name: target.quest_name.clone(), name: target.name.clone(), link: target.link.clone(), reached: false, gone: true, moved_to: None }),
            }
        }
        for observation in observations {
            if let Some((x, y)) = observation.moved_to {
                observation.link.send_packet(targets::update_packet(observation.id, x, y));
            }
            if observation.reached {
                self.run_target_event(&observation.link, &observation.quest_name, &observation.name, "arrive");
            }
            if observation.gone {
                self.run_target_event(&observation.link, &observation.quest_name, &observation.name, "die");
                for packet in self.targets.delete(observation.player_id, &observation.quest_name, Some(&observation.name)) {
                    observation.link.send_packet(packet);
                }
            }
        }
    }

    /// Original `NPC::OnTarget`: the `target` script of the quest whose label is `<target name>.<verb>` runs.
    fn run_target_event(&mut self, link: &PlayerLink, quest_name: &str, target_name: &str, verb: &str) -> bool {
        let mut session = self.take_session(link);
        let handled = self.target_event_in_session(&mut session, link, quest_name, target_name, verb);
        self.end_turn(link, session);
        handled
    }

    fn target_event_in_session(&self, session: &mut DialogueSession, link: &PlayerLink, quest_name: &str, target_name: &str, verb: &str) -> bool {
        // A player in a dialogue is not interrupted (the check comes again a second later).
        if session.running.is_some() {
            return false;
        }
        let Some((true, states)) = self.player_states(link) else { return false };
        let Some(&state) = states.get(quest_name) else { return false };
        let Some(quest_index) = self.engine.registry().quest_index(quest_name) else { return false };
        let Some(npc) = self.engine.script_index().npc(NO_TARGET_VNUM) else { return false };
        let script = npc
            .argument_scripts(QuestEvent::Target, quest_index, state)
            .iter()
            .find(|script| script.argument.starts_with(target_name) && script.argument.split_once('.').is_some_and(|(_, label_verb)| label_verb == verb) && (script.when_condition.is_empty() || self.is_script_true(&script.when_condition)))
            .map(|script| script.script.clone());
        match script {
            Some(code) => {
                self.execute(session, link, quest_name, state, &code);
                true
            }
            None => false,
        }
    }

    /// Applies the timers the scripts of this turn set or cleared.
    fn apply_timer_requests(&mut self, link: &PlayerLink) {
        let requests = std::mem::take(&mut self.engine.context().borrow_mut().timer_requests);
        let now = std::time::Instant::now();
        for request in requests {
            match request {
                TimerRequest::Set { name, seconds, looping } => {
                    // A named timer runs the scripts of the folder of that name; an unnamed one those without a target.
                    let script_vnum = if name.is_empty() { NO_TARGET_VNUM } else { self.engine.script_index().vnum_of_script_name(&name).unwrap_or(NO_TARGET_VNUM) };
                    self.timers.set(link.clone(), &name, script_vnum, seconds, looping, now);
                }
                TimerRequest::Clear { name } => self.timers.clear(link.player_id(), &name),
            }
        }
    }

    /// Resumes a script that waits for `expected` with the answer `arguments`.
    fn answer(&mut self, link: &PlayerLink, expected: Suspension, arguments: Vec<Value>) {
        let mut session = self.take_session(link);
        match session.running.take() {
            Some(mut running) if running.suspension == expected => {
                session.answered = true;
                if self.run_state(&mut session, link, &mut running, arguments) {
                    session.running = Some(running);
                } else {
                    self.end_running(&mut session, link, running);
                }
            }
            other => {
                warn!(player = link.player_id(), expected = ?expected, "an answer came but the script waits for something else");
                session.running = other;
            }
        }
        self.end_turn(link, session);
    }

    /// Whether the quests of the player have arrived, and the quests he is in with their states.
    fn player_states(&self, link: &PlayerLink) -> Option<(bool, BTreeMap<String, i32>)> {
        link.run(|access| {
            let states: BTreeMap<String, i32> = access.character.quests.started_quests().map(|(name, state)| (name.to_string(), state)).collect();
            (access.character.quests.is_loaded(), states)
        })
    }

    /// Original `NPC::HandleReceiveAllEvent`: every quest that listens to `event` runs its script for the state the
    /// player is in (or its start script when he is not in it). With `must_not_wait` a script that asks something
    /// of the player is cut off (original `HandleReceiveAllNoWaitEvent`: login scripts have nobody to talk to).
    fn receive_all(&self, session: &mut DialogueSession, link: &PlayerLink, npc: &NpcScripts, event: QuestEvent, states: &BTreeMap<String, i32>, must_not_wait: bool) {
        let mut to_run: Vec<(String, i32, String)> = Vec::new();
        {
            let registry = self.engine.registry();
            for (quest_index, scripts_by_state) in npc.plain_scripts_of(event) {
                let Some(quest_name) = registry.quest_name(quest_index) else { continue };
                let state = states.get(quest_name).copied().unwrap_or(START_STATE_INDEX);
                if let Some(script) = scripts_by_state.get(&state) {
                    to_run.push((quest_name.to_string(), state, script.clone()));
                }
            }
        }
        self.engine.context().borrow_mut().suppress_pages = must_not_wait;
        for (quest_name, state, script) in to_run {
            self.execute(session, link, &quest_name, state, &script);
            if let Some(stuck) = session.running.take() {
                if must_not_wait {
                    warn!(quest = %stuck.quest_name, "QUEST NOT END RUNNING on login");
                    self.end_running(session, link, stuck);
                } else {
                    session.running = Some(stuck);
                    break;
                }
            }
        }
    }

    fn click_in_session(&self, session: &mut DialogueSession, link: &PlayerLink, npc_vid: u32, npc_vnum: u32) -> bool {
        // A new click replaces a dialogue the player abandoned (the client sends nothing when its window is closed).
        if session.running.take().is_some() {
            debug!(player = link.player_id(), "a new click replaces the running dialogue");
        }
        let Some((loaded, states)) = link.run(|access| {
            let states: BTreeMap<String, i32> = access.character.quests.started_quests().map(|(name, state)| (name.to_string(), state)).collect();
            (access.character.quests.is_loaded(), states)
        }) else {
            return false;
        };
        if !loaded {
            link.send_packet(chat::chat_packet(chat::CHAT_TYPE_INFO, 0, 0, QUESTS_NOT_LOADED_LINE));
            return false;
        }
        // A quest that sent the player to this character gets the click first (original `GetTargetInfo` + `OnTarget`).
        let target = self.targets.find_by_character(link.player_id(), npc_vid).map(|(quest, name)| (quest.to_string(), name.to_string()));
        if let Some((quest_name, target_name)) = target
            && self.target_event_in_session(session, link, &quest_name, &target_name, "click")
        {
            return true;
        }
        let Some(npc) = self.engine.script_index().npc(npc_vnum) else { return false };
        if npc.has_chat() && self.start_chat_menu(session, link, npc, &states) {
            return true;
        }
        self.handle_event(session, link, npc, QuestEvent::Click, &states)
    }

    /// Original `NPC::OnChat`: the scripts whose condition holds become the entries of a menu.
    fn start_chat_menu(&self, session: &mut DialogueSession, link: &PlayerLink, npc: &NpcScripts, states: &BTreeMap<String, i32>) -> bool {
        let registry = self.engine.registry();
        let mut labels: Vec<String> = Vec::new();
        let mut choices: Vec<ChatChoice> = Vec::new();
        for (quest_index, scripts_by_state) in npc.argument_scripts_of(QuestEvent::Chat) {
            let Some(quest_name) = registry.quest_name(quest_index) else { continue };
            // A quest the player has started offers the scripts of its state; any other offers its start state.
            let state = match states.get(quest_name) {
                Some(&state) => state,
                None if scripts_by_state.contains_key(&START_STATE_INDEX) => START_STATE_INDEX,
                None => continue,
            };
            for script in scripts_by_state.get(&state).map_or(&[][..], Vec::as_slice) {
                if script.when_condition.is_empty() || self.is_script_true(&script.when_condition) {
                    labels.push(self.script_to_string(&script.argument));
                    choices.push(ChatChoice { quest_name: quest_name.to_string(), state, script: script.script.clone() });
                }
            }
        }
        drop(registry);
        if choices.is_empty() {
            return false;
        }
        labels.push(CHAT_MENU_CLOSE_LABEL.to_string());
        let mut page = Vec::new();
        self.append_question(&mut page, labels.iter().map(|label| label.as_bytes()));
        {
            let mut context = self.engine.context().borrow_mut();
            context.script.extend(page);
        }
        session.answered = false;
        session.running = Some(RunningQuest { thread: None, suspension: Suspension::Select { entries: choices.len() + 1 }, quest_name: CHAT_MENU_QUEST_NAME.to_string(), initial_state: 0, current_state: 0, chat_choices: choices, presentation: QuestPresentation::default(), state_changes: Vec::new() });
        self.send_page(session, link);
        true
    }

    fn select_in_session(&self, session: &mut DialogueSession, link: &PlayerLink, selection: usize) {
        let Some(mut running) = session.running.take() else {
            warn!(player = link.player_id(), "wrong quest select request: nothing is running");
            return;
        };
        if !matches!(running.suspension, Suspension::Select { .. }) {
            warn!(player = link.player_id(), "wrong quest select request: the script waits for something else");
            session.running = Some(running);
            return;
        }
        session.answered = true;
        if running.chat_choices.is_empty() {
            // A plain `select(...)` of a script: the answer counts from 1.
            if self.run_state(session, link, &mut running, vec![Value::Number((selection + 1) as f64)]) {
                session.running = Some(running);
            } else {
                self.end_running(session, link, running);
            }
            return;
        }
        // A chat menu: the entry runs its own script, the closing entry ends the dialogue.
        let Some(choice) = running.chat_choices.into_iter().nth(selection) else {
            self.go_to_end(session, link);
            return;
        };
        self.execute(session, link, &choice.quest_name, choice.state, &choice.script);
    }

    /// Original `NPC::HandleEvent`: the scripts of the quests the player is in run, and the quests the player
    /// could start offer their start script.
    fn handle_event(&self, session: &mut DialogueSession, link: &PlayerLink, npc: &NpcScripts, event: QuestEvent, states: &BTreeMap<String, i32>) -> bool {
        let mut to_run: Vec<(String, i32, String)> = Vec::new();
        {
            let registry = self.engine.registry();
            let mut matched = Vec::new();
            let mut started = Vec::new();
            for (quest_index, scripts_by_state) in npc.plain_scripts_of(event) {
                let Some(quest_name) = registry.quest_name(quest_index) else { continue };
                match states.get(quest_name) {
                    Some(state) => {
                        if let Some(script) = scripts_by_state.get(state) {
                            matched.push((quest_name.to_string(), *state, script.clone()));
                        }
                    }
                    None => {
                        if let Some(script) = scripts_by_state.get(&START_STATE_INDEX) {
                            started.push((quest_name.to_string(), START_STATE_INDEX, script.clone()));
                        }
                    }
                }
            }
            to_run.extend(matched);
            to_run.extend(started);
        }
        let handled = !to_run.is_empty();
        for (quest_name, state, script) in to_run {
            self.execute(session, link, &quest_name, state, &script);
            // A script that waits for the player holds the dialogue; the others have to wait for their turn.
            if session.running.is_some() {
                break;
            }
        }
        handled
    }

    /// Original `ExecuteQuestScript`: starts a script of a quest in a state.
    fn execute(&self, session: &mut DialogueSession, link: &PlayerLink, quest_name: &str, state: i32, code: &str) {
        let lua = self.engine.lua();
        let chunk = match lua.load(code.as_bytes(), quest_name) {
            Ok(chunk) => chunk,
            Err(error) => {
                warn!(quest = quest_name, error = %describe_error(&error), "a quest script does not compile");
                return;
            }
        };
        // The player counts as being in the quest from now on (original `PC::SetQuest`).
        if quest_name != CHAT_MENU_QUEST_NAME {
            let name = quest_name.to_string();
            link.run(move |access| access.character.quests.set_quest_state(&name, state));
        }
        session.answered = false;
        let presentation = session.presentations.remove(quest_name).unwrap_or_default();
        let mut running = RunningQuest { thread: Some(lua.spawn(&chunk)), suspension: Suspension::Pause, quest_name: quest_name.to_string(), initial_state: state, current_state: state, chat_choices: Vec::new(), presentation, state_changes: Vec::new() };
        if self.run_state(session, link, &mut running, Vec::new()) {
            session.running = Some(running);
        } else {
            self.end_running(session, link, running);
        }
    }

    /// Original `RunState`: runs the script until it suspends or ends. Returns whether it still waits for the player.
    fn run_state(&self, session: &mut DialogueSession, link: &PlayerLink, running: &mut RunningQuest, arguments: Vec<Value>) -> bool {
        let Some(thread) = running.thread.clone() else { return false };
        {
            let mut context = self.engine.context().borrow_mut();
            context.error = false;
            context.current_quest = running.quest_name.clone();
            context.current_state = running.current_state;
            context.presentation = std::mem::take(&mut running.presentation);
        }
        let outcome = self.engine.lua().resume(&thread, arguments);
        {
            let mut context = self.engine.context().borrow_mut();
            running.current_state = context.current_state;
            running.presentation = std::mem::take(&mut context.presentation);
            running.state_changes.append(&mut context.state_changes);
        }
        match outcome {
            Ok(ResumeOutcome::Yielded(values)) => match self.suspend_request(running, &values) {
                Some(suspension) => {
                    running.suspension = suspension;
                    self.send_page(session, link);
                    true
                }
                None => {
                    warn!(quest = %running.quest_name, "a script suspended itself in a way the quest system does not know");
                    self.engine.context().borrow_mut().error = true;
                    self.go_to_end(session, link);
                    false
                }
            },
            Ok(ResumeOutcome::Finished(_)) => {
                self.go_to_end(session, link);
                false
            }
            Err(error) => {
                warn!(quest = %running.quest_name, state = running.current_state, error = %describe_error(&error), "LUA_ERROR in a quest script");
                self.engine.context().borrow_mut().error = true;
                self.go_to_end(session, link);
                false
            }
        }
    }

    /// Reads what a script yielded (`q.yield(kind, ...)`) and adds the matching markup to the page.
    fn suspend_request(&self, running: &RunningQuest, values: &[Value]) -> Option<Suspension> {
        let kind = values.first()?.to_text()?;
        let mut context = self.engine.context().borrow_mut();
        match &kind[..] {
            b"select" => {
                let Some(Value::Table(entries)) = values.get(1) else { return None };
                let table = entries.borrow();
                let mut texts: Vec<Vec<u8>> = Vec::new();
                for position in 1..=table.length() {
                    match table.get(&Value::Number(position as f64)) {
                        Value::Str(text) => texts.push(text.to_vec()),
                        Value::Number(number) => texts.push(format_number(number).into_bytes()),
                        other => warn!(quest = %running.quest_name, "SELECT wrong data {}", other.type_name()),
                    }
                }
                let entries = texts.len();
                self.append_question(&mut context.script, texts.iter().map(Vec::as_slice));
                Some(Suspension::Select { entries })
            }
            b"wait" => {
                context.script.extend_from_slice(b"[NEXT]");
                Some(Suspension::Pause)
            }
            b"input" => {
                context.script.extend_from_slice(b"[INPUT]");
                Some(Suspension::Input)
            }
            b"select_item" => {
                context.script.extend_from_slice(b"[SELECT_ITEM]");
                Some(Suspension::SelectItem)
            }
            _ => None,
        }
    }

    /// `[QUESTION 1;first|2;second]`: the entries of a choice, numbered from 1.
    fn append_question<'a>(&self, page: &mut Vec<u8>, entries: impl Iterator<Item = &'a [u8]>) {
        page.extend_from_slice(b"[QUESTION ");
        for (index, entry) in entries.enumerate() {
            if index != 0 {
                page.push(b'|');
            }
            page.extend_from_slice(format!("{};", index + 1).as_bytes());
            page.extend_from_slice(entry);
        }
        page.push(b']');
    }

    /// Original `GotoEndState`: the dialogue is over.
    fn go_to_end(&self, session: &mut DialogueSession, link: &PlayerLink) {
        self.engine.context().borrow_mut().script.extend_from_slice(b"[DONE]");
        self.send_page(session, link);
    }

    /// Original `PC::EndRunning`: the quest list is brought up to date, and when the script moved the quest to another
    /// state the state change events run (leave, enter, letter).
    fn end_running(&self, session: &mut DialogueSession, link: &PlayerLink, mut running: RunningQuest) {
        if running.quest_name == CHAT_MENU_QUEST_NAME {
            return;
        }
        let quest_name = running.quest_name.clone();
        let quest_index = self.engine.registry().quest_index(&quest_name).unwrap_or(0);
        let category = self.engine.registry().category(quest_index);
        if let Some(packet) = running.presentation.take_packet(quest_index, category) {
            link.send_packet(packet);
        }
        session.presentations.insert(quest_name.clone(), running.presentation);
        if running.current_state != running.initial_state {
            self.change_state(session, link, &quest_name, running.initial_state, running.current_state);
        }
        // Then the other quests the script moved (original `PC::DoQuestStateChange`).
        for (other_quest, new_state) in std::mem::take(&mut running.state_changes) {
            let name = other_quest.clone();
            let old_state = link.run(move |access| access.character.quests.flag(&format!("{name}.__status"))).unwrap_or(START_STATE_INDEX);
            if old_state != new_state {
                self.change_state(session, link, &other_quest, old_state, new_state);
            }
        }
    }

    /// A quest leaves a state and enters another one: the `leave` script of the old state, the `enter` script of the
    /// new one, and the letter of the new one if no script moved the quest on meanwhile (original `PC::EndRunning`).
    fn change_state(&self, session: &mut DialogueSession, link: &PlayerLink, quest_name: &str, old_state: i32, new_state: i32) {
        self.run_event_script(session, link, QuestEvent::LeaveState, quest_name, old_state);
        let name = quest_name.to_string();
        link.run(move |access| access.character.quests.set_quest_state(&name, new_state));
        self.run_event_script(session, link, QuestEvent::EnterState, quest_name, new_state);
        // A script of the new state may have moved the quest on; the letter only belongs to the state that stays.
        let name = quest_name.to_string();
        if link.run(move |access| access.character.quests.flag(&format!("{name}.__status"))) == Some(new_state) {
            self.run_event_script(session, link, QuestEvent::Letter, quest_name, new_state);
        }
    }

    /// Original `NPC::ExecuteEventScript` on the scripts without a target: the script of `event` for a quest in a state.
    fn run_event_script(&self, session: &mut DialogueSession, link: &PlayerLink, event: QuestEvent, quest_name: &str, state: i32) {
        let Some(quest_index) = self.engine.registry().quest_index(quest_name) else { return };
        let Some(script) = self.engine.script_index().npc(NO_TARGET_VNUM).and_then(|npc| npc.plain_script(event, quest_index, state)) else { return };
        let script = script.to_string();
        self.execute(session, link, quest_name, state, &script);
    }

    /// Original `SendScript`: the page built so far goes to the client.
    fn send_page(&self, session: &mut DialogueSession, link: &PlayerLink) {
        let mut context = self.engine.context().borrow_mut();
        if context.no_send || context.suppress_pages {
            context.no_send = false;
            context.clear_script();
            return;
        }
        if context.script == b"[DONE]" || context.script == b"[NEXT]" {
            let answered = std::mem::take(&mut session.answered);
            // A bare "done" of a script nobody talked to is not worth a window.
            if !answered && context.script == b"[DONE]" && context.skin == SKIN_NORMAL {
                context.clear_script();
                return;
            }
            context.skin = SKIN_NO_WINDOW;
        }
        let packet = script_packet(context.skin, &context.script);
        context.clear_script();
        drop(context);
        link.send_packet(packet);
    }

    /// Whether a condition chunk (`return ...`) holds (original `IsScriptTrue`); a broken one does not.
    fn is_script_true(&self, code: &str) -> bool {
        let lua = self.engine.lua();
        match lua.load(code.as_bytes(), "when").and_then(|chunk| lua.call(&chunk, Vec::new())) {
            Ok(values) => values.first().is_some_and(Value::is_truthy),
            Err(error) => {
                warn!(error = %describe_error(&error), code, "a quest condition failed");
                false
            }
        }
    }

    /// The text an expression like `gameforge.fisher._10_npcChat` evaluates to (original `ScriptToString`).
    fn script_to_string(&self, expression: &str) -> String {
        let lua = self.engine.lua();
        let source = format!("return {expression}");
        match lua.load(source.as_bytes(), "ScriptToString").and_then(|chunk| lua.call(&chunk, Vec::new())) {
            Ok(values) => values.first().and_then(Value::to_text).map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default(),
            Err(error) => {
                warn!(error = %describe_error(&error), expression, "a menu label failed");
                String::new()
            }
        }
    }
}

/// `GC_SCRIPT`: the header, then the page text.
fn script_packet(skin: i32, text: &[u8]) -> Vec<u8> {
    let header = Script { header: game_to_client::SCRIPT, size: (<Script as WireCodec>::WIRE_SIZE + text.len()) as u16, skin: skin as u8, src_size: text.len() as u16 };
    let mut bytes = header.to_wire_bytes();
    bytes.extend_from_slice(text);
    bytes
}
