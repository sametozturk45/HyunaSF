//! Unit tests of `src/game/src/character_creation.rs`; compiled into that module as its `tests` child.

use super::*;

fn request() -> PlayerCreate {
    PlayerCreate {
        header: 4,
        index: 0,
        name: FixedCString::from_text("Hero"),
        job: 0,
        shape: 0,
        mount: VALID_MOUNTS[0],
        pet: VALID_PETS[0],
        costume_armor: VALID_COSTUME_ARMORS[0],
        costume_hair: VALID_COSTUME_HAIRS[0],
        costume_weapon: VALID_COSTUME_WEAPONS[0],
        ..PlayerCreate::default()
    }
}

#[test]
fn a_valid_request_builds_the_starting_character_of_the_class() {
    let table = build_new_character(&request(), "someone", 2, None).unwrap();
    assert_eq!(table.name.to_text_lossy(), "Hero");
    assert_eq!((table.level, table.st, table.ht, table.dx, table.iq), (1, 6, 4, 3, 3));
    assert_eq!(table.hp, 600 + 4 * 40);
    assert_eq!(table.sp, 200 + 3 * 20);
    assert_eq!(table.stamina, 800);
    // Empire 2 starts around (52070, 166600).
    assert!((table.x - 52_070).abs() <= START_POSITION_SPREAD && (table.y - 166_600).abs() <= START_POSITION_SPREAD);
    assert_eq!(table.mount_vnum, VALID_MOUNTS[0]);
}

#[test]
fn a_reset_character_is_like_a_new_one_with_the_same_identity() {
    let mut veteran = build_new_character(&request(), "someone", 2, None).unwrap();
    veteran.id = 77;
    (veteran.level, veteran.exp, veteran.gold, veteran.st, veteran.skill_group, veteran.x, veteran.y) = (90, 5_000, 1_000_000, 90, 1, 1, 1);
    let fresh = fresh_table_of(&veteran, 2).unwrap();
    assert_eq!((fresh.id, fresh.name.to_text_lossy(), fresh.mount_vnum), (77, "Hero".to_string(), VALID_MOUNTS[0]));
    assert_eq!((fresh.level, fresh.exp, fresh.gold, fresh.st, fresh.skill_group), (1, 0, 0, 6, 0));
    assert!((fresh.x - 52_070).abs() <= START_POSITION_SPREAD, "back at the start of the empire");
    assert!(fresh_table_of(&PlayerTable { job: 99, ..veteran }, 2).is_none());
}

#[test]
fn the_race_decides_the_class_and_the_model_is_kept() {
    let mut shaman = request();
    shaman.job = 7; // male shaman
    let table = build_new_character(&shaman, "someone", 1, None).unwrap();
    assert_eq!(table.job, 7);
    assert_eq!((table.st, table.ht, table.dx, table.iq), (3, 4, 3, 6));
    assert_eq!(table.hp, 700 + 4 * 40);
}

#[test]
fn names_must_be_two_to_twenty_four_letters_or_digits() {
    let names = None;
    for bad in ["", "a", "has space", "dash-ed", "ünicode", &"x".repeat(25)] {
        assert!(!is_acceptable_name(bad, names), "{bad:?}");
    }
    for good in ["ab", "Hero9", &"x".repeat(24)] {
        assert!(is_acceptable_name(good, names), "{good:?}");
    }
}

#[test]
fn banned_words_and_monster_names_are_refused_in_any_case() {
    let tables = BootTables { banned_words: vec!["badword".into()], mob_names: ["wolf".to_string()].into(), ..BootTables::default() };
    assert!(!is_acceptable_name("xBadWordx", Some(&tables)));
    assert!(!is_acceptable_name("WOLF", Some(&tables)));
    assert!(is_acceptable_name("wolfpack", Some(&tables))); // only the whole name is reserved
}

#[test]
fn invalid_requests_are_refused() {
    let names = None;
    let refuse = |change: &dyn Fn(&mut PlayerCreate)| {
        let mut changed = request();
        change(&mut changed);
        build_new_character(&changed, "someone", 1, names).unwrap_err()
    };
    assert_eq!(refuse(&|r| r.shape = 2), CreateRefusal::Invalid);
    assert_eq!(refuse(&|r| r.job = 9), CreateRefusal::Invalid);
    assert_eq!(refuse(&|r| r.job = 8), CreateRefusal::Invalid, "wolfmen cannot be created");
    assert_eq!(refuse(&|r| r.mount = 1), CreateRefusal::Invalid);
    assert_eq!(refuse(&|r| r.pet = 0), CreateRefusal::Invalid);
    assert_eq!(refuse(&|r| r.costume_weapon = 1), CreateRefusal::Invalid);
    assert_eq!(build_new_character(&request(), "someone", 0, names).unwrap_err(), CreateRefusal::Invalid, "no empire chosen");
}

#[test]
fn a_name_equal_to_the_login_is_reported_as_taken() {
    let refusal = build_new_character(&request(), "Hero", 1, None).unwrap_err();
    assert_eq!(refusal, CreateRefusal::NameIsLogin);
    assert_eq!(refusal.wire_kind(), 1);
}
