//! The target board at the top of the screen: whom the played character has selected and how much health it has
//! left.
//!
//! This is the old client's `uitarget.py` (`TargetBoard`), as far as the client has what its parts show: the name
//! line, the health gauge with its two texts, the button that lets go of the target and, for a selected player,
//! the buttons that open a whisper to that player, ask it for a trade, invite it into the party (or whatever else there is
//! to do about parties with it: [`PartyChoice`]) and that allow it to show emotions for two with the played character
//! (`emoButton`). The board is there only
//! while somebody is selected. Until the server tells the health of the selected one (it tells it for monsters and
//! stones, after the first hit), the gauge is hidden and the board carries no [`WITH_HEALTH_CLASS`]: the old
//! client centres the name then and moves it to the left once the gauge appears, and a theme can do the same.
//!
//! Below the board stand the elements of the selected monster, strongest first (`ShowElementImg` of the Owsap v6.2.6
//! client, which this one follows here by the user's decision of 2026-12-27; the old client has no such pictures). The
//! tooltip of a picture names its element.
//!
//! The board changes nothing by itself: a button comes back as a [`TargetRequest`].
//!
//! Not here yet: the other buttons below the board for a selected player (duel, guild, ...), the
//! monster information window and its button.

use anyhow::Result;
use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_assets::formats::monster_names::MonsterStanding;
use hyunasf_ui::{InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use super::money_screen::grouped_amount;
use crate::game::party::PartyChoice;
use crate::game::monster_elements::{ELEMENT_COUNT, MonsterElement};
use crate::game::world_state::TargetHealth;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "target";

/// The screen's outermost part; it carries [`WITH_HEALTH_CLASS`].
const BOARD_ID: &str = "target-board";
/// The line that says who is selected.
const NAME_ID: &str = "name";
/// Lets go of the target.
const CLOSE_BUTTON_ID: &str = "close-button";
/// The health gauge with everything that belongs to it, shown once the health is known; a theme may leave any of
/// these out. `hp-gauge` is the part that is as full as the health, `hp-percent` and `hp-amount` say it in words.
const HEALTH_BOARD_ID: &str = "hp-gauge-board";
const HEALTH_GAUGE_ID: &str = "hp-gauge";
const HEALTH_PERCENT_ID: &str = "hp-percent";
const HEALTH_AMOUNT_ID: &str = "hp-amount";
/// Allows the selected player to show emotions for two with the played character; shown for players only. A
/// theme may leave it out.
const EMOTION_ALLOW_BUTTON_ID: &str = "emotion-allow-button";
/// Opens the window for whispering to the selected player; shown for players only. A theme may leave it out.
const WHISPER_BUTTON_ID: &str = "whisper-button";
/// Opens a trade with the selected player; shown for players only. A theme may leave it out.
const TRADE_BUTTON_ID: &str = "trade-button";
/// What there is to do about parties with the selected player; at most one of them is shown. A theme may leave them out.
const PARTY_INVITE_BUTTON_ID: &str = "party-invite-button";
const PARTY_REQUEST_BUTTON_ID: &str = "party-request-button";
const PARTY_LEAVE_BUTTON_ID: &str = "party-leave-button";
const PARTY_EXPEL_BUTTON_ID: &str = "party-expel-button";
/// The row of the element pictures, hidden when there are none; a theme may leave it out.
const ELEMENT_ROW_ID: &str = "element-icons";
/// The places for the pictures of the elements, first place first: as many are shown as the monster has elements, each
/// with the class of its element ([`MonsterElement::class_name`]). A theme may leave them out.
const ELEMENT_ICON_IDS: [&str; ELEMENT_COUNT] = ["element-icon-1", "element-icon-2", "element-icon-3", "element-icon-4", "element-icon-5", "element-icon-6"];
/// The tooltip of each of these pictures, which names the element. A theme may leave them out.
const ELEMENT_TOOLTIP_IDS: [&str; ELEMENT_COUNT] = ["element-tooltip-1", "element-tooltip-2", "element-tooltip-3", "element-tooltip-4", "element-tooltip-5", "element-tooltip-6"];
/// On the board while the health of the selected one is known.
pub const WITH_HEALTH_CLASS: &str = "with-health";

/// The interface texts that name a monster's rank, weakest first (`TargetBoard.GRADE_NAME`; the ranks are the
/// monster table's `bRank`).
const RANK_TEXT_KEYS: [&str; 6] = ["TARGET_LEVEL_PAWN", "TARGET_LEVEL_S_PAWN", "TARGET_LEVEL_KNIGHT", "TARGET_LEVEL_S_KNIGHT", "TARGET_LEVEL_BOSS", "TARGET_LEVEL_KING"];

/// The name line of a selected monster or stone, as the old client writes it (`SetEnemyVID`): its level and its
/// rank in front of its name, each only when known. `standing` is `None` for a monster the client's table does
/// not list.
pub fn monster_title(name: &str, standing: Option<MonsterStanding>, texts: &InterfaceTexts) -> String {
    let mut title = String::new();
    if let Some(standing) = standing {
        title.push_str(&format!("Lv.{} ", standing.level));
        if let Some(rank_name) = RANK_TEXT_KEYS.get(usize::from(standing.rank)).and_then(|key| texts.get(key)) {
            title.push_str(&format!("({rank_name}) "));
        }
    }
    title + name
}

/// The name line of a selected player (`SetTargetName` with a level). The old client adds the name of the
/// player's empire in brackets; the client does not keep the empire of the players it sees yet.
pub fn player_title(name: &str, level: u32) -> String {
    format!("Lv.{level} {name}")
}

/// What the target board shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownTarget {
    /// The whole name line ([`monster_title`], [`player_title`]).
    pub title: String,
    /// `None` until the server has told it.
    pub health: Option<TargetHealth>,
    /// The elements of the selected monster in the order they are shown in; none for a player and until the server
    /// has told them.
    pub elements: Vec<MonsterElement>,
    /// The selected one is another player: it can be allowed to show emotions for two with the played character.
    pub can_allow_emotion: bool,
    /// The name of the selected one when it is another player, who can be whispered to.
    pub player_name: Option<String>,
    /// What the board offers about parties for a selected player.
    pub party_choice: Option<PartyChoice>,
}

