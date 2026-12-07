//! Unit tests of `src/shared/assets/src/formats/granny/container.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn single_section_file_round_trips() {
    let mut image = vec![0u8; 16];
    image[8..13].copy_from_slice(b"wolf\0");
    image[4..8].copy_from_slice(&7.5f32.to_le_bytes());
    let file = GrannyFile::parse(&encode_single_section_file(&image, &[(0, 8)], 12, 4)).unwrap();
    assert_eq!(file.revision, 6);
    assert_eq!(file.sections.len(), 1);
    assert_eq!(file.image_size(), 16);
    assert_eq!((file.root_type_address, file.root_object_address), (12, 4));
    assert_eq!(file.pointer(0), Some(8));
    assert_eq!(file.pointer(4), None);
    assert_eq!(file.string_at_pointer(0).as_deref(), Some("wolf"));
    assert_eq!(file.read_f32(4), Some(7.5));
    assert_eq!(file.read_u32(14), None);
}

#[test]
fn bitknit_sections_and_their_fixup_tables_are_expanded() {
    // Section data and fix-up table as BitKnit streams made of one stored quantum.
    let stored_stream = |raw: &[u8]| -> Vec<u8> {
        let mut stream = [bitknit::BITKNIT2_MAGIC.to_le_bytes(), [0, 0]].concat();
        stream.extend_from_slice(raw);
        stream
    };
    let mut image = vec![0u8; 16];
    image[8..13].copy_from_slice(b"wolf\0");
    let fixup_records: Vec<u8> = [0u32, 0, 8].iter().flat_map(|value| value.to_le_bytes()).collect();
    let section_data = stored_stream(&image);
    let fixup_stream = stored_stream(&fixup_records);

    let mut bytes = encode_single_section_file(&image, &[], 12, 4);
    let section_record = MAGIC_BLOCK_SIZE + 0x38;
    let data_offset = section_record + SECTION_RECORD_SIZE;
    bytes.truncate(data_offset);
    bytes.extend_from_slice(&section_data);
    let fixup_offset = bytes.len();
    bytes.extend_from_slice(&(fixup_stream.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&fixup_stream);
    let mut set_field = |position: usize, value: usize| bytes[section_record + position * 4..section_record + position * 4 + 4].copy_from_slice(&(value as u32).to_le_bytes());
    set_field(0, 4);
    set_field(2, section_data.len());
    set_field(7, fixup_offset);
    set_field(8, 1);

    let file = GrannyFile::parse(&bytes).unwrap();
    assert_eq!(file.sections[0].compression, SectionCompression::BitKnit2);
    assert_eq!(file.image_size(), 16);
    assert_eq!(file.string_at_pointer(0).as_deref(), Some("wolf"));
}

#[test]
fn foreign_and_damaged_files_are_errors() {
    assert!(GrannyFile::parse(b"short").is_err());
    assert!(GrannyFile::parse(&[0u8; 200]).is_err());
    let mut bytes = encode_single_section_file(&[0u8; 16], &[], 0, 0);
    bytes.truncate(bytes.len() - 8);
    assert!(GrannyFile::parse(&bytes).is_err());
    let mut unsupported = encode_single_section_file(&[0u8; 16], &[], 0, 0);
    unsupported[MAGIC_BLOCK_SIZE + 0x38] = 9;
    assert!(GrannyFile::parse(&unsupported).unwrap_err().to_string().contains("sıkıştırma"));
}
