//! Turning the JSON a command printed into something a window can show, without knowing which command it was.
//!
//! [`ResultDocument::from_json`] sorts the members of a JSON object by shape:
//! * scalars become key / value [`Field`]s;
//! * an array of objects becomes a [`TableModel`] (columns are the union of the keys, in first seen order);
//! * a nested object becomes a nested document, a long array of scalars a one column table, anything irregular a raw
//!   JSON tree.
//!
//! Two conventions of the reports are understood, by shape and not by command: a `severity` column holds finding
//! levels ([`Severity`]), and a `<name>_columns` list of names next to rows with a `<name>` array spreads that array
//! into named columns. Pure: no window code.

use std::collections::HashMap;

use serde_json::{Map, Value};

/// Arrays of scalars up to this length are shown inline as one field; longer ones get a table.
const INLINE_LIST_LIMIT: usize = 12;
/// An array of at most this many objects that themselves hold tables is shown as nested documents instead of a table.
const NESTED_DOCUMENT_LIMIT: usize = 3;
/// Widest column width suggested to the table, in characters.
const WIDEST_COLUMN_CHARACTERS: usize = 60;
/// Name of the column that holds finding levels.
const SEVERITY_COLUMN: &str = "severity";
/// Suffix of a list that names the parts of a per row array.
const COLUMN_NAMES_SUFFIX: &str = "_columns";

/// Level of a finding of the checking commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    /// Parses the JSON name (`error`, `warning`, `info`).
    pub fn from_json_name(name: &str) -> Option<Self> {
        match name {
            "error" => Some(Self::Error),
            "warning" => Some(Self::Warning),
            "info" => Some(Self::Info),
            _ => None,
        }
    }

    /// The Turkish label, the same word the text output uses.
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "hata",
            Self::Warning => "uyarı",
            Self::Info => "bilgi",
        }
    }
}

/// What a table cell holds besides its text; decides sorting and coloring.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    /// `null` or a missing key.
    Empty,
    Boolean(bool),
    Number(f64),
    Text,
    Severity(Severity),
    /// An array or object; the text is a short summary, the full value is shown in the row detail.
    Nested(Value),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub text: String,
    pub value: CellValue,
}

impl Cell {
    fn empty() -> Self {
        Self { text: String::new(), value: CellValue::Empty }
    }

    fn from_json(column: &str, value: Value) -> Self {
        match value {
            Value::Null => Self::empty(),
            Value::Bool(boolean) => Self { text: boolean_text(boolean).to_string(), value: CellValue::Boolean(boolean) },
            Value::Number(number) => Self { text: number.to_string(), value: CellValue::Number(number.as_f64().unwrap_or(f64::NAN)) },
            Value::String(text) => match Severity::from_json_name(&text).filter(|_| column == SEVERITY_COLUMN) {
                Some(severity) => Self { text: severity.label().to_string(), value: CellValue::Severity(severity) },
                None => Self { text, value: CellValue::Text },
            },
            nested => Self { text: nested_summary(&nested), value: CellValue::Nested(nested) },
        }
    }

    /// The JSON value this cell stands for (`None` for an empty cell).
    fn to_json(&self) -> Option<Value> {
        match &self.value {
            CellValue::Empty => None,
            CellValue::Boolean(boolean) => Some(Value::Bool(*boolean)),
            CellValue::Number(_) => Some(self.text.parse::<serde_json::Number>().map_or_else(|_| Value::String(self.text.clone()), Value::Number)),
            CellValue::Text | CellValue::Severity(_) => Some(Value::String(self.text.clone())),
            CellValue::Nested(value) => Some(value.clone()),
        }
    }
}

fn boolean_text(boolean: bool) -> &'static str {
    if boolean { "evet" } else { "hayır" }
}

/// Text of a scalar; `None` for arrays and objects.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("—".to_string()),
        Value::Bool(boolean) => Some(boolean_text(*boolean).to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) => Some(text.clone()),
        Value::Array(_) | Value::Object(_) => None,
    }
}

fn is_scalar(value: &Value) -> bool {
    !matches!(value, Value::Array(_) | Value::Object(_))
}

