//! The character selection: the places for characters of the account, what is known about the chosen one, and the ways on
//! from here: into the game, back to the login screen, or a character deleted for good (`introselect.py`
//! `SelectCharacterWindow`, layout `root/uiscript/selectcharacterwindow.py`).
//!
//! What a theme has to give it: the list [`CHARACTERS_ID`] with the row templates [`CHARACTER_TEMPLATE`] and
//! [`FREE_SLOT_TEMPLATE`], the texts [`NAME_ID`], [`LEVEL_ID`] and [`NOTICE_ID`], the [`START_BUTTON_ID`], the
//! [`DELETE_BUTTON_ID`], and the [`DELETE_PANEL_ID`] with the input [`DELETE_CODE_ID`] and the buttons [`DELETE_ACCEPT_ID`]
//! and [`DELETE_CANCEL_ID`]. It may also have a part that shows the character itself (style `content`:
//! [`PREVIEW_CONTENT_NAME`], id [`PREVIEW_ID`]), the [`DETAILS_ID`] (hidden for a free place), the texts [`JOB_ID`],
//! [`GUILD_ID`], [`PLAY_TIME_ID`], [`EMPIRE_ID`] and [`DELETE_QUESTION_ID`], a text and a gauge for each of [`STATISTICS`],
//! and the [`EXIT_BUTTON_ID`].
//!
//! Different from the old client: what it says stands on the screen instead of in a window over it, the arrow keys go
//! around all four places, and an account without a character gets the screen, too. Characters are not made here yet.

use anyhow::Result;
use hyunasf_client::session::CharacterSummary;
use hyunasf_ui::{InputRule, InterfaceEvent, InterfaceSurface, ListRow, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use crate::game::network::DeletionCode;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "character-select";
/// The list of the places, always all of them; a row is a button.
pub const CHARACTERS_ID: &str = "characters";
pub const CHARACTER_TEMPLATE: &str = "character";
pub const FREE_SLOT_TEMPLATE: &str = "free-slot";
/// On the row of the chosen place.
pub const CHOSEN_CLASS: &str = "chosen";
/// On a character's row: the race (`race-0` ... `race-8`), for its portrait.
const RACE_CLASSES: [&str; 9] = ["race-0", "race-1", "race-2", "race-3", "race-4", "race-5", "race-6", "race-7", "race-8"];
/// The texts of a row: the name and the level of the character, and the key that chooses the place.
pub const ROW_NAME_CLASS: &str = "name";
pub const ROW_LEVEL_CLASS: &str = "level";
pub const ROW_KEY_CLASS: &str = "key";
/// The part of the theme the game draws the chosen character in, and the content that part asks for.
pub const PREVIEW_ID: &str = "character-preview";
pub const PREVIEW_CONTENT_NAME: &str = "character-preview";
/// What is known about the chosen character.
pub const DETAILS_ID: &str = "details";
pub const NAME_ID: &str = "name";
pub const LEVEL_ID: &str = "level";
pub const JOB_ID: &str = "job";
pub const GUILD_ID: &str = "guild";
pub const PLAY_TIME_ID: &str = "play-time";
/// The empire's name; it has one of [`EMPIRE_CLASSES`], for the flag.
pub const EMPIRE_ID: &str = "empire";
const EMPIRE_CLASSES: [&str; 3] = ["empire-1", "empire-2", "empire-3"];
pub const START_BUTTON_ID: &str = "start-button";
pub const DELETE_BUTTON_ID: &str = "delete-button";
/// Back to the login screen.
pub const EXIT_BUTTON_ID: &str = "exit-button";
/// What the player is told. It has the class [`TOLD_CLASS`] while there is something, for a theme that puts a ground under
/// it, and [`PROBLEM_CLASS`] when something is wrong.
pub const NOTICE_ID: &str = "notice";
pub const TOLD_CLASS: &str = "told";
pub const PROBLEM_CLASS: &str = "problem";
/// The question before a character is deleted; there only while it is asked.
pub const DELETE_PANEL_ID: &str = "delete-panel";
pub const DELETE_QUESTION_ID: &str = "delete-question";
pub const DELETE_CODE_ID: &str = "delete-code";
pub const DELETE_ACCEPT_ID: &str = "delete-accept";
pub const DELETE_CANCEL_ID: &str = "delete-cancel";

/// The ids of a statistic's number and of the gauge that shows it.
pub const STATISTICS: [(&str, &str); 4] = [("vitality", "vitality-gauge"), ("intelligence", "intelligence-gauge"), ("strength", "strength-gauge"), ("dexterity", "dexterity-gauge")];
/// A statistic with this value fills its gauge (`introselect.py`: `float(hth) / 90.0`).
const FULL_STATISTIC: f32 = 90.0;

/// So many characters the screen has a place for (`introselect.py` `SLOT_COUNT`; the server could keep one more).
pub const PLACE_COUNT: usize = 4;
/// The code is the last characters of the account's social id (`PlayerDelete::private_code`, one byte ends it).
const DELETE_CODE_RULE: InputRule = InputRule { maximum_length: 7, digits_only: false, is_secret: true };

const EMPIRE_NAME_KEYS: [&str; 3] = ["EMPIRE_A", "EMPIRE_B", "EMPIRE_C"];
const NO_GUILD_KEY: &str = "SELECT_NO_GUILD";
const DELETED_KEY: &str = "SELECT_DELETED";
const DELETING_KEY: &str = "SELECT_DELEING";
const FREE_PLACE_TEXT: &str = "Bu yer boş. Karakter oluşturma ekranı henüz yapılmadı.";
const NO_CODE_TEXT: &str = "Karakteri silmek için silme kodunu yaz.";
/// The server gives the same answer to a wrong code and to a level it does not delete.
const DELETE_REFUSED_TEXT: &str = "Karakter silinmedi: silme kodu yanlış ya da seviyesi silmeye uygun değil.";

/// What the user asks for on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharacterSelectRequest {
    /// Into the game with the chosen character.
    Start,
    Delete { slot: u8, code: DeletionCode },
    Leave,
}

