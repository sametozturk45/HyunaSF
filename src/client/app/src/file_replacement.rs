//! Writing a small file of the player's (settings, accounts) in place of what it held. The new contents are written next
//! to the file and moved over it, so that a crash half way never leaves a cut off file.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Result, Write};
use std::path::Path;

/// Who may read the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileReaders {
    /// Whoever the system lets read a new file.
    Everybody,
    /// The player alone: the file holds secrets.
    OwnerOnly,
}

/// Writes `text` in place of what the file at `path` held, making its folder when needed.
pub fn replace_file(path: &Path, text: &str, readers: FileReaders) -> Result<()> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let mut temporary_name = path.file_name().unwrap_or_default().to_owned();
    temporary_name.push(".new");
    let temporary_path = path.with_file_name(temporary_name);
    // What a crash left behind may be readable by others; the rights are given only to a file that is made here.
    match std::fs::remove_file(&temporary_path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if readers == FileReaders::OwnerOnly {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    // Elsewhere the player's own folder keeps others out.
    #[cfg(not(unix))]
    let _ = readers;
    options.open(&temporary_path)?.write_all(text.as_bytes())?;
    std::fs::rename(&temporary_path, path)
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/file_replacement.rs"]
mod tests;
