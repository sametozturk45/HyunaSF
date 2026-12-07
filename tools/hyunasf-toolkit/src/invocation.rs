//! Turning a filled-in form into the argument list of a command, and back into something a person can read.
//!
//! [`FormValues`] holds what the user entered for one command (by argument identifier). [`build_arguments`] writes
//! the tokens the command line program would receive; they are parsed by the program's own clap definition, so every
//! check clap does (types, choices) also happens here. Pure: no window code.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command_model::{ArgumentKind, ArgumentModel, CommandNode};

/// What the user entered for one argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentValue {
    /// A value typed or picked; empty means "not given". A repeatable argument takes several, separated by spaces.
    Text(String),
    /// A switch.
    Flag(bool),
    /// The ticked choices of a repeatable argument with a fixed set of values.
    Selection(Vec<String>),
}

impl ArgumentValue {
    /// The value an untouched form shows for `argument`.
    pub fn default_for(argument: &ArgumentModel) -> Self {
        match argument.kind {
            ArgumentKind::Flag => Self::Flag(false),
            _ if is_selection(argument) => Self::Selection(argument.default_values.clone()),
            _ => Self::Text(argument.default_values.join(" ")),
        }
    }

    /// Whether this value has the shape `argument` needs (a remembered value may come from an older definition).
    fn fits(&self, argument: &ArgumentModel) -> bool {
        let is_choice = |name: &String| argument.choices.iter().any(|choice| &choice.name == name);
        match (self, argument.kind) {
            (Self::Flag(_), ArgumentKind::Flag) => true,
            (Self::Selection(names), kind) if kind != ArgumentKind::Flag && is_selection(argument) => names.iter().all(is_choice),
            (Self::Text(text), kind) if kind != ArgumentKind::Flag && !is_selection(argument) => {
                argument.choices.is_empty() || text.is_empty() || argument.repeatable || is_choice(text)
            }
            _ => false,
        }
    }
}

/// A repeatable argument with fixed choices is shown as a set of check boxes.
pub fn is_selection(argument: &ArgumentModel) -> bool {
    argument.repeatable && !argument.choices.is_empty()
}

/// The values of one command's form, by argument identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FormValues {
    values: BTreeMap<String, ArgumentValue>,
}

impl FormValues {
    /// An untouched form for `command`.
    pub fn defaults(command: &CommandNode) -> Self {
        Self { values: command.arguments.iter().map(|argument| (argument.identifier.clone(), ArgumentValue::default_for(argument))).collect() }
    }

    /// Remembered values made to fit the current definition of `command`: unknown arguments are dropped, missing or
    /// misshapen ones get their default.
    pub fn reconciled(mut self, command: &CommandNode) -> Self {
        let values = command
            .arguments
            .iter()
            .map(|argument| {
                let value = self.values.remove(&argument.identifier).filter(|value| value.fits(argument)).unwrap_or_else(|| ArgumentValue::default_for(argument));
                (argument.identifier.clone(), value)
            })
            .collect();
        Self { values }
    }

    /// A copy without the secret arguments of `command`, for remembering between runs.
    pub fn without_sensitive(&self, command: &CommandNode) -> Self {
        let values = self
            .values
            .iter()
            .filter(|(identifier, _)| !command.argument(identifier).is_some_and(|argument| argument.sensitive))
            .map(|(identifier, value)| (identifier.clone(), value.clone()))
            .collect();
        Self { values }
    }

    /// A copy for display: the values of secret arguments are replaced with dots.
    pub fn masked(&self, command: &CommandNode) -> Self {
        let mut masked = self.clone();
        for argument in command.arguments.iter().filter(|argument| argument.sensitive) {
            if let Some(ArgumentValue::Text(text)) = masked.values.get_mut(&argument.identifier).filter(|value| matches!(value, ArgumentValue::Text(text) if !text.is_empty())) {
                *text = "•••".to_string();
            }
        }
        masked
    }

    pub fn get(&self, identifier: &str) -> Option<&ArgumentValue> {
        self.values.get(identifier)
    }

    /// The value of `argument`, created with its default when missing.
    pub fn entry(&mut self, argument: &ArgumentModel) -> &mut ArgumentValue {
        self.values.entry(argument.identifier.clone()).or_insert_with(|| ArgumentValue::default_for(argument))
    }

    pub fn set(&mut self, identifier: &str, value: ArgumentValue) {
        self.values.insert(identifier.to_string(), value);
    }

    /// The single text value of an argument, when it has one.
    pub fn text(&self, identifier: &str) -> Option<&str> {
        match self.values.get(identifier) {
            Some(ArgumentValue::Text(text)) if !text.trim().is_empty() => Some(text.trim()),
            _ => None,
        }
    }
}

