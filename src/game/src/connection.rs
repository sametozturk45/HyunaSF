//! One client connection (original `DESC`): the phase machine and the handshake.
//!
//! Handshake (this build uses the improved packet encryption):
//! 1. the server sends `GC_PHASE(HANDSHAKE)` and `GC_HANDSHAKE(id, server time, delta 0)`;
//! 2. the client echoes `CG_HANDSHAKE`; the server checks that the echoed time plus delta matches its own clock
//!    (within 50 ms) and otherwise answers with a corrected delta (at most [`HANDSHAKE_RETRY_LIMIT`] times);
//! 3. once the clocks agree the server sends `GC_KEY_AGREEMENT`; the client answers with its key data;
//! 4. the server sends `GC_KEY_AGREEMENT_COMPLETED` in clear text, activates the cipher and moves to the next
//!    phase (`AUTH` on the auth core, `LOGIN` on a channel core) with an encrypted `GC_PHASE`.

mod dungeons;
mod orders;
mod party;
mod reporting;
mod storage;
mod trading;
mod wardrobe;

use std::sync::{Arc, OnceLock};
use std::time::Instant;

use bytes::Bytes;
use hyunasf_common::login::{is_valid_login, normalize_login};
use hyunasf_crypto::CipherRole;
use hyunasf_protocol::core_relay::headers::{DB_TO_GAME_RELAY, GAME_TO_DB_RELAY};
use hyunasf_protocol::core_relay::{RelayDelivery, RelayRequest, RelayedWhisper};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::message_codec::{MessageCodec, Packed};
use hyunasf_protocol::wardrobe::headers::DB_TO_GAME_WARDROBE;
use hyunasf_protocol::generated::client_to_game::{Empire as ClientEmpire, Chat as ClientChat, ChestDropInfo as ClientChestDropInfo, ChestOpen, Handshake as ClientHandshake, ItemMove, ItemUse, ItemUseToItem, DragonSoulRefine as ClientDragonSoulRefine, Login2, Attack as ClientAttack, UseSkill as ClientUseSkill, FlyTargeting as ClientFlyTargeting, Whisper as ClientWhisper, Shoot as ClientShoot, ItemDestroy, ItemDrop, ItemDrop2, ItemPickup as ClientItemPickup, Target as ClientTarget, Move as ClientMove, Login3, OnClick, PlayerCreate, PlayerDelete, PlayerSelect, GiveItem, QuestInputString, Refine as ClientRefine, QuickslotAdd as ClientQuickslotAdd, QuickslotDel as ClientQuickslotDel, QuickslotSwap as ClientQuickslotSwap, ScriptAnswer, ScriptButton, ScriptSelectItem, SellRenewal};
use hyunasf_protocol::generated::common_packets::{AffectElement, KeyAgreement, KeyAgreementCompleted};
use hyunasf_protocol::generated::constants::{DS_SUB_HEADER_OPEN, DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, ITEM_ANTIFLAG_DROP, EMPIRE_MAX_NUM, FUNC_ATTACK, FUNC_COMBO, FUNC_SKILL, PHASE_AUTH, PHASE_CLOSE, PHASE_GAME, PHASE_HANDSHAKE, PHASE_LOADING, PHASE_LOGIN, PHASE_SELECT, PLAYER_PER_ACCOUNT};
use hyunasf_protocol::generated::db_to_game::CreateSuccess;
use hyunasf_protocol::generated::game_to_client::{FlyTargeting as ServerFlyTargeting, AuthSuccess, Channel, Move as ServerMove, Warp, CreateFailure, Empire, Handshake as ServerHandshake, LoginFailure, LoginSuccess, Phase, PlayerCreateSuccess, Time};
use hyunasf_protocol::generated::game_to_db::{AddAffect, AuthLogin, LoginByKey, RemoveAffect};
use hyunasf_protocol::generated::common_packets::NeedLoginLogInfo;
use hyunasf_protocol::game_events::{EventItem, GameEventKind};
use hyunasf_protocol::generated::tables::{AccountTable, ItemPos, MobTable, PlayerItem, PlayerTable, EmpireSelectPacket, LogoutPacket, PlayerCreatePacket, PlayerDeletePacket, PlayerLoadPacket, QuestTable};
use hyunasf_protocol::generated::headers::{client_to_game, db_to_game, game_to_client, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tokio::io::{AsyncRead, AsyncWrite};
use tracing::{debug, info, warn};

use crate::affects::{AFFECT_BLOCK_CHAT, AffectChange};
use crate::block_mode::BlockMode;
use crate::item_attributes::NewItemBonuses;
use crate::auth_sessions::LoginTicket;
use crate::character_creation::build_new_character;
use crate::combat::{self, HitGain, StrikeKind};
use crate::skill_casting::{self, SkillVictim};
use crate::dragon_soul::{self, RefineWindowRequest};
use crate::drop_tables::{self, GOLD_ITEM_VNUM};
use crate::ground_items::{GroundDrop, Owner, AUTO_GIVE_LIFETIME_MS, AUTO_GIVE_OWNERSHIP_MS, AUTO_GIVE_UNDROPPABLE_OWNERSHIP_MS, PLAYER_DROP_LIFETIME_MS};
use crate::commands::CommandContext;
use crate::chat::{self, ChatInput, CountdownStep, ExitCommand, ExitCountdown};
use crate::client_stream::{ClientPacket, ClientStream, StreamError};
use crate::db_client::DbSession;
use crate::event_log::{self, EventDraft, Holdings};
use crate::gm::GmLevel;
use crate::inventory::{self, Inventory, ItemChange};
use crate::companions::{CompanionKind, SummonedCompanion};
use crate::map_instances::WarpPlace;
use crate::map_locations::CoreAddress;
use crate::map_regions::{MapPlace, base_map, is_instance};
use crate::mob_ai::WalkPath;
use crate::natural_recovery::{ActivityClock, RECOVERY_INTERVAL};
use crate::population::{self, CompanionOwner, KillReport};
use crate::quest::context::QuestItem;
use crate::quest::host::QuestCommand;
use crate::quest::player_link::{ConnectionRequest, PlayerAccess, PlayerLink, PlayerTask};
use crate::refine::{self, BlacksmithAnswer, RefineRequest, RefineWindow};
use crate::safebox::StorageKind;
use crate::shop::{self, NpcShop};
use crate::player_character::PlayerCharacter;
use crate::trade;
use crate::item_ids::ItemIdAllocator;
use crate::treasure_chests::{self, OpenedChest, TreasureChests};
use crate::whisper::{self, FloodGuard, WhisperRefusal, WhisperText};
use crate::world::{self, PlayerEvent, WorldMember};
use crate::service_config::ServiceRole;
use crate::service_context::ServiceContext;

/// Handshake corrections the server tries before giving up (`HANDSHAKE_RETRY_LIMIT`).
pub const HANDSHAKE_RETRY_LIMIT: u32 = 32;
/// The echoed client clock may be this many milliseconds off.
const MAX_CLOCK_BIAS_MS: i32 = 50;
/// `FUNC_MOVE`: the step of a walk (the other move functions are attacks and skills).
pub const MOVE_FUNCTION_WALK: u8 = 1;
/// How far (world units, on each axis) from a monster a melee hit still counts.
/// A script answer above this number means "next" instead of an entry of a choice (original `CInputMain::ScriptAnswer`).
const QUEST_NEXT_ANSWER: u8 = 250;
/// Set in the index of a script button when the click was on a quest of the quest list, which asks what the quest is about.
const QUEST_INFO_BUTTON_BIT: u32 = 0x8000_0000;
const ATTACK_REACH_UNITS: i32 = 800;
/// The answer to a command that does not exist, or that the player may not use.
const NO_SUCH_COMMAND_LINE: &str = "There is no such command.";
/// How often a character in the game is stored (original `save_idle_event`: five minutes).
pub const SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// The client decrypts at `recv()` time and switches its cipher on only after it has *processed* the
/// `KEY_AGREEMENT_COMPLETED` packet. Everything the server sends after that point is encrypted, so it must reach
/// the client in a later `recv()` than the completion packet. The original server guaranteed this by flushing the
/// socket and sending the next packet a main-loop pulse later; we wait explicitly.
const KEY_AGREEMENT_FLUSH_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

/// Milliseconds since the first call (original `get_dword_time`).
pub fn now_ms() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// The time of day (original `get_global_time`), for what outlives the process: the end of a timed item.
fn unix_seconds() -> i64 {
    // A clock before 1970 counts as 1970.
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// Phases of a connection (`PHASE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionPhase {
    Close,
    Handshake,
    Auth,
    Login,
    Select,
    Loading,
    Game,
}

impl ConnectionPhase {
    fn wire_value(self) -> u8 {
        (match self {
            Self::Close => PHASE_CLOSE,
            Self::Handshake => PHASE_HANDSHAKE,
            Self::Auth => PHASE_AUTH,
            Self::Login => PHASE_LOGIN,
            Self::Select => PHASE_SELECT,
            Self::Loading => PHASE_LOADING,
            Self::Game => PHASE_GAME,
        }) as u8
    }
}

/// Start positions of the three empires (original `EMPIRE_START_X/Y`), in world coordinates.
const EMPIRE_START_POSITIONS: [(i32, i32); 3] = [(469_300, 964_200), (55_700, 157_900), (969_600, 278_400)];

/// `EBillingTypes::BILLING_FREE`: this server has no billing.
const BILLING_FREE: u8 = 2;

pub struct ClientConnection<S> {
    stream: ClientStream<S>,
    context: Arc<ServiceContext>,
    db: DbSession,
    /// The login that passed the auth checks and waits for the db service to register its key.
    pending_login: Option<LoginTicket>,
    /// Address of the client (sent to the db service with a login by key).
    peer_ip: String,
    /// The account of a client that logged in at this channel (its characters are listed in the select phase).
    account: Option<AccountTable>,
    /// The character this connection plays, once the db service delivered it.
    character: Option<PlayerCharacter>,
    /// An exit command (`/logout`, `/quit`, `/phase_select`) that counts down before it takes effect.
    exit_countdown: Option<ExitCountdown>,
    /// Fires once per second while `exit_countdown` runs.
    exit_timer: Option<tokio::time::Interval>,
    /// Fires every [`SAVE_INTERVAL`] while the character is in the game.
    save_timer: Option<tokio::time::Interval>,
    /// Natural recovery of hit points and spell points while in the game.
    recovery_timer: Option<tokio::time::Interval>,
    /// When the protection after a revival ends and the character looks normal again.
    revive_deadline: Option<tokio::time::Instant>,
    /// Potions give their points back second by second.
    potion_timer: Option<tokio::time::Interval>,
    /// Every minute the jewels of the worn accessories wear (original `accessory_socket_expire_event`).
    accessory_timer: Option<tokio::time::Interval>,
    /// Runs while the character is in a party or waits for the answer to an invitation or a request.
    party_beat: Option<party::PartyBeat>,
    /// The character's place in the world (see [`crate::world`]) and the channel the world talks to this client on.
    world_member: Option<WorldMember>,
    world_inbox: Option<tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>>,
    /// Things that happen to the character and are decided elsewhere (kill credits).
    player_events: Option<tokio::sync::mpsc::UnboundedReceiver<PlayerEvent>>,
    /// The way the quest thread reaches this player, and the work it sends (see [`crate::quest::player_link`]).
    quest_link: Option<PlayerLink>,
    quest_tasks: Option<tokio::sync::mpsc::UnboundedReceiver<PlayerTask>>,
    /// The NPC shop the player has open, and the shopkeeper it belongs to.
    open_shop: Option<OpenShop>,
    /// The safebox and the mall of the account (see [`crate::safebox`]).
    storages: storage::Storages,
    /// The refine the server offered and waits an answer for (see [`crate::refine`]).
    open_refine: Option<RefineWindow>,
    /// The refine window of the dragon soul stones is open (original `m_pointsInstant.m_pDragonSoulRefineWindowOpener`):
    /// until it closes nothing else is done with items.
    soul_refine_open: bool,
    /// The stored effects of the character that wait until it is in the game (original `LoadAffect`).
    pending_affects: Option<Vec<AffectElement>>,
    /// The effects were handed to the connection the client comes back with after a warp: this one stores them no more.
    affects_handed_over: bool,
    /// Client time of the last step (the pace of a walk comes from the time between steps).
    last_move_time: Option<u32>,
    /// When the dungeon window may ask again.
    dungeon_request_after: Option<tokio::time::Instant>,
    /// Counts the whispers of the last seconds.
    whisper_guard: FloodGuard,
    /// When the character last attacked and moved: how fast its spell points come back depends on it.
    activity: ActivityClock,
    /// The pet that follows the character.
    pet: Option<SummonedCompanion>,
    /// The worn mount that walks beside the character: its mob number and the animal (none when the mob table has no such
    /// number).
    walking_mount: Option<(u32, Option<SummonedCompanion>)>,
    /// The costume the db service was asked to break. It is out of the inventory until the answer comes.
    breaking: Option<PlayerItem>,
    /// What was reported to the db service about the character.
    reporting: reporting::Reporting,
    /// Random numbers of this connection's fights (damage rolls).
    random: fastrand::Rng,
    /// Victims of the shot that is about to be fired (original `m_dwFlyTargetID` / `m_vec_dwFlyTargets`): flying
    /// skills name their targets first and fire with `CG_SHOOT`.
    fly_targets: Vec<u32>,
    phase: ConnectionPhase,
    handshake_id: u32,
    handshake_retries: u32,
    handshake_sent_at: u32,
    /// Server time when the handshake succeeded (original `m_dwClientTime`).
    client_time: u32,
}

/// A shop window the player has open.
struct OpenShop {
    shop: NpcShop,
    keeper_vid: u32,
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub fn new(stream: S, context: Arc<ServiceContext>, peer_ip: String) -> Self {
        let db = context.db.open_session();
        Self {
            stream: ClientStream::new(stream),
            context,
            db,
            pending_login: None,
            peer_ip,
            account: None,
            character: None,
            exit_countdown: None,
            exit_timer: None,
            save_timer: None,
            recovery_timer: None,
            revive_deadline: None,
            potion_timer: None,
            accessory_timer: None,
            party_beat: None,
            world_member: None,
            world_inbox: None,
            player_events: None,
            open_shop: None,
            storages: Default::default(),
            open_refine: None,
            soul_refine_open: false,
            pending_affects: None,
            affects_handed_over: false,
            quest_link: None,
            quest_tasks: None,
            last_move_time: None,
            dungeon_request_after: None,
            whisper_guard: FloodGuard::default(),
            activity: ActivityClock::default(),
            pet: None,
            walking_mount: None,
            breaking: None,
            reporting: Default::default(),
            random: fastrand::Rng::new(),
            fly_targets: Vec::new(),
            phase: ConnectionPhase::Close,
            handshake_id: fastrand::u32(1..),
            handshake_retries: 0,
            handshake_sent_at: 0,
            client_time: 0,
        }
    }

    /// Runs the connection until it closes.
    pub async fn run(mut self) -> Result<(), StreamError> {
        self.set_phase(ConnectionPhase::Handshake).await?;
        self.send_handshake(now_ms(), 0).await?;
        let outcome = self.serve().await;
        self.run_logout_quests().await;
        self.release_account();
        outcome
    }

    async fn serve(&mut self) -> Result<(), StreamError> {
        while self.phase != ConnectionPhase::Close {
            tokio::select! {
                packet = self.stream.read_packet(crate::variable_packets::extra_length) => {
                    let Some(packet) = packet? else { break };
                    self.handle_packet(packet).await?;
                }
                Some(frame) = self.db.inbox.recv() => self.on_db_frame(frame).await?,
                () = next_exit_tick(&mut self.exit_timer) => self.on_exit_tick().await?,
                () = next_exit_tick(&mut self.save_timer) => self.save_character(),
                () = next_exit_tick(&mut self.recovery_timer) => self.on_recovery_tick().await?,
                () = next_exit_tick(&mut self.potion_timer) => self.on_potion_tick().await?,
                () = next_exit_tick(&mut self.accessory_timer) => self.on_accessory_tick().await?,
                () = party::next_beat(&mut self.party_beat) => self.on_party_beat(),
                () = until_deadline(self.revive_deadline) => self.on_revive_protection_over().await?,
                Some(packet) = next_world_packet(&mut self.world_inbox) => self.stream.send(&packet).await?,
                Some(event) = next_player_event(&mut self.player_events) => self.on_player_event(event).await?,
                Some(task) = next_quest_task(&mut self.quest_tasks) => self.on_quest_task(task).await?,
            }
        }
        Ok(())
    }

    /// The logout scripts of the quests run before the character is stored. They may need the character, so this
    /// connection keeps serving the quest functions until the quest thread is done (or too much time has passed).
    async fn run_logout_quests(&mut self) {
        const LOGOUT_QUEST_PATIENCE: std::time::Duration = std::time::Duration::from_secs(3);
        let (Some(quests), Some(link), true) = (&self.context.quests, self.quest_link.clone(), self.character.is_some()) else { return };
        let (done, finished) = tokio::sync::oneshot::channel();
        quests.send(QuestCommand::Logout { link, done });
        let deadline = tokio::time::sleep(LOGOUT_QUEST_PATIENCE);
        tokio::pin!(deadline);
        tokio::pin!(finished);
        loop {
            tokio::select! {
                Some(task) = next_quest_task(&mut self.quest_tasks) => {
                    // The client may be gone already; what the task changes in the character still counts.
                    let _ = self.on_quest_task(task).await;
                }
                _ = &mut finished => break,
                () = &mut deadline => {
                    warn!("the logout quests took too long");
                    break;
                }
            }
        }
    }

    /// Gives the login back to the db service when the connection of a logged in account ends.
    fn release_account(&mut self) {
        self.end_trade();
        self.forget_windows();
        self.leave_party_view();
        // Leaving the game, however it happens, stores the character (original `CHARACTER::Disconnect`).
        self.save_character();
        self.store_running_affects();
        if let (Some(quests), Some(link)) = (&self.context.quests, self.quest_link.take()) {
            quests.send(QuestCommand::Disconnect { player_id: link.player_id() });
        }
        // A character that was handed over to another connection is changing maps.
        self.report_left(self.affects_handed_over);
        if let Some(account) = self.account.take() {
            self.send_logout(&account);
        }
    }

    /// Original `DESC::Destroy`: `GD_LOGOUT` carries the login *and* the password hash of the account.
    fn send_logout(&self, account: &AccountTable) {
        let logout = LogoutPacket { login: account.login, passwd: account.passwd };
        self.db.send(game_to_db::LOGOUT, Bytes::from(logout.to_wire_bytes()));
    }

    /// Changes the phase and tells the client (original `DESC::SetPhase`).
    async fn set_phase(&mut self, phase: ConnectionPhase) -> Result<(), StreamError> {
        self.phase = phase;
        self.stream.send(&Phase { header: game_to_client::PHASE, phase: phase.wire_value() }.to_wire_bytes()).await
    }

    async fn send_handshake(&mut self, server_time: u32, delta: i32) -> Result<(), StreamError> {
        let packet = ServerHandshake { header: game_to_client::HANDSHAKE, handshake: self.handshake_id, time: server_time, delta };
        self.handshake_sent_at = server_time;
        self.stream.send(&packet.to_wire_bytes()).await
    }

    async fn handle_packet(&mut self, packet: ClientPacket) -> Result<(), StreamError> {
        debug!(phase = ?self.phase, packet = packet.name, header = packet.header, length = packet.bytes.len(), "client packet");
        match (self.phase, packet.header) {
            (_, client_to_game::PONG) => {}
            (ConnectionPhase::Handshake, client_to_game::HANDSHAKE) => self.on_handshake(&packet, false).await?,
            (ConnectionPhase::Handshake, client_to_game::KEY_AGREEMENT) => self.on_key_agreement(&packet).await?,
            // The original accepted late clock probes in later phases (answered with a time sync).
            (ConnectionPhase::Auth | ConnectionPhase::Login | ConnectionPhase::Select, client_to_game::HANDSHAKE) => self.on_handshake(&packet, true).await?,
            (ConnectionPhase::Auth, client_to_game::LOGIN3) => self.on_login3(&packet).await?,
            (ConnectionPhase::Login, client_to_game::LOGIN2) => self.on_login_by_key(&packet).await?,
            (ConnectionPhase::Select, client_to_game::EMPIRE) => self.on_empire_choice(&packet).await?,
            (ConnectionPhase::Select, client_to_game::CHARACTER_CREATE) => self.on_character_create(&packet).await?,
            (ConnectionPhase::Select, client_to_game::CHARACTER_DELETE) => self.on_character_delete(&packet).await?,
            (ConnectionPhase::Select, client_to_game::CHARACTER_SELECT) => self.on_character_select(&packet).await?,
            (ConnectionPhase::Loading, client_to_game::ENTERGAME) => self.on_enter_game().await?,
            (ConnectionPhase::Game, client_to_game::CHAT) => self.on_chat(&packet).await?,
            (ConnectionPhase::Game, client_to_game::WHISPER) => self.on_whisper(&packet).await?,
            (ConnectionPhase::Game, client_to_game::MOVE) => self.on_move(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ATTACK) => self.on_attack(&packet).await?,
            (ConnectionPhase::Game, client_to_game::USE_SKILL) => self.on_use_skill(&packet).await?,
            (ConnectionPhase::Game, client_to_game::FLY_TARGETING) => self.on_fly_targeting(&packet, false).await?,
            (ConnectionPhase::Game, client_to_game::ADD_FLY_TARGETING) => self.on_fly_targeting(&packet, true).await?,
            (ConnectionPhase::Game, client_to_game::SHOOT) => self.on_shoot(&packet).await?,
            (ConnectionPhase::Game, client_to_game::TARGET) => self.on_target(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_PICKUP) => self.on_item_pickup(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_DROP) => self.on_item_drop(&packet, false).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_DROP2) => self.on_item_drop(&packet, true).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_DESTROY) => self.on_item_destroy(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_USE) => self.on_item_use(&packet).await?,
            (ConnectionPhase::Game, client_to_game::OPEN_CHEST) => self.on_chest_open(&packet).await?,
            (ConnectionPhase::Game, client_to_game::CHEST_DROP_INFO) => self.on_chest_contents(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_MOVE) => self.on_item_move(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_USE_TO_ITEM) => self.on_item_use_to_item(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ON_CLICK) => self.on_click(&packet).await?,
            (ConnectionPhase::Game, client_to_game::QUICKSLOT_ADD) => self.on_quickslot_add(&packet).await?,
            (ConnectionPhase::Game, client_to_game::QUICKSLOT_DEL) => self.on_quickslot_delete(&packet).await?,
            (ConnectionPhase::Game, client_to_game::QUICKSLOT_SWAP) => self.on_quickslot_swap(&packet).await?,
            (ConnectionPhase::Game, client_to_game::ITEM_GIVE) => self.on_item_give(&packet).await?,
            (ConnectionPhase::Game, client_to_game::EXCHANGE) => self.on_exchange(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_INVITE) => self.on_party_invite(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_INVITE_ANSWER) => self.on_party_invite_answer(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_REMOVE) => self.on_party_remove(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_SET_STATE) => self.on_party_set_state(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_USE_SKILL) => self.on_party_use_skill(&packet).await?,
            (ConnectionPhase::Game, client_to_game::PARTY_PARAMETER) => self.on_party_parameter(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SAFEBOX_CHECKIN) => self.on_safebox_checkin(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SAFEBOX_CHECKOUT) => self.on_storage_checkout(&packet, StorageKind::Safebox).await?,
            (ConnectionPhase::Game, client_to_game::MALL_CHECKOUT) => self.on_storage_checkout(&packet, StorageKind::Mall).await?,
            (ConnectionPhase::Game, client_to_game::SAFEBOX_ITEM_MOVE) => self.on_safebox_item_move(&packet).await?,
            (ConnectionPhase::Game, client_to_game::REFINE) => self.on_refine(&packet).await?,
            (ConnectionPhase::Game, client_to_game::DRAGON_SOUL_REFINE) => self.on_dragon_soul_refine(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SCRIPT_BUTTON) => self.on_script_button(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SHOP) => self.on_shop_request(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SELL_RENEWAL) => self.on_sell_renewal(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SCRIPT_ANSWER) => self.on_script_answer(&packet).await?,
            (ConnectionPhase::Game, client_to_game::SCRIPT_SELECT_ITEM) => self.on_script_select_item(&packet).await?,
            (ConnectionPhase::Game, client_to_game::QUEST_INPUT_STRING) => self.on_quest_input(&packet).await?,
            (phase, _) => debug!(?phase, packet = packet.name, "packet not handled in this phase yet"),
        }
        Ok(())
    }

    /// Original `CInputProcessor::Handshake` + `DESC::HandshakeProcess`.
    async fn on_handshake(&mut self, packet: &ClientPacket, infinite_retry: bool) -> Result<(), StreamError> {
        let Ok(echo) = ClientHandshake::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if echo.handshake != self.handshake_id {
            warn!("invalid handshake id");
            return self.close().await;
        }
        if echo.delta < 0 {
            warn!(delta = echo.delta, "handshake value error");
            return Ok(());
        }
        let now = now_ms();
        let bias = now.wrapping_sub(echo.time.wrapping_add(echo.delta as u32)) as i32;
        if (0..=MAX_CLOCK_BIAS_MS).contains(&bias) {
            if infinite_retry {
                self.stream.send(&[game_to_client::TIME_SYNC]).await?;
            }
            self.client_time = now;
            debug!(client_time = now, "handshake clocks agree");
            if self.phase == ConnectionPhase::Handshake {
                return self.send_key_agreement().await;
            }
            return Ok(());
        }
        // The clocks differ: answer with half the round trip as the new delta.
        let mut new_delta = i64::from(now.wrapping_sub(echo.time)) / 2;
        if new_delta < 0 {
            new_delta = i64::from(now.wrapping_sub(self.handshake_sent_at)) / 2;
        }
        if !infinite_retry {
            self.handshake_retries += 1;
            if self.handshake_retries > HANDSHAKE_RETRY_LIMIT {
                warn!(limit = HANDSHAKE_RETRY_LIMIT, "handshake retry limit reached");
                return self.close().await;
            }
        }
        self.send_handshake(now, i32::try_from(new_delta).unwrap_or(i32::MAX)).await
    }

    /// Original `DESC::SendKeyAgreement`.
    async fn send_key_agreement(&mut self) -> Result<(), StreamError> {
        let Ok(offer) = self.stream.cipher_mut().prepare() else { return self.close().await };
        let mut packet = KeyAgreement { header: game_to_client::KEY_AGREEMENT, agreed_length: offer.agreed_length, data_length: offer.data.len() as u16, data: [0; 256] };
        packet.data[..offer.data.len()].copy_from_slice(&offer.data);
        self.stream.send(&packet.to_wire_bytes()).await
    }

    /// Original handling of `CG_KEY_AGREEMENT`.
    async fn on_key_agreement(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        // The completion packet goes out in clear text, before the cipher becomes active, so the client can switch too.
        self.stream.send(&KeyAgreementCompleted { header: game_to_client::KEY_AGREEMENT_COMPLETED, data: [0; 3] }.to_wire_bytes()).await?;
        if !self.stream.cipher_mut().is_prepared() {
            warn!("key agreement without a prepared cipher (probably not a game client)");
            return self.close().await;
        }
        let Ok(answer) = KeyAgreement::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let data_length = usize::from(answer.data_length).min(answer.data.len());
        if let Err(error) = self.stream.cipher_mut().activate(CipherRole::Server, usize::from(answer.agreed_length), &answer.data[..data_length]) {
            info!(%error, agreed = answer.agreed_length, data = answer.data_length, "key agreement failed");
            return self.close().await;
        }
        let next = if self.context.role == ServiceRole::Auth { ConnectionPhase::Auth } else { ConnectionPhase::Login };
        tokio::time::sleep(KEY_AGREEMENT_FLUSH_DELAY).await;
        self.set_phase(next).await
    }

    /// Original `CInputLogin::LoginByKey`: the client presents the key it got from the auth core.
    async fn on_login_by_key(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = Login2::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let login = normalize_login(&request.login.to_text_lossy());
        info!(%login, key = request.login_key, "login by key");
        let ask = LoginByKey { login: FixedCString::from_text(&login), login_key: request.login_key, client_key: request.client_key, ip: FixedCString::from_text(&self.peer_ip) };
        self.db.send(game_to_db::LOGIN_BY_KEY, Bytes::from(ask.to_wire_bytes()));
        Ok(())
    }

    /// Original `CInputDB::LoginSuccess`: the account and its characters arrived; tell the client its empire and
    /// the character list (with the address of the core hosting each character) and move to the select phase.
    async fn on_login_success(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let Ok(account) = AccountTable::decode(&mut &frame.payload[..]) else { return self.close().await };
        let login = account.login.to_text_lossy();
        if account.status.to_text_lossy() != "OK" {
            // The db service holds the login; give it back.
            self.send_logout(&account);
            return self.login_failure(&account.status.to_text_lossy()).await;
        }
        self.account = Some(account);
        self.send_character_list().await?;
        info!(%login, "login success sent");
        Ok(())
    }

    /// Original `DESC::SendLoginSuccessPacket` (preceded by the empire packet and the select phase on the first
    /// call): places the characters on the cores hosting them and sends the character list.
    async fn send_character_list(&mut self) -> Result<(), StreamError> {
        let Some(mut account) = self.account.take() else { return self.close().await };
        let any_character = self.place_characters(&mut account);
        if self.phase != ConnectionPhase::Select {
            let empire = if any_character { account.empire } else { fastrand::u8(1..=3) };
            self.stream.send(&Empire { header: game_to_client::EMPIRE, empire }.to_wire_bytes()).await?;
            self.set_phase(ConnectionPhase::Select).await?;
        }
        let mut packet = LoginSuccess {
            header: game_to_client::LOGIN_SUCCESS_NEWSLOT,
            players: account.players.clone(),
            handle: self.db.handle(),
            random_key: fastrand::u32(..),
            ..LoginSuccess::default()
        };
        if let Some(address) = self.context.proxy_address {
            // The client must connect through the public address of the stack, whatever the cores announced.
            for player in &mut packet.players {
                player.addr = i32::from_le_bytes(address);
            }
        }
        self.account = Some(account);
        self.stream.send(&packet.to_wire_bytes()).await
    }

    /// Original `CInputLogin::Empire`: the client picked its empire (only possible before it has characters).
    async fn on_empire_choice(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(choice) = ClientEmpire::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(account) = &self.account else { return self.close().await };
        if u32::from(choice.empire) >= EMPIRE_MAX_NUM || (account.empire != 0 && account.players.iter().any(|player| player.id != 0)) {
            warn!(empire = choice.empire, "refused empire choice");
            return self.close().await;
        }
        let request = EmpireSelectPacket { account_id: account.id, empire: choice.empire };
        self.db.send(game_to_db::EMPIRE_SELECT, Bytes::from(request.to_wire_bytes()));
        Ok(())
    }

    /// Original `CInputLogin::CharacterCreate`.
    async fn on_character_create(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PlayerCreate::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(account) = &self.account else { return self.close().await };
        if u32::from(request.index) >= PLAYER_PER_ACCOUNT {
            warn!(index = request.index, "character slot out of range");
            return self.close().await;
        }
        let login = account.login.to_text_lossy();
        let table = match build_new_character(&request, &login, account.empire, self.context.tables.current().as_deref()) {
            Ok(table) => table,
            Err(refusal) => {
                debug!(?refusal, name = %request.name.to_text_lossy(), "character creation refused");
                return self.stream.send(&CreateFailure { header: game_to_client::CHARACTER_CREATE_FAILURE, kind: refusal.wire_kind() }.to_wire_bytes()).await;
            }
        };
        info!(name = %table.name.to_text_lossy(), slot = request.index, "creating a character");
        let create = PlayerCreatePacket {
            login: FixedCString::from_text(&normalize_login(&login)),
            passwd: account.passwd,
            account_id: account.id,
            account_index: request.index,
            player_table: table,
        };
        self.db.send(game_to_db::PLAYER_CREATE, Bytes::from(create.to_wire_bytes()));
        Ok(())
    }

    /// Original `CInputLogin::CharacterDelete`: the db service checks the social id (`private_code`).
    async fn on_character_delete(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PlayerDelete::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(account) = &self.account else { return self.close().await };
        let Some(player) = account.players.get(usize::from(request.index)) else { return Ok(()) };
        if player.id == 0 {
            return self.stream.send(&[game_to_client::CHARACTER_DELETE_WRONG_SOCIAL_ID]).await;
        }
        let delete = PlayerDeletePacket {
            login: FixedCString::from_text(&normalize_login(&account.login.to_text_lossy())),
            player_id: player.id,
            account_index: request.index,
            private_code: request.private_code,
        };
        self.db.send(game_to_db::PLAYER_DELETE, Bytes::from(delete.to_wire_bytes()));
        Ok(())
    }

    /// Original `CInputLogin::CharacterSelect`: asks the db service for the character; the answer starts the
    /// loading phase (F4.4).
    async fn on_character_select(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = PlayerSelect::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(account) = &self.account else { return Ok(()) };
        let Some(player) = account.players.get(usize::from(request.index)).filter(|player| player.id != 0) else {
            warn!(index = request.index, "selected a slot without a character");
            return self.close().await;
        };
        if player.change_name != 0 {
            warn!(index = request.index, "the name of this character must be changed first");
            return Ok(());
        }
        let load = PlayerLoadPacket { account_id: account.id, player_id: player.id, account_index: request.index };
        self.db.send(game_to_db::PLAYER_LOAD, Bytes::from(load.to_wire_bytes()));
        Ok(())
    }

    /// Original `CInputMain::ItemUse`: double click on an item.
    async fn on_item_use(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ItemUse::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.is_on_trade_table(&[&request.cell]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return Ok(());
        }
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        // A quest item is used by its quest (original `ITEM_QUEST` in `UseItemEx`), unless it is used up some other way.
        if let Some(item) = quest_item_to_use(character, &request.cell, tables.as_deref()) {
            self.quest_command(|link| QuestCommand::UseItem { link, item });
            return Ok(());
        }
        // The sun and moon elixirs are switched on and off instead of being used up.
        if let Some(change) = character.toggle_auto_recovery(&request.cell, &self.context.item_ids, tables.as_deref()) {
            return self.apply_item_change(change).await;
        }
        if let Some(slot) = character.pet_item_at(&request.cell, tables.as_deref()) {
            return self.use_pet_item(slot).await;
        }
        let chest_slot = inventory::slot_of_client_cell(&request.cell).filter(|slot| tables.as_deref().is_some_and(|tables| treasure_chests::is_chest(character, *slot, tables)));
        if let Some(slot) = chest_slot {
            return self.open_chests(slot, |character, chests, item_ids, tables, random| treasure_chests::open_chest(character, slot, chests, item_ids, tables, random)).await;
        }
        // A potion may start an effect with a look (the speed potions): the look is sent when it changed.
        let look_before = character.effect_look();
        let before = Holdings::of(character);
        let change = character.use_item(&request.cell, tables.as_deref(), &self.context.item_uses);
        self.record(event_log::items_lost(GameEventKind::ItemUse, &self.change_since(Some(&before))));
        self.apply_item_change(change).await?;
        if self.character.as_ref().is_some_and(|character| character.effect_look() != look_before) {
            self.after_affects_changed().await?;
        }
        Ok(())
    }

    /// Original `CInputMain::OpenChest`: the window of the contents opens several chests of a kind at once.
    async fn on_chest_open(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ChestOpen::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.soul_refine_open {
            return Ok(());
        }
        if self.is_trading() || self.has_exclusive_window() {
            return self.send_info(refine::OTHER_WINDOW_LINE).await;
        }
        let tables = self.context.tables.current();
        let (Some(character), Ok(count)) = (&self.character, u32::try_from(request.count)) else { return Ok(()) };
        let chest_slot = inventory::slot_of_client_cell(&request.pos).filter(|slot| tables.as_deref().is_some_and(|tables| treasure_chests::is_chest(character, *slot, tables)));
        match chest_slot {
            Some(slot) => self.open_chests(slot, |character, chests, item_ids, tables, random| treasure_chests::open_many(character, slot, count, chests, item_ids, tables, random)).await,
            None => Ok(()),
        }
    }

    /// Original `CInputMain::ChestDropInfo`: what the item in this cell may hold.
    async fn on_chest_contents(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientChestDropInfo::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let slot = inventory::slot_of_client_cell(&ItemPos { window_type: inventory::WINDOW_INVENTORY, cell: request.inventory_cell }).filter(|slot| slot.0 == inventory::WINDOW_INVENTORY);
        let item = self.character.as_ref().zip(slot).and_then(|(character, slot)| character.inventory.get(slot));
        let (Some(item), Some(chests), Some(tables)) = (item, self.context.treasure_chests.get(), self.context.tables.current()) else { return Ok(()) };
        self.stream.send(&treasure_chests::contents_packet(item.vnum, chests, &tables)).await
    }

    /// Original `ITEM_GIFTBOX` in `UseItemEx`: opens chests with `open`; the monsters inside come out beside the player.
    async fn open_chests(&mut self, slot: inventory::Slot, open: impl FnOnce(&mut PlayerCharacter, &TreasureChests, &ItemIdAllocator, &crate::boot_tables::BootTables, &mut fastrand::Rng) -> OpenedChest) -> Result<(), StreamError> {
        // Both are there long before somebody plays.
        let (Some(chests), Some(tables), Some(character)) = (self.context.treasure_chests.get(), self.context.tables.current(), &mut self.character) else { return Ok(()) };
        let Some(chest) = character.inventory.get(slot).cloned() else { return Ok(()) };
        let opened = open(character, chests, &self.context.item_ids, &tables, &mut self.random);
        let (x, y, _) = character.position();
        let map_index = character.map_index();
        for vnum in opened.monsters() {
            let has_appeared = self.context.population.lock().expect("population poisoned").release_from_chest(&self.context.world, map_index, (x, y), vnum, &tables.mobs, now_ms(), || self.context.next_vid());
            if !has_appeared {
                warn!(chest = chest.vnum, vnum, "the monster of a chest does not exist");
            }
        }
        self.record(event_log::chests_opened(&chest, &opened));
        self.apply_item_change(opened.change).await
    }

    /// Original `SummonPetFromItem`: the pet of the item comes; when one is out already it goes instead, whichever item
    /// was used.
    async fn use_pet_item(&mut self, slot: inventory::Slot) -> Result<(), StreamError> {
        if self.pet.is_some() {
            return self.dismiss_pet().await;
        }
        if self.character.as_ref().is_none_or(|character| character.vitals.is_dead()) || !self.call_pet(slot) {
            return Ok(());
        }
        let tables = self.context.tables.current();
        let change = self.character.as_mut().map(|character| character.pet_summoned(slot, tables.as_deref())).unwrap_or_default();
        self.apply_item_change(change).await
    }

    /// Lets the pet of the item at `slot` appear beside the character; false when there is no such animal.
    fn call_pet(&mut self, slot: inventory::Slot) -> bool {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return false };
        let proto = character.inventory.get(slot).and_then(|item| tables.item(item.vnum));
        let Some(table) = proto.and_then(|proto| character.pet_look(&tables).or_else(|| crate::pets::pet_vnum(proto))).and_then(|vnum| tables.mobs.get(&vnum)) else {
            warn!(item = proto.map_or(0, |proto| proto.vnum), "the pet item names no animal of the mob table");
            return false;
        };
        let pet = self.summon_companion(character, CompanionKind::Pet, table);
        self.context.world.broadcast_around(pet.vid(), crate::pets::appear_effect_packet(pet.vid()));
        self.pet = Some(pet);
        true
    }

    /// Lets the animal of `table` appear beside the character.
    fn summon_companion(&self, character: &PlayerCharacter, kind: CompanionKind, table: &MobTable) -> SummonedCompanion {
        let (x, y, _) = character.position();
        let owner = CompanionOwner { vid: character.vid(), name: character.name(), empire: character.empire(), map_index: character.map_index(), x, y, facing_degrees: character.facing_degrees() };
        let vid = self.context.population.lock().expect("population poisoned").summon_companion(&self.context.world, &owner, kind, table, now_ms(), self.context.next_vid());
        SummonedCompanion::new(Arc::clone(&self.context), vid)
    }

    /// Lets the worn mount appear beside the character or leave, as its item says ([`crate::mounts`]). Asked after every
    /// change of the items and once the character is in the world.
    fn settle_walking_mount(&mut self) {
        let tables = self.context.tables.current();
        let wanted = self.character.as_ref().filter(|_| self.world_member.is_some()).and_then(|character| character.walking_mount_vnum(tables.as_deref()));
        if self.walking_mount.as_ref().map(|(vnum, _)| *vnum) == wanted {
            return;
        }
        self.walking_mount = None;
        if let (Some(vnum), Some(character), Some(tables)) = (wanted, &self.character, &tables) {
            let animal = tables.mobs.get(&vnum).map(|table| self.summon_companion(character, CompanionKind::Mount, table));
            if animal.is_none() {
                warn!(vnum, "the worn mount names no animal of the mob table");
            }
            self.walking_mount = Some((vnum, animal));
        }
    }

    async fn dismiss_pet(&mut self) -> Result<(), StreamError> {
        self.pet = None;
        let tables = self.context.tables.current();
        let change = self.character.as_mut().map(|character| character.pet_dismissed(tables.as_deref())).unwrap_or_default();
        self.apply_item_change(change).await
    }

    /// The pet that was out at the logout comes back (original `EnterPet`), once the character is in the world and its
    /// items are there, whichever comes last.
    async fn resume_pet(&mut self) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(slot) = self.character.as_ref().and_then(|character| character.marked_pet_item(tables.as_deref())) else { return Ok(()) };
        if self.world_member.is_none() || self.pet.is_some() || !self.call_pet(slot) {
            return Ok(());
        }
        let change = self.character.as_mut().map(|character| character.pet_resumed(slot, tables.as_deref())).unwrap_or_default();
        self.apply_item_change(change).await
    }

    /// Original `CInputMain::QuickslotAdd`: a hotbar slot is set; the answer is what makes the client draw it.
    async fn on_quickslot_add(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientQuickslotAdd::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &mut self.character else { return Ok(()) };
        for answer in crate::quickslots::set_slot(character.quickslots_mut(), request.pos, request.slot).unwrap_or_default() {
            self.stream.send(&answer).await?;
        }
        Ok(())
    }

    async fn on_quickslot_delete(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientQuickslotDel::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &mut self.character else { return Ok(()) };
        match crate::quickslots::delete_slot(character.quickslots_mut(), request.pos) {
            Some(answer) => self.stream.send(&answer).await,
            None => Ok(()),
        }
    }

    async fn on_quickslot_swap(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientQuickslotSwap::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &mut self.character else { return Ok(()) };
        match crate::quickslots::swap_slots(character.quickslots_mut(), request.pos, request.change_pos) {
            Some(answer) => self.stream.send(&answer).await,
            None => Ok(()),
        }
    }

    /// Original `CInputMain::ItemGive`: the player hands an item to an NPC; the `take` scripts of the NPC decide what happens.
    async fn on_item_give(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = GiveItem::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.is_on_trade_table(&[&request.item_pos]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return Ok(());
        }
        let tables = self.context.tables.current();
        let Some(character) = &self.character else { return Ok(()) };
        let npc_vnum = self.context.population.lock().expect("population poisoned").vnum_of(request.target_vid);
        let slot = inventory::slot_of_client_cell(&request.item_pos).filter(|slot| slot.0 == inventory::WINDOW_INVENTORY);
        // The blacksmiths refine instead of handing the item to the quests (original `CHARACTER::ReceiveItem`).
        let proto = slot.and_then(|slot| character.inventory.get(slot)).and_then(|item| tables.as_deref()?.item(item.vnum));
        if let (Some(npc_vnum), Some(slot), Some(proto)) = (npc_vnum, slot, proto) {
            let answer = refine::blacksmith_answer(npc_vnum, proto);
            if answer != BlacksmithAnswer::NotABlacksmith {
                return self.on_item_given_to_blacksmith(request.target_vid, slot.1, answer).await;
            }
        }
        let item = slot.and_then(|slot| character.inventory.get(slot)).map(|item| QuestItem::from_item(item, tables.as_deref().and_then(|tables| tables.item(item.vnum))));
        match (npc_vnum, item) {
            (Some(npc_vnum), Some(item)) => {
                self.quest_command(|link| QuestCommand::TakeItem { link, npc_vid: request.target_vid, npc_vnum, item });
                Ok(())
            }
            // Nobody there (or nothing in that place): "no such person" line.
            _ => self.send_info("[LS;710]").await,
        }
    }

    /// Original `CanReceiveItem` + `ReceiveItem` for a blacksmith: the refine window opens (or a line says why not).
    async fn on_item_given_to_blacksmith(&mut self, npc_vid: u32, cell: u16, answer: BlacksmithAnswer) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return Ok(()) };
        // Nothing is handed over from afar (original `TOO_LONG_DISTANCE_EXCHANGE_BUG_FIX`).
        let npc_place = self.context.population.lock().expect("population poisoned").place_of(npc_vid);
        let here = character.map_place();
        if npc_place.is_none_or(|npc| npc.map_index != here.map_index || crate::emotions::approximate_distance(npc.x - here.x, npc.y - here.y) > refine::HANDING_DISTANCE_UNITS) {
            return Ok(());
        }
        match answer {
            BlacksmithAnswer::NotABlacksmith | BlacksmithAnswer::Ignores => Ok(()),
            BlacksmithAnswer::Refuses(line) => self.send_info(line).await,
            BlacksmithAnswer::Offers(kind) => self.offer_refine(refine::offer(character, cell, kind, None, &tables)).await,
        }
    }

    /// Sends the offer of a refine and remembers it, or the line that says why there is none.
    async fn offer_refine(&mut self, offer: refine::RefineOffer) -> Result<(), StreamError> {
        match offer {
            Ok((packet, window)) => {
                self.open_refine = Some(window);
                self.stream.send(&packet).await
            }
            Err(Some(line)) => self.send_info(line).await,
            Err(None) => Ok(()),
        }
    }

    /// Original `CInputMain::Refine`: the answer to a refine offer (or its cancel).
    async fn on_refine(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientRefine::decode(&mut &packet.bytes[..]) else { return self.close().await };
        // Whatever the answer says, the offer is answered (original `ClearRefineMode`).
        let window = self.open_refine.take();
        if self.is_on_trade_table(&[&inventory::client_cell((inventory::WINDOW_INVENTORY, request.pos))]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return Ok(());
        }
        if self.has_exclusive_window() {
            return self.send_info(refine::OTHER_WINDOW_LINE).await;
        }
        let (Some(window), Some(character), Some(tables)) = (window, &mut self.character, self.context.tables.current()) else { return Ok(()) };
        if request.kind == refine::CANCEL_KIND {
            return Ok(());
        }
        let refine_request = RefineRequest { cell: request.pos, kind: request.kind, potions: [request.low > 0, request.medium > 0, request.extra > 0], potion_total: request.total, reopen: request.reopen != 0 };
        let (item, before) = (character.inventory.get((inventory::WINDOW_INVENTORY, request.pos)).cloned(), Holdings::of(character));
        let outcome = refine::answer(character, &window, &refine_request, &self.context.item_ids, &tables, &mut self.random);
        self.open_refine = outcome.reopened;
        if let Some(item) = item.filter(|_| outcome.decided) {
            let refined_vnum = tables.item(item.vnum).map_or(0, |proto| proto.refined_vnum);
            self.record([event_log::refine_attempt(&item, refined_vnum, &self.change_since(Some(&before)))]);
        }
        self.apply_item_change(outcome.change).await?;
        self.save_character();
        Ok(())
    }

    /// Original `CInputMain::ItemUseToItem`: an item is put down on another one to be used on it.
    async fn on_item_use_to_item(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ItemUseToItem::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.is_on_trade_table(&[&request.cell, &request.target_cell]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return Ok(());
        }
        let tables = self.context.tables.current();
        // A refine scroll opens the refine window for the item it is put on (original `UseItemEx` `USE_TUNING`).
        if let (Some(character), Some(tables)) = (&self.character, tables.as_deref())
            && let Some(offer) = refine::scroll_offer(character, &request.cell, &request.target_cell, tables)
        {
            return self.offer_refine(offer).await;
        }
        let Some(character) = &mut self.character else { return Ok(()) };
        let item_at = |character: &PlayerCharacter, cell| inventory::slot_of_client_cell(cell).and_then(|slot| character.inventory.get(slot)).cloned();
        let scroll = item_at(character, &request.cell).and_then(|item| crate::item_attributes::attribute_scroll(tables.as_deref()?.item(item.vnum)?));
        let (target, before) = (item_at(character, &request.target_cell), Holdings::of(character));
        let change = character.use_item_on_item(&request.cell, &request.target_cell, tables.as_deref(), &self.context.item_ids, &mut self.random);
        if let Some(target) = target {
            let target_after = item_at(character, &request.target_cell);
            self.record(event_log::item_used_on_item(scroll, &target, target_after.as_ref(), &self.change_since(Some(&before))));
        }
        self.apply_item_change(change).await
    }

    /// Original `CInputMain::Analyze` `HEADER_CG_DRAGON_SOUL_REFINE`: the refine window of the stones closes, or what
    /// lies in it is refined. Every refine gets an answer, also without a window (the original only wrote a line then).
    async fn on_dragon_soul_refine(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientDragonSoulRefine::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let (kind, slots) = match dragon_soul::window_request(&request) {
            Some(RefineWindowRequest::Close) => {
                self.soul_refine_open = false;
                return Ok(());
            }
            Some(RefineWindowRequest::Refine(kind, slots)) => (kind, slots),
            None => return Ok(()),
        };
        let (true, Some(character), Some(tables)) = (self.soul_refine_open, &mut self.character, self.context.tables.current()) else {
            self.send_info("[SYSTEM ERROR]You cannot upgrade dragon soul without refine window.").await?;
            return self.stream.send(&dragon_soul::window_packet(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, None)).await;
        };
        let before = Holdings::of(character);
        let change = character.refine_stones(kind, &slots, &tables, &self.context.item_ids, &mut self.random);
        self.record(event_log::dragon_soul_refine(change.packets.last().is_some_and(|answer| dragon_soul::is_success_answer(answer)), &self.change_since(Some(&before))));
        self.apply_item_change(change).await?;
        self.save_character();
        Ok(())
    }

    /// Original `CInputDB::AffectLoad`: the stored effects arrive; they start when the character is in the game.
    async fn on_affects_loaded(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        // `u32 player id | u32 count | count effects`.
        let mut input = frame.payload.get(8..).unwrap_or_default();
        let count = frame.payload.get(4..8).map_or(0, |bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize);
        if count > input.len() / <AffectElement as WireCodec>::WIRE_SIZE {
            warn!("malformed DG_AFFECT_LOAD");
            return Ok(());
        }
        let affects: Result<Vec<AffectElement>, _> = (0..count).map(|_| AffectElement::decode(&mut input)).collect();
        let Ok(affects) = affects else {
            warn!("malformed DG_AFFECT_LOAD");
            return Ok(());
        };
        self.pending_affects = Some(affects);
        if self.phase == ConnectionPhase::Game { self.resume_stored_affects().await } else { Ok(()) }
    }

    /// The stored effects of a character that is in the game start again.
    async fn resume_stored_affects(&mut self) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&mut self.character, self.context.tables.current()) else { return Ok(()) };
        let Some(affects) = self.pending_affects.take() else { return Ok(()) };
        let look_before = character.effect_look();
        let packets = character.resume_affects(&affects, Some(&tables));
        let change = character.resume_alchemy(&affects, &tables);
        let is_look_changed = character.effect_look() != look_before;
        for packet in &packets {
            self.stream.send(packet).await?;
        }
        self.apply_item_change(change).await?;
        if is_look_changed { self.after_affects_changed().await } else { Ok(()) }
    }

    /// Tells the db service which effects started or ended since the last time (original `AddAffect` / `RemoveAffect`,
    /// which send it at once).
    fn store_affects(&mut self) {
        let Some(character) = &mut self.character else { return };
        let (pid, changes) = (character.player_id(), character.take_affect_changes());
        if self.affects_handed_over {
            return;
        }
        for change in changes {
            match change {
                AffectChange::Started(elem) => self.db.send(game_to_db::ADD_AFFECT, Bytes::from(AddAffect { pid, elem }.to_wire_bytes())),
                AffectChange::Ended { kind, apply_on } => self.db.send(game_to_db::REMOVE_AFFECT, Bytes::from(RemoveAffect { pid, kind, apply_on }.to_wire_bytes())),
            }
        }
    }

    /// The character leaves the game: its effects are stored with the time they have left (original `SaveAffect`).
    /// They do not run on while it is away.
    fn store_running_affects(&mut self) {
        self.store_affects();
        let Some(character) = self.character.as_ref().filter(|_| !self.affects_handed_over) else { return };
        for elem in character.stored_affects() {
            self.db.send(game_to_db::ADD_AFFECT, Bytes::from(AddAffect { pid: character.player_id(), elem }.to_wire_bytes()));
        }
    }

    /// Original `CInputMain::ItemMove`: an item is dragged to another cell.
    async fn on_item_move(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ItemMove::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.is_on_trade_table(&[&request.cell, &request.cell_to]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return self.send_info(dragon_soul::REFINE_WINDOW_OPEN_LINE).await;
        }
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let change = character.move_item(&request.cell, &request.cell_to, u32::try_from(request.count).unwrap_or(0), &self.context.item_ids, tables.as_deref());
        self.apply_item_change(change).await
    }

    /// Tells the client what an item action did and hands the changed items to the db service.
    async fn apply_item_change(&mut self, mut change: ItemChange) -> Result<(), StreamError> {
        // A pet goes when its item does.
        if let Some(character) = self.character.as_mut().filter(|character| character.has_lost_pet_item()) {
            self.pet = None;
            let without_pet = character.pet_dismissed(self.context.tables.current().as_deref());
            change.packets.extend(without_pet.packets);
            change.saves.extend(without_pet.saves);
        }
        if let Some(line) = change.info_line {
            self.send_info(line).await?;
        }
        for packet in &change.packets {
            self.stream.send(packet).await?;
        }
        for item in &change.saves {
            self.db.send(game_to_db::ITEM_SAVE, Bytes::from(item.to_wire_bytes()));
        }
        // A hotbar slot does not outlive its item.
        for packet in self.character.as_mut().map(PlayerCharacter::forget_quickslots_of_missing_items).unwrap_or_default() {
            self.stream.send(&packet).await?;
        }
        if let Some(character) = &self.character {
            // New items without room fall at the character's feet, its own for a while (original `AutoGiveItem`).
            let (x, y, _) = character.position();
            let map_index = character.map_index();
            let tables = self.context.tables.current();
            self.record(change.to_ground.iter().map(|item| EventDraft::new(GameEventKind::ItemDrop).item(event_log::event_item(item)).detail(event_log::NO_ROOM)));
            for item in &change.to_ground {
                let undroppable = tables.as_deref().and_then(|tables| tables.item(item.vnum)).is_some_and(|proto| proto.anti_flags & ITEM_ANTIFLAG_DROP != 0);
                let owner = Owner { player_id: character.player_id(), name: character.name() };
                let ownership_ms = if undroppable { AUTO_GIVE_UNDROPPABLE_OWNERSHIP_MS } else { AUTO_GIVE_OWNERSHIP_MS };
                // It is made already: it is picked up with what it has.
                let drop = GroundDrop { original: Some(item.clone()), lifetime_ms: AUTO_GIVE_LIFETIME_MS, ownership_ms, ..GroundDrop::new(map_index, (x, y), item.vnum, item.count, Some(owner), false) };
                self.context.ground_items.lock().expect("ground items poisoned").drop_item(&self.context.world, self.context.next_vid(), drop, now_ms());
            }
            // Items used up are deleted for good (`GD_ITEM_DESTROY`: item id and player id).
            for item_id in &change.destroys {
                self.destroy_stored_item(*item_id);
            }
            for effect in &change.shown_to_all {
                self.context.world.broadcast_around(character.vid(), effect.clone());
            }
        }
        if let Some(character) = &self.character {
            // New armor changes how hard monsters hit.
            let tables = self.context.tables.current();
            self.context.world.update_defense(character.vid(), character.defender_profile(tables.as_deref()));
            self.context.world.update_riding(character.vid(), character.is_riding());
        }
        // The players in sight see the bare look first, then the final one (see `ItemChange::intermediate_looks`).
        if let Some(character) = &self.character {
            for look in &change.intermediate_looks {
                self.context.world.broadcast_to_others(character.vid(), look.clone());
            }
        }
        if let (true, Some(member), Some(character)) = (change.appearance_changed, &self.world_member, &self.character) {
            let appearance = character.appearance_packets();
            let look = if change.mount_changed { appearance.clone() } else { character.update_packet().to_wire_bytes() };
            member.appearance_changed(&look, appearance);
        }
        self.settle_walking_mount();
        self.store_affects();
        Ok(())
    }

    /// `GD_ITEM_DESTROY`: the db service deletes an item of the character.
    fn destroy_stored_item(&self, item_id: u32) {
        let Some(character) = &self.character else { return };
        let mut payload = bytes::BytesMut::new();
        payload.extend_from_slice(&item_id.to_le_bytes());
        payload.extend_from_slice(&character.player_id().to_le_bytes());
        self.db.send(game_to_db::ITEM_DESTROY, payload.freeze());
    }

    /// Original `CInputDB::ItemLoad`: the carried and worn items arrive; the client's windows are filled and the
    /// points are sent again (items change them).
    async fn on_items_loaded(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.inventory.is_loaded() {
            return Ok(());
        }
        let Ok(items) = Inventory::decode_payload(&frame.payload) else {
            warn!("malformed DG_ITEM_LOAD");
            return Ok(());
        };
        let tables = self.context.tables.current();
        character.inventory.load(items, tables.as_deref());
        // Items of an always magic kind that have no bonuses get them now (original `CreateItem` for a loaded item).
        if let Some(tables) = tables.as_deref() {
            for item in character.complete_always_magic_items(tables, &mut self.random) {
                self.db.send(game_to_db::ITEM_SAVE, Bytes::from(item.to_wire_bytes()));
            }
        }
        // Worn weapons and armor decide the look (original `EquipTo` -> `SetPart`).
        character.equipment_loaded(tables.as_deref());
        info!(name = %character.name(), items = character.inventory.len(), "items loaded");
        let (packets, points) = (character.inventory.item_set_packets(tables.as_deref()), character.points_packet());
        for packet in packets {
            self.stream.send(&packet.to_wire_bytes()).await?;
        }
        self.stream.send(&points.to_wire_bytes()).await?;
        // A client that is quick to finish loading enters the game before its items arrive from the db service:
        // the character then stands in the world without what it wears. Now that the look is known, the client
        // itself, everybody in sight and whoever comes into sight later get it.
        if let (Some(member), Some(character)) = (&self.world_member, &self.character) {
            self.context.world.update_riding(character.vid(), character.is_riding());
            // A rider appears anew: the client reads the mount only then (`ItemChange::mount_changed`).
            if character.is_riding() {
                let appearance = character.appearance_packets();
                member.appearance_changed(&appearance, appearance.clone());
                self.stream.send(&appearance).await?;
            } else {
                self.send_look_update().await?;
            }
        }
        self.settle_walking_mount();
        self.resume_pet().await
    }

    /// Original `CInputDB::QuestLoad`: the quest flags of the character arrive (`u32 count | count rows`).
    fn on_quests_loaded(&mut self, frame: &DbFrame) {
        let Some(character) = &mut self.character else { return };
        let mut input = &frame.payload[..];
        let count = if input.len() >= 4 { u32::from_le_bytes([input[0], input[1], input[2], input[3]]) as usize } else { return };
        input = &input[4..];
        if count > input.len() / <QuestTable as WireCodec>::WIRE_SIZE {
            warn!("malformed DG_QUEST_LOAD");
            return;
        }
        let rows: Result<Vec<QuestTable>, _> = (0..count).map(|_| QuestTable::decode(&mut input)).collect();
        let Ok(rows) = rows else { return warn!("malformed DG_QUEST_LOAD") };
        let first_delivery = !character.quests.is_loaded();
        character.quests.load(&rows);
        info!(name = %character.name(), flags = rows.len(), "quests loaded");
        // Flags that come after the character entered the game start the login scripts and the letters now; the
        // ones that come before wait for the entering (original: `Login` here in the game phase, otherwise a
        // `quest_login_event` that waits for it).
        if first_delivery && self.phase == ConnectionPhase::Game {
            self.quest_command(|link| QuestCommand::Login { link });
        }
    }

    /// Original `CInputDB::PlayerLoad`: the db service delivered the character. It moves to the loading phase
    /// and the client gets everything it needs to build the world around it before it asks to enter.
    async fn on_player_loaded(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let (Ok(mut table), Some(account)) = (PlayerTable::decode(&mut &frame.payload[..]), &self.account) else { return Ok(()) };
        if self.character.is_some() || self.phase != ConnectionPhase::Select {
            warn!("a character was loaded while one is already in the game");
            return Ok(());
        }
        // A character standing outside every map is sent to the capital of its empire.
        if self.context.regions.map_index_at(table.x, table.y) == 0 {
            let (x, y) = EMPIRE_START_POSITIONS.get(usize::from(account.empire).wrapping_sub(1)).copied().unwrap_or(EMPIRE_START_POSITIONS[0]);
            warn!(name = %table.name.to_text_lossy(), x = table.x, y = table.y, "the saved position is on no map, moving to the empire start");
            (table.x, table.y) = (x, y);
        }
        table.map_index = self.map_of_arrival(self.context.regions.map_of_stored_place(table.map_index, table.x, table.y), table.id);
        let mut character = PlayerCharacter::new(self.context.next_vid(), table, account.empire);
        // The game masters table decides what this character may do (original `SetGMLevel`).
        if let Some(tables) = self.context.tables.current() {
            character.set_gm_level(GmLevel::of_character(&tables.admins, &character.name(), &account.login.to_text_lossy()));
        }
        info!(name = %character.name(), vid = character.vid(), "character loaded");
        self.set_phase(ConnectionPhase::Loading).await?;
        self.stream.send(&character.main_character_packet().to_wire_bytes()).await?;
        self.stream.send(&character.points_packet().to_wire_bytes()).await?;
        self.stream.send(&character.skill_level_packet().to_wire_bytes()).await?;
        // The stored hotbar (original `CInputDB::PlayerLoad` sets every slot, which answers with its packet).
        for packet in character.quickslot_login_packets() {
            self.stream.send(&packet).await?;
        }
        self.character = Some(character);
        self.breaking = None;
        self.soul_refine_open = false;
        self.pending_affects = None;
        self.affects_handed_over = false;
        Ok(())
    }

    /// The map a character that comes into the game is on: the private copy it was sent to while that exists and lets it
    /// in, otherwise the map the copy was made of (original `GetValidLocation`).
    fn map_of_arrival(&self, map_index: i32, player_id: u32) -> i32 {
        if is_instance(map_index) && !self.context.map_instances.lock().expect("map instances poisoned").arrive(map_index, player_id, now_ms()) {
            info!(map_index, player_id, "the private map is gone or not for this player, it stays outside");
            return base_map(map_index);
        }
        map_index
    }

    /// Original `CInputLogin::Entergame`: the client finished loading; the character appears in the world.
    async fn on_enter_game(&mut self) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return self.close().await };
        // A member of a party is seen as one from the first moment.
        character.set_party(self.context.parties.lock().expect("parties poisoned").bonuses_of(character.player_id()));
        // The private copy of the map may be gone since the client began to load.
        let (map_index, player_id) = (character.map_index(), character.player_id());
        let map_index = self.map_of_arrival(map_index, player_id);
        let Some(character) = &mut self.character else { return self.close().await };
        character.set_map_index(map_index);
        let (name, add, info, update) = (character.name(), character.character_add_packet(), character.additional_info_packet(), character.update_packet());
        self.set_phase(ConnectionPhase::Game).await?;
        info!(%name, "entered the game");
        // The character joins the world: the players in sight appear on this client and it on theirs.
        if let Some(character) = &self.character {
            let (x, y, _) = character.position();
            let map_index = character.map_index();
            let (member, inbox) = self.context.world.join(character.vid(), &character.name(), map_index, x, y, character.appearance_packets());
            (self.world_member, self.world_inbox) = (Some(member), Some(inbox));
            // Emotions for two ask for the sex of the partner.
            self.context.world.attach_race(character.vid(), character.job_index());
            // Quests look for players of a level and a skill group.
            self.context.world.update_progress(character.vid(), character.progress());
            self.context.world.attach_player_id(character.vid(), character.player_id());
            self.context.world.introduce(character.vid(), character.table().name, character.empire());
            self.context.world.update_riding(character.vid(), character.is_riding());
            // Monsters hit the character through its vitals and the defense the world knows.
            let tables = self.context.tables.current();
            self.context.world.attach_vitals(character.vid(), Arc::clone(&character.vitals), character.defender_profile(tables.as_deref()));
            let (events, received) = tokio::sync::mpsc::unbounded_channel();
            self.context.world.attach_events(character.vid(), events);
            self.player_events = Some(received);
        }
        // The quest thread reaches the player through this link.
        if let Some(character) = &self.character {
            let (tasks, received) = tokio::sync::mpsc::unbounded_channel();
            self.quest_link = Some(PlayerLink::new(character.player_id(), tasks));
            self.quest_tasks = Some(received);
        }
        let mut recovery_timer = tokio::time::interval_at(tokio::time::Instant::now() + RECOVERY_INTERVAL, RECOVERY_INTERVAL);
        recovery_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.recovery_timer = Some(recovery_timer);
        let mut potion_timer = tokio::time::interval(std::time::Duration::from_secs(1));
        potion_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.potion_timer = Some(potion_timer);
        let accessory_interval = std::time::Duration::from_secs(crate::accessory_sockets::WEAR_DOWN_INTERVAL_SECONDS as u64);
        let mut accessory_timer = tokio::time::interval_at(tokio::time::Instant::now() + accessory_interval, accessory_interval);
        accessory_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.accessory_timer = Some(accessory_timer);
        let mut save_timer = tokio::time::interval_at(tokio::time::Instant::now() + SAVE_INTERVAL, SAVE_INTERVAL);
        save_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.save_timer = Some(save_timer);
        self.stream.send(&add.to_wire_bytes()).await?;
        self.stream.send(&info.to_wire_bytes()).await?;
        self.stream.send(&update.to_wire_bytes()).await?;
        // The server clock (original `get_global_time`, unix seconds) and the channel this core belongs to.
        self.stream.send(&Time { header: game_to_client::TIME, time: unix_seconds() as i32 }.to_wire_bytes()).await?;
        self.stream.send(&Channel { header: game_to_client::CHANNEL, channel: self.context.channel }.to_wire_bytes()).await?;
        // Game masters get the console of the client (original `ChatPacket(CHAT_TYPE_COMMAND, "ConsoleEnable")`).
        if self.character.as_ref().is_some_and(|character| character.gm_level().is_game_master()) {
            self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, "ConsoleEnable")).await?;
        }
        // Login scripts run and the quests the player is in show their letters (original `CQuestManager::Login`). When the
        // quest flags are not there yet, they start it when they come (`on_quests_loaded`).
        if self.character.as_ref().is_some_and(|character| character.quests.is_loaded()) {
            self.quest_command(|link| QuestCommand::Login { link });
        }
        self.announce_block_mode(false).await?;
        self.report_entered();
        self.enter_party_view();
        self.settle_walking_mount();
        self.enter_dungeon_view().await?;
        self.resume_pet().await?;
        self.send_wardrobe().await?;
        self.resume_stored_affects().await
    }

    /// Original `CInputMain::Chat`: a line of text typed by the player.
    async fn on_chat(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientChat::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let text = packet.bytes.get(<ClientChat as WireCodec>::WIRE_SIZE..).unwrap_or_default();
        match chat::interpret_chat_text(text) {
            ChatInput::Exit(command) => self.start_exit(command).await,
            ChatInput::UnknownCommand(command) => self.run_command(&command).await,
            // Ordinary talk reaches everyone on the same map; with one connection per core that is the speaker.
            ChatInput::Speech(message) if request.kind == chat::CHAT_TYPE_TALKING => {
                self.record_speech(&message);
                let Some(character) = &self.character else { return Ok(()) };
                let line = chat::speech_line(character.table().name.as_bytes(), &message);
                let packet = chat::chat_packet_bytes(chat::CHAT_TYPE_TALKING, character.vid(), character.empire(), &line);
                match &self.world_member {
                    // Everybody on the map hears it, the speaker too.
                    Some(member) => {
                        member.say_on_map(&packet);
                        Ok(())
                    }
                    None => self.stream.send(&packet).await,
                }
            }
            ChatInput::Speech(message) if request.kind == chat::CHAT_TYPE_PARTY => self.say_to_party(&message).await,
            ChatInput::Speech(_) => {
                debug!(kind = request.kind, "chat kind not ported yet");
                Ok(())
            }
        }
    }

    /// Original `CInputMain::Whisper`: a private message to a player of this name. The db service brings it to a
    /// player on another core and answers when there is none (`on_relay_answer`).
    async fn on_whisper(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientWhisper::decode(&mut &packet.bytes[..]) else { return self.close().await };
        // An announced length below the fixed part is no whisper (the original closed the connection too).
        if usize::from(request.size) < <ClientWhisper as WireCodec>::WIRE_SIZE {
            return self.close().await;
        }
        if self.whisper_guard.is_flooding(now_ms()) {
            info!("too many whispers in a few seconds, the connection is closed");
            return self.close().await;
        }
        let Some(character) = &self.character else { return Ok(()) };
        if character.has_affect(AFFECT_BLOCK_CHAT) {
            return self.send_info(whisper::CHAT_BLOCKED_LINE).await;
        }
        let target_name = request.name_to.to_text_lossy();
        if character.name().eq_ignore_ascii_case(&target_name) {
            return Ok(());
        }
        let target = self.context.world.addressed_player(&target_name, character.vid());
        match whisper::check_delivery(BlockMode::stored_in(&character.quests), target.map(|target| target.block_mode)) {
            // Perhaps on another core.
            Ok(()) | Err(WhisperRefusal::NotInGame) => {}
            Err(refusal) => return self.stream.send(&whisper::refusal_packet(refusal, request.name_to)).await,
        }
        let tables = self.context.tables.current();
        let raw_text = packet.bytes.get(<ClientWhisper as WireCodec>::WIRE_SIZE..).unwrap_or_default();
        match whisper::prepare_text(raw_text, tables.as_deref().map_or(&[], |tables| &tables.banned_words)) {
            WhisperText::Empty => Ok(()),
            WhisperText::ColorsWithoutLink => match tables.as_deref().and_then(|tables| tables.item(whisper::ITEM_PRISM)) {
                Some(prism) => self.stream.send(&whisper::colors_refused_packet(request.name_to, prism.locale_name.as_bytes())).await,
                None => Ok(()),
            },
            WhisperText::Message { text, has_links } => {
                let message = whisper::message_packet(character.table().name, character.empire(), character.gm_level().is_game_master(), &text, has_links);
                match target {
                    Some(target) => self.context.world.send_to(target.vid, message),
                    None => {
                        let request = RelayRequest::Whisper { whisper: RelayedWhisper { target_name: Packed(request.name_to), packet: message } };
                        self.db.send(GAME_TO_DB_RELAY, Bytes::from(request.to_message_bytes()));
                    }
                }
                Ok(())
            }
        }
    }

    /// A whisper to a player on another core did not arrive.
    async fn on_relay_answer(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        match RelayDelivery::from_message_bytes(&frame.payload) {
            // Meanwhile the player may have left the game for the character selection.
            Ok(RelayDelivery::WhisperRefused { target_name: Packed(target_name), refusal }) if self.phase == ConnectionPhase::Game => self.stream.send(&whisper::refusal_packet(refusal, target_name)).await,
            Ok(_) => Ok(()),
            Err(error) => {
                warn!(%error, "the answer to a message for another core cannot be read");
                Ok(())
            }
        }
    }

    /// The world learns what the player refuses, and the client when the player just chose it (`was_chosen`) or refuses
    /// anything (original `SetBlockMode`, `SetBlockModeForce`).
    async fn announce_block_mode(&mut self, was_chosen: bool) -> Result<(), StreamError> {
        let Some(character) = &self.character else { return Ok(()) };
        let block_mode = BlockMode::stored_in(&character.quests);
        self.context.world.update_block_mode(character.vid(), block_mode);
        if was_chosen || block_mode != BlockMode::default() {
            self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, &block_mode.client_command())).await?;
        }
        Ok(())
    }

    /// Original `CInputMain::Move`: the client reports where it walks. The position is taken as it comes (the
    /// original checked speed and distance and replayed the walk on the server; that arrives with the world).
    async fn on_move(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(movement) = ClientMove::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &mut self.character else { return Ok(()) };
        let (old_x, old_y, _) = character.position();
        character.move_to(movement.x, movement.y, movement.rot);
        character.set_map_index(self.context.regions.map_after_step(character.map_index(), movement.x, movement.y));
        // The others get the step with the time it takes (original: only a walk has a duration).
        let duration = if movement.func == MOVE_FUNCTION_WALK {
            let distance = (((movement.x - old_x) as f32).powi(2) + ((movement.y - old_y) as f32).powi(2)).sqrt();
            world::move_duration(distance, movement.time, self.last_move_time)
        } else {
            0
        };
        self.last_move_time = Some(movement.time);
        let function = u32::from(movement.func);
        let has_new_place = (movement.x, movement.y) != (old_x, old_y);
        let now = tokio::time::Instant::now();
        if movement.func != MOVE_FUNCTION_WALK {
            self.activity.stopped(now);
        }
        if has_new_place || function & FUNC_SKILL != 0 {
            self.activity.moved(now, std::time::Duration::from_millis(u64::from(duration)));
        }
        // Swinging the weapon is an attack, whether it hits somebody or not.
        if matches!(function, FUNC_ATTACK | FUNC_COMBO) {
            self.after_own_attack().await?;
        }
        let Some(character) = &self.character else { return Ok(()) };
        if let Some(member) = &self.world_member {
            let step = ServerMove {
                header: game_to_client::MOVE,
                func: movement.func,
                arg: movement.arg,
                rot: movement.rot,
                vid: character.vid(),
                x: movement.x,
                y: movement.y,
                time: movement.time,
                duration,
            };
            let map_index = character.map_index();
            if movement.func == MOVE_FUNCTION_WALK {
                let walk = WalkPath { from: (old_x, old_y), started_ms: now_ms(), duration_ms: duration };
                member.walked(map_index, movement.x, movement.y, &step.to_wire_bytes(), character.appearance_packets(), walk);
            } else {
                member.moved(map_index, movement.x, movement.y, &step.to_wire_bytes(), character.appearance_packets());
            }
        }
        self.end_trade_out_of_reach();
        self.report_presence();
        Ok(())
    }

    /// Original `CInputMain::Target`: the player selects something; a monster answers with its health bar.
    async fn on_target(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientTarget::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &self.character else { return Ok(()) };
        let target_packet = self.context.population.lock().expect("population poisoned").select(character.vid(), request.vid);
        match target_packet {
            Some(bytes) => self.stream.send(&bytes).await,
            None => Ok(()),
        }
    }

    /// What a quest function asked of this player: runs on the character, then the packets it produced go out.
    async fn on_quest_task(&mut self, task: PlayerTask) -> Result<(), StreamError> {
        // Without a character the task is dropped; the quest thread, waiting for its answer, learns the player is gone.
        let Some(character) = &mut self.character else { return Ok(()) };
        let (progress_before, before) = (character.progress(), Holdings::of(character));
        let mut access = PlayerAccess::new(character, Arc::clone(&self.context.item_ids), self.context.tables.current(), Arc::clone(&self.context.regions)).with_population(Arc::clone(&self.context.population)).with_world(Arc::clone(&self.context.world)).with_parties(Arc::clone(&self.context.parties));
        task(&mut access);
        let (packets, change, requests, quest) = (access.packets, access.item_change, access.requests, access.quest);
        if let Some(quest) = &quest {
            let experience = requests.iter().map(|request| if let ConnectionRequest::GiveExperience { amount } = request { *amount } else { 0 }).sum();
            self.record(event_log::quest_effects(quest, &self.change_since(Some(&before)), experience));
        }
        for packet in packets {
            self.stream.send(&packet).await?;
        }
        self.apply_item_change(change).await?;
        // A quest may have changed the level or the skill group (the skill master).
        if let Some(character) = self.character.as_ref().filter(|character| character.progress() != progress_before) {
            self.context.world.update_progress(character.vid(), character.progress());
            self.report_presence();
        }
        for request in requests {
            match request {
                ConnectionRequest::UnhandledClick { vid, npc_vnum } => {
                    let tables = self.context.tables.current();
                    // Only shopkeepers do something when nothing else answers a click.
                    if tables.as_deref().and_then(|tables| tables.mobs.get(&npc_vnum)).is_some_and(|mob| u32::from(mob.on_click_type) == hyunasf_protocol::generated::constants::ON_CLICK_SHOP) {
                        self.start_shop(vid, npc_vnum, None).await?;
                    }
                }
                ConnectionRequest::OpenShop { vid, npc_vnum, shop_vnum } => self.start_shop(vid, npc_vnum, shop_vnum).await?,
                ConnectionRequest::Warp { x, y } => self.warp_to(WarpPlace::shared(x, y)).await?,
                ConnectionRequest::GiveExperience { amount } => self.apply_experience(amount).await?,
                // Original `DragonSoul_RefineWindow_Open`.
                ConnectionRequest::OpenDragonSoulRefine => {
                    self.soul_refine_open = true;
                    self.stream.send(&dragon_soul::window_packet(DS_SUB_HEADER_OPEN, None)).await?;
                }
                ConnectionRequest::SetSafeboxSize { size } => self.set_safebox_size(size),
                ConnectionRequest::SexChanged => self.on_sex_changed().await?,
                ConnectionRequest::AffectsChanged => self.after_affects_changed().await?,
            }
        }
        Ok(())
    }

    /// Sends a command to the quest thread on behalf of this player.
    fn quest_command(&self, command: impl FnOnce(PlayerLink) -> QuestCommand) {
        if let (Some(quests), Some(link)) = (&self.context.quests, &self.quest_link) {
            quests.send(command(link.clone()));
        }
    }

    /// Original `CShopManager::StartShopping`: the shop of a shopkeeper (or the shop with `shop_vnum`) opens.
    async fn start_shop(&mut self, keeper_vid: u32, npc_vnum: u32, shop_vnum: Option<u32>) -> Result<(), StreamError> {
        let (Some(character), Some(tables)) = (&self.character, self.context.tables.current()) else { return Ok(()) };
        if self.open_shop.is_some() {
            return Ok(());
        }
        if self.is_trading() || self.has_exclusive_window() {
            return self.send_info(trade::NO_SHOP_DURING_TRADE_LINE).await;
        }
        let (keeper_place, keeper_empire) = {
            let population = self.context.population.lock().expect("population poisoned");
            (population.place_of(keeper_vid), population.empire_of(keeper_vid))
        };
        let here = character.map_place();
        if keeper_place.is_some_and(|keeper| keeper.map_index != here.map_index || crate::mob_ai::distance((here.x, here.y), (keeper.x, keeper.y)) >= shop::SHOP_START_DISTANCE_UNITS as f32) {
            debug!("the shopkeeper is too far");
            return Ok(());
        }
        let table = shop_vnum.or_else(|| tables.shop_by_npc.get(&npc_vnum).copied()).and_then(|vnum| tables.shops.get(&vnum));
        let Some(table) = table else {
            debug!(npc_vnum, "no shop for this NPC");
            return Ok(());
        };
        let shop = NpcShop::from_table(table, &tables);
        let other_empire = keeper_empire.is_some_and(|empire| empire != character.empire());
        let packet = shop.start_packet(keeper_vid, other_empire);
        self.open_shop = Some(OpenShop { shop, keeper_vid });
        self.tell_world_of_open_windows();
        self.stream.send(&packet).await
    }

    /// Original `CInputMain::Shop`: the player closes the window, buys or sells.
    async fn on_shop_request(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = hyunasf_protocol::generated::client_to_game::Shop::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let body = &packet.bytes[<hyunasf_protocol::generated::client_to_game::Shop as WireCodec>::WIRE_SIZE..];
        match request.subheader {
            shop::request::END => self.close_shop().await,
            shop::request::BUY => match body.get(1) {
                Some(&position) => self.buy_from_shop(usize::from(position)).await,
                None => Ok(()),
            },
            shop::request::SELL => match body.first() {
                Some(&cell) => self.sell_to_shop(u16::from(cell), 0).await,
                None => Ok(()),
            },
            shop::request::SELL2 if body.len() >= 3 => self.sell_to_shop(u16::from(body[0]), u32::from(u16::from_le_bytes([body[1], body[2]]))).await,
            _ => Ok(()),
        }
    }

    /// The extended inventory sells with a 16 bit cell.
    async fn on_sell_renewal(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = SellRenewal::decode(&mut &packet.bytes[..]) else { return self.close().await };
        self.sell_to_shop(request.slot, u32::try_from(request.count).unwrap_or(0)).await
    }

    async fn close_shop(&mut self) -> Result<(), StreamError> {
        if self.open_shop.take().is_some() {
            self.tell_world_of_open_windows();
            self.stream.send(&shop::answer_packet(shop::answer::END)).await?;
        }
        Ok(())
    }

    /// Original `CShopManager::Buy`.
    async fn buy_from_shop(&mut self, position: usize) -> Result<(), StreamError> {
        if self.soul_refine_open {
            return Ok(());
        }
        let (Some(open), Some(character), Some(tables)) = (&self.open_shop, &mut self.character, self.context.tables.current()) else { return Ok(()) };
        // Walking away from the shopkeeper ends the deal.
        let keeper_place = self.context.population.lock().expect("population poisoned").place_of(open.keeper_vid);
        let here = character.map_place();
        if keeper_place.is_some_and(|keeper| keeper.map_index != here.map_index || crate::mob_ai::distance((here.x, here.y), (keeper.x, keeper.y)) > shop::SHOP_TRADE_DISTANCE_UNITS as f32) {
            return self.send_info("[LS;877]").await;
        }
        if position >= shop::SHOP_ITEM_SLOT_COUNT {
            return self.stream.send(&shop::answer_packet(shop::answer::INVALID_POS)).await;
        }
        let slot = open.shop.slot(position).unwrap_or(shop::ShopSlot { vnum: 0, count: 0, price: 0, cheque: 0 });
        let (keeper_vid, before) = (open.keeper_vid, Holdings::of(character));
        match shop::buy(character, slot, &self.context.item_ids, &tables, &mut self.random) {
            Ok(change) => {
                self.record(event_log::shop_deal(GameEventKind::NpcShopBuy, &self.change_since(Some(&before)), self.vnum_of_npc(keeper_vid)));
                self.apply_item_change(change).await?;
                self.save_character();
                self.stream.send(&shop::answer_packet(shop::answer::OK)).await
            }
            Err(subheader) => self.stream.send(&shop::answer_packet(subheader)).await,
        }
    }

    fn vnum_of_npc(&self, vid: u32) -> Option<u32> {
        self.context.population.lock().expect("population poisoned").vnum_of(vid)
    }

    /// Original `CShopManager::Sell`.
    async fn sell_to_shop(&mut self, cell: u16, count: u32) -> Result<(), StreamError> {
        if self.is_on_trade_table(&[&inventory::client_cell((inventory::WINDOW_INVENTORY, cell))]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return Ok(());
        }
        let (Some(character), Some(tables)) = (&mut self.character, self.context.tables.current()) else { return Ok(()) };
        let before = Holdings::of(character);
        match shop::sell(character, cell, count, &tables) {
            Ok((change, _paid)) => {
                // The client may sell without an open window (the extended inventory); then no shopkeeper is named.
                let keeper_vnum = self.open_shop.as_ref().and_then(|open| self.vnum_of_npc(open.keeper_vid));
                self.record(event_log::shop_deal(GameEventKind::NpcShopSell, &self.change_since(Some(&before)), keeper_vnum));
                self.apply_item_change(change).await
            }
            Err(shop::SellRefusal::PurseFull) => self.send_info("[LS;811]").await,
            Err(shop::SellRefusal::Silent) => Ok(()),
        }
    }

    /// Original `CInputMain::OnClick`: the player clicked a character; the quests of its vnum may answer.
    async fn on_click(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = OnClick::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let (npc_vnum, npc_empire) = {
            let population = self.context.population.lock().expect("population poisoned");
            (population.vnum_of(request.vid), population.empire_of(request.vid).unwrap_or(0))
        };
        if let Some(npc_vnum) = npc_vnum {
            info!(vid = request.vid, npc_vnum, "clicked a character the quests may know");
            self.quest_command(|link| QuestCommand::Click { link, npc_vid: request.vid, npc_vnum, npc_empire });
        } else if let Some(player) = self.context.world.place_of_player(request.vid) {
            self.quest_command(|link| QuestCommand::ClickPlayer { link, player_vid: request.vid, race: player.race.map_or(0, u32::from) });
        }
        Ok(())
    }

    /// Original `CInputMain::ScriptAnswer`: an answer above 250 means "next", anything else picks an entry.
    async fn on_script_answer(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ScriptAnswer::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if request.answer > QUEST_NEXT_ANSWER {
            self.quest_command(|link| QuestCommand::Resume { link });
        } else {
            self.quest_command(|link| QuestCommand::Select { link, selection: usize::from(request.answer) });
        }
        Ok(())
    }

    /// The player clicked the letter of a quest, or a quest of the quest list.
    async fn on_script_button(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ScriptButton::decode(&mut &packet.bytes[..]) else { return self.close().await };
        // The quest list asks about a quest with the same packet, the highest bit set (original `CInputMain::ScriptButton`).
        if request.idx & QUEST_INFO_BUTTON_BIT != 0 {
            self.quest_command(|link| QuestCommand::Info { link, quest_index: request.idx & !QUEST_INFO_BUTTON_BIT });
        } else {
            self.quest_command(|link| QuestCommand::Button { link, quest_index: request.idx });
        }
        Ok(())
    }

    async fn on_script_select_item(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ScriptSelectItem::decode(&mut &packet.bytes[..]) else { return self.close().await };
        self.quest_command(|link| QuestCommand::SelectItem { link, cell: request.selection });
        Ok(())
    }

    async fn on_quest_input(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = QuestInputString::decode(&mut &packet.bytes[..]) else { return self.close().await };
        self.quest_command(|link| QuestCommand::Input { link, text: request.msg.to_text_lossy() });
        Ok(())
    }

    /// Original `CInputMain::Attack` + `CHARACTER::Attack` for a plain melee hit; skill attacks (`kind > 0`) go to
    /// [`Self::on_skill_attack`], arrows come with [`Self::on_shoot`]. Hits on targets that are out of reach or not
    /// attackable are dropped.
    async fn on_attack(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientAttack::decode(&mut &packet.bytes[..]) else { return self.close().await };
        debug!(kind = request.kind, victim = request.vid, "attack received");
        if request.kind > 0 {
            return self.on_skill_attack(&request).await;
        }
        let tables = self.context.tables.current();
        let Some(character) = &self.character else { return Ok(()) };
        if character.vitals.is_dead() {
            return Ok(());
        }
        let Some(attacker) = character.attacker_profile(tables.as_deref()) else {
            debug!("the attacker has no usable melee weapon");
            return Ok(());
        };
        let (attacker_x, attacker_y, _) = character.position();

        let report = {
            let mut population = self.context.population.lock().expect("population poisoned");
            let Some((victim_x, victim_y)) = population.attackable_position(request.vid, character.map_index()) else {
                debug!(victim = request.vid, "the victim is not an attackable monster");
                return Ok(());
            };
            // A little leniency over the real weapon reach: the client and the server positions drift apart.
            if (attacker_x - victim_x).abs() > ATTACK_REACH_UNITS || (attacker_y - victim_y).abs() > ATTACK_REACH_UNITS {
                debug!(attacker_x, attacker_y, victim_x, victim_y, "the victim is out of reach");
                return Ok(());
            }
            let Some(defender) = population.defender_profile(request.vid) else { return Ok(()) };
            let hit = combat::plain_hit(StrikeKind::Melee, &attacker, &defender, population.hit_points_of(request.vid), &mut self.random);
            population.hit(&self.context.world, request.vid, character.vid(), &hit, now_ms(), || self.context.next_vid()).map(|report| (report, hit.gains))
        };
        let Some((report, gains)) = report else { return Ok(()) };
        self.plain_hit_landed(report, &gains).await
    }

    /// The character attacks (original `OnMove(true)`): its camouflage and the protection after its revival are over, and
    /// everybody in sight sees it again.
    async fn after_own_attack(&mut self) -> Result<(), StreamError> {
        self.activity.attacked(tokio::time::Instant::now());
        let was_protected = self.end_revive_protection();
        let Some(packets) = self.character.as_mut().and_then(PlayerCharacter::end_camouflage) else {
            return if was_protected { self.send_look_update().await } else { Ok(()) };
        };
        for packet in packets {
            self.stream.send(&packet).await?;
        }
        self.after_affects_changed().await
    }

    /// The protection after a revival ends before its time (original `RemoveAffect(AFFECT_REVIVE_INVISIBLE)`). Whether
    /// there was one: the look has to be sent again then.
    fn end_revive_protection(&mut self) -> bool {
        let was_protected = self.character.as_ref().is_some_and(|character| character.vitals.end_protection());
        // A timer that still waits means the others see the old look, even when the time ran out this very moment.
        self.revive_deadline.take().is_some() || was_protected
    }

    /// What the attacker gets to know of its plain hit, and what it gets out of it.
    async fn plain_hit_landed(&mut self, report: population::HitReport, gains: &[HitGain]) -> Result<(), StreamError> {
        self.after_own_attack().await?;
        self.take_hit_gains(gains).await?;
        self.stream.send(&report.target_packet).await?;
        self.record_dungeon_damage(&report);
        if let Some(kill) = report.kill {
            population::credit_kill(&self.context.world, &self.context.parties, &kill);
        }
        Ok(())
    }

    /// The character gets what it drew out of a hit or a kill; its client learns the new values.
    async fn take_hit_gains(&mut self, gains: &[HitGain]) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        for packet in gains.iter().flat_map(|gain| character.take_hit_gain(*gain)) {
            self.stream.send(&packet).await?;
        }
        Ok(())
    }

    /// Original `CInputMain::UseSkill` + `CHARACTER::UseSkill`: the character starts a skill. The SP (or HP) is
    /// paid and the cooldown starts; the hits of an attack skill follow as attacks with the skill number.
    async fn on_use_skill(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientUseSkill::decode(&mut &packet.bytes[..]) else { return self.close().await };
        debug!(skill = request.vnum, victim = request.vid, "skill use received");
        let tables = self.context.tables.current();
        let Some(skill) = tables.as_deref().and_then(|tables| tables.skills.get(&request.vnum)) else { return Ok(()) };
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() || !character.may_use_skill(request.vnum) {
            debug!(skill = request.vnum, "the character may not use this skill");
            return Ok(());
        }
        // A toggle skill that runs is switched off by using it again (original `UseSkill`), without any cost.
        if skill.flag & skill_casting::FLAG_TOGGLE != 0 && skill.affect_flag != 0 && character.has_affect(request.vnum) {
            let packets = character.remove_affects_of(request.vnum);
            for packet in packets {
                self.stream.send(&packet).await?;
            }
            return self.after_affects_changed().await;
        }
        // Whoever uses a skill gives up the protection after its revival, even when the skill turns out to be too expensive
        // or still cools down (original `UseSkill`). Before the payment: a skill paid with hit points has to hurt.
        if self.end_revive_protection() {
            self.send_look_update().await?;
        }
        let Some(character) = &mut self.character else { return Ok(()) };
        let caster = character.skill_caster(request.vnum, tables.as_deref());
        let cost = skill_casting::cast_cost(skill, &caster, &mut self.random);
        let affordable = if cost.pays_with_hit_points { caster.hit_points > i64::from(cost.amount) } else { caster.spell_points >= i64::from(cost.amount) };
        if !affordable {
            return Ok(());
        }
        // The cooldown is checked before anything is paid, so a repeated press does not cost points.
        let max_hits = if skill.max_hit != 0 { skill.max_hit } else { -1 };
        if !character.skill_usage.begin(request.vnum, request.vid, cost.cooldown_ms, max_hits, now_ms()) {
            debug!(skill = request.vnum, "the skill still cools down");
            return Ok(());
        }
        let payment = if cost.pays_with_hit_points {
            character.vitals.take_damage(i64::from(cost.amount)).map(|hit| character.hit_points_change_packet(-i64::from(cost.amount), hit.hit_points))
        } else {
            character.spend_spell_points(cost.amount)
        };
        if let Some(packet) = payment {
            self.stream.send(&packet).await?;
        }
        // Before the effects of the skill: a camouflage that is cast now has to stay.
        if skill_casting::casting_is_an_attack(skill) {
            self.after_own_attack().await?;
        }
        let Some(character) = &self.character else { return Ok(()) };
        if skill.flag & skill_casting::FLAG_ATTACK == 0 {
            // Buffs, heals and the like act at once (original `ComputeSkill` right in `UseSkill`), on the
            // character itself or, when aimed at another player, on that one.
            let effects = skill_casting::support_effects(skill, &caster, &mut self.random);
            let own_vid = character.vid();
            let self_only = skill.flag & skill_casting::FLAG_SELF_ONLY != 0;
            if !self_only && self.reaches_the_party(skill, own_vid, request.vid) {
                let near = self.context.parties.lock().expect("parties poisoned").near_members_of(character.player_id());
                for member_vid in near.iter().filter(|member_vid| **member_vid != own_vid) {
                    self.context.world.notify(*member_vid, PlayerEvent::SkillEffects { skill_vnum: request.vnum, effects: effects.clone() });
                }
                // Those near the leader get it, wherever the caster is; when nobody is there, the caster alone (original
                // `ComputeSkillParty`).
                return if near.is_empty() || near.contains(&own_vid) { self.apply_skill_effects(request.vnum, &effects).await } else { Ok(()) };
            }
            if self_only || request.vid == 0 || request.vid == own_vid {
                return self.apply_skill_effects(request.vnum, &effects).await;
            }
            self.context.world.notify(request.vid, PlayerEvent::SkillEffects { skill_vnum: request.vnum, effects });
        }
        Ok(())
    }

    /// Support skill effects land on this character: the client's effect list, the points and the look change.
    async fn apply_skill_effects(&mut self, skill_vnum: u32, effects: &[skill_casting::SkillEffect]) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        for packet in character.apply_skill_effects(skill_vnum, effects) {
            self.stream.send(&packet).await?;
        }
        self.after_affects_changed().await
    }

    /// What follows a change of the effects: monsters see the new defense, everybody in sight the new look (the
    /// aura of a buff, the speed).
    async fn after_affects_changed(&mut self) -> Result<(), StreamError> {
        self.store_affects();
        if let Some(character) = &self.character {
            let tables = self.context.tables.current();
            self.context.world.update_defense(character.vid(), character.defender_profile(tables.as_deref()));
        }
        self.send_look_update().await
    }

    /// Original `CHARACTER::FlyTarget`: a flying skill names a target. Everybody in sight sees the projectile fly
    /// (`GC_FLY_TARGETING`); the target waits for the shot. `add` is the follow-up target of a multi target skill.
    async fn on_fly_targeting(&mut self, packet: &ClientPacket, add: bool) -> Result<(), StreamError> {
        let Ok(request) = ClientFlyTargeting::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let Some(character) = &self.character else { return Ok(()) };
        let target_place = self.context.population.lock().expect("population poisoned").place_of(request.target_vid).filter(|target| target.map_index == character.map_index());
        let (target_vid, x, y) = match target_place {
            Some(target) => (request.target_vid, target.x, target.y),
            // A shot at the ground (or at something that is not tracked): only the place is sent.
            None => (0, request.x, request.y),
        };
        if target_vid != 0 {
            if !add {
                // A new main shot forgets the targets of the last one.
                self.fly_targets.clear();
            }
            self.fly_targets.push(target_vid);
        }
        let header = if add { game_to_client::ADD_FLY_TARGETING } else { game_to_client::FLY_TARGETING };
        let flight = ServerFlyTargeting { header, shooter_vid: character.vid(), target_vid, x, y };
        self.context.world.broadcast_around(character.vid(), flight.to_wire_bytes());
        Ok(())
    }

    /// Original `CHARACTER::Shoot` + `CFuncShoot`: the shot is fired and hits the targets that were named: a plain
    /// arrow (kind 0) or a flying skill. Kind 1 is the bolt of a monster and nothing a player can fire.
    async fn on_shoot(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientShoot::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let targets = std::mem::take(&mut self.fly_targets);
        let skill_vnum = u32::from(request.kind);
        debug!(skill = skill_vnum, targets = targets.len(), "shot received");
        if request.kind == 0 {
            for target in targets {
                self.shoot_arrow_at(target).await?;
            }
            return Ok(());
        }
        let tables = self.context.tables.current();
        if request.kind == 1 || !tables.as_deref().is_some_and(|tables| tables.skills.contains_key(&skill_vnum)) {
            return Ok(());
        }
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() || !character.may_use_skill(skill_vnum) {
            return Ok(());
        }
        for target in targets {
            self.character.as_mut().expect("checked above").skill_usage.set_main_target(skill_vnum, target);
            self.hit_with_skill(skill_vnum, target).await?;
        }
        Ok(())
    }

    /// Original `CFuncShoot`, type 0: one plain arrow. It is refused without a word when the character cannot shoot,
    /// cannot pay for the shot or the target is out of reach.
    async fn shoot_arrow_at(&mut self, target_vid: u32) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() {
            return Ok(());
        }
        let (Some(cost), Some(archer)) = (character.plain_shot_cost(), character.archer_profile(tables.as_deref(), unix_seconds())) else {
            debug!("the character has no bow and arrows to shoot with");
            return Ok(());
        };
        let (archer_x, archer_y, _) = character.position();

        let (payment, report) = {
            let mut population = self.context.population.lock().expect("population poisoned");
            let Some(victim_position) = population.attackable_position(target_vid, character.map_index()) else { return Ok(()) };
            let distance = crate::mob_ai::distance((archer_x, archer_y), victim_position) as i32;
            if !archer.reaches(distance) {
                debug!(target = target_vid, distance, "the target is out of the bow's reach");
                return Ok(());
            }
            let Some(defender) = population.defender_profile(target_vid) else { return Ok(()) };
            let payment = if cost == 0 {
                None
            } else {
                let Some(payment) = character.spend_spell_points(cost) else { return Ok(()) };
                Some(payment)
            };
            let hit = combat::arrow_hit(&archer, &defender, distance, population.hit_points_of(target_vid), &mut self.random);
            (payment, population.hit(&self.context.world, target_vid, character.vid(), &hit, now_ms(), || self.context.next_vid()).map(|report| (report, hit.gains)))
        };
        if let Some(packet) = payment {
            self.stream.send(&packet).await?;
        }
        let Some((report, gains)) = report else { return Ok(()) };
        self.plain_hit_landed(report, &gains).await
    }

    /// Original `CHARACTER::Attack` with a skill kind: one hit of an attack skill. With a splash skill every
    /// monster around the target takes the hit too (the ones around less).
    async fn on_skill_attack(&mut self, request: &ClientAttack) -> Result<(), StreamError> {
        let skill_vnum = u32::from(request.kind);
        let tables = self.context.tables.current();
        if skill_casting::hits_only_by_shot(skill_vnum) || !tables.as_deref().is_some_and(|tables| tables.skills.contains_key(&skill_vnum)) {
            return Ok(());
        }
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() || !character.may_use_skill(skill_vnum) {
            return Ok(());
        }
        // Original `CheckSkillHitCount`: a skill that was not started, or hits a victim too often, is refused.
        if !character.skill_usage.accept_target_hit(skill_vnum, request.vid) {
            debug!(skill = skill_vnum, victim = request.vid, "the skill hit is refused");
            return Ok(());
        }
        self.hit_with_skill(skill_vnum, request.vid).await
    }

    /// Original `CHARACTER::ComputeSkill` for an attack skill: the hit lands on `target_vid` and, for a splash
    /// skill, on the monsters around it. Shared by the melee skill attacks and the shots.
    async fn hit_with_skill(&mut self, skill_vnum: u32, target_vid: u32) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(skill) = tables.as_deref().and_then(|tables| tables.skills.get(&skill_vnum)) else { return Ok(()) };
        let Some(character) = &mut self.character else { return Ok(()) };
        let caster = character.skill_caster(skill_vnum, tables.as_deref());
        let fighter = character.fighter(tables.as_deref(), unix_seconds());
        // Original `CFuncShoot`: an arrow skill without bow and arrows hits nobody (and takes no hit of its use).
        if skill.flag & skill_casting::FLAG_USE_ARROW_DAMAGE != 0 && !fighter.is_some_and(|fighter| fighter.is_archer()) {
            return Ok(());
        }
        let attacker_position = character.position();
        let main_target = match character.skill_usage.main_target(skill_vnum) {
            0 => target_vid,
            target => target,
        };
        let now = now_ms();
        let player_vid = character.vid();

        let reports = {
            let mut population = self.context.population.lock().expect("population poisoned");
            let Some(victim_position) = population.attackable_position(target_vid, character.map_index()) else { return Ok(()) };
            let reach = i64::from(skill.target_range);
            let distance = crate::mob_ai::distance((attacker_position.0, attacker_position.1), victim_position);
            if reach != 0 && distance >= reach as f32 + 50.0 {
                debug!(skill = skill_vnum, distance, "the victim is out of the skill's reach");
                return Ok(());
            }
            let victims = if skill.flag & skill_casting::FLAG_SPLASH != 0 { population.attackables_around(target_vid, skill.splash_range as i32) } else { vec![target_vid] };
            let limit = if skill.max_hit > 0 { skill.max_hit as usize } else { usize::MAX };
            let mut reports = Vec::new();
            let mut victims_taken = 0;
            for victim_vid in victims {
                if victims_taken >= limit {
                    break;
                }
                // A victim around the reported one counts its hits like a reported one (original
                // `CheckSkillHitCount`): the client reports the victims of a splash one by one, and without
                // this every report would hurt the monsters around it once more.
                if victim_vid != target_vid && !character.skill_usage.accept_target_hit(skill_vnum, victim_vid) {
                    continue;
                }
                victims_taken += 1;
                // Every victim that takes damage uses up one of the hits of this skill use.
                if !character.skill_usage.take_hit(skill_vnum, now) {
                    break;
                }
                let Some(defender) = population.defender_profile(victim_vid) else { continue };
                let distance_units = population.place_of(victim_vid).map_or(0, |place| crate::mob_ai::distance((attacker_position.0, attacker_position.1), (place.x, place.y)) as i32);
                let victim = SkillVictim { defender, is_main_target: victim_vid == main_target, distance_units };
                let hit = skill_casting::attack_skill_hit(skill, &caster, fighter.as_ref(), &victim, &mut self.random);
                if hit.is_forceful {
                    self.context.world.broadcast_around(player_vid, crate::combat::critical_rays_packet(player_vid));
                }
                if let Some(report) = population.hit(&self.context.world, victim_vid, player_vid, &hit, now, || self.context.next_vid()) {
                    reports.push((victim_vid, report));
                }
            }
            reports
        };
        // After the hits: the ones out of the camouflage are harder.
        self.after_own_attack().await?;
        for (victim_vid, report) in reports {
            self.record_dungeon_damage(&report);
            if victim_vid == target_vid {
                self.stream.send(&report.target_packet).await?;
            }
            if let Some(kill) = report.kill {
                population::credit_kill(&self.context.world, &self.context.parties, &kill);
            }
        }
        Ok(())
    }

    /// Natural recovery (original `recovery_event`): spell points, then hit points, both by what the character was
    /// doing; the client learns the new values.
    async fn on_recovery_tick(&mut self) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        let activity = self.activity.activity(tokio::time::Instant::now(), character.vitals.time_since_blow());
        // Before the hit points: a wounded character that stands still gets fewer spell points.
        if let Some(packet) = character.recover_spell_points(activity) {
            self.stream.send(&packet).await?;
        }
        if let Some(packet) = character.recover_hit_points(activity) {
            self.stream.send(&packet).await?;
        }
        Ok(())
    }

    /// A minute of wearing for the jewels of the worn accessories. The whole minute counts for an accessory put on
    /// during it (the original kept a clock per item; the difference is under a minute per putting on).
    async fn on_accessory_tick(&mut self) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let (Some(character), Some(tables)) = (&mut self.character, tables.as_deref()) else { return Ok(()) };
        let change = character.wear_down_accessories(crate::accessory_sockets::WEAR_DOWN_INTERVAL_SECONDS, tables);
        self.apply_item_change(change).await
    }

    /// One second of potion recovery.
    async fn on_potion_tick(&mut self) -> Result<(), StreamError> {
        self.close_safebox_of_the_dead().await?;
        let Some(character) = &mut self.character else { return Ok(()) };
        if !character.is_recovering() {
            return Ok(());
        }
        // An effect that ends may take a look effect or a speed with it: everybody in sight is told.
        let look_before = character.effect_look();
        for packet in character.end_affects_of_the_dead() {
            self.stream.send(&packet).await?;
        }
        for packet in character.recovery_tick() {
            self.stream.send(&packet).await?;
        }
        // The running elixirs fill the pools of the character, and the working dragon soul stones wear down.
        let tables = self.context.tables.current();
        let before = Holdings::of(character);
        let mut refill = character.auto_recovery_tick(tables.as_deref());
        if let Some(tables) = tables.as_deref() {
            refill.append(character.stone_tick(tables));
        }
        let is_look_changed = character.effect_look() != look_before;
        self.record(event_log::items_lost(GameEventKind::ItemDestroy, &self.change_since(Some(&before))).into_iter().map(|draft| draft.detail(event_log::RUN_OUT)));
        if is_look_changed {
            self.after_affects_changed().await?;
        }
        self.apply_item_change(refill).await
    }

    /// Something decided elsewhere happens to the character.
    async fn on_player_event(&mut self, event: PlayerEvent) -> Result<(), StreamError> {
        match event {
            PlayerEvent::KillCredit { experience, monster_level } => self.gain_experience_from_kill(experience, monster_level).await,
            PlayerEvent::Loot { kill } => {
                self.drop_loot(&kill);
                // One kill in ten gives points back (original `Reward`).
                let gains = self.character.as_ref().map(|character| character.roll_kill_recovery(&mut self.random)).unwrap_or_default();
                if let Some(character) = &self.character {
                    for gain in &gains {
                        self.context.world.broadcast_around(kill.vid, population::gain_packet(*gain, kill.vid, character.vid()));
                    }
                }
                self.take_hit_gains(&gains).await?;
                // The one who did the most damage counts as the killer for the quests.
                let monster_vnum = kill.vnum;
                self.quest_command(|link| QuestCommand::Kill { link, monster_vnum });
                self.tell_party_of_kill(monster_vnum);
                Ok(())
            }
            PlayerEvent::PetLeaves => self.dismiss_pet().await,
            PlayerEvent::ResetAllData => self.reset_all_data().await,
            PlayerEvent::SkillEffects { skill_vnum, effects } => self.apply_skill_effects(skill_vnum, &effects).await,
            PlayerEvent::TradeStarted => {
                self.introduce_to_trade();
                Ok(())
            }
            PlayerEvent::TradeEnded => {
                self.mark_offered_items();
                Ok(())
            }
            PlayerEvent::TradeSettles { trade_id, operation, reply } => self.on_trade_settles(trade_id, operation, &reply).await,
            PlayerEvent::PartyChanged => self.on_party_changed().await,
            PlayerEvent::PartySummons { place } => self.on_party_summons(place).await,
            PlayerEvent::PartyKill { monster_vnum } => {
                self.quest_command(|link| QuestCommand::PartyKill { link, monster_vnum });
                Ok(())
            }
            PlayerEvent::DungeonCleared { boss_vnum, seconds } => {
                self.on_dungeon_cleared(boss_vnum, seconds);
                Ok(())
            }
            PlayerEvent::LeaveInstance { instance } => self.leave_instance(instance).await,
            PlayerEvent::Management { order, reply } => self.on_management_order(*order, &reply).await,
        }
    }

    /// Original `Reward`: the gold and the items of a killed monster fall to the ground where it died. Gold lies
    /// free; the items belong to this player for a while.
    fn drop_loot(&mut self, kill: &KillReport) {
        let Some(character) = &self.character else { return };
        let Some(drop_tables) = self.context.drop_tables.get() else { return };
        let level = character.level_value();
        let owner = Owner { player_id: character.player_id(), name: character.name() };
        let now = now_ms();
        let mut ground = self.context.ground_items.lock().expect("ground items poisoned");
        // Items land where the monster died, a second one and the next ones scattered around it; gold is scattered.
        let scatter = |random: &mut fastrand::Rng| (kill.x + random.i32(-7..=7) * 20, kill.y + random.i32(-7..=7) * 20);
        for pile in drop_tables::roll_gold(&kill.table, level, &mut self.random) {
            let position = scatter(&mut self.random);
            ground.drop_item(&self.context.world, self.context.next_vid(), GroundDrop::new(kill.map_index, position, GOLD_ITEM_VNUM, pile, None, true), now);
        }
        let items = drop_tables.roll_items(&kill.table, level, &mut self.random);
        let fallen = items.iter().map(|item| EventItem { id: None, vnum: item.vnum, count: item.count });
        self.record(fallen.map(|item| EventDraft::new(GameEventKind::ItemLoot).item(item).counterpart(Some(kill.vnum))));
        for (index, item) in items.iter().enumerate() {
            let position = if index == 0 { (kill.x, kill.y) } else { scatter(&mut self.random) };
            // Of several items the members of the party near the monster own one after the other (original
            // `GetNextOwnership`); a single one belongs to who did the most damage.
            let next_owner = if items.len() > 1 { self.context.parties.lock().expect("parties poisoned").next_owner(owner.player_id, kill.map_index, kill.x, kill.y) } else { None };
            let owner = next_owner.map_or_else(|| owner.clone(), |(player_id, name)| Owner { player_id, name: name.to_text_lossy() });
            ground.drop_item(&self.context.world, self.context.next_vid(), GroundDrop::new(kill.map_index, position, item.vnum, item.count, Some(owner), false), now);
        }
    }

    /// Original `CInputMain::ItemDrop` / `ItemDrop2` + `CHARACTER::DropItem` / `DropGold`: the player throws gold or
    /// an item (all of it, or `count` of a stack) to the ground at its feet, where everybody may take it.
    async fn on_item_drop(&mut self, packet: &ClientPacket, with_count: bool) -> Result<(), StreamError> {
        let (cell, gold, count) = if with_count {
            let Ok(request) = ItemDrop2::decode(&mut &packet.bytes[..]) else { return self.close().await };
            (request.cell, request.gold, u32::try_from(request.count).unwrap_or(0))
        } else {
            let Ok(request) = ItemDrop::decode(&mut &packet.bytes[..]) else { return self.close().await };
            (request.cell, request.gold, 0)
        };
        if gold == 0 && self.is_on_trade_table(&[&cell]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return if gold > 0 { Ok(()) } else { self.send_info(dragon_soul::REFINE_WINDOW_OPEN_LINE).await };
        }
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let (x, y, _) = character.position();
        let map_index = character.map_index();
        let now = now_ms();
        if gold > 0 {
            let Some(points) = character.take_gold_to_drop(gold) else { return Ok(()) };
            self.context.ground_items.lock().expect("ground items poisoned").drop_item(&self.context.world, self.context.next_vid(), GroundDrop { lifetime_ms: PLAYER_DROP_LIFETIME_MS, ..GroundDrop::new(map_index, (x, y), GOLD_ITEM_VNUM, gold, None, true) }, now);
            self.record([EventDraft::new(GameEventKind::GoldChange).gold(-i64::from(gold)).detail(event_log::GOLD_TO_GROUND)]);
            self.stream.send(&points).await?;
            self.send_info("[LS;1057;2]").await?;
            self.save_character();
            return Ok(());
        }
        match character.take_item_to_drop(&cell, count, tables.as_deref()) {
            Ok((dropped, change)) => {
                self.record([EventDraft::new(GameEventKind::ItemDrop).item(event_log::event_item(&dropped))]);
                // The rolled random base bonuses go with it: they are part of the item.
                let drop = GroundDrop { original: Some(dropped.clone()), lifetime_ms: PLAYER_DROP_LIFETIME_MS, ..GroundDrop::new(map_index, (x, y), dropped.vnum, dropped.count, None, false) };
                self.context.ground_items.lock().expect("ground items poisoned").drop_item(&self.context.world, self.context.next_vid(), drop, now);
                self.apply_item_change(change).await?;
                self.send_info("[LS;443]").await
            }
            Err(change) => self.apply_item_change(*change).await,
        }
    }

    /// Original `CInputMain::ItemDestroy`: the item is thrown away for good.
    async fn on_item_destroy(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ItemDestroy::decode(&mut &packet.bytes[..]) else { return self.close().await };
        if self.is_on_trade_table(&[&request.cell]) {
            return Ok(());
        }
        if self.soul_refine_open {
            return self.send_info(dragon_soul::REFINE_WINDOW_OPEN_LINE).await;
        }
        let Some(character) = &mut self.character else { return Ok(()) };
        let before = Holdings::of(character);
        let change = character.destroy_item(&request.cell);
        self.record(event_log::items_lost(GameEventKind::ItemDelete, &self.change_since(Some(&before))));
        self.apply_item_change(change).await
    }

    /// Original `CInputMain::ItemPickup` + `CHARACTER::PickupItem`: the player takes an item (or gold) from the
    /// ground when it is close enough and not somebody else's.
    async fn on_item_pickup(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = ClientItemPickup::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() {
            return Ok(());
        }
        let (x, y, _) = character.position();
        let map_index = character.map_index();
        let wanted = self.context.ground_items.lock().expect("ground items poisoned").check_pickup(request.vid, character.player_id(), map_index, (x, y)).cloned();
        let item = match wanted {
            Ok(item) => item,
            Err(refusal) => {
                debug!(?refusal, vid = request.vid, "an item cannot be picked up");
                return Ok(());
            }
        };
        if item.vnum == GOLD_ITEM_VNUM {
            let before = Holdings::of(character);
            character.add_gold(i64::from(item.count));
            let points = character.points_packet().to_wire_bytes();
            self.context.ground_items.lock().expect("ground items poisoned").remove(&self.context.world, item.vid);
            self.record([EventDraft::new(GameEventKind::GoldChange).gold(self.change_since(Some(&before)).gold).detail(event_log::GOLD_FROM_GROUND)]);
            return self.stream.send(&points).await;
        }
        // An item a player threw away comes back as it was (sockets, attributes, rolled bonuses), a monster's drop is
        // new: it may come out magic (original `CreateItem(..., true)` when it drops) and rolls its random bonuses.
        let before = Holdings::of(character);
        let received = match item.original.clone() {
            Some(original) => character.receive_item(PlayerItem { count: item.count, ..original }, &self.context.item_ids, tables.as_deref()),
            None => character.give_new_item(item.vnum, item.count, NewItemBonuses::AddonAndMagic, &self.context.item_ids, tables.as_deref(), &mut self.random),
        };
        match received {
            Ok((packets, saves)) => {
                self.context.ground_items.lock().expect("ground items poisoned").remove(&self.context.world, item.vid);
                self.record(event_log::items_gained(GameEventKind::ItemPickup, &self.change_since(Some(&before))));
                // The name goes out as the bytes of the item table (windows-1254 Turkish), not decoded.
                let name = tables.as_deref().and_then(|tables| tables.item(item.vnum)).map(|proto| proto.locale_name.as_bytes().to_vec()).unwrap_or_default();
                let picked = saves.last().map(|stored| QuestItem::from_item(stored, tables.as_deref().and_then(|tables| tables.item(stored.vnum))));
                self.apply_item_change(ItemChange { packets, saves, ..ItemChange::default() }).await?;
                if let Some(item) = picked {
                    self.quest_command(|link| QuestCommand::PickItem { link, item });
                }
                let empire = self.character.as_ref().map_or(0, PlayerCharacter::empire);
                self.stream.send(&chat::chat_packet_bytes(chat::CHAT_TYPE_INFO, 0, empire, &[b"[LS;444;".as_slice(), &name, b"]"].concat())).await
            }
            // The inventory is full: the item stays where it is.
            Err(_) => self.send_info("[LS;445]").await,
        }
    }

    /// Original `GiveExp` + `PointChange(POINT_EXP)`: the share is scaled by the level difference and the character
    /// grows; a new level brings its gift and is stored at once.
    async fn gain_experience_from_kill(&mut self, share: u32, monster_level: u8) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        if character.vitals.is_dead() {
            return Ok(());
        }
        let amount = character.experience_from_kill(share, monster_level);
        self.apply_experience(amount).await
    }

    /// Gives experience points to the character (a kill share or a quest reward): the bar fills, steps and levels
    /// follow, the new level brings its gift and is stored right away.
    async fn apply_experience(&mut self, amount: u32) -> Result<(), StreamError> {
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let gain = character.gain_experience(amount, &mut self.random);
        let vid = character.vid();
        for update in &gain.updates {
            self.stream.send(&update.bytes).await?;
            if update.to_others {
                self.context.world.broadcast_to_others(vid, update.bytes.clone());
            }
        }
        let Some(level) = gain.new_level else { return Ok(()) };
        info!(name = %character.name(), level, "level up");
        // The new level changes the defense, brings a potion gift, and is stored right away.
        self.context.world.update_defense(vid, character.defender_profile(tables.as_deref()));
        self.context.world.update_progress(vid, character.progress());
        self.record([EventDraft::new(GameEventKind::LevelUp)]);
        self.report_presence();
        let Some(character) = &mut self.character else { return Ok(()) };
        let (vnum, count) = PlayerCharacter::level_up_gift(level);
        let gift = character.give_new_item(vnum, count, NewItemBonuses::Addon, &self.context.item_ids, tables.as_deref(), &mut self.random);
        if let Ok((packets, saves)) = gift {
            self.apply_item_change(ItemChange { packets, saves, ..ItemChange::default() }).await?;
        }
        self.save_character();
        // The quests that listen to level ups (original `CQuestManager::LevelUp`).
        self.quest_command(|link| QuestCommand::LevelUp { link });
        Ok(())
    }

    /// Stores the character (original `CHARACTER::SaveReal`): the db service keeps it in its cache and writes it
    /// to the database later. Does nothing without a character in the game.
    fn save_character(&mut self) {
        let Some(character) = &mut self.character else { return };
        let (x, y, _) = character.position();
        let table = character.save_table(&self.peer_ip);
        debug!(name = %table.name.to_text_lossy(), x, y, "saving the character");
        self.db.send(game_to_db::PLAYER_SAVE, Bytes::from(table.to_wire_bytes()));
        self.store_affects();
        let Some(character) = &mut self.character else { return };
        // The quest flags that changed since the last save (`GD_QUEST_SAVE` carries bare rows, no count).
        let rows = character.quests.take_unsaved_rows(character.player_id());
        if !rows.is_empty() {
            let payload: Vec<u8> = rows.iter().flat_map(WireCodec::to_wire_bytes).collect();
            self.db.send(game_to_db::QUEST_SAVE, Bytes::from(payload));
        }
    }

    /// Runs a chat command of the command registry; a command that does not exist, or needs more power than the
    /// character has, answers with the same line.
    async fn run_command(&mut self, command: &str) -> Result<(), StreamError> {
        if self.soul_refine_open && self.context.commands.moves_items(command) {
            return self.send_info(dragon_soul::REFINE_WINDOW_OPEN_LINE).await;
        }
        let tables = self.context.tables.current();
        let Some(character) = &mut self.character else { return Ok(()) };
        let (level, before) = (character.gm_level(), Holdings::of(character));
        let mut context = CommandContext { character, tables: tables.as_deref(), item_ids: &self.context.item_ids, world: &self.context.world, regions: &self.context.regions, emotions: &self.context.emotions, random: &mut self.random };
        let Some(mut outcome) = self.context.commands.execute(command, level, &mut context) else {
            info!(%command, "unknown command or not enough power");
            return self.send_info(NO_SUCH_COMMAND_LINE).await;
        };
        if self.context.commands.is_for_game_masters(command) {
            self.record([event_log::game_master_command(command, &self.change_since(Some(&before)), outcome.target.take())]);
            self.report_presence();
        }
        for message in &outcome.messages {
            self.send_info(message).await?;
        }
        for packet in &outcome.packets {
            self.stream.send(packet).await?;
        }
        for packet in &outcome.packets_around {
            // Everybody who sees the character gets it, the character too; a character that is in no world yet
            // is the only one there.
            match (&self.world_member, &self.character) {
                (Some(_), Some(character)) => self.context.world.broadcast_around(character.vid(), packet.clone()),
                _ => self.stream.send(packet).await?,
            }
        }
        for item in &outcome.saves {
            self.db.send(game_to_db::ITEM_SAVE, Bytes::from(item.to_wire_bytes()));
        }
        if let Some(change) = outcome.item_change.take() {
            self.apply_item_change(change).await?;
        }
        if outcome.revived {
            self.on_revived().await?;
        }
        if outcome.affects_changed {
            self.after_affects_changed().await?;
        }
        if let Some(command) = outcome.party {
            self.run_party_command(command);
        }
        if let Some(request) = outcome.storage {
            self.on_storage_request(request).await?;
        }
        if let Some(command) = outcome.wardrobe {
            self.on_wardrobe_command(command).await?;
        }
        if outcome.block_mode_changed {
            self.announce_block_mode(true).await?;
        }
        if let (Some(summon), Some(character), Some(tables)) = (outcome.summon, &self.character, &tables) {
            let (x, y, _) = character.position();
            let map_index = character.map_index();
            let appeared = self.context.population.lock().expect("population poisoned").summon_around(&self.context.world, map_index, (x, y), summon.vnum, summon.count, &tables.mobs, now_ms(), || self.context.next_vid());
            info!(name = %character.name(), vnum = summon.vnum, appeared, "monsters summoned");
        }
        match outcome.reset_all_data {
            Some(None) => return self.reset_all_data().await,
            Some(Some(name)) => return self.reset_all_data_of(&name).await,
            None => {}
        }
        if let Some(command) = outcome.dungeon {
            return self.run_dungeon_command(command).await;
        }
        if let Some(map_index) = outcome.private_map {
            return self.open_private_map(map_index).await;
        }
        match outcome.warp {
            Some(place) => self.warp_to(place).await,
            None => Ok(()),
        }
    }

    /// `/private`: opens a private copy of the map and takes the character to its town (original `do_private`).
    async fn open_private_map(&mut self, map_index: i32) -> Result<(), StreamError> {
        let town = self.context.regions.region(map_index).map(|region| region.spawn);
        let opened = town.and_then(|town| Some((town, self.context.map_instances.lock().expect("map instances poisoned").open(map_index, now_ms())?)));
        let Some(((x, y), instance)) = opened else { return self.send_info(&format!("Can't find map by index {map_index}")).await };
        info!(instance, "a private map was opened");
        self.warp_to(WarpPlace { x, y, instance: Some(instance) }).await
    }

    /// `/resetalldata <name>`: the own character is reset at once, another player gets the order through the world.
    async fn reset_all_data_of(&mut self, name: &str) -> Result<(), StreamError> {
        if self.character.as_ref().is_some_and(|character| character.name().eq_ignore_ascii_case(name)) {
            return self.reset_all_data().await;
        }
        if self.context.world.notify_by_name(name, PlayerEvent::ResetAllData) {
            self.send_info(&format!("{name} is being reset to a new character.")).await
        } else {
            self.send_info(&format!("There is no one by the name of {name}.")).await
        }
    }

    /// `/resetalldata`: the character turns into a new one. Its items are deleted, its quest flags are saved as
    /// deleted, the stored character gets the values of a created one and the character is sent to where new
    /// characters start; the client comes back through the warp and loads the clean character.
    async fn reset_all_data(&mut self) -> Result<(), StreamError> {
        let Some(character) = &mut self.character else { return Ok(()) };
        let Some(fresh) = crate::character_creation::fresh_table_of(character.table(), character.empire()) else {
            warn!(name = %character.name(), "the race of the character is unknown, nothing is reset");
            return self.send_info("This character cannot be reset.").await;
        };
        let (x, y) = (fresh.x, fresh.y);
        let before = Holdings::of(character);
        let items = character.reset_all_data(fresh);
        let change = self.change_since(Some(&before));
        let gold = (change.gold != 0).then(|| EventDraft::new(GameEventKind::GoldChange).gold(change.gold));
        self.record(event_log::items_lost(GameEventKind::ItemDestroy, &change).into_iter().chain(gold).map(|draft| draft.detail(event_log::RESET_ALL_DATA)));
        let Some(character) = &self.character else { return Ok(()) };
        info!(name = %character.name(), items = items.len(), "all data reset");
        for item in &items {
            self.destroy_stored_item(item.id);
        }
        // Whatever a quest was doing with this player is over.
        if let (Some(quests), Some(link)) = (&self.context.quests, &self.quest_link) {
            quests.send(QuestCommand::Disconnect { player_id: link.player_id() });
        }
        self.send_info("All data was reset: the character is new again.").await?;
        self.warp_to(WarpPlace::shared(x, y)).await
    }

    /// The character stood up: everybody sees it half invisible (the affect), and when the protection is over it
    /// fades in (the affect is taken away again).
    async fn on_revived(&mut self) -> Result<(), StreamError> {
        self.revive_deadline = Some(tokio::time::Instant::now() + crate::vitals::REVIVE_PROTECTION);
        self.send_look_update().await
    }

    async fn on_revive_protection_over(&mut self) -> Result<(), StreamError> {
        self.revive_deadline = None;
        self.send_look_update().await
    }

    /// Sends the current look (`CHARACTER_UPDATE`) to the character's own client and to everybody in sight.
    async fn send_look_update(&mut self) -> Result<(), StreamError> {
        let Some(character) = &self.character else { return Ok(()) };
        let update = character.update_packet().to_wire_bytes();
        // Monsters go by the look as well: they do not notice who is camouflaged.
        self.context.world.update_hidden(character.vid(), character.is_hidden_from_monsters());
        if let Some(member) = &self.world_member {
            member.appearance_changed(&update, character.appearance_packets());
        }
        self.stream.send(&update).await
    }

    /// The core that hosts the map, or why the character cannot be sent there.
    fn core_to_warp_to(&self, map_index: i32) -> Result<CoreAddress, &'static str> {
        let Some(core) = self.context.locations.find(self.context.channel, map_index) else {
            warn!(map_index, "no core hosts the place of the warp");
            return Err("Cannot find the map location.");
        };
        if self.character.as_ref().is_some_and(PlayerCharacter::is_riding) && crate::mounts::is_map_closed_to_mounts(map_index) {
            return Err(crate::mounts::LOCALE_MAP_CLOSED_TO_MOUNTS);
        }
        Ok(core)
    }

    /// Original `CHARACTER::WarpSet`: the character is stored at the new place, leaves the world, and the client is
    /// told to connect to the core that hosts the place (this core, most of the time); it logs in again there with
    /// its login key and the character loads at the stored place.
    /// A place in a private copy of a map lets the character into the copy.
    async fn warp_to(&mut self, place: WarpPlace) -> Result<(), StreamError> {
        let WarpPlace { x, y, instance } = place;
        let map_index = self.context.regions.map_index_at(x, y);
        let core = match self.core_to_warp_to(map_index) {
            Ok(core) => core,
            Err(line) => return self.send_info(line).await,
        };
        let Some(character) = &mut self.character else { return Ok(()) };
        let player_id = character.player_id();
        if let Some(instance) = instance
            && (base_map(instance) != map_index || !self.context.map_instances.lock().expect("map instances poisoned").admit(instance, player_id))
        {
            warn!(x, y, map_index, instance, "the warp leads into a private map that is not there");
            return self.send_info("Cannot find the map location.").await;
        }
        self.end_trade();
        self.forget_windows();
        self.leave_party_view();
        let Some(character) = &mut self.character else { return Ok(()) };
        character.warp_to(MapPlace { map_index: instance.unwrap_or(map_index), x, y });
        info!(name = %character.name(), x, y, map_index = character.map_index(), "warping");
        self.save_character();
        // The client may be back in the game before this connection has ended: what it stored then would be old.
        self.store_running_affects();
        self.affects_handed_over = true;
        // The character vanishes for the others; the client lets go of this connection and comes back.
        (self.world_member, self.world_inbox, self.player_events, self.pet, self.walking_mount) = (None, None, None, None, None);
        // Clients are sent to the public address of the stack when one is configured, like in the character list.
        let address = self.context.proxy_address.unwrap_or(core.octets);
        let warp = Warp { header: game_to_client::WARP, x, y, addr: i32::from_le_bytes(address), port: core.port };
        self.stream.send(&warp.to_wire_bytes()).await
    }

    /// An information line in the chat window of the player (original `ChatPacket(CHAT_TYPE_INFO, ...)`).
    async fn send_info(&mut self, text: &str) -> Result<(), StreamError> {
        let empire = self.character.as_ref().map_or(0, PlayerCharacter::empire);
        self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_INFO, 0, empire, text)).await
    }

    /// Original `do_cmd`: starts the countdown of an exit command; a second command cancels the first.
    async fn start_exit(&mut self, command: ExitCommand) -> Result<(), StreamError> {
        if self.exit_countdown.take().is_some() {
            self.exit_timer = None;
            return self.send_info(chat::exit_cancelled_line()).await;
        }
        self.send_info(command.announcement()).await?;
        self.exit_countdown = Some(ExitCountdown::start(command));
        // The first tick of a tokio interval is immediate, so the first "3" is announced right away.
        self.exit_timer = Some(tokio::time::interval(std::time::Duration::from_secs(1)));
        Ok(())
    }

    async fn on_exit_tick(&mut self) -> Result<(), StreamError> {
        let Some(countdown) = &mut self.exit_countdown else {
            self.exit_timer = None;
            return Ok(());
        };
        let command = countdown.command;
        match countdown.tick() {
            CountdownStep::Remaining(seconds) => self.send_info(&chat::remaining_seconds_line(seconds)).await,
            CountdownStep::Finished => {
                self.exit_countdown = None;
                self.exit_timer = None;
                self.finish_exit(command).await
            }
        }
    }

    /// The countdown is over: tell the db service and leave the game the way the command asked.
    async fn finish_exit(&mut self, command: ExitCommand) -> Result<(), StreamError> {
        self.end_trade();
        self.forget_windows();
        self.leave_party_view();
        // The character leaves the world: the others see it vanish.
        (self.world_member, self.world_inbox, self.player_events, self.pet, self.walking_mount) = (None, None, None, None, None);
        if let Some(account) = &self.account {
            let notice = NeedLoginLogInfo { player_id: account.id };
            self.db.send(game_to_db::VALID_LOGOUT, Bytes::from(notice.to_wire_bytes()));
        }
        match command {
            ExitCommand::Logout => self.close().await,
            ExitCommand::Quit => {
                // The client reacts to the `quit` command by closing itself; it gets a second to do so.
                self.stream.send(&chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, "quit")).await?;
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                self.close().await
            }
            ExitCommand::PhaseSelect => {
                self.save_character();
                self.store_running_affects();
                self.save_timer = None;
                self.recovery_timer = None;
                self.potion_timer = None;
                info!(name = %self.character.as_ref().map_or_else(String::new, PlayerCharacter::name), "back to the character selection");
                self.report_left(false);
                self.character = None;
                self.set_phase(ConnectionPhase::Select).await
            }
        }
    }

    /// `DG_EMPIRE_SELECT`: the db service stored the empire; characters move to its capital and the list is resent.
    async fn on_empire_stored(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let (Some(&empire), Some(account)) = (frame.payload.first(), self.account.as_mut()) else { return Ok(()) };
        account.empire = empire;
        let (x, y) = EMPIRE_START_POSITIONS.get(usize::from(empire).wrapping_sub(1)).copied().unwrap_or(EMPIRE_START_POSITIONS[0]);
        for player in account.players.iter_mut().filter(|player| player.id != 0) {
            (player.x, player.y) = (x, y);
        }
        self.stream.send(&Empire { header: game_to_client::EMPIRE, empire }.to_wire_bytes()).await?;
        self.send_character_list().await
    }

    /// `DG_PLAYER_CREATE_SUCCESS`: the character exists; the client gets its slot entry.
    async fn on_character_created(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let (Ok(created), Some(account)) = (CreateSuccess::decode(&mut &frame.payload[..]), self.account.as_mut()) else { return Ok(()) };
        let Some(slot) = account.players.get_mut(usize::from(created.account_character_index)) else {
            return self.stream.send(&[game_to_client::CHARACTER_CREATE_FAILURE]).await;
        };
        let mut player = created.player;
        let find = |x: i32, y: i32| {
            let map_index = self.context.regions.map_index_at(x, y);
            self.context.locations.find(self.context.channel, map_index)
        };
        match find(player.x, player.y) {
            Some(core) => {
                player.addr = i32::from_le_bytes(core.octets);
                player.port = core.port;
            }
            None => warn!(name = %player.name.to_text_lossy(), x = player.x, y = player.y, "no core hosts the start position of the new character"),
        }
        *slot = player.clone();
        if let Some(address) = self.context.proxy_address {
            player.addr = i32::from_le_bytes(address);
        }
        let reply = PlayerCreateSuccess { header: game_to_client::CHARACTER_CREATE_SUCCESS, account_character_index: created.account_character_index, player };
        self.stream.send(&reply.to_wire_bytes()).await
    }

    /// `DG_PLAYER_DELETE_SUCCESS`: the slot is free again.
    async fn on_character_deleted(&mut self, frame: &DbFrame) -> Result<(), StreamError> {
        let (Some(&index), Some(account)) = (frame.payload.first(), self.account.as_mut()) else { return Ok(()) };
        if let Some(slot) = account.players.get_mut(usize::from(index)) {
            slot.id = 0;
        }
        self.stream.send(&[game_to_client::CHARACTER_DELETE_SUCCESS, index]).await
    }

    /// Original `GetServerLocation`: every character gets the address of the core that hosts the map it stands on.
    /// A character on an unknown or unhosted position is moved to the start of its empire. Returns whether the
    /// account has any character.
    fn place_characters(&self, account: &mut AccountTable) -> bool {
        let mut found = false;
        for player in account.players.iter_mut().filter(|player| player.id != 0) {
            found = true;
            let find = |x: i32, y: i32| {
                let map_index = self.context.regions.map_index_at(x, y);
                self.context.locations.find(self.context.channel, map_index)
            };
            let core = find(player.x, player.y).or_else(|| {
                warn!(name = %player.name.to_text_lossy(), x = player.x, y = player.y, "no core hosts this position, moving to the empire start");
                let (x, y) = EMPIRE_START_POSITIONS.get(usize::from(account.empire).wrapping_sub(1)).copied().unwrap_or(EMPIRE_START_POSITIONS[0]);
                (player.x, player.y) = (x, y);
                find(x, y)
            });
            if let Some(core) = core {
                player.addr = i32::from_le_bytes(core.octets);
                player.port = core.port;
            }
        }
        found
    }

    /// Tells the client why the login failed (`GC_LOGIN_FAILURE`, status texts like `NOID`, `WRONGPWD`).
    async fn login_failure(&mut self, status: &str) -> Result<(), StreamError> {
        debug!(status, "login refused");
        self.stream.send(&LoginFailure { header: game_to_client::LOGIN_FAILURE, status: FixedCString::from_text(status) }.to_wire_bytes()).await
    }

    /// Original `CInputAuth::Login` plus the `QID_AUTH_LOGIN` checks: validates the login, looks the account up,
    /// and hands the key to the db service; the client is told the outcome when the db service answers.
    async fn on_login3(&mut self, packet: &ClientPacket) -> Result<(), StreamError> {
        let Ok(request) = Login3::decode(&mut &packet.bytes[..]) else { return self.close().await };
        let login = normalize_login(&request.login.to_text_lossy());
        if !is_valid_login(&login) {
            return self.login_failure("NOID").await;
        }
        if self.context.sessions.is_in_use(&login) {
            return self.login_failure("ALREADY").await;
        }
        let Some(accounts) = self.context.accounts.clone() else {
            warn!(%login, "a login reached a core without account access (probably not a game client)");
            return self.close().await;
        };
        let password = request.passwd.to_text_lossy();
        let account = match accounts.lookup(&login, &password).await {
            Ok(Some(account)) => account,
            Ok(None) => return self.login_failure("NOID").await,
            Err(error) => {
                warn!(%login, %error, "account lookup failed");
                return self.login_failure("NOID").await;
            }
        };
        // Same order as the original: password, availability, status. (The original also compared the social id
        // outside test servers and a shutdown age limit; neither applies to this server.)
        if !account.password_matches {
            return self.login_failure("WRONGPWD").await;
        }
        if account.unavailable {
            return self.login_failure("NOTAVAIL").await;
        }
        if account.status != "OK" {
            return self.login_failure(&account.status).await;
        }
        let Some(ticket) = self.context.sessions.issue(&login) else { return self.login_failure("ALREADY").await };
        if let Err(error) = accounts.touch_last_play(account.id).await {
            warn!(%login, %error, "storing the login time failed");
        }

        let auth = AuthLogin {
            id: account.id,
            login_key: ticket.key,
            login: FixedCString::from_text(&login),
            social_id: FixedCString::from_text(&account.social_id),
            hwid: FixedCString::from_text(&account.hwid),
            client_key: request.client_key,
            bill_type: BILLING_FREE,
            bill_id: 0,
            premium_times: account.premium_times,
        };
        info!(%login, account_id = account.id, "login accepted, registering its key");
        self.pending_login = Some(ticket);
        self.db.send(game_to_db::AUTH_LOGIN, Bytes::from(auth.to_wire_bytes()));
        Ok(())
    }

    /// Answers of the db service to this connection's requests.
    async fn on_db_frame(&mut self, frame: DbFrame) -> Result<(), StreamError> {
        match frame.header {
            // Original `CInputDB::AuthLogin`: the client gets the key it has to present at the channel.
            db_to_game::AUTH_LOGIN => {
                let result = frame.payload.first().copied().unwrap_or(0);
                let login_key = match (&self.pending_login, result) {
                    (Some(ticket), 1..) => ticket.key,
                    _ => 0,
                };
                self.stream.send(&AuthSuccess { header: game_to_client::AUTH_SUCCESS, login_key, result }.to_wire_bytes()).await
            }
            db_to_game::LOGIN_SUCCESS => self.on_login_success(&frame).await,
            db_to_game::LOGIN_NOT_EXIST => self.login_failure("NOID").await,
            db_to_game::LOGIN_WRONG_PASSWD => self.login_failure("WRONGPWD").await,
            db_to_game::LOGIN_ALREADY => self.login_failure("ALREADY").await,
            db_to_game::PLAYER_LOAD_SUCCESS => self.on_player_loaded(&frame).await,
            db_to_game::ITEM_LOAD => self.on_items_loaded(&frame).await,
            db_to_game::AFFECT_LOAD => self.on_affects_loaded(&frame).await,
            db_to_game::QUEST_LOAD => {
                self.on_quests_loaded(&frame);
                // Before the character is in the game its entering tells the choice.
                if self.phase == ConnectionPhase::Game { self.announce_block_mode(false).await } else { Ok(()) }
            }
            db_to_game::NEED_LOGIN_LOG => {
                self.on_login_log_asked();
                Ok(())
            }
            db_to_game::SAFEBOX_LOAD => self.on_storage_loaded(StorageKind::Safebox, &frame).await,
            db_to_game::MALL_LOAD => self.on_storage_loaded(StorageKind::Mall, &frame).await,
            db_to_game::SAFEBOX_WRONG_PASSWORD => self.on_storage_password_wrong().await,
            db_to_game::SAFEBOX_CHANGE_PASSWORD_ANSWER => self.on_storage_password_changed(&frame).await,
            DB_TO_GAME_WARDROBE => self.on_wardrobe_answer(&frame).await,
            DB_TO_GAME_RELAY => self.on_relay_answer(&frame).await,
            db_to_game::EMPIRE_SELECT => self.on_empire_stored(&frame).await,
            db_to_game::PLAYER_CREATE_SUCCESS => self.on_character_created(&frame).await,
            db_to_game::PLAYER_CREATE_ALREADY => self.stream.send(&CreateFailure { header: game_to_client::CHARACTER_CREATE_FAILURE, kind: 1 }.to_wire_bytes()).await,
            db_to_game::PLAYER_CREATE_FAILED => self.stream.send(&CreateFailure { header: game_to_client::CHARACTER_CREATE_FAILURE, kind: 0 }.to_wire_bytes()).await,
            db_to_game::PLAYER_DELETE_SUCCESS => self.on_character_deleted(&frame).await,
            db_to_game::PLAYER_DELETE_FAILED => self.stream.send(&[game_to_client::CHARACTER_DELETE_WRONG_SOCIAL_ID]).await,
            other => {
                debug!(header = other, "db answer not handled yet");
                Ok(())
            }
        }
    }

    async fn close(&mut self) -> Result<(), StreamError> {
        self.phase = ConnectionPhase::Close;
        // The client is told to disconnect; failing to say so does not matter.
        let _ = self.stream.send(&Phase { header: game_to_client::PHASE, phase: ConnectionPhase::Close.wire_value() }.to_wire_bytes()).await;
        Ok(())
    }
}

