//! The quest page of the character window ([`super::character_screen`]): the quests of the played character,
//! sorted into the groups of the quest list.
//!
//! This is the quest part of the old client's `uicharacternew.py` (built with `ENABLE_QUEST_RENEWAL`:
//! `__LoadQuestCategory`, `LoadCategory`, `ToggleCategory`). The page is one list: a row for each of the eight
//! groups, saying its name and how many quests it holds, and under the group that is open a row for each of its
//! quests with its title, what it counts and how long it has left. A click on a group opens it and closes the
//! one that was open (only one is open at a time; a group without quests does not open); a click on a quest
//! asks for the quest's window. When the rows do not fit the list is scrolled.
//!
//! What a theme needs for it (all of it may be left out; the page is empty then): the list [`QUEST_LIST_ID`]
//! with the row templates [`CATEGORY_TEMPLATE`] (a `title` text) and [`QUEST_TEMPLATE`] (`title`, `counter` and
//! `clock` texts), and the scroll bar parts [`SCROLL_BAR`]. The classes the rows get say what they are:
//! a group row `category-0` ... `category-7`, [`OPEN_CLASS`] while it is open and [`EMPTY_CLASS`] while it holds
//! nothing; a quest row [`WITH_COUNTER_CLASS`] when it counts something, [`LAST_CLASS`] when it is the last of its
//! group, and the color its script asks for (`blue`, `green`, `golden`).

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ElementId, ListRow, ScreenView, ScrollBarParts};

use crate::game::quest_log::{QUEST_CATEGORY_COUNT, QuestEntry, QuestLog};

/// The list of the page.
pub const QUEST_LIST_ID: &str = "quest-list";
/// The first classes of the list's row templates: a group of the quest list, and a quest.
pub const CATEGORY_TEMPLATE: &str = "category";
pub const QUEST_TEMPLATE: &str = "quest";
/// The scroll bar of the list.
pub const SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "quest-scroll-bar", handle: "quest-scroll-bar-handle", up_button: Some("quest-scroll-bar-up"), down_button: Some("quest-scroll-bar-down") };

/// The classes of the parts of a row that show its texts.
const TITLE_CLASS: &str = "title";
const COUNTER_CLASS: &str = "counter";
const CLOCK_CLASS: &str = "clock";
/// On the row of the group that is open, and on the row of a group without quests.
pub const OPEN_CLASS: &str = "open";
pub const EMPTY_CLASS: &str = "empty";
/// On the row of a quest that counts something, and on the last quest row of its group.
pub const WITH_COUNTER_CLASS: &str = "with-counter";
pub const LAST_CLASS: &str = "last";

/// The interface texts that name the groups of the quest list, in the order of the groups (`quest_label_dict`).
const CATEGORY_TEXT_KEYS: [&str; QUEST_CATEGORY_COUNT as usize] = ["QUEST_UI_TEXT_MAIN", "QUEST_UI_TEXT_SUB", "QUEST_UI_TEXT_LEVELUP", "QUEST_UI_TEXT_EVENT", "QUEST_UI_TEXT_COLLECTION", "QUEST_UI_TEXT_SYSTEM", "QUEST_UI_TEXT_SCROLL", "QUEST_UI_TEXT_DAILY"];
/// The interface texts of a quest's clock.
const NO_TIME_LIMIT_TEXT_KEY: &str = "QUEST_UNLIMITED_TIME";
const TIME_OVER_TEXT_KEY: &str = "QUEST_TIMEOVER";
const MINUTES_TEXT_KEY: &str = "QUEST_MIN";
const SECONDS_TEXT_KEY: &str = "QUEST_SEC";

/// The first character a quest's script puts before its title to color it, and the class that says so
/// (`GetQuestProperties`).
const TITLE_COLOR_MARKS: [(char, &str); 3] = [('*', "blue"), ('&', "green"), ('~', "golden")];

/// A quest as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedQuest {
    /// The number the server knows the quest by.
    pub index: u16,
    /// The group of the list it stands in.
    pub category: u16,
    /// The title without its color mark.
    pub title: String,
    /// The class of the color the quest's script asks for.
    pub color_class: Option<&'static str>,
    /// What the quest counts and how many (`Kurt: 3`); empty when it counts nothing.
    pub counter: String,
    /// How long the quest has left, in words.
    pub clock: String,
}

/// What the quest page shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestSheet {
    /// The names of the groups of the list, in their order.
    pub category_names: Vec<String>,
    /// The quests, in the order they came.
    pub quests: Vec<ListedQuest>,
}

