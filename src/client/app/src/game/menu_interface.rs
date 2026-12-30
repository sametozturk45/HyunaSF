//! The themed interface before the game: the login screen and the question it asks, the character selection and the
//! loading screen; one of the three is shown at a time ([`MenuStage`]). It is an interface of its own beside the one over
//! the world, so that neither draws, takes the mouse or holds the keyboard while the other is there.
//!
//! It keeps what the screens are about (the server and its channels, whether they are open, the saved accounts, the
//! characters of the account) and tells the game only what the game has to do ([`MenuRequest`]).

use std::path::PathBuf;

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_client::session::{CharacterSummary, SelectPhaseInfo};
use hyunasf_ui::InterfaceSurface;
use winit::keyboard::KeyCode;

use super::channel_status::ChannelProbe;
use super::map_names::map_name_key;
use super::network::{Credentials, DeletionCode, ServerAddress};
use super::screens::ThemedScreen;
use super::screens::character_select_screen::{CharacterSelectRequest, CharacterSelectScreen, PLACE_COUNT, PREVIEW_CONTENT_NAME};
use super::screens::dialog_screen::{DialogAnswer, DialogScreen, QUESTION};
use super::screens::loading_screen::{LoadingProgress, LoadingScreen};
use super::screens::login_screen::{ACCOUNT_KEY_COUNT, LoginRequest, LoginScreen};
use super::server_list::ServerList;
use crate::interface_host::InterfaceHost;
use crate::interface_view::EmbeddedPiece;
use crate::saved_accounts::{AccountsFile, SavedAccounts};

/// The keys that log in with a saved account, by its place.
const SAVED_ACCOUNT_KEYS: [KeyCode; ACCOUNT_KEY_COUNT] = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4];
/// The keys that choose a character, by its place (the old client has the first three).
const CHARACTER_KEYS: [KeyCode; PLACE_COUNT] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
/// The chosen character is seen setting out for this long before the game begins to load (`introselect.py`:
/// `StartGame`, `OnUpdate`).
const SETTING_OUT_SECONDS: f64 = 1.0;
/// How often the channels are asked anew while the login screen is there.
const CHANNEL_PROBE_SECONDS: f64 = 15.0;
const DELETE_QUESTION_KEY: &str = "LOGIN_ACCOUNT_ASK_DELETE";
const ACCOUNT_SAVED_KEY: &str = "LOGIN_ACCOUNT_SAVED";
const ACCOUNT_DELETED_KEY: &str = "LOGIN_ACCOUNT_DELETE";
/// Why nothing is saved in a run that keeps no files.
const NOTHING_IS_KEPT_TEXT: &str = "Hesap dosyası kullanılamıyor; hesap yalnız oyun kapanana kadar hatırlanır.";

/// What the game has to do for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRequest {
    LogIn(Credentials),
    CancelLogin,
    /// Another channel was chosen: the settings remember it.
    RememberChannel,
    /// Into the game with the character in this slot.
    Play { slot: u8, name: String },
    DeleteCharacter { slot: u8, code: DeletionCode },
    /// From the characters, or from a place that is loading, back to the login screen.
    LeaveAccount,
    Exit,
}

/// Which of the screens is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuStage {
    Login,
    Characters,
    Loading,
}

pub struct MenuInterface {
    pub host: InterfaceHost,
    /// `None` when the theme's login screen could not be read (the reason is among the host's problems).
    login: Option<LoginScreen>,
    /// `None` like the login screen.
    characters: Option<CharacterSelectScreen>,
    /// `None` like the login screen.
    loading: Option<LoadingScreen>,
    stage: MenuStage,
    /// The characters of the account while no theme gave a screen to show them on.
    unshown_characters: Option<SelectPhaseInfo>,
    /// When the character that sets out goes into the game (on the clock given to [`Self::update`]).
    play_at: Option<f64>,
    /// How many times the loading screen was shown: its picture changes with it.
    loading_count: usize,
    /// Asks before a saved account is deleted; `None` like the login screen.
    delete_question: Option<DialogScreen>,
    /// The place of the account the question is about.
    questioned_place: Option<usize>,
    servers: ServerList,
    /// Index of the channel a login goes to.
    chosen_channel: usize,
    accounts: SavedAccounts,
    /// `None` when this run keeps no accounts, or could not read them: what could not be read is not written over.
    accounts_file: Option<AccountsFile>,
    probe: Option<ChannelProbe>,
    /// When the channels are asked the next time (on the clock given to [`Self::update`]).
    next_probe_at: f64,
}

