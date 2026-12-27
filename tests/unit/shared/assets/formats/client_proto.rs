//! Unit tests of `src/shared/assets/src/formats/client_proto.rs`; compiled into that module as its `tests` child.

use super::test_support::*;
use super::*;
use crate::formats::compressed_object::{MAGIC as LZO_MAGIC, SNAPPY_MAGIC};

#[test]
fn item_table_round_trips_in_both_variants() {
    for (record_size, object_magic) in [(156, LZO_MAGIC), (199, SNAPPY_MAGIC)] {
        let sword = item_record(19, 0, b"sword+9", b"K\xFDl\xFD\xE7+9", record_size);
        let longest_name = [b'x'; NAME_FIELD_SIZE - 1];
        let range = item_record(110_000, 99, b"dragon stone", &longest_name, record_size);
        let table = ClientItemTable::decode(&item_proto_file(&[sword, range], record_size, &TEST_KEY, object_magic), &TEST_KEY).unwrap();
        assert_eq!((table.len(), table.record_size(), table.is_empty()), (2, record_size, false));

        let records: Vec<_> = table.records().collect();
        assert_eq!((records[0].vnum(), records[0].vnum_range(), records[0].last_vnum()), (19, 0, 19));
        // The filler after the terminator is not part of the name.
        assert_eq!(records[0].internal_name_bytes(), b"sword+9");
        assert_eq!(records[0].name_bytes(), b"K\xFDl\xFD\xE7+9");
        assert_eq!((records[1].vnum(), records[1].vnum_range(), records[1].last_vnum()), (110_000, 99, 110_099));
        assert_eq!(records[1].name_bytes(), longest_name);
    }
}

#[test]
fn item_details_are_read_from_the_156_byte_layout_only() {
    let details = ClientItemDetails { item_type: 2, sub_type: 0, size: 2, anti_flags: 0x0004_0001, flags: 0x0000_4005, wear_flags: 0x0000_0001, sell_price: 70_000, limits: [ItemTypedValue { kind: 1, value: 61 }, ItemTypedValue::default()], applies: [ItemTypedValue { kind: 1, value: 500 }, ItemTypedValue::default(), ItemTypedValue { kind: 9, value: -3 }], values: [0, 12, 0, 7, -1, 100_000], specular: 60 };
    let table = ClientItemTable::decode(&item_proto_file(&[detailed_item_record(11_299, 0, b"armor", details)], 156, &TEST_KEY, LZO_MAGIC), &TEST_KEY).unwrap();
    assert_eq!(table.records().next().unwrap().details(), Some(details));
    let gf_table = ClientItemTable::decode(&item_proto_file(&[item_record(1, 0, b"a", b"b", 199)], 199, &TEST_KEY, SNAPPY_MAGIC), &TEST_KEY).unwrap();
    assert_eq!(gf_table.records().next().unwrap().details(), None);
}

#[test]
fn mob_table_round_trips_and_detects_its_record_size() {
    for (record_size, object_magic) in [(255, LZO_MAGIC), (288, SNAPPY_MAGIC)] {
        let records = [mob_record(101, b"wild dog", b"Yabani K\xF6pek", record_size), mob_record(691, b"chief orc", b"Ork Reisi", record_size)];
        let table = ClientMobTable::decode(&mob_proto_file(&records, &TEST_KEY, object_magic), &TEST_KEY).unwrap();
        assert_eq!((table.len(), table.record_size(), table.is_empty()), (2, record_size, false));
        let second = table.records().nth(1).unwrap();
        assert_eq!((second.vnum(), second.name_bytes(), second.internal_name_bytes()), (691, &b"Ork Reisi"[..], &b"chief orc"[..]));
    }
}

#[test]
fn a_name_field_without_terminator_is_taken_whole() {
    assert_eq!(c_string_bytes(&[b'x'; NAME_FIELD_SIZE]).len(), NAME_FIELD_SIZE);
    assert_eq!(c_string_bytes(b"ab\0\xfe\xfe"), b"ab");
    assert_eq!(c_string_bytes(b"\0\xfe"), b"");
}

#[test]
fn malformed_files_are_errors() {
    let file = item_proto_file(&[item_record(1, 0, b"a", b"b", 156)], 156, &TEST_KEY, LZO_MAGIC);
    assert_eq!(ClientItemTable::decode(&file[..10], &TEST_KEY), Err(ClientProtoError::Truncated));
    assert_eq!(ClientItemTable::decode(&file[..file.len() - 1], &TEST_KEY), Err(ClientProtoError::Truncated));
    assert_eq!(ClientItemTable::decode(&file, &[1, 2, 3, 4]), Err(ClientProtoError::Container(CompressedObjectError::WrongKey)));
    assert_eq!(ClientMobTable::decode(&file, &TEST_KEY), Err(ClientProtoError::UnknownMagic(*b"MIPX")));
    assert_eq!(ClientItemTable::decode(&mob_proto_file(&[vec![0u8; 255]], &TEST_KEY, LZO_MAGIC), &TEST_KEY), Err(ClientProtoError::UnknownMagic(*b"MMPT")));

    let mut wrong_version = file.clone();
    wrong_version[4] = 2;
    assert_eq!(ClientItemTable::decode(&wrong_version, &TEST_KEY), Err(ClientProtoError::UnsupportedVersion(2)));
    let mut wrong_stride = file.clone();
    wrong_stride[8] = 157;
    assert_eq!(ClientItemTable::decode(&wrong_stride, &TEST_KEY), Err(ClientProtoError::UnsupportedRecordSize(157)));
    let mut wrong_count = file;
    wrong_count[12] = 2;
    assert_eq!(ClientItemTable::decode(&wrong_count, &TEST_KEY), Err(ClientProtoError::SizeMismatch { decoded_size: 156, element_count: 2, record_size: 156 }));

    let mob_file = mob_proto_file(&[vec![0u8; 240]], &TEST_KEY, LZO_MAGIC);
    assert_eq!(ClientMobTable::decode(&mob_file, &TEST_KEY), Err(ClientProtoError::UnsupportedRecordSize(240)));
}

#[test]
fn an_empty_mob_table_decodes() {
    let object = encrypted_object(&[0u8; 4], &TEST_KEY, LZO_MAGIC);
    let mut file = MOB_MAGIC.to_vec();
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&(object.len() as u32).to_le_bytes());
    file.extend_from_slice(&object);
    let table = ClientMobTable::decode(&file, &TEST_KEY).unwrap();
    assert!(table.is_empty());
    assert_eq!(table.records().len(), 0);
}