/// Why a form cannot be run yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvocationProblem {
    /// A required argument is empty.
    MissingRequired { label: String },
    /// A positional is filled in while an earlier one is empty; the command line cannot express that.
    PositionalGap { missing: String, given: String },
}

impl InvocationProblem {
    /// The message shown under the form.
    pub fn message(&self) -> String {
        match self {
            Self::MissingRequired { label } => format!("Zorunlu alan boş: {label}"),
            Self::PositionalGap { missing, given } => format!("{given} verildiğinde {missing} de doldurulmalı (sıralı argümanlar atlanamaz)"),
        }
    }
}

/// The values to pass for `argument` (empty: leave it out).
fn entered_values(argument: &ArgumentModel, values: &FormValues) -> Vec<String> {
    match values.get(&argument.identifier) {
        Some(ArgumentValue::Selection(names)) => names.clone(),
        Some(ArgumentValue::Text(text)) if argument.repeatable => text.split_whitespace().map(str::to_string).collect(),
        Some(ArgumentValue::Text(text)) if !text.trim().is_empty() => vec![text.trim().to_string()],
        _ => Vec::new(),
    }
}

/// The tokens after the program name that run `command` with `values`: the command path, the options and flags, then
/// the positionals. Values equal to the argument's default are left out, as a person would.
pub fn build_arguments(command: &CommandNode, values: &FormValues) -> Result<Vec<String>, InvocationProblem> {
    let mut tokens = command.path.clone();
    let mut positional_tokens = Vec::new();
    let mut first_empty_positional: Option<&ArgumentModel> = None;

    for argument in &command.arguments {
        if argument.kind == ArgumentKind::Flag {
            if values.get(&argument.identifier) == Some(&ArgumentValue::Flag(true)) {
                tokens.push(argument.spelling());
            }
            continue;
        }
        let entered = entered_values(argument, values);
        if entered.is_empty() && argument.required {
            return Err(InvocationProblem::MissingRequired { label: argument.label() });
        }
        match argument.kind {
            ArgumentKind::Positional => match (entered.is_empty(), first_empty_positional) {
                (true, None) => first_empty_positional = Some(argument),
                (true, Some(_)) => {}
                (false, Some(missing)) => return Err(InvocationProblem::PositionalGap { missing: missing.label(), given: argument.label() }),
                (false, None) => positional_tokens.extend(entered),
            },
            _ if entered == argument.default_values => {}
            _ => {
                for value in entered {
                    tokens.push(argument.spelling());
                    tokens.push(value);
                }
            }
        }
    }

    // A positional that looks like an option (`-5`) must come after `--`.
    if positional_tokens.iter().any(|token| token.starts_with('-')) {
        tokens.push("--".to_string());
    }
    tokens.extend(positional_tokens);
    Ok(tokens)
}

/// The command as it would be typed in a shell (for display and copying).
pub fn command_line_text(program: &str, tokens: &[String]) -> String {
    std::iter::once(program.to_string()).chain(tokens.iter().map(|token| quote_for_shell(token))).collect::<Vec<_>>().join(" ")
}

