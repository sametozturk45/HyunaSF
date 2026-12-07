//! `proto validate`: problems in a proto file and its name file.
//!
//! Two layers:
//! * the server's own loader (`hyunasf_proto::load_item_proto` / `load_mob_proto`): what it rejects (it stops at the
//!   first error) and the findings it reports (unknown flags, raised sell prices, ...);
//! * row level checks over the whole file, so every problem is listed, not only the first: unreadable vnums, repeated
//!   vnums / overlapping item ranges, rows without a display name, name file rows without a proto row.

use std::collections::BTreeMap;

use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use hyunasf_proto::mob_proto::load_mob_proto;

use super::kind::{ProtoKind, VNUM_COLUMN};
use crate::formats::latin1::decode_latin1;
use crate::formats::proto_text::{ProtoTextTable, VnumRange};
use crate::issues::{Issue, Severity};

/// The raw files of one kind.
pub struct ProtoSources<'a> {
    pub kind: ProtoKind,
    pub proto: &'a [u8],
    pub names: &'a [u8],
}

/// Runs every check.
pub fn validate_proto(sources: &ProtoSources) -> Vec<Issue> {
    let mut issues = loader_issues(sources);
    let proto_file = sources.kind.proto_file_name();
    let names_file = sources.kind.names_file_name();
    let proto = ProtoTextTable::parse(proto_file, sources.proto);
    let names = ProtoTextTable::parse(names_file, sources.names);

    // Vnums of the proto file, sorted by start for the overlap scan.
    let mut ranges: Vec<(VnumRange, usize)> = Vec::new();
    for row in &proto.rows {
        match VnumRange::parse(row.field(VNUM_COLUMN)) {
            Some(range) => ranges.push((range, row.line)),
            None => issues.push(Issue::new(
                Severity::Error,
                format!("{proto_file}:{}", row.line),
                format!("vnum okunamadı: '{}'", decode_latin1(row.field(VNUM_COLUMN))),
            )),
        }
    }
    ranges.sort();
    let mut widest: Option<(VnumRange, usize)> = None;
    for &(range, line) in &ranges {
        if let Some((previous, previous_line)) = widest
            && previous.overlaps(&range)
        {
            let message = if previous == range {
                format!("vnum {range} {previous_line}. satırda da var")
            } else {
                format!("vnum {range}, {previous_line}. satırdaki {previous} ile çakışıyor")
            };
            issues.push(Issue::new(Severity::Error, format!("{proto_file}:{line}"), message));
        }
        if widest.is_none_or(|(previous, _)| range.end > previous.end) {
            widest = Some((range, line));
        }
    }

    // Name file: readable vnums, repeats, coverage both ways.
    let mut name_lines: BTreeMap<u32, usize> = BTreeMap::new();
    for row in &names.rows {
        let Some(vnum) = VnumRange::parse(row.field(0)).filter(|range| range.start == range.end).map(|range| range.start) else {
            issues.push(Issue::new(Severity::Warning, format!("{names_file}:{}", row.line), format!("vnum okunamadı: '{}'", decode_latin1(row.field(0)))));
            continue;
        };
        if row.field(1).is_empty() {
            issues.push(Issue::new(Severity::Warning, format!("{names_file}:{}", row.line), format!("{vnum} için isim boş (sunucu satırı atlar)")));
            continue;
        }
        if let Some(previous_line) = name_lines.insert(vnum, row.line) {
            issues.push(Issue::new(
                Severity::Warning,
                format!("{names_file}:{}", row.line),
                format!("vnum {vnum} {previous_line}. satırda da var (sonraki geçerli olur)"),
            ));
        }
        if !ranges.iter().any(|(range, _)| range.contains(vnum)) {
            issues.push(Issue::new(Severity::Info, format!("{names_file}:{}", row.line), format!("vnum {vnum} {proto_file} içinde yok")));
        }
    }
    for (range, line) in &ranges {
        if !name_lines.contains_key(&range.start) {
            issues.push(Issue::new(
                Severity::Warning,
                format!("{proto_file}:{line}"),
                format!("vnum {range} için {names_file} kaydı yok (oyunda iç isim görünür)"),
            ));
        }
    }
    issues
}

/// Findings of the server's loader alone (also used by `proto import` to check what it wrote).
pub fn loader_issues(sources: &ProtoSources) -> Vec<Issue> {
    let proto_file = sources.kind.proto_file_name();
    let result = match sources.kind {
        ProtoKind::Item => {
            load_item_proto(&ItemProtoSources { proto: sources.proto, names: sources.names, language_names: &[] }).map(|set| set.warnings)
        }
        ProtoKind::Mob => load_mob_proto(sources.proto, sources.names).map(|set| set.warnings),
    };
    match result {
        Ok(warnings) => warnings.iter().map(|warning| loader_warning_issue(proto_file, warning)).collect(),
        Err(error) => vec![Issue::new(Severity::Error, proto_file, format!("sunucunun yükleyicisi dosyayı reddediyor: {error}"))],
    }
}

