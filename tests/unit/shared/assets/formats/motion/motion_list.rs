//! Unit tests of `src/shared/assets/src/formats/motion/motion_list.rs`; compiled into that module as its `tests` child.

use super::*;
use motion_name::*;

#[test]
fn type_words_are_cut_like_the_client() {
    assert_eq!(motion_name_of_type("WAIT"), Some(WAIT));
    assert_eq!(motion_name_of_type("WAIT3"), Some(WAIT));
    assert_eq!(motion_name_of_type("WAITS"), Some(WAIT));
    assert_eq!(motion_name_of_type("NORMAL_ATTACK3"), Some(NORMAL_ATTACK));
    assert_eq!(motion_name_of_type("SKILL2"), Some(SKILL + 122));
    assert_eq!(motion_name_of_type("SPECIAL_ATTACK1"), None);
    assert_eq!(motion_name_of_type("wait"), None);
    assert_eq!(motion_name_of_type("DIG"), None);
    assert_eq!(motion_name_of_type("W"), None);
}

#[test]
fn a_list_is_registered_with_the_client_quirks() {
    let list = MotionList::parse(b"GENERAL WAIT 00.msa 100\r\nGENERAL FRONT_DAMAGE 30.msa 50\r\n\r\nGENERAL COMMAND1 x.msa 0\nGENERAL RUN1 03.msa\r\n");
    let names: Vec<(MotionName, &str, u8)> = list.entries.iter().map(|entry| (entry.name, entry.file.as_str(), entry.percentage)).collect();
    assert_eq!(names, [(WAIT, "00.msa", 100), (DAMAGE, "30.msa", 50), (DAMAGE, "30.msa", 50), (RUN, "03.msa", 0), (RUN, "03.msa", 0), (SPAWN, "30.msa", 0)], "the empty line repeats the damage line; the unknown COMMAND1 line still sets the percentage to 0; the empty last line repeats the run line");
    assert_eq!(list.unknown_type_words, ["COMMAND1"]);
    let registrations = list.registrations("d:/ymir work/monster/wolf/");
    assert_eq!(registrations[0].motion_file, "d:/ymir work/monster/wolf/00.msa");
    assert!(registrations.iter().all(|registration| registration.mode == MotionMode::General));
}

#[test]
fn an_empty_line_repeats_the_previous_motion() {
    let list = MotionList::parse(b"GENERAL WAIT 00.msa 100\n\r\nGENERAL SPAWN 01.msa 0");
    let files: Vec<&str> = list.entries.iter().map(|entry| entry.file.as_str()).collect();
    assert_eq!(files, ["00.msa", "00.msa", "01.msa"], "\\n\\r is one break, the following \\n an empty line");
    assert_eq!(scan_decimal("100abc"), Some(100));
    assert_eq!(scan_decimal("-5"), Some(-5));
    assert_eq!(scan_decimal("x"), None);
}
