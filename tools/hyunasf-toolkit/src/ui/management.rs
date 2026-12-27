//! The link between the management pages and `hyunasf_tools::management`: loads the server's state and the characters on
//! background threads, runs one change at a time and keeps what came of it. Draws nothing.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::Result;
use eframe::egui;
use hyunasf_management::requests::{ItemGift, OnlineCharacter};
use hyunasf_management::session::ToolKind;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::management::biologist::BiologistChange;
use hyunasf_tools::management::changes::{CashChange, ChangeMode, ChangeService, Route};
use hyunasf_tools::management::channel::{Channel, ChannelError, ChannelSettings};
use hyunasf_tools::management::database::{DatabaseAddress, with_database};
use hyunasf_tools::management::items::OwnedItem;
use hyunasf_tools::management::placement::ItemEdit;
use hyunasf_tools::management::players::{self, CharacterDetail, CharacterSummary, GameMaster, PopulationCounts, ServerRate};
use hyunasf_tools::management::presence::Presence;
use hyunasf_tools::management::stack::StackSnapshot;

use super::loadable::{Loadable, Refreshed};
use super::widgets::Tone;
use crate::catalog::labels::grouped_number;
use crate::catalog::pending::PendingChanges;

/// How often what is on screen is read again.
const REFRESH_PERIOD: Duration = Duration::from_secs(15);

/// What the database says about the whole game.
pub struct GameFacts {
    pub characters: Vec<CharacterSummary>,
    pub population: PopulationCounts,
    pub game_masters: Vec<GameMaster>,
    pub rates: Vec<ServerRate>,
}

/// The connection the list of the characters in the game is read over. It stays open: the server records the first list
/// of every connection, and the overview is read every few seconds.
type SharedChannel = Arc<Mutex<Option<Channel>>>;

/// What the server changed and the database does not show yet; the threads that load and change share it.
type SharedPending = Arc<Mutex<PendingChanges>>;

fn update_pending(pending: &SharedPending, update: impl FnOnce(&mut PendingChanges)) {
    // Every update leaves the book consistent, so one that panicked elsewhere does no harm.
    update(&mut pending.lock().unwrap_or_else(PoisonError::into_inner));
}

/// Who is in the game, from the running server. A connection that went stale is made anew once; asking for the list
/// again is harmless.
fn read_online(channel: &SharedChannel, paths: &DataPaths) -> Result<Vec<OnlineCharacter>> {
    // A thread that panicked while it held the connection leaves at worst a broken one, which is replaced below.
    let mut channel = channel.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(open) = channel.as_mut()
        && let Ok(characters) = open.characters()
    {
        return Ok(characters);
    }
    *channel = None;
    let mut open = Channel::open(&ChannelSettings::of_stack(paths, ToolKind::Toolkit)?)?;
    let characters = open.characters()?;
    *channel = Some(open);
    Ok(characters)
}

/// Why the running server cannot be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelProblem {
    /// Closed, as the operator left it; otherwise something is wrong with it.
    pub is_closed: bool,
    pub text: String,
}

/// The state of the game at one moment.
pub struct Overview {
    pub stack: StackSnapshot,
    /// Or why the database could not be read.
    pub facts: Result<GameFacts, String>,
    /// The characters in the game, when the management channel is open.
    pub online: Result<Vec<OnlineCharacter>, ChannelProblem>,
    pub map_names: BTreeMap<i64, String>,
}

impl Overview {
    fn load(paths: &DataPaths, channel: &SharedChannel, pending: &SharedPending) -> Result<Self> {
        let stack = StackSnapshot::take();
        let facts = with_database(&DatabaseAddress::of_stack(paths)?, async |database| {
            Ok(GameFacts {
                characters: players::list_characters(database, &stack).await?,
                population: players::count_population(database).await?,
                game_masters: players::list_game_masters(database).await?,
                rates: players::list_rates(database).await?,
            })
        });
        let online = read_online(channel, paths).map_err(|error| ChannelProblem { is_closed: matches!(error.downcast_ref(), Some(ChannelError::Closed(_))), text: format!("{error:#}") });
        let mut facts = facts.map_err(|error| format!("{error:#}"));
        if let Ok(facts) = &mut facts {
            update_pending(pending, |pending| facts.characters.iter_mut().for_each(|character| pending.update_summary(character)));
        }
        if let (Ok(facts), Ok(online)) = (&mut facts, &online) {
            for character in &mut facts.characters {
                character.presence = presence_in(online, character);
            }
        }
        Ok(Self { facts, online, map_names: players::load_map_names(paths)?, stack })
    }