/// One line standing for a nested value inside a cell.
fn nested_summary(value: &Value) -> String {
    match value {
        Value::Array(items) if items.iter().all(is_scalar) => items.iter().filter_map(scalar_text).collect::<Vec<_>>().join(", "),
        Value::Array(items) => format!("[{} öğe]", items.len()),
        Value::Object(members) => format!("{{{} alan}}", members.len()),
        scalar => scalar_text(scalar).unwrap_or_default(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnModel {
    pub name: String,
    /// Width of the widest cell (or the header) in characters, capped; a hint for the initial column width.
    pub width_characters: usize,
}

/// Rows and columns of an array of objects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableModel {
    pub columns: Vec<ColumnModel>,
    pub rows: Vec<Vec<Cell>>,
}

/// A per row array that is spread into named columns: the row key and the names of its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ColumnExpansion {
    row_key: String,
    names: Vec<String>,
}

impl TableModel {
    /// Builds the table from the elements of an array. Elements that are not objects get a single `değer` column.
    fn from_items(items: Vec<Value>, expansions: &[ColumnExpansion]) -> Self {
        let mut names: Vec<String> = Vec::new();
        let mut index_by_name: HashMap<String, usize> = HashMap::new();
        let mut column_of = |name: &str| -> usize {
            if let Some(index) = index_by_name.get(name) {
                return *index;
            }
            names.push(name.to_string());
            index_by_name.insert(name.to_string(), names.len() - 1);
            names.len() - 1
        };

        let mut sparse_rows: Vec<Vec<(usize, Cell)>> = Vec::with_capacity(items.len());
        for item in items {
            let mut row = Vec::new();
            match item {
                Value::Object(members) => {
                    for (key, value) in members {
                        match (expansions.iter().find(|expansion| expansion.row_key == key), value) {
                            (Some(expansion), Value::Array(parts)) if parts.len() <= expansion.names.len() && parts.iter().all(is_scalar) => {
                                for (name, part) in expansion.names.iter().zip(parts) {
                                    row.push((column_of(name), Cell::from_json(name, part)));
                                }
                            }
                            (_, value) => row.push((column_of(&key), Cell::from_json(&key, value))),
                        }
                    }
                }
                other => row.push((column_of("değer"), Cell::from_json("değer", other))),
            }
            sparse_rows.push(row);
        }

        let mut widths: Vec<usize> = names.iter().map(|name| name.chars().count()).collect();
        let rows = sparse_rows
            .into_iter()
            .map(|sparse| {
                let mut row = vec![Cell::empty(); names.len()];
                for (column, cell) in sparse {
                    widths[column] = widths[column].max(cell.text.chars().count());
                    row[column] = cell;
                }
                row
            })
            .collect();
        let columns = names.into_iter().zip(widths).map(|(name, width)| ColumnModel { name, width_characters: width.min(WIDEST_COLUMN_CHARACTERS) }).collect();
        Self { columns, rows }
    }

    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.name == name)
    }

    /// One row as a JSON object again (for the row detail view); empty cells are left out.
    pub fn row_value(&self, row: usize) -> Value {
        let members: Map<String, Value> = self
            .rows
            .get(row)
            .map(|cells| self.columns.iter().zip(cells).filter_map(|(column, cell)| Some((column.name.clone(), cell.to_json()?))).collect())
            .unwrap_or_default();
        Value::Object(members)
    }
}

/// A scalar member of an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SectionContent {
    Table(TableModel),
    Document(ResultDocument),
    /// Data without a regular shape, shown as a raw JSON tree.
    Tree(Value),
}

/// A named, non scalar member of an object.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: String,
    pub content: SectionContent,
}

/// A JSON value arranged for display.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultDocument {
    pub fields: Vec<Field>,
    pub sections: Vec<Section>,
}

impl ResultDocument {
    pub fn from_json(value: Value) -> Self {
        match value {
            Value::Object(members) => Self::from_object(members),
            Value::Array(items) => {
                let mut document = Self::default();
                document.add_array("sonuç".to_string(), items, &[]);
                document
            }
            scalar => Self { fields: vec![Field { name: "değer".to_string(), value: scalar_text(&scalar).unwrap_or_default() }], sections: Vec::new() },
        }
    }

