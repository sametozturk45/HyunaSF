//! Unit tests of `src/shared/assets/src/formats/monster_names.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::client_proto::test_support::{TEST_KEY, mob_proto_file, mob_record, ranked_mob_record, typed_mob_record};
use crate::formats::compressed_object::MAGIC as LZO_MAGIC;

#[test]
fn names_are_decoded_in_the_language_code_page() {
    // "Aç Kurt" and "Vahşi Köpek" in windows-1254 (ç = 0xE7, ş = 0xFE, ö = 0xF6).
    let records = [mob_record(102, b"wolf", b"A\xE7 Kurt", 255), mob_record(101, b"dog", b"Vah\xFEi K\xF6pek", 255), mob_record(900, b"unnamed", b"", 255)];
    let mob_table = ClientMobTable::decode(&mob_proto_file(&records, &TEST_KEY, LZO_MAGIC), &TEST_KEY).unwrap();
    let names = MonsterNameTable::new(&mob_table, CodePage::Windows1254);
    assert_eq!((names.get(102), names.get(101)), (Some("Aç Kurt"), Some("Vahşi Köpek")));
    assert_eq!((names.get(900), names.get(7), names.len()), (None, None, 2));
}

#[test]
fn the_standing_of_a_monster_is_its_level_and_rank() {
    for record_size in crate::formats::client_proto::MOB_RECORD_SIZES {
        let records = [ranked_mob_record(691, b"Ork Reisi", 4, 50, record_size), mob_record(101, b"dog", b"", record_size)];
        let mob_table = ClientMobTable::decode(&mob_proto_file(&records, &TEST_KEY, LZO_MAGIC), &TEST_KEY).unwrap();
        let names = MonsterNameTable::new(&mob_table, CodePage::Windows1254);
        assert_eq!(names.standing(691), Some(MonsterStanding { level: 50, rank: 4 }));
        // A record without a name still says how strong the monster is.
        assert_eq!((names.standing(101), names.standing(7)), (Some(MonsterStanding { level: 0, rank: 0 }), None));
    }
}

#[test]
fn the_kind_of_an_actor_comes_from_its_record() {
    for record_size in crate::formats::client_proto::MOB_RECORD_SIZES {
        let records = [typed_mob_record(9001, b"Silah Saticisi", 1, record_size), typed_mob_record(10002, b"Gecit", 3, record_size), mob_record(101, b"dog", b"", record_size)];
        let mob_table = ClientMobTable::decode(&mob_proto_file(&records, &TEST_KEY, LZO_MAGIC), &TEST_KEY).unwrap();
        let names = MonsterNameTable::new(&mob_table, CodePage::Windows1254);
        assert_eq!((names.actor_type(9001), names.actor_type(10002), names.actor_type(101), names.actor_type(7)), (Some(1), Some(3), Some(0), None));
    }
}

/// The real Turkish table: wild dogs are the weakest sort, the orc chief is a boss.
#[test]
fn the_real_table_knows_how_strong_monsters_are() {
    let Some(packs) = crate::formats::test_packs::packs() else { return };
    let names = MonsterNameTable::from_packs(&packs, "tr").unwrap();
    let standings: Vec<MonsterStanding> = [101, 691].into_iter().map(|vnum| names.standing(vnum).unwrap()).collect();
    println!("{standings:?}");
    assert_eq!(standings[0], MonsterStanding { level: 1, rank: 0 });
    assert_eq!(standings[1].rank, 4);
}

/// The real Turkish table: silent when the packs are not in the repository.
#[test]
fn the_real_table_names_the_first_monsters() {
    let Some(packs) = crate::formats::test_packs::packs() else { return };
    let names = MonsterNameTable::from_packs(&packs, "tr").unwrap();
    assert!(names.len() > 1000, "{} names", names.len());
    let first_monsters: Vec<&str> = [101, 102, 103, 8001].into_iter().map(|vnum| names.get(vnum).unwrap_or_else(|| panic!("no name for {vnum}"))).collect();
    println!("{first_monsters:?}");
    assert!(first_monsters.iter().all(|name| !name.is_empty() && !name.contains(char::REPLACEMENT_CHARACTER)));
}
