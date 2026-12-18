//! Unit tests of `src/client/app/src/game/screens/character_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{CellAddress, ContentMeasurer, InterfaceSurface};

use hyunasf_client::events::SkillRank;
use hyunasf_ui::TooltipLine;

use super::*;
use crate::game::screens::character_quest_page::ListedQuest;
use crate::game::screens::character_skill_page::{ShownSkill, ShownSkillGroup};
use crate::game::skill_book::ShownSkillRank;
use crate::game::character_status::ValueSpan;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };
/// Every theme of the repository has to behave the same under this screen's logic.
const THEME_NAMES: [&str; 2] = ["classic", "modern"];

/// The character window of a theme of the repository, shown.
fn character_window(theme_name: &str) -> (InterfaceHost, CharacterScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory(theme_name), InterfaceTexts::default());
    let character = CharacterScreen::open(&mut host).unwrap();
    character.toggle(&mut host);
    (host, character)
}

fn sheet(stat_points: i64) -> CharacterSheet {
    let status = PlayerStatus { level: 12, experience: 400, next_experience: 1000, hit_points: 700, maximum_hit_points: 770, spell_points: 250, maximum_spell_points: 300, moving_speed: 100, attack_speed: 110, casting_speed: 120, strength: 9, vitality: 8, dexterity: 7, intelligence: 6, stat_points, magic_defence_grade: 14, ..PlayerStatus::default() };
    CharacterSheet { name: "Cabbar".into(), guild_name: String::new(), race: Some(PlayerRace::SuraMale), status, battle: BattleValues { attack: ValueSpan { minimum: 30, maximum: 45 }, magic_attack: ValueSpan { minimum: 20, maximum: 20 }, defence: 17, evade_rate: 4 }, skills: SkillSheet::default(), emotions: Vec::new(), quests: QuestSheet::default() }
}

fn text(host: &InterfaceHost, character: &CharacterScreen, id: &str) -> String {
    host.desktop.view(character.handle).unwrap().text(id).unwrap_or_default().to_owned()
}

/// Whether the part `id` is there for the user: laid out with a size.
fn is_visible(host: &mut InterfaceHost, character: &CharacterScreen, id: &str) -> bool {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(character.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    rectangle.width > 0.0 && rectangle.height > 0.0
}

fn click(host: &mut InterfaceHost, character: &mut CharacterScreen, button_id: &str) -> Option<CharacterRequest> {
    let button = host.desktop.view(character.handle).unwrap().structure().find(button_id).unwrap();
    character.handle_event(host, &InterfaceEvent::ButtonClicked { screen: character.handle, button })
}

#[test]
fn the_status_page_shows_the_characters_numbers() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet(0));
        let shown: Vec<String> = ["character-name", "level", "experience", "remaining-experience", "hit-points", "spell-points", "attack", "defence", "magic-attack", "magic-defence", "moving-speed", "attack-speed", "casting-speed", "evade-rate"].into_iter().map(|id| text(&host, &character, id)).collect();
        assert_eq!(shown, ["Cabbar", "12", "400", "600", "700/770", "250/300", "30-45", "17", "20", "14", "100", "110", "120", "4"], "{theme_name}");
        let stats: Vec<String> = CharacterStat::ALL.into_iter().map(|stat| text(&host, &character, stat.value_id())).collect();
        assert_eq!(stats, ["8", "6", "9", "7"], "{theme_name}");
    }
}

#[test]
fn experience_is_read_as_an_unsigned_number() {
    assert_eq!((unsigned_experience(-1), unsigned_experience(2_500_000_000)), (4_294_967_295, 2_500_000_000));
}

#[test]
fn stat_points_bring_the_buttons_that_spend_them() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet(0));
        assert!(CharacterStat::ALL.into_iter().all(|stat| !is_visible(&mut host, &character, stat.raise_button_id())), "{theme_name}: nothing to spend");
        character.set_sheet(&mut host, sheet(3));
        assert_eq!(text(&host, &character, "stat-points"), "3", "{theme_name}");
        assert!(CharacterStat::ALL.into_iter().all(|stat| is_visible(&mut host, &character, stat.raise_button_id())), "{theme_name}");
        let asked: Vec<Option<CharacterRequest>> = CharacterStat::ALL.into_iter().map(|stat| click(&mut host, &mut character, stat.raise_button_id())).collect();
        assert_eq!(asked, CharacterStat::ALL.map(|stat| Some(CharacterRequest::RaiseStat(stat))), "{theme_name}");
    }
    assert_eq!(CharacterStat::ALL.map(CharacterStat::command_word), ["ht", "iq", "st", "dx"]);
}