/// The snapshot of the quest item at `cell` when double clicking it must run a quest (original `ITEM_QUEST`: the
/// item is neither marked `QUEST_USE` nor `QUEST_USE_MULTIPLE`), else `None`.
fn quest_item_to_use(character: &PlayerCharacter, cell: &hyunasf_protocol::generated::tables::ItemPos, tables: Option<&crate::boot_tables::BootTables>) -> Option<QuestItem> {
    use hyunasf_protocol::generated::constants::{ITEM_FLAG_QUEST_USE, ITEM_FLAG_QUEST_USE_MULTIPLE, ITEM_QUEST};
    let slot = inventory::slot_of_client_cell(cell).filter(|slot| slot.0 == inventory::WINDOW_INVENTORY)?;
    let item = character.inventory.get(slot)?;
    let proto = tables?.item(item.vnum)?;
    let is_quest_item = u32::from(proto.kind) == ITEM_QUEST && proto.flags & (ITEM_FLAG_QUEST_USE | ITEM_FLAG_QUEST_USE_MULTIPLE) == 0;
    (is_quest_item && !character.vitals.is_dead()).then(|| QuestItem::from_item(item, Some(proto)))
}

/// The next piece of work the quest thread has for this player; never completes without one.
async fn next_quest_task(tasks: &mut Option<tokio::sync::mpsc::UnboundedReceiver<PlayerTask>>) -> Option<PlayerTask> {
    match tasks {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

/// The next packet the world has for this client; never completes without one.
async fn next_player_event(events: &mut Option<tokio::sync::mpsc::UnboundedReceiver<PlayerEvent>>) -> Option<PlayerEvent> {
    match events {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

async fn next_world_packet(inbox: &mut Option<tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>>) -> Option<Vec<u8>> {
    match inbox {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

/// Completes at the deadline; never completes without one.
async fn until_deadline(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// Completes once per second while an exit countdown runs; never completes otherwise.
async fn next_exit_tick(timer: &mut Option<tokio::time::Interval>) {
    match timer {
        Some(interval) => {
            interval.tick().await;
        }
        None => std::future::pending().await,
    }
}
