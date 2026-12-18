//! The character window: who the played character is and what its numbers are.
//!
//! This is the old client's character window (`uicharacternew.py` loads `CharacterWindow.py`; that is the one in
//! use because the client is built with `ENABLE_CONQUEROR_UI`). It has four pages: status, skills, emotions and
//! quests. The status page is this file's, the skill page is [`super::character_skill_page`]'s, the emotion
//! page is [`super::character_emotion_page`]'s, the quest page is [`super::character_quest_page`]'s.
//!
//! The status page shows the character's name and face, level and experience, the four stats with a button each
//! to spend a stat point on, and the fighting numbers ([`BattleValues`]). A click on such a button comes back as
//! a [`CharacterRequest`]; the screen itself changes nothing: the server answers with the new points.
//!
//! Looks that depend on the character are classes the screen gives its parts: the face part gets the class of the
//! character's race, the name box gets [`WITHOUT_GUILD_CLASS`] when there is no guild name next to it. The theme
//! says what those look like.

use anyhow::Result;
use hyunasf_assets::formats::motion::player_motion_table::PlayerRace;
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, ScreenView};

use super::ThemedScreen;
use super::character_emotion_page::{self, ListedEmotion};
use super::character_quest_page::{self, QuestPageRow, QuestSheet};
use super::character_skill_page::{self, SkillPageClick, SkillSheet};
use crate::game::character_status::BattleValues;
use crate::game::world_state::PlayerStatus;
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "character";

/// The buttons that choose the page and the part each one shows, in the order of [`CharacterPage::ALL`].
const PAGE_BUTTON_IDS: [&str; 4] = ["page-button-1", "page-button-2", "page-button-3", "page-button-4"];
const PAGE_PANEL_IDS: [&str; 4] = ["status-page", "skill-page", "emotion-page", "quest-page"];
/// Parts a theme may have one of per page, shown with their page: the pressed look of the page's button and the
/// title bar. A theme with one title for all pages leaves them out.
const PAGE_TAB_IDS: [&str; 4] = ["page-tab-1", "page-tab-2", "page-tab-3", "page-tab-4"];
const PAGE_TITLE_BAR_IDS: [&str; 4] = ["status-title-bar", "skill-title-bar", "emotion-title-bar", "quest-title-bar"];
/// Close buttons besides `close` (which closes its window by itself): a theme with a title bar per page has one
/// in each.
const ADDITIONAL_CLOSE_BUTTON_IDS: [&str; 3] = ["skill-close", "emotion-close", "quest-close"];

const NAME_ID: &str = "character-name";
const FACE_ID: &str = "face";
const LEVEL_ID: &str = "level";
const EXPERIENCE_ID: &str = "experience";
const REMAINING_EXPERIENCE_ID: &str = "remaining-experience";
const HIT_POINTS_ID: &str = "hit-points";
const SPELL_POINTS_ID: &str = "spell-points";
const ATTACK_ID: &str = "attack";
const DEFENCE_ID: &str = "defence";
const MAGIC_ATTACK_ID: &str = "magic-attack";
const MAGIC_DEFENCE_ID: &str = "magic-defence";
const MOVING_SPEED_ID: &str = "moving-speed";
const ATTACK_SPEED_ID: &str = "attack-speed";
const CASTING_SPEED_ID: &str = "casting-speed";
const EVADE_RATE_ID: &str = "evade-rate";
/// How many stat points are left to spend.
const STAT_POINTS_ID: &str = "stat-points";
/// The texts every theme has to show, besides the stats' own.
const VALUE_TEXT_IDS: [&str; 14] = [NAME_ID, LEVEL_ID, EXPERIENCE_ID, REMAINING_EXPERIENCE_ID, HIT_POINTS_ID, SPELL_POINTS_ID, ATTACK_ID, DEFENCE_ID, MAGIC_ATTACK_ID, MAGIC_DEFENCE_ID, MOVING_SPEED_ID, ATTACK_SPEED_ID, CASTING_SPEED_ID, EVADE_RATE_ID];