#[test]
fn a_page_button_opens_its_page_and_hides_the_others() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        let open_pages = |host: &mut InterfaceHost, character: &CharacterScreen| PAGE_PANEL_IDS.map(|id| is_visible(host, character, id));
        assert_eq!((character.page(), open_pages(&mut host, &character)), (CharacterPage::Status, [true, false, false, false]), "{theme_name}");
        assert_eq!(click(&mut host, &mut character, "page-button-3"), None);
        assert_eq!((character.page(), open_pages(&mut host, &character)), (CharacterPage::Emotion, [false, false, true, false]), "{theme_name}");
    }
}

#[test]
fn the_face_follows_the_race_and_the_name_box_knows_about_the_guild() {
    let (mut host, mut character) = character_window("classic");
    let has_class = |host: &InterfaceHost, character: &CharacterScreen, id: &str, class: &str| host.desktop.view(character.handle).unwrap().has_class(id, class);
    character.set_sheet(&mut host, sheet(0));
    assert!(has_class(&host, &character, "face", "sura-male") && has_class(&host, &character, "character-name-slot", WITHOUT_GUILD_CLASS));
    assert!(!is_visible(&mut host, &character, "guild-name-slot"));
    character.set_sheet(&mut host, CharacterSheet { guild_name: "Kartallar".into(), race: Some(PlayerRace::ShamanFemale), ..sheet(0) });
    assert!(has_class(&host, &character, "face", "shaman-female") && !has_class(&host, &character, "face", "sura-male"));
    assert!(!has_class(&host, &character, "character-name-slot", WITHOUT_GUILD_CLASS) && is_visible(&mut host, &character, "guild-name-slot"));
    assert_eq!(text(&host, &character, "guild-name"), "Kartallar");
}

#[test]
fn the_close_button_of_another_page_hides_the_window() {
    let (mut host, mut character) = character_window("classic");
    assert_eq!(click(&mut host, &mut character, "page-button-2"), None);
    assert!(character.is_shown(&host));
    assert_eq!(click(&mut host, &mut character, "skill-close"), None);
    assert!(!character.is_shown(&host));
}

#[test]
fn a_new_look_shows_what_the_screen_knows() {
    let (mut host, mut character) = character_window("classic");
    character.set_sheet(&mut host, sheet(2));
    click(&mut host, &mut character, "page-button-4");
    host.set_theme_directory(ThemeLibrary::discover().unwrap().theme_directory("modern")).unwrap();
    character.refresh(&mut host);
    assert_eq!((text(&host, &character, "character-name"), text(&host, &character, "stat-points")), ("Cabbar".to_owned(), "2".to_owned()));
    assert!(is_visible(&mut host, &character, "quest-page") && !is_visible(&mut host, &character, "status-page"));
}

/// The middle of the part `id` on the surface.
fn middle_of(host: &mut InterfaceHost, character: &CharacterScreen, id: &str) -> [f32; 2] {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(character.handle).unwrap();
    let rectangle = view.rectangle(view.structure().find(id).unwrap());
    [rectangle.left + rectangle.width * 0.5, rectangle.top + rectangle.height * 0.5]
}

#[test]
fn every_button_of_a_page_is_what_the_pointer_meets_on_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(1, 2), ..sheet(3) });
        let met_by_pointer = |host: &mut InterfaceHost, character: &CharacterScreen, id: &str| {
            let middle = middle_of(host, character, id);
            let view = host.desktop.view(character.handle).unwrap();
            view.hit_test(middle).and_then(|target| view.id_of(target.element)).map(str::to_owned)
        };
        // Boxes of the status page reach below it in the classic theme; they must not cover the page buttons.
        for id in PAGE_BUTTON_IDS.into_iter().chain(CharacterStat::ALL.map(CharacterStat::raise_button_id)) {
            assert_eq!(met_by_pointer(&mut host, &character, id).as_deref(), Some(id), "{theme_name}");
        }
        click(&mut host, &mut character, "page-button-2");
        for id in ["skill-2-raise", "skill-6-raise", "page-button-1"] {
            assert_eq!(met_by_pointer(&mut host, &character, id).as_deref(), Some(id), "{theme_name}");
        }
    }
}

