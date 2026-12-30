//! The login screen: account name and password, the channels of the server with whether they are open, and the saved
//! accounts (`intrologin.py` `LoginWindow`, layout `uiscript/loginwindow.py`).
//!
//! What a theme has to give it: the inputs [`ACCOUNT_ID`] and [`PASSWORD_ID`], the button [`LOGIN_BUTTON_ID`], the text
//! [`NOTICE_ID`], the list [`CHANNELS_ID`] with the row template [`CHANNEL_TEMPLATE`], and the list
//! [`SAVED_ACCOUNTS_ID`] with [`SAVED_ACCOUNT_TEMPLATE`] and [`FREE_PLACE_TEMPLATE`]. It may also have the
//! [`EXIT_BUTTON_ID`], the [`CANCEL_BUTTON_ID`] (there only while a login is on its way) and the text
//! [`SERVER_NAME_ID`].
//!
//! Different from the old client: what it says stands on the screen instead of in a window over it, and the choice of the
//! language and the web links are not there.

use hyunasf_ui::{InputRule, InterfaceEvent, ListRow, ScreenHandle, ScreenRole};

use anyhow::Result;

use super::ThemedScreen;
use crate::game::channel_status::ChannelState;
use crate::game::network::Credentials;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "login";
pub const ACCOUNT_ID: &str = "account";
pub const PASSWORD_ID: &str = "password";
pub const LOGIN_BUTTON_ID: &str = "login-button";
pub const CANCEL_BUTTON_ID: &str = "cancel-button";
pub const EXIT_BUTTON_ID: &str = "exit-button";
pub const SERVER_NAME_ID: &str = "server-name";
/// What the player is told: why a login failed, what is missing. It has the class [`PROBLEM_CLASS`] when something is wrong.
pub const NOTICE_ID: &str = "notice";
pub const PROBLEM_CLASS: &str = "problem";
/// The list of the channels; a row is a button.
pub const CHANNELS_ID: &str = "channels";
pub const CHANNEL_TEMPLATE: &str = "channel";
/// On the row of the channel a login goes to.
pub const CHOSEN_CLASS: &str = "chosen";
pub const OPEN_CLASS: &str = "open";
pub const CLOSED_CLASS: &str = "closed";
/// The texts of a channel's row: whether it is open, and how fast it answered (empty unless it did).
pub const STATE_CLASS: &str = "state";
pub const DELAY_CLASS: &str = "delay";
/// The list of the places for saved accounts, always all of them.
pub const SAVED_ACCOUNTS_ID: &str = "saved-accounts";
pub const SAVED_ACCOUNT_TEMPLATE: &str = "saved-account";
pub const FREE_PLACE_TEMPLATE: &str = "free-place";
/// The buttons of a saved account's row: log in with it, and delete it.
pub const USE_CLASS: &str = "use-account";
pub const DELETE_CLASS: &str = "delete-account";
/// The button of a free place's row: save what is typed there.
pub const SAVE_CLASS: &str = "save-account";
/// The text with the channel's or the account's name, and the one with the key that logs in with the account.
pub const NAME_CLASS: &str = "name";
pub const KEY_CLASS: &str = "key";

/// Longest account name and password the login packets carry (`LOGIN_MAX_LEN`, `PASSWD_MAX_LEN`).
const ACCOUNT_RULE: InputRule = InputRule { maximum_length: 30, digits_only: false, is_secret: false };
const PASSWORD_RULE: InputRule = InputRule { maximum_length: 16, digits_only: false, is_secret: true };
/// So many saved accounts have a key of their own (F1 ... F4, as in the old client).
pub const ACCOUNT_KEY_COUNT: usize = 4;

