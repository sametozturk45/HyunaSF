//! Unit tests of `src/shared/assets/src/formats/character/item_catalog.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::client_proto::test_support::{TEST_KEY, detailed_item_record, item_proto_file};
use crate::formats::compressed_object::MAGIC as LZO_MAGIC;

fn catalog() -> ItemCatalog {
    let armor = ClientItemDetails { item_type: item_type::ARMOR, sub_type: armor_sub_type::BODY, values: [0, 0, 0, 7, 0, 0], specular: 60, ..ClientItemDetails::default() };
    let records = [detailed_item_record(11_200, 0, b"Z\xFDrh", armor), detailed_item_record(110_000, 99, b"stone", ClientItemDetails::default()), detailed_item_record(40, 0, b"no model", ClientItemDetails::default())];
    let item_table = ClientItemTable::decode(&item_proto_file(&records, 156, &TEST_KEY, LZO_MAGIC), &TEST_KEY).unwrap();
    let asset_table = ItemAssetTable::parse(b"11200\tARMOR\ticon/item/11200.tga\r\n10\tWEAPON\ticon/item/00010.tga\td:/ymir work/item/weapon/00010.gr2\r\n");
    ItemCatalog::new(&item_table, &asset_table, ItemScaleTable::parse(b"85001\tJOB_SURA\tM\t73\t77\t73\r\n"), CodePage::Windows1254)
}

#[test]
fn descriptions_are_taken_for_known_items_and_may_lack_their_last_fields() {
    let mut catalog = ItemCatalog::default();
    for vnum in [19, 27001] {
        catalog.insert(ItemEntry { vnum, ..ItemEntry::default() });
    }
    catalog.add_descriptions(b"19\tSword+9\t\r\n27001\tRed Potion\tHeals a little.\tPotion\r\n5\tUnknown\tNot in the catalog.\tx\r\nnot a line\r\n", CodePage::for_language_code("tr"));
    let texts_of = |vnum: u32| catalog.get(vnum).map(|entry| (entry.description.as_str(), entry.summary.as_str()));
    assert_eq!(texts_of(19), Some(("", "")));
    assert_eq!(texts_of(27001), Some(("Heals a little.", "Potion")));
    assert_eq!(texts_of(5), None);
}

#[test]
fn the_tables_merge_like_the_client() {
    let catalog = catalog();
    assert_eq!(catalog.len(), 4);
    let armor = catalog.get(11_200).unwrap();
    assert_eq!((armor.in_item_table, armor.look_value(), armor.icon_path.as_deref(), armor.model_path.as_deref()), (true, 7, Some("icon/item/11200.tga"), None));
    assert!((armor.specular_power() - 0.6).abs() < 1e-6);
    // Names are in the language's code page (ı = 0xFD in windows-1254); an item without a model drops as a bag.
    assert_eq!((armor.name.as_str(), armor.drop_model_path()), ("Zırh", DEFAULT_DROP_MODEL_PATH));
    // Only in the asset list: exists with a zeroed table.
    let sword = catalog.get(10).unwrap();
    assert_eq!((sword.name.as_str(), sword.drop_model_path()), ("", "d:/ymir work/item/weapon/00010.gr2"));
    assert_eq!((sword.in_item_table, sword.details, sword.model_path.as_deref()), (false, ClientItemDetails::default(), Some("d:/ymir work/item/weapon/00010.gr2")));
    // Only in the item table: exists without a model.
    assert_eq!(catalog.get(40).unwrap().model_path, None);
    assert!(catalog.get(0).is_none() && catalog.get(41).is_none());
    assert!(catalog.scale(85_003, PlayerRace::SuraMale).is_some() && catalog.scale(85_003, PlayerRace::SuraFemale).is_none());
}

#[test]
fn a_range_row_answers_for_the_vnums_strictly_inside_it() {
    let catalog = catalog();
    assert_eq!(catalog.get(110_000).unwrap().vnum, 110_000);
    assert_eq!(catalog.get(110_050).unwrap().vnum, 110_000);
    assert_eq!(catalog.get(110_098).unwrap().vnum, 110_000);
    assert!(catalog.get(110_099).is_none(), "the client's upper bound is exclusive");
}

#[test]
fn inserting_replaces_an_item() {
    let mut catalog = catalog();
    catalog.insert(ItemEntry { vnum: 110_000, ..ItemEntry::default() });
    assert!(catalog.get(110_050).is_none(), "the range row is gone");
    catalog.insert(ItemEntry { vnum: 200, vnum_range: 10, ..ItemEntry::default() });
    assert_eq!(catalog.get(205).unwrap().vnum, 200);
}
