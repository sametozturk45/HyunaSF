//! The connection to the game servers, on its own thread. The window thread must never wait for the network, so
//! the whole session (auth core, channel core, character selection, the game phase) runs on a small async runtime
//! here; the two sides talk through channels: [`NetworkCommand`]s go in, [`NetworkEvent`]s come out.

use std::net::Ipv4Addr;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use hyunasf_client::chest::ChestRequest;
use hyunasf_client::events::{ItemPlace, QuickSlotContent, ServerEvent};
use hyunasf_client::party::PartyRequest;
use hyunasf_client::session::{DRAGON_SOUL_REFINE_CELL_COUNT, DragonSoulRefinement, PlayedCharacter, QUEST_INFO_BUTTON_BIT, SelectPhaseInfo};
use hyunasf_client::storage::StorageRequest;
use hyunasf_client::trade::TradeRequest;
use hyunasf_client::transport::ServerConnection;
use hyunasf_protocol::generated::constants::{FUNC_COMBO, FUNC_MOVE, FUNC_SKILL, FUNC_WAIT};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::player_movement::MovementReport;
use super::world_state::{SKILL_MOVING_FLAG, SKILL_PASS_COUNT_MASK};

/// Where the servers are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub auth_port: u16,
    pub channel_port: u16,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub login: String,
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    /// Leaves the password out: what is printed ends up in logs.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Credentials").field("login", &self.login).finish_non_exhaustive()
    }
}

/// The code that allows a character of the account to be deleted.
#[derive(Clone, PartialEq, Eq)]
pub struct DeletionCode(pub String);

impl std::fmt::Debug for DeletionCode {
    /// Leaves the code out, like the password of [`Credentials`].
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("DeletionCode").finish_non_exhaustive()
    }
}