fn shown_skill(vnum: u32, master_type: u8, level: u8, can_be_raised: bool) -> ShownSkill {
    ShownSkill { vnum, grade_icon_paths: [1, 2, 3].map(|grade| format!("skill/{vnum}_{grade}.sub")), rank: ShownSkillRank::of(SkillRank { master_type, level }), tooltip: TooltipLine::lines_of(&format!("skill {vnum}")), can_be_raised, rest_share: 0.0, is_switched_on: false }
}

/// The skill page of a sura: with `chosen_group` 0 both groups to look at, otherwise the taken one, whose first
/// skill is a master and whose others can be raised while there are points.
fn skill_sheet(chosen_group: u8, skill_points: i64) -> SkillSheet {
    let group = |name: &str, first_vnum: u32, counts: bool| ShownSkillGroup { name: name.into(), skills: (0..6).map(|row| Some(if row == 0 && counts { shown_skill(first_vnum, 1, 22, false) } else { shown_skill(first_vnum + row, 0, row as u8, counts && skill_points > 0) })).collect() };
    let groups = match chosen_group {
        0 => vec![group("Silah", 61, false), group("Kara Büyü", 76, false)],
        1 => vec![group("Silah", 61, true)],
        _ => vec![group("Kara Büyü", 76, true)],
    };
    SkillSheet { chosen_group, groups, skill_points, support_skills: vec![(2, shown_skill(121, 0, 4, false)), (9, shown_skill(131, 0, 0, false))] }
}

/// What lies in the slot part `id`: (cell, icon, level text, dimmed).
fn slot_items(host: &mut InterfaceHost, character: &CharacterScreen, id: &str) -> Vec<(usize, String, Option<String>, bool)> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(character.handle).unwrap();
    let slots = view.structure().find(id).unwrap();
    (0..12).filter_map(|cell| view.item_at((slots, cell)).map(|item| (item.cell, item.icon.clone(), item.count_text.clone(), item.is_dimmed))).collect()
}

#[test]
fn a_taken_skill_group_shows_its_skills_with_the_grade_that_counts() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(1, 2), ..sheet(0) });
        click(&mut host, &mut character, "page-button-2");
        // The first skill is a master: its master look counts and carries the level, the other two are dimmed.
        let grades_of_first: Vec<_> = ["skill-1-normal", "skill-1-master", "skill-1-grand-master"].into_iter().map(|id| slot_items(&mut host, &character, id)).collect();
        assert_eq!(grades_of_first[0], [(0, "skill/61_1.sub".to_owned(), None, true)], "{theme_name}");
        assert_eq!(grades_of_first[1], [(0, "skill/61_2.sub".to_owned(), Some("m3".to_owned()), false)], "{theme_name}");
        assert_eq!(grades_of_first[2], [(0, "skill/61_3.sub".to_owned(), None, true)], "{theme_name}");
        assert_eq!(slot_items(&mut host, &character, "skill-4-normal"), [(0, "skill/64_1.sub".to_owned(), Some("3".to_owned()), false)], "{theme_name}");
        assert_eq!(slot_items(&mut host, &character, "support-skills"), [(2, "skill/121_1.sub".to_owned(), Some("4".to_owned()), false), (9, "skill/131_1.sub".to_owned(), None, false)], "{theme_name}");
        assert_eq!((text(&host, &character, "skill-points"), text(&host, &character, "skill-group-name")), ("2".to_owned(), "Silah".to_owned()), "{theme_name}");
        assert!(!is_visible(&mut host, &character, "skill-group-button-1") && !is_visible(&mut host, &character, "skill-group-button-2"), "{theme_name}: nothing to choose any more");
        // A master learns from books: no button; the others take a skill point.
        assert_eq!((is_visible(&mut host, &character, "skill-1-raise"), is_visible(&mut host, &character, "skill-2-raise")), (false, true), "{theme_name}");
        assert_eq!((click(&mut host, &mut character, "skill-2-raise"), click(&mut host, &mut character, "skill-1-raise")), (Some(CharacterRequest::RaiseSkill(62)), None), "{theme_name}");
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(1, 0), ..sheet(0) });
        assert!(!is_visible(&mut host, &character, "skill-2-raise"), "{theme_name}: no points, no buttons");
    }
}

