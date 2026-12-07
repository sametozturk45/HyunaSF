//! Unit tests of `src/game/src/point_types.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn skill_point_names_map_to_points() {
    assert_eq!(point_by_skill_name("MOV_SPEED"), Some(POINT_MOV_SPEED));
    assert_eq!(point_by_skill_name("att_grade"), Some(POINT_ATT_GRADE_BONUS), "names are not case sensitive");
    assert_eq!(point_by_skill_name(""), Some(POINT_NONE));
    assert_eq!(point_by_skill_name("NOT_A_POINT"), None);
}
