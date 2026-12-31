//! The game client as the player meets it: a login screen, the character list, then the world. It joins the
//! network thread, the scene and the player's input, and knows nothing about windows: the window shell (and the
//! windowless screenshot run) feed it input and ask it to update and draw.
//!
//! Before the game there is the themed login screen (`menu_interface`); the character list is plain text for now. In the
//! game the themed interface (`interface_host`, `screens`) lies over the world: the mouse and the Escape key are offered
//! to it first, and the world acts only on what it leaves.

use std::collections::HashSet;
use std::num::NonZeroU32;

use anyhow::{Context, Result};
use glam::Vec2;
use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_client::chest::{ChestContents, ChestRequest};
use hyunasf_client::events::{DragonSoulRefineAnswer, ItemPlace, QuickSlotContent, ServerEvent};
use hyunasf_client::party::{PartyNotice, PartyRequest};
use hyunasf_client::quest_script::QuestScript;
use hyunasf_client::shop::ShopNotice;
use hyunasf_client::storage::{StorageKind, StorageNotice};
use hyunasf_client::trade::{Currency, TradeNotice, TradeRequest};
use hyunasf_client::whisper::WhisperNotice;
use hyunasf_protocol::generated::constants::{CHAT_TYPE_COMMAND, DRAGON_SOUL_INVENTORY, INVENTORY};
use hyunasf_render::{FrameOutcome, GpuContext, TextDraw};
use hyunasf_ui::{CellAddress, InterfaceEvent, InterfaceSurface, PointerButton, TextEditKey};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use super::actor_catalog::CLIENT_LANGUAGE;
use super::chest::{ChestLook, UNKNOWN_CONTENTS_TEXT};
use super::chat_window::{ChatMode, TypedLine};
use super::dragon_soul::is_carried;
use super::frame_rate_counter::FrameRateCounter;
use super::game_options::GameOptions;
use super::game_scene::{GameScene, PlayerIntent};
use super::mouse_controls::{MouseControls, MouseOrder, WorldButton};
use super::character_stage::StagedCharacter;
use super::menu_interface::{MenuInterface, MenuRequest};
use super::screens::loading_screen::LoadingProgress;
use super::network::{Credentials, NetworkCommand, NetworkEvent, NetworkLink};
use super::party::{INVITER_TOO_FAR_TEXT, LEADERSHIP_SKILL_VNUM, PartyChoice, PartyCommand, REQUEST_DENIED_KEY, is_inviter_near, wish_answer_line, wish_to_join_line};
use super::player_movement::MovementIntent;
use super::quest_dialogue::{DialogueAnswer, DialogueReply};
use super::quick_slots::QUICK_SLOTS_PER_PAGE;
use super::screens::ThemedScreen;
use super::server_list::ServerList;
use super::shop::{TradeMode, has_walked_away, refusal_text_key, sale_price_lines};
use super::storage::{StorageCommand, closing_line};
use super::wardrobe::{BREAKING_HINT_TEXT, UNKNOWN_WARDROBE_TEXT, WardrobeNotice, WardrobeWish, refusal_text};
use super::trade::{LayingRefusal, OFFERED_ITEM_TEXT, OfferedItem, PARTNER_IS_BUSY_TEXT, PARTNER_TOO_FAR_TEXT, Trade, currency_name, is_within_reach, too_little_text};
use super::screens::alchemy_items::AlchemyItems;
use super::screens::dragon_soul_question::{DragonSoulQuestion, StoneMove, StoneQuestionKind};
use super::screens::dragon_soul_refine_screen::{DragonSoulRefineScreen, RefineRequest};
use super::screens::dragon_soul_screen::{DragonSoulRequest, DragonSoulScreen};
use super::screens::dialog_screen::{DialogAnswer, DialogScreen, POPUP};
use super::screens::inventory_screen::{InventoryAction, InventoryRequest, InventoryScreen, SORT_COMMAND};
use super::screens::item_cells::{ItemWindows, is_worn_cell};
use super::screens::special_inventory_screen::{COLLECT_COMMAND, SpecialInventoryCategory, SpecialInventoryScreen};
use super::screens::item_drop_question::{ItemDropQuestion, QuestionedItem};
use super::screens::item_split_question::ItemSplitQuestion;
use super::screens::item_use_question::{ItemUseQuestion, ItemUseQuestionKind, QuestionedItemPair};
use super::screens::area_map_screen::{AreaMapScreen, MAP_CONTENT_NAME as AREA_MAP_CONTENT_NAME};
use super::screens::chat_screen::{ChatRequest, ChatScreen};
use super::screens::character_screen::{CharacterRequest, CharacterScreen};
use super::screens::mini_map_screen::{MAP_CONTENT_NAME, MiniMapRequest, MiniMapScreen};
use super::screens::money_screen::MoneyScreen;
use super::screens::mouse_buttons_screen::{MouseActionChoice, MouseButtonsScreen};
use super::screens::party_question::{AskedAboutParty, PartyAnswer, PartyQuestion};
use super::screens::party_screen::{PartyAction, PartyScreen};
use super::screens::quest_dialog_screen::QuestDialogScreen;
use super::screens::chest_screen::ChestScreen;
use super::screens::shop_question::{Deal, DealTerms, ShopQuestion};
use super::screens::shop_screen::{ShopRequest, ShopScreen};
use super::screens::storage_windows::{StorageOrder, StorageWindows};
use super::screens::wardrobe_question::WardrobeQuestion;
use super::screens::wardrobe_screen::{WardrobeRequest, WardrobeScreen};
use super::screens::target_screen::{TargetRequest, TargetScreen};
use super::screens::task_bar_screen::{TaskBarGauges, TaskBarRequest, TaskBarScreen};
use super::screens::trade_money_question::TradeMoneyQuestion;
use super::screens::trade_screen::{TradeAction, TradeScreen};
use super::screens::whisper_windows::{WhisperRequest, WhisperWindows};
use super::screens::wiki_screen::WikiScreen;
use crate::interface_host::InterfaceHost;
use crate::client_settings::{ClientSettings, SettingsFile};
use crate::interface_theme::ThemeLibrary;

const WINDOW_MARGIN: f32 = 24.0;
/// How often the item tooltips are written anew: they show remaining times to the minute.
const SECONDS_PER_TOOLTIP_REFRESH: i64 = 60;
/// How often what the quick slot bar and the character window tell (levels, rests, tooltips) is put together anew:
/// more often than this nobody can tell the difference, and doing it for every frame costs more the more frames
/// there are.
const SECONDS_PER_SHEET_REFRESH: f64 = 1.0 / 60.0;
/// Text sizes in logical pixels; scaled by the monitor's scale factor.
const TITLE_FONT_SIZE: f32 = 22.0;
const TEXT_FONT_SIZE: f32 = 14.0;
const HUD_FONT_SIZE: f32 = 12.0;
const TITLE_COLOR: [f32; 4] = [1.0, 0.85, 0.45, 1.0];
const HINT_COLOR: [f32; 4] = [0.65, 0.7, 0.78, 1.0];
const ERROR_COLOR: [f32; 4] = [1.0, 0.5, 0.45, 1.0];
/// What the chat says to a player who shouts again too soon.
const SHOUT_REFUSAL_KEY: &str = "CHAT_SHOUT_LIMIT";
/// Camera turn per pixel of mouse movement and zoom steps per wheel notch.
const CAMERA_RADIANS_PER_PIXEL: f32 = 0.005;
const CAMERA_ZOOM_STEPS_PER_NOTCH: f32 = 1.5;
/// The frame rate counter in the top right corner.
const FRAME_RATE_COLOR: [f32; 4] = [0.55, 1.0, 0.6, 1.0];
/// What a dead character's player can ask of the server: get up where it fell, or in the town.
const RESTART_HERE_COMMAND: &str = "/restart_here";
const RESTART_TOWN_COMMAND: &str = "/restart_town";
/// Picks up the nearest item on the ground (the old client's default key).
const PICK_UP_KEY: KeyCode = KeyCode::KeyZ;
/// The keys that walk the character, relative to where the camera looks.
const MOVE_FORWARD_KEYS: [KeyCode; 2] = [KeyCode::KeyW, KeyCode::ArrowUp];
const MOVE_BACKWARD_KEYS: [KeyCode; 2] = [KeyCode::KeyS, KeyCode::ArrowDown];
const MOVE_RIGHT_KEYS: [KeyCode; 2] = [KeyCode::KeyD, KeyCode::ArrowRight];
const MOVE_LEFT_KEYS: [KeyCode; 2] = [KeyCode::KeyA, KeyCode::ArrowLeft];
/// The keys that turn the camera around the character while they are held: the view turns to the left or to the
/// right (the old client's `Q` / `E`, `app.RotateCamera`).
const CAMERA_TURN_LEFT_KEY: KeyCode = KeyCode::KeyQ;
const CAMERA_TURN_RIGHT_KEY: KeyCode = KeyCode::KeyE;
/// How fast the camera keys turn the view: the old client turns 1.5 degrees every frame of its 60 a second
/// (`c_fDefaultCameraRotateSpeed`).
const CAMERA_KEY_DEGREES_PER_SECOND: f32 = 90.0;
/// Opens and closes the inventory window (the old client's default key).
const INVENTORY_KEY: KeyCode = KeyCode::KeyI;
/// Pieces of the mini map wider than this (in the map window's units) are pictures of map blocks, the others
/// marks: how a run without a window counts them apart.
const MINI_MAP_LARGEST_MARK_SIDE: f32 = 16.0;
/// Opens and closes the special inventory. The old client's default is `J` (and `K` its crafting window, which this
/// client does not have); the user chose `K` (2026-12-18), and `J` does nothing.
const SPECIAL_INVENTORY_KEY: KeyCode = KeyCode::KeyK;
/// Opens and closes the window of the dragon stones; with a Control key held it puts the open deck to work or lets it
/// rest (the old client's defaults).
const DRAGON_SOUL_KEY: KeyCode = KeyCode::KeyO;
/// With a Control key held: gets on the mount the character carries, or off the one it rides (`__PressGKey`).
const RIDE_KEY: KeyCode = KeyCode::KeyG;
const RIDE_COMMAND: &str = "/ride";
/// Shows and hides the wardrobe, which the old client does not have; `U` did nothing there.
const WARDROBE_KEY: KeyCode = KeyCode::KeyU;
/// Shows and hides the character window.
const CHARACTER_KEY: KeyCode = KeyCode::KeyC;
/// Shows and hides the area map (the large picture of the whole map).
const AREA_MAP_KEY: KeyCode = KeyCode::KeyM;
/// The keys of the quick slot bar's slots, first slot first (the old client's defaults): the number keys for the
/// first group, the function keys for the second. With a split key (Shift) held, the number keys open the bar's
/// pages instead.
const QUICK_SLOT_KEYS: [KeyCode; 8] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4];
const QUICK_SLOT_PAGE_KEYS: [KeyCode; 4] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
/// The chat command that spends one stat point on the stat named after it (`/stat st`).
const RAISE_STAT_COMMAND: &str = "/stat";
/// The chat command that spends one skill point on the skill whose vnum follows (`/skillup 61`).
const RAISE_SKILL_COMMAND: &str = "/skillup";
/// Goes on to the next theme of the themes folder (by name, and around).
const NEXT_THEME_KEY: KeyCode = KeyCode::F6;
/// With a Control key held: a bigger interface, a smaller one, and back to the monitor's own scale.
const INTERFACE_SCALE_UP_KEYS: [KeyCode; 2] = [KeyCode::Equal, KeyCode::NumpadAdd];
const INTERFACE_SCALE_DOWN_KEYS: [KeyCode; 2] = [KeyCode::Minus, KeyCode::NumpadSubtract];
const INTERFACE_SCALE_RESET_KEYS: [KeyCode; 2] = [KeyCode::Digit0, KeyCode::Numpad0];
const CONTROL_KEYS: [KeyCode; 2] = [KeyCode::ControlLeft, KeyCode::ControlRight];
/// Held while clicking a stack, these ask for a part of it.
const SPLIT_KEYS: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
/// How long the caret of a text input is shown and then hidden, in seconds.
const CARET_BLINK_SECONDS: f64 = 0.5;
/// How much one press changes the interface scale, and how small and big it may get.
const INTERFACE_SCALE_STEP: f32 = 0.25;
const MINIMUM_INTERFACE_SCALE: f32 = 0.5;
const MAXIMUM_INTERFACE_SCALE: f32 = 4.0;
/// How often a watched theme's files are looked at.
const THEME_FILES_CHECK_SECONDS: f32 = 0.5;
/// What the popup says when a worn item is put down on the world.
const WORN_ITEM_DROP_REFUSAL_KEY: &str = "DROP_ITEM_FAILURE_EQUIP_ITEM";
/// What the popup says when a worn item, or one no shopkeeper takes, is offered to a shop.
const WORN_ITEM_SALE_REFUSAL_KEY: &str = "SHOP_CANNOT_SELL_EQUIPMENT";
const ITEM_SALE_REFUSAL_KEY: &str = "SHOP_CANNOT_SELL_ITEM";
/// How long a line about the interface (the new theme, the new scale, a theme's mistake) stays on the screen.
const INTERFACE_NOTICE_SECONDS: f64 = 5.0;

/// The place of the character's own items that lies at `address` of one of the windows that show them.
fn owned_place_at(item_windows: &ItemWindows<'_>, dragon_soul: Option<&DragonSoulScreen>, host: &InterfaceHost, address: CellAddress) -> Option<ItemPlace> {
    item_windows.cell_at(host, address).map(|cell| ItemPlace { window: INVENTORY as u8, cell }).or_else(|| dragon_soul?.place_at(host, address))
}

/// Where the client is between starting and playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The themed login screen; it and the others before the game belong to [`MenuInterface`].
    Login,
    /// Waiting for the servers to accept the account; the login screen is still there.
    Connecting,
    /// The player chooses one of the account's characters.
    CharacterSelection,
    /// The surroundings of the chosen character are being loaded.
    Loading,
    Playing,
}

/// What happened with the talks of quests, counted for runs without a window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestTalkStatistics {
    /// Pages that opened the quest window, and pages that only carried commands.
    pub pages_shown: u32,
    pub pages_without_window: u32,
    /// Pages the client could not read.
    pub pages_refused: u32,
    /// Answers the player gave (every one closes the window).
    pub answers_given: u32,
    /// The last page that was shown, in one line.
    pub last_page: String,
}

/// What decides which facts [`GameClient::show_sheets`] has to tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SheetWindows {
    quick_slot_page: Option<usize>,
    is_character_shown: bool,
}

