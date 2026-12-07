//! Following a table row to the command that shows it in full, found by convention instead of by command name: a
//! sibling command called `show` whose positional arguments can all be filled from the row (a column named like the
//! argument) or from the current form (an argument with the same name). `proto list` -> `proto show` is the first
//! user; a future group that follows the convention gets the link for free. Pure.

use crate::command_model::{CommandNode, CommandTree};
use crate::invocation::{ArgumentValue, FormValues};
use crate::result_model::{Cell, TableModel};

/// Name of the sibling command that shows one row in full.
const DETAIL_COMMAND_NAME: &str = "show";

#[derive(Debug, Clone, PartialEq, Eq)]
enum ValueSource {
    /// Taken from the clicked row.
    Column { index: usize, numeric: bool },
    /// Taken from the form of the command that produced the table.
    Fixed(String),
}

/// How to open the detail command for any row of one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrillDownPlan {
    /// Path of the command to open.
    pub target_path: Vec<String>,
    /// The column whose cells are drawn as links.
    pub link_column: usize,
    sources: Vec<(String, ValueSource)>,
}

impl DrillDownPlan {
    /// Finds the detail command for `table`, produced by `current` with `values`.
    pub fn find(tree: &CommandTree, current: &CommandNode, values: &FormValues, table: &TableModel) -> Option<Self> {
        let (_, parent_path) = current.path.split_last()?;
        let siblings = if parent_path.is_empty() { &tree.commands } else { &tree.find(parent_path)?.children };
        let target = siblings.iter().find(|sibling| sibling.name() == DETAIL_COMMAND_NAME && sibling.path != current.path && sibling.runnable)?;

        let mut sources = Vec::new();
        for argument in target.positionals() {
            let source = match table.column_index(&argument.identifier) {
                Some(index) => Some(ValueSource::Column { index, numeric: argument.numeric }),
                None => values.text(&argument.identifier).map(|text| ValueSource::Fixed(text.to_string())),
            };
            match source {
                Some(source) => sources.push((argument.identifier.clone(), source)),
                None if argument.required => return None,
                None => {}
            }
        }
        let link_column = sources.iter().find_map(|(_, source)| match source {
            ValueSource::Column { index, .. } => Some(*index),
            ValueSource::Fixed(_) => None,
        })?;
        Some(Self { target_path: target.path.clone(), link_column, sources })
    }

    /// The form of the detail command (`target`) filled in for `row`; `None` when the row has no usable value.
    pub fn values_for_row(&self, target: &CommandNode, row: &[Cell]) -> Option<FormValues> {
        let mut values = FormValues::defaults(target);
        for (identifier, source) in &self.sources {
            let text = match source {
                ValueSource::Fixed(text) => text.clone(),
                ValueSource::Column { index, numeric } => {
                    let text = row.get(*index)?.text.trim();
                    // A numeric argument takes the first number of the cell (`110000~110099` -> `110000`).
                    let text = if *numeric { &text[..text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len())] } else { text };
                    if text.is_empty() {
                        return None;
                    }
                    text.to_string()
                }
            };
            values.set(identifier, ArgumentValue::Text(text));
        }
        Some(values)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::command_model::tests::{path, sample_tree};
    use crate::result_model::{ResultDocument, SectionContent};

    fn table(value: serde_json::Value) -> TableModel {
        match ResultDocument::from_json(value).sections.into_iter().next().unwrap().content {
            SectionContent::Table(table) => table,
            other => panic!("not a table: {other:?}"),
        }
    }

    fn list_values(tree: &CommandTree, kind: &str) -> (CommandNode, FormValues) {
        let list = tree.find(&path(&["data", "list"])).unwrap().clone();
        let mut values = FormValues::defaults(&list);
        values.set("kind", ArgumentValue::Text(kind.to_string()));
        (list, values)
    }

    #[test]
    fn row_opens_the_sibling_show_command() {
        let tree = sample_tree();
        let (list, values) = list_values(&tree, "item");
        let entries = table(json!([{"vnum": "19", "name": "Sword"}, {"vnum": "110000~110099", "name": "Range"}, {"vnum": "", "name": "Broken"}]));
        let plan = DrillDownPlan::find(&tree, &list, &values, &entries).unwrap();
        assert_eq!(plan.target_path, path(&["data", "show"]));
        assert_eq!(plan.link_column, 0);
        let show = tree.find(&plan.target_path).unwrap();

        let first = plan.values_for_row(show, &entries.rows[0]).unwrap();
        assert_eq!((first.text("kind"), first.text("vnum")), (Some("item"), Some("19")));
        let range = plan.values_for_row(show, &entries.rows[1]).unwrap();
        assert_eq!(range.text("vnum"), Some("110000"), "a numeric argument takes the first number");
        assert_eq!(plan.values_for_row(show, &entries.rows[2]), None);
    }

    #[test]
    fn no_plan_without_the_needed_values() {
        let tree = sample_tree();
        let (list, values) = list_values(&tree, "item");
        assert_eq!(DrillDownPlan::find(&tree, &list, &values, &table(json!([{"name": "no vnum column"}]))), None);
        let (list, empty_kind) = list_values(&tree, "");
        assert_eq!(DrillDownPlan::find(&tree, &list, &empty_kind, &table(json!([{"vnum": "1"}]))), None, "kind is required and unknown");
    }

    #[test]
    fn show_does_not_link_to_itself_and_groups_without_show_have_no_plan() {
        let tree = sample_tree();
        let show = tree.find(&path(&["data", "show"])).unwrap();
        assert_eq!(DrillDownPlan::find(&tree, show, &FormValues::defaults(show), &table(json!([{"vnum": "1", "kind": "item"}]))), None);
        let version = tree.find(&path(&["version"])).unwrap();
        assert_eq!(DrillDownPlan::find(&tree, version, &FormValues::defaults(version), &table(json!([{"vnum": "1"}]))), None);
    }
}