#[test]
fn a_resting_skill_is_covered_on_the_grade_that_counts() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        let mut skills = skill_sheet(1, 0);
        // The first skill (a master) and a support skill rest.
        skills.groups[0].skills[0].as_mut().unwrap().rest_share = 0.5;
        skills.support_skills[0].1.rest_share = 0.25;
        character.set_sheet(&mut host, CharacterSheet { skills, ..sheet(0) });
        click(&mut host, &mut character, "page-button-2");
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view(character.handle).unwrap();
        let rest_share_on = |id: &str, cell: usize| view.item_at((view.structure().find(id).unwrap(), cell)).map(|item| item.rest_share);
        assert_eq!([rest_share_on("skill-1-normal", 0), rest_share_on("skill-1-master", 0), rest_share_on("skill-1-grand-master", 0)], [Some(0.0), Some(0.5), Some(0.0)], "{theme_name}: only the grade the character is at");
        assert_eq!((rest_share_on("skill-2-normal", 0), rest_share_on("support-skills", 2), rest_share_on("support-skills", 9)), (Some(0.0), Some(0.25), Some(0.0)), "{theme_name}");
    }
}

#[test]
fn a_skill_that_is_switched_on_stands_out_on_the_grade_that_counts() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        // The first skill (a master) is switched on.
        let mut skills = skill_sheet(1, 0);
        skills.groups[0].skills[0].as_mut().unwrap().is_switched_on = true;
        character.set_sheet(&mut host, CharacterSheet { skills, ..sheet(0) });
        click(&mut host, &mut character, "page-button-2");
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view(character.handle).unwrap();
        let is_marked_on = |id: &str| view.item_at((view.structure().find(id).unwrap(), 0)).map(|item| item.is_marked);
        assert_eq!([is_marked_on("skill-1-normal"), is_marked_on("skill-1-master"), is_marked_on("skill-1-grand-master"), is_marked_on("skill-2-normal")], [Some(false), Some(true), Some(false), Some(false)], "{theme_name}");

        // Without a skill group nothing counts, so nothing is on either.
        let mut skills = skill_sheet(0, 0);
        skills.groups[0].skills[0].as_mut().unwrap().is_switched_on = true;
        character.set_sheet(&mut host, CharacterSheet { skills, ..sheet(0) });
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view(character.handle).unwrap();
        assert_eq!(view.item_at((view.structure().find("skill-1-master").unwrap(), 0)).map(|item| item.is_marked), Some(false), "{theme_name}");
    }
}

#[test]
fn without_a_skill_group_both_can_be_looked_at_and_nothing_counts() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(0, 5), ..sheet(0) });
        click(&mut host, &mut character, "page-button-2");
        assert_eq!((text(&host, &character, "skill-group-name-1"), text(&host, &character, "skill-group-name-2")), ("Silah".to_owned(), "Kara Büyü".to_owned()), "{theme_name}");
        assert!(is_visible(&mut host, &character, "skill-group-button-2") && text(&host, &character, "skill-group-name").is_empty(), "{theme_name}");
        assert_eq!(slot_items(&mut host, &character, "skill-2-normal"), [(0, "skill/62_1.sub".to_owned(), None, true)], "{theme_name}: dimmed, without a level");
        assert!(!is_visible(&mut host, &character, "skill-2-raise"), "{theme_name}");
        assert_eq!(click(&mut host, &mut character, "skill-group-button-2"), None);
        assert_eq!(slot_items(&mut host, &character, "skill-2-master"), [(0, "skill/77_2.sub".to_owned(), None, true)], "{theme_name}: the other group");
        // Taking a group shows that group, whichever was looked at.
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(1, 0), ..sheet(0) });
        assert_eq!(slot_items(&mut host, &character, "skill-2-normal"), [(0, "skill/62_1.sub".to_owned(), Some("1".to_owned()), false)], "{theme_name}");
    }
}

/// A secondary click on cell `cell` of the slots part `slots_id`.
fn use_slot(host: &mut InterfaceHost, character: &mut CharacterScreen, slots_id: &str, cell: usize) -> Option<CharacterRequest> {
    let slots = host.desktop.view(character.handle).unwrap().structure().find(slots_id).unwrap_or_else(|| panic!("the theme has no '{slots_id}'"));
    character.handle_event(host, &InterfaceEvent::ItemUsed(CellAddress { screen: character.handle, slots, cell }))
}

