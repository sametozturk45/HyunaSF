//! Unit tests of `src/shared/assets/src/formats/skill_catalog.rs`; compiled into that module as its `tests` child.

use super::*;

/// A line of `skilldesc.txt` with the columns the reader uses; the rest is left empty.
fn description_line(vnum: &str, job_word: &str, names: [&str; 3], attribute: &str, icon_name: &str) -> String {
    let mut columns = vec![""; 23];
    (columns[0], columns[1], columns[2], columns[3], columns[4]) = (vnum, job_word, names[0], names[1], names[2]);
    (columns[5], columns[6], columns[8], columns[10], columns[12]) = ("Cuts fast.", "Melee", "Grows with STR", attribute, icon_name);
    columns.join("\t")
}

fn table_line(vnum: &str, maximum_level: &str, column_count: usize) -> String {
    let mut columns = vec![""; column_count];
    (columns[0], columns[4]) = (vnum, maximum_level);
    columns.join("\t")
}

#[test]
fn an_active_skill_has_a_name_and_an_icon_per_grade() {
    let file = description_line("1", "WARRIOR", ["Slash", "Great slash", "Storm slash"], "ATTACK_SKILL|NEED_TARGET", "samyeon");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254);
    let skill = catalog.get(1).unwrap();
    assert_eq!((skill.kind, skill.name(), &skill.grade_names[2], skill.maximum_level, skill.cannot_level_up), (SkillKind::Active, "Slash", &"Storm slash".to_owned(), 20, false));
    assert_eq!((skill.description.as_str(), skill.conditions.as_slice()), ("Cuts fast.", ["Melee".to_owned(), "Grows with STR".to_owned()].as_slice()));
    let icons = skill.grade_icon_paths.as_ref().unwrap();
    assert_eq!((icons[0].as_str(), icons[2].as_str()), ("d:/ymir work/ui/skill/warrior/samyeon_01.sub", "d:/ymir work/ui/skill/warrior/samyeon_03.sub"));
}

#[test]
fn other_kinds_have_one_icon_and_riding_is_the_exception() {
    let file = [
        description_line("121", "SUPPORT", ["Leadership", "", ""], "PASSIVE|CANNOT_LEVEL_UP", "tongsol"),
        description_line("130", "SUPPORT", ["Riding", "", ""], "", "riding"),
        description_line("137", "HORSE", ["Wild attack", "", ""], "", "wildattack"),
        description_line("151", "guild", ["Dragon eyes", "", ""], "", "yongan"),
        description_line("200", "MOUNT_UPGRADE", ["Mount", "", ""], "", "mount"),
    ]
    .join("\r\n");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254);
    let (leadership, riding) = (catalog.get(121).unwrap(), catalog.get(130).unwrap());
    assert_eq!((leadership.kind, leadership.cannot_level_up, &leadership.grade_names[1]), (SkillKind::Support, true, &"Leadership".to_owned()), "a grade without a name has the first one");
    assert_eq!(leadership.grade_icon_paths.as_ref().unwrap().each_ref().map(String::as_str), ["d:/ymir work/ui/skill/common/support/tongsol.sub"; 3]);
    assert_eq!(riding.grade_icon_paths.as_ref().unwrap()[1], "d:/ymir work/ui/skill/common/support/riding_02.sub");
    assert_eq!((catalog.get(137).unwrap().kind, catalog.get(151).unwrap().kind), (SkillKind::Horse, SkillKind::Guild));
    assert_eq!(catalog.get(200).map(|skill| (skill.kind, skill.grade_icon_paths.is_none())), Some((SkillKind::Active, true)), "a job word without an icon folder");
}

#[test]
fn lines_that_name_no_skill_are_left_out() {
    let file = [description_line("0", "WARRIOR", ["Nothing", "", ""], "", "x"), description_line("7", "DANCER", ["Unknown job", "", ""], "", "x"), "8".to_owned(), "not a number\tSURA".to_owned(), String::new()].join("\n");
    assert!(SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254).is_empty());
}

#[test]
fn the_skill_table_gives_the_highest_level_when_it_says_one() {
    let descriptions = [description_line("1", "SURA", ["A", "", ""], "", "a"), description_line("2", "SURA", ["B", "", ""], "", "b"), description_line("3", "SURA", ["C", "", ""], "", "c")].join("\n");
    let table = [table_line("1", "40", 27), table_line("2", "1", 27), table_line("3", "7", 26), table_line("9", "40", 27)].join("\r\n");
    let catalog = SkillCatalog::parse(descriptions.as_bytes(), CodePage::Windows1254).with_skill_table(table.as_bytes());
    assert_eq!([1, 2, 3].map(|vnum| catalog.get(vnum).unwrap().maximum_level), [40, 20, 20], "1 says nothing; a line of another column count is skipped");
    assert_eq!(catalog.len(), 3, "the table adds no skills");
}

