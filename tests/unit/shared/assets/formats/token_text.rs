//! Unit tests of `src/shared/assets/src/formats/token_text.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn lines_split_on_blanks_and_quotes() {
    assert_eq!(split_line("  MapSize\t4   5 ").unwrap(), ["MapSize", "4", "5"]);
    assert_eq!(split_line("File \"d:\\ymir work\\a b.dds\" 1").unwrap(), ["File", "d:\\ymir work\\a b.dds", "1"]);
    assert_eq!(split_line("AreaName \"\"").unwrap(), ["AreaName", ""]);
    assert_eq!(split_line(" \t "), None);
    assert_eq!(split_line("Name \"never closed"), None);
}

#[test]
fn client_lines_follow_the_memory_loader() {
    assert_eq!(client_text_lines(b"a\r\nb\n\nc\n\r\nd"), ["a", "b", "c", "", "d"]);
    assert_eq!(client_text_lines(b"a\r\n"), ["a", ""]);
    assert_eq!(client_text_lines(b""), [""]);
    assert_eq!(client_text_lines(b"\xb0\nx\ny").len(), 2, "a high byte swallows the line break after it");
}

#[test]
fn numbers_parse_like_the_c_library() {
    assert_eq!(parse_integer("  42abc"), 42);
    assert_eq!(parse_integer("-7.9"), -7);
    assert_eq!(parse_integer("abc"), 0);
    assert_eq!(parse_integer("99999999999999999999999"), i64::MAX);
    assert_eq!(parse_unsigned_32("2293772607"), 2_293_772_607);
    assert_eq!(parse_unsigned_32("-2001194689"), 2_293_772_607);
    assert_eq!(parse_real("0.500000"), 0.5);
    assert_eq!(parse_real("-12.25#rest"), -12.25);
    assert_eq!(parse_real(".5"), 0.5);
    assert_eq!(parse_real("1e3"), 1000.0);
    assert_eq!(parse_real("2e"), 2.0);
    assert_eq!(parse_real("-"), 0.0);
    assert_eq!(parse_real("."), 0.0);
    assert_eq!(parse_real("text"), 0.0);
}

#[test]
fn keyed_file_reads_lines_and_blocks() {
    let file = KeyedTokenFile::parse(b"ScriptType\tMapSetting\r\n\r\nMapSize 4 5\nStart Object000\n  1.5 -2.5 3\n  77\nEnd Object\nMapSize 9 9\nAreaDataFile\n");
    assert_eq!(file.first("scripttype"), Some("MapSetting"));
    assert_eq!(file.tokens("mapsize").unwrap(), ["4", "5"], "the first of a repeated key wins");
    assert_eq!(file.tokens("object000").unwrap(), ["1.5", "-2.5", "3", "77"]);
    assert!(file.contains("areadatafile"));
    assert_eq!(file.tokens("areadatafile").unwrap().len(), 0);
    assert!(file.expect_script_type("MapSetting", "setting.txt").is_ok());
    assert!(file.expect_script_type("AreaProperty", "setting.txt").is_err());
    assert!(file.required("viewradius", "setting.txt").is_err());
}

#[test]
fn keyed_file_survives_a_block_that_never_ends() {
    let file = KeyedTokenFile::parse(b"Start\nStart Object000\n1 2 3");
    assert_eq!(file.tokens("object000"), None, "the nameless block swallowed the rest");
    let file = KeyedTokenFile::parse(b"Start Object000\n1 2 3");
    assert_eq!(file.tokens("object000").unwrap(), ["1", "2", "3"]);
}

#[test]
fn grouped_file_reads_nested_groups_and_lists() {
    let text = b"ScriptType EnvrionmentData\nGroup Fog\n{\n  Enable 1\n  Color 0.5 0.25 1 1\n  Group Inner\n  {\n    AlphaSrc 258\n  }\n}\nGroup SkyBox\n{\n  List Gradient\n  {\n    1 2 3 4\n\n    5 6 7 8\n  }\n  Name \"\"\n}\n";
    let top = TokenGroup::parse(text).unwrap();
    assert_eq!(top.text("scripttype"), Some("EnvrionmentData"));
    let fog = top.child("fog").unwrap();
    assert_eq!(fog.boolean("enable"), Some(true));
    assert_eq!(fog.reals::<4>("color"), Some([0.5, 0.25, 1.0, 1.0]));
    assert_eq!(fog.reals::<3>("color"), None);
    assert_eq!(fog.child("inner").unwrap().byte("alphasrc"), Some(2));
    let sky_box = top.child("skybox").unwrap();
    assert_eq!(sky_box.tokens("gradient").unwrap().len(), 8);
    assert_eq!(sky_box.text("name"), Some(""));
    assert_eq!(sky_box.real("missing"), None);
}

#[test]
fn grouped_file_follows_the_client_quirks() {
    // A value-less key at the top ends the file without an error.
    let top = TokenGroup::parse(b"A 1\nBroken\nB 2\n").unwrap();
    assert_eq!(top.text("a"), Some("1"));
    assert_eq!(top.text("b"), None);
    // A group line with a missing name is skipped; its braces then belong to the enclosing group.
    let top = TokenGroup::parse(b"Group\n{\n C 3\n}\n D 4\n").unwrap();
    assert_eq!(top.text("c"), Some("3"));
    assert_eq!(top.text("d"), None, "the closing brace ended the top group");
    assert_eq!(TokenGroup::parse(b"A 1\nB 2\n").unwrap().keys().count(), 2);
}

#[test]
fn grouped_file_rejects_unbalanced_braces() {
    assert!(TokenGroup::parse(b"Group Fog\n{\n Enable 1\n").is_err());
    assert!(TokenGroup::parse(b"Enable 1\n}\n").is_err());
    assert!(TokenGroup::parse(b"Group Fog\n Enable 1\n}\n").is_err(), "a group without its opening brace");
    assert!(TokenGroup::parse(b"Group Fog\n{\n Enable\n}\n").is_err(), "a value-less key inside a group");
    let deep = "Group G\n{\n".repeat(100);
    assert!(TokenGroup::parse(deep.as_bytes()).is_err());
}