    pub fn characters(&self) -> &[CharacterSummary] {
        self.facts.as_ref().map_or(&[], |facts| &facts.characters)
    }

    /// Changes go to the running server, so a character in the game can be changed too.
    pub fn is_channel_open(&self) -> bool {
        self.online.is_ok()
    }

    /// The character as the running server has it; `None` when it is not in the game or the server cannot be asked.
    pub fn in_game(&self, character_id: u32) -> Option<&OnlineCharacter> {
        self.online.as_ref().ok()?.iter().find(|character| character.player_id == character_id)
    }
}

/// The presence of a character's account, given who the running server has in the game.
fn presence_in(online: &[OnlineCharacter], character: &CharacterSummary) -> Presence {
    let is_listed = online.iter().any(|online| online.account_id == character.account_id);
    if is_listed { character.presence.listed_by_server() } else { character.presence }
}

/// A change the user confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    GiveItem { character_id: u32, gift: ItemGift, item_name: String },
    RemoveItem { character_id: u32, item_id: u32, item_name: String },
    EditItem { character_id: u32, item_id: u32, edit: ItemEdit, item_name: String },
    /// `None` leaves an amount as it is.
    SetMoney { character_id: u32, gold: Option<u32>, cheque: Option<u32> },
    SetCash { character_id: u32, change: CashChange },
    SetBiologist { character_id: u32, change: BiologistChange },
    SetBlocked { character_id: u32, blocked: bool },
    Kick { character_id: u32 },
    Announce { text: String },
}

impl Change {
    /// Makes the change; returns the sentence that tells the user.
    fn apply(self, paths: &DataPaths, pending: &SharedPending) -> Result<String> {
        let service = ChangeService::of_stack(paths, ToolKind::Toolkit)?;
        let sentence = match self {
            Self::GiveItem { character_id, gift, item_name } => {
                let given = service.give_item(character_id, &gift, ChangeMode::Apply)?;
                let count = if given.count > 1 { format!("{} × ", given.count) } else { String::new() };
                format!("{} karakterine {count}{item_name} verildi. {}", given.character, given.note)
            }
            Self::RemoveItem { character_id, item_id, item_name } => {
                let removed = service.remove_item(character_id, item_id, ChangeMode::Apply)?;
                if removed.route == Route::Channel {
                    update_pending(pending, |pending| pending.item_was_removed(item_id));
                }
                format!("{item_name} silindi.")
            }
            Self::EditItem { character_id, item_id, edit, item_name } => {
                let edited = service.edit_item(character_id, item_id, &edit, ChangeMode::Apply)?;
                if edit.count.is_some() { format!("{item_name} adedi güncellendi: {}.", edited.count) } else { format!("{item_name} güncellendi.") }
            }
            Self::SetCash { character_id, change } => {
                let changed = service.change_cash(character_id, change, ChangeMode::Apply)?;
                format!("EP güncellendi: {}.", grouped_number(changed.new_cash))
            }
            Self::SetBiologist { character_id, change } => {
                service.set_biologist(character_id, &change, ChangeMode::Apply)?;
                "Biyolog güncellendi.".to_string()
            }
            Self::SetMoney { character_id, gold, cheque } => {
                let change = service.set_money(character_id, gold, cheque, ChangeMode::Apply)?;
                if change.route == Route::Channel {
                    update_pending(pending, |pending| pending.money_was_set(character_id, change.new_gold, change.new_cheque));
                }
                format!("Para miktarı güncellendi: {} Yang, {} Won.", grouped_number(change.new_gold), grouped_number(change.new_cheque))
            }
            Self::SetBlocked { character_id, blocked } => {
                let change = service.set_account_blocked(character_id, blocked, ChangeMode::Apply)?;
                format!("{} {}", if blocked { "Hesap engellendi." } else { "Hesabın engeli kalktı." }, change.note)
            }
            Self::Kick { character_id } => format!("{} oyundan atıldı.", service.kick(character_id, ChangeMode::Apply)?),
            Self::Announce { text } => match service.announce(&text, ChangeMode::Apply)? {
                Some(0) => "Duyuruldu, ama oyunda kimse yoktu.".to_string(),
                reached => format!("Duyuruldu: {} karakter gördü.", reached.unwrap_or(0)),
            },
        };
        Ok(sentence.trim_end().to_string())
    }
}

