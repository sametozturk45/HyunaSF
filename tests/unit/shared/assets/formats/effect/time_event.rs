//! Unit tests of `src/shared/assets/src/formats/effect/time_event.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn tables_read_and_sample() {
    let group = TokenGroup::parse(b"List TimeEventAlpha\n{\n0 0\n0.5 1\n1 0.5\n9\n}\nList Empty\n{\n}\n").unwrap();
    let table = TimeEventTable::read(&group, "timeeventalpha").unwrap();
    assert_eq!(table.events.len(), 3, "the odd trailing value is dropped");
    assert_eq!(table.sample(-1.0), Some(0.0));
    assert_eq!(table.sample(0.25), Some(0.5));
    assert_eq!(table.sample(0.75), Some(0.75));
    assert_eq!(table.sample(5.0), Some(0.5));
    assert_eq!(TimeEventTable::read(&group, "empty").unwrap().sample(0.0), None);
    assert!(TimeEventTable::read(&group, "missing").is_none());
    assert_eq!(TimeEventTable::constant(3.0).sample(9.0), Some(3.0));
}

#[test]
fn position_keys_read_both_moving_types() {
    let group = TokenGroup::parse(b"List TimeEventPosition\n{\n0 \"MOVING_TYPE_DIRECT\" 1 2 3\n0.5 \"MOVING_TYPE_BEZIER_CURVE\" 4 5 6 7 8 9\n}\n").unwrap();
    let keys = read_position_keys(&group).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].position, [1.0, 2.0, 3.0]);
    assert_eq!(keys[1].moving_type, MovingType::BezierCurve { control_point: [7.0, 8.0, 9.0] });
    let broken = TokenGroup::parse(b"List TimeEventPosition\n{\n0 \"MOVING_TYPE_JUMP\" 1 2 3\n}\n").unwrap();
    assert!(read_position_keys(&broken).is_none());
    assert_eq!(read_position_keys(&TokenGroup::default()), Some(Vec::new()));
}