    /// Whether there is nothing to show.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.sections.is_empty()
    }

    /// The number of tables at any depth.
    pub fn table_count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| match &section.content {
                SectionContent::Table(_) => 1,
                SectionContent::Document(document) => document.table_count(),
                SectionContent::Tree(_) => 0,
            })
            .sum()
    }

    fn from_object(members: Map<String, Value>) -> Self {
        // A name list only counts when some row really has the array it names.
        let has_expandable_rows = |row_key: &str| {
            members.values().any(|value| matches!(value, Value::Array(items) if items.iter().any(|item| item.get(row_key).is_some_and(Value::is_array))))
        };
        let expansions: Vec<ColumnExpansion> = column_expansions(&members).into_iter().filter(|expansion| has_expandable_rows(&expansion.row_key)).collect();

        let mut document = Self::default();
        for (key, value) in members {
            let is_used_name_list = expansions.iter().any(|expansion| key.strip_suffix(COLUMN_NAMES_SUFFIX) == Some(expansion.row_key.as_str()));
            if !is_used_name_list {
                document.add_member(key, value, &expansions);
            }
        }
        document
    }

    fn add_member(&mut self, name: String, value: Value, expansions: &[ColumnExpansion]) {
        match value {
            Value::Object(members) if members.is_empty() => self.fields.push(Field { name, value: "(boş)".to_string() }),
            Value::Object(members) => self.sections.push(Section { title: name, content: SectionContent::Document(Self::from_object(members)) }),
            Value::Array(items) => self.add_array(name, items, expansions),
            scalar => self.fields.push(Field { name, value: scalar_text(&scalar).unwrap_or_default() }),
        }
    }

    fn add_array(&mut self, name: String, items: Vec<Value>, expansions: &[ColumnExpansion]) {
        let all_scalars = items.iter().all(is_scalar);
        let all_objects = items.iter().all(Value::is_object);
        if items.is_empty() {
            self.fields.push(Field { name, value: "(boş liste)".to_string() });
        } else if all_scalars && items.len() <= INLINE_LIST_LIMIT {
            self.fields.push(Field { name, value: items.iter().filter_map(scalar_text).collect::<Vec<_>>().join(", ") });
        } else if all_objects && items.len() <= NESTED_DOCUMENT_LIMIT && items.iter().any(holds_tables) {
            for (index, item) in items.into_iter().enumerate() {
                let title = match first_text_member(&item) {
                    Some(label) => format!("{name} {} · {label}", index + 1),
                    None => format!("{name} {}", index + 1),
                };
                self.sections.push(Section { title, content: SectionContent::Document(Self::from_json(item)) });
            }
        } else if all_scalars || all_objects {
            self.sections.push(Section { title: name, content: SectionContent::Table(TableModel::from_items(items, expansions)) });
        } else {
            self.sections.push(Section { title: name, content: SectionContent::Tree(Value::Array(items)) });
        }
    }
}

/// The `<name>_columns` lists of an object: arrays of strings.
fn column_expansions(members: &Map<String, Value>) -> Vec<ColumnExpansion> {
    members
        .iter()
        .filter_map(|(key, value)| {
            let row_key = key.strip_suffix(COLUMN_NAMES_SUFFIX).filter(|row_key| !row_key.is_empty())?;
            let names = value.as_array()?.iter().map(|name| name.as_str().map(str::to_lowercase)).collect::<Option<Vec<_>>>()?;
            Some(ColumnExpansion { row_key: row_key.to_string(), names })
        })
        .collect()
}

/// Whether an object has members that need a table of their own (objects, or arrays of objects).
fn holds_tables(value: &Value) -> bool {
    value.as_object().is_some_and(|members| {
        members.values().any(|member| match member {
            Value::Object(_) => true,
            Value::Array(items) => items.iter().any(Value::is_object),
            _ => false,
        })
    })
}