/// Marker of the loader's sell price adjustment (`ENABLE_CHECK_SELL_PRICE`): intended server behaviour, reported as
/// info so it does not bury real problems.
const SELL_PRICE_MARKER: &str = "(sell price check)";

/// Turns `item_proto.txt: line 33: item 39: ...` into an issue located at `item_proto.txt:33`.
fn loader_warning_issue(proto_file: &str, warning: &str) -> Issue {
    let severity = if warning.contains(SELL_PRICE_MARKER) { Severity::Info } else { Severity::Warning };
    let located = warning.strip_prefix(proto_file).and_then(|rest| rest.strip_prefix(": line ")).and_then(|rest| {
        let digits_end = rest.find(|character: char| !character.is_ascii_digit())?;
        let line: usize = rest[..digits_end].parse().ok()?;
        let message = rest[digits_end..].trim_start_matches([':', ',', ' ']);
        Some((line, message))
    });
    match located {
        Some((line, message)) => Issue::new(severity, format!("{proto_file}:{line}"), format!("yükleyici: {message}")),
        None => Issue::new(severity, proto_file, format!("yükleyici: {warning}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOB_HEADER: &str = "VNUM\tNAME\tRANK\tTYPE\r\n";

    fn locations(issues: &[Issue], severity: Severity) -> Vec<String> {
        let mut found: Vec<String> = issues.iter().filter(|issue| issue.severity == severity).map(|issue| issue.location.clone()).collect();
        found.sort();
        found
    }

    #[test]
    fn row_level_problems_are_all_listed() {
        let proto = format!("{MOB_HEADER}101\tdog\r\n101\tdog again\r\nx\tbroken\r\n102\tno name\r\n");
        let names = "VNUM\tLOCALE_NAME\r\n101\tWild Dog\r\n101\tWild Dog 2\r\n999\tGhost\r\n?\tbad\r\n";
        let issues = validate_proto(&ProtoSources { kind: ProtoKind::Mob, proto: proto.as_bytes(), names: names.as_bytes() });
        let errors = locations(&issues, Severity::Error);
        // The loader stops at the short rows; the row checks still list the repeat and the bad vnum.
        assert!(errors.contains(&"mob_proto.txt".to_string()), "{issues:?}");
        assert!(errors.contains(&"mob_proto.txt:3".to_string()));
        assert!(errors.contains(&"mob_proto.txt:4".to_string()));
        assert_eq!(locations(&issues, Severity::Warning), ["mob_names.txt:3", "mob_names.txt:5", "mob_proto.txt:5"]);
        assert_eq!(locations(&issues, Severity::Info), ["mob_names.txt:4"]);
    }

    #[test]
    fn loader_warnings_are_located() {
        let issue = loader_warning_issue("item_proto.txt", "item_proto.txt: line 33: item 39: gold 600 raised to 900 (sell price check)");
        assert_eq!((issue.severity, issue.location.as_str()), (Severity::Info, "item_proto.txt:33"));
        assert_eq!(issue.message, "yükleyici: item 39: gold 600 raised to 900 (sell price check)");
        let issue = loader_warning_issue("item_proto.txt", "item_proto.txt: line 7, column 5 (ANTI_FLAG): unknown flag(s) [\"X\"] ignored");
        assert_eq!((issue.severity, issue.location.as_str()), (Severity::Warning, "item_proto.txt:7"));
        assert!(issue.message.starts_with("yükleyici: column 5"));
        assert_eq!(loader_warning_issue("x.txt", "odd").location, "x.txt");
    }

    #[test]
    fn overlapping_item_ranges() {
        let proto = "ITEM_VNUM~RANGE\tITEM_NAME(K)\r\n100~199\ta\r\n150\tb\r\n200~210\tc\r\n";
        let names = "VNUM\tLOCALE_NAME\r\n100\tA\r\n150\tB\r\n200\tC\r\n";
        let issues = validate_proto(&ProtoSources { kind: ProtoKind::Item, proto: proto.as_bytes(), names: names.as_bytes() });
        let overlap: Vec<&Issue> = issues.iter().filter(|issue| issue.message.contains("çakışıyor")).collect();
        assert_eq!(overlap.len(), 1, "{issues:?}");
        assert_eq!(overlap[0].location, "item_proto.txt:3");
    }
}