/// The clock of `quest` at `now` in words (`LoadCategory`): a quest without a clock has no time limit; a clock
/// that has run out says so; otherwise its name and the minutes and seconds left, each only when not zero.
fn clock_text(quest: &QuestEntry, now: f64, texts: &InterfaceTexts) -> String {
    let text = |key: &str| texts.get(key).unwrap_or_default().to_owned();
    if quest.clock_name.is_empty() {
        return text(NO_TIME_LIMIT_TEXT_KEY);
    }
    let remaining_seconds = quest.remaining_seconds(now);
    if remaining_seconds <= 0 {
        return text(TIME_OVER_TEXT_KEY);
    }
    let (minutes, seconds) = (remaining_seconds / 60, remaining_seconds % 60);
    let parts = [(minutes, MINUTES_TEXT_KEY), (seconds, SECONDS_TEXT_KEY)].into_iter().filter(|(amount, _)| *amount > 0).map(|(amount, unit_key)| format!("{amount}{}", text(unit_key)));
    format!("{} : {}", quest.clock_name, parts.collect::<Vec<_>>().join(" "))
}

impl QuestSheet {
    /// What the page shows of `log` at `now` (seconds on the world's clock).
    pub fn of(log: &QuestLog, now: f64, texts: &InterfaceTexts) -> Self {
        let category_names = CATEGORY_TEXT_KEYS.iter().map(|key| texts.get(key).unwrap_or_default().to_owned()).collect();
        let quests = log.quests().iter().map(|quest| {
            let color = TITLE_COLOR_MARKS.iter().find(|(mark, _)| quest.title.starts_with(*mark));
            ListedQuest {
                index: quest.index,
                category: quest.shown_category(),
                title: color.map_or(quest.title.as_str(), |(mark, _)| &quest.title[mark.len_utf8()..]).to_owned(),
                color_class: color.map(|(_, class)| *class),
                counter: if quest.counter_name.is_empty() { String::new() } else { format!("{}: {}", quest.counter_name, quest.counter_value) },
                clock: clock_text(quest, now, texts),
            }
        });
        Self { category_names, quests: quests.collect() }
    }

    fn quests_in(&self, category: u16) -> impl Iterator<Item = &ListedQuest> {
        self.quests.iter().filter(move |quest| quest.category == category)
    }
}

/// What a row of the page's list stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestPageRow {
    /// A group of the quest list.
    Category(u16),
    /// The quest the server knows by this number.
    Quest(u16),
}

/// The rows of the page while the group `open_category` is open: what each stands for and how the list shows it.
fn rows(sheet: &QuestSheet, open_category: Option<u16>) -> Vec<(QuestPageRow, ListRow)> {
    let mut rows = Vec::new();
    for category in 0..QUEST_CATEGORY_COUNT {
        let quest_count = sheet.quests_in(category).count();
        let is_open = open_category == Some(category) && quest_count > 0;
        let name = sheet.category_names.get(usize::from(category)).map(String::as_str).unwrap_or_default();
        let category_row = ListRow::new(CATEGORY_TEMPLATE).with_text(TITLE_CLASS, format!("{name} ({quest_count})")).with_class(format!("category-{category}"), true).with_class(OPEN_CLASS, is_open).with_class(EMPTY_CLASS, quest_count == 0);
        rows.push((QuestPageRow::Category(category), category_row));
        if !is_open {
            continue;
        }
        for (position, quest) in sheet.quests_in(category).enumerate() {
            let mut row = ListRow::new(QUEST_TEMPLATE).with_text(TITLE_CLASS, quest.title.clone()).with_text(COUNTER_CLASS, quest.counter.clone()).with_text(CLOCK_CLASS, quest.clock.clone());
            row = row.with_class(WITH_COUNTER_CLASS, !quest.counter.is_empty()).with_class(LAST_CLASS, position + 1 == quest_count);
            if let Some(color_class) = quest.color_class {
                row = row.with_class(color_class, true);
            }
            rows.push((QuestPageRow::Quest(quest.index), row));
        }
    }
    rows
}

/// What the row the part `clicked` belongs to stands for; `None` when it is no part of a row of this page.
pub(super) fn row_of(view: &ScreenView, clicked: ElementId, sheet: &QuestSheet, open_category: Option<u16>) -> Option<QuestPageRow> {
    let (_, row_number) = view.list_row_of(clicked).filter(|(list_id, _)| *list_id == QUEST_LIST_ID)?;
    rows(sheet, open_category).get(row_number).map(|(row, _)| *row)
}

/// The group that is open after a click on the row of `category` (`ToggleCategory`): the clicked one, unless it
/// was open or holds no quests.
pub(super) fn open_category_after_click(category: u16, sheet: &QuestSheet, open_category: Option<u16>) -> Option<u16> {
    match open_category {
        Some(open) if open == category => None,
        _ if sheet.quests_in(category).next().is_none() => open_category,
        _ => Some(category),
    }
}

/// Writes the page into its parts.
pub(super) fn write(view: &mut ScreenView, sheet: &QuestSheet, open_category: Option<u16>) {
    view.bind_scroll_bar(QUEST_LIST_ID, SCROLL_BAR);
    view.set_list_rows(QUEST_LIST_ID, rows(sheet, open_category).into_iter().map(|(_, row)| row).collect());
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/character_quest_page.rs"]
mod tests;
