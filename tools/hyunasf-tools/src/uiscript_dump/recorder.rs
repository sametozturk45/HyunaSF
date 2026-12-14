//! What happened while one script ran: decisions of symbolic conditions, branches, modules, symbols, locale keys,
//! warnings (counterpart of `EvaluationRecorder` in `tools/client-ui/dump-uiscript.py`).

use std::collections::{BTreeMap, HashMap, HashSet};

use super::json_text::JsonValue;
use super::python::symbolic::{KnownValues, Symbolic};

/// Basis of a decision taken for a symbolic condition.
pub const BASIS_OVERRIDE: &str = "override";
pub const BASIS_CLIENT_SOURCE: &str = "client-source";
pub const BASIS_ASSUMED: &str = "assumed";
pub const BASIS_ASSUMED_UNDEFINED: &str = "assumed-undefined-in-client-source";
pub const BASIS_ASSUMED_ABSENT: &str = "assumed-absent-from-client-source";
pub const ASSUMED_BASES: [&str; 3] = [BASIS_ASSUMED, BASIS_ASSUMED_UNDEFINED, BASIS_ASSUMED_ABSENT];

/// One decided symbolic condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub expression: String,
    pub value: bool,
    pub basis: &'static str,
    pub line: u32,
}

impl Decision {
    /// `{"expression", "value", "basis"}` (inside a branch record).
    pub fn summary_json(&self) -> JsonValue {
        JsonValue::object([("expression", JsonValue::text(&self.expression)), ("value", JsonValue::Bool(self.value)), ("basis", JsonValue::text(self.basis))])
    }

    /// `{"expression", "value", "basis", "line"}` (a decision outside an `if`).
    pub fn full_json(&self) -> JsonValue {
        JsonValue::object([
            ("expression", JsonValue::text(&self.expression)),
            ("value", JsonValue::Bool(self.value)),
            ("basis", JsonValue::text(self.basis)),
            ("line", JsonValue::Integer(i64::from(self.line))),
        ])
    }
}

/// A conditional whose test needed symbolic decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRecord {
    pub line: u32,
    pub condition: String,
    pub taken: bool,
    /// Distinct decisions (expression, value, basis) in the order they were taken.
    pub decisions: Vec<Decision>,
    pub count: u32,
}

impl BranchRecord {
    pub fn to_json(&self) -> JsonValue {
        JsonValue::object([
            ("line", JsonValue::Integer(i64::from(self.line))),
            ("condition", JsonValue::text(&self.condition)),
            ("taken", JsonValue::Bool(self.taken)),
            ("decisions", JsonValue::Array(self.decisions.iter().map(Decision::summary_json).collect())),
            ("count", JsonValue::Integer(i64::from(self.count))),
        ])
    }
}

/// A warning about a script line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub line: u32,
    pub message: String,
}

impl Warning {
    pub fn to_json(&self) -> JsonValue {
        JsonValue::object([("line", JsonValue::Integer(i64::from(self.line))), ("message", JsonValue::text(&self.message))])
    }
}

/// `app.X = value` done by a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleAssignment {
    pub name: String,
    pub value: String,
    pub line: u32,
}

impl ModuleAssignment {
    pub fn to_json(&self) -> JsonValue {
        JsonValue::object([("name", JsonValue::text(&self.name)), ("value", JsonValue::text(&self.value)), ("line", JsonValue::Integer(i64::from(self.line)))])
    }
}

/// Everything worth reporting about one script evaluation.
#[derive(Debug, Default)]
pub struct EvaluationRecorder {
    pub known_values: KnownValues,
    pub undefined_flags: HashSet<String>,
    /// Every `app.*` constant the client source registers; `None` when the source was not read.
    pub registered_flags: Option<HashSet<String>>,
    /// False while helper modules are loaded (the original's recorder was not active then).
    pub active: bool,
    pending_decisions: Vec<Decision>,
    pub branches: Vec<BranchRecord>,
    pub loose_decisions: Vec<Decision>,
    pub imported_modules: Vec<String>,
    pub implicit_modules: Vec<String>,
    pub symbol_counts: BTreeMap<String, u32>,
    pub call_counts: BTreeMap<String, u32>,
    pub locale_counts: BTreeMap<(String, String), u32>,
    pub path_constants: BTreeMap<String, String>,
    pub module_assignments: Vec<ModuleAssignment>,
    pub printed_lines: Vec<String>,
    pub warnings: Vec<Warning>,
}

impl EvaluationRecorder {
    pub fn new(known_values: KnownValues, undefined_flags: HashSet<String>, registered_flags: Option<HashSet<String>>) -> Self {
        Self { known_values, undefined_flags, registered_flags, ..Self::default() }
    }

    /// Adds a warning unless the same one is already there.
    pub fn warn(&mut self, message: impl Into<String>, line: u32) {
        let warning = Warning { line, message: message.into() };
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    /// Truth value of a symbolic condition, plus a record of how it was decided.
    pub fn decide(&mut self, expression: &Symbolic, line: u32) -> bool {
        let (value, basis) = match expression.resolve(&self.known_values) {
            Ok(resolved) => {
                let has_override = expression.leaf_names().iter().any(|name| self.known_values.get(name).is_some_and(|(_, basis)| *basis == BASIS_OVERRIDE));
                (python_truth(&resolved), if has_override { BASIS_OVERRIDE } else { BASIS_CLIENT_SOURCE })
            }
            Err(_) => (true, self.assumption_basis(&expression.leaf_names())),
        };
        self.pending_decisions.push(Decision { expression: expression.text.clone(), value, basis, line });
        value
    }

    /// Why a condition had to be assumed: plain unknown, or a flag the client source lacks.
    fn assumption_basis(&self, names: &[String]) -> &'static str {
        if names.iter().any(|name| self.undefined_flags.contains(name)) {
            return BASIS_ASSUMED_UNDEFINED;
        }
        if let Some(registered) = &self.registered_flags
            && names.iter().filter(|name| name.starts_with("app.") && !self.known_values.contains_key(*name)).any(|name| !registered.contains(name))
        {
            return BASIS_ASSUMED_ABSENT;
        }
        BASIS_ASSUMED
    }