/// What the game asks of the network thread.
#[derive(Debug, Clone, PartialEq)]
pub enum NetworkCommand {
    /// Select phase: play the character in this slot.
    SelectCharacter { slot: u8 },
    /// Select phase: delete the character in this slot for good.
    DeleteCharacter { slot: u8, code: DeletionCode },
    /// Game phase: where the played character is.
    ReportMovement(MovementReport),
    /// Game phase: say something, or give a `/command`, in the chat of this kind (`CHAT_TYPE_*`).
    Say { kind: u8, text: String },
    /// Game phase: say something to the player `name` alone; the text is in the encoding of the server's locale files.
    Whisper { name: String, text: Vec<u8> },
    /// Game phase: the played character selected somebody (the server answers with a monster's health).
    SelectTarget { vid: u32 },
    /// Game phase: the played character, standing at this place, starts the combo step with this motion number.
    /// Everybody in sight sees the swing.
    SwingCombo { motion_name: u8, x: i32, y: i32, rotation: u8 },
    /// Game phase: a swing of the played character connected with this one; the server works out the damage.
    Hit { victim_vid: u32 },
    /// Game phase: the played character starts this skill on this one (0: on nobody).
    UseSkill { skill_vnum: u32, target_vid: u32 },
    /// Game phase: the played character, standing at this place, plays the skill motion with this index (counted
    /// from the first skill motion). Everybody in sight sees it. `pass_count` says how often the motion's repeated
    /// part is gone through, 0 leaves it to the motion.
    ShowSkillMotion { motion_index: u8, pass_count: u8, allows_moving: bool, x: i32, y: i32, rotation: u8 },
    /// Game phase: the skill the played character is using connected with this one.
    HitWithSkill { skill_vnum: u8, victim_vid: u32 },
    /// Game phase: the played character draws its bow at this one, who stands at this place: the next arrow is for it.
    AimArrow { target_vid: u32, x: i32, y: i32 },
    /// Game phase: the arrow leaves the string; the server works out the damage of whoever it was aimed at.
    ShootArrow,
    /// Game phase: the skill the played character is using flies at this one, who stands at this place.
    ShootSkill { skill_vnum: u8, target_vid: u32, x: i32, y: i32 },
    /// Game phase: the played character picks this ground item up.
    PickUpItem { item_vid: u32 },
    /// Game phase: use the item at this place (wear it, take it off, drink it).
    UseItem { place: ItemPlace },
    /// Game phase: move `count` of the stack at `from` to `to` (zero: the whole stack).
    MoveItem { from: ItemPlace, to: ItemPlace, count: u16 },
    /// Game phase: use the item at `place` on the item at `target`.
    UseItemOnItem { place: ItemPlace, target: ItemPlace },
    /// Game phase: throw `count` of the item at this place onto the ground (zero: the whole stack).
    DropItem { place: ItemPlace, count: u16 },
    /// Game phase: throw the item at this place away for good.
    DestroyItem { place: ItemPlace },
    /// Game phase: refine the dragon stones that lie in these cells of the refining window.
    RefineDragonSoul { refinement: DragonSoulRefinement, cells: [Option<ItemPlace>; DRAGON_SOUL_REFINE_CELL_COUNT] },
    /// Game phase: the player closed the window that refines dragon stones.
    CloseDragonSoulRefinement,
    /// Game phase: buy what lies in this cell of the open shop.
    BuyFromShop { cell: u8 },
    /// Game phase: sell `count` of the item in this cell of the inventory window to the shopkeeper.
    SellToShop { cell: u16, count: u16 },
    /// Game phase: the player left the shop.
    LeaveShop,
    /// Game phase: something about a trade with another player (laying an item on its table leaves the item where it is).
    Trade(TradeRequest),
    /// Game phase: put an item into a storage of the account, take one out or move it in there.
    Storage(StorageRequest),
    /// Game phase: ask what is in a chest, or for several of them to be opened.
    Chest(ChestRequest),
    /// Game phase: something about the party of the character.
    Party(PartyRequest),
    /// Game phase: put this into the slot `position` of the quick slot bar.
    SetQuickSlot { position: u8, content: QuickSlotContent },
    /// Game phase: empty the slot `position` of the quick slot bar.
    ClearQuickSlot { position: u8 },
    /// Game phase: let two slots of the quick slot bar change places.
    SwapQuickSlots { first: u8, second: u8 },
    /// Game phase: the played character, standing near enough, clicked this NPC to talk to it (the quests of the
    /// NPC answer, or it opens its shop).
    ClickActor { vid: u32 },
    /// Game phase: answer the page a quest's talk is at with this number (an entry of a choice, or "go on").
    AnswerQuest { answer: u8 },
    /// Game phase: hand the text a quest asked for to it.
    HandQuestText { text: String },
    /// Game phase: ask the quest the server knows by this number what it is about (a click on it in the quest
    /// list).
    AskAboutQuest { index: u16 },
}

impl NetworkCommand {
    /// The items of the character the command does something with, by their places.
    pub fn item_places(&self) -> Vec<ItemPlace> {
        match self {
            Self::UseItem { place } | Self::DropItem { place, .. } | Self::DestroyItem { place } => vec![*place],
            Self::MoveItem { from, to, .. } => vec![*from, *to],
            Self::UseItemOnItem { place, target } => vec![*place, *target],
            Self::Storage(StorageRequest::PutIn { place, .. } | StorageRequest::TakeOut { place, .. }) => vec![*place],
            Self::Chest(ChestRequest::Open { place, .. }) => vec![*place],
            _ => Vec::new(),
        }
    }
}

/// What the network thread tells the game, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum NetworkEvent {
    /// The account was accepted and these are its characters.
    CharacterList(SelectPhaseInfo),
    /// The answer to [`NetworkCommand::DeleteCharacter`]: whether the slot is empty now.
    CharacterDeletion { slot: u8, is_deleted: bool },
    /// The selected character is loaded and about to enter the game.
    CharacterSelected(PlayedCharacter),
    /// A packet of the loading or game phase.
    Server(ServerEvent),
    /// The server sends the character to another place; a new [`NetworkEvent::CharacterSelected`] follows once
    /// the character is loaded there.
    Warping,
    /// The session is over; the text says why (a refused login, a lost connection).
    Ended { reason: String },
}

