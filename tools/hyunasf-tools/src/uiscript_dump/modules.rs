//! Stand-in modules a script can use (counterparts of `SymbolicModule`, `LocaleModule` and `HelperModule`).
//!
//! * [`SymbolicModule`]: a C++ module of the client (`app`, `item`, `player`, `grp` ...). Every attribute is a symbol
//!   (`item.EQUIPMENT_BODY`); a constant the script assigns itself (`app.X = 0`) is used and reported.
//! * [`LocaleModule`]: `uiScriptLocale` / `localeInfo`. An attribute is a locale key (kept as a key, not translated);
//!   path constants are resolved; a function of the module stays a symbol.
//! * [`HelperModule`]: a pure Python helper module of the client (`utils`) whose real functions run.
//!
//! A module used without an `import` (the original sandbox allows that) is reported as implicit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::locale_catalogue::LocaleCatalogue;
use super::python::PythonError;
use super::python::symbolic::Symbolic;
use super::python::value::{ModuleObject, Namespace, Value, repr, text};
use super::recorder::{EvaluationRecorder, ModuleAssignment};

/// Attribute names Python itself may probe on a module object. Everything else, including the client's own double
/// underscore flags (`app.__BL_MULTI_LANGUAGE__`), is a module constant.
const PYTHON_PROTOCOL_ATTRIBUTES: &[&str] =
    &["__path__", "__spec__", "__file__", "__all__", "__dict__", "__loader__", "__package__", "__wrapped__", "__class__", "__name__", "__doc__", "__iter__", "__len__", "__call__", "__getitem__"];

fn protocol_attribute_error(attribute: &str) -> Option<PythonError> {
    PYTHON_PROTOCOL_ATTRIBUTES.contains(&attribute).then(|| PythonError::attribute_error(attribute))
}

/// A C++ module stand-in.
pub struct SymbolicModule {
    name: String,
    recorder: Rc<RefCell<EvaluationRecorder>>,
    assigned: RefCell<HashMap<String, Value>>,
    imported: RefCell<bool>,
}

impl SymbolicModule {
    pub fn new(name: &str, recorder: Rc<RefCell<EvaluationRecorder>>) -> Self {
        Self { name: name.to_string(), recorder, assigned: RefCell::new(HashMap::new()), imported: RefCell::new(false) }
    }

    fn note_access(&self) {
        if !*self.imported.borrow() {
            self.recorder.borrow_mut().note_implicit_module(&self.name);
        }
    }
}

impl ModuleObject for SymbolicModule {
    fn name(&self) -> &str {
        &self.name
    }

    fn get_attribute(&self, attribute: &str, _line: u32) -> Result<Value, PythonError> {
        if let Some(error) = protocol_attribute_error(attribute) {
            return Err(error);
        }
        self.note_access();
        if let Some(value) = self.assigned.borrow().get(attribute) {
            return Ok(value.clone());
        }
        Ok(Value::Symbolic(Symbolic::symbol(format!("{}.{attribute}", self.name), None)))
    }

    fn set_attribute(&self, attribute: &str, value: Value, line: u32) -> Result<(), PythonError> {
        // Scripts sometimes patch a module constant (`app.SPECIAL_ACTION_START_INDEX = 0`).
        self.note_access();
        let shown = repr(&value);
        self.assigned.borrow_mut().insert(attribute.to_string(), value);
        self.recorder.borrow_mut().module_assignments.push(ModuleAssignment { name: format!("{}.{attribute}", self.name), value: shown, line });
        Ok(())
    }

    fn mark_imported(&self) {
        *self.imported.borrow_mut() = true;
    }
}

/// `uiScriptLocale` / `localeInfo`.
pub struct LocaleModule {
    name: String,
    recorder: Rc<RefCell<EvaluationRecorder>>,
    catalogue: Rc<LocaleCatalogue>,
    imported: RefCell<bool>,
    assigned: RefCell<HashMap<String, Value>>,
}

impl LocaleModule {
    pub fn new(name: &str, recorder: Rc<RefCell<EvaluationRecorder>>, catalogue: Rc<LocaleCatalogue>) -> Self {
        Self { name: name.to_string(), recorder, catalogue, imported: RefCell::new(false), assigned: RefCell::new(HashMap::new()) }
    }
}

impl ModuleObject for LocaleModule {
    fn name(&self) -> &str {
        &self.name
    }

    fn get_attribute(&self, attribute: &str, _line: u32) -> Result<Value, PythonError> {
        // An attribute the script set itself is a plain instance attribute (found before `__getattr__`).
        if let Some(value) = self.assigned.borrow().get(attribute) {
            return Ok(value.clone());
        }
        if let Some(error) = protocol_attribute_error(attribute) {
            return Err(error);
        }
        if !*self.imported.borrow() {
            self.recorder.borrow_mut().note_implicit_module(&self.name);
        }
        if let Some(path) = self.catalogue.path_constant(&self.name, attribute) {
            self.recorder.borrow_mut().path_constants.insert(format!("{}.{attribute}", self.name), path.to_string());
            return Ok(text(path));
        }
        if self.catalogue.is_function(&self.name, attribute) {
            return Ok(Value::Symbolic(Symbolic::symbol(format!("{}.{attribute}", self.name), None)));
        }
        Ok(Value::Symbolic(Symbolic::locale(&self.name, attribute)))
    }

    fn set_attribute(&self, attribute: &str, value: Value, _line: u32) -> Result<(), PythonError> {
        self.assigned.borrow_mut().insert(attribute.to_string(), value);
        Ok(())
    }

    fn mark_imported(&self) {
        *self.imported.borrow_mut() = true;
    }
}

/// A pure Python helper module (its global variables after running its source).
pub struct HelperModule {
    name: String,
    namespace: Namespace,
}

impl HelperModule {
    pub fn new(name: &str, namespace: Namespace) -> Self {
        Self { name: name.to_string(), namespace }
    }
}

impl ModuleObject for HelperModule {
    fn name(&self) -> &str {
        &self.name
    }

    fn get_attribute(&self, attribute: &str, _line: u32) -> Result<Value, PythonError> {
        self.namespace.borrow().get(attribute).cloned().ok_or_else(|| PythonError::attribute_error(format!("{} modülünde '{attribute}' yok", self.name)))
    }

    fn set_attribute(&self, attribute: &str, value: Value, _line: u32) -> Result<(), PythonError> {
        self.namespace.borrow_mut().insert(attribute.to_string(), value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_module_records_implicit_use_and_assignments() {
        let recorder = Rc::new(RefCell::new(EvaluationRecorder::default()));
        let item = SymbolicModule::new("item", Rc::clone(&recorder));
        let Ok(Value::Symbolic(symbol)) = item.get_attribute("EQUIPMENT_BODY", 1) else { panic!("symbol expected") };
        assert_eq!(symbol.text, "item.EQUIPMENT_BODY");
        assert_eq!(recorder.borrow().implicit_modules, vec!["item"]);
        item.set_attribute("START", Value::Integer(0), 4).expect("assignable");
        assert!(matches!(item.get_attribute("START", 5), Ok(Value::Integer(0))));
        assert_eq!(recorder.borrow().module_assignments[0], ModuleAssignment { name: "item.START".to_string(), value: "0".to_string(), line: 4 });
        assert_eq!(item.get_attribute("__file__", 1).unwrap_err().type_name, "AttributeError");
        assert!(matches!(item.get_attribute("__BL_FLAG__", 1), Ok(Value::Symbolic(_))));
    }
}