#[test]
fn a_secondary_click_uses_the_skill_on_the_grade_that_counts() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(1, 0), ..sheet(0) });
        // The first skill is a master: its master look is the one that is used, the dimmed looks do nothing.
        assert_eq!(use_slot(&mut host, &mut character, "skill-1-master", 0), Some(CharacterRequest::UseSkill(61)), "{theme_name}");
        assert_eq!((use_slot(&mut host, &mut character, "skill-1-normal", 0), use_slot(&mut host, &mut character, "skill-1-grand-master", 0)), (None, None), "{theme_name}");
        assert_eq!(use_slot(&mut host, &mut character, "skill-4-normal", 0), Some(CharacterRequest::UseSkill(64)), "{theme_name}");
        // A support skill is named by its cell; an empty cell is nothing.
        assert_eq!((use_slot(&mut host, &mut character, "support-skills", 2), use_slot(&mut host, &mut character, "support-skills", 3)), (Some(CharacterRequest::UseSkill(121)), None), "{theme_name}");
        // Without a skill group nothing counts, so nothing is used.
        character.set_sheet(&mut host, CharacterSheet { skills: skill_sheet(0, 0), ..sheet(0) });
        assert_eq!(use_slot(&mut host, &mut character, "skill-2-normal", 0), None, "{theme_name}");
    }
}

fn listed_emotion(index: u8, icon_path: &str) -> ListedEmotion {
    ListedEmotion { index, icon_path: icon_path.into(), tooltip: vec![TooltipLine::plain(format!("emotion {index}"))] }
}

fn sheet_with_emotions() -> CharacterSheet {
    CharacterSheet { emotions: vec![listed_emotion(1, "clap.sub"), listed_emotion(13, "dance1.tga"), listed_emotion(51, "kiss.sub"), listed_emotion(53, "slap.sub")], ..sheet(0) }
}

#[test]
fn the_emotion_page_shows_every_emotion_in_the_cell_its_number_names() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet_with_emotions());
        click(&mut host, &mut character, "page-button-3");
        assert!(is_visible(&mut host, &character, "solo-emotion-slot") && is_visible(&mut host, &character, "dual-emotion-slot"), "{theme_name}");
        let alone: Vec<(usize, String)> = slot_items(&mut host, &character, "solo-emotion-slot").into_iter().map(|(cell, icon, ..)| (cell, icon)).collect();
        // Cell 12 lies outside what `slot_items` looks at; the dance is asked for by itself below.
        assert_eq!(alone, [(0, "clap.sub".to_owned())], "{theme_name}");
        let for_two: Vec<(usize, String)> = slot_items(&mut host, &character, "dual-emotion-slot").into_iter().map(|(cell, icon, ..)| (cell, icon)).collect();
        assert_eq!(for_two, [(0, "kiss.sub".to_owned()), (2, "slap.sub".to_owned())], "{theme_name}");
        let view = host.desktop.view(character.handle).unwrap();
        let dance = view.item_at((view.structure().find("solo-emotion-slot").unwrap(), 12)).unwrap();
        assert_eq!((dance.icon.as_str(), dance.tooltip.as_slice()), ("dance1.tga", [TooltipLine::plain("emotion 13")].as_slice()), "{theme_name}");
    }
}

#[test]
fn a_secondary_click_on_an_emotion_asks_for_it() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet_with_emotions());
        assert_eq!(use_slot(&mut host, &mut character, "solo-emotion-slot", 0), Some(CharacterRequest::ShowEmotion(1)), "{theme_name}");
        assert_eq!(use_slot(&mut host, &mut character, "solo-emotion-slot", 12), Some(CharacterRequest::ShowEmotion(13)), "{theme_name}");
        assert_eq!(use_slot(&mut host, &mut character, "dual-emotion-slot", 2), Some(CharacterRequest::ShowEmotion(53)), "{theme_name}");
        // An empty cell asks for nothing.
        assert_eq!(use_slot(&mut host, &mut character, "solo-emotion-slot", 5), None, "{theme_name}");
        assert_eq!(use_slot(&mut host, &mut character, "dual-emotion-slot", 1), None, "{theme_name}");
    }
}

#[test]
fn an_emotion_carried_elsewhere_is_known_by_its_cell() {
    let (mut host, mut character) = character_window("classic");
    character.set_sheet(&mut host, sheet_with_emotions());
    let view = host.desktop.view(character.handle).unwrap();
    let (alone, for_two) = (view.structure().find("solo-emotion-slot").unwrap(), view.structure().find("dual-emotion-slot").unwrap());
    assert_eq!(character.emotion_at(&host, CellAddress { screen: character.handle, slots: alone, cell: 12 }), Some(13));
    assert_eq!(character.emotion_at(&host, CellAddress { screen: character.handle, slots: for_two, cell: 0 }), Some(51));
    // A cell of the skill page is no emotion, and an emotion's cell is no skill.
    let support_skills = view.structure().find("support-skills").unwrap();
    assert_eq!(character.emotion_at(&host, CellAddress { screen: character.handle, slots: support_skills, cell: 0 }), None);
    assert_eq!(character.skill_at(&host, CellAddress { screen: character.handle, slots: alone, cell: 0 }), None);
}