/// The game's end of the connection.
pub struct NetworkLink {
    commands: UnboundedSender<NetworkCommand>,
    events: Receiver<NetworkEvent>,
    /// Kept so the thread is not detached silently; it ends when the link is dropped (the command channel closes).
    _thread: JoinHandle<()>,
}

impl NetworkLink {
    /// Starts the network thread and the login of `credentials` at `address`. Nothing here waits for the network.
    pub fn connect(address: ServerAddress, credentials: Credentials) -> Result<Self> {
        let (command_sender, command_receiver) = unbounded_channel();
        let (event_sender, event_receiver) = channel();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().context("ağ çalışma zamanı kurulamadı")?;
        let thread = std::thread::Builder::new()
            .name("network".to_string())
            .spawn(move || {
                let outcome = runtime.block_on(run_session(&address, &credentials, command_receiver, &event_sender));
                let reason = match outcome {
                    Ok(()) => "bağlantı kapatıldı".to_string(),
                    Err(error) => format!("{error:#}"),
                };
                // The game may already be gone; then nobody needs to know.
                let _ = event_sender.send(NetworkEvent::Ended { reason });
            })
            .context("ağ iş parçacığı başlatılamadı")?;
        Ok(Self { commands: command_sender, events: event_receiver, _thread: thread })
    }

    /// Hands a command to the network thread; commands after the session ended are dropped.
    pub fn send(&self, command: NetworkCommand) {
        let _ = self.commands.send(command);
    }

    /// The next event that already arrived, without waiting (`None` also once the session is over and drained).
    pub fn poll(&self) -> Option<NetworkEvent> {
        self.events.try_recv().ok()
    }
}

/// Human readable reason of a refused login (`LOGIN_FAILURE` status texts of the server).
fn describe_refusal(status: &str) -> String {
    let meaning = match status {
        "NOID" => "böyle bir hesap yok",
        "WRONGPWD" => "şifre yanlış",
        "ALREADY" => "bu hesap şu an başka bir yerde oyunda",
        "BLOCK" => "hesap engellenmiş",
        "FULL" => "sunucu dolu",
        "SHUTDOWN" => "sunucu kapanıyor",
        _ => "sunucu girişi reddetti",
    };
    format!("{meaning} ({status})")
}

fn explain(error: hyunasf_client::error::ClientError) -> anyhow::Error {
    match error {
        hyunasf_client::error::ClientError::LoginRefused(status) => {
            anyhow!("{}", describe_refusal(&status))
        }
        other => anyhow!(other),
    }
}

/// How the stay on one channel core ended.
enum CoreOutcome {
    /// The game closed the link.
    Closed,
    /// The server sent the character to a place hosted at this address (`GC_WARP`).
    Warped { host: String, port: u16 },
}

/// The whole session: the auth login, then one channel core after another (a warp moves the character to a new
/// connection, often on the same core) until either side ends.
async fn run_session(address: &ServerAddress, credentials: &Credentials, mut commands: UnboundedReceiver<NetworkCommand>, events: &Sender<NetworkEvent>) -> Result<()> {
    // 1. Auth core: account name + password -> login key, which every channel core accepts afterwards.
    let mut auth = ServerConnection::connect((address.host.as_str(), address.auth_port)).await.with_context(|| format!("giriş sunucusuna bağlanılamadı ({}:{})", address.host, address.auth_port))?;
    auth.handshake().await.context("giriş sunucusuyla el sıkışma başarısız")?;
    let login_key = auth.authenticate(&credentials.login, &credentials.password).await.map_err(explain)?;
    drop(auth);

    // 2. Channel cores. The first visit asks the player for a character; after a warp the same slot is played.
    let (mut host, mut port) = (address.host.clone(), address.channel_port);
    let mut played_slot = None;
    loop {
        match play_on_core(&host, port, &credentials.login, login_key, &mut played_slot, &mut commands, events).await? {
            CoreOutcome::Closed => return Ok(()),
            CoreOutcome::Warped { host: next_host, port: next_port } => (host, port) = (next_host, next_port),
        }
    }
}