fn quote_for_shell(token: &str) -> String {
    let is_plain = |character: char| character.is_alphanumeric() || "-_./=:,+@%~".contains(character);
    if !token.is_empty() && token.chars().all(is_plain) { token.to_string() } else { format!("'{}'", token.replace('\'', "'\\''")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_model::tests::{path, sample_command_line, sample_tree};

    fn list_command() -> CommandNode {
        sample_tree().find(&path(&["data", "list"])).unwrap().clone()
    }

    fn text(value: &str) -> ArgumentValue {
        ArgumentValue::Text(value.to_string())
    }

    #[test]
    fn defaults_come_from_the_definition() {
        let values = FormValues::defaults(&list_command());
        assert_eq!(values.get("limit"), Some(&text("50")));
        assert_eq!(values.get("kind"), Some(&text("")));
        assert_eq!(values.get("all"), Some(&ArgumentValue::Flag(false)));
        assert_eq!(values.get("category"), Some(&ArgumentValue::Selection(Vec::new())));
        assert_eq!(values.text("limit"), Some("50"));
        assert_eq!(values.text("kind"), None);
    }

    #[test]
    fn required_arguments_must_be_filled() {
        let command = list_command();
        let problem = build_arguments(&command, &FormValues::defaults(&command)).unwrap_err();
        assert_eq!(problem, InvocationProblem::MissingRequired { label: "TÜR".to_string() });
        assert_eq!(problem.message(), "Zorunlu alan boş: TÜR");
    }

    #[test]
    fn tokens_follow_the_command_line_rules() {
        let command = list_command();
        let mut values = FormValues::defaults(&command);
        values.set("kind", text("item"));
        assert_eq!(build_arguments(&command, &values).unwrap(), ["data", "list", "item"], "defaults are left out");

        values.set("name", text(" Sword+9 "));
        values.set("limit", text("5"));
        values.set("all", ArgumentValue::Flag(true));
        values.set("category", ArgumentValue::Selection(vec!["native".to_string(), "unknown".to_string()]));
        values.set("tag", text("a  b"));
        values.set("data-dir", text("/tmp/my data"));
        let tokens = build_arguments(&command, &values).unwrap();
        assert_eq!(
            tokens,
            ["data", "list", "--limit", "5", "--category", "native", "--category", "unknown", "--tag", "a", "--tag", "b", "--all", "--data-dir", "/tmp/my data", "item", "Sword+9"]
        );
        assert_eq!(
            command_line_text("sample-tools", &tokens),
            "sample-tools data list --limit 5 --category native --category unknown --tag a --tag b --all --data-dir '/tmp/my data' item Sword+9"
        );
    }

    #[test]
    fn built_tokens_are_accepted_by_clap() {
        let command = list_command();
        let mut values = FormValues::defaults(&command);
        values.set("kind", text("mob"));
        values.set("name", text("-5"));
        values.set("category", ArgumentValue::Selection(vec!["library".to_string()]));
        values.set("verbose", ArgumentValue::Flag(true));
        let tokens = build_arguments(&command, &values).unwrap();
        assert_eq!(tokens, ["data", "list", "--category", "library", "--verbose", "--", "mob", "-5"]);

        let matches = sample_command_line().try_get_matches_from(std::iter::once("sample-tools".to_string()).chain(tokens)).unwrap();
        let (_, data) = matches.subcommand().unwrap();
        let (name, list) = data.subcommand().unwrap();
        assert_eq!(name, "list");
        assert_eq!(list.get_one::<String>("name").map(String::as_str), Some("-5"));
        assert_eq!(list.get_one::<usize>("limit"), Some(&50));
        assert!(list.get_flag("verbose"));
    }

    #[test]
    fn a_skipped_positional_is_reported() {
        let command = sample_tree().find(&path(&["data", "list"])).unwrap().clone();
        let mut optional_first = command.clone();
        optional_first.arguments[0].required = false;
        let mut values = FormValues::defaults(&optional_first);
        values.set("name", text("x"));
        let problem = build_arguments(&optional_first, &values).unwrap_err();
        assert_eq!(problem, InvocationProblem::PositionalGap { missing: "TÜR".to_string(), given: "AD".to_string() });
    }

    #[test]
    fn remembered_values_are_fitted_to_the_definition() {
        let command = list_command();
        let mut remembered = FormValues::default();
        remembered.set("kind", text("npc")); // no longer a choice
        remembered.set("limit", ArgumentValue::Flag(true)); // wrong shape
        remembered.set("name", text("kept"));
        remembered.set("category", ArgumentValue::Selection(vec!["native".to_string()]));
        remembered.set("removed-argument", text("x"));
        let values = remembered.reconciled(&command);
        assert_eq!(values.get("kind"), Some(&text("")));
        assert_eq!(values.get("limit"), Some(&text("50")));
        assert_eq!(values.get("name"), Some(&text("kept")));
        assert_eq!(values.get("category"), Some(&ArgumentValue::Selection(vec!["native".to_string()])));
        assert_eq!(values.get("removed-argument"), None);
        assert_eq!(values.get("all"), Some(&ArgumentValue::Flag(false)));
    }

    #[test]
    fn secrets_are_not_remembered() {
        let command = list_command();
        let mut values = FormValues::defaults(&command);
        values.set("database-password", text("hunter2"));
        values.set("name", text("kept"));
        let remembered = values.without_sensitive(&command);
        assert_eq!(remembered.get("database-password"), None);
        assert_eq!(remembered.get("name"), Some(&text("kept")));
        assert!(!serde_json::to_string(&remembered).unwrap().contains("hunter2"));
    }

    #[test]
    fn secrets_are_masked_for_display() {
        let command = list_command();
        let mut values = FormValues::defaults(&command);
        values.set("kind", text("item"));
        values.set("database-password", text("hunter2"));
        let shown = command_line_text("sample-tools", &build_arguments(&command, &values.masked(&command)).unwrap());
        assert_eq!(shown, "sample-tools data list --database-password '•••' item");
        assert_eq!(FormValues::defaults(&command).masked(&command), FormValues::defaults(&command));
    }

    #[test]
    fn values_round_trip_through_json() {
        let command = list_command();
        let mut values = FormValues::defaults(&command);
        values.set("kind", text("item"));
        values.set("all", ArgumentValue::Flag(true));
        let json = serde_json::to_string(&values).unwrap();
        assert_eq!(serde_json::from_str::<FormValues>(&json).unwrap(), values);
    }
}