pub struct Management {
    paths: DataPaths,
    channel: SharedChannel,
    pending: SharedPending,
    pub overview: Refreshed<Arc<Overview>>,
    /// The opened character.
    character_id: Option<u32>,
    pub character: Refreshed<Arc<CharacterDetail>>,
    running_change: Option<Loadable<String>>,
    /// What came of the last change, until it is dismissed.
    pub notice: Option<(Tone, String)>,
}

impl Management {
    pub fn new(paths: DataPaths) -> Self {
        Self { paths, channel: SharedChannel::default(), pending: SharedPending::default(), overview: Refreshed::default(), character_id: None, character: Refreshed::default(), running_change: None, notice: None }
    }

    pub fn paths(&self) -> &DataPaths {
        &self.paths
    }

    /// Takes what the threads finished; call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.overview.poll();
        self.character.poll();
        let Some(change) = &mut self.running_change else { return };
        change.poll();
        self.notice = Some(match change {
            Loadable::Loading(_) => return,
            Loadable::Ready(sentence) => (Tone::Success, std::mem::take(sentence)),
            Loadable::Failed(message) => (Tone::Danger, std::mem::take(message)),
        });
        self.running_change = None;
        self.refresh(ctx);
    }

    /// Keeps the overview fresh while a page shows it.
    pub fn keep_overview_fresh(&mut self, ctx: &egui::Context) {
        if self.overview.is_due(REFRESH_PERIOD) {
            self.start_overview(ctx);
        }
        ctx.request_repaint_after(REFRESH_PERIOD);
    }

    /// Shows `character_id` and keeps it fresh.
    pub fn keep_character_fresh(&mut self, ctx: &egui::Context, character_id: u32) {
        if self.character_id != Some(character_id) {
            self.character_id = Some(character_id);
            self.character.clear();
        }
        if self.character.is_due(REFRESH_PERIOD) {
            self.start_character(ctx);
        }
        ctx.request_repaint_after(REFRESH_PERIOD);
    }

    /// Reads everything again now.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        self.start_overview(ctx);
        self.start_character(ctx);
    }

    fn start_overview(&mut self, ctx: &egui::Context) {
        let (paths, channel, pending) = (self.paths.clone(), Arc::clone(&self.channel), Arc::clone(&self.pending));
        self.overview.start(ctx, move || Overview::load(&paths, &channel, &pending).map(Arc::new));
    }

    fn start_character(&mut self, ctx: &egui::Context) {
        let Some(character_id) = self.character_id else { return };
        let (paths, pending) = (self.paths.clone(), Arc::clone(&self.pending));
        self.character.start(ctx, move || {
            let stack = StackSnapshot::take();
            let mut character = with_database(&DatabaseAddress::of_stack(&paths)?, async |database| players::load_character(database, &stack, character_id).await)?;
            update_pending(&pending, |pending| pending.update_detail(&mut character));
            Ok(Arc::new(character))
        });
    }

    /// Is the account in the game? The running server's word counts when it can be asked.
    pub fn presence_of(&self, character: &CharacterSummary) -> Presence {
        let online = self.overview.value().and_then(|overview| overview.online.as_ref().ok());
        online.map_or(character.presence, |online| presence_in(online, character))
    }

    /// Why nothing of the character may be changed right now; `None` when it may.
    pub fn refusal(&self, character: &CharacterSummary) -> Option<String> {
        if self.is_channel_open() { None } else { character.presence.refusal() }
    }

    /// The same for one of its items: the storage of the account is not reached over the channel.
    pub fn item_refusal(&self, character: &CharacterSummary, item: &OwnedItem) -> Option<String> {
        if item.place.is_storage() { self.stored_refusal(character) } else { self.refusal(character) }
    }

    /// The same for what is always changed in the database (editing an item, the biologist).
    pub fn stored_refusal(&self, character: &CharacterSummary) -> Option<String> {
        self.presence_of(character).refusal()
    }

    pub fn is_channel_open(&self) -> bool {
        self.overview.value().is_some_and(|overview| overview.is_channel_open())
    }

    pub fn is_changing(&self) -> bool {
        self.running_change.is_some()
    }

    /// Starts a change; one at a time (the pages disable their buttons meanwhile).
    pub fn apply(&mut self, ctx: &egui::Context, change: Change) {
        if self.is_changing() {
            return;
        }
        self.notice = None;
        let (paths, pending) = (self.paths.clone(), Arc::clone(&self.pending));
        self.running_change = Some(Loadable::spawn(ctx, move || change.apply(&paths, &pending)));
    }
}