/// One connection to a channel core: login by key, character selection, then the loading and game phases.
async fn play_on_core(host: &str, port: u16, login: &str, login_key: u32, played_slot: &mut Option<u8>, commands: &mut UnboundedReceiver<NetworkCommand>, events: &Sender<NetworkEvent>) -> Result<CoreOutcome> {
    // The game is gone when it no longer listens; every send checks that.
    let emit = |event: NetworkEvent| events.send(event).map_err(|_| anyhow!("oyun kapandı"));

    let mut channel = ServerConnection::connect((host, port)).await.with_context(|| format!("oyun sunucusuna bağlanılamadı ({host}:{port})"))?;
    channel.handshake().await.context("oyun sunucusuyla el sıkışma başarısız")?;
    let select = channel.login_with_key(login, login_key).await.map_err(explain)?;

    let slot = match *played_slot {
        Some(slot) => slot,
        None => {
            emit(NetworkEvent::CharacterList(select))?;
            // Select phase: wait for the player's choice.
            loop {
                match commands.recv().await {
                    Some(NetworkCommand::SelectCharacter { slot }) => break slot,
                    Some(NetworkCommand::DeleteCharacter { slot, code: DeletionCode(code) }) => {
                        let is_deleted = channel.delete_character(slot, &code).await?;
                        emit(NetworkEvent::CharacterDeletion { slot, is_deleted })?;
                    }
                    Some(_) => {}
                    None => return Ok(CoreOutcome::Closed),
                }
            }
        }
    };
    *played_slot = Some(slot);
    let character = channel.select_character(slot).await.map_err(explain)?;
    emit(NetworkEvent::CharacterSelected(character))?;
    channel.request_enter_game().await?;

    // Loading and game phase: relay in both directions.
    let clock = Instant::now();
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(command) => send_command(&mut channel, command, clock.elapsed().as_millis() as u32).await?,
                None => return Ok(CoreOutcome::Closed),
            },
            event = channel.next_event() => match event.context("sunucu bağlantısı koptu")? {
                ServerEvent::Warped { address, port, .. } => {
                    emit(NetworkEvent::Warping)?;
                    return Ok(CoreOutcome::Warped { host: warp_host(address, host), port });
                }
                event => emit(NetworkEvent::Server(event))?,
            },
        }
    }
}

/// The host a warp packet names: its address is an IPv4 address in network byte order kept in a little endian
/// integer; zero means "the core you are on".
fn warp_host(address: i32, current_host: &str) -> String {
    if address == 0 { current_host.to_string() } else { Ipv4Addr::from(address.to_le_bytes()).to_string() }
}

