//! `uiscript-dump`: whole runs on a folder of scripts written to a temporary folder, and on the real client packs.
//!
//! The real pack test checks the counts and a few known values of the dump (it is skipped silently when the packs
//! are not there). The theme test in `classic_theme_real_data.rs` goes further: it dumps the packs with this tool,
//! generates the classic theme from that dump and compares it with the theme files the client keeps.

use std::path::{Path, PathBuf};

use hyunasf_tools::uiscript_dump::python::value::Value;
use hyunasf_tools::uiscript_dump::{DEFAULT_CLIENT_SOURCE, DumpOptions, FolderSource, INDEX_FILE_NAME, PackSource, REPORT_FILE_NAME, run_dump};
use serde_json::Value as Json;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repository root")
}

/// An empty folder of its own under the system's temporary folder.
fn scratch_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("hyunasf-uiscript-dump-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn options(output_folder: &Path, include_patterns: &[&str], client_source: Option<PathBuf>) -> DumpOptions {
    DumpOptions {
        output_folder: output_folder.to_path_buf(),
        include_patterns: include_patterns.iter().map(|pattern| pattern.to_string()).collect(),
        locale: "tr".to_string(),
        overrides: Vec::new(),
        client_source,
        repository_root: repository_root(),
        keep_sources: None,
    }
}

fn read_json(path: &Path) -> Json {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn folder_run_writes_documents_index_and_report_and_removes_stale_files() {
    let source_folder = scratch_folder("folder-source");
    let output_folder = scratch_folder("folder-output");
    std::fs::create_dir_all(source_folder.join("uiscript")).unwrap();
    std::fs::create_dir_all(source_folder.join("locale/tr")).unwrap();
    std::fs::write(source_folder.join("locale/tr/locale_interface.txt"), "TITLE\tBaşlık\r\n").unwrap();
    std::fs::write(source_folder.join("uiscript/first.py"), "import uiScriptLocale\nwindow = {\"name\": \"First\", \"x\": SCREEN_WIDTH - 10, \"text\": uiScriptLocale.TITLE}\n").unwrap();
    std::fs::write(source_folder.join("uiscript/second.py"), "window = {\n").unwrap();
    let source = FolderSource::new(&source_folder);

    let outcome = run_dump(&source, &options(&output_folder, &[], None)).unwrap();
    assert_eq!(outcome.summary.counts(), (2, 1, 1));
    let document = read_json(&output_folder.join("first.json"));
    assert_eq!(document["format"], "hyunasf-uiscript-dump/1");
    assert_eq!(document["window"]["x"]["linear"]["constant"], -10);
    assert_eq!(document["locale_keys"][0]["status"], "found");
    let index = read_json(&output_folder.join(INDEX_FILE_NAME));
    assert_eq!(index["files"][1]["error"]["type"], "SyntaxError");
    assert_eq!(index["flag_source"], Json::Null);
    let report = std::fs::read_to_string(&outcome.report_path).unwrap();
    assert!(report.contains("| `uiscript/second.py` | SyntaxError | 1 | '{' was never closed |"));
    assert!(report.contains("Bayrak kaynağı: **yok**"));

    // A later run that no longer produces `first.json` removes it.
    std::fs::remove_file(source_folder.join("uiscript/first.py")).unwrap();
    std::fs::write(source_folder.join("uiscript/third.py"), "window = {}\n").unwrap();
    run_dump(&source, &options(&output_folder, &[], None)).unwrap();
    assert!(!output_folder.join("first.json").exists());
    assert!(output_folder.join("third.json").exists());
    let _ = std::fs::remove_dir_all(source_folder);
    let _ = std::fs::remove_dir_all(output_folder);
}

#[test]
fn real_packs_dump() {
    let root = repository_root();
    let pack_folder = root.join("data/client/pack");
    if !pack_folder.is_dir() {
        return;
    }
    let Ok(source) = PackSource::open(&pack_folder) else { return };
    let output_folder = scratch_folder("real");
    let client_source = root.join(DEFAULT_CLIENT_SOURCE);
    let mut run_options = options(&output_folder, &[], Some(client_source.clone()));
    run_options.overrides.push(("app.UNUSED_FLAG".to_string(), Value::Integer(1)));
    let outcome = run_dump(&source, &run_options).unwrap();
    let (total, evaluated, failed) = outcome.summary.counts();
    assert!(total >= 160 && evaluated + 1 >= total, "{total} scripts, {failed} failed");

    let document = read_json(&output_folder.join("inventorywindow.json"));
    let window = &document["window"];
    assert_eq!(window["name"], "InventoryWindow");
    assert_eq!(window["x"]["linear"], serde_json::json!({"terms": {"SCREEN_WIDTH": 1}, "constant": -376}));
    assert_eq!(window["style"], serde_json::json!(["movable", "float"]));
    assert_eq!(window["children"][0]["type"], "board");
    assert!(document["symbols"].as_array().unwrap().iter().any(|symbol| symbol == "item.EQUIPMENT_BODY"));
    assert!(document["locale_keys"].as_array().unwrap().iter().all(|key| key["status"] == "found"));

    // The script with a broken indentation is reported, not fatal.
    let index = read_json(&output_folder.join(INDEX_FILE_NAME));
    let entry = |path: &str| index["files"].as_array().unwrap().iter().find(|entry| entry["path"] == path).cloned().unwrap();
    assert_eq!(entry("uiscript/inventorywindow.py")["status"], "ok");
    let broken = entry("uiscript/costumewindow1.py");
    assert_eq!(broken["status"], "failed");
    assert_eq!(broken["error"], serde_json::json!({"type": "IndentationError", "message": "unindent does not match any outer indentation level", "line": 171}));
    assert_eq!(broken["python2_fixes"], serde_json::json!(["mixed-tabs"]));
    assert_eq!(index["overrides"], serde_json::json!({"app.UNUSED_FLAG": 1}));

    if client_source.is_dir() {
        // The change look item flag is defined inside an `#ifdef` of the header: the preprocessor sees it.
        let change_look = read_json(&output_folder.join("changelookwindow.json"));
        let branch = change_look["branches"].as_array().unwrap().iter().find(|branch| branch["condition"] == "app.ENABLE_CHANGE_LOOK_ITEM_SYSTEM").cloned().unwrap();
        assert_eq!((branch["line"].as_u64(), branch["taken"].as_bool()), (Some(120), Some(true)));
        assert_eq!(branch["decisions"][0]["basis"], "client-source");
        assert!(change_look["window"].to_string().contains("ChangeLookSlot_PassYangItem"));
    }
    let report = std::fs::read_to_string(output_folder.join(REPORT_FILE_NAME)).unwrap();
    assert!(report.starts_with("# uiscript dökümü raporu\n\nÜreten: `hyunasf-tools uiscript-dump`"));
    let _ = std::fs::remove_dir_all(output_folder);
}
