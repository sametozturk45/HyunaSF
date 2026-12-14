//! Runs one layout script the way the client's `PythonScriptLoader.LoadScriptFile` does, symbolically
//! (counterpart of `ScriptEvaluator` in `tools/client-ui/dump-uiscript.py`).
//!
//! The script runs with the loader's dictionary (`SCREEN_WIDTH`, `SCREEN_HEIGHT`, `PLAYER_NAME_MAX_LEN`,
//! `DRAGON_SOUL_EQUIPMENT_SLOT_START`, `LOCALE_PATH`) and the sandbox's modules reachable without an import; the
//! result is its `window` variable.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use super::locale_catalogue::{LOCALE_MODULES, LocaleCatalogue};
use super::modules::{HelperModule, LocaleModule, SymbolicModule};
use super::python::interpreter::{EvaluationHost, Interpreter};
use super::python::symbolic::{KnownValues, Symbolic};
use super::python::syntax::{ExpressionKind, Statement, visit_dictionaries};
use super::python::value::{CodeUnit, ModuleObject, Namespace, Value, text};
use super::python::{PythonError, syntax::Constant};
use super::recorder::EvaluationRecorder;
use super::source_text::{decode_source, parse_python2_source};

/// Names the original loader allows a layout script to use without importing them (`Sandbox(True, [...])`).
pub const SANDBOX_ALLOWED_MODULES: [&str; 8] = ["uiScriptLocale", "localeInfo", "sys", "item", "app", "player", "utils", "grp"];
/// Time a script may run.
pub const SCRIPT_TIME_LIMIT: Duration = Duration::from_secs(20);

/// A pure Python helper module of the client, parsed once per run.
pub struct HelperSource {
    pub statements: Vec<Statement>,
    pub source: Rc<str>,
}

/// Everything shared by all scripts of a run.
pub struct EvaluationEnvironment {
    pub locale_catalogue: Rc<LocaleCatalogue>,
    pub known_values: KnownValues,
    pub undefined_flags: HashSet<String>,
    /// Module name -> its parsed source (`utils`).
    pub helper_sources: HashMap<String, HelperSource>,
    pub registered_flags: Option<HashSet<String>>,
}

/// Error type, message and the script line it happened on (`describe_error`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationError {
    pub type_name: String,
    pub message: String,
    pub line: u32,
}

/// The result of evaluating one script.
pub struct ScriptEvaluation {
    pub recorder: Rc<RefCell<EvaluationRecorder>>,
    pub window: Option<Value>,
    pub error: Option<EvaluationError>,
    pub source_encoding: Option<&'static str>,
    pub python2_fixes: Vec<&'static str>,
}

impl ScriptEvaluation {
    /// A script that could not even be read.
    pub fn failed(error: EvaluationError) -> Self {
        Self { recorder: Rc::new(RefCell::new(EvaluationRecorder::default())), window: None, error: Some(error), source_encoding: None, python2_fixes: Vec::new() }
    }
}

/// The interpreter's view of the dump: decisions and warnings go to the recorder, imports to the module table.
struct DumpHost<'a> {
    recorder: Rc<RefCell<EvaluationRecorder>>,
    modules: HashMap<String, Rc<dyn ModuleObject>>,
    environment: &'a EvaluationEnvironment,
}

impl DumpHost<'_> {
    fn module_for(&mut self, name: &str) -> Rc<dyn ModuleObject> {
        if let Some(module) = self.modules.get(name) {
            return Rc::clone(module);
        }
        let module: Rc<dyn ModuleObject> = if LOCALE_MODULES.contains(&name) {
            Rc::new(LocaleModule::new(name, Rc::clone(&self.recorder), Rc::clone(&self.environment.locale_catalogue)))
        } else {
            Rc::new(SymbolicModule::new(name, Rc::clone(&self.recorder)))
        };
        self.modules.insert(name.to_string(), Rc::clone(&module));
        module
    }
}

impl EvaluationHost for DumpHost<'_> {
    fn decide(&mut self, condition: &Rc<Symbolic>, line: u32) -> bool {
        let mut recorder = self.recorder.borrow_mut();
        if !recorder.active {
            return true;
        }
        recorder.decide(condition, line)
    }

    fn pending_decision_count(&self) -> usize {
        self.recorder.borrow().pending_decision_count()
    }

    fn record_branch(&mut self, line: u32, condition: String, taken: bool) {
        let mut recorder = self.recorder.borrow_mut();
        if recorder.active {
            recorder.record_branch(line, condition, taken);
        }
    }

    fn warn(&mut self, message: String, line: u32) {
        let mut recorder = self.recorder.borrow_mut();
        if recorder.active {
            recorder.warn(message, line);
        }
    }

    fn import_module(&mut self, name: &str) -> Result<Value, PythonError> {
        let module = self.module_for(name);
        module.mark_imported();
        self.recorder.borrow_mut().note_import(name);
        Ok(Value::Module(module))
    }

    fn print(&mut self, line: String) {
        self.recorder.borrow_mut().printed_lines.push(line);
    }
}

fn error_from_python(error: PythonError) -> EvaluationError {
    EvaluationError { type_name: error.type_name, message: error.message, line: error.line.unwrap_or(0) }
}

/// Evaluates layout scripts against one environment.
pub struct ScriptEvaluator<'a> {
    environment: &'a EvaluationEnvironment,
}

impl<'a> ScriptEvaluator<'a> {
    pub fn new(environment: &'a EvaluationEnvironment) -> Self {
        Self { environment }
    }

