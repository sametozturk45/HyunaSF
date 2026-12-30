//! Unit tests of `src/client/app/src/file_replacement.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_file_is_replaced_whole_and_a_secret_one_is_the_owners_alone() {
    let directory = std::env::temp_dir().join(format!("hyunasf-file-replacement-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let path = directory.join("nested/secret.conf");
    replace_file(&path, "a longer first text", FileReaders::Everybody).unwrap();
    // What a crash left behind neither stays in the way nor lends the new file its rights.
    std::fs::write(directory.join("nested/secret.conf.new"), "left over").unwrap();
    replace_file(&path, "second", FileReaders::OwnerOnly).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
    assert_eq!(std::fs::read_dir(directory.join("nested")).unwrap().count(), 1);
    std::fs::remove_dir_all(&directory).unwrap();
}
