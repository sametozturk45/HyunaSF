//! Unit tests of `src/shared/assets/src/formats/character/item_scale.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_line_covers_the_five_grades_of_a_sash() {
    let table = ItemScaleTable::parse(b"85001\tJOB_ASSASSIN\tM\t62\t68\t62\r\n85001\tJOB_SHAMAN\tF\t65\t65\t65\t1.5\r\n\r\nbroken\tline\r\n");
    assert_eq!(table.len(), 10);
    assert_eq!(table.rejected_lines, [4]);
    let male_assassin = table.get(85_004, PlayerRace::AssassinMale).unwrap();
    assert!((male_assassin.scale[0] - 0.62).abs() < 1e-6 && (male_assassin.scale[1] - 0.68).abs() < 1e-6);
    assert_eq!(male_assassin.particle_scale, 1.0);
    assert_eq!(table.get(85_001, PlayerRace::ShamanFemale).unwrap().particle_scale, 1.5);
    assert!(table.get(85_006, PlayerRace::AssassinMale).is_none(), "the sixth vnum is the next sash");
    assert!(table.get(85_001, PlayerRace::AssassinFemale).is_none(), "the other sex has its own line");
}