/// What the screen is waiting for; meanwhile it takes nothing but the way back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Occupation {
    #[default]
    None,
    /// The chosen character sets out.
    Starting,
    /// The server was asked to delete a character.
    Deleting,
}

/// Something the player is told.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Notice {
    text: String,
    is_problem: bool,
}

pub struct CharacterSelectScreen {
    handle: ScreenHandle,
    characters: Vec<CharacterSummary>,
    /// 1 to 3; 0 while the account has not chosen one.
    empire: u8,
    chosen_place: usize,
    occupation: Occupation,
    is_deletion_asked: bool,
    notice: Notice,
    /// What is typed as the code, as of the last [`Self::remember_typed`]: another theme's input starts out with it.
    typed_code: String,
}

impl CharacterSelectScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![CHARACTERS_ID, NAME_ID, LEVEL_ID, NOTICE_ID, START_BUTTON_ID, DELETE_BUTTON_ID, DELETE_PANEL_ID, DELETE_CODE_ID, DELETE_ACCEPT_ID, DELETE_CANCEL_ID] }
    }

    /// Reads the screen from the theme in use; it is not shown yet.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, characters: Vec::new(), empire: 0, chosen_place: 0, occupation: Occupation::None, is_deletion_asked: false, notice: Notice::default(), typed_code: String::new() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn set_shown(&self, host: &mut InterfaceHost, is_shown: bool) {
        host.desktop.set_shown(self.handle, is_shown);
    }

    /// Takes in the characters of the account; the first of them is chosen.
    pub fn show_characters(&mut self, host: &mut InterfaceHost, characters: Vec<CharacterSummary>, empire: u8) {
        self.chosen_place = characters.iter().map(|character| usize::from(character.slot)).filter(|place| *place < PLACE_COUNT).min().unwrap_or_default();
        (self.characters, self.empire) = (characters, empire);
        (self.occupation, self.is_deletion_asked) = (Occupation::None, false);
        self.typed_code.clear();
        self.notice = self.notice_of_place();
        self.refresh(host);
    }

    fn character_at(&self, place: usize) -> Option<&CharacterSummary> {
        self.characters.iter().find(|character| usize::from(character.slot) == place)
    }

    /// The character in the chosen place.
    pub fn chosen_character(&self) -> Option<&CharacterSummary> {
        self.character_at(self.chosen_place)
    }

    /// Whether the chosen character sets out for the game.
    pub fn is_starting(&self) -> bool {
        self.occupation == Occupation::Starting
    }

    fn notice_of_place(&self) -> Notice {
        Notice { text: if self.chosen_character().is_none() { FREE_PLACE_TEXT.to_owned() } else { String::new() }, is_problem: false }
    }

    /// Chooses a place, a free one too. While the screen is busy, or asks about a deletion, the choice stays.
    pub fn choose_place(&mut self, host: &mut InterfaceHost, place: usize) {
        if place >= PLACE_COUNT || self.occupation != Occupation::None || self.is_deletion_asked {
            return;
        }
        self.chosen_place = place;
        self.notice = self.notice_of_place();
        self.refresh(host);
    }

    /// Chooses the place `steps` further on, around the ends.
    pub fn step_place(&mut self, host: &mut InterfaceHost, steps: isize) {
        self.choose_place(host, (self.chosen_place as isize + steps).rem_euclid(PLACE_COUNT as isize) as usize);
    }

    /// The way into the game with the chosen character. The screen is busy from then on.
    pub fn start(&mut self, host: &mut InterfaceHost) -> Option<CharacterSelectRequest> {
        if self.occupation != Occupation::None || self.is_deletion_asked || self.chosen_character().is_none() {
            return None;
        }
        self.occupation = Occupation::Starting;
        self.show_state(host);
        Some(CharacterSelectRequest::Start)
    }

    fn ask_deletion(&mut self, host: &mut InterfaceHost) {
        if self.occupation == Occupation::None && self.chosen_character().is_some() {
            self.is_deletion_asked = true;
            self.notice = Notice::default();
            self.forget_code(host);
            self.show_state(host);
            host.desktop.focus_input(self.handle, DELETE_CODE_ID);
        }
    }

    fn close_deletion(&mut self, host: &mut InterfaceHost) {
        self.is_deletion_asked = false;
        self.forget_code(host);
        host.desktop.release_keyboard(self.handle);
        self.show_state(host);
    }

    fn forget_code(&mut self, host: &mut InterfaceHost) {
        self.typed_code.clear();
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_text(DELETE_CODE_ID, "");
        }
    }

    fn accept_deletion(&mut self, host: &mut InterfaceHost) -> Option<CharacterSelectRequest> {
        self.remember_typed(host);
        let slot = self.chosen_character().filter(|_| self.is_deletion_asked)?.slot;
        if self.typed_code.is_empty() {
            self.tell(host, NO_CODE_TEXT.to_owned(), true);
            host.desktop.focus_input(self.handle, DELETE_CODE_ID);
            return None;
        }
        let code = DeletionCode(self.typed_code.clone());
        self.occupation = Occupation::Deleting;
        self.notice = Notice { text: host.texts().get(DELETING_KEY).unwrap_or(DELETING_KEY).to_owned(), is_problem: false };
        self.close_deletion(host);
        Some(CharacterSelectRequest::Delete { slot, code })
    }

    /// The server answered: the character in `slot` is gone, or it stays.
    pub fn deletion_answered(&mut self, host: &mut InterfaceHost, slot: u8, is_deleted: bool) {
        self.occupation = Occupation::None;
        if is_deleted {
            self.characters.retain(|character| character.slot != slot);
        }
        let text = if is_deleted { host.texts().get(DELETED_KEY).unwrap_or(DELETED_KEY) } else { DELETE_REFUSED_TEXT };
        self.notice = Notice { text: text.to_owned(), is_problem: !is_deleted };
        self.refresh(host);
    }

    /// The Escape key: the question about a deletion is taken back, else the way leads back to the login screen.
    pub fn escape_pressed(&mut self, host: &mut InterfaceHost) -> Option<CharacterSelectRequest> {
        if self.is_deletion_asked {
            self.take_back_deletion(host);
            return None;
        }
        Some(CharacterSelectRequest::Leave)
    }

    fn take_back_deletion(&mut self, host: &mut InterfaceHost) {
        self.notice = Notice::default();
        self.close_deletion(host);
    }

    pub fn tell(&mut self, host: &mut InterfaceHost, text: String, is_problem: bool) {
        self.notice = Notice { text, is_problem };
        self.show_state(host);
    }

    /// Keeps what is typed; called every frame, for the input is gone once the theme changes.
    pub fn remember_typed(&mut self, host: &InterfaceHost) {
        let typed = host.desktop.view(self.handle).and_then(|view| view.text(DELETE_CODE_ID)).unwrap_or_default();
        if self.typed_code != typed {
            typed.clone_into(&mut self.typed_code);
        }
    }

    /// After a change of theme: the open question gets the keyboard back.
    pub fn take_keyboard(&self, host: &mut InterfaceHost) {
        if self.is_deletion_asked && !host.desktop.holds_keyboard() {
            host.desktop.focus_input(self.handle, DELETE_CODE_ID);
        }
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<CharacterSelectRequest> {
        match event {
            InterfaceEvent::InputAccepted { screen, .. } if *screen == self.handle => self.accept_deletion(host),
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let view = host.desktop.view(self.handle)?;
                match view.id_of(*button) {
                    Some(START_BUTTON_ID) => return self.start(host),
                    Some(DELETE_BUTTON_ID) => self.ask_deletion(host),
                    Some(DELETE_ACCEPT_ID) => return self.accept_deletion(host),
                    Some(DELETE_CANCEL_ID) => self.take_back_deletion(host),
                    Some(EXIT_BUTTON_ID) => return Some(CharacterSelectRequest::Leave),
                    _ => {
                        let (_, place) = view.list_row_of(*button).filter(|(list_id, _)| *list_id == CHARACTERS_ID)?;
                        self.choose_place(host, place);
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// Width and height of the part the character is drawn in, in the part's own units (pixels at interface scale 1), as
    /// of the last layout on `surface`. `None` when the theme has none, or it has no area yet.
    pub fn preview_size(&self, host: &InterfaceHost, surface: InterfaceSurface) -> Option<[f32; 2]> {
        let view = host.desktop.view(self.handle)?;
        let rectangle = view.rectangle(view.structure().find(PREVIEW_ID)?);
        (rectangle.width > 0.0 && rectangle.height > 0.0 && surface.scale > 0.0).then(|| [rectangle.width / surface.scale, rectangle.height / surface.scale])
    }

    /// What the screen shows, in one line for runs without a window.
    pub fn summary(&self) -> String {
        let places: Vec<String> = (0..PLACE_COUNT).map(|place| format!("{}{}", if place == self.chosen_place { "*" } else { "" }, self.character_at(place).map_or_else(|| "boş".to_owned(), |character| format!("{} (seviye {})", character.name, character.level)))).collect();
        let doing = match self.occupation {
            Occupation::Starting => " · yola çıkıyor",
            Occupation::Deleting => " · siliniyor",
            Occupation::None if self.is_deletion_asked => " · silme kodu soruluyor",
            Occupation::None => "",
        };
        format!("{}{doing} · {}", places.join(", "), if self.notice.text.is_empty() { "bildirim yok".to_owned() } else { format!("bildirim: {}", self.notice.text) })
    }

    fn show_places(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let rows = (0..PLACE_COUNT).map(|place| {
            let row = match self.character_at(place) {
                Some(character) => {
                    let row = ListRow::new(CHARACTER_TEMPLATE).with_text(ROW_NAME_CLASS, character.name.clone()).with_text(ROW_LEVEL_CLASS, character.level.to_string());
                    match RACE_CLASSES.get(character.race as usize) {
                        Some(race_class) => row.with_class(*race_class, true),
                        None => row,
                    }
                }
                None => ListRow::new(FREE_SLOT_TEMPLATE),
            };
            row.with_text(ROW_KEY_CLASS, (place + 1).to_string()).with_class(CHOSEN_CLASS, place == self.chosen_place)
        });
        view.set_list_rows(CHARACTERS_ID, rows.collect());
    }

    fn show_details(&self, host: &mut InterfaceHost) {
        let translated = |key: &str| host.texts().get(key).unwrap_or(key).to_owned();
        let empire = usize::from(self.empire).checked_sub(1).filter(|empire| *empire < EMPIRE_CLASSES.len());
        let empire_name = empire.map_or_else(String::new, |empire| translated(EMPIRE_NAME_KEYS[empire]));
        let nobody = CharacterSummary::default();
        let character = self.chosen_character();
        let shown = character.unwrap_or(&nobody);
        let known = |text: String| if character.is_some() { text } else { String::new() };
        let texts = [
            (NAME_ID, shown.name.clone()),
            (LEVEL_ID, known(shown.level.to_string())),
            (JOB_ID, known(translated(job_name_key(shown.race)))),
            (GUILD_ID, known(if shown.guild_name.is_empty() { translated(NO_GUILD_KEY) } else { shown.guild_name.clone() })),
            (PLAY_TIME_ID, known(play_time_text(shown.play_minutes))),
            (EMPIRE_ID, empire_name),
        ];
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_hidden(DETAILS_ID, character.is_none());
        for (id, text) in texts {
            view.set_text(id, text);
        }
        for (number, class) in EMPIRE_CLASSES.into_iter().enumerate() {
            view.set_class(EMPIRE_ID, class, empire == Some(number));
        }
        for ((value_id, gauge_id), value) in STATISTICS.into_iter().zip([shown.vitality, shown.intelligence, shown.strength, shown.dexterity]) {
            view.set_text(value_id, known(value.to_string()));
            view.set_filled_share(gauge_id, f32::from(value) / FULL_STATISTIC);
        }
    }

    fn show_state(&self, host: &mut InterfaceHost) {
        let is_ready = self.occupation == Occupation::None && !self.is_deletion_asked && self.chosen_character().is_some();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_text(NOTICE_ID, self.notice.text.clone());
        view.set_class(NOTICE_ID, PROBLEM_CLASS, self.notice.is_problem);
        view.set_class(NOTICE_ID, TOLD_CLASS, !self.notice.text.is_empty());
        view.set_disabled(START_BUTTON_ID, !is_ready);
        view.set_disabled(DELETE_BUTTON_ID, !is_ready);
        view.set_hidden(DELETE_PANEL_ID, !self.is_deletion_asked);
        view.set_text(DELETE_QUESTION_ID, self.chosen_character().map_or_else(String::new, |character| format!("{} kalıcı olarak silinecek.", character.name)));
    }
}

/// The text key of the job of `race`: every job has a man and a woman, four numbers apart; the wolfman comes after them.
fn job_name_key(race: u32) -> &'static str {
    match race {
        0 | 4 => "JOB_WARRIOR",
        1 | 5 => "JOB_ASSASSIN",
        2 | 6 => "JOB_SURA",
        3 | 7 => "JOB_SHAMAN",
        _ => "JOB_WOLFMAN",
    }
}

/// How long a character was played, for reading: the old client writes the bare number of minutes.
fn play_time_text(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} dakika"),
        (hours, 0) => format!("{hours} saat"),
        (hours, minutes) => format!("{hours} saat {minutes} dakika"),
    }
}

impl ThemedScreen for CharacterSelectScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        if let Some(view) = host.desktop.view_mut(self.handle) {
            view.set_input_rule(DELETE_CODE_ID, DELETE_CODE_RULE);
            view.set_text(DELETE_CODE_ID, self.typed_code.clone());
        }
        self.show_places(host);
        self.show_details(host);
        self.show_state(host);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/character_select_screen.rs"]
mod tests;
