//! `data-check` and `map-info` against the real locale data (`data/server/locale`). Every test returns early when the
//! data is not there. The data has known problems (a map with missing groups, a few missing mobs), so the tests check
//! that every check runs, finds what is known to be there and stays quiet where the data is known to be clean.

use std::path::PathBuf;
use std::process::Command;

use hyunasf_tools::context::DataPaths;
use hyunasf_tools::data_check::loader::load_data_set;
use hyunasf_tools::data_check::{registry, run_checks};
use hyunasf_tools::issues::{Issue, Severity};

fn paths() -> Option<DataPaths> {
    let paths = DataPaths::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    paths.locale_directory().join("mob_drop_item.txt").is_file().then_some(paths)
}

fn all_issues(paths: &DataPaths) -> Vec<Issue> {
    let checks = registry();
    let (data, mut issues) = load_data_set(paths, &checks).unwrap();
    assert!(data.references.has_items() && data.references.has_mobs(), "{issues:?}");
    assert!(data.maps.len() > 90, "{} map folders", data.maps.len());
    issues.extend(run_checks(&checks, &data));
    issues
}

#[test]
fn known_findings_are_reported_and_clean_files_stay_clean() {
    let Some(paths) = paths() else { return };
    let issues = all_issues(&paths);
    let has = |location_start: &str, fragment: &str| issues.iter().any(|issue| issue.location.starts_with(location_start) && issue.message.contains(fragment));
    // Known data problems.
    assert!(has("map/metin2_map_sungzi_desert_01/regen.txt", "group.txt"));
    assert!(has("group.txt:", "2316"));
    assert!(has("eng_string.txt:32", "yer tutucu"));
    assert!(has("map/index", "çakışıyor"));
    // Files known to be clean (as of 2026-12): no errors there.
    for clean in ["cube.txt", "blend.txt", "fishing.txt", "shop_table_ex.txt", "translate.lua", "etc_drop_item.txt", "quest/"] {
        let errors: Vec<&Issue> = issues.iter().filter(|issue| issue.severity == Severity::Error && issue.location.starts_with(clean)).collect();
        assert!(errors.is_empty(), "{clean}: {errors:#?}");
    }
}

#[test]
fn command_lines_work() {
    let Some(paths) = paths() else { return };
    let run = |arguments: &[&str]| Command::new(env!("CARGO_BIN_EXE_hyunasf-tools")).arg("--repository").arg(paths.repository_root()).args(arguments).output().unwrap();
    let check = run(&["--format", "json", "data-check", "crafting", "fishing"]);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stdout));
    let report: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(report["errors"], 0);

    let info = run(&["--format", "json", "map-info", "metin2_map_a1"]);
    assert!(info.status.success(), "{}", String::from_utf8_lossy(&info.stderr));
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(info["summary"]["settings"]["width"], 4);
    assert!(info["summary"]["monster_vnums"].as_array().unwrap().len() > 5);
    assert!(info["monster_names"].as_array().unwrap().iter().any(|pair| pair[1] == "Weapon Shop Dealer"));

    let by_index = run(&["map-info", "1"]);
    assert!(by_index.status.success());
    assert!(String::from_utf8_lossy(&by_index.stdout).contains("metin2_map_a1"));
}