pub struct GameClient {
    scene: GameScene,
    /// The login screen, with the server and the saved accounts.
    menu: MenuInterface,
    is_exit_requested: bool,
    link: Option<NetworkLink>,
    screen: Screen,
    /// Skip the character list and play this slot (command line).
    automatic_slot: Option<u8>,
    held_keys: HashSet<KeyCode>,
    pointer_position: Option<Vec2>,
    /// What the mouse buttons do in the world, and which of them are down on it.
    mouse_controls: MouseControls,
    /// Presses and clicks on the world whose actor or ground item still has to be looked up.
    pending_mouse_orders: Vec<MouseOrder>,
    /// How many emotions the character had shown as of the last frame.
    emotions_shown: u32,
    /// The last press chose an actor or a ground item, so it is not a press on the ground behind them.
    press_chose_actor: bool,
    /// Keep attacking whoever is nearest (scripted runs).
    automatic_attack: bool,
    /// Pick up whatever lies within reach (scripted runs).
    automatic_pickup: bool,
    /// A press whose ground point still has to be looked up.
    pending_ground_click: Option<Vec2>,
    /// A destination set from outside (scripted runs).
    pending_destination: Option<Vec2>,
    /// The chat: the newest lines over the world, and the window for typing; `None` like the inventory.
    chat: Option<ChatScreen>,
    /// The windows and letters of the whispers; `None` like the inventory.
    whispers: Option<WhisperWindows>,
    /// The buttons that choose what the mouse buttons do; `None` like the inventory.
    mouse_buttons: Option<MouseButtonsScreen>,
    frame_rate_counter: FrameRateCounter,
    /// The themed screens over the world.
    interface: InterfaceHost,
    /// `None` when the theme's inventory screen could not be read (the reason is among the scene's problems).
    inventory: Option<InventoryScreen>,
    /// The books, stones and other items kept apart from the bag; `None` like the inventory.
    special_inventory: Option<SpecialInventoryScreen>,
    /// The dragon stones and the decks they are worn in; `None` like the inventory.
    dragon_soul: Option<DragonSoulScreen>,
    /// Where dragon stones are refined; the alchemist opens it. `None` like the inventory.
    dragon_soul_refine: Option<DragonSoulRefineScreen>,
    /// Asks before a dragon stone is worn or taken off, and before one is thrown away; `None` like the inventory.
    dragon_soul_question: Option<DragonSoulQuestion>,
    dragon_soul_drop_question: Option<ItemDropQuestion>,
    /// The dragon stones of the character and what is used on them, as the windows were last told.
    alchemy_items: AlchemyItems,
    /// The won and yang panel, shown while the inventory is; `None` like the inventory.
    money: Option<MoneyScreen>,
    /// `None` when the theme's character screen could not be read (the reason is among the scene's problems).
    character: Option<CharacterScreen>,
    /// The bar along the bottom edge with the quick slots; `None` when the theme's screen could not be read.
    task_bar: Option<TaskBarScreen>,
    /// The map around the played character, in the corner of the screen.
    mini_map: Option<MiniMapScreen>,
    /// The large picture of the whole map, a window of its own.
    area_map: Option<AreaMapScreen>,
    /// The wiki window; `None` like the inventory.
    wiki: Option<WikiScreen>,
    /// The window of the shopkeeper the character trades with; `None` like the inventory.
    shop: Option<ShopScreen>,
    /// Asks before something is bought or sold; `None` like the inventory.
    shop_question: Option<ShopQuestion>,
    /// The window of the trade with another player; `None` like the inventory.
    trade: Option<TradeScreen>,
    /// The question how much money is to be laid on its table; `None` like the inventory.
    trade_money_question: Option<TradeMoneyQuestion>,
    /// The members of the character's party and its menu; `None` like the inventory.
    party: Option<PartyScreen>,
    /// Asks whether to join a party or to take somebody in; `None` like the inventory.
    party_question: Option<PartyQuestion>,
    /// The safebox and the mall of the account, and the windows for their password; `None` like the inventory.
    storages: Option<StorageWindows>,
    /// What is in a chest of the bag and how many of them are to be opened; `None` like the inventory.
    chest: Option<ChestScreen>,
    /// The looks the player keeps, and the question before a costume is broken for them; `None` like the inventory.
    wardrobe: Option<WardrobeScreen>,
    wardrobe_question: Option<WardrobeQuestion>,
    /// Where the character stood when the open shop opened; `None` while the server holds no shop open for it.
    shop_opened_at: Option<Vec2>,
    /// The board that shows whom the played character has selected.
    target_board: Option<TargetScreen>,
    /// Asks before an item is thrown onto the ground or destroyed; `None` like the inventory.
    item_drop_question: Option<ItemDropQuestion>,
    /// Asks how many of a stack are to be carried; `None` like the inventory.
    item_split_question: Option<ItemSplitQuestion>,
    /// Asks before an item changes another one for good; `None` like the inventory.
    item_use_question: Option<ItemUseQuestion>,
    /// Tells the player something that needs no answer; `None` like the inventory.
    popup: Option<DialogScreen>,
    /// The window quests talk to the player in; `None` when the theme's screen could not be read.
    quest_dialog: Option<QuestDialogScreen>,
    /// What the quests said in this session, for runs without a window.
    quest_talk_statistics: QuestTalkStatistics,
    /// The interface scale the player asked for; `None` follows the monitor's scale factor.
    interface_scale: Option<f32>,
    /// The monitor's scale factor as of the last frame drawn.
    monitor_scale_factor: f32,
    /// `None` when there is no themes folder (the reason is among the scene's problems).
    theme_library: Option<ThemeLibrary>,
    /// The theme in use (a folder of the themes folder).
    theme_name: String,
    /// Where the chosen theme and scale are remembered between runs; `None` when this run remembers nothing.
    settings_file: Option<SettingsFile>,
    /// Frames per second at most, from the settings; the window keeps to it.
    frame_rate_limit: Option<NonZeroU32>,
    /// Seconds since a watched theme's files were last looked at.
    seconds_since_theme_files_check: f32,
    /// The last thing to tell the player about the interface, and until when (scene clock) it is shown.
    interface_notice: Option<(String, f64)>,
    /// What the inventory window was last told (`None` when it has to be told the items anew): the items' revision, the character's level (a tooltip marks
    /// what the character is too low for) and the minute (a tooltip counts remaining times down).
    shown_items_revision: Option<(u64, i64, i64)>,
    /// When the sheets of the quick slot bar and the character window were last put together
    /// ([`SECONDS_PER_SHEET_REFRESH`]), and for which page and state of the windows.
    shown_sheets: Option<(f64, SheetWindows)>,
}

impl GameClient {
    /// Opens the game data and, when the options carry an account, starts logging in.
    pub fn open(context: &GpuContext, options: &GameOptions) -> Result<Self> {
        let mut scene = GameScene::open(context)?;
        // Without the theme the game is still playable; what is missing is said in the problems line.
        let theme_library = ThemeLibrary::discover().map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        // What the player chose in an earlier run; the command line wins over it.
        let settings_file = options.settings_file();
        let settings = settings_file.as_ref().map(SettingsFile::load).transpose().map_err(|error| scene.problems.push(format!("{error:#}"))).ok().flatten().unwrap_or_default();
        let theme_name = options.starting_theme_name(&settings, &theme_library.as_ref().map(ThemeLibrary::theme_names).unwrap_or_default());
        let theme_directory = theme_library.as_ref().map(|library| library.theme_directory(&theme_name)).unwrap_or_default();
        let interface_texts = scene.interface_texts().map_err(|error| scene.problems.push(format!("{error:#}"))).unwrap_or_default();
        // The player is told of a mistake in an own server list; the built-in one still lets them into the game.
        let (mut servers, servers_problem) = options.server_list().map_or_else(|error| (ServerList::built_in(), Some(format!("{error:#}"))), |servers| (servers, None));
        let asked_channel = servers.apply(&options.address);
        let chosen_channel = asked_channel.or_else(|| servers.index_of(settings.channel_number?)).unwrap_or_default();
        let mut menu = MenuInterface::open(theme_directory.clone(), interface_texts.clone(), servers, chosen_channel, options.accounts_file());
        if let Some(problem) = servers_problem {
            menu.tell(problem, true);
        }
        let mut interface = InterfaceHost::new(theme_directory, interface_texts);
        if options.watch_theme {
            menu.host.watch_theme_files();
            interface.watch_theme_files();
        }
        // First, so that it lies behind every window.
        let chat = ChatScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let inventory = InventoryScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let special_inventory = SpecialInventoryScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let dragon_soul = DragonSoulScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let dragon_soul_refine = DragonSoulRefineScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let money = MoneyScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let character = CharacterScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let task_bar = TaskBarScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let mouse_buttons = MouseButtonsScreen::open(&mut interface, settings.mouse_actions).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let target_board = TargetScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let mini_map = MiniMapScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let area_map = AreaMapScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let wiki = WikiScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let shop = ShopScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let trade = TradeScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let trade_money_question = TradeMoneyQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let party = PartyScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let party_question = PartyQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let storages = StorageWindows::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let chest = ChestScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let wardrobe = WardrobeScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let wardrobe_question = WardrobeQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let shop_question = ShopQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let item_drop_question = ItemDropQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let item_split_question = ItemSplitQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let item_use_question = ItemUseQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let dragon_soul_question = DragonSoulQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let dragon_soul_drop_question = ItemDropQuestion::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let popup = DialogScreen::open(&mut interface, &POPUP).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let quest_dialog = QuestDialogScreen::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let whispers = WhisperWindows::open(&mut interface).map_err(|error| scene.problems.push(format!("{error:#}"))).ok();
        let mut client = Self {
            scene,
            menu,
            is_exit_requested: false,
            link: None,
            screen: Screen::Login,
            automatic_slot: options.slot,
            held_keys: HashSet::new(),
            pointer_position: None,
            mouse_controls: MouseControls::new(settings.mouse_actions),
            pending_mouse_orders: Vec::new(),
            emotions_shown: 0,
            press_chose_actor: false,
            automatic_attack: false,
            automatic_pickup: false,
            pending_ground_click: None,
            pending_destination: None,
            chat,
            whispers,
            mouse_buttons,
            frame_rate_counter: FrameRateCounter::default(),
            interface,
            inventory,
            special_inventory,
            dragon_soul,
            dragon_soul_refine,
            dragon_soul_question,
            dragon_soul_drop_question,
            alchemy_items: AlchemyItems::default(),
            money,
            character,
            task_bar,
            target_board,
            mini_map,
            area_map,
            wiki,
            shop,
            shop_question,
            trade,
            trade_money_question,
            party,
            party_question,
            storages,
            chest,
            wardrobe,
            wardrobe_question,
            shop_opened_at: None,
            item_drop_question,
            item_split_question,
            item_use_question,
            popup,
            quest_dialog,
            quest_talk_statistics: QuestTalkStatistics::default(),
            interface_scale: options.interface_scale.or(settings.interface_scale),
            monitor_scale_factor: 1.0,
            theme_library,
            theme_name,
            settings_file,
            frame_rate_limit: settings.frame_rate_limit,
            seconds_since_theme_files_check: 0.0,
            interface_notice: None,
            shown_items_revision: None,
            shown_sheets: None,
        };
        if let Some(credentials) = &options.credentials {
            client.start_login(credentials.clone());
        }
        Ok(client)
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// Whether the player asked for the program to end.
    pub fn is_exit_requested(&self) -> bool {
        self.is_exit_requested
    }

    /// What the screen before the game shows, in one line for runs without a window.
    pub fn menu_summary(&self) -> String {
        self.menu.summary()
    }

    pub fn scene(&self) -> &GameScene {
        &self.scene
    }

    pub fn viewport_resized(&mut self, context: &GpuContext) {
        self.scene.viewport_resized(context);
    }

    /// Asks the played character to walk to a game world position (what a click on the ground does).
    pub fn walk_to(&mut self, destination: Vec2) {
        self.pending_destination = Some(destination);
    }

    /// Makes the played character fight whoever is nearest, one opponent after the other (scripted runs).
    pub fn set_automatic_attack(&mut self, automatic_attack: bool) {
        self.automatic_attack = automatic_attack;
    }

    /// Makes the played character pick up every item within reach that it may have (scripted runs).
    pub fn set_automatic_pickup(&mut self, automatic_pickup: bool) {
        self.automatic_pickup = automatic_pickup;
    }

    /// Shows the inventory window when it is hidden, hides it when it is shown (what the inventory key does).
    pub fn toggle_inventory(&mut self) {
        if let Some(inventory) = &self.inventory {
            inventory.toggle(&mut self.interface);
        }
    }

    /// Shows the special inventory when it is hidden, hides it when it is shown (its key, and its button in the
    /// inventory window).
    pub fn toggle_special_inventory(&mut self) {
        if let Some(special_inventory) = &self.special_inventory {
            special_inventory.toggle(&mut self.interface);
        }
    }

    /// The category and the page (from 0) the special inventory is open at, while it is shown.
    pub fn shown_special_inventory_page(&self) -> Option<(SpecialInventoryCategory, usize)> {
        self.special_inventory.as_ref().filter(|special_inventory| special_inventory.is_shown(&self.interface)).map(SpecialInventoryScreen::open_page)
    }

    /// Whether the inventory window is shown.
    /// Shows the character window when it is hidden, hides it when it is shown (what the character key does).
    pub fn toggle_character(&mut self) {
        if let Some(character) = &self.character {
            character.toggle(&mut self.interface);
        }
    }

    pub fn is_character_shown(&self) -> bool {
        self.character.as_ref().is_some_and(|character| character.is_shown(&self.interface))
    }

    /// Shows the area map when it is hidden, hides it when it is shown (what its key and the mini map's button
    /// do). Nothing happens on a map without such a picture.
    pub fn toggle_area_map(&mut self) {
        if let Some(area_map) = &self.area_map {
            area_map.toggle(&mut self.interface);
        }
    }

    /// Shows the wiki window when it is hidden, hides it when it is shown (what the inventory's wiki button does).
    pub fn toggle_wiki(&mut self) {
        if let Some(wiki) = &self.wiki {
            wiki.toggle(&mut self.interface);
        }
    }

    /// The wiki window in one word, for runs without a window.
    pub fn wiki_summary(&self) -> &'static str {
        match &self.wiki {
            None => "ekran okunamadı",
            Some(wiki) if wiki.is_shown(&self.interface) => "açık",
            Some(_) => "kapalı",
        }
    }

    /// Asks the server for what the user did on the character window. Nothing changes here: the server answers
    /// with the character's new points.
    pub fn act_on_character(&mut self, request: CharacterRequest) {
        match request {
            // The old client's script asks with the chat command, too.
            CharacterRequest::RaiseStat(stat) => self.say(format!("{RAISE_STAT_COMMAND} {}", stat.command_word())),
            CharacterRequest::RaiseSkill(vnum) => self.say(format!("{RAISE_SKILL_COMMAND} {vnum}")),
            CharacterRequest::UseSkill(vnum) => self.scene.use_skill(vnum, self.interface.texts()),
            // The server is asked with a chat command; its answer starts the motion.
            CharacterRequest::ShowEmotion(index) => {
                if let Some(chat_line) = self.scene.ask_for_emotion(index, self.interface.texts()) {
                    self.say(chat_line);
                }
            }
            // The quest answers with a page of its talk, which opens the quest window.
            CharacterRequest::OpenQuest(index) => self.send(NetworkCommand::AskAboutQuest { index }),
        }
    }

    /// Sends the played character to talk to the nearest NPC of the race `race` (scripted runs). Returns whether
    /// one is in sight.
    pub fn talk_to_nearest(&mut self, race: u32) -> bool {
        self.scene.talk_to_nearest(race)
    }

    /// Uses the skill `vnum` on whoever is selected; with nobody selected the nearest opponent is selected first
    /// (scripted runs: there is no pointer to select somebody with).
    pub fn use_skill_on_nearest(&mut self, vnum: u32) {
        if self.scene.state.target().is_none() {
            self.scene.select_nearest_opponent();
        }
        self.act_on_character(CharacterRequest::UseSkill(vnum));
    }

    pub fn is_inventory_shown(&self) -> bool {
        self.inventory.as_ref().is_some_and(|inventory| inventory.is_shown(&self.interface))
    }

    /// The theme in use.
    pub fn theme_name(&self) -> &str {
        &self.theme_name
    }

    /// Changes the interface's theme while the game runs: the screens stay as they are (open or not, where they
    /// were dragged, their pages and contents) and get the looks of `theme_name`. A theme that cannot be read or
    /// lacks a part a screen needs is refused and the theme in use stays.
    pub fn set_theme(&mut self, theme_name: &str) -> Result<()> {
        let library = self.theme_library.as_ref().context("tema klasörü bulunamadığı için tema değiştirilemiyor")?;
        let (theme_directory, previous_directory) = (library.theme_directory(theme_name), self.menu.host.theme_directory().to_owned());
        self.menu.host.set_theme_directory(theme_directory.clone())?;
        if let Err(error) = self.interface.set_theme_directory(theme_directory) {
            // All or nothing: the login screen goes back to the theme that stays.
            self.menu.host.set_theme_directory(previous_directory)?;
            self.menu.theme_was_read();
            return Err(error);
        }
        self.theme_name = theme_name.to_owned();
        self.theme_was_read();
        self.remember_settings();
        Ok(())
    }

    /// How many frames per second the player wants at most; `None` is no limit.
    pub fn frame_rate_limit(&self) -> Option<NonZeroU32> {
        self.frame_rate_limit
    }

    /// Writes the theme, the scale, the mouse buttons' actions, the frame rate limit and the channel in use to the settings file, for the next run to start with. Failing to
    /// is no reason to disturb the game: the terminal is told.
    fn remember_settings(&self) {
        let Some(settings_file) = &self.settings_file else { return };
        let settings = ClientSettings { theme_name: Some(self.theme_name.clone()), interface_scale: self.interface_scale, mouse_actions: self.mouse_controls.actions, frame_rate_limit: self.frame_rate_limit, channel_number: self.menu.chosen_channel_number().filter(|number| *number != 0) };
        if let Err(error) = settings_file.save(&settings) {
            eprintln!("uyarı: {error:#}");
        }
    }

    /// After the theme's files were read: the screens write what they show into their new parts. A screen that
    /// could not be opened so far (its files had a mistake) gets another chance.
    fn theme_was_read(&mut self) {
        self.menu.theme_was_read();
        if self.inventory.is_none() {
            self.inventory = InventoryScreen::open(&mut self.interface).ok();
        }
        if self.special_inventory.is_none() {
            self.special_inventory = SpecialInventoryScreen::open(&mut self.interface).ok();
        }
        if self.dragon_soul.is_none() {
            self.dragon_soul = DragonSoulScreen::open(&mut self.interface).ok();
        }
        if self.dragon_soul_refine.is_none() {
            self.dragon_soul_refine = DragonSoulRefineScreen::open(&mut self.interface).ok();
        }
        if self.dragon_soul_question.is_none() {
            self.dragon_soul_question = DragonSoulQuestion::open(&mut self.interface).ok();
        }
        if self.dragon_soul_drop_question.is_none() {
            self.dragon_soul_drop_question = ItemDropQuestion::open(&mut self.interface).ok();
        }
        if self.money.is_none() {
            self.money = MoneyScreen::open(&mut self.interface).ok();
        }
        if self.character.is_none() {
            self.character = CharacterScreen::open(&mut self.interface).ok();
        }
        if self.task_bar.is_none() {
            self.task_bar = TaskBarScreen::open(&mut self.interface).ok();
        }
        if self.target_board.is_none() {
            self.target_board = TargetScreen::open(&mut self.interface).ok();
        }
        if self.mini_map.is_none() {
            self.mini_map = MiniMapScreen::open(&mut self.interface).ok();
        }
        if self.area_map.is_none() {
            self.area_map = AreaMapScreen::open(&mut self.interface).ok();
        }
        if self.wiki.is_none() {
            self.wiki = WikiScreen::open(&mut self.interface).ok();
        }
        if self.shop.is_none() {
            self.shop = ShopScreen::open(&mut self.interface).ok();
        }
        if self.shop_question.is_none() {
            self.shop_question = ShopQuestion::open(&mut self.interface).ok();
        }
        if self.trade.is_none() {
            self.trade = TradeScreen::open(&mut self.interface).ok();
        }
        if self.trade_money_question.is_none() {
            self.trade_money_question = TradeMoneyQuestion::open(&mut self.interface).ok();
        }
        if self.party.is_none() {
            self.party = PartyScreen::open(&mut self.interface).ok();
        }
        if self.party_question.is_none() {
            self.party_question = PartyQuestion::open(&mut self.interface).ok();
        }
        if self.storages.is_none() {
            self.storages = StorageWindows::open(&mut self.interface).ok();
        }
        if self.chest.is_none() {
            self.chest = ChestScreen::open(&mut self.interface).ok();
        }
        if self.wardrobe_question.is_none() {
            self.wardrobe_question = WardrobeQuestion::open(&mut self.interface).ok();
        }
        if self.item_drop_question.is_none() {
            self.item_drop_question = ItemDropQuestion::open(&mut self.interface).ok();
        }
        if self.item_split_question.is_none() {
            self.item_split_question = ItemSplitQuestion::open(&mut self.interface).ok();
        }
        if self.item_use_question.is_none() {
            self.item_use_question = ItemUseQuestion::open(&mut self.interface).ok();
        }
        if self.popup.is_none() {
            self.popup = DialogScreen::open(&mut self.interface, &POPUP).ok();
        }
        if self.quest_dialog.is_none() {
            self.quest_dialog = QuestDialogScreen::open(&mut self.interface).ok();
        }
        if self.chat.is_none() {
            self.chat = ChatScreen::open(&mut self.interface).ok();
        }
        if self.whispers.is_none() {
            self.whispers = WhisperWindows::open(&mut self.interface).ok();
            self.begin_whispering();
        }
        if self.mouse_buttons.is_none() {
            self.mouse_buttons = MouseButtonsScreen::open(&mut self.interface, self.mouse_controls.actions).ok();
        }
        // A screen opened only now knows no items yet.
        self.shown_items_revision = None;
        self.shown_sheets = None;
        let screens: [Option<&dyn ThemedScreen>; 31] = [
            self.wardrobe.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.wardrobe_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.chest.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.storages.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.party.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.party_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.whispers.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.shop.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.shop_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.trade.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.trade_money_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.dragon_soul.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.dragon_soul_refine.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.dragon_soul_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.dragon_soul_drop_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.mouse_buttons.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.chat.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.area_map.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.wiki.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.mini_map.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.task_bar.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.target_board.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.character.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.item_split_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.item_use_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.inventory.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.special_inventory.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.money.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.item_drop_question.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.popup.as_ref().map(|screen| screen as &dyn ThemedScreen),
            self.quest_dialog.as_ref().map(|screen| screen as &dyn ThemedScreen),
        ];
        for screen in screens.into_iter().flatten() {
            screen.refresh(&mut self.interface);
        }
    }