    pub fn evaluate(&self, source_bytes: &[u8]) -> ScriptEvaluation {
        let environment = self.environment;
        let recorder = Rc::new(RefCell::new(EvaluationRecorder::new(environment.known_values.clone(), environment.undefined_flags.clone(), environment.registered_flags.clone())));
        let mut evaluation = ScriptEvaluation { recorder: Rc::clone(&recorder), window: None, error: None, source_encoding: None, python2_fixes: Vec::new() };
        let (source, encoding) = decode_source(source_bytes);
        evaluation.source_encoding = Some(encoding);
        let parsed = match parse_python2_source(&source) {
            Ok(parsed) => parsed,
            Err(failure) => {
                evaluation.python2_fixes = failure.fixes;
                evaluation.error = Some(EvaluationError { type_name: failure.problem.type_name.to_string(), message: failure.problem.message, line: failure.problem.line });
                return evaluation;
            }
        };
        evaluation.python2_fixes = parsed.fixes.clone();
        for (line, key) in duplicate_dictionary_keys(&parsed.statements) {
            recorder.borrow_mut().warn(format!("sözlükte yinelenen anahtar '{key}' (sonuncusu geçerli)"), line);
        }

        let mut host = DumpHost { recorder: Rc::clone(&recorder), modules: HashMap::new(), environment };
        let mut builtins = HashMap::new();
        let mut helper_namespaces = Vec::new();
        for name in SANDBOX_ALLOWED_MODULES {
            let module: Rc<dyn ModuleObject> = match environment.helper_sources.get(name) {
                Some(helper) => {
                    let namespace: Namespace = Rc::new(RefCell::new(HashMap::from([("__name__".to_string(), text(name))])));
                    helper_namespaces.push((Rc::clone(&namespace), helper));
                    let module: Rc<dyn ModuleObject> = Rc::new(HelperModule::new(name, namespace));
                    host.modules.insert(name.to_string(), Rc::clone(&module));
                    module
                }
                None => host.module_for(name),
            };
            builtins.insert(name.to_string(), Value::Module(module));
        }
        let globals: Namespace = Rc::new(RefCell::new(HashMap::from([
            ("__name__".to_string(), text("uiscript")),
            ("SCREEN_WIDTH".to_string(), Value::Symbolic(Symbolic::symbol("SCREEN_WIDTH", Some(true)))),
            ("SCREEN_HEIGHT".to_string(), Value::Symbolic(Symbolic::symbol("SCREEN_HEIGHT", Some(true)))),
            ("PLAYER_NAME_MAX_LEN".to_string(), Value::Symbolic(Symbolic::symbol("chr.CHARACTER_NAME_MAX_LEN", None))),
            ("DRAGON_SOUL_EQUIPMENT_SLOT_START".to_string(), Value::Symbolic(Symbolic::symbol("player.DRAGON_SOUL_EQUIPMENT_SLOT_START", None))),
            ("LOCALE_PATH".to_string(), text(environment.locale_catalogue.locale_path.as_str())),
        ])));

        let script_code = Rc::new(CodeUnit { source: Rc::from(parsed.source.as_str()), is_script: true });
        let outcome = {
            let mut interpreter = Interpreter::new(&mut host, builtins, SCRIPT_TIME_LIMIT);
            // Helper modules are loaded before the recorder becomes active (as in the original).
            let mut outcome = Ok(());
            for (namespace, helper) in &helper_namespaces {
                let code = Rc::new(CodeUnit { source: Rc::clone(&helper.source), is_script: false });
                outcome = interpreter.run_module(&helper.statements, namespace, code);
                if outcome.is_err() {
                    break;
                }
            }
            if outcome.is_ok() {
                recorder.borrow_mut().active = true;
                outcome = interpreter.run_module(&parsed.statements, &globals, script_code);
                recorder.borrow_mut().active = false;
            }
            outcome
        };
        recorder.borrow_mut().flush_pending_decisions();
        if let Err(error) = outcome {
            evaluation.error = Some(error_from_python(error));
            return evaluation;
        }
        match globals.borrow().get("window") {
            Some(window) => evaluation.window = Some(window.clone()),
            None => evaluation.error = Some(EvaluationError { type_name: "LookupError".to_string(), message: "betik 'window' değişkenini tanımlamıyor".to_string(), line: 0 }),
        }
        evaluation
    }
}

/// Duplicate string keys of dictionary displays, as (line of the repeated key, key), in the original's order.
fn duplicate_dictionary_keys(statements: &[Statement]) -> Vec<(u32, String)> {
    let mut duplicates = Vec::new();
    visit_dictionaries(statements, &mut |entries| {
        let mut seen = HashSet::new();
        for (key, _) in entries {
            if let Some(key) = key
                && let ExpressionKind::Constant(Constant::Text(value)) = &key.kind
            {
                if seen.contains(value) {
                    duplicates.push((key.location.line, value.clone()));
                }
                seen.insert(value.clone());
            }
        }
    });
    duplicates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uiscript_dump::python::parser::parse_module;

    #[test]
    fn duplicate_keys_are_found_in_order() {
        let statements = parse_module("window = {'a': 1,\n 'b': {'c': 1, 'c': 2},\n 'a': 3}\n").expect("parses");
        assert_eq!(duplicate_dictionary_keys(&statements), vec![(3, "a".to_string()), (2, "c".to_string())]);
    }
}