impl MenuInterface {
    /// Reads the screens from the theme in `theme_directory`.
    pub fn open(theme_directory: PathBuf, texts: InterfaceTexts, servers: ServerList, chosen_channel: usize, accounts_file: Option<AccountsFile>) -> Self {
        let host = InterfaceHost::new(theme_directory, texts);
        let loaded_accounts = accounts_file.as_ref().map_or_else(|| Ok(SavedAccounts::default()), AccountsFile::load);
        let (accounts, accounts_file, problem) = match loaded_accounts {
            Ok(accounts) => (accounts, accounts_file, None),
            Err(error) => (SavedAccounts::default(), None, Some(format!("{error:#}"))),
        };
        let mut menu = Self { host, login: None, characters: None, loading: None, stage: MenuStage::Login, unshown_characters: None, play_at: None, loading_count: 0, delete_question: None, questioned_place: None, servers, chosen_channel, accounts, accounts_file, probe: None, next_probe_at: 0.0 };
        menu.open_missing_screens();
        if let Some(problem) = problem {
            menu.tell(problem, true);
        }
        menu
    }

    /// Opens the screens that are not open yet: at the start, and when a theme's mistake may have been mended.
    fn open_missing_screens(&mut self) {
        if self.login.is_none() {
            let channel_names = self.servers.channels.iter().map(|channel| channel.name.clone()).collect();
            match LoginScreen::open(&mut self.host, self.servers.server_name.clone(), channel_names, self.chosen_channel) {
                Ok(mut login) => {
                    login.show_saved_accounts(&mut self.host, self.accounts.logins());
                    self.login = Some(login);
                    self.next_probe_at = 0.0;
                }
                Err(error) => self.host.problems.push(format!("{error:#}")),
            }
        }
        if self.characters.is_none() {
            match CharacterSelectScreen::open(&mut self.host) {
                Ok(mut characters) => {
                    if let Some(select) = self.unshown_characters.take() {
                        characters.show_characters(&mut self.host, select.characters, select.empire);
                    }
                    self.characters = Some(characters);
                }
                Err(error) => self.host.problems.push(format!("{error:#}")),
            }
        }
        if self.loading.is_none() {
            match LoadingScreen::open(&mut self.host) {
                Ok(loading) => self.loading = Some(loading),
                Err(error) => self.host.problems.push(format!("{error:#}")),
            }
        }
        if self.delete_question.is_none() {
            match DialogScreen::open(&mut self.host, &QUESTION) {
                Ok(question) => self.delete_question = Some(question),
                Err(error) => self.host.problems.push(format!("{error:#}")),
            }
        }
    }

    /// Shows the screen of `stage` and puts the others away.
    fn enter_stage(&mut self, stage: MenuStage) {
        self.stage = stage;
        self.play_at = None;
        self.show_stage();
    }

    fn show_stage(&mut self) {
        if let Some(login) = &self.login {
            login.set_shown(&mut self.host, self.stage == MenuStage::Login);
        }
        if let Some(characters) = &self.characters {
            characters.set_shown(&mut self.host, self.stage == MenuStage::Characters);
        }
        if let Some(loading) = &self.loading {
            loading.set_shown(&mut self.host, self.stage == MenuStage::Loading);
        }
    }

    /// Whether the theme gave a screen to draw for where the player is.
    pub fn has_screen(&self) -> bool {
        match self.stage {
            MenuStage::Login => self.login.is_some(),
            MenuStage::Characters => self.characters.is_some(),
            MenuStage::Loading => self.loading.is_some(),
        }
    }