    /// Tells the player something about the interface for a few seconds (and whoever reads the terminal).
    fn notify_about_interface(&mut self, notice: String) {
        eprintln!("arayüz: {notice}");
        if self.screen != Screen::Playing {
            self.menu.tell(notice.clone(), false);
        }
        self.interface_notice = Some((notice, self.scene.now() + INTERFACE_NOTICE_SECONDS));
    }

    /// What the theme key does: on to the next theme of the themes folder.
    pub fn switch_to_next_theme(&mut self) {
        let Some(next_theme_name) = self.theme_library.as_ref().and_then(|library| library.theme_after(&self.theme_name)) else {
            self.notify_about_interface(format!("'{}' dışında tema yok", self.theme_name));
            return;
        };
        let notice = match self.set_theme(&next_theme_name) {
            Ok(()) => format!("tema: {next_theme_name}"),
            Err(error) => format!("'{next_theme_name}' teması kullanılamıyor: {error:#}"),
        };
        self.notify_about_interface(notice);
    }

    /// Looks at a watched theme's files now and then and reads them anew when they were edited.
    fn follow_theme_files(&mut self, elapsed_seconds: f32) {
        self.seconds_since_theme_files_check += elapsed_seconds;
        if self.seconds_since_theme_files_check < THEME_FILES_CHECK_SECONDS {
            return;
        }
        self.seconds_since_theme_files_check = 0.0;
        // Both look at the same files, so both or neither have something new.
        let menu_outcome = self.menu.host.reload_changed_theme();
        match self.interface.reload_changed_theme().map(|outcome| outcome.and(menu_outcome.unwrap_or(Ok(())))) {
            None => {}
            Some(Ok(())) => {
                self.theme_was_read();
                self.notify_about_interface(format!("'{}' teması dosyalarından yenilendi", self.theme_name));
            }
            Some(Err(error)) => self.notify_about_interface(format!("tema dosyalarında hata, eski görünüm duruyor: {error:#}")),
        }
    }

    /// The interface scale in use: the player's own, or the monitor's.
    pub fn interface_scale(&self) -> f32 {
        self.interface_scale.unwrap_or(self.monitor_scale_factor)
    }

    /// Makes the interface `steps` steps bigger (negative: smaller), within what is still usable.
    pub fn step_interface_scale(&mut self, steps: f32) {
        let scale = (((self.interface_scale() / INTERFACE_SCALE_STEP).round() + steps) * INTERFACE_SCALE_STEP).clamp(MINIMUM_INTERFACE_SCALE, MAXIMUM_INTERFACE_SCALE);
        self.interface_scale = Some(scale);
        self.remember_settings();
        self.notify_about_interface(format!("arayüz ölçeği {scale}"));
    }

    /// Lets the interface follow the monitor's scale factor again.
    pub fn reset_interface_scale(&mut self) {
        self.interface_scale = None;
        self.remember_settings();
        self.notify_about_interface(format!("arayüz ölçeği ekranınki ({})", self.monitor_scale_factor));
    }

    /// What the interface on the screen could not draw, one sentence each.
    pub fn interface_problems(&self) -> &[String] {
        if self.screen == Screen::Playing { &self.interface.problems } else { &self.menu.host.problems }
    }

