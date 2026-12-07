//! Unit tests of `src/db/src/building.rs`; compiled into that module as its `tests` child.

use super::*;

fn request(vnum: u32) -> CreateObject {
    CreateObject { vnum, land_id: 3, map_index: 1, x: 10, y: 20, x_rot: 0.5, y_rot: 0.0, z_rot: 90.0 }
}

#[test]
fn objects_start_with_no_life_and_are_listed_by_id() {
    let mut book = BuildingBook::default();
    book.add_object(9, &request(14_000));
    let created = book.add_object(4, &request(14_001));
    assert_eq!((created.id, created.land_id, created.life, created.z_rot), (4, 3, 0, 90.0));
    assert_eq!(book.objects().iter().map(|object| object.id).collect::<Vec<_>>(), vec![4, 9]);
    assert!(book.remove_object(4).is_some());
    assert!(book.remove_object(4).is_none());
}

#[test]
fn a_land_changes_owner_only_when_it_exists() {
    let mut book = BuildingBook::default();
    book.load(vec![Land { id: 7, guild_id: 0, ..Land::default() }, Land { id: 8, guild_id: 1, ..Land::default() }], Vec::new());
    assert_eq!(book.assign_land(8, 55).unwrap().guild_id, 55);
    assert_eq!(book.assign_land(7, 0).unwrap().guild_id, 0);
    assert!(book.assign_land(99, 1).is_none());
    assert_eq!(book.lands().iter().map(|land| land.guild_id).collect::<Vec<_>>(), vec![0, 55]);
}