/// What the user asks for on the target board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetRequest {
    /// Let go of the selected one.
    ClearTarget,
    /// Allow the selected player to show emotions for two with the played character (`__OnEmotionAllow`).
    AllowEmotion,
    /// Open the window for whispering to the selected player.
    Whisper { name: String },
    /// Trade with the selected player (`OnExchange`).
    Trade,
    /// Invite the selected player into the party, leave the one it leads, ... (`OnPartyInvite`, `OnPartyExit`,
    /// `OnPartyRemove`, `__OnRequestParty`).
    Party(PartyChoice),
}

/// The button that stands for `choice`.
fn party_button_id(choice: PartyChoice) -> &'static str {
    match choice {
        PartyChoice::Invite => PARTY_INVITE_BUTTON_ID,
        PartyChoice::AskToJoin => PARTY_REQUEST_BUTTON_ID,
        PartyChoice::Leave => PARTY_LEAVE_BUTTON_ID,
        PartyChoice::Expel { .. } => PARTY_EXPEL_BUTTON_ID,
    }
}

/// How full the gauge of this health is, from 0 to 1.
pub fn health_share(health: TargetHealth) -> f32 {
    f32::from(health.percent.min(100)) / 100.0
}

/// The health in hit points, as the old client writes it under the gauge (`HP: 1.250/4.000`).
pub fn health_amount_text(health: TargetHealth) -> String {
    format!("HP: {}/{}", grouped_amount(i64::from(health.hit_points)), grouped_amount(i64::from(health.maximum_hit_points)))
}

pub struct TargetScreen {
    handle: ScreenHandle,
    /// Who is selected; `None` hides the board.
    shown: Option<ShownTarget>,
}

impl TargetScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: vec![BOARD_ID, NAME_ID, CLOSE_BUTTON_ID] }
    }

    /// Reads the screen from the theme in use; it starts hidden. It is a fixture: it does not come to the front
    /// and the Escape key does not close it (the key lets go of the target, and the board goes with it).
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, shown: None };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// What the board shows right now, if anybody is selected.
    pub fn shown(&self) -> Option<&ShownTarget> {
        self.shown.as_ref()
    }

    /// Shows the selected one, or hides the board when nobody is selected.
    pub fn set_target(&mut self, host: &mut InterfaceHost, shown: Option<ShownTarget>) {
        if self.shown != shown {
            self.shown = shown;
            self.refresh(host);
        }
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it,
    /// if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<TargetRequest> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let view = host.desktop.view((*screen == self.handle).then_some(self.handle)?)?;
        match view.id_of(*button)? {
            CLOSE_BUTTON_ID => Some(TargetRequest::ClearTarget),
            EMOTION_ALLOW_BUTTON_ID => Some(TargetRequest::AllowEmotion),
            TRADE_BUTTON_ID => self.shown.as_ref()?.player_name.as_ref().map(|_| TargetRequest::Trade),
            WHISPER_BUTTON_ID => Some(TargetRequest::Whisper { name: self.shown.as_ref()?.player_name.clone()? }),
            button_id => self.shown.as_ref()?.party_choice.filter(|choice| party_button_id(*choice) == button_id).map(TargetRequest::Party),
        }
    }
}

impl ThemedScreen for TargetScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, self.shown.is_some());
        let Some(shown) = &self.shown else { return };
        let element_names: Vec<String> = shown.elements.iter().map(|element| host.texts().get(element.name_key()).unwrap_or(element.display_name()).to_owned()).collect();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        view.set_text(NAME_ID, shown.title.clone());
        view.set_class(BOARD_ID, WITH_HEALTH_CLASS, shown.health.is_some());
        view.set_hidden(HEALTH_BOARD_ID, shown.health.is_none());
        view.set_hidden(EMOTION_ALLOW_BUTTON_ID, !shown.can_allow_emotion);
        view.set_hidden(WHISPER_BUTTON_ID, shown.player_name.is_none());
        view.set_hidden(TRADE_BUTTON_ID, shown.player_name.is_none());
        for button_id in [PARTY_INVITE_BUTTON_ID, PARTY_REQUEST_BUTTON_ID, PARTY_LEAVE_BUTTON_ID, PARTY_EXPEL_BUTTON_ID] {
            view.set_hidden(button_id, shown.party_choice.map(party_button_id) != Some(button_id));
        }
        view.set_hidden(ELEMENT_ROW_ID, shown.elements.is_empty());
        for (place, icon_id) in ELEMENT_ICON_IDS.into_iter().enumerate() {
            let shown_element = shown.elements.get(place).copied();
            view.set_hidden(icon_id, shown_element.is_none());
            for element in MonsterElement::ALL {
                view.set_class(icon_id, element.class_name(), shown_element == Some(element));
            }
        }
        for (tooltip_id, name) in ELEMENT_TOOLTIP_IDS.into_iter().zip(element_names) {
            view.set_text(tooltip_id, name);
        }
        if let Some(health) = shown.health {
            view.set_filled_share(HEALTH_GAUGE_ID, health_share(health));
            view.set_text(HEALTH_PERCENT_ID, format!("{}%", health.percent));
            view.set_text(HEALTH_AMOUNT_ID, health_amount_text(health));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/target_screen.rs"]
mod tests;