    pub fn pending_decision_count(&self) -> usize {
        self.pending_decisions.len()
    }

    /// Called for every conditional whose test involved a symbol.
    pub fn record_branch(&mut self, line: u32, condition: String, taken: bool) {
        let mut decisions: Vec<Decision> = Vec::new();
        for decision in self.pending_decisions.drain(..) {
            let summary = Decision { line: 0, ..decision };
            if !decisions.contains(&summary) {
                decisions.push(summary);
            }
        }
        match self.branches.iter_mut().find(|branch| branch.line == line && branch.condition == condition && branch.taken == taken && branch.decisions == decisions) {
            Some(branch) => branch.count += 1,
            None => self.branches.push(BranchRecord { line, condition, taken, decisions, count: 1 }),
        }
    }

    /// Decisions taken outside an `if` test (e.g. `x = flag and value`); the first per (line, expression) is kept.
    pub fn flush_pending_decisions(&mut self) {
        for decision in std::mem::take(&mut self.pending_decisions) {
            if !self.loose_decisions.iter().any(|existing| existing.line == decision.line && existing.expression == decision.expression) {
                self.loose_decisions.push(decision);
            }
        }
    }

    pub fn note_implicit_module(&mut self, name: &str) {
        if !self.implicit_modules.iter().any(|existing| existing == name) {
            self.implicit_modules.push(name.to_string());
        }
    }

    pub fn note_import(&mut self, name: &str) {
        if !self.imported_modules.iter().any(|existing| existing == name) {
            self.imported_modules.push(name.to_string());
        }
    }

    /// Imported and implicitly used modules, sorted (the document's `modules`).
    pub fn module_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.imported_modules.iter().chain(self.implicit_modules.iter()).cloned().collect::<HashSet<_>>().into_iter().collect();
        names.sort();
        names
    }
}

/// Python truthiness of a resolved (concrete) value.
fn python_truth(value: &super::python::value::Value) -> bool {
    use super::python::value::Value;
    match value {
        Value::None => false,
        Value::Bool(flag) => *flag,
        Value::Integer(number) => *number != 0,
        Value::Float(number) => *number != 0.0,
        Value::Text(text) => !text.is_empty(),
        Value::Tuple(elements) => !elements.is_empty(),
        Value::List(elements) => !elements.borrow().is_empty(),
        Value::Dictionary(dictionary) => !dictionary.borrow().is_empty(),
        _ => true,
    }
}

/// Known values keyed by name (used by tests and the environment builder).
pub fn known_values_from(entries: impl IntoIterator<Item = (String, (super::python::value::Value, &'static str))>) -> KnownValues {
    entries.into_iter().collect::<HashMap<_, _>>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uiscript_dump::python::value::Value;

    #[test]
    fn decisions_follow_known_values_and_bases() {
        let known = known_values_from([("app.ON".to_string(), (Value::Integer(1), BASIS_CLIENT_SOURCE)), ("SCREEN_WIDTH".to_string(), (Value::Integer(800), BASIS_OVERRIDE))]);
        let mut recorder = EvaluationRecorder::new(known, HashSet::from(["app.GONE".to_string()]), Some(HashSet::from(["app.ON".to_string(), "app.GONE".to_string()])));
        assert!(recorder.decide(&Symbolic::symbol("app.ON", None), 3));
        let comparison = Symbolic::operation(">=", 40, vec![Value::Symbolic(Symbolic::symbol("SCREEN_WIDTH", Some(true))), Value::Integer(1036)]);
        assert!(!recorder.decide(&comparison, 4));
        assert!(recorder.decide(&Symbolic::symbol("app.GONE", None), 5));
        assert!(recorder.decide(&Symbolic::symbol("app.NEVER", None), 6));
        recorder.record_branch(6, "x".to_string(), true);
        let bases: Vec<&str> = recorder.branches[0].decisions.iter().map(|decision| decision.basis).collect();
        assert_eq!(bases, vec![BASIS_CLIENT_SOURCE, BASIS_OVERRIDE, BASIS_ASSUMED_UNDEFINED, BASIS_ASSUMED_ABSENT]);
        recorder.record_branch(6, "x".to_string(), true);
        assert_eq!(recorder.branches.len(), 2, "an empty decision list is a different branch key");
    }

    #[test]
    fn loose_decisions_keep_the_first_per_line() {
        let mut recorder = EvaluationRecorder::default();
        recorder.decide(&Symbolic::symbol("app.X", None), 2);
        recorder.decide(&Symbolic::symbol("app.X", None), 2);
        recorder.flush_pending_decisions();
        assert_eq!(recorder.loose_decisions.len(), 1);
        recorder.warn("a", 1);
        recorder.warn("a", 1);
        assert_eq!(recorder.warnings.len(), 1);
    }
}