/// Parts a theme may leave out. The guild's name and its box, and the box of the character's name, which takes
/// the guild box's room while there is no guild.
const GUILD_NAME_ID: &str = "guild-name";
const GUILD_NAME_BOX_ID: &str = "guild-name-slot";
const NAME_BOX_ID: &str = "character-name-slot";
/// The class of the name box while the character is in no guild.
pub const WITHOUT_GUILD_CLASS: &str = "without-guild";
/// The label around the number of stat points left; gone while there are none.
const STAT_POINTS_LABEL_ID: &str = "stat-points-label";

/// The pages of the window, in the order of their buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CharacterPage {
    #[default]
    Status,
    Skill,
    Emotion,
    Quest,
}

impl CharacterPage {
    pub const ALL: [CharacterPage; 4] = [Self::Status, Self::Skill, Self::Emotion, Self::Quest];
}

/// A stat a character raises with stat points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterStat {
    Vitality,
    Intelligence,
    Strength,
    Dexterity,
}

impl CharacterStat {
    pub const ALL: [CharacterStat; 4] = [Self::Vitality, Self::Intelligence, Self::Strength, Self::Dexterity];

    /// The text that shows the stat's value.
    fn value_id(self) -> &'static str {
        match self {
            Self::Vitality => "vitality",
            Self::Intelligence => "intelligence",
            Self::Strength => "strength",
            Self::Dexterity => "dexterity",
        }
    }

    /// The button that spends a stat point on the stat.
    fn raise_button_id(self) -> &'static str {
        match self {
            Self::Vitality => "vitality-plus",
            Self::Intelligence => "intelligence-plus",
            Self::Strength => "strength-plus",
            Self::Dexterity => "dexterity-plus",
        }
    }

    /// The button that takes a point back from the stat; a theme may leave it out. Never shown so far: taking
    /// back needs points of its own the client is not told about yet.
    fn lower_button_id(self) -> &'static str {
        match self {
            Self::Vitality => "vitality-minus",
            Self::Intelligence => "intelligence-minus",
            Self::Strength => "strength-minus",
            Self::Dexterity => "dexterity-minus",
        }
    }

    /// The stat's name in the server's stat command (`/stat st`).
    pub fn command_word(self) -> &'static str {
        match self {
            Self::Vitality => "ht",
            Self::Intelligence => "iq",
            Self::Strength => "st",
            Self::Dexterity => "dx",
        }
    }

    fn value_in(self, status: &PlayerStatus) -> i64 {
        match self {
            Self::Vitality => status.vitality,
            Self::Intelligence => status.intelligence,
            Self::Strength => status.strength,
            Self::Dexterity => status.dexterity,
        }
    }
}

/// The class the face part gets for a character of `race`; the theme gives each its picture.
pub fn race_class(race: PlayerRace) -> &'static str {
    match race {
        PlayerRace::WarriorMale => "warrior-male",
        PlayerRace::WarriorFemale => "warrior-female",
        PlayerRace::AssassinMale => "assassin-male",
        PlayerRace::AssassinFemale => "assassin-female",
        PlayerRace::SuraMale => "sura-male",
        PlayerRace::SuraFemale => "sura-female",
        PlayerRace::ShamanMale => "shaman-male",
        PlayerRace::ShamanFemale => "shaman-female",
        PlayerRace::WolfmanMale => "wolfman-male",
    }
}

/// Experience is an unsigned 32 bit number that the points carry as a signed one (`unsigned32` in the old
/// client's script).
fn unsigned_experience(points: i64) -> i64 {
    i64::from(points as u32)
}

/// Everything the window shows about the played character.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CharacterSheet {
    pub name: String,
    /// Empty when the character is in no guild.
    pub guild_name: String,
    /// `None` for a race the client does not know: no face is chosen then.
    pub race: Option<PlayerRace>,
    pub status: PlayerStatus,
    pub battle: BattleValues,
    /// What the skill page shows.
    pub skills: SkillSheet,
    /// What the emotion page shows.
    pub emotions: Vec<ListedEmotion>,
    /// What the quest page shows.
    pub quests: QuestSheet,
}

