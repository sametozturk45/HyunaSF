//! Unit tests of `src/shared/proto/src/csv.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn splits_trims_and_skips_comments_and_blank_lines() {
    let table = CsvTable::parse("t", b"# comment\r\n\r\nA\tB\tC\r\n1\t2\t3\t\r\n", b'\t');
    assert_eq!(table.rows().len(), 2);
    assert_eq!(table.rows()[1].fields(), &[b"1".to_vec(), b"2".to_vec(), b"3".to_vec()], "the trailing tab (empty last column) is trimmed away");
    assert_eq!(table.rows()[1].line, 4);
}

#[test]
fn keeps_empty_columns_in_the_middle_and_raw_bytes() {
    let table = CsvTable::parse("t", b"a\t\t\xE9\r\n", b'\t');
    assert_eq!(table.rows()[0].fields(), &[b"a".to_vec(), Vec::new(), vec![0xE9]]);
}

#[test]
fn quoted_fields_may_contain_separators_quotes_and_line_breaks() {
    let table = CsvTable::parse("t", b"\"a\tb\"\t\"say \"\"hi\"\"\"\t\"two\r\nlines\"\r\nnext\r\n", b'\t');
    assert_eq!(table.rows().len(), 2);
    assert_eq!(table.rows()[0].fields()[0], b"a\tb");
    assert_eq!(table.rows()[0].fields()[1], b"say \"hi\"");
    assert_eq!(table.rows()[0].fields()[2], b"two\r\nlines");
    assert_eq!(table.rows()[1].fields()[0], b"next");
}

#[test]
fn missing_columns_are_reported_with_their_line() {
    let table = CsvTable::parse("item_proto.txt", b"h\r\n1\t2\r\n", b'\t');
    let error = table.data_rows()[0].raw("item_proto.txt", 5, "FLAG").unwrap_err();
    assert_eq!(error.to_string(), "item_proto.txt: line 2 has no column 5 (FLAG)");
}

#[test]
fn c_integer_parsing_matches_strtol() {
    assert_eq!(parse_c_integer(b"42"), 42);
    assert_eq!(parse_c_integer(b"  -7abc"), -7);
    assert_eq!(parse_c_integer(b"10~19"), 10, "a vnum range starts with its first number");
    assert_eq!(parse_c_integer(b""), 0);
    assert_eq!(parse_c_integer(b"abc"), 0);
    assert_eq!(parse_c_integer(b"+5"), 5);
}

#[test]
fn c_float_parsing_matches_atof() {
    assert_eq!(parse_c_float(b"1.5"), 1.5);
    assert_eq!(parse_c_float(b"2.25x"), 2.25);
    assert_eq!(parse_c_float(b""), 0.0);
    assert_eq!(parse_c_float(b"-0.5"), -0.5);
}
