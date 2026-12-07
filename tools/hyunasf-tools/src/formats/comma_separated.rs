//! RFC 4180 style comma separated values (spreadsheet exchange format of `proto export --as csv` / `proto import`).
//!
//! Fields are text; a field holding a comma, a quote or a line break is wrapped in quotes and its quotes doubled.
//! Lines end with CRLF on write; LF and CRLF are both accepted on read.

/// Writes one record per entry of `records`.
pub fn write_comma_separated(records: &[Vec<String>]) -> String {
    let mut output = String::new();
    for record in records {
        let cells: Vec<String> = record
            .iter()
            .map(|cell| {
                if cell.contains([',', '"', '\r', '\n']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell.clone() }
            })
            .collect();
        output.push_str(&cells.join(","));
        output.push_str("\r\n");
    }
    output
}

/// A record that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommaSeparatedError {
    pub line: usize,
    pub message: String,
}

/// Reads records with the line each one starts on. Blank lines are skipped.
pub fn read_comma_separated(text: &str) -> Result<Vec<(usize, Vec<String>)>, CommaSeparatedError> {
    let mut records = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    // Set right after a closing quote: only a comma or the line end may follow.
    let mut after_closing_quote = false;
    let mut record_has_content = false;
    let mut line = 1;
    let mut record_line = 1;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        if in_quotes {
            match character {
                '"' if characters.peek() == Some(&'"') => {
                    characters.next();
                    cell.push('"');
                }
                '"' => {
                    in_quotes = false;
                    after_closing_quote = true;
                }
                _ => {
                    if character == '\n' {
                        line += 1;
                    }
                    cell.push(character);
                }
            }
            continue;
        }
        if after_closing_quote && !matches!(character, ',' | '\r' | '\n') {
            return Err(CommaSeparatedError { line, message: "kapanan tırnaktan sonra beklenmeyen karakter".into() });
        }
        after_closing_quote = false;
        match character {
            '"' if cell.is_empty() => {
                in_quotes = true;
                record_has_content = true;
            }
            '"' => return Err(CommaSeparatedError { line, message: "tırnak işareti alanın ortasında".into() }),
            ',' => {
                record.push(std::mem::take(&mut cell));
                record_has_content = true;
            }
            '\r' if characters.peek() == Some(&'\n') => {}
            '\n' => {
                if record_has_content || !cell.is_empty() {
                    record.push(std::mem::take(&mut cell));
                    records.push((record_line, std::mem::take(&mut record)));
                }
                record_has_content = false;
                line += 1;
                record_line = line;
            }
            _ => {
                cell.push(character);
                record_has_content = true;
            }
        }
    }
    if in_quotes {
        return Err(CommaSeparatedError { line: record_line, message: "kapanmamış tırnak".into() });
    }
    if record_has_content || !cell.is_empty() {
        record.push(cell);
        records.push((record_line, record));
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|cell| cell.to_string()).collect()
    }

    #[test]
    fn round_trip_with_special_characters() {
        let records = vec![record(&["VNUM", "NAME", ""]), record(&["1", "a,b \"c\"", "line\nbreak"]), record(&["", "", ""])];
        let text = write_comma_separated(&records);
        let read: Vec<Vec<String>> = read_comma_separated(&text).unwrap().into_iter().map(|(_, record)| record).collect();
        assert_eq!(read, records);
    }

    #[test]
    fn lines_and_blank_lines() {
        let read = read_comma_separated("a,b\n\n\"x\ny\",z\r\nlast,1").unwrap();
        assert_eq!(read.iter().map(|(line, _)| *line).collect::<Vec<_>>(), [1, 3, 5]);
        assert_eq!(read[1].1, record(&["x\ny", "z"]));
    }

    #[test]
    fn errors_have_lines() {
        assert_eq!(read_comma_separated("a\nb\"c\n").unwrap_err().line, 2);
        assert_eq!(read_comma_separated("a\n\"open\n").unwrap_err().line, 2);
        assert_eq!(read_comma_separated("a\n\"x\"y,z\n").unwrap_err().line, 2);
    }
}
