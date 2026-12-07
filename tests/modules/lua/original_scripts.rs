//! Parses every script of the original server's quest folder (when it is present) to prove the dialect is covered.

use std::path::{Path, PathBuf};

use hyunasf_lua::Lua;

fn quest_directory() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extern/legacy/server/main/srv1/share/locale/english/quest");
    path.is_dir().then_some(path)
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn every_original_quest_script_parses() {
    let Some(directory) = quest_directory() else {
        eprintln!("quest folder not found, skipping");
        return;
    };
    let mut files = Vec::new();
    collect_files(&directory, &mut files);
    // Compiled quest chunks (`object/`) and the Lua libraries; `.quest` sources and tables are not Lua.
    // (`systems/*.lua`, `dungeons/` and the like are quest sources for the `qc` compiler, not plain Lua.)
    files.retain(|path| {
        let relative = path.strip_prefix(&directory).unwrap_or(path);
        relative.starts_with("object") || relative.starts_with("libraries") || relative.ends_with("questlib.lua")
    });
    assert!(files.len() > 1000, "found only {} scripts", files.len());

    let lua = Lua::new();
    let mut failures = Vec::new();
    for path in &files {
        let source = std::fs::read(path).expect("readable file");
        // Some `.when` / `.arg` files hold a single expression instead of statements.
        let wrapped = [&b"return "[..], &source[..]].concat();
        if let Err(error) = lua.load(&source, &path.to_string_lossy())
            && lua.load(&wrapped, &path.to_string_lossy()).is_err() {
                failures.push(format!("{}: {error}", path.strip_prefix(&directory).unwrap_or(path).display()));
            }
    }
    assert!(failures.is_empty(), "{} of {} scripts do not parse, first ones: {:#?}", failures.len(), files.len(), &failures[..failures.len().min(20)]);
}