    /// The account is in: its characters are there to choose from.
    pub fn show_characters(&mut self, select: SelectPhaseInfo) {
        match &mut self.characters {
            Some(characters) => characters.show_characters(&mut self.host, select.characters, select.empire),
            None => self.unshown_characters = Some(select),
        }
        self.enter_stage(MenuStage::Characters);
    }

    pub fn deletion_answered(&mut self, slot: u8, is_deleted: bool) {
        if let Some(characters) = &mut self.characters {
            characters.deletion_answered(&mut self.host, slot, is_deleted);
        }
    }

    /// The character to be seen in the selection, and whether it sets out for the game.
    pub fn previewed_character(&self) -> Option<(&CharacterSummary, bool)> {
        let characters = self.characters.as_ref().filter(|_| self.stage == MenuStage::Characters)?;
        Some((characters.chosen_character()?, characters.is_starting()))
    }

    /// How large the theme made the part the character is seen in ([`CharacterSelectScreen::preview_size`]).
    pub fn preview_size(&self, surface: InterfaceSurface) -> Option<[f32; 2]> {
        self.characters.as_ref().filter(|_| self.stage == MenuStage::Characters)?.preview_size(&self.host, surface)
    }

    pub fn show_preview(&mut self, pieces: Vec<EmbeddedPiece>) {
        self.host.set_embedded_content(PREVIEW_CONTENT_NAME, pieces);
    }

    /// `character_name` is on its way to a place that is not known yet.
    pub fn loading_began(&mut self, character_name: String) {
        if let Some(loading) = &mut self.loading {
            loading.begin(&mut self.host, character_name, self.loading_count);
        }
        self.loading_count += 1;
        self.enter_stage(MenuStage::Loading);
    }

    /// The place is the map in the folder `map_name`.
    pub fn loading_map_known(&mut self, map_name: &str) {
        let shown_name = map_name_key(map_name).and_then(|key| self.host.texts().get(key)).unwrap_or_default().to_owned();
        if let Some(loading) = &mut self.loading {
            loading.set_map_name(&mut self.host, shown_name);
        }
    }

    pub fn set_loading_progress(&mut self, progress: LoadingProgress) {
        if let Some(loading) = &mut self.loading {
            loading.set_progress(&mut self.host, progress);
        }
    }

    /// Where a login goes now.
    pub fn chosen_address(&self) -> Option<ServerAddress> {
        self.servers.address_of(self.chosen_channel)
    }

    /// The server's number of the chosen channel.
    pub fn chosen_channel_number(&self) -> Option<u8> {
        self.servers.channels.get(self.chosen_channel).map(|channel| channel.number)
    }

    /// After the theme's files were read: the screens write what they show into their new parts.
    pub fn theme_was_read(&mut self) {
        self.open_missing_screens();
        if let Some(login) = &self.login {
            login.refresh(&mut self.host);
        }
        if let Some(characters) = &self.characters {
            characters.refresh(&mut self.host);
        }
        if let Some(loading) = &self.loading {
            loading.refresh(&mut self.host);
        }
        self.show_stage();
        match self.stage {
            MenuStage::Login => {
                if let Some(login) = &self.login {
                    login.take_keyboard(&mut self.host);
                }
            }
            MenuStage::Characters => {
                if let Some(characters) = &self.characters {
                    characters.take_keyboard(&mut self.host);
                }
            }
            MenuStage::Loading => {}
        }
        if let Some(question) = &self.delete_question {
            question.refresh(&mut self.host);
        }
    }

    /// Tells the player something on the screen that is there; the loading screen has no place for it.
    pub fn tell(&mut self, text: String, is_problem: bool) {
        if let Some(characters) = self.characters.as_mut().filter(|_| self.stage == MenuStage::Characters) {
            characters.tell(&mut self.host, text, is_problem);
        } else if let Some(login) = &mut self.login {
            login.tell(&mut self.host, text, is_problem);
        }
    }

    fn tell_text(&mut self, text_key: &str) {
        let text = self.host.texts().get(text_key).unwrap_or(text_key).to_owned();
        self.tell(text, false);
    }