/// The quest page's sheet: `count` quests of the first group and one of the second.
fn sheet_with_quests(count: u16) -> CharacterSheet {
    let listed = |index: u16, category: u16| ListedQuest { index, category, title: format!("Görev {index}"), color_class: None, counter: "Kurt: 3".into(), clock: "Zaman yok.".into() };
    let quests = (0..count).map(|index| listed(index, 0)).chain([listed(500, 1)]).collect();
    CharacterSheet { quests: QuestSheet { category_names: vec!["Genel".into(), "Yan".into()], quests }, ..sheet(0) }
}

/// The parts that are rows of the quest list, in their order.
fn quest_rows(host: &InterfaceHost, character: &CharacterScreen) -> Vec<hyunasf_ui::ElementId> {
    let view = host.desktop.view(character.handle).unwrap();
    let list = view.structure().find("quest-list").unwrap();
    view.structure().element(list).children.iter().copied().filter(|child| view.structure().element(*child).list_row.is_some()).collect()
}

fn click_row(host: &mut InterfaceHost, character: &mut CharacterScreen, row: usize) -> Option<CharacterRequest> {
    let button = quest_rows(host, character)[row];
    character.handle_event(host, &InterfaceEvent::ButtonClicked { screen: character.handle, button })
}

#[test]
fn the_quest_page_lists_the_groups_and_opens_one_at_a_time() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet_with_quests(2));
        click(&mut host, &mut character, "page-button-4");
        assert_eq!(quest_rows(&host, &character).len(), 8, "{theme_name}: a row for each group");
        // The first group opens: its two quests follow it. A click on a quest asks for its window.
        assert_eq!(click_row(&mut host, &mut character, 0), None, "{theme_name}");
        assert_eq!(quest_rows(&host, &character).len(), 10, "{theme_name}");
        assert_eq!(click_row(&mut host, &mut character, 2), Some(CharacterRequest::OpenQuest(1)), "{theme_name}");
        // The second group opens instead (it is the fourth row now); a click on it again closes it.
        click_row(&mut host, &mut character, 3);
        assert_eq!(quest_rows(&host, &character).len(), 9, "{theme_name}");
        assert_eq!(click_row(&mut host, &mut character, 2), Some(CharacterRequest::OpenQuest(500)), "{theme_name}");
        click_row(&mut host, &mut character, 1);
        assert_eq!(quest_rows(&host, &character).len(), 8, "{theme_name}");
        // A group without quests stays closed.
        click_row(&mut host, &mut character, 5);
        assert_eq!(quest_rows(&host, &character).len(), 8, "{theme_name}");
    }
}

#[test]
fn many_quests_are_scrolled_and_few_need_no_scroll_bar() {
    for theme_name in THEME_NAMES {
        let (mut host, mut character) = character_window(theme_name);
        character.set_sheet(&mut host, sheet_with_quests(2));
        click(&mut host, &mut character, "page-button-4");
        // The rows of the groups alone fit: there is nothing to scroll and no scroll bar.
        assert!(!is_visible(&mut host, &character, "quest-scroll-bar-handle"), "{theme_name}");
        assert_eq!(host.desktop.view(character.handle).unwrap().list_scroll("quest-list").maximum, 0.0, "{theme_name}");

        click_row(&mut host, &mut character, 0);
        character.set_sheet(&mut host, sheet_with_quests(30));
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view_mut(character.handle).unwrap();
        let scroll = view.list_scroll("quest-list");
        assert!(scroll.maximum > 0.0 && scroll.offset == 0.0, "{theme_name}: {scroll:?}");
        assert!(is_visible(&mut host, &character, "quest-scroll-bar-handle"), "{theme_name}");
        let view = host.desktop.view_mut(character.handle).unwrap();
        // Scrolled to the end, the last group's row is inside the list's box.
        view.set_list_scroll("quest-list", f32::MAX);
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view(character.handle).unwrap();
        let (list_box, last_row) = (view.rectangle(view.structure().find("quest-list").unwrap()), view.rectangle(*quest_rows(&host, &character).last().unwrap()));
        assert!(last_row.top >= list_box.top && last_row.top + last_row.height <= list_box.top + list_box.height + 1.0, "{theme_name}: {last_row:?} in {list_box:?}");
    }
}
