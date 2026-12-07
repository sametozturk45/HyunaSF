//! Unit tests of `src/client/app/src/property_catalog.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn only_property_files_are_recognized() {
    assert!(is_property_path("property/b/house_01.prb"));
    assert!(is_property_path("property/tree/pine.prt"));
    assert!(!is_property_path("property/reserve"));
    assert!(!is_property_path("property/readme.txt"));
    assert!(!is_property_path("d:/ymir work/zone/a.prb"));
    assert!(!is_property_path("property/.pr"));
}

#[test]
fn properties_are_found_by_crc_and_later_ones_replace_earlier_ones() {
    let property = |name: &str| ObjectProperty::parse(format!("YPRT\r\n42\r\npropertytype \"Building\"\r\npropertyname \"{name}\"\r\nbuildingfile \"d:/a.gr2\"\r\n").as_bytes()).unwrap();
    let mut catalog = PropertyCatalog::default();
    assert!(catalog.is_empty());
    catalog.insert(property("first"));
    catalog.insert(property("second"));
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog.get(42).unwrap().name, "second");
    assert!(catalog.get(7).is_none());
}

#[test]
fn a_property_without_its_file_never_replaces_one_that_can_be_drawn() {
    let property = |name: &str| ObjectProperty::parse(format!("YPRT\r\n42\r\npropertytype \"Tree\"\r\npropertyname \"{name}\"\r\ntreefile \"d:/{name}.spt\"\r\n").as_bytes()).unwrap();
    let mut catalog = PropertyCatalog::default();
    catalog.insert_checked(property("missing-first"), false);
    assert_eq!(catalog.get(42).unwrap().name, "missing-first", "better than nothing");
    catalog.insert_checked(property("missing-second"), false);
    assert_eq!(catalog.get(42).unwrap().name, "missing-second", "among equals the later one wins");
    catalog.insert_checked(property("there"), true);
    catalog.insert_checked(property("missing-third"), false);
    assert_eq!(catalog.get(42).unwrap().name, "there");
    catalog.insert_checked(property("there-too"), true);
    assert_eq!(catalog.get(42).unwrap().name, "there-too");
}