/// What the user asks for on the character window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterRequest {
    /// Spend one stat point on this stat.
    RaiseStat(CharacterStat),
    /// Spend one skill point on the skill with this vnum.
    RaiseSkill(u32),
    /// Use the skill with this vnum.
    UseSkill(u32),
    /// Show the emotion with this number ([`crate::game::emotions`]).
    ShowEmotion(u8),
    /// Open the window of the quest the server knows by this number.
    OpenQuest(u16),
}

pub struct CharacterScreen {
    handle: ScreenHandle,
    page: CharacterPage,
    /// The skill group a character without one is looking at, counted from 0.
    looked_at_skill_group: usize,
    /// The group of the quest page that is open.
    open_quest_category: Option<u16>,
    sheet: CharacterSheet,
}

impl CharacterScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        let stat_ids = CharacterStat::ALL.into_iter().flat_map(|stat| [stat.value_id(), stat.raise_button_id()]);
        ScreenContract { screen_name: SCREEN_NAME, required_ids: PAGE_BUTTON_IDS.iter().chain(&PAGE_PANEL_IDS).chain(&VALUE_TEXT_IDS).chain(&[FACE_ID, STAT_POINTS_ID]).copied().chain(stat_ids).chain(character_skill_page::required_ids()).chain(character_emotion_page::required_ids()).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden, on its status page.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, page: CharacterPage::default(), looked_at_skill_group: 0, open_quest_category: None, sheet: CharacterSheet::default() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Shows the window when it is hidden, hides it when it is shown.
    pub fn toggle(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.is_shown(host));
    }

    /// The page that is open.
    pub fn page(&self) -> CharacterPage {
        self.page
    }

    /// Shows this character, and nothing of the one shown before.
    pub fn set_sheet(&mut self, host: &mut InterfaceHost, sheet: CharacterSheet) {
        if self.sheet != sheet {
            self.sheet = sheet;
            self.refresh(host);
        }
    }

    /// The skill the character can use that lies at `address` of the skill page (the same one a secondary click
    /// there uses); `None` when that is no such cell of this screen. Another screen asks this about a skill that
    /// was carried from here onto it (the quick slot bar).
    pub fn skill_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u32> {
        let id = host.desktop.view(self.handle).filter(|_| address.screen == self.handle).and_then(|view| view.id_of(address.slots))?;
        character_skill_page::skill_used_by(id, address.cell, &self.sheet.skills, self.looked_at_skill_group)
    }

    /// The emotion that lies at `address` of the emotion page (the same one a secondary click there shows);
    /// `None` when that is no such cell of this screen. The quick slot bar asks this about an emotion that was
    /// carried from here onto it.
    pub fn emotion_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u8> {
        let id = host.desktop.view(self.handle).filter(|_| address.screen == self.handle).and_then(|view| view.id_of(address.slots))?;
        character_emotion_page::emotion_at(id, address.cell, &self.sheet.emotions)
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it,
    /// if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<CharacterRequest> {
        if let InterfaceEvent::ItemUsed(address) = event {
            // A secondary click on a skill of the skill page or on an emotion of the emotion page.
            let used_skill = self.skill_at(host, *address).map(CharacterRequest::UseSkill);
            return used_skill.or_else(|| self.emotion_at(host, *address).map(CharacterRequest::ShowEmotion));
        }
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        if *screen != self.handle {
            return None;
        }
        // A row of the quest page: a group opens or closes, a quest asks for its window.
        match host.desktop.view(self.handle).and_then(|view| character_quest_page::row_of(view, *button, &self.sheet.quests, self.open_quest_category)) {
            Some(QuestPageRow::Category(category)) => {
                self.open_quest_category = character_quest_page::open_category_after_click(category, &self.sheet.quests, self.open_quest_category);
                self.refresh(host);
                return None;
            }
            Some(QuestPageRow::Quest(index)) => return Some(CharacterRequest::OpenQuest(index)),
            None => {}
        }
        let id = host.desktop.view(self.handle).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
        if let Some(page) = PAGE_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
            self.page = CharacterPage::ALL[page];
            self.refresh(host);
        } else if ADDITIONAL_CLOSE_BUTTON_IDS.contains(&id.as_str()) {
            host.desktop.set_shown(self.handle, false);
        }
        match character_skill_page::click_on(&id, &self.sheet.skills, self.looked_at_skill_group) {
            Some(SkillPageClick::LookAtGroup(group)) => {
                self.looked_at_skill_group = group;
                self.refresh(host);
            }
            Some(SkillPageClick::RaiseSkill(vnum)) => return Some(CharacterRequest::RaiseSkill(vnum)),
            None => {}
        }
        CharacterStat::ALL.into_iter().find(|stat| stat.raise_button_id() == id).map(CharacterRequest::RaiseStat)
    }

    /// Writes who the character is: name, guild and face.
    fn write_identity(&self, view: &mut ScreenView) {
        view.set_text(NAME_ID, self.sheet.name.clone());
        view.set_text(GUILD_NAME_ID, self.sheet.guild_name.clone());
        let is_without_guild = self.sheet.guild_name.is_empty();
        view.set_hidden(GUILD_NAME_BOX_ID, is_without_guild);
        view.set_class(NAME_BOX_ID, WITHOUT_GUILD_CLASS, is_without_guild);
        for race in PlayerRace::ALL {
            view.set_class(FACE_ID, race_class(race), self.sheet.race == Some(race));
        }
    }

    /// Writes the character's numbers (`RefreshStatus`).
    fn write_numbers(&self, view: &mut ScreenView) {
        let (status, battle) = (&self.sheet.status, &self.sheet.battle);
        view.set_text(LEVEL_ID, status.level.to_string());
        view.set_text(EXPERIENCE_ID, unsigned_experience(status.experience).to_string());
        view.set_text(REMAINING_EXPERIENCE_ID, (unsigned_experience(status.next_experience) - unsigned_experience(status.experience)).to_string());
        view.set_text(HIT_POINTS_ID, format!("{}/{}", status.hit_points, status.maximum_hit_points));
        view.set_text(SPELL_POINTS_ID, format!("{}/{}", status.spell_points, status.maximum_spell_points));
        view.set_text(ATTACK_ID, battle.attack.text());
        view.set_text(DEFENCE_ID, battle.defence.to_string());
        view.set_text(MAGIC_ATTACK_ID, battle.magic_attack.text());
        view.set_text(MAGIC_DEFENCE_ID, status.magic_defence_grade.to_string());
        view.set_text(MOVING_SPEED_ID, status.moving_speed.to_string());
        view.set_text(ATTACK_SPEED_ID, status.attack_speed.to_string());
        view.set_text(CASTING_SPEED_ID, status.casting_speed.to_string());
        view.set_text(EVADE_RATE_ID, battle.evade_rate.to_string());
        // The buttons that spend a stat point are there only while there is one to spend.
        let has_stat_points = status.stat_points > 0;
        view.set_text(STAT_POINTS_ID, status.stat_points.max(0).to_string());
        view.set_hidden(STAT_POINTS_LABEL_ID, !has_stat_points);
        for stat in CharacterStat::ALL {
            view.set_text(stat.value_id(), stat.value_in(status).to_string());
            view.set_hidden(stat.raise_button_id(), !has_stat_points);
            view.set_hidden(stat.lower_button_id(), true);
        }
    }
}

impl ThemedScreen for CharacterScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        for (index, page) in CharacterPage::ALL.into_iter().enumerate() {
            let is_open = page == self.page;
            view.set_selected(PAGE_BUTTON_IDS[index], is_open);
            for id in [PAGE_PANEL_IDS[index], PAGE_TAB_IDS[index], PAGE_TITLE_BAR_IDS[index]] {
                view.set_hidden(id, !is_open);
            }
        }
        self.write_identity(view);
        self.write_numbers(view);
        character_skill_page::write(view, &self.sheet.skills, self.looked_at_skill_group);
        character_emotion_page::write(view, &self.sheet.emotions);
        character_quest_page::write(view, &self.sheet.quests, self.open_quest_category);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/character_screen.rs"]
mod tests;