/// The first string member of an object, used to label it.
fn first_text_member(value: &Value) -> Option<&str> {
    value.as_object()?.values().find_map(Value::as_str)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn table_of(document: &ResultDocument, title: &str) -> TableModel {
        match &document.sections.iter().find(|section| section.title == title).unwrap_or_else(|| panic!("no section {title}")).content {
            SectionContent::Table(table) => table.clone(),
            other => panic!("{title} is not a table: {other:?}"),
        }
    }

    fn column_names(table: &TableModel) -> Vec<&str> {
        table.columns.iter().map(|column| column.name.as_str()).collect()
    }

    fn row_texts(table: &TableModel, row: usize) -> Vec<&str> {
        table.rows[row].iter().map(|cell| cell.text.as_str()).collect()
    }

    #[test]
    fn scalars_become_fields() {
        let document = ResultDocument::from_json(json!({"program": "hyunasf-tools", "found": true, "count": 3, "nothing": null, "tags": ["a", "b"], "none": []}));
        let fields: Vec<(&str, &str)> = document.fields.iter().map(|field| (field.name.as_str(), field.value.as_str())).collect();
        assert_eq!(fields, [("program", "hyunasf-tools"), ("found", "evet"), ("count", "3"), ("nothing", "—"), ("tags", "a, b"), ("none", "(boş liste)")]);
        assert!(document.sections.is_empty());
        assert!(!document.is_empty());
        assert!(ResultDocument::default().is_empty());
    }

    #[test]
    fn array_of_objects_becomes_a_table() {
        let document = ResultDocument::from_json(json!({
            "errors": 1,
            "issues": [
                {"severity": "error", "location": "a:1", "message": "bozuk"},
                {"severity": "info", "location": "b", "extra": 5},
            ]
        }));
        assert_eq!(document.fields.len(), 1);
        assert_eq!(document.table_count(), 1);
        let table = table_of(&document, "issues");
        assert_eq!(column_names(&table), ["severity", "location", "message", "extra"], "union of the keys in first seen order");
        assert_eq!(row_texts(&table, 0), ["hata", "a:1", "bozuk", ""]);
        assert_eq!(row_texts(&table, 1), ["bilgi", "b", "", "5"]);
        assert_eq!(table.rows[0][0].value, CellValue::Severity(Severity::Error));
        assert_eq!(table.rows[0][3].value, CellValue::Empty);
        assert_eq!(table.rows[1][3].value, CellValue::Number(5.0));
        assert_eq!(table.columns[0].width_characters, "severity".len());
        assert_eq!(table.column_index("message"), Some(2));
    }

    #[test]
    fn severity_is_only_read_from_the_severity_column() {
        let document = ResultDocument::from_json(json!([{"severity": "warning", "note": "error", "other": "x"}, {"severity": "odd"}]));
        let table = table_of(&document, "sonuç");
        assert_eq!(table.rows[0][0].value, CellValue::Severity(Severity::Warning));
        assert_eq!(table.rows[0][0].text, "uyarı");
        assert_eq!(table.rows[0][1].value, CellValue::Text);
        assert_eq!(table.rows[1][0].value, CellValue::Text);
    }

    #[test]
    fn named_parts_are_spread_into_columns() {
        let document = ResultDocument::from_json(json!({
            "kind": "item",
            "summary_columns": ["ITEM_TYPE", "SUB_TYPE"],
            "entries": [{"vnum": "19", "summary": ["ITEM_WEAPON", "WEAPON_SWORD"], "line": 20}, {"vnum": "20", "summary": ["ITEM_ARMOR"], "line": 21}]
        }));
        assert_eq!(document.fields, [Field { name: "kind".to_string(), value: "item".to_string() }], "the used name list is not repeated");
        let table = table_of(&document, "entries");
        assert_eq!(column_names(&table), ["vnum", "item_type", "sub_type", "line"]);
        assert_eq!(row_texts(&table, 0), ["19", "ITEM_WEAPON", "WEAPON_SWORD", "20"]);
        assert_eq!(row_texts(&table, 1), ["20", "ITEM_ARMOR", "", "21"]);
    }

    #[test]
    fn unused_name_list_stays_a_field() {
        let document = ResultDocument::from_json(json!({"summary_columns": ["A"], "entries": [{"vnum": 1}]}));
        assert_eq!(document.fields, [Field { name: "summary_columns".to_string(), value: "A".to_string() }]);
    }

    #[test]
    fn nested_values_are_summarized_and_kept() {
        let document = ResultDocument::from_json(json!({"quests": [
            {"name": "a", "states": ["start", "end"], "triggers": [{"npc": "1"}], "meta": {"x": 1}},
            {"name": "b", "states": [], "triggers": [], "meta": {}},
            {"name": "c"}, {"name": "d"},
        ]}));
        let table = table_of(&document, "quests");
        assert_eq!(row_texts(&table, 0), ["a", "start, end", "[1 öğe]", "{1 alan}"]);
        assert_eq!(row_texts(&table, 1), ["b", "", "", "{0 alan}"]);
        assert_eq!(table.row_value(0), json!({"name": "a", "states": ["start", "end"], "triggers": [{"npc": "1"}], "meta": {"x": 1}}));
        assert_eq!(table.row_value(2), json!({"name": "c"}));
        assert_eq!(table.row_value(99), json!({}));
    }

    #[test]
    fn row_value_keeps_scalar_types() {
        let document = ResultDocument::from_json(json!([{"vnum": 101, "ratio": 1.5, "loaded": false, "name": "x", "severity": "error"}]));
        let table = table_of(&document, "sonuç");
        assert_eq!(table.row_value(0), json!({"vnum": 101, "ratio": 1.5, "loaded": false, "name": "x", "severity": "hata"}));
    }

    #[test]
    fn few_complex_objects_become_nested_documents() {
        let document = ResultDocument::from_json(json!({
            "database": "mt2@127.0.0.1:3306/srv1_player",
            "comparisons": [{
                "kind": "mob",
                "file_rows": 2,
                "missing_in_database": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
                "changed": [{"vnum": 101, "cells": [{"column": "exp", "file": "1", "database": "2"}]}, {"vnum": 102}, {"vnum": 103}, {"vnum": 104}],
                "changed_columns": {"exp": 1},
            }]
        }));
        assert_eq!(document.fields.len(), 1);
        assert_eq!(document.sections.len(), 1);
        assert_eq!(document.sections[0].title, "comparisons 1 · mob");
        let SectionContent::Document(comparison) = &document.sections[0].content else { panic!("expected a nested document") };
        assert_eq!(comparison.fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>(), ["kind", "file_rows"]);
        assert_eq!(column_names(&table_of(comparison, "missing_in_database")), ["değer"]);
        assert_eq!(table_of(comparison, "missing_in_database").rows.len(), 13);
        assert_eq!(column_names(&table_of(comparison, "changed")), ["vnum", "cells"]);
        let SectionContent::Document(changed_columns) = &comparison.sections[2].content else { panic!("expected a nested document") };
        assert_eq!(changed_columns.fields, [Field { name: "exp".to_string(), value: "1".to_string() }]);
        assert_eq!(document.table_count(), 2);
    }

    #[test]
    fn irregular_arrays_become_trees() {
        let document = ResultDocument::from_json(json!({"mixed": [1, {"a": 2}, [3]]}));
        assert_eq!(document.sections[0].content, SectionContent::Tree(json!([1, {"a": 2}, [3]])));
        assert_eq!(document.table_count(), 0);
    }

    #[test]
    fn top_level_scalars_and_arrays_are_accepted() {
        assert_eq!(ResultDocument::from_json(json!(7)).fields, [Field { name: "değer".to_string(), value: "7".to_string() }]);
        let document = ResultDocument::from_json(json!([{"a": 1}, {"a": 2}]));
        assert_eq!(table_of(&document, "sonuç").rows.len(), 2);
        assert!(ResultDocument::from_json(json!({})).is_empty());
    }

    #[test]
    fn column_width_hint_is_capped() {
        let document = ResultDocument::from_json(json!([{"message": "x".repeat(500), "çğ": "şşşş"}]));
        let table = table_of(&document, "sonuç");
        assert_eq!(table.columns[0].width_characters, WIDEST_COLUMN_CHARACTERS);
        assert_eq!(table.columns[1].width_characters, 4, "characters, not bytes");
    }
}