const NO_ACCOUNT_TYPED_KEY: &str = "LOGIN_INPUT_ID";
const NO_PASSWORD_TYPED_KEY: &str = "LOGIN_INPUT_PASSWORD";
const NOTHING_TO_SAVE_KEY: &str = "LOGIN_ACCOUNT_SAVE";
const NO_SAVED_ACCOUNT_KEY: &str = "LOGIN_ACCOUNT_N_S";
const CONNECTING_KEY: &str = "LOGIN_CONNETING";
const UNKNOWN_STATE_TEXT: &str = "Bakılıyor…";
const OPEN_STATE_TEXT: &str = "Açık";
const CLOSED_STATE_TEXT: &str = "Kapalı";

/// What the user asks for on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginRequest {
    LogIn(Credentials),
    /// Log in with the account saved in this place.
    LogInWithSaved { place: usize },
    CancelLogin,
    ChooseChannel { index: usize },
    /// Save this account in this place, which is free.
    SaveAccount { place: usize, account: Credentials },
    DeleteAccount { place: usize },
    Exit,
}

/// Something the player is told.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Notice {
    text: String,
    is_problem: bool,
}

pub struct LoginScreen {
    handle: ScreenHandle,
    server_name: String,
    /// Name and state of every channel.
    channels: Vec<(String, ChannelState)>,
    chosen_channel: usize,
    /// The account name in every place for a saved account.
    saved_logins: Vec<Option<String>>,
    notice: Notice,
    is_connecting: bool,
    /// What is typed, as of the last [`Self::remember_typed`]: another theme's inputs start out with it.
    typed_account: String,
    typed_password: String,
}

