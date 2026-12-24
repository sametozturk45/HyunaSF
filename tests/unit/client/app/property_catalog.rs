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

/// The shipped packs, when they are there: the winners are those of the original client's own table.
#[test]
fn shipped_properties_with_the_same_crc_resolve_as_in_the_original_client() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/client/pack");
    let Ok(packs) = PackCollection::open(&directory) else { return };
    let catalog = PropertyCatalog::load(&packs);
    let tree_of = |crc: u32| catalog.get(crc).and_then(|property| property.main_file()).map(|file| file.replace('\\', "/").to_lowercase());
    assert_eq!(tree_of(714_551_252).as_deref(), Some("d:/ymir work/tree/b2_redoak_rt4.spt"));
    assert_eq!(tree_of(720_392_170).as_deref(), Some("d:/ymir work/tree/b3_beech_rt2.spt"));
}