    pub fn login_began(&mut self) {
        if let Some(login) = &mut self.login {
            login.login_began(&mut self.host);
        }
    }

    /// The login or the session is over; `problem` says why unless the player ended it. The login screen is
    /// back, and the channels are asked anew: one that went down is often the reason.
    pub fn login_ended(&mut self, problem: Option<String>) {
        self.enter_stage(MenuStage::Login);
        if let Some(login) = &mut self.login {
            login.login_ended(&mut self.host, problem);
        }
        self.next_probe_at = 0.0;
    }

    /// Takes in what became known about the channels and hands what the user did to the screens; called every frame one
    /// of them is there. `now` counts seconds.
    pub fn update(&mut self, now: f64) -> Vec<MenuRequest> {
        if self.stage == MenuStage::Login {
            self.probe_channels(now);
        }
        let mut requests = Vec::new();
        for event in self.host.desktop.take_events() {
            let answer = self.delete_question.as_ref().and_then(|question| question.handle_event(&mut self.host, &event));
            if let Some(answer) = answer {
                self.answer_deletion(answer);
            }
            let request = self.login.as_mut().and_then(|login| login.handle_event(&mut self.host, &event));
            requests.extend(request.and_then(|request| self.act_on(request)));
            let request = self.characters.as_mut().and_then(|characters| characters.handle_event(&mut self.host, &event));
            requests.extend(request.and_then(|request| self.act_on_characters(request)));
        }
        if let Some(login) = &mut self.login {
            login.remember_typed(&self.host);
        }
        if let Some(characters) = &mut self.characters {
            characters.remember_typed(&self.host);
            if characters.is_starting()
                && let Some(chosen) = characters.chosen_character()
                && now >= *self.play_at.get_or_insert(now + SETTING_OUT_SECONDS)
            {
                requests.push(MenuRequest::Play { slot: chosen.slot, name: chosen.name.clone() });
            }
        }
        requests
    }

    fn probe_channels(&mut self, now: f64) {
        let Some(login) = &mut self.login else { return };
        while let Some((index, state)) = self.probe.as_ref().and_then(ChannelProbe::poll) {
            login.set_channel_state(&mut self.host, index, state);
        }
        if now >= self.next_probe_at {
            self.next_probe_at = now + CHANNEL_PROBE_SECONDS;
            match ChannelProbe::start(&self.servers.host, self.servers.channels.iter().map(|channel| channel.port).collect()) {
                Ok(probe) => self.probe = Some(probe),
                Err(error) => login.tell(&mut self.host, format!("{error:#}"), true),
            }
        }
    }

    /// A key went down that no input of the screen edits its text with.
    pub fn key_pressed(&mut self, key: KeyCode) -> Option<MenuRequest> {
        match self.stage {
            MenuStage::Login => self.login_key_pressed(key),
            MenuStage::Characters => self.characters_key_pressed(key),
            MenuStage::Loading => (key == KeyCode::Escape).then_some(MenuRequest::LeaveAccount),
        }
    }

    fn characters_key_pressed(&mut self, key: KeyCode) -> Option<MenuRequest> {
        let Some(characters) = &mut self.characters else { return (key == KeyCode::Escape).then_some(MenuRequest::LeaveAccount) };
        let request = match key {
            KeyCode::Escape => characters.escape_pressed(&mut self.host),
            // The letters and digits of the deletion's code choose nobody.
            _ if self.host.desktop.holds_keyboard() => None,
            KeyCode::ArrowRight | KeyCode::ArrowDown => {
                characters.step_place(&mut self.host, 1);
                None
            }
            KeyCode::ArrowLeft | KeyCode::ArrowUp => {
                characters.step_place(&mut self.host, -1);
                None
            }
            KeyCode::Enter | KeyCode::NumpadEnter => characters.start(&mut self.host),
            key => {
                let place = CHARACTER_KEYS.iter().position(|character_key| *character_key == key)?;
                characters.choose_place(&mut self.host, place);
                None
            }
        };
        request.and_then(|request| self.act_on_characters(request))
    }