impl LoginScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![ACCOUNT_ID, PASSWORD_ID, LOGIN_BUTTON_ID, NOTICE_ID, CHANNELS_ID, SAVED_ACCOUNTS_ID] }
    }

    /// Reads the screen from the theme in use, with the keyboard in its first input.
    pub fn open(host: &mut InterfaceHost, server_name: String, channel_names: Vec<String>, chosen_channel: usize) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let channels = channel_names.into_iter().map(|name| (name, ChannelState::default())).collect();
        let screen = Self { handle, server_name, channels, chosen_channel, saved_logins: Vec::new(), notice: Notice::default(), is_connecting: false, typed_account: String::new(), typed_password: String::new() };
        screen.refresh(host);
        screen.take_keyboard(host);
        Ok(screen)
    }

    pub fn set_shown(&self, host: &mut InterfaceHost, is_shown: bool) {
        host.desktop.set_shown(self.handle, is_shown);
    }

    pub fn chosen_channel(&self) -> usize {
        self.chosen_channel
    }

    /// Gives the keyboard to the input that still has to be filled in, unless one has it.
    pub fn take_keyboard(&self, host: &mut InterfaceHost) {
        if !host.desktop.holds_keyboard() {
            host.desktop.focus_input(self.handle, if self.typed_account.is_empty() { ACCOUNT_ID } else { PASSWORD_ID });
        }
    }

    /// Keeps what is typed; called every frame, for the inputs are gone once the theme changes.
    pub fn remember_typed(&mut self, host: &InterfaceHost) {
        let Some(view) = host.desktop.view(self.handle) else { return };
        for (kept, id) in [(&mut self.typed_account, ACCOUNT_ID), (&mut self.typed_password, PASSWORD_ID)] {
            let typed = view.text(id).unwrap_or_default();
            if kept != typed {
                typed.clone_into(kept);
            }
        }
    }

    pub fn set_channel_state(&mut self, host: &mut InterfaceHost, index: usize, state: ChannelState) {
        if let Some((_, known)) = self.channels.get_mut(index) {
            *known = state;
            self.show_channels(host);
        }
    }

    pub fn choose_channel(&mut self, host: &mut InterfaceHost, index: usize) {
        self.chosen_channel = index;
        self.show_channels(host);
    }

    pub fn show_saved_accounts<'accounts>(&mut self, host: &mut InterfaceHost, logins: impl Iterator<Item = Option<&'accounts str>>) {
        self.saved_logins = logins.map(|login| login.map(str::to_owned)).collect();
        self.show_places(host);
    }

    /// A login is on its way: until it is over the screen takes nothing but its cancelling.
    pub fn login_began(&mut self, host: &mut InterfaceHost) {
        self.is_connecting = true;
        self.notice = Notice { text: host.texts().get(CONNECTING_KEY).unwrap_or(CONNECTING_KEY).to_owned(), is_problem: false };
        self.show_progress(host);
    }

    /// The login or the whole session is over; `problem` says why unless the player ended it.
    pub fn login_ended(&mut self, host: &mut InterfaceHost, problem: Option<String>) {
        self.is_connecting = false;
        self.notice = Notice { is_problem: problem.is_some(), text: problem.unwrap_or_default() };
        self.show_progress(host);
        self.take_keyboard(host);
    }

    pub fn tell(&mut self, host: &mut InterfaceHost, text: String, is_problem: bool) {
        self.notice = Notice { text, is_problem };
        self.show_progress(host);
    }

    fn tell_problem(&mut self, host: &mut InterfaceHost, text_key: &str) {
        let text = host.texts().get(text_key).unwrap_or(text_key).to_owned();
        self.tell(host, text, true);
    }

    /// The account in the inputs. With one of them empty the player is told and gets the keyboard there.
    fn typed_credentials(&mut self, host: &mut InterfaceHost, account_missing_key: &str, password_missing_key: &str) -> Option<Credentials> {
        self.remember_typed(host);
        let (missing_key, input_id) = if self.typed_account.is_empty() {
            (account_missing_key, ACCOUNT_ID)
        } else if self.typed_password.is_empty() {
            (password_missing_key, PASSWORD_ID)
        } else {
            return Some(Credentials { login: self.typed_account.clone(), password: self.typed_password.clone() });
        };
        self.tell_problem(host, missing_key);
        host.desktop.focus_input(self.handle, input_id);
        None
    }

    fn log_in(&mut self, host: &mut InterfaceHost) -> Option<LoginRequest> {
        self.typed_credentials(host, NO_ACCOUNT_TYPED_KEY, NO_PASSWORD_TYPED_KEY).map(LoginRequest::LogIn)
    }

    /// What the key of a saved account asks for (the first place has F1).
    pub fn saved_account_key_pressed(&mut self, host: &mut InterfaceHost, place: usize) -> Option<LoginRequest> {
        if self.is_connecting {
            return None;
        }
        if self.saved_logins.get(place).is_some_and(Option::is_some) {
            return Some(LoginRequest::LogInWithSaved { place });
        }
        self.tell_problem(host, NO_SAVED_ACCOUNT_KEY);
        None
    }

    /// What the Escape key asks for: a login on its way is cancelled, the screen itself stays.
    pub fn escape_pressed(&self) -> Option<LoginRequest> {
        self.is_connecting.then_some(LoginRequest::CancelLogin)
    }

    /// The channel `steps` further down the list, around its ends.
    pub fn step_channel(&self, steps: isize) -> Option<LoginRequest> {
        let count = isize::try_from(self.channels.len()).ok().filter(|count| *count > 0 && !self.is_connecting)?;
        usize::try_from((self.chosen_channel as isize + steps).rem_euclid(count)).ok().map(|index| LoginRequest::ChooseChannel { index })
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<LoginRequest> {
        match event {
            InterfaceEvent::InputAccepted { screen, input } if *screen == self.handle && !self.is_connecting => {
                self.remember_typed(host);
                if host.desktop.view(self.handle)?.id_of(*input)? == ACCOUNT_ID && self.typed_password.is_empty() {
                    host.desktop.focus_input(self.handle, PASSWORD_ID);
                    return None;
                }
                self.log_in(host)
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let view = host.desktop.view(self.handle)?;
                match view.id_of(*button) {
                    Some(EXIT_BUTTON_ID) => return Some(LoginRequest::Exit),
                    Some(CANCEL_BUTTON_ID) => return self.escape_pressed(),
                    _ if self.is_connecting => return None,
                    Some(LOGIN_BUTTON_ID) => return self.log_in(host),
                    _ => {}
                }
                let (list_id, row_number) = view.list_row_of(*button)?;
                if list_id == CHANNELS_ID {
                    return Some(LoginRequest::ChooseChannel { index: row_number });
                }
                if view.is_inside_class(*button, DELETE_CLASS) {
                    return Some(LoginRequest::DeleteAccount { place: row_number });
                }
                if view.is_inside_class(*button, USE_CLASS) {
                    return Some(LoginRequest::LogInWithSaved { place: row_number });
                }
                if !view.is_inside_class(*button, SAVE_CLASS) {
                    return None;
                }
                self.typed_credentials(host, NOTHING_TO_SAVE_KEY, NOTHING_TO_SAVE_KEY).map(|account| LoginRequest::SaveAccount { place: row_number, account })
            }
            _ => None,
        }
    }

    /// What the screen shows, in one line for runs without a window. The password stays out of it.
    pub fn summary(&self) -> String {
        let channels: Vec<String> = self.channels.iter().enumerate().map(|(index, (name, state))| format!("{}{name}: {}", if index == self.chosen_channel { "*" } else { "" }, state_text(*state))).collect();
        let saved_count = self.saved_logins.iter().flatten().count();
        format!("{} · {} kayıtlı hesap · {}{}", channels.join(", "), saved_count, if self.is_connecting { "bağlanıyor · " } else { "" }, if self.notice.text.is_empty() { "bildirim yok".to_owned() } else { format!("bildirim: {}", self.notice.text) })
    }

    fn show_channels(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let rows = self.channels.iter().enumerate().map(|(index, (name, state))| {
            let delay = if let ChannelState::Open { delay } = state { format!("{} ms", delay.as_millis().max(1)) } else { String::new() };
            ListRow::new(CHANNEL_TEMPLATE)
                .with_text(NAME_CLASS, name.clone())
                .with_text(STATE_CLASS, state_text(*state))
                .with_text(DELAY_CLASS, delay)
                .with_class(OPEN_CLASS, matches!(state, ChannelState::Open { .. }))
                .with_class(CLOSED_CLASS, *state == ChannelState::Closed)
                .with_class(CHOSEN_CLASS, index == self.chosen_channel)
        });
        view.set_list_rows(CHANNELS_ID, rows.collect());
    }

    fn show_places(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let rows = self.saved_logins.iter().enumerate().map(|(place, login)| {
            let key = if place < ACCOUNT_KEY_COUNT { format!("F{}", place + 1) } else { String::new() };
            match login {
                Some(login) => ListRow::new(SAVED_ACCOUNT_TEMPLATE).with_text(NAME_CLASS, login.clone()).with_text(KEY_CLASS, key),
                None => ListRow::new(FREE_PLACE_TEMPLATE).with_text(KEY_CLASS, key),
            }
        });
        view.set_list_rows(SAVED_ACCOUNTS_ID, rows.collect());
    }

    fn show_progress(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_text(NOTICE_ID, self.notice.text.clone());
        view.set_class(NOTICE_ID, PROBLEM_CLASS, self.notice.is_problem);
        view.set_disabled(LOGIN_BUTTON_ID, self.is_connecting);
        view.set_hidden(CANCEL_BUTTON_ID, !self.is_connecting);
    }
}

fn state_text(state: ChannelState) -> &'static str {
    match state {
        ChannelState::Unknown => UNKNOWN_STATE_TEXT,
        ChannelState::Open { .. } => OPEN_STATE_TEXT,
        ChannelState::Closed => CLOSED_STATE_TEXT,
    }
}

impl ThemedScreen for LoginScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_input_rule(ACCOUNT_ID, ACCOUNT_RULE);
            view.set_input_rule(PASSWORD_ID, PASSWORD_RULE);
            view.set_text(ACCOUNT_ID, self.typed_account.clone());
            view.set_text(PASSWORD_ID, self.typed_password.clone());
            view.set_text(SERVER_NAME_ID, self.server_name.clone());
        }
        self.show_channels(host);
        self.show_places(host);
        self.show_progress(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/login_screen.rs"]
mod tests;
