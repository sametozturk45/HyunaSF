//! Unit tests of `src/shared/assets/src/client_pack/data_file.rs`; compiled into that module as its `tests` child.

use super::*;

fn scratch_directory(label: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("hyunasf-pack-data-file-{label}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

#[test]
fn part_names_follow_the_data_file_name() {
    assert_eq!(data_part_path(Path::new("pack/root.nidx"), 0), Path::new("pack/root.nidx.part000"));
    assert_eq!(data_part_path(Path::new("pack/root.nidx"), 12), Path::new("pack/root.nidx.part012"));
}

#[test]
fn a_cut_file_reads_like_the_whole_one() {
    let directory = scratch_directory("cut");
    let content: Vec<u8> = (0..1000u32).map(|value| (value % 251) as u8).collect();
    let source = directory.join("source.nidx");
    std::fs::write(&source, &content).unwrap();

    let target = directory.join("cut.nidx");
    assert_eq!(split_data_file(&source, &target, 300).unwrap(), 4);
    assert!(!target.exists());
    assert_eq!(std::fs::metadata(data_part_path(&target, 3)).unwrap().len(), 100);

    let whole = PackDataFile::open(&source).unwrap();
    let cut = PackDataFile::open(&target).unwrap();
    assert_eq!((whole.part_count(), cut.part_count()), (1, 4));
    assert_eq!((whole.length(), cut.length()), (1000, 1000));
    // Inside one part, across one border, across several borders, the very end, and nothing at all.
    for (position, length) in [(0usize, 10usize), (290, 20), (250, 700), (299, 1), (300, 1), (990, 10), (1000, 0), (0, 1000)] {
        let mut from_whole = vec![0u8; length];
        let mut from_cut = vec![0u8; length];
        whole.read_exact_at(&mut from_whole, position as u64).unwrap();
        cut.read_exact_at(&mut from_cut, position as u64).unwrap();
        assert_eq!(from_whole, &content[position..position + length], "{position}+{length}");
        assert_eq!(from_cut, from_whole, "{position}+{length}");
    }
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_small_file_is_copied_whole() {
    let directory = scratch_directory("small");
    let source = directory.join("source.nidx");
    std::fs::write(&source, b"small").unwrap();
    let target = directory.join("copy.nidx");
    assert_eq!(split_data_file(&source, &target, 5).unwrap(), 1);
    assert_eq!(std::fs::read(&target).unwrap(), b"small");
    assert!(!data_part_path(&target, 0).exists());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn reads_outside_the_file_and_missing_files_are_errors() {
    let directory = scratch_directory("errors");
    let source = directory.join("source.nidx");
    std::fs::write(&source, b"0123456789").unwrap();
    let data = PackDataFile::open(&source).unwrap();
    assert!(data.read_exact_at(&mut [0u8; 4], 8).is_err());
    assert!(data.read_exact_at(&mut [0u8; 1], u64::MAX).is_err());
    assert!(PackDataFile::open(&directory.join("absent.nidx")).is_err());
    assert!(split_data_file(&source, &directory.join("zero.nidx"), 0).is_err());
    std::fs::remove_dir_all(&directory).unwrap();
}