/// The real Turkish tables: silent when the packs are not in the repository.
#[test]
fn the_real_tables_describe_the_job_skills() {
    let Some(packs) = crate::formats::test_packs::packs() else { return };
    let catalog = SkillCatalog::from_packs(&packs, "tr").unwrap();
    assert!(catalog.len() > 100, "{} skills", catalog.len());
    for vnum in [1, 31, 61, 91, 121, 130, 137] {
        let skill = catalog.get(vnum).unwrap_or_else(|| panic!("no skill {vnum}"));
        println!("{vnum}: {:?} {} (en çok {}) {:?}", skill.kind, skill.name(), skill.maximum_level, skill.grade_icon_paths.as_ref().map(|icons| &icons[0]));
        assert!(!skill.name().is_empty() && !skill.name().contains(char::REPLACEMENT_CHARACTER));
        let icons = skill.grade_icon_paths.as_ref().unwrap_or_else(|| panic!("skill {vnum} has no icon"));
        assert!(icons.iter().all(|icon| packs.read(icon).is_ok()), "the icons of skill {vnum} are in the packs: {icons:?}");
    }
}

/// A line of `skilldesc.txt` of a skill that is used: attribute words, weapon words, motion number and how many
/// grades have a motion of their own.
fn usable_skill_line(vnum: &str, attribute: &str, weapon: &str, motion_index: &str, motion_grade_count: &str) -> String {
    let mut columns: Vec<String> = description_line(vnum, "SURA", ["Finger strike", "", ""], attribute, "swaeryeong").split('\t').map(str::to_owned).collect();
    (columns[11], columns[13], columns[14]) = (weapon.to_owned(), motion_index.to_owned(), motion_grade_count.to_owned());
    columns.join("\t")
}

#[test]
fn attribute_and_weapon_words_say_how_a_skill_is_used() {
    let file = usable_skill_line("63", "STANDING_SKILL|TOGGLE|WEAPON_LIMITATION|NO_SUCH_WORD", "SWORD|DOUBLE_SWORD", "3", "4");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254);
    let skill = catalog.get(63).unwrap();
    assert!(skill.attributes.contains(SkillAttributes::TOGGLE.with(SkillAttributes::STANDING_SKILL)));
    assert!(!skill.attributes.contains(SkillAttributes::ATTACK_SKILL));
    // Sword 0 and dagger 1 (the double sword's number) are named; the bow 2 and the empty hand are not.
    assert_eq!([Some(0), Some(1), Some(2), None, Some(31), Some(200)].map(|weapon| skill.allows_weapon(weapon)), [true, true, false, false, false, false]);
}

#[test]
fn a_skill_without_a_weapon_limitation_takes_any_weapon() {
    let file = usable_skill_line("61", "ATTACK_SKILL|MELEE_ATTACK|NEED_TARGET", "", "1", "4");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254);
    assert_eq!([Some(2), None].map(|weapon| catalog.get(61).unwrap().allows_weapon(weapon)), [true, true]);
}

#[test]
fn every_grade_with_a_motion_of_its_own_plays_it() {
    let file = [usable_skill_line("61", "", "", "1", "4"), usable_skill_line("62", "", "", "2", "2"), usable_skill_line("63", "", "", "", "4")].join("\n");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254);
    assert_eq!([0, 1, 3].map(|grade| catalog.get(61).unwrap().motion_index_at(grade)), [Some(1), Some(26), Some(76)]);
    // Grades beyond the ones with a motion fall back to the first grade's.
    assert_eq!([1, 2].map(|grade| catalog.get(62).unwrap().motion_index_at(grade)), [Some(27), Some(2)]);
    // An empty motion column is a skill without a motion.
    assert_eq!(catalog.get(63).unwrap().motion_index_at(0), None);
}

#[test]
fn the_skill_table_gives_cost_cool_down_and_range() {
    let file = [usable_skill_line("61", "ATTACK_SKILL|MELEE_ATTACK|NEED_TARGET", "", "1", "4"), usable_skill_line("66", "ATTACK_SKILL|NEED_TARGET", "", "6", "4")].join("\n");
    let table_line = |vnum: &str, cost: &str, cooldown: &str, range: &str| {
        let mut columns = vec![""; 27];
        (columns[0], columns[4], columns[8], columns[11], columns[25]) = (vnum, "1", cost, cooldown, range);
        columns.join("\t")
    };
    let table = [table_line("61", "30+140*k", "10", "0"), table_line("66", "30+120*k", "12", "1800")].join("\n");
    let catalog = SkillCatalog::parse(file.as_bytes(), CodePage::Windows1254).with_skill_table(table.as_bytes());
    let (melee, ranged) = (catalog.get(61).unwrap(), catalog.get(66).unwrap());
    assert_eq!((melee.cost_formula.as_str(), melee.cooldown_formula.as_str()), ("30+140*k", "10"));
    // A melee skill has the melee range whatever the table says; the others have the table's.
    assert_eq!((melee.target_range(), ranged.target_range()), (170, 1800));
}