    fn act_on_characters(&mut self, request: CharacterSelectRequest) -> Option<MenuRequest> {
        match request {
            // The character is seen setting out first; [`Self::update`] asks for the game after that.
            CharacterSelectRequest::Start => None,
            CharacterSelectRequest::Delete { slot, code } => Some(MenuRequest::DeleteCharacter { slot, code }),
            CharacterSelectRequest::Leave => Some(MenuRequest::LeaveAccount),
        }
    }

    fn login_key_pressed(&mut self, key: KeyCode) -> Option<MenuRequest> {
        let login = self.login.as_mut()?;
        let request = match key {
            KeyCode::Escape if self.host.desktop.escape_pressed() => None,
            KeyCode::Escape => login.escape_pressed(),
            KeyCode::ArrowDown => login.step_channel(1),
            KeyCode::ArrowUp => login.step_channel(-1),
            // No input has the keyboard: a click beside them took it.
            KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter => {
                login.take_keyboard(&mut self.host);
                None
            }
            key => {
                let place = SAVED_ACCOUNT_KEYS.iter().position(|account_key| *account_key == key)?;
                login.saved_account_key_pressed(&mut self.host, place)
            }
        };
        request.and_then(|request| self.act_on(request))
    }

    fn act_on(&mut self, request: LoginRequest) -> Option<MenuRequest> {
        match request {
            LoginRequest::LogIn(credentials) => Some(MenuRequest::LogIn(credentials)),
            LoginRequest::LogInWithSaved { place } => self.accounts.at(place).cloned().map(MenuRequest::LogIn),
            LoginRequest::CancelLogin => Some(MenuRequest::CancelLogin),
            LoginRequest::Exit => Some(MenuRequest::Exit),
            LoginRequest::ChooseChannel { index } => {
                self.chosen_channel = index;
                self.login.as_mut()?.choose_channel(&mut self.host, index);
                Some(MenuRequest::RememberChannel)
            }
            LoginRequest::SaveAccount { place, account } => {
                self.accounts.set(place, Some(account));
                self.keep_accounts(ACCOUNT_SAVED_KEY);
                None
            }
            LoginRequest::DeleteAccount { place } => {
                let login = self.accounts.at(place)?.login.clone();
                let question_text = self.host.texts().get(DELETE_QUESTION_KEY).unwrap_or(DELETE_QUESTION_KEY).to_owned();
                self.questioned_place = Some(place);
                self.delete_question.as_mut()?.ask(&mut self.host, format!("{login}: {question_text}"));
                None
            }
        }
    }

    fn answer_deletion(&mut self, answer: DialogAnswer) {
        if let Some(place) = self.questioned_place.take().filter(|_| answer == DialogAnswer::Accept) {
            self.accounts.set(place, None);
            self.keep_accounts(ACCOUNT_DELETED_KEY);
        }
    }

    /// Shows the changed accounts and writes them to their file; the player is told `done_key` once they are there.
    fn keep_accounts(&mut self, done_key: &str) {
        if let Some(login) = &mut self.login {
            login.show_saved_accounts(&mut self.host, self.accounts.logins());
        }
        match self.accounts_file.as_ref().map(|file| file.save(&self.accounts)) {
            Some(Ok(())) => self.tell_text(done_key),
            Some(Err(error)) => self.tell(format!("{error:#}"), true),
            None => self.tell(NOTHING_IS_KEPT_TEXT.to_owned(), true),
        }
    }

    /// What the screen that is there shows, in one line for runs without a window.
    pub fn summary(&self) -> String {
        match self.stage {
            MenuStage::Login => self.login.as_ref().map(LoginScreen::summary),
            MenuStage::Characters => self.characters.as_ref().map(CharacterSelectScreen::summary),
            MenuStage::Loading => self.loading.as_ref().map(LoadingScreen::summary),
        }
        .unwrap_or_else(|| "ekran okunamadı".to_owned())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/menu_interface.rs"]
mod tests;