    /// Hands what the user did on the interface to the screens' logic.
    fn handle_interface_events(&mut self) {
        for event in self.interface.desktop.take_events() {
            let Some(event) = self.without_look_into_chest(event) else { continue };
            // While a costume is to be broken nothing else is done with the items.
            if self.handle_wardrobe_event(&event) {
                continue;
            }
            // An item carried into or out of the shop or a storage or onto the table of a trade, or chosen for one of them, is
            // not the item windows' business.
            if self.handle_storage_event(&event) || self.handle_shop_event(&event) || self.handle_trade_event(&event) {
                continue;
            }
            // Each item window acts on its own buttons; what was done with an item is worked out over both, so
            // that an item can be carried from one to the other.
            let button_request = self.inventory.as_mut().and_then(|inventory| inventory.handle_own_event(&mut self.interface, &event));
            let button_request = button_request.or_else(|| self.special_inventory.as_mut()?.handle_own_event(&mut self.interface, &event));
            // What the alchemy windows take of an item of the inventory (a stone put into the refining window) is not
            // the inventory's own business any more.
            let is_taken_by_alchemy = self.handle_alchemy_event(&event);
            let request = button_request.or_else(|| if is_taken_by_alchemy { None } else { self.item_windows().request_of(&self.interface, &event) });
            match request {
                Some(InventoryRequest::Act(action)) => self.act_on_inventory(action),
                Some(InventoryRequest::ConfirmDrop { cell, count }) => self.ask_to_drop_item(cell, count),
                Some(InventoryRequest::ConfirmUseOnItem { from, to, question }) => self.ask_to_use_item_on_item(from, to, question),
                Some(InventoryRequest::AskStackPart { address, cell }) => {
                    if let (Some(item), Some(question)) = (self.questioned_item(cell), &mut self.item_split_question) {
                        question.ask(&mut self.interface, address, item);
                    }
                }
                Some(InventoryRequest::RefuseWornDrop) => self.show_popup(WORN_ITEM_DROP_REFUSAL_KEY),
                Some(InventoryRequest::CollectSpecialItems) => self.say(COLLECT_COMMAND.to_owned()),
                Some(InventoryRequest::SortBag) => self.say(SORT_COMMAND.to_owned()),
                Some(InventoryRequest::ToggleSpecialInventory) => self.toggle_special_inventory(),
                Some(InventoryRequest::ToggleDragonSoul) => self.toggle_dragon_soul(),
                Some(InventoryRequest::ToggleMall) => {
                    if let Some(order) = self.storages.as_mut().map(|storages| storages.toggle(&mut self.interface, StorageKind::Mall)) {
                        self.act_on_storage(order);
                    }
                }
                Some(InventoryRequest::ToggleWiki) => self.toggle_wiki(),
                Some(InventoryRequest::ToggleWardrobe) => self.toggle_wardrobe(),
                None => {}
            }
            if let Some(order) = self.chest.as_mut().and_then(|chest| chest.handle_event(&mut self.interface, &event)) {
                let place = ItemPlace { window: INVENTORY as u8, cell: order.cell };
                self.send_about_items(NetworkCommand::Chest(ChestRequest::Open { place, count: order.count }));
            }
            let now = self.scene.now();
            match self.chat.as_mut().and_then(|chat| chat.handle_event(&mut self.interface, &event, now)) {
                Some(ChatRequest::Say { mode, text }) => self.send(NetworkCommand::Say { kind: mode.chat_kind(), text }),
                Some(ChatRequest::RefuseShout) => {
                    let refusal = self.interface.texts().get(SHOUT_REFUSAL_KEY).unwrap_or(SHOUT_REFUSAL_KEY).to_owned();
                    self.scene.state.add_notice(refusal, now);
                }
                Some(ChatRequest::Whisper { name, text }) => self.whisper_to(&name, text.as_deref()),
                None => {}
            }
            if let Some(request) = self.whispers.as_mut().and_then(|whispers| whispers.handle_event(&mut self.interface, &event, now)) {
                self.act_on_whisper(request);
            }
            if let Some(request) = self.character.as_mut().and_then(|character| character.handle_event(&mut self.interface, &event)) {
                self.act_on_character(request);
            }
            if let Some(choice) = self.mouse_buttons.as_mut().and_then(|mouse_buttons| mouse_buttons.handle_event(&mut self.interface, &event)) {
                self.choose_mouse_action(choice);
            }
            if let Some(request) = self.task_bar.as_mut().and_then(|task_bar| task_bar.handle_event(&mut self.interface, &event)) {
                self.act_on_task_bar(request);
            }
            if let Some(MiniMapRequest::ToggleAreaMap) = self.mini_map.as_mut().and_then(|mini_map| mini_map.handle_event(&mut self.interface, &event)) {
                self.toggle_area_map();
            }
            match self.target_board.as_mut().and_then(|target_board| target_board.handle_event(&mut self.interface, &event)) {
                Some(TargetRequest::ClearTarget) => self.clear_target(),
                Some(TargetRequest::Whisper { name }) => self.whisper_to(&name, None),
                Some(TargetRequest::Trade) => self.ask_target_for_trade(),
                Some(TargetRequest::Party(choice)) => self.act_on_party_choice(choice),
                // The server is told with a chat command, as the old client's script tells it.
                Some(TargetRequest::AllowEmotion) => {
                    if let Some(chat_line) = self.scene.emotion_allowance_line() {
                        self.say(chat_line);
                    }
                }
                None => {}
            }
            match self.party.as_mut().and_then(|party| party.handle_event(&mut self.interface, &event)) {
                Some(PartyAction::Select { vid }) => self.scene.select_actor(vid),
                Some(PartyAction::Ask(requests)) => requests.into_iter().for_each(|request| self.send(NetworkCommand::Party(request))),
                None => {}
            }
            if let Some(answer) = self.party_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, &event)) {
                self.answer_about_party(answer);
            }
            let dropped = self.item_drop_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, &event));
            let used_on_item = self.item_use_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, &event));
            for action in [dropped, used_on_item].into_iter().flatten() {
                self.act_on_inventory(action);
            }
            // The chosen part of a stack is carried at the pointer, as if the user had picked it up.
            if let Some(part) = self.item_split_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, &event)) {
                self.interface.desktop.carry_item(part.from, part.count);
            }
            // A popup's only answer closes it; nobody waits for it.
            if let Some(popup) = &self.popup {
                popup.handle_event(&mut self.interface, &event);
            }
            if let Some(replies) = self.quest_dialog.as_mut().and_then(|dialog| dialog.handle_event(&mut self.interface, &event)) {
                self.send_quest_replies(replies);
            }
        }
    }

    /// The server said something about the shop the character looks at.
    fn shop_noticed(&mut self, notice: ShopNotice) {
        match notice {
            ShopNotice::Opened { offers, .. } => {
                let Some(shop) = &mut self.shop else {
                    // Nobody could close a shop that is not shown, and the server would open no other one.
                    self.send(NetworkCommand::LeaveShop);
                    return;
                };
                self.shop_opened_at = Some(self.scene.player_position().unwrap_or_default());
                // The bag is what the player buys into and sells from (`OpenShopDialog`).
                if let Some(inventory) = self.inventory.as_ref().filter(|inventory| !inventory.is_shown(&self.interface)) {
                    inventory.toggle(&mut self.interface);
                }
                shop.visit(&mut self.interface, offers);
                self.shown_items_revision = None;
            }
            ShopNotice::Closed => self.shop_is_over(),
            // The item and what it cost come with the usual packets.
            ShopNotice::Bought => {}
            ShopNotice::Refused(refusal) => self.show_popup(refusal_text_key(refusal)),
        }
    }

    /// Puts the shop and its question away without telling the server.
    fn shop_is_over(&mut self) {
        self.shop_opened_at = None;
        if let Some(question) = &mut self.shop_question {
            question.withdraw(&mut self.interface);
        }
        if let Some(shop) = &mut self.shop {
            shop.withdraw(&mut self.interface);
        }
        // The tooltips of the bag tell no prices any more.
        self.shown_items_revision = None;
    }

    /// Ends the visit to the open shop, however the player did it, and tells the server: it opens no other shop before.
    fn leave_shop(&mut self) {
        if self.shop_opened_at.is_some() {
            self.send(NetworkCommand::LeaveShop);
        }
        self.shop_is_over();
    }

    /// Hands something the user did to the shop and its question. Returns whether it was about them.
    fn handle_shop_event(&mut self, event: &InterfaceEvent) -> bool {
        if let Some(deal) = self.shop_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, event)) {
            self.send(match deal {
                Deal::Buy { cell } => NetworkCommand::BuyFromShop { cell },
                Deal::Sell { item, count } => NetworkCommand::SellToShop { cell: item.cell, count },
            });
            return true;
        }
        let item_windows = ItemWindows::of_screens(self.inventory.as_ref(), self.special_inventory.as_ref());
        let request = self.shop.as_mut().and_then(|shop| shop.handle_event(&mut self.interface, event, |host, address| item_windows.cell_at(host, address)));
        if let Some(request) = request {
            self.act_on_shop(request);
            return true;
        }
        // While the shop's selling button is down an item of the bag is sold, not used (`UseItemSlot`).
        let is_selling = self.shop.as_ref().is_some_and(|shop| shop.mode() == Some(TradeMode::Sell));
        matches!(event, InterfaceEvent::ItemUsed(address) if is_selling && self.inventory_place_at(*address).is_some())
    }

    /// Does what the user asked for in the shop. Nothing changes hands here: the server answers with the items and the
    /// money as they are then.
    fn act_on_shop(&mut self, request: ShopRequest) {
        // One deal at a time: while a question is open nothing else is bought or asked about.
        let is_asking = self.shop_question.as_ref().is_some_and(|question| question.asked_deal().is_some());
        match request {
            ShopRequest::Leave => self.leave_shop(),
            ShopRequest::Hint(mode) => {
                let text = self.interface.texts().get(mode.hint_key()).unwrap_or(mode.hint_key()).to_owned();
                let now = self.scene.now();
                self.scene.state.add_notice(text, now);
            }
            _ if is_asking => {}
            ShopRequest::Buy { cell } => self.send(NetworkCommand::BuyFromShop { cell }),
            ShopRequest::AskToBuy { cell } => {
                let Some(offer) = self.shop.as_ref().and_then(|shop| shop.offer(cell)) else { return };
                let item_name = self.scene.item_name(offer.vnum);
                let terms = DealTerms { item_name: &item_name, count: offer.properties.count, price: offer.price, cheque: offer.cheque };
                if let Some(question) = &mut self.shop_question {
                    question.ask(&mut self.interface, Deal::Buy { cell }, terms);
                }
            }
            ShopRequest::AskToSell { cell, count } => self.ask_to_sell(cell, count),
        }
    }

    /// Asks the player whether the item in `cell` of the inventory window is to be sold; `count` of its stack when only
    /// a part of it was carried.
    fn ask_to_sell(&mut self, cell: u16, count: Option<u16>) {
        if is_worn_cell(cell) {
            return self.show_popup(WORN_ITEM_SALE_REFUSAL_KEY);
        }
        let Some(item) = self.questioned_item(cell) else { return };
        let count = count.map_or(item.count, |count| count.min(item.count));
        let Some(price) = self.scene.sale_price(item.vnum, count) else { return self.show_popup(ITEM_SALE_REFUSAL_KEY) };
        let item_name = self.scene.item_name(item.vnum);
        if let Some(question) = &mut self.shop_question {
            question.ask(&mut self.interface, Deal::Sell { item, count }, DealTerms { item_name: &item_name, count, price, cheque: 0 });
        }
    }

    /// Keeps the open shop up to date: an item picked up while one of the shop's buttons is down is chosen, not carried,
    /// and a character that walked away has left.
    fn update_shop(&mut self) {
        let Some(opened_at) = self.shop_opened_at else { return };
        if self.scene.player_position().is_some_and(|position| has_walked_away(opened_at, position)) {
            return self.leave_shop();
        }
        let request = self.interface.desktop.carried_item().and_then(|carried| self.shop.as_ref()?.request_of_picked(carried, self.inventory_place_at(carried.from).map(|place| place.cell)));
        if let Some(request) = request {
            self.interface.desktop.let_go_of_carried_item();
            self.act_on_shop(request);
        }
    }

    /// The shop in one line, for runs without a window.
    pub fn shop_summary(&self) -> String {
        let shop = self.shop.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), |shop| shop.summary(&self.interface));
        let question = self.shop_question.as_ref().and_then(ShopQuestion::message).map_or_else(String::new, |message| format!(" · soru: {message}"));
        let refusal = self.popup.as_ref().filter(|popup| popup.is_shown(&self.interface)).map_or_else(String::new, |popup| format!(" · bildirim: {}", popup.message()));
        format!("{shop}{question}{refusal}")
    }

    /// The server said something about a storage of the account.
    fn storage_noticed(&mut self, notice: &StorageNotice) {
        let is_opening = matches!(notice, StorageNotice::Opened { .. });
        let position = self.scene.player_position().unwrap_or_default();
        let Some(storages) = &mut self.storages else {
            // Nobody could close a storage that is not shown, and an open safebox rules out trades and shops.
            if let StorageNotice::Opened { kind, .. } = notice {
                self.say(closing_line(*kind).to_owned());
            }
            return;
        };
        let order = storages.notice(&mut self.interface, notice, position);
        // The bag is where the player takes from what goes in and puts what comes out.
        if let Some(inventory) = self.inventory.as_ref().filter(|inventory| is_opening && !inventory.is_shown(&self.interface)) {
            inventory.toggle(&mut self.interface);
        }
        self.shown_items_revision = None;
        if let Some(order) = order {
            self.act_on_storage(order);
        }
    }

    /// Does what the player asked for in the windows of the storages. The items move when the server says so.
    fn act_on_storage(&mut self, order: StorageOrder) {
        match order {
            StorageOrder::Say(line) => self.say(line),
            StorageOrder::Ask(request) => self.send_about_items(NetworkCommand::Storage(request)),
            StorageOrder::Tell(text) => self.tell(text),
            StorageOrder::Warn(text) => self.show_popup(&text),
        }
    }

    /// Hands something the user did to the windows of the storages. Returns whether something had to happen for it.
    fn handle_storage_event(&mut self, event: &InterfaceEvent) -> bool {
        let (item_windows, dragon_soul) = (ItemWindows::of_screens(self.inventory.as_ref(), self.special_inventory.as_ref()), self.dragon_soul.as_ref());
        let place_at = |host: &InterfaceHost, address: CellAddress| owned_place_at(&item_windows, dragon_soul, host, address);
        let order = self.storages.as_mut().and_then(|storages| storages.handle_event(&mut self.interface, event, place_at));
        let has_order = order.is_some();
        if let Some(order) = order {
            self.act_on_storage(order);
        }
        has_order
    }

    /// Closes a storage the character walked away from.
    fn update_storages(&mut self) {
        let Some(position) = self.scene.player_position() else { return };
        let orders = self.storages.as_mut().map(|storages| storages.character_is_at(&mut self.interface, position)).unwrap_or_default();
        orders.into_iter().for_each(|order| self.act_on_storage(order));
    }

    /// Puts the windows of the storages away without telling the server.
    fn storages_are_over(&mut self) {
        if let Some(storages) = &mut self.storages {
            storages.forget_everything(&mut self.interface);
        }
    }

    /// The storages in one line, for runs without a window.
    pub fn storage_summary(&self) -> String {
        self.storages.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), StorageWindows::summary)
    }

    /// Opens the chest window when `event` is a look into a chest of the bag. What is left to do comes back: any other event as it
    /// is, and a look into something that is no chest as the use of it, which is what the click means without the look key.
    fn without_look_into_chest(&mut self, event: InterfaceEvent) -> Option<InterfaceEvent> {
        let InterfaceEvent::ItemLookRequested(address) = event else { return Some(event) };
        let chest_item = self.inventory_place_at(address).and_then(|place| self.questioned_item(place.cell)).filter(|item| self.scene.is_chest(item.vnum));
        let (Some(item), Some(chest)) = (chest_item, &mut self.chest) else { return Some(InterfaceEvent::ItemUsed(address)) };
        chest.look_into(&mut self.interface, ChestLook::new(item.cell, item.vnum, item.count));
        self.shown_items_revision = None;
        self.send(NetworkCommand::Chest(ChestRequest::LookInto { cell: item.cell }));
        None
    }

    /// The server said what is in a chest.
    fn chest_contents_came(&mut self, contents: &ChestContents) {
        if self.chest.as_mut().is_some_and(|chest| chest.take_contents(&mut self.interface, contents)) {
            self.tell(UNKNOWN_CONTENTS_TEXT.to_owned());
        }
        self.shown_items_revision = None;
    }

    /// Lets go of an item of the chest window: what a chest can give cannot be carried anywhere.
    fn update_chest(&mut self) {
        let is_carried_from_chest = self.interface.desktop.carried_item().is_some_and(|carried| self.chest.as_ref().is_some_and(|chest| chest.handle() == carried.from.screen));
        if is_carried_from_chest {
            self.interface.desktop.let_go_of_carried_item();
        }
    }

    /// Closes the chest window.
    fn chest_is_over(&mut self) {
        if let Some(chest) = &mut self.chest {
            chest.withdraw(&mut self.interface);
        }
    }

    /// The chest window in one line, for runs without a window.
    pub fn chest_summary(&self) -> String {
        self.chest.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), ChestScreen::summary)
    }

    /// Shows the wardrobe when it is hidden, hides it when it is shown.
    pub fn toggle_wardrobe(&mut self) {
        if let Some(wardrobe) = &mut self.wardrobe {
            wardrobe.toggle(&mut self.interface);
        }
    }

    /// The server said something about the wardrobe.
    fn wardrobe_noticed(&mut self, notice: &WardrobeNotice) {
        let unknown = self.wardrobe.as_mut().map(|wardrobe| wardrobe.apply(&mut self.interface, notice, |vnum| self.scene.costume_traits(vnum))).unwrap_or_default();
        for vnum in unknown {
            self.scene.note_problem(format!("gardırop: {vnum} gösterilemiyor, eşya tablolarında bir kostüm olarak yok"));
        }
        match notice {
            WardrobeNotice::Added(vnum) => self.tell(format!("{} gardırobuna eklendi.", self.scene.item_name(*vnum))),
            WardrobeNotice::Refused(reason) => self.show_popup(&refusal_text(reason)),
            WardrobeNotice::Unreadable(line) => self.scene.note_problem(format!("gardırop: sunucunun satırı okunamadı: {line}")),
            _ => {}
        }
    }

    /// Hands something the user did to the wardrobe. Returns whether it was the wardrobe's: while a costume is to be
    /// broken everything that is done with an item is.
    fn handle_wardrobe_event(&mut self, event: &InterfaceEvent) -> bool {
        if let Some(costume) = self.wardrobe_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, event)) {
            self.ask_wardrobe(WardrobeWish::Break { cell: costume.cell, vnum: costume.vnum });
            return true;
        }
        if let Some(request) = self.wardrobe.as_mut().and_then(|wardrobe| wardrobe.handle_event(&mut self.interface, event)) {
            self.act_on_wardrobe(request);
            return true;
        }
        let is_about_an_item = matches!(event, InterfaceEvent::ItemUsed(_) | InterfaceEvent::ItemLookRequested(_) | InterfaceEvent::ItemMoved { .. } | InterfaceEvent::ItemDroppedOutside { .. } | InterfaceEvent::ItemSplitRequested(_));
        is_about_an_item && self.is_breaking_costumes()
    }

    fn act_on_wardrobe(&mut self, request: WardrobeRequest) {
        match request {
            WardrobeRequest::Ask(wish) => self.ask_wardrobe(wish),
            WardrobeRequest::Tell(text) => self.show_popup(text),
            WardrobeRequest::ChooseCostume => {
                self.tell(BREAKING_HINT_TEXT.to_owned());
                // The costumes lie in the special inventory, the pets in the bag.
                if !self.is_inventory_shown() && self.shown_special_inventory_page().is_none() {
                    self.toggle_inventory();
                    self.toggle_special_inventory();
                }
            }
        }
    }

    /// Asks the server for something of the wardrobe; it answers with command lines.
    fn ask_wardrobe(&mut self, wish: WardrobeWish) {
        let offered_places = self.offered_places();
        if let WardrobeWish::Break { cell, .. } = wish
            && offered_places.contains(&ItemPlace { window: INVENTORY as u8, cell })
        {
            return self.tell(OFFERED_ITEM_TEXT.to_owned());
        }
        if !self.wardrobe.as_ref().is_some_and(|wardrobe| wardrobe.wardrobe().is_known()) {
            return self.show_popup(UNKNOWN_WARDROBE_TEXT);
        }
        if let Some(line) = wish.line() {
            self.say(line);
        }
    }

    /// Whether the pointer is the pincers: the next costume clicked is to be broken.
    fn is_breaking_costumes(&self) -> bool {
        self.wardrobe.as_ref().is_some_and(WardrobeScreen::is_breaking)
    }

    /// Puts the pincers away. Returns whether they were out. An open question is answered first.
    fn stop_breaking_costumes(&mut self) -> bool {
        if self.wardrobe_question.as_ref().is_some_and(|question| question.asked_costume().is_some()) {
            return false;
        }
        let was_breaking = self.is_breaking_costumes();
        if let Some(wardrobe) = &mut self.wardrobe {
            wardrobe.set_breaking(&mut self.interface, false);
        }
        was_breaking
    }

    /// The item in `cell` of the inventory window was clicked with the pincers: the player is asked whether it is to be
    /// broken, or told why it is not.
    fn ask_to_break(&mut self, cell: u16) {
        let Some(item) = self.questioned_item(cell) else { return };
        let (traits, race) = (self.scene.costume_traits(item.vnum), self.scene.wardrobe_wearer().race);
        let Some(wardrobe) = self.wardrobe.as_ref().map(WardrobeScreen::wardrobe) else { return };
        if let Some(reason) = wardrobe.reason_not_to_break(item.vnum, traits.as_ref(), is_worn_cell(cell), race) {
            return self.show_popup(reason);
        }
        let name = self.scene.item_name(item.vnum);
        if let Some(question) = &mut self.wardrobe_question {
            question.ask(&mut self.interface, item, &name);
        }
    }

    /// Keeps the wardrobe up to date: an item picked up with the pincers, or in the wardrobe, is chosen, not carried.
    fn update_wardrobe(&mut self) {
        let wearer = self.scene.wardrobe_wearer();
        if let Some(request) = self.wardrobe.as_mut().and_then(|wardrobe| wardrobe.update(&mut self.interface, wearer)) {
            self.act_on_wardrobe(request);
        }
        if !self.is_breaking_costumes() {
            return;
        }
        if let Some(from) = self.interface.desktop.carried_item().map(|carried| carried.from) {
            self.interface.desktop.let_go_of_carried_item();
            if let Some(place) = self.inventory_place_at(from) {
                self.ask_to_break(place.cell);
            }
        }
    }

    /// The character leaves: the server tells what is in the wardrobe anew.
    fn wardrobe_is_over(&mut self) {
        if let Some(wardrobe) = &mut self.wardrobe {
            wardrobe.withdraw(&mut self.interface);
        }
        if let Some(question) = &mut self.wardrobe_question {
            question.withdraw(&mut self.interface);
        }
    }

    /// Whether the interface draws the pointer itself; the window hides its own one meanwhile.
    pub fn draws_pointer(&self) -> bool {
        self.screen == Screen::Playing && self.interface.desktop.draws_pointer()
    }

    /// The wardrobe in one line, for runs without a window.
    pub fn wardrobe_summary(&self) -> String {
        let wardrobe = self.wardrobe.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), |wardrobe| wardrobe.summary(&self.interface));
        let question = self.wardrobe_question.as_ref().and_then(WardrobeQuestion::message).map_or_else(String::new, |message| format!(" · soru: {}", message.replace('\n', " / ")));
        format!("{wardrobe}{question}")
    }

    /// Asks the selected player for a trade (`TargetBoard.OnExchange`). The windows of both open when the server says so.
    fn ask_target_for_trade(&mut self) {
        let Some(partner) = self.scene.state.target().and_then(|target| self.scene.visible_player(target.vid)) else { return };
        let (vid, position) = (partner.vid, partner.position);
        // The server does not answer a player who asks from too far away.
        if self.scene.player_position().is_some_and(|own_position| is_within_reach(own_position, position)) {
            self.send(NetworkCommand::Trade(TradeRequest::Start { vid }));
        } else {
            self.tell(PARTNER_TOO_FAR_TEXT.to_owned());
        }
    }

    /// The server said something about a trade with another player.
    fn trade_noticed(&mut self, notice: &TradeNotice) {
        match notice {
            TradeNotice::Opened { partner_vid } => {
                let title = self.scene.visible_player(*partner_vid).map_or_else(|| "Ticaret".to_owned(), |partner| format!("{} ({}) ile ticaret", partner.name, partner.level));
                let Some(trade) = &mut self.trade else {
                    // Nobody could end a trade that is not shown.
                    self.send(NetworkCommand::Trade(TradeRequest::Cancel));
                    return;
                };
                trade.begin(&mut self.interface, Trade::with(*partner_vid), title);
                // The bag is where the player takes from what is laid down.
                if let Some(inventory) = self.inventory.as_ref().filter(|inventory| !inventory.is_shown(&self.interface)) {
                    inventory.toggle(&mut self.interface);
                }
            }
            TradeNotice::Closed => return self.trade_is_over(),
            TradeNotice::PartnerIsBusy => return self.show_popup(PARTNER_IS_BUSY_TEXT),
            TradeNotice::TooLittle(currency) => return self.tell_too_little(*currency),
            TradeNotice::ItemLaid { .. } | TradeNotice::ItemTakenBack { .. } | TradeNotice::MoneyLaid { .. } | TradeNotice::AcceptanceChanged { .. } => {
                if let Some(trade) = &mut self.trade {
                    trade.change(&mut self.interface, |trade| trade.apply(notice, |vnum| self.scene.item_height(vnum)));
                }
            }
        }
        self.show_offered_items();
    }

    /// Puts the trade away without telling the server.
    fn trade_is_over(&mut self) {
        if let Some(question) = &mut self.trade_money_question {
            question.withdraw(&mut self.interface);
        }
        if let Some(trade) = &mut self.trade {
            trade.withdraw(&mut self.interface);
        }
        self.show_offered_items();
    }

    /// The items of the character that lie on the table of a trade.
    fn offered_places(&self) -> HashSet<ItemPlace> {
        self.trade.as_ref().and_then(TradeScreen::trade).map(|trade| trade.offered_places().collect()).unwrap_or_default()
    }

    /// Dims what lies on the table in the windows it still lies in (the window of the dragon stones is told with
    /// [`Self::update_dragon_souls`]) and has the table's items shown anew.
    fn show_offered_items(&mut self) {
        let cells: HashSet<u16> = self.offered_places().into_iter().filter(|place| u32::from(place.window) == INVENTORY).map(|place| place.cell).collect();
        if let Some(inventory) = &mut self.inventory {
            inventory.set_offered_cells(&mut self.interface, &cells);
        }
        if let Some(special_inventory) = &mut self.special_inventory {
            special_inventory.set_offered_cells(&mut self.interface, &cells);
        }
        self.shown_items_revision = None;
    }

    /// Hands something the user did to the trade and its question. Returns whether it was about them.
    fn handle_trade_event(&mut self, event: &InterfaceEvent) -> bool {
        if let Some((currency, amount)) = self.trade_money_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, event)) {
            self.send(NetworkCommand::Trade(TradeRequest::LayMoney { currency, amount }));
            return true;
        }
        let (item_windows, dragon_soul) = (ItemWindows::of_screens(self.inventory.as_ref(), self.special_inventory.as_ref()), self.dragon_soul.as_ref());
        let place_at = |host: &InterfaceHost, address: CellAddress| owned_place_at(&item_windows, dragon_soul, host, address);
        let action = self.trade.as_mut().and_then(|trade| trade.handle_event(&mut self.interface, event, place_at));
        if let Some(action) = action {
            self.act_on_trade(action);
        }
        action.is_some()
    }

    /// Does what the user asked for in the trade window. The table changes when the server says so.
    fn act_on_trade(&mut self, action: TradeAction) {
        let request = match action {
            TradeAction::Leave => {
                self.trade_is_over();
                Ok(TradeRequest::Cancel)
            }
            TradeAction::Accept => Ok(TradeRequest::Accept),
            TradeAction::AskForMoney(currency) => return self.ask_for_trade_money(currency),
            TradeAction::TakeItemBack { cell } => match self.trade.as_ref().and_then(|screen| screen.trade()?.check_taking_back(cell)) {
                Some(checked) => checked.map(|cell| TradeRequest::TakeItemBack { cell }),
                None => return,
            },
            TradeAction::LayItem { place, cell, is_part_of_stack } => {
                let (Some(trade), Some(vnum)) = (self.trade.as_ref().and_then(TradeScreen::trade), self.scene.state.owned_item(place).map(|owned| owned.vnum)) else { return };
                let item = OfferedItem { place, height: self.scene.item_height(vnum), is_worn: !is_carried(place), may_be_given: self.scene.may_be_given(vnum), is_part_of_stack };
                trade.check_item(item, cell).map(|()| TradeRequest::LayItem { place, cell })
            }
        };
        match request {
            Ok(request) => self.send(NetworkCommand::Trade(request)),
            Err(refusal) => self.tell_laying_refusal(refusal),
        }
    }

    fn ask_for_trade_money(&mut self, currency: Currency) {
        let Some(trade) = self.trade.as_ref().and_then(TradeScreen::trade) else { return };
        if let Err(refusal) = trade.check_money(currency) {
            return self.tell_laying_refusal(refusal);
        }
        let status = &self.scene.state.status;
        let purse = match currency {
            Currency::Gold => status.gold,
            Currency::Cheque => status.cheque,
            Currency::Gem => status.gem,
        };
        let limit = u32::try_from(purse.max(0)).unwrap_or(u32::MAX);
        if limit == 0 {
            self.tell_too_little(currency);
        } else if let Some(question) = &mut self.trade_money_question {
            question.ask(&mut self.interface, currency, limit);
        }
    }

    /// Says something to the player in the chat, as the client's own words.
    fn tell(&mut self, text: String) {
        let now = self.scene.now();
        self.scene.state.add_notice(text, now);
    }

    fn tell_laying_refusal(&mut self, refusal: LayingRefusal) {
        let text = refusal.text(self.interface.texts()).to_owned();
        self.tell(text);
    }

    fn tell_too_little(&mut self, currency: Currency) {
        let message = too_little_text(currency, self.interface.texts()).to_owned();
        self.show_popup(&message);
    }

    /// Keeps the trade up to date: what is picked up from its table is not carried. An own item goes back to the bag.
    fn update_trade(&mut self) {
        let Some(from) = self.interface.desktop.carried_item().map(|carried| carried.from) else { return };
        let Some(action) = self.trade.as_ref().and_then(|trade| trade.picked_from_table(&self.interface, from)) else { return };
        self.interface.desktop.let_go_of_carried_item();
        if let Some(action) = action {
            self.act_on_trade(action);
        }
    }

    /// The trade in one line, for runs without a window.
    pub fn trade_summary(&self) -> String {
        let question = self.trade_money_question.as_ref().and_then(TradeMoneyQuestion::asked_currency).map_or_else(String::new, |currency| format!(" · soru: ne kadar {}", currency_name(currency, self.interface.texts())));
        format!("{}{question}", self.trade.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), |trade| trade.summary(&self.interface)))
    }

    /// Does what the target board offers about parties for the selected player.
    fn act_on_party_choice(&mut self, choice: PartyChoice) {
        let request = match choice {
            PartyChoice::Invite => self.scene.state.target().map(|target| PartyRequest::Invite { vid: target.vid }),
            PartyChoice::Leave => self.scene.state.party().leaving_request(),
            PartyChoice::Expel { player_id } => Some(PartyRequest::Remove { player_id }),
            PartyChoice::AskToJoin => {
                if let Some(target) = self.scene.state.target() {
                    self.say(wish_to_join_line(target.vid));
                }
                None
            }
        };
        if let Some(request) = request {
            self.send(NetworkCommand::Party(request));
        }
    }

    /// Asks the player something about the player `vid` and a party. Somebody the character does not see has no name to ask
    /// about: as in the old client nothing is asked then, and the server forgets it.
    fn ask_about_party(&mut self, vid: u32, asked: AskedAboutParty) {
        let Some(name) = self.scene.visible_player(vid).map(|player| player.name.clone()) else { return };
        let now = self.scene.now();
        if let Some(replaced) = self.party_question.as_mut().and_then(|question| question.ask(&mut self.interface, asked, &name, now)) {
            self.answer_about_party(replaced);
        }
    }

    /// Tells the server what the player answered. An invitation is accepted only near the one who sent it
    /// (`AnswerPartyInvite`); the old client refuses it silently otherwise, here the player is told why.
    fn answer_about_party(&mut self, answer: PartyAnswer) {
        match answer.asked {
            AskedAboutParty::WishToJoin { vid } => self.say(wish_answer_line(vid, answer.is_accepted)),
            AskedAboutParty::Invitation { leader_vid } => {
                let inviter = self.scene.visible_player(leader_vid).map(|player| player.position);
                let is_near = self.scene.player_position().zip(inviter).is_some_and(|(own_position, inviter)| is_inviter_near(own_position, inviter));
                if answer.is_accepted && !is_near {
                    self.tell(INVITER_TOO_FAR_TEXT.to_owned());
                }
                self.send(NetworkCommand::Party(PartyRequest::AnswerInvitation { leader_vid, is_accepted: answer.is_accepted && is_near }));
            }
        }
    }

    /// The server said with a command line that somebody wants to join, or that the character may not.
    fn party_command_came(&mut self, command: PartyCommand) {
        match command {
            PartyCommand::WishToJoin { vid } => self.ask_about_party(vid, AskedAboutParty::WishToJoin { vid }),
            PartyCommand::WishDenied => self.show_popup(REQUEST_DENIED_KEY),
        }
    }

    /// Shows the party as it is now, and takes a question back that nobody waits for any more.
    fn update_party(&mut self) {
        let now = self.scene.now();
        if let Some(question) = &mut self.party_question {
            question.update(&mut self.interface, now);
        }
        if let Some(party) = &mut self.party {
            let leadership = self.scene.state.skill_rank(LEADERSHIP_SKILL_VNUM).level;
            party.show_party(&mut self.interface, self.scene.state.party(), leadership);
        }
    }

    fn withdraw_party_question(&mut self) {
        if let Some(question) = &mut self.party_question {
            question.withdraw(&mut self.interface);
        }
    }

    /// The party in one line, for runs without a window.
    pub fn party_summary(&self) -> String {
        let question = self.party_question.as_ref().and_then(PartyQuestion::message).map_or_else(String::new, |message| format!(" · soru: {message}"));
        format!("{}{question}", self.party.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), PartyScreen::summary))
    }

    /// Shows the window of the dragon stones when it is hidden, hides it when it is shown (its key, and its button in the
    /// inventory window).
    pub fn toggle_dragon_soul(&mut self) {
        if let Some(dragon_soul) = &self.dragon_soul {
            dragon_soul.toggle(&mut self.interface);
        }
    }

    fn is_refining_dragon_souls(&self) -> bool {
        self.dragon_soul_refine.as_ref().is_some_and(|refine| refine.is_shown(&self.interface))
    }

    /// Hands something the user did to the two alchemy windows and their questions. Returns whether they took an item of
    /// the inventory window for themselves, which that window then leaves alone.
    fn handle_alchemy_event(&mut self, event: &InterfaceEvent) -> bool {
        let is_refining = self.is_refining_dragon_souls();
        // An item for the refining window: carried onto one of its cells, or clicked in the inventory while it is open.
        let place_of = |address: CellAddress| self.dragon_soul.as_ref().and_then(|dragon_soul| dragon_soul.place_at(&self.interface, address)).or_else(|| self.inventory_place_at(address));
        let refined_place = match event {
            InterfaceEvent::ItemMoved { from, to, .. } if self.dragon_soul_refine.as_ref().is_some_and(|refine| refine.is_cell_of_window(*to)) => place_of(*from),
            InterfaceEvent::ItemUsed(address) if is_refining => self.inventory_place_at(*address),
            _ => None,
        }
        .filter(|place| is_carried(*place));
        if let Some(place) = refined_place {
            self.put_into_refinement(place);
            return true;
        }
        let own_request = self.dragon_soul.as_mut().and_then(|dragon_soul| dragon_soul.handle_own_event(&mut self.interface, event, &self.alchemy_items));
        let request = own_request.or_else(|| self.dragon_soul.as_ref()?.request_of(&self.interface, event, &self.alchemy_items, |address| self.inventory_place_at(address), is_refining));
        if let Some(request) = request {
            self.act_on_dragon_soul(request);
        }
        if let Some(request) = self.dragon_soul_refine.as_mut().and_then(|refine| refine.handle_event(&mut self.interface, event)) {
            self.act_on_refinement(request);
        }
        if let Some(agreed) = self.dragon_soul_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, event)) {
            self.act_on_dragon_soul(DragonSoulRequest::MoveItem { from: agreed.from, to: agreed.to });
        }
        if let Some(action) = self.dragon_soul_drop_question.as_mut().and_then(|question| question.handle_event(&mut self.interface, event)) {
            self.act_on_items_of(DRAGON_SOUL_INVENTORY, action);
        }
        false
    }

    /// The place in the inventory window that lies at `address` of one of the windows that show it.
    fn inventory_place_at(&self, address: CellAddress) -> Option<ItemPlace> {
        self.item_windows().cell_at(&self.interface, address).map(|cell| ItemPlace { window: INVENTORY as u8, cell })
    }

    /// Does what the user asked for in the window of the dragon stones. The stones change nothing here: the server
    /// answers with their new places.
    fn act_on_dragon_soul(&mut self, request: DragonSoulRequest) {
        match request {
            // The count is of no use for a stone: the old client sends zero.
            DragonSoulRequest::MoveItem { from, to } => self.send_about_items(NetworkCommand::MoveItem { from, to, count: 0 }),
            DragonSoulRequest::UseItemOnItem { from, to } => self.send_about_items(NetworkCommand::UseItemOnItem { place: from, target: to }),
            DragonSoulRequest::AskToWear { from, to } => self.ask_about_stone(StoneQuestionKind::Wear, from, to),
            DragonSoulRequest::AskToTakeOff { from, to } => self.ask_about_stone(StoneQuestionKind::TakeOff, from, to),
            DragonSoulRequest::AskToDrop { cell } => {
                let Some(item) = self.questioned_item_of(DRAGON_SOUL_INVENTORY, cell) else { return };
                let item_name = self.scene.item_name(item.vnum);
                if let Some(question) = &mut self.dragon_soul_drop_question {
                    question.ask(&mut self.interface, item, None, &item_name);
                }
            }
            DragonSoulRequest::RefuseWornDrop => self.show_popup(WORN_ITEM_DROP_REFUSAL_KEY),
            DragonSoulRequest::Refine { place } => self.put_into_refinement(place),
            DragonSoulRequest::Tell { text_key } => self.show_popup(text_key),
            DragonSoulRequest::ActivateDeck { .. } | DragonSoulRequest::DeactivateDeck => {
                if let Some(chat_line) = request.chat_line() {
                    self.say(chat_line);
                }
            }
        }
    }

    /// Puts the open deck of dragon stones to work, or lets the working one rest (what the window's button does).
    pub fn toggle_dragon_soul_deck(&mut self) {
        if let Some(request) = self.dragon_soul.as_ref().and_then(|dragon_soul| dragon_soul.toggle_activation(&self.alchemy_items)) {
            self.act_on_dragon_soul(request);
        }
    }

    fn ask_about_stone(&mut self, kind: StoneQuestionKind, from: ItemPlace, to: ItemPlace) {
        let Some(vnum) = self.scene.state.owned_item(from).map(|owned| owned.vnum) else { return };
        if let Some(question) = &mut self.dragon_soul_question {
            question.ask(&mut self.interface, kind, StoneMove { vnum, from, to });
        }
    }

    fn put_into_refinement(&mut self, place: ItemPlace) {
        if self.offered_places().contains(&place) {
            return self.tell(OFFERED_ITEM_TEXT.to_owned());
        }
        let refusal = self.dragon_soul_refine.as_mut().and_then(|refine| refine.put_item(&mut self.interface, place));
        if let Some(refusal) = refusal {
            self.act_on_refinement(refusal);
        }
    }

    fn act_on_refinement(&mut self, request: RefineRequest) {
        match request {
            RefineRequest::Refine { refinement, cells } => self.send(NetworkCommand::RefineDragonSoul { refinement, cells }),
            RefineRequest::Close => self.send(NetworkCommand::CloseDragonSoulRefinement),
            RefineRequest::Tell { text_key } => self.show_popup(text_key),
            RefineRequest::Say { text_key } => {
                let text = self.interface.texts().get(text_key).unwrap_or(text_key).to_owned();
                let now = self.scene.now();
                self.scene.state.add_notice(text, now);
            }
        }
    }

    /// The server said something about refining: the alchemist opened the window, or this came out.
    fn dragon_soul_was_refined(&mut self, answer: DragonSoulRefineAnswer) {
        // The packets before this one brought what came out; the windows have to know it to show it.
        self.show_owned_items();
        if let Some(refine) = &mut self.dragon_soul_refine {
            refine.handle_answer(&mut self.interface, answer);
        }
        if let (DragonSoulRefineAnswer::Opened, Some(dragon_soul)) = (answer, &self.dragon_soul) {
            dragon_soul.show(&mut self.interface);
        }
    }

    /// Tells the window of the dragon stones which deck is at work and which stones are being refined, and lets the
    /// automatic refining go on.
    fn update_dragon_souls(&mut self) {
        let active_deck = self.scene.state.active_stone_deck();
        let mut held_back_places = self.offered_places();
        let open_box = self.dragon_soul.as_ref().filter(|dragon_soul| dragon_soul.is_shown(&self.interface)).map(|dragon_soul| {
            let (grade, places) = dragon_soul.open_box();
            (grade, places.collect())
        });
        let now = self.scene.now();
        if let Some(request) = self.dragon_soul_refine.as_mut().and_then(|refine| refine.advance_automatic(&mut self.interface, now, open_box)) {
            self.act_on_refinement(request);
        }
        held_back_places.extend(self.dragon_soul_refine.as_ref().map(DragonSoulRefineScreen::held_places).unwrap_or_default());
        if let Some(dragon_soul) = &mut self.dragon_soul {
            dragon_soul.set_active_deck(&mut self.interface, active_deck);
            dragon_soul.set_held_back_places(&mut self.interface, held_back_places);
        }
    }

    /// The two alchemy windows in one line, for runs without a window.
    pub fn dragon_soul_summary(&self) -> String {
        let stones = self.dragon_soul.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), |dragon_soul| dragon_soul.summary(&self.interface));
        let refining = self.dragon_soul_refine.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), |refine| refine.summary(&self.interface));
        format!("{stones} · arındırma {refining}")
    }

    /// Nobody is selected any more, and nobody attacked. (In the old client an automatic attack outlives that; here
    /// letting go of the target lets go of the fight.)
    fn clear_target(&mut self) {
        self.mouse_controls.stop_automatic_attack();
        self.scene.clear_target();
    }

    /// Gives a mouse button another action, for this run and the next ones.
    fn choose_mouse_action(&mut self, choice: MouseActionChoice) {
        self.mouse_controls.actions.choose(choice.button, choice.action);
        if let Some(mouse_buttons) = &mut self.mouse_buttons {
            mouse_buttons.set_actions(&mut self.interface, self.mouse_controls.actions);
        }
        self.remember_settings();
    }

    /// What the mouse buttons do, in one line, for runs without a window.
    pub fn mouse_summary(&self) -> String {
        let screen = self.mouse_buttons.as_ref().map_or_else(|| "ekran okunamadı".to_string(), MouseButtonsScreen::summary);
        format!("{screen} · imleç {}", if self.camera_anchor().is_some() { "kamerada tutuluyor" } else { "serbest" })
    }

    /// The windows that show the character's items, as far as the theme could be read for them.
    fn item_windows(&self) -> ItemWindows<'_> {
        ItemWindows::of_screens(self.inventory.as_ref(), self.special_inventory.as_ref())
    }

    /// What a slot of the quick slot bar is to point at when the thing at `from` of another screen is put down on
    /// it: an item of the carried cells of the inventory, a skill of the character window the character can use
    /// (`canAddQuickSlot`), or an emotion of the character window. `None` for anything else.
    fn quick_slot_content_at(&self, from: CellAddress) -> Option<QuickSlotContent> {
        let carried_item = || self.inventory.as_ref()?.cell_at(&self.interface, from).and_then(|cell| u8::try_from(cell).ok()).map(|cell| QuickSlotContent::Item { cell });
        let skill = || self.character.as_ref()?.skill_at(&self.interface, from).and_then(|vnum| self.scene.slot_of_skill(vnum)).map(|skill_slot| QuickSlotContent::Skill { skill_slot });
        let emotion = || self.character.as_ref()?.emotion_at(&self.interface, from).map(|index| QuickSlotContent::Emotion { index });
        carried_item().or_else(skill).or_else(emotion)
    }

    /// Does what the user asked for on the task bar. The quick slots change nothing here: the server is asked
    /// and answers with the slots as they are then.
    pub fn act_on_task_bar(&mut self, request: TaskBarRequest) {
        match request {
            TaskBarRequest::UseQuickSlot { position } => self.use_quick_slot(position),
            TaskBarRequest::FillQuickSlot { position, from } => {
                if let Some(content) = self.quick_slot_content_at(from) {
                    self.send(NetworkCommand::SetQuickSlot { position, content });
                }
            }
            TaskBarRequest::SwapQuickSlots { first, second } => self.send(NetworkCommand::SwapQuickSlots { first, second }),
            TaskBarRequest::ClearQuickSlot { position } => self.send(NetworkCommand::ClearQuickSlot { position }),
            TaskBarRequest::ToggleCharacter => self.toggle_character(),
            TaskBarRequest::ToggleInventory => self.toggle_inventory(),
        }
    }

    /// Uses what the slot at `position` of the quick slot bar points at (`RequestUseLocalQuickSlot`): the item
    /// as a secondary click in the inventory does, the skill as one on the skill page does, the emotion as one on
    /// the emotion page does.
    pub fn use_quick_slot(&mut self, position: u8) {
        match self.scene.state.quick_slots().content(position) {
            Some(QuickSlotContent::Item { cell }) => self.act_on_inventory(InventoryAction::UseItem { cell: u16::from(cell) }),
            Some(QuickSlotContent::Skill { skill_slot }) => {
                if let Some(vnum) = self.scene.skill_in_slot(skill_slot) {
                    self.act_on_character(CharacterRequest::UseSkill(vnum));
                }
            }
            Some(QuickSlotContent::Emotion { index }) => self.act_on_character(CharacterRequest::ShowEmotion(index)),
            None => {}
        }
    }

    /// Uses the slot `slot_of_page` (0 to 7) of the quick slot bar's open page (what the slot's key does).
    pub fn use_quick_slot_of_page(&mut self, slot_of_page: usize) {
        if let Some(position) = self.task_bar.as_ref().and_then(|task_bar| task_bar.position_of_slot(slot_of_page)) {
            self.use_quick_slot(position);
        }
    }

    /// Opens the page `page` (0 to 3) of the quick slot bar.
    pub fn select_quick_slot_page(&mut self, page: usize) {
        if let Some(task_bar) = &mut self.task_bar {
            task_bar.select_page(&mut self.interface, page);
        }
    }

    /// Asks the server to let the slot `slot_of_page` of the quick slot bar's open page point at `content`
    /// (scripted runs; the player carries the item or the skill onto the slot).
    pub fn set_quick_slot_of_page(&mut self, slot_of_page: usize, content: QuickSlotContent) {
        if let Some(position) = self.task_bar.as_ref().and_then(|task_bar| task_bar.position_of_slot(slot_of_page)) {
            self.send(NetworkCommand::SetQuickSlot { position, content });
        }
    }

    /// The quick slot bar in one line (scripted runs print it): the open page and what each of its slots points
    /// at, by the slot's number on the page.
    pub fn quick_slot_summary(&self) -> String {
        let Some(task_bar) = &self.task_bar else { return "görev çubuğu açılamadı".to_owned() };
        let slots: Vec<String> = (0..QUICK_SLOTS_PER_PAGE)
            .filter_map(|slot_of_page| {
                let described = match self.scene.state.quick_slots().content(task_bar.position_of_slot(slot_of_page)?)? {
                    QuickSlotContent::Item { cell } => format!("eşya hücre {cell}"),
                    QuickSlotContent::Skill { skill_slot } => format!("beceri {} (slot {skill_slot})", self.scene.skill_in_slot(skill_slot).map_or_else(|| "?".to_owned(), |vnum| vnum.to_string())),
                    QuickSlotContent::Emotion { index } => format!("duygu {index}"),
                };
                Some(format!("{}: {described}", slot_of_page + 1))
            })
            .collect();
        format!("sayfa {} · {}", task_bar.page() + 1, if slots.is_empty() { "boş".to_owned() } else { slots.join(" · ") })
    }

    /// Tells the task bar what its quick slots and its gauges show right now.
    /// Writes the lines under the mini map: where the character stands and how many frames a second are drawn.
    fn show_mini_map_texts(&mut self) {
        let Some(mini_map) = &mut self.mini_map else { return };
        // The name of the channel is not known to the client yet.
        let position_text = self.scene.mini_map_position_text("");
        let frame_rate_text = self.frame_rate_counter.frames_per_second().map_or_else(String::new, |frames_per_second| format!("FPS: {frames_per_second:.0}"));
        mini_map.set_texts(&mut self.interface, position_text, frame_rate_text);
    }

    /// Draws the map into the part of the mini map that asks for it: what it shows changes with every step of
    /// the character, so it is put together anew for every frame. Nothing is drawn while the map is put away.
    fn draw_mini_map(&mut self, context: &GpuContext, surface: InterfaceSurface) {
        let Some(mini_map) = &self.mini_map else { return };
        // How large the theme made the map's part is known only after a layout (the frame's own comes later and
        // finds this one done).
        self.scene.lay_out_interface(context, &mut self.interface, surface);
        let pieces = match mini_map.map_window_size(&self.interface, surface) {
            Some(window_size) => self.scene.mini_map_pieces(context, mini_map.scale(), window_size),
            None => Vec::new(),
        };
        self.interface.set_embedded_content(MAP_CONTENT_NAME, pieces);
    }

    /// Draws the chosen character into the part of the character selection that asks for it.
    fn draw_character_preview(&mut self, context: &GpuContext, surface: InterfaceSurface) {
        if self.screen != Screen::CharacterSelection {
            return;
        }
        // How large the theme made the part is known only after a layout.
        self.scene.lay_out_interface(context, &mut self.menu.host, surface);
        let pieces = self.menu.preview_size(surface).map_or_else(Vec::new, |part_size| self.scene.stage_pieces(context, part_size, surface.scale));
        self.menu.show_preview(pieces);
    }

    /// Draws the area map into the part that asks for it and names what the pointer rests on there. The window
    /// is as large as the map's picture, so the picture's size is told before the layout; a map without a
    /// picture puts the window away.
    fn draw_area_map(&mut self, context: &GpuContext, surface: InterfaceSurface) {
        let Some(area_map) = &mut self.area_map else { return };
        area_map.set_picture_size(&mut self.interface, self.scene.area_map_picture_size(context));
        if !area_map.is_shown(&self.interface) {
            self.interface.set_embedded_content(AREA_MAP_CONTENT_NAME, Vec::new());
            return;
        }
        self.scene.lay_out_interface(context, &mut self.interface, surface);
        let pointed_place_text = area_map.pointer_on_picture(&self.interface).map_or_else(String::new, |pointer| self.scene.area_map_pointed_text(context, pointer));
        area_map.set_pointed_place_text(&mut self.interface, pointed_place_text);
        let pieces = self.scene.area_map_pieces(context);
        self.interface.set_embedded_content(AREA_MAP_CONTENT_NAME, pieces);
    }

    /// What the area map shows, in words (for runs without a window).
    pub fn area_map_summary(&self) -> String {
        let Some(area_map) = &self.area_map else { return "büyük harita açılamadı".to_owned() };
        if !area_map.has_picture() {
            return "bu haritanın resmi yok".to_owned();
        }
        let pointed = if area_map.pointed_place_text().is_empty() { String::new() } else { format!(" · imleç: {}", area_map.pointed_place_text()) };
        format!("{} · {} işaretli yer · {} parça çizildi{pointed}", if area_map.is_shown(&self.interface) { "açık" } else { "kapalı" }, self.scene.area_mark_count(), self.interface.embedded_content(AREA_MAP_CONTENT_NAME).len())
    }

    /// What the mini map shows, in words (for runs without a window).
    pub fn mini_map_summary(&self) -> String {
        let Some(mini_map) = &self.mini_map else { return "mini harita açılamadı".to_owned() };
        let pieces = self.interface.embedded_content(MAP_CONTENT_NAME);
        let (block_picture_count, mark_count) = (pieces.iter().filter(|piece| piece.rectangle.width() > MINI_MAP_LARGEST_MARK_SIDE).count(), pieces.iter().filter(|piece| piece.rectangle.width() <= MINI_MAP_LARGEST_MARK_SIDE).count());
        format!("{} · ölçek {} · {block_picture_count} blok resmi · {mark_count} işaret · {}", if mini_map.is_open() { "açık" } else { "kapalı" }, mini_map.scale(), self.scene.mini_map_position_text(""))
    }

    fn show_target_board(&mut self) {
        let shown = self.scene.shown_target(self.interface.texts());
        if let Some(target_board) = &mut self.target_board {
            target_board.set_target(&mut self.interface, shown);
        }
    }

    /// What the target board shows, in words (for runs without a window).
    pub fn target_board_summary(&self) -> String {
        let Some(target_board) = &self.target_board else { return "hedef tahtası açılamadı".to_owned() };
        match target_board.shown() {
            Some(shown) => format!("{}{}{}{}{}", shown.title, if shown.can_allow_emotion { " · fısıltı, ticaret ve duygu izni düğmeleri" } else { "" }, shown.party_choice.map_or_else(String::new, |choice| format!(" · grup düğmesi: {choice:?}")), shown.health.map_or_else(|| " · can bilinmiyor".to_owned(), |health| format!(" · can %{} ({} / {})", health.percent, health.hit_points, health.maximum_hit_points)), if shown.elements.is_empty() { String::new() } else { format!(" · element: {}", shown.elements.iter().map(|element| element.display_name()).collect::<Vec<_>>().join(", ")) }),
            None => "kimse seçili değil".to_owned(),
        }
    }

    /// Tells the quick slot bar and the open character window what they show, when it is time to or when a window
    /// was opened or turned to another page since.
    fn show_sheets(&mut self) {
        let windows = SheetWindows { quick_slot_page: self.task_bar.as_ref().map(TaskBarScreen::page), is_character_shown: self.is_character_shown() };
        let now = self.scene.now();
        if self.shown_sheets.is_some_and(|(shown_at, shown_windows)| shown_windows == windows && now - shown_at < SECONDS_PER_SHEET_REFRESH) {
            return;
        }
        self.shown_sheets = Some((now, windows));
        self.show_task_bar();
        // A closed window has nobody to tell; it is told in the frame it opens in.
        if let Some(character) = self.character.as_mut().filter(|_| windows.is_character_shown) {
            let sheet = self.scene.character_sheet(self.interface.texts());
            character.set_sheet(&mut self.interface, sheet);
        }
    }

    fn show_task_bar(&mut self) {
        let Some(task_bar) = &mut self.task_bar else { return };
        // The time of this machine, as for the inventory's tooltips.
        let now_seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since_epoch| since_epoch.as_secs() as i64);
        let sheet = self.scene.quick_slot_sheet(task_bar.page(), self.interface.texts(), now_seconds);
        task_bar.set_sheet(&mut self.interface, sheet);
        let status = &self.scene.state.status;
        task_bar.set_gauges(&mut self.interface, TaskBarGauges::of_points(status.hit_points, status.maximum_hit_points, status.spell_points, status.maximum_spell_points).with_experience(status.experience, status.next_experience));
    }

    /// A quest said something (`GC_SCRIPT`): a page with a window opens the quest window, replacing the page that
    /// was open; a page the client cannot read is dropped, as the old client drops it.
    fn show_quest_talk(&mut self, script: &QuestScript) {
        let page = match self.scene.read_quest_talk(script) {
            Ok(page) => page,
            Err(error) => {
                eprintln!("görev: sayfa okunamadı ({error})");
                self.quest_talk_statistics.pages_refused += 1;
                return;
            }
        };
        if !page.opens_window() {
            self.quest_talk_statistics.pages_without_window += 1;
            return;
        }
        self.quest_talk_statistics.pages_shown += 1;
        self.quest_talk_statistics.last_page = page.summary();
        if let Some(dialog) = &mut self.quest_dialog {
            dialog.show(&mut self.interface, page);
        }
    }

    /// Tells the server what the player answered a page of a quest's talk with.
    fn send_quest_replies(&mut self, replies: Vec<DialogueReply>) {
        self.quest_talk_statistics.answers_given += 1;
        for reply in replies {
            self.send(match reply {
                DialogueReply::ScriptAnswer(answer) => NetworkCommand::AnswerQuest { answer },
                DialogueReply::Text(text) => NetworkCommand::HandQuestText { text },
            });
        }
    }

    /// Answers the open page of a quest's talk as the user would (a click on its button, on an entry of its
    /// choice, or closing the window). Nothing happens while no page is open.
    pub fn answer_quest_talk(&mut self, answer: DialogueAnswer) {
        if let Some(replies) = self.quest_dialog.as_mut().and_then(|dialog| dialog.answer(&mut self.interface, answer)) {
            self.send_quest_replies(replies);
        }
    }

    /// The talks of quests in one line, for runs without a window.
    pub fn quest_talk_summary(&self) -> String {
        let statistics = &self.quest_talk_statistics;
        let open_page = self.quest_dialog.as_ref().and_then(QuestDialogScreen::page).map_or_else(|| "pencere kapalı".to_owned(), |page| format!("pencere açık: {}", page.summary()));
        let last_page = if statistics.last_page.is_empty() { String::new() } else { format!(" · son sayfa: {}", statistics.last_page) };
        format!("{} sayfa gösterildi · {} penceresiz · {} okunamadı · {} yanıt · {open_page}{last_page}", statistics.pages_shown, statistics.pages_without_window, statistics.pages_refused, statistics.answers_given)
    }

    /// Tells the player the text of `text_key` in a popup that an OK button closes.
    fn show_popup(&mut self, text_key: &str) {
        let message = self.interface.texts().get(text_key).unwrap_or(text_key).to_owned();
        if let Some(popup) = &mut self.popup {
            popup.ask(&mut self.interface, message);
        }
    }

    /// The item in `cell` of the inventory window as a question remembers it.
    fn questioned_item(&self, cell: u16) -> Option<QuestionedItem> {
        self.questioned_item_of(INVENTORY, cell)
    }

    /// The item in `cell` of the server's window `window`, the same way.
    fn questioned_item_of(&self, window: u32, cell: u16) -> Option<QuestionedItem> {
        let owned = self.scene.state.owned_item(ItemPlace { window: window as u8, cell })?;
        Some(QuestionedItem { cell, vnum: owned.vnum, count: owned.properties.count })
    }

    /// Asks the player whether the carried item in `cell` of the inventory window is to be thrown onto the
    /// ground, destroyed or kept (what putting an item down on the world does); `count` of its stack when only
    /// a part of it was carried. Nothing is asked of the server before the answer ([`Self::answer_item_drop`],
    /// or a click on one of the question's buttons).
    pub fn ask_to_drop_item(&mut self, cell: u16, count: Option<u16>) {
        let Some(item) = self.questioned_item(cell) else { return };
        let item_name = self.scene.item_name(item.vnum);
        if let Some(question) = &mut self.item_drop_question {
            question.ask(&mut self.interface, item, count, &item_name);
        }
    }

    /// Asks the player whether the item in the cell `from` is to be used on the one in `to`, which changes
    /// that one for good.
    fn ask_to_use_item_on_item(&mut self, from: u16, to: u16, kind: ItemUseQuestionKind) {
        let (Some(used), Some(target)) = (self.questioned_item(from), self.questioned_item(to)) else { return };
        if let Some(question) = &mut self.item_use_question {
            question.ask(&mut self.interface, kind, QuestionedItemPair { used, target });
        }
    }

    /// Answers the open item question as a click on one of its buttons does.
    pub fn answer_item_drop(&mut self, answer: DialogAnswer) {
        let action = self.item_drop_question.as_mut().and_then(|question| question.answer(&mut self.interface, answer));
        if let Some(action) = action {
            self.act_on_inventory(action);
        }
    }

    /// Whether the question about throwing an item away is open.
    pub fn is_item_drop_asked(&self) -> bool {
        self.item_drop_question.as_ref().is_some_and(|question| question.questioned_item().is_some())
    }

    /// Takes the questions about items back whose item is gone or no longer the same (used up, moved, sold
    /// meanwhile): the answer must not hit whatever lies in that cell now.
    fn withdraw_outdated_item_questions(&mut self) {
        let is_outdated = |client: &Self, asked: QuestionedItem| client.questioned_item(asked.cell) != Some(asked);
        if self.item_drop_question.as_ref().and_then(ItemDropQuestion::questioned_item).is_some_and(|asked| is_outdated(self, asked))
            && let Some(question) = &mut self.item_drop_question
        {
            question.withdraw(&mut self.interface);
        }
        let sold_item = self.shop_question.as_ref().and_then(ShopQuestion::asked_deal).and_then(|deal| if let Deal::Sell { item, .. } = deal { Some(item) } else { None });
        if sold_item.is_some_and(|asked| is_outdated(self, asked))
            && let Some(question) = &mut self.shop_question
        {
            question.withdraw(&mut self.interface);
        }
        if self.wardrobe_question.as_ref().and_then(WardrobeQuestion::asked_costume).is_some_and(|asked| is_outdated(self, asked))
            && let Some(question) = &mut self.wardrobe_question
        {
            question.withdraw(&mut self.interface);
        }
        if self.item_split_question.as_ref().and_then(ItemSplitQuestion::asked_item).is_some_and(|asked| is_outdated(self, asked))
            && let Some(question) = &mut self.item_split_question
        {
            question.withdraw(&mut self.interface);
        }
        if self.item_use_question.as_ref().and_then(ItemUseQuestion::questioned_items).is_some_and(|asked| is_outdated(self, asked.used) || is_outdated(self, asked.target))
            && let Some(question) = &mut self.item_use_question
        {
            question.withdraw(&mut self.interface);
        }
    }

    /// The same for the questions about dragon stones, which lie in a window of their own.
    fn withdraw_outdated_stone_questions(&mut self) {
        let is_gone = self.dragon_soul_question.as_ref().and_then(DragonSoulQuestion::asked_move).is_some_and(|asked| self.scene.state.owned_item(asked.from).map(|owned| owned.vnum) != Some(asked.vnum));
        if let Some(question) = self.dragon_soul_question.as_mut().filter(|_| is_gone) {
            question.withdraw(&mut self.interface);
        }
        let is_drop_outdated = self.dragon_soul_drop_question.as_ref().and_then(ItemDropQuestion::questioned_item).is_some_and(|asked| self.questioned_item_of(DRAGON_SOUL_INVENTORY, asked.cell) != Some(asked));
        if let Some(question) = self.dragon_soul_drop_question.as_mut().filter(|_| is_drop_outdated) {
            question.withdraw(&mut self.interface);
        }
    }

    /// Asks the server for what the user did with an item of the inventory window. Nothing changes here: the
    /// server answers with the items' new places.
    pub fn act_on_inventory(&mut self, action: InventoryAction) {
        self.act_on_items_of(INVENTORY, action);
    }

    /// The same for the items of the server's window `window`.
    fn act_on_items_of(&mut self, window: u32, action: InventoryAction) {
        let place = |cell: u16| ItemPlace { window: window as u8, cell };
        self.send_about_items(match action {
            InventoryAction::UseItem { cell } => NetworkCommand::UseItem { place: place(cell) },
            InventoryAction::MoveItem { from, to, count } => NetworkCommand::MoveItem { from: place(from), to: place(to), count },
            InventoryAction::UseItemOnItem { from, to } => NetworkCommand::UseItemOnItem { place: place(from), target: place(to) },
            InventoryAction::DropItem { cell, count } => NetworkCommand::DropItem { place: place(cell), count },
            InventoryAction::DestroyItem { cell } => NetworkCommand::DestroyItem { place: place(cell) },
        });
    }

    /// Asks the server for something that is done with items of the character. Nothing is done with one that lies on the
    /// table of a trade: the server would refuse without a word.
    fn send_about_items(&mut self, command: NetworkCommand) {
        let offered_places = self.offered_places();
        if command.item_places().iter().any(|place| offered_places.contains(place)) {
            self.tell(OFFERED_ITEM_TEXT.to_owned());
        } else {
            self.send(command);
        }
    }

    /// Makes the items that arrived as new ones stand out in the inventory window, until the pointer has been
    /// on them.
    fn mark_new_items(&mut self) {
        let new_item_places = self.scene.state.take_new_item_places();
        let hovered_item = self.interface.desktop.hovered_item_cell();
        if let Some(dragon_soul) = &mut self.dragon_soul {
            for place in new_item_places.iter().filter(|place| u32::from(place.window) == DRAGON_SOUL_INVENTORY) {
                dragon_soul.mark_new_item(&mut self.interface, place.cell);
            }
            dragon_soul.pointer_is_on_item(&mut self.interface, hovered_item);
        }
        // Each window takes the cells that are its own.
        let new_item_cells: Vec<u16> = new_item_places.into_iter().filter(|place| u32::from(place.window) == INVENTORY).map(|place| place.cell).collect();
        if let Some(inventory) = &mut self.inventory {
            for cell in &new_item_cells {
                inventory.mark_new_item(&mut self.interface, *cell);
            }
            inventory.pointer_is_on_item(&mut self.interface, hovered_item);
        }
        if let Some(special_inventory) = &mut self.special_inventory {
            for cell in &new_item_cells {
                special_inventory.mark_new_item(&mut self.interface, *cell);
            }
            special_inventory.pointer_is_on_item(&mut self.interface, hovered_item);
        }
    }

    /// Tells the inventory window the played character's items when they are not the ones it shows.
    fn show_owned_items(&mut self) {
        // The time of this machine; the old client counts from the server's, which the client is not told yet.
        let now_seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since_epoch| since_epoch.as_secs() as i64);
        let revision = (self.scene.state.owned_items_revision(), self.scene.state.status.level, now_seconds / SECONDS_PER_TOOLTIP_REFRESH);
        if self.shown_items_revision == Some(revision) {
            return;
        }
        if self.inventory.is_some() || self.special_inventory.is_some() {
            let mut items = self.scene.inventory_items(self.interface.texts(), now_seconds);
            if self.shop_opened_at.is_some() {
                for item in items.iter_mut().filter(|item| !is_worn_cell(item.cell)) {
                    item.tooltip.splice(0..0, sale_price_lines(self.scene.sale_price(item.vnum, item.count), self.interface.texts()));
                }
            }
            if let Some(inventory) = &mut self.inventory {
                inventory.set_items(&mut self.interface, &items);
            }
            if let Some(special_inventory) = &mut self.special_inventory {
                special_inventory.set_items(&mut self.interface, &items);
            }
        }
        self.alchemy_items = self.scene.alchemy_items(self.interface.texts(), now_seconds);
        if let Some(dragon_soul) = &mut self.dragon_soul {
            dragon_soul.set_items(&mut self.interface, &self.alchemy_items);
        }
        if let Some(refine) = &mut self.dragon_soul_refine {
            refine.set_items(&mut self.interface, &self.alchemy_items);
        }
        if let Some(shop) = &mut self.shop {
            let shop_items = self.scene.shop_items(shop.offers(), self.interface.texts(), now_seconds);
            shop.set_items(&mut self.interface, shop_items);
        }
        if let Some(storages) = &mut self.storages {
            storages.show_items(&mut self.interface, |host, items| self.scene.stored_items(items, host.texts(), now_seconds));
        }
        let looked_into = self.chest.as_ref().and_then(ChestScreen::look).map(|look| self.questioned_item(look.cell).map(|item| (item.vnum, item.count)));
        if let (Some(chest), Some(item)) = (&mut self.chest, looked_into) {
            chest.cell_holds(&mut self.interface, item);
            if let Some(look) = chest.look() {
                let shown = self.scene.chest_items(look, self.interface.texts(), now_seconds);
                chest.set_items(&mut self.interface, shown);
            }
        }
        if let Some(screen) = &mut self.trade
            && let Some(trade) = screen.trade()
        {
            let [own_items, partner_items] = [&trade.own, &trade.partner].map(|offer| self.scene.laid_items(&offer.items, self.interface.texts(), now_seconds));
            screen.set_items(&mut self.interface, own_items, partner_items);
        }
        self.withdraw_outdated_item_questions();
        self.withdraw_outdated_stone_questions();
        self.shown_items_revision = Some(revision);
    }

    /// Says `text` in the normal chat (what typing a chat line and pressing Enter does).
    pub fn say(&mut self, text: String) {
        if let TypedLine::Whisper { name, text } = TypedLine::read(&text) {
            self.whisper_to(&name, text.as_deref());
        } else if !text.trim().is_empty() {
            self.send(NetworkCommand::Say { kind: ChatMode::Normal.chat_kind(), text });
        }
    }

    /// Opens the window for whispering to the player `name` and says `text` in it; without a name the window asks for one.
    pub fn whisper_to(&mut self, name: &str, text: Option<&str>) {
        let now = self.scene.now();
        let Some(whispers) = &mut self.whispers else { return };
        if name.is_empty() {
            whispers.open_unaddressed(&mut self.interface);
        } else if let Some(request) = whispers.whisper_to(&mut self.interface, name, text, now) {
            self.act_on_whisper(request);
        }
    }

    fn act_on_whisper(&mut self, request: WhisperRequest) {
        match request {
            WhisperRequest::Send { name, text } => self.send(NetworkCommand::Whisper { name, text: CodePage::for_language_code(CLIENT_LANGUAGE).encode(&text) }),
            WhisperRequest::Announce { text } => {
                let now = self.scene.now();
                self.scene.state.add_announcement(text, now);
            }
        }
    }

    /// The server said something about a whisper (`GC_WHISPER`).
    fn whisper_came(&mut self, notice: &WhisperNotice) {
        let text = self.scene.read_whisper(notice);
        if let Some(request) = self.whispers.as_mut().and_then(|whispers| whispers.receive(&mut self.interface, notice, &text)) {
            self.act_on_whisper(request);
        }
    }

    /// Tells the whispers whose they are: a character that comes back from a warp keeps its conversations.
    fn begin_whispering(&mut self) {
        if let (Some(whispers), Some(player)) = (&mut self.whispers, self.scene.state.player()) {
            whispers.begin_stay(&mut self.interface, &player.name);
        }
    }

    /// The whispers in one line, for runs without a window.
    pub fn whisper_summary(&self) -> String {
        self.whispers.as_ref().map_or_else(|| "ekran okunamadı".to_owned(), WhisperWindows::summary)
    }

    fn start_login(&mut self, credentials: Credentials) {
        let connected = self.menu.chosen_address().context("seçili kanal yok").and_then(|address| NetworkLink::connect(address, credentials));
        match connected {
            Ok(link) => {
                self.link = Some(link);
                self.screen = Screen::Connecting;
                self.menu.login_began();
            }
            Err(error) => self.menu.login_ended(Some(format!("{error:#}"))),
        }
    }

    /// Does what the player asked for on a screen before the game.
    fn act_on_menu(&mut self, request: MenuRequest) {
        match request {
            MenuRequest::LogIn(credentials) if self.screen == Screen::Login => self.start_login(credentials),
            MenuRequest::LogIn(_) => {}
            MenuRequest::CancelLogin => self.end_session(None),
            MenuRequest::RememberChannel => self.remember_settings(),
            MenuRequest::Play { slot, name } if self.screen == Screen::CharacterSelection => self.select_character(slot, name),
            MenuRequest::Play { .. } => {}
            MenuRequest::DeleteCharacter { slot, code } => self.send(NetworkCommand::DeleteCharacter { slot, code }),
            MenuRequest::LeaveAccount => self.end_session(None),
            MenuRequest::Exit => self.is_exit_requested = true,
        }
    }

    /// The interface that is on the screen now: the one before the game, or the one over the world.
    fn shown_interface(&mut self) -> &mut InterfaceHost {
        if self.screen == Screen::Playing { &mut self.interface } else { &mut self.menu.host }
    }

    fn send(&self, command: NetworkCommand) {
        if let Some(link) = &self.link {
            link.send(command);
        }
    }

    fn select_character(&mut self, slot: u8, name: String) {
        self.send(NetworkCommand::SelectCharacter { slot });
        self.begin_loading(name);
    }

    /// The loading screen, until the character stands in the world.
    fn begin_loading(&mut self, character_name: String) {
        self.scene.leave_world();
        self.menu.loading_began(character_name);
        self.screen = Screen::Loading;
    }

    /// Goes on with the character's way into the world: in once its surroundings are loaded.
    fn follow_entrance(&mut self, context: &GpuContext) {
        let Some(share) = self.scene.entrance_progress() else { return };
        self.menu.set_loading_progress(LoadingProgress::Loading(share));
        if share >= 1.0 {
            self.scene.enter_world(context);
            // Another character (back through the character list) does not inherit the lines of the last one.
            self.leave_chat();
            self.begin_whispering();
            self.screen = Screen::Playing;
        }
    }

    /// Back to the login screen, with the reason shown when the player did not ask for it; the connection is dropped.
    fn end_session(&mut self, reason: Option<String>) {
        self.link = None;
        self.leave_refinement();
        self.shop_is_over();
        self.storages_are_over();
        self.chest_is_over();
        self.wardrobe_is_over();
        self.trade_is_over();
        self.withdraw_party_question();
        self.leave_chat();
        if let Some(whispers) = &mut self.whispers {
            whispers.forget_everything(&mut self.interface);
        }
        self.stop_mouse_orders();
        self.scene.leave_world();
        self.screen = Screen::Login;
        self.menu.login_ended(reason);
    }

    /// The character leaves the place it was in: nothing the mouse was doing there goes on.
    fn stop_mouse_orders(&mut self) {
        self.mouse_controls.release_buttons();
        self.mouse_controls.stop_automatic_attack();
        self.pending_mouse_orders.clear();
        self.pending_ground_click = None;
    }

    /// Closes the window that refines dragon stones without telling the server, which forgets it by itself.
    fn leave_refinement(&mut self) {
        if let Some(refine) = &mut self.dragon_soul_refine {
            refine.withdraw(&mut self.interface);
        }
    }

    /// Closes the chat's window and forgets the sent lines: they belong to one stay in one place.
    fn leave_chat(&mut self) {
        if let Some(chat) = &mut self.chat {
            chat.leave_place(&mut self.interface);
        }
    }

    /// The chat in one line, for runs without a window.
    pub fn chat_summary(&self) -> String {
        self.chat.as_ref().map_or_else(|| "ekran okunamadı".to_string(), |chat| chat.summary(&self.interface))
    }

    fn handle_network_event(&mut self, context: &GpuContext, event: NetworkEvent) {
        match event {
            NetworkEvent::CharacterList(select) => match self.automatic_slot.and_then(|slot| select.characters.iter().find(|character| character.slot == slot)) {
                Some(character) => self.select_character(character.slot, character.name.clone()),
                None => {
                    self.menu.show_characters(select);
                    self.screen = Screen::CharacterSelection;
                }
            },
            NetworkEvent::CharacterDeletion { slot, is_deleted } => self.menu.deletion_answered(slot, is_deleted),
            NetworkEvent::CharacterSelected(character) => match self.scene.prepare_world(context, character) {
                Ok(map_name) => self.menu.loading_map_known(&map_name),
                Err(error) => self.end_session(Some(format!("{error:#}"))),
            },
            NetworkEvent::Server(ServerEvent::QuestTalked(script)) => self.show_quest_talk(&script),
            NetworkEvent::Server(ServerEvent::DragonSoulRefined(answer)) => self.dragon_soul_was_refined(answer),
            NetworkEvent::Server(ServerEvent::ShopNoticed(notice)) => self.shop_noticed(notice),
            NetworkEvent::Server(ServerEvent::StorageNoticed(notice)) => self.storage_noticed(&notice),
            NetworkEvent::Server(ServerEvent::ChestContentsShown(contents)) => self.chest_contents_came(&contents),
            NetworkEvent::Server(ServerEvent::TradeNoticed(notice)) => self.trade_noticed(&notice),
            NetworkEvent::Server(ServerEvent::Whispered(notice)) => self.whisper_came(&notice),
            NetworkEvent::Server(ServerEvent::PartyNoticed(PartyNotice::Invited { leader_vid })) => self.ask_about_party(leader_vid, AskedAboutParty::Invitation { leader_vid }),
            NetworkEvent::Server(event) => {
                if let ServerEvent::Chat(message) = &event
                    && u32::from(message.kind) == CHAT_TYPE_COMMAND
                {
                    if let Some(command) = PartyCommand::parse(&message.text) {
                        return self.party_command_came(command);
                    }
                    if let Some(notice) = WardrobeNotice::parse(&message.text) {
                        return self.wardrobe_noticed(&notice);
                    }
                    if let Some(command) = StorageCommand::parse(&message.text) {
                        if let Some(storages) = &mut self.storages {
                            storages.obey(&mut self.interface, command);
                        }
                        return;
                    }
                }
                self.scene.handle_server_event(event);
            }
            NetworkEvent::Warping => {
                // A talk does not come along to another place: the server drops it with the connection.
                if let Some(dialog) = &mut self.quest_dialog {
                    dialog.withdraw(&mut self.interface);
                }
                // Nor do the alchemist's window, the shop, the storages and a trade.
                self.leave_refinement();
                self.shop_is_over();
                self.storages_are_over();
                self.chest_is_over();
                self.wardrobe_is_over();
                self.trade_is_over();
                self.withdraw_party_question();
                let character_name = self.scene.state.player().map_or_else(String::new, |player| player.name.clone());
                self.leave_chat();
                self.stop_mouse_orders();
                self.begin_loading(character_name);
            }
            NetworkEvent::Ended { reason } => self.end_session(Some(reason)),
        }
    }

    /// +1 when only one of the `positive` keys is held, -1 when only one of the `negative` keys is, otherwise 0.
    fn key_axis(&self, positive: &[KeyCode], negative: &[KeyCode]) -> f32 {
        let held = |keys: &[KeyCode]| i8::from(keys.iter().any(|key| self.held_keys.contains(key)));
        f32::from(held(positive) - held(negative))
    }

    /// Takes in what arrived from the network and advances the world by `elapsed_seconds`.
    pub fn update(&mut self, context: &GpuContext, elapsed_seconds: f32) {
        // What the server says about the world waits until the character stands in it.
        while !self.scene.is_entering()
            && let Some(event) = self.link.as_ref().and_then(NetworkLink::poll)
        {
            self.handle_network_event(context, event);
        }
        self.follow_entrance(context);
        let is_caret_shown = (self.scene.now() / CARET_BLINK_SECONDS) as i64 % 2 == 0;
        if self.screen != Screen::Playing {
            self.follow_theme_files(elapsed_seconds);
            self.menu.host.desktop.set_caret_shown(is_caret_shown);
            for request in self.menu.update(self.scene.now()) {
                self.act_on_menu(request);
            }
            let previewed = self.menu.previewed_character().map(|(character, is_setting_out)| StagedCharacter::of(character, is_setting_out));
            self.scene.set_staged_character(context, previewed);
            self.scene.advance_stage(elapsed_seconds);
            return;
        }
        self.follow_theme_files(elapsed_seconds);
        self.handle_interface_events();
        self.update_wardrobe();
        self.update_shop();
        self.update_storages();
        self.update_chest();
        self.update_trade();
        self.update_party();
        self.mark_new_items();
        self.show_owned_items();
        self.update_dragon_souls();
        self.show_sheets();
        self.show_target_board();
        self.show_mini_map_texts();
        if let Some(chat) = &mut self.chat {
            chat.show_lines(&mut self.interface, self.scene.state.chat_lines(), self.scene.state.chat_revision(), self.scene.now());
        }
        if let Some(whispers) = &mut self.whispers {
            whispers.update(&mut self.interface, self.scene.now());
        }
        self.interface.desktop.set_caret_shown(is_caret_shown);
        let is_inventory_shown = self.is_inventory_shown();
        if let Some(money) = &mut self.money {
            // The money panel keeps the inventory company, however that was opened or closed.
            money.set_shown(&mut self.interface, is_inventory_shown);
            money.set_money(&mut self.interface, self.scene.state.status.gold, self.scene.state.status.cheque);
        }
        for order in std::mem::take(&mut self.pending_mouse_orders) {
            self.carry_out_mouse_order(context, order);
        }
        if self.automatic_pickup {
            self.scene.pick_up_reachable_items();
        }
        // A dead character, and one that shows an emotion, stops attacking by itself (`NotifyDeadMainCharacter`,
        // `StartEmotionProcess`).
        let emotions_shown = self.scene.player_emotions_shown();
        if self.scene.is_player_dead() || self.emotions_shown != emotions_shown {
            self.mouse_controls.stop_automatic_attack();
        }
        self.emotions_shown = emotions_shown;
        let mut attacked_opponent = self.mouse_controls.attacked_opponent(|vid| self.scene.is_opponent(vid));
        if self.automatic_attack && attacked_opponent.is_none() {
            attacked_opponent = self.scene.nearest_opponent();
            if let Some(vid) = attacked_opponent {
                self.scene.choose_actor(vid);
                self.mouse_controls.attack_until_it_falls(vid);
            }
        }
        // A press on the ground sends the character there at once, and while the button stays down the character
        // keeps walking to where the pointer is (the original client's way of walking with the mouse). A press
        // that chose somebody is not a click on the ground behind them.
        let held_ground_position = self.pointer_position.filter(|_| self.mouse_controls.is_order_held());
        let clicked_destination = self.pending_ground_click.take().or(held_ground_position).filter(|_| !self.press_chose_actor).and_then(|screen_position| self.scene.pick_ground(context, screen_position));
        let new_destination = self.pending_destination.take().or(clicked_destination);
        if new_destination.is_some() {
            self.mouse_controls.stop_automatic_attack();
            attacked_opponent = None;
        }
        // While an input of the interface is typed into, the letters are text, not movement.
        let is_typing = self.interface.desktop.holds_keyboard();
        // The camera keys turn the view first, so that a character walking or swinging with the direction keys
        // held follows the turn in the same frame (its direction is relative to the camera).
        if !is_typing {
            let turn = self.key_axis(&[CAMERA_TURN_LEFT_KEY], &[CAMERA_TURN_RIGHT_KEY]);
            self.scene.rotate_camera(turn * CAMERA_KEY_DEGREES_PER_SECOND.to_radians() * elapsed_seconds, 0.0);
        }
        let direction = if is_typing { Vec2::ZERO } else { self.scene.key_direction(self.key_axis(&MOVE_FORWARD_KEYS, &MOVE_BACKWARD_KEYS), self.key_axis(&MOVE_RIGHT_KEYS, &MOVE_LEFT_KEYS)) };
        // A skill the character walks up to somebody for comes before the attack that goes on by itself.
        let attacked_opponent = attacked_opponent.filter(|_| !self.scene.is_skill_reserved());
        let attack_held = !is_typing && self.held_keys.contains(&KeyCode::Space);
        let pointed_actor = self.pointer_position.filter(|_| attack_held && self.scene.is_archer_without_target()).and_then(|screen_position| self.scene.pick_actor(context, screen_position));
        let intent = PlayerIntent { movement: MovementIntent { direction, new_destination }, attack_held, held_opponent: attacked_opponent, pointed_actor };
        for command in self.scene.update(context, elapsed_seconds, intent, self.interface.texts()) {
            self.send(command);
        }
    }

    /// Does what a press or a click on the world asks for, to who or what is at its place.
    fn carry_out_mouse_order(&mut self, context: &GpuContext, order: MouseOrder) {
        let (position, is_automatic) = match order {
            MouseOrder::Select(position) => {
                if let Some(vid) = self.scene.pick_actor(context, position) {
                    self.scene.select_actor(vid);
                }
                return;
            }
            MouseOrder::Act { position, is_automatic } => (position, is_automatic),
        };
        // A press on somebody chooses them; while the button stays down on an opponent the character keeps at it.
        let chosen = self.scene.pick_actor(context, position);
        // A press on something lying on the ground sends the character to pick it up.
        let chosen_item = if chosen.is_none() { self.scene.pick_ground_item(context, position) } else { None };
        self.press_chose_actor = chosen.is_some() || chosen_item.is_some();
        self.mouse_controls.stop_automatic_attack();
        if let Some(vid) = chosen {
            self.scene.choose_actor(vid);
            self.mouse_controls.opponent_was_pressed(vid, is_automatic);
        }
        if let Some(item_vid) = chosen_item {
            self.scene.choose_ground_item(item_vid);
        }
    }

    /// A key went down or up. Text arrives separately through [`Self::text_typed`].
    pub fn key_changed(&mut self, key: KeyCode, pressed: bool) {
        if pressed {
            self.held_keys.insert(key);
        } else {
            self.held_keys.remove(&key);
        }
        self.interface.desktop.set_look_key_held(CONTROL_KEYS.iter().any(|control_key| self.held_keys.contains(control_key)));
        self.interface.desktop.set_split_key_held(SPLIT_KEYS.iter().any(|split_key| self.held_keys.contains(split_key)));
        if !pressed {
            return;
        }
        // The chat's input knows three keys more than others: the up arrow brings back the line sent before the one
        // shown, the down arrow the one after it, and the Escape key closes the chat and no window.
        if self.screen == Screen::Playing
            && let Some(chat) = self.chat.as_mut().filter(|chat| chat.has_keyboard(&self.interface))
        {
            match key {
                KeyCode::ArrowUp => return chat.show_older_line(&mut self.interface),
                KeyCode::ArrowDown => return chat.show_newer_line(&mut self.interface),
                KeyCode::Escape => return chat.stop_typing(&mut self.interface),
                _ => {}
            }
        }
        // An input of the interface that has the keyboard takes the keys that edit a text; the Escape key
        // closes its window as it closes any other, and no other key reaches the game meanwhile.
        let is_playing = self.screen == Screen::Playing;
        if key != KeyCode::Escape
            && self.shown_interface().desktop.holds_keyboard()
        {
            let interface = self.shown_interface();
            let edit_key = match key {
                KeyCode::Backspace => Some(TextEditKey::Backspace),
                KeyCode::Delete => Some(TextEditKey::Delete),
                KeyCode::ArrowLeft => Some(TextEditKey::Left),
                KeyCode::ArrowRight => Some(TextEditKey::Right),
                KeyCode::Home => Some(TextEditKey::Home),
                KeyCode::End => Some(TextEditKey::End),
                _ => None,
            };
            if let Some(edit_key) = edit_key {
                interface.desktop.edit_key_pressed(edit_key);
                return;
            } else if key == KeyCode::Tab {
                interface.desktop.focus_next_input();
                return;
            } else if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter) {
                interface.desktop.enter_pressed();
                return;
            }
            // The screens before the game have keys of its own that no text is typed with.
            if is_playing {
                return;
            }
        }
        let is_control_held = CONTROL_KEYS.iter().any(|control_key| self.held_keys.contains(control_key));
        let is_split_key_held = SPLIT_KEYS.iter().any(|split_key| self.held_keys.contains(split_key));
        match self.screen {
            Screen::Login | Screen::Connecting | Screen::CharacterSelection | Screen::Loading => match key {
                NEXT_THEME_KEY => self.switch_to_next_theme(),
                key if is_control_held && INTERFACE_SCALE_UP_KEYS.contains(&key) => self.step_interface_scale(1.0),
                key if is_control_held && INTERFACE_SCALE_DOWN_KEYS.contains(&key) => self.step_interface_scale(-1.0),
                key if is_control_held && INTERFACE_SCALE_RESET_KEYS.contains(&key) => self.reset_interface_scale(),
                key => {
                    if let Some(request) = self.menu.key_pressed(key) {
                        self.act_on_menu(request);
                    }
                }
            },
            Screen::Playing => match key {
                // The Enter key presses the button of the quest window before it opens the chat line.
                KeyCode::Enter | KeyCode::NumpadEnter if self.quest_dialog.as_ref().is_some_and(QuestDialogScreen::takes_enter_key) => self.answer_quest_talk(DialogueAnswer::Button),
                KeyCode::Enter | KeyCode::NumpadEnter if is_split_key_held => self.whisper_to("", None),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Some(chat) = &mut self.chat {
                        chat.start_typing(&mut self.interface);
                    }
                }
                KeyCode::Escape if self.stop_breaking_costumes() => {}
                // The interface first: a carried item is let go, else the topmost window closes.
                KeyCode::Escape if self.interface.desktop.escape_pressed() => {}
                KeyCode::Escape => self.clear_target(),
                key if is_split_key_held && QUICK_SLOT_PAGE_KEYS.contains(&key) => {
                    let page = QUICK_SLOT_PAGE_KEYS.iter().position(|page_key| *page_key == key).unwrap_or_default();
                    self.select_quick_slot_page(page);
                }
                key if !is_control_held && QUICK_SLOT_KEYS.contains(&key) => {
                    let slot_of_page = QUICK_SLOT_KEYS.iter().position(|slot_key| *slot_key == key).unwrap_or_default();
                    self.use_quick_slot_of_page(slot_of_page);
                }
                INVENTORY_KEY => self.toggle_inventory(),
                SPECIAL_INVENTORY_KEY => self.toggle_special_inventory(),
                DRAGON_SOUL_KEY if is_control_held => self.toggle_dragon_soul_deck(),
                DRAGON_SOUL_KEY => self.toggle_dragon_soul(),
                WARDROBE_KEY => self.toggle_wardrobe(),
                CHARACTER_KEY => self.toggle_character(),
                AREA_MAP_KEY => self.toggle_area_map(),
                NEXT_THEME_KEY => self.switch_to_next_theme(),
                key if is_control_held && INTERFACE_SCALE_UP_KEYS.contains(&key) => self.step_interface_scale(1.0),
                key if is_control_held && INTERFACE_SCALE_DOWN_KEYS.contains(&key) => self.step_interface_scale(-1.0),
                key if is_control_held && INTERFACE_SCALE_RESET_KEYS.contains(&key) => self.reset_interface_scale(),
                RIDE_KEY if is_control_held => self.say(RIDE_COMMAND.to_string()),
                PICK_UP_KEY => self.scene.pick_up_nearest_item(),
                KeyCode::KeyR if self.scene.is_player_dead() => self.say(RESTART_HERE_COMMAND.to_string()),
                KeyCode::KeyT if self.scene.is_player_dead() => self.say(RESTART_TOWN_COMMAND.to_string()),
                _ => {}
            },
        }
    }

    /// Characters the keyboard produced (after layout, dead keys and so on).
    pub fn text_typed(&mut self, typed: &str) {
        self.shown_interface().desktop.text_typed(typed);
    }

    /// The window lost the keyboard: no key counts as held any more.
    pub fn focus_lost(&mut self) {
        self.held_keys.clear();
        self.interface.desktop.set_split_key_held(false);
        self.interface.desktop.set_look_key_held(false);
        self.mouse_controls.release_buttons();
    }

    /// Where the pointer has to stay while a mouse button turns the camera (pixels from the top left corner); the window
    /// hides it and holds it there. `None` while it is free.
    pub fn camera_anchor(&self) -> Option<Vec2> {
        self.mouse_controls.camera_anchor()
    }

    /// The mouse itself moved by `distance` pixels while the pointer is held: the camera turns.
    pub fn mouse_moved(&mut self, distance: Vec2) {
        if let Some(turned) = self.mouse_controls.mouse_moved(distance) {
            // Dragging right turns the view to the right; dragging down lifts the camera.
            self.scene.rotate_camera(-turned.x * CAMERA_RADIANS_PER_PIXEL, turned.y * CAMERA_RADIANS_PER_PIXEL);
        }
    }

    /// The pointer moved to `position` (pixels from the top left corner); `None` when it left the window. While the
    /// camera is turned the pointer counts as staying where it is, wherever the window reports it.
    pub fn pointer_moved(&mut self, position: Option<Vec2>) {
        if self.camera_anchor().is_some() {
            return;
        }
        self.pointer_position = position;
        self.shown_interface().desktop.pointer_moved(position.map(|position| position.to_array()));
    }

    /// Offers a mouse button to the interface. Returns whether the interface kept it: the world must not act on
    /// it then.
    fn interface_takes_button(&mut self, button: MouseButton, pressed: bool) -> bool {
        let button = match button {
            MouseButton::Left => PointerButton::Primary,
            MouseButton::Right => PointerButton::Secondary,
            _ => return false,
        };
        self.shown_interface().desktop.pointer_button_changed(button, pressed)
    }

    pub fn mouse_button_changed(&mut self, button: MouseButton, pressed: bool) {
        // The right button puts the pincers away and does nothing else.
        if pressed && button == MouseButton::Right && self.stop_breaking_costumes() {
            return;
        }
        if self.interface_takes_button(button, pressed) {
            return;
        }
        let button = match button {
            MouseButton::Left => WorldButton::Left,
            MouseButton::Right => WorldButton::Right,
            MouseButton::Middle => WorldButton::Middle,
            _ => return,
        };
        let order = if !pressed {
            self.mouse_controls.button_released(button)
        } else if let Some(position) = self.pointer_position.filter(|_| self.screen == Screen::Playing) {
            self.mouse_controls.button_pressed(button, position)
        } else {
            None
        };
        if let Some(MouseOrder::Act { position, .. }) = order {
            // Kept apart from the held button so that a click shorter than a frame still counts.
            self.pending_ground_click = Some(position);
        }
        self.pending_mouse_orders.extend(order);
    }

    /// The mouse wheel turned by `notches` (positive: away from the player, which zooms in).
    pub fn scrolled(&mut self, notches: f32) {
        // Over a window the wheel is the window's (a list scrolls with it), not the camera's.
        let desktop = &mut self.shown_interface().desktop;
        if desktop.scrolled(notches) || desktop.holds_pointer() {
            return;
        }
        self.scene.zoom_camera(notches * CAMERA_ZOOM_STEPS_PER_NOTCH);
    }

    /// The text of the screen that is not the world: (text, font size, color), top to bottom.
    fn menu_lines(&self) -> Vec<(String, f32, [f32; 4])> {
        let title = |text: &str| (text.to_string(), TITLE_FONT_SIZE, TITLE_COLOR);
        let line = |text: String, color: [f32; 4]| (text, TEXT_FONT_SIZE, color);
        let gap = || (String::new(), TEXT_FONT_SIZE, TextDraw::WHITE);
        // A themed screen says everything itself; without it there is only the reason why.
        if self.screen == Screen::Playing || self.menu.has_screen() {
            return Vec::new();
        }
        let mut lines = vec![title("HyunaSF"), gap(), line("Ekran temadan okunamadı (F6: sıradaki tema · Esc: giriş ekranı)".to_string(), ERROR_COLOR)];
        lines.extend(self.menu.host.problems.iter().map(|problem| line(problem.clone(), ERROR_COLOR)));
        lines
    }

    /// The text over the world while playing: the status in the top left corner.
    fn playing_texts(&mut self, scale_factor: f32) -> Vec<TextDraw> {
        let font_size = (HUD_FONT_SIZE * scale_factor).round();
        let margin = WINDOW_MARGIN * scale_factor * 0.5;
        let line_height = self.scene.measure_text("", font_size)[1];
        let mut texts = Vec::new();

        let state = &self.scene.state;
        let status = state.status;
        let name = state.player().map_or_else(String::new, |player| player.name.clone());
        let position = self.scene.player_position().unwrap_or_default();
        let mut status_lines = vec![
            (format!("{name} · seviye {}", status.level), TITLE_COLOR),
            (format!("Can {} / {} · Enerji {} / {}", status.hit_points, status.maximum_hit_points, status.spell_points, status.maximum_spell_points), TextDraw::WHITE),
            (format!("Tecrübe {} / {} · Yang {}", status.experience, status.next_experience, status.gold), TextDraw::WHITE),
            (format!("{} ({:.0}, {:.0}) · çevrede {} varlık", self.scene.map_name().unwrap_or("?"), position.x, position.y, state.actor_count().saturating_sub(1)), HINT_COLOR),
        ];
        if self.scene.is_player_dead() {
            status_lines.push(("Öldün · R: olduğun yerde canlan · T: şehirde canlan (sunucu birkaç saniye bekletir)".to_string(), ERROR_COLOR));
        }
        if let Some((notice, _)) = self.interface_notice.as_ref().filter(|(_, shown_until)| self.scene.now() < *shown_until) {
            status_lines.push((format!("Arayüz: {notice}"), TITLE_COLOR));
        }
        if let Some(problem) = self.scene.problems.last() {
            status_lines.push((format!("Uyarı ({}): {problem}", self.scene.problems.len()), ERROR_COLOR));
        }
        for (index, (text, color)) in status_lines.into_iter().enumerate() {
            texts.push(TextDraw::new(text, [margin, margin + index as f32 * line_height], font_size).with_color(color));
        }
        texts
    }

    /// The frame rate counter, right aligned in the top right corner; nothing until two frames were drawn.
    fn frame_rate_text(&mut self, context: &GpuContext, scale_factor: f32) -> Option<TextDraw> {
        let (frames_per_second, frame_milliseconds) = (self.frame_rate_counter.frames_per_second()?, self.frame_rate_counter.frame_milliseconds()?);
        let text = format!("{frames_per_second:.0} FPS · {frame_milliseconds:.1} ms");
        let font_size = (HUD_FONT_SIZE * scale_factor).round();
        let margin = WINDOW_MARGIN * scale_factor * 0.5;
        let width = self.scene.measure_text(&text, font_size)[0];
        Some(TextDraw::new(text, [(context.size().width as f32 - margin - width).round(), margin], font_size).with_color(FRAME_RATE_COLOR))
    }

    /// Draws one frame. `scale_factor` is the monitor's (1 for offscreen targets).
    pub fn render(&mut self, context: &mut GpuContext, scale_factor: f32) -> Result<FrameOutcome> {
        self.frame_rate_counter.record_frame(self.scene.now());
        let mut texts = if self.screen == Screen::Playing {
            self.playing_texts(scale_factor)
        } else {
            let margin = WINDOW_MARGIN * scale_factor;
            let mut top = margin;
            let mut texts = Vec::new();
            for (text, size, color) in self.menu_lines() {
                let font_size = (size * scale_factor).round();
                let line_height = self.scene.measure_text("", font_size)[1];
                if !text.is_empty() {
                    texts.push(TextDraw::new(text, [margin, top], font_size).with_color(color));
                }
                top += line_height * 1.3;
            }
            texts
        };
        texts.extend(self.frame_rate_text(context, scale_factor));
        self.monitor_scale_factor = scale_factor;
        let surface = InterfaceSurface { viewport_size: [context.size().width as f32, context.size().height as f32], scale: self.interface_scale() };
        if self.screen == Screen::Playing {
            self.draw_mini_map(context, surface);
            self.draw_area_map(context, surface);
        } else {
            self.draw_character_preview(context, surface);
        }
        let interface = if self.screen == Screen::Playing { &mut self.interface } else { &mut self.menu.host };
        self.scene.render(context, scale_factor, texts, Some((interface, surface)))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/game_client.rs"]
mod tests;
