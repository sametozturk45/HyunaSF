//! Unit tests of `src/client/app/src/game/screens/character_quest_page.rs`; compiled into that module as its
//! `tests` child. What the page does inside the character window of each theme is tested with the window
//! (`character_screen.rs`).

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_client::quest_notice::QuestNotice;

use super::*;

fn texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    texts.add_file(b"QUEST_UI_TEXT_MAIN\tGenel\nQUEST_UI_TEXT_SUB\tYan\nQUEST_UNLIMITED_TIME\tZaman yok.\nQUEST_TIMEOVER\tDoldu.\nQUEST_MIN\tDk.\nQUEST_SEC\tSn.\n", CodePage::Windows1254);
    texts
}

fn begun(index: u16, category: u16, title: &str) -> QuestNotice {
    QuestNotice { index, category, is_begun: Some(true), title: Some(title.to_owned()), ..QuestNotice::default() }
}

/// Two quests of the first group (one with a counter and a clock of 125 seconds, one colored) and one of the second.
fn log() -> QuestLog {
    let mut log = QuestLog::default();
    log.apply(QuestNotice { counter_name: Some("Kurt".to_owned()), counter_value: Some(3), clock_name: Some("Kalan".to_owned()), clock_value: Some(125), ..begun(7, 0, "Kurt Avı") }, 0.0);
    log.apply(begun(9, 0, "~Kayıp Mektup"), 0.0);
    log.apply(begun(12, 1, "Yan İş"), 0.0);
    log
}

#[test]
fn a_quest_is_listed_with_its_title_its_counter_and_its_clock_in_words() {
    let sheet = QuestSheet::of(&log(), 0.0, &texts());
    assert_eq!(&sheet.category_names[..3], ["Genel", "Yan", ""]);
    assert_eq!(sheet.quests[0], ListedQuest { index: 7, category: 0, title: "Kurt Avı".into(), color_class: None, counter: "Kurt: 3".into(), clock: "Kalan : 2Dk. 5Sn.".into() });
    // A mark before the title colors it and is not shown; a quest without a clock has no time limit.
    assert_eq!(sheet.quests[1], ListedQuest { index: 9, category: 0, title: "Kayıp Mektup".into(), color_class: Some("golden"), counter: String::new(), clock: "Zaman yok.".into() });
    // Whole minutes and less than a minute name one unit only; a clock that ran out says so.
    let clock_at = |now: f64| QuestSheet::of(&log(), now, &texts()).quests[0].clock.clone();
    assert_eq!((clock_at(5.0), clock_at(100.0), clock_at(125.0), clock_at(900.0)), ("Kalan : 2Dk.".to_owned(), "Kalan : 25Sn.".to_owned(), "Doldu.".to_owned(), "Doldu.".to_owned()));
}

#[test]
fn every_group_has_a_row_and_the_open_one_is_followed_by_its_quests() {
    let sheet = QuestSheet::of(&log(), 0.0, &texts());
    let closed = rows(&sheet, None);
    assert_eq!(closed.iter().map(|(row, _)| *row).collect::<Vec<_>>(), (0..QUEST_CATEGORY_COUNT).map(QuestPageRow::Category).collect::<Vec<_>>());
    assert_eq!(closed[0].1, ListRow::new(CATEGORY_TEMPLATE).with_text("title", "Genel (2)").with_class("category-0", true));
    assert_eq!(closed[2].1, ListRow::new(CATEGORY_TEMPLATE).with_text("title", " (0)").with_class("category-2", true).with_class(EMPTY_CLASS, true));

    let open = rows(&sheet, Some(0));
    assert_eq!(open.iter().map(|(row, _)| *row).take(4).collect::<Vec<_>>(), [QuestPageRow::Category(0), QuestPageRow::Quest(7), QuestPageRow::Quest(9), QuestPageRow::Category(1)]);
    assert!(open[0].1.classes.contains(&OPEN_CLASS.to_owned()));
    assert_eq!(open[1].1, ListRow::new(QUEST_TEMPLATE).with_text("title", "Kurt Avı").with_text("counter", "Kurt: 3").with_text("clock", "Kalan : 2Dk. 5Sn.").with_class(WITH_COUNTER_CLASS, true));
    assert_eq!(open[2].1.classes, [LAST_CLASS, "golden"]);
    // A group without quests cannot be open.
    assert_eq!(rows(&sheet, Some(5)).len(), usize::from(QUEST_CATEGORY_COUNT));
}

#[test]
fn a_click_on_a_group_opens_it_alone_or_closes_it() {
    let sheet = QuestSheet::of(&log(), 0.0, &texts());
    assert_eq!(open_category_after_click(0, &sheet, None), Some(0));
    assert_eq!(open_category_after_click(1, &sheet, Some(0)), Some(1), "only one group is open at a time");
    assert_eq!(open_category_after_click(1, &sheet, Some(1)), None);
    assert_eq!(open_category_after_click(5, &sheet, Some(1)), Some(1), "a group without quests does not open");
}
