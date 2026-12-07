//! `proto` tools against the original proto files (`extern/legacy/.../share/conf`). Every test returns early when the
//! data is not present.

use std::path::PathBuf;
use std::process::Command;

use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::formats::proto_text::ProtoTextTable;
use hyunasf_tools::issues::Severity;
use hyunasf_tools::proto::diff::diff_tables;
use hyunasf_tools::proto::exchange::{export_comma_separated, export_json, import_comma_separated, import_json};
use hyunasf_tools::proto::kind::ProtoKind;
use hyunasf_tools::proto::loader::read_proto_files;
use hyunasf_tools::proto::validation::{ProtoSources, validate_proto};

fn repository() -> DataPaths {
    DataPaths::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn conf_directory() -> Option<PathBuf> {
    let directory = repository().conf_directory();
    directory.join("item_proto.txt").is_file().then_some(directory)
}

/// Export -> import -> write gives a file the server's loader reads into exactly the same tables.
#[test]
fn exchange_round_trip_is_lossless_for_the_server() {
    let Some(directory) = conf_directory() else { return };
    for kind in ProtoKind::ALL {
        let files = read_proto_files(&directory, kind).unwrap();
        let original = ProtoTextTable::parse(kind.proto_file_name(), &files.proto);
        let (_, from_json) = import_json(&export_json(kind, &original).to_string()).unwrap();
        let from_csv = import_comma_separated(&export_comma_separated(&original)).unwrap();
        for rebuilt in [from_json, from_csv] {
            assert!(diff_tables(&original, &rebuilt).is_empty(), "{kind:?}");
            let bytes = rebuilt.to_bytes();
            match kind {
                ProtoKind::Item => {
                    let load = |proto: &[u8]| load_item_proto(&ItemProtoSources { proto, names: &files.names, language_names: &[] }).unwrap().items;
                    assert_eq!(load(&bytes), load(&files.proto));
                }
                ProtoKind::Mob => {
                    let load = |proto: &[u8]| load_mob_proto(proto, &files.names).unwrap().mobs;
                    assert_eq!(load(&bytes), load(&files.proto));
                }
            }
        }
    }
}

#[test]
fn validation_finds_the_known_repeated_vnums() {
    let Some(directory) = conf_directory() else { return };
    let files = read_proto_files(&directory, ProtoKind::Item).unwrap();
    let issues = validate_proto(&ProtoSources { kind: ProtoKind::Item, proto: &files.proto, names: &files.names });
    let errors: Vec<&str> = issues.iter().filter(|issue| issue.severity == Severity::Error).map(|issue| issue.message.as_str()).collect();
    for vnum in ["51998", "51999", "52000"] {
        assert!(errors.iter().any(|message| message.starts_with(&format!("vnum {vnum} "))), "{errors:?}");
    }
    // The server's loader accepts the file.
    assert!(!errors.iter().any(|message| message.contains("reddediyor")), "{errors:?}");
}

fn run_tool(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_hyunasf-tools")).args(arguments).arg("--repository").arg(repository().repository_root()).output().unwrap()
}

#[test]
fn command_line_show_and_search() {
    if conf_directory().is_none() {
        return;
    }
    let output = run_tool(&["proto", "show", "mob", "101", "--format", "json"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let shown: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(shown["display_name"], "Wild Dog");

    let output = run_tool(&["proto", "search", "item", "110050", "--format", "json"]);
    let found: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["entries"][0]["vnum"], "110000~110099");

    let output = run_tool(&["proto", "show", "item", "4000000000"]);
    assert_eq!(output.status.code(), Some(2));
}

/// The files against the local database, when the compose stack is up (skipped otherwise). The tables are an older
/// mirror of the data, so only the bulk of identical rows is asserted.
#[test]
fn database_comparison_matches_most_rows() {
    use hyunasf_tools::proto::database::{compare_records, file_records, item_columns};
    use hyunasf_tools::proto::database_client::{DatabaseTarget, fetch_records};

    let Some(directory) = conf_directory() else { return };
    let config = repository().database_config_file();
    if !config.is_file() {
        return;
    }
    let target = DatabaseTarget::from_config(&config, "127.0.0.1", 3306).unwrap();
    let columns = item_columns();
    let Ok(database) = fetch_records(&target, "item_proto", &columns) else {
        eprintln!("database not reachable, skipping");
        return;
    };
    let files = read_proto_files(&directory, ProtoKind::Item).unwrap();
    let items = load_item_proto(&ItemProtoSources { proto: &files.proto, names: &files.names, language_names: &[] }).unwrap().items;
    let diff = compare_records(&columns, &file_records(&columns, &items, |item| item.vnum), &database);
    let identical = diff.file_rows - diff.missing_in_database.len() - diff.changed.len();
    assert!(identical * 2 > diff.file_rows, "only {identical} of {} rows identical", diff.file_rows);
}