async fn send_command(channel: &mut ServerConnection<TcpStream>, command: NetworkCommand, client_time: u32) -> Result<()> {
    match command {
        NetworkCommand::ReportMovement(MovementReport::Walking { x, y, rotation }) => channel.send_move(FUNC_MOVE as u8, 0, rotation, x, y, client_time).await?,
        NetworkCommand::ReportMovement(MovementReport::Stopped { x, y, rotation }) => channel.send_move(FUNC_WAIT as u8, 0, rotation, x, y, client_time).await?,
        NetworkCommand::Say { kind, text } => channel.send_chat(kind, &text).await?,
        NetworkCommand::Whisper { name, text } => channel.send_whisper(&name, &text).await?,
        NetworkCommand::SelectTarget { vid } => channel.send_target(vid).await?,
        NetworkCommand::SwingCombo { motion_name, x, y, rotation } => channel.send_move(FUNC_COMBO as u8, motion_name, rotation, x, y, client_time).await?,
        // Kind 0 is the plain melee hit (skills send their number).
        NetworkCommand::Hit { victim_vid } => channel.send_attack(0, victim_vid).await?,
        NetworkCommand::UseSkill { skill_vnum, target_vid } => channel.send_use_skill(skill_vnum, target_vid).await?,
        // The function is the skill flag with the motion in its low bits.
        NetworkCommand::ShowSkillMotion { motion_index, pass_count, allows_moving, x, y, rotation } => channel.send_move(FUNC_SKILL as u8 | motion_index, (pass_count & SKILL_PASS_COUNT_MASK) | if allows_moving { SKILL_MOVING_FLAG } else { 0 }, rotation, x, y, client_time).await?,
        NetworkCommand::HitWithSkill { skill_vnum, victim_vid } => channel.send_attack(skill_vnum, victim_vid).await?,
        NetworkCommand::AimArrow { target_vid, x, y } => channel.send_fly_targeting(target_vid, x, y).await?,
        // Kind 0 is the plain arrow (skills send their number).
        NetworkCommand::ShootArrow => channel.send_shoot(0).await?,
        NetworkCommand::ShootSkill { skill_vnum, target_vid, x, y } => {
            channel.send_fly_targeting(target_vid, x, y).await?;
            channel.send_shoot(skill_vnum).await?;
        }
        NetworkCommand::PickUpItem { item_vid } => channel.send_item_pickup(item_vid).await?,
        NetworkCommand::UseItem { place } => channel.send_item_use(place).await?,
        NetworkCommand::MoveItem { from, to, count } => channel.send_item_move(from, to, count).await?,
        NetworkCommand::UseItemOnItem { place, target } => channel.send_item_use_to_item(place, target).await?,
        NetworkCommand::DropItem { place, count } => channel.send_item_drop(place, count).await?,
        NetworkCommand::DestroyItem { place } => channel.send_item_destroy(place).await?,
        NetworkCommand::RefineDragonSoul { refinement, cells } => channel.send_dragon_soul_refine(refinement, cells).await?,
        NetworkCommand::CloseDragonSoulRefinement => channel.send_dragon_soul_refine_close().await?,
        NetworkCommand::BuyFromShop { cell } => channel.send_shop_buy(cell).await?,
        NetworkCommand::SellToShop { cell, count } => channel.send_shop_sell(cell, count).await?,
        NetworkCommand::LeaveShop => channel.send_shop_end().await?,
        NetworkCommand::Trade(request) => channel.send_trade(request).await?,
        NetworkCommand::Storage(request) => channel.send_storage(request).await?,
        NetworkCommand::Chest(request) => channel.send_chest(request).await?,
        NetworkCommand::Party(request) => channel.send_party(request).await?,
        NetworkCommand::SetQuickSlot { position, content } => channel.send_quick_slot_set(position, content).await?,
        NetworkCommand::ClearQuickSlot { position } => channel.send_quick_slot_clear(position).await?,
        NetworkCommand::SwapQuickSlots { first, second } => channel.send_quick_slot_swap(first, second).await?,
        NetworkCommand::ClickActor { vid } => channel.send_click(vid).await?,
        NetworkCommand::AnswerQuest { answer } => channel.send_script_answer(answer).await?,
        NetworkCommand::HandQuestText { text } => channel.send_quest_input(&text).await?,
        NetworkCommand::AskAboutQuest { index } => channel.send_script_button(QUEST_INFO_BUTTON_BIT | u32::from(index)).await?,
        // Only meaningful in the select phase.
        NetworkCommand::SelectCharacter { .. } | NetworkCommand::DeleteCharacter { .. } => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/network.rs"]
mod tests;
