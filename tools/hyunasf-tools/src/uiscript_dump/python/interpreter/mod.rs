//! Runs a parsed module: statements, expressions, scopes, functions and the symbolic-condition bookkeeping.
//!
//! Split by concern:
//! * this file: frames, scopes, statements, expressions, assignment and calls of user functions;
//! * [`operators`]: truth values, comparisons, arithmetic dispatch (concrete or symbolic), `str()` / iteration /
//!   indexing of values;
//! * [`builtins`]: the built-in functions;
//! * [`methods`]: methods of strings, lists, dictionaries and tuples, and string formatting (`%` and `format`).
//!
//! What the original did with an AST transformer before running the script with CPython happens here directly:
//! `/` and `/=` on a name use the Python 2 division, `%` keeps a symbolic right-hand side symbolic,
//! `mapping.has_key(key)` means `key in mapping`, and every `if` / `while` / conditional expression / comprehension
//! filter test reports to the host when deciding it needed a symbolic condition.

mod builtins;
mod methods;
mod operators;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::symbolic::Symbolic;
use super::syntax::{BinaryOperator, CallArgument, Comprehension, Constant, Expression, ExpressionKind, Parameters, Statement, StatementKind, UnaryOperator};
use super::value::{CodeUnit, Dictionary, Function, FunctionBody, Namespace, Value, check_hashable, list, text, tuple};
use super::{PythonError, exception_matches};

/// Deepest call nesting before `RecursionError`.
const MAXIMUM_CALL_DEPTH: usize = 200;
/// How many steps run between two looks at the clock.
const CLOCK_CHECK_INTERVAL: u64 = 4096;

/// What the interpreter asks its user (the dump) about.
pub trait EvaluationHost {
    /// Truth value of a symbolic condition (`Expression.__bool__`); `line` is the script line deciding it.
    fn decide(&mut self, condition: &Rc<Symbolic>, line: u32) -> bool;
    /// Number of decisions taken since the last recorded branch (to tell whether a test was symbolic).
    fn pending_decision_count(&self) -> usize;
    /// An `if` / `while` / conditional expression / filter test whose evaluation needed symbolic decisions.
    fn record_branch(&mut self, line: u32, condition: String, taken: bool);
    /// A warning about the script, at `line`.
    fn warn(&mut self, message: String, line: u32);
    /// `import name` (the root module object).
    fn import_module(&mut self, name: &str) -> Result<Value, PythonError>;
    /// `print(...)` output.
    fn print(&mut self, line: String);
}

/// One active call: the code it runs (for quoting conditions) and the line it is at.
struct Frame {
    code: Rc<CodeUnit>,
    line: u32,
}

/// Variables visible to the code being run.
#[derive(Clone)]
struct Scope {
    globals: Namespace,
    /// Function locals (or a comprehension's variables); `None` at module level.
    locals: Option<Namespace>,
    /// Enclosing function scopes, innermost first.
    enclosing: Vec<Namespace>,
    /// `Some`: the names that are local (a function body); `None`: whatever `locals` holds (a comprehension).
    local_names: Option<Rc<HashSet<String>>>,
    global_names: Rc<HashSet<String>>,
    code: Rc<CodeUnit>,
}

/// How a statement finished.
enum Flow {
    Normal,
    Return(Value),
    Break,
    Continue,
}

/// The interpreter. One instance runs one script (and the helper modules it needs) against one host.
pub struct Interpreter<'h> {
    host: &'h mut dyn EvaluationHost,
    builtins: HashMap<String, Value>,
    frames: Vec<Frame>,
    started: Instant,
    time_limit: Duration,
    steps: u64,
}

type EvaluationResult<T> = Result<T, PythonError>;

impl<'h> Interpreter<'h> {
    /// `builtins`: names every module sees in addition to the standard built-in functions (module objects, the
    /// loader's constants ...); they override the standard ones.
    pub fn new(host: &'h mut dyn EvaluationHost, extra_builtins: HashMap<String, Value>, time_limit: Duration) -> Self {
        let mut builtins = builtins::standard_builtins();
        builtins.extend(extra_builtins);
        Self { host, builtins, frames: Vec::new(), started: Instant::now(), time_limit, steps: 0 }
    }

    /// Runs `statements` as a module whose global variables are `globals`.
    pub fn run_module(&mut self, statements: &[Statement], globals: &Namespace, code: Rc<CodeUnit>) -> EvaluationResult<()> {
        let scope = Scope { globals: Rc::clone(globals), locals: None, enclosing: Vec::new(), local_names: None, global_names: Rc::new(HashSet::new()), code: Rc::clone(&code) };
        self.frames.push(Frame { code, line: statements.first().map_or(0, |statement| statement.line) });
        let result = self.execute_block(statements, &scope);
        self.frames.pop();
        match result {
            Ok(Flow::Normal) => Ok(()),
            Ok(_) => Err(PythonError::new("SyntaxError", "'return' outside function")),
            Err(error) => Err(error),
        }
    }

    /// Line of the innermost script frame (`EvaluationRecorder.current_line`); 0 when no script code runs.
    pub fn current_line(&self) -> u32 {
        self.frames.iter().rev().find(|frame| frame.code.is_script).map_or(0, |frame| frame.line)
    }

    fn set_line(&mut self, line: u32) {
        if let Some(frame) = self.frames.last_mut() {
            frame.line = line;
        }
    }

    fn tick(&mut self) -> EvaluationResult<()> {
        self.steps += 1;
        if self.steps.is_multiple_of(CLOCK_CHECK_INTERVAL) && self.started.elapsed() > self.time_limit {
            let mut error = PythonError::new("ScriptTimeout", format!("betik {} saniyede bitmedi", self.time_limit.as_secs()));
            error.is_fatal = true;
            return Err(error);
        }
        Ok(())
    }

    /// Fills in the error's script line when it leaves a script frame for the first time.
    fn locate(&self, mut error: PythonError) -> PythonError {
        if error.line.is_none()
            && let Some(frame) = self.frames.last()
            && frame.code.is_script
        {
            error.line = Some(frame.line);
        }
        error
    }

    // -- statements ---------------------------------------------------------------------------------------------

    fn execute_block(&mut self, statements: &[Statement], scope: &Scope) -> EvaluationResult<Flow> {
        for statement in statements {
            let flow = self.execute(statement, scope).map_err(|error| self.locate(error))?;
            if !matches!(flow, Flow::Normal) {
                return Ok(flow);
            }
        }
        Ok(Flow::Normal)
    }

    fn execute(&mut self, statement: &Statement, scope: &Scope) -> EvaluationResult<Flow> {
        self.tick()?;
        self.set_line(statement.line);
        match &statement.kind {
            StatementKind::Expression(expression) => {
                self.evaluate(expression, scope)?;
            }
            StatementKind::Assign { targets, value } => {
                let value = self.evaluate(value, scope)?;
                for target in targets {
                    self.assign(target, value.clone(), scope)?;
                }
            }
            StatementKind::AugmentedAssign { target, operator, value } => self.augmented_assign(target, *operator, value, scope)?,
            StatementKind::If { test, body, otherwise } => {
                let block = if self.branch_test(test, scope)? { body } else { otherwise };
                return self.execute_block(block, scope);
            }
            StatementKind::While { test, body, otherwise } => {
                loop {
                    self.set_line(statement.line);
                    if !self.branch_test(test, scope)? {
                        return self.execute_block(otherwise, scope);
                    }
                    match self.execute_block(body, scope)? {
                        Flow::Break => return Ok(Flow::Normal),
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                        Flow::Normal | Flow::Continue => {}
                    }
                }
            }
            StatementKind::For { target, iterable, body, otherwise } => {
                let iterable = self.evaluate(iterable, scope)?;
                for element in self.iterate(&iterable)? {
                    self.tick()?;
                    self.set_line(statement.line);
                    self.assign(target, element, scope)?;
                    match self.execute_block(body, scope)? {
                        Flow::Break => return Ok(Flow::Normal),
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                        Flow::Normal | Flow::Continue => {}
                    }
                }
                return self.execute_block(otherwise, scope);
            }
            StatementKind::FunctionDefinition { name, parameters, body } => {
                let function = self.make_function(name, parameters, FunctionBody::Statements(Rc::new(body.clone())), scope)?;
                self.store_name(name, function, scope)?;
            }
            StatementKind::Return(value) => {
                let value = match value {
                    Some(value) => self.evaluate(value, scope)?,
                    None => Value::None,
                };
                return Ok(Flow::Return(value));
            }
            StatementKind::Pass | StatementKind::Global(_) | StatementKind::Nonlocal(_) => {}
            StatementKind::Break => return Ok(Flow::Break),
            StatementKind::Continue => return Ok(Flow::Continue),
            StatementKind::Import(names) => {
                for imported in names {
                    let root = imported.name.split('.').next().expect("split yields one part");
                    let module = self.import(&imported.name)?;
                    match &imported.alias {
                        Some(alias) => {
                            // `import a.b as c` binds the submodule; the stand-ins have none, so it is an attribute.
                            let mut bound = module;
                            for part in imported.name.split('.').skip(1) {
                                bound = self.get_attribute(&bound, part)?;
                            }
                            self.store_name(alias, bound, scope)?;
                        }
                        None => self.store_name(root, module, scope)?,
                    }
                }
            }
            StatementKind::ImportFrom { module, names } => {
                let mut source = self.import(module)?;
                for part in module.split('.').skip(1) {
                    source = self.get_attribute(&source, part)?;
                }
                for imported in names {
                    if imported.name == "*" {
                        return Err(PythonError::new("NotImplementedError", "from ... import * desteklenmiyor"));
                    }
                    let value = self.get_attribute(&source, &imported.name).map_err(|error| {
                        if error.type_name == "AttributeError" {
                            PythonError::new("ImportError", format!("cannot import name '{}' from '{module}'", imported.name))
                        } else {
                            error
                        }
                    })?;
                    self.store_name(imported.alias.as_ref().unwrap_or(&imported.name), value, scope)?;
                }
            }
            StatementKind::Try { body, handlers, otherwise, finally } => return self.execute_try(body, handlers, otherwise, finally, scope),
            StatementKind::Raise(exception) => {
                let Some(exception) = exception else { return Err(PythonError::new("RuntimeError", "No active exception to reraise")) };
                let value = self.evaluate(exception, scope)?;
                return Err(match value {
                    Value::ExceptionClass(name) => PythonError::new(name, ""),
                    Value::Exception(exception) => PythonError::new(&exception.0, exception.1.clone()),
                    _ => PythonError::type_error("exceptions must derive from BaseException"),
                });
            }
            StatementKind::Delete(targets) => {
                for target in targets {
                    self.delete(target, scope)?;
                }
            }
            StatementKind::Assert { test, message } => {
                let value = self.evaluate(test, scope)?;
                if !self.truth(&value)? {
                    let message = match message {
                        Some(message) => {
                            let value = self.evaluate(message, scope)?;
                            self.text_of(&value)
                        }
                        None => String::new(),
                    };
                    return Err(PythonError::new("AssertionError", message));
                }
            }
        }
        Ok(Flow::Normal)
    }

    fn execute_try(
        &mut self,
        body: &[Statement],
        handlers: &[super::syntax::ExceptHandler],
        otherwise: &[Statement],
        finally: &[Statement],
        scope: &Scope,
    ) -> EvaluationResult<Flow> {
        let depth = self.frames.len();
        let mut outcome = self.execute_block(body, scope);
        if let Err(error) = &outcome
            && !error.is_fatal
        {
            self.frames.truncate(depth);
            let error = error.clone();
            for handler in handlers {
                let caught = match &handler.types {
                    None => true,
                    Some(types) => {
                        let types = self.evaluate(types, scope)?;
                        self.handler_matches(&types, &error.type_name)?
                    }
                };
                if caught {
                    if let Some(name) = &handler.name {
                        self.store_name(name, Value::Exception(Rc::new((error.type_name.clone(), error.message.clone()))), scope)?;
                    }
                    outcome = self.execute_block(&handler.body, scope);
                    if let Some(name) = &handler.name {
                        self.delete_name(name, scope);
                    }
                    break;
                }
            }
        } else if outcome.as_ref().is_ok_and(|flow| matches!(flow, Flow::Normal)) {
            outcome = self.execute_block(otherwise, scope);
        }
        if !finally.is_empty() {
            match self.execute_block(finally, scope)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        outcome
    }

    fn handler_matches(&self, types: &Value, type_name: &str) -> EvaluationResult<bool> {
        match types {
            Value::ExceptionClass(handler) => Ok(exception_matches(type_name, handler)),
            Value::Tuple(elements) => {
                for element in elements.iter() {
                    if self.handler_matches(element, type_name)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            _ => Err(PythonError::type_error("catching classes that do not inherit from BaseException is not allowed")),
        }
    }

    fn import(&mut self, name: &str) -> EvaluationResult<Value> {
        let root = name.split('.').next().unwrap_or(name);
        self.host.import_module(root)
    }

    /// Evaluates an `if` / `while` / conditional / filter test and reports it to the host when it was symbolic
    /// (the original's `__branch__` wrapper).
    fn branch_test(&mut self, test: &Expression, scope: &Scope) -> EvaluationResult<bool> {
        let decisions_before = self.host.pending_decision_count();
        let value = self.evaluate(test, scope)?;
        let taken = self.truth(&value)?;
        if self.host.pending_decision_count() > decisions_before {
            let segment = scope.code.source.get(test.location.start..test.location.end).unwrap_or("");
            let condition = segment.split_whitespace().collect::<Vec<_>>().join(" ");
            self.host.record_branch(test.location.line, condition, taken);
        }
        Ok(taken)
    }

    // -- names ----------------------------------------------------------------------------------------------

    fn lookup_name(&self, name: &str, scope: &Scope) -> EvaluationResult<Value> {
        if let Some(locals) = &scope.locals
            && !scope.global_names.contains(name)
        {
            let is_static_local = scope.local_names.as_ref().is_some_and(|names| names.contains(name));
            if let Some(value) = locals.borrow().get(name) {
                return Ok(value.clone());
            }
            if is_static_local {
                return Err(PythonError::new("UnboundLocalError", format!("cannot access local variable '{name}' where it is not associated with a value")));
            }
            for enclosing in &scope.enclosing {
                if let Some(value) = enclosing.borrow().get(name) {
                    return Ok(value.clone());
                }
            }
        }
        if let Some(value) = scope.globals.borrow().get(name) {
            return Ok(value.clone());
        }
        if let Some(value) = self.builtins.get(name) {
            return Ok(value.clone());
        }
        Err(PythonError::new("NameError", format!("name '{name}' is not defined")))
    }

    fn store_name(&mut self, name: &str, value: Value, scope: &Scope) -> EvaluationResult<()> {
        match &scope.locals {
            Some(locals) if !scope.global_names.contains(name) => {
                locals.borrow_mut().insert(name.to_string(), value);
            }
            _ => {
                scope.globals.borrow_mut().insert(name.to_string(), value);
            }
        }
        Ok(())
    }

    fn delete_name(&mut self, name: &str, scope: &Scope) {
        match &scope.locals {
            Some(locals) if !scope.global_names.contains(name) => {
                locals.borrow_mut().remove(name);
            }
            _ => {
                scope.globals.borrow_mut().remove(name);
            }
        }
    }

    // -- assignment -------------------------------------------------------------------------------------------

    fn assign(&mut self, target: &Expression, value: Value, scope: &Scope) -> EvaluationResult<()> {
        match &target.kind {
            ExpressionKind::Name(name) => self.store_name(name, value, scope),
            ExpressionKind::Attribute { owner, name } => {
                let owner = self.evaluate(owner, scope)?;
                self.set_line(target.location.line);
                self.set_attribute(&owner, name, value)
            }
            ExpressionKind::Subscript { owner, index } => {
                let owner = self.evaluate(owner, scope)?;
                let index = self.evaluate_index(index, scope)?;
                self.set_item(&owner, index, value)
            }
            ExpressionKind::Tuple(targets) | ExpressionKind::List(targets) => {
                let values = self.iterate(&value)?;
                let starred = targets.iter().position(|target| matches!(target.kind, ExpressionKind::Starred(_)));
                match starred {
                    None => {
                        if values.len() != targets.len() {
                            return Err(PythonError::new(
                                "ValueError",
                                if values.len() > targets.len() {
                                    format!("too many values to unpack (expected {})", targets.len())
                                } else {
                                    format!("not enough values to unpack (expected {}, got {})", targets.len(), values.len())
                                },
                            ));
                        }
                        for (target, value) in targets.iter().zip(values) {
                            self.assign(target, value, scope)?;
                        }
                    }
                    Some(star_index) => {
                        let after = targets.len() - star_index - 1;
                        if values.len() < targets.len() - 1 {
                            return Err(PythonError::new("ValueError", format!("not enough values to unpack (expected at least {}, got {})", targets.len() - 1, values.len())));
                        }
                        let rest_end = values.len() - after;
                        for (target, value) in targets[..star_index].iter().zip(values[..star_index].iter()) {
                            self.assign(target, value.clone(), scope)?;
                        }
                        let ExpressionKind::Starred(inner) = &targets[star_index].kind else { unreachable!("position found a starred target") };
                        self.assign(inner, list(values[star_index..rest_end].to_vec()), scope)?;
                        for (target, value) in targets[star_index + 1..].iter().zip(values[rest_end..].iter()) {
                            self.assign(target, value.clone(), scope)?;
                        }
                    }
                }
                Ok(())
            }
            _ => Err(PythonError::new("SyntaxError", "cannot assign to expression")),
        }
    }

    fn augmented_assign(&mut self, target: &Expression, operator: BinaryOperator, value: &Expression, scope: &Scope) -> EvaluationResult<()> {
        match &target.kind {
            ExpressionKind::Name(name) => {
                let current = self.lookup_name(name, scope)?;
                let operand = self.evaluate(value, scope)?;
                self.set_line(target.location.line);
                // `x /= y` and `x %= y` on a name became `x = __divide__(x, y)` / `__modulo__` in the original.
                let result = self.in_place_operation(operator, current, operand, true)?;
                self.store_name(name, result, scope)
            }
            ExpressionKind::Attribute { owner, name } => {
                let owner = self.evaluate(owner, scope)?;
                let current = self.get_attribute(&owner, name)?;
                let operand = self.evaluate(value, scope)?;
                let result = self.in_place_operation(operator, current, operand, false)?;
                self.set_attribute(&owner, name, result)
            }
            ExpressionKind::Subscript { owner, index } => {
                let owner = self.evaluate(owner, scope)?;
                let index = self.evaluate_index(index, scope)?;
                let current = self.get_item(&owner, &index)?;
                let operand = self.evaluate(value, scope)?;
                let result = self.in_place_operation(operator, current, operand, false)?;
                self.set_item(&owner, index, result)
            }
            _ => Err(PythonError::new("SyntaxError", "illegal expression for augmented assignment")),
        }
    }

    /// `current op= operand`: lists extend in place; `python2_meaning` selects the original's rewritten `/` and `%`.
    fn in_place_operation(&mut self, operator: BinaryOperator, current: Value, operand: Value, python2_meaning: bool) -> EvaluationResult<Value> {
        if operator == BinaryOperator::Add
            && let Value::List(elements) = &current
            && !matches!(operand, Value::Symbolic(_))
        {
            let added = self.iterate(&operand)?;
            elements.borrow_mut().extend(added);
            return Ok(current);
        }
        match (operator, python2_meaning) {
            (BinaryOperator::Divide, true) => self.divide(current, operand),
            (BinaryOperator::Modulo, true) => self.modulo(current, operand),
            (BinaryOperator::Divide, false) => self.binary_operation("truediv", current, operand),
            _ => self.binary_operation(operator.symbol(), current, operand),
        }
    }

    fn delete(&mut self, target: &Expression, scope: &Scope) -> EvaluationResult<()> {
        match &target.kind {
            ExpressionKind::Name(name) => {
                self.lookup_name(name, scope)?;
                self.delete_name(name, scope);
                Ok(())
            }
            ExpressionKind::Subscript { owner, index } => {
                let owner = self.evaluate(owner, scope)?;
                let index = self.evaluate_index(index, scope)?;
                self.delete_item(&owner, &index)
            }
            ExpressionKind::Tuple(targets) | ExpressionKind::List(targets) => targets.iter().try_for_each(|target| self.delete(target, scope)),
            _ => Err(PythonError::new("SyntaxError", "cannot delete expression")),
        }
    }

    // -- expressions ----------------------------------------------------------------------------------------

    fn evaluate(&mut self, expression: &Expression, scope: &Scope) -> EvaluationResult<Value> {
        match &expression.kind {
            ExpressionKind::Constant(constant) => Ok(match constant {
                Constant::None | Constant::Ellipsis => Value::None,
                Constant::Bool(flag) => Value::Bool(*flag),
                Constant::Integer(number) => Value::Integer(*number),
                Constant::Float(number) => Value::Float(*number),
                Constant::Text(value) => text(value.as_str()),
            }),
            ExpressionKind::Name(name) => self.lookup_name(name, scope),
            ExpressionKind::Attribute { owner, name } => {
                let owner = self.evaluate(owner, scope)?;
                self.set_line(expression.location.line);
                self.get_attribute(&owner, name)
            }
            ExpressionKind::Subscript { owner, index } => {
                let owner = self.evaluate(owner, scope)?;
                let index = self.evaluate_index(index, scope)?;
                self.set_line(expression.location.line);
                self.get_item(&owner, &index)
            }
            ExpressionKind::Slice { .. } => self.evaluate_index(expression, scope),
            ExpressionKind::Call { function, arguments } => self.evaluate_call(expression, function, arguments, scope),
            ExpressionKind::Binary { operator, left, right } => {
                let left = self.evaluate(left, scope)?;
                let right = self.evaluate(right, scope)?;
                self.set_line(expression.location.line);
                match operator {
                    BinaryOperator::Divide => self.divide(left, right),
                    BinaryOperator::Modulo => self.modulo(left, right),
                    other => self.binary_operation(other.symbol(), left, right),
                }
            }
            ExpressionKind::Unary { operator, operand } => {
                let operand = self.evaluate(operand, scope)?;
                self.set_line(expression.location.line);
                match operator {
                    UnaryOperator::Not => Ok(Value::Bool(!self.truth(&operand)?)),
                    other => self.unary_operation(*other, operand),
                }
            }
            ExpressionKind::Boolean { is_and, values } => {
                let mut result = Value::None;
                for (index, value) in values.iter().enumerate() {
                    result = self.evaluate(value, scope)?;
                    if index + 1 < values.len() {
                        self.set_line(value.location.line);
                        if self.truth(&result)? != *is_and {
                            return Ok(result);
                        }
                    }
                }
                Ok(result)
            }
            ExpressionKind::Compare { left, comparisons } => {
                let mut left_value = self.evaluate(left, scope)?;
                let mut result = Value::Bool(true);
                for (index, (operator, right)) in comparisons.iter().enumerate() {
                    let right_value = self.evaluate(right, scope)?;
                    self.set_line(expression.location.line);
                    result = self.compare(*operator, &left_value, &right_value)?;
                    if index + 1 < comparisons.len() {
                        if !self.truth(&result)? {
                            return Ok(result);
                        }
                        left_value = right_value;
                    }
                }
                Ok(result)
            }
            ExpressionKind::Conditional { test, body, otherwise } => {
                if self.branch_test(test, scope)? {
                    self.evaluate(body, scope)
                } else {
                    self.evaluate(otherwise, scope)
                }
            }
            ExpressionKind::Tuple(elements) => Ok(tuple(self.evaluate_elements(elements, scope)?)),
            ExpressionKind::List(elements) => Ok(list(self.evaluate_elements(elements, scope)?)),
            ExpressionKind::Dictionary(entries) => {
                let mut dictionary = Dictionary::new();
                for (key, value) in entries {
                    match key {
                        Some(key) => {
                            let key = self.evaluate(key, scope)?;
                            let value = self.evaluate(value, scope)?;
                            check_hashable(&key)?;
                            dictionary.insert(key, value);
                        }
                        None => {
                            let mapping = self.evaluate(value, scope)?;
                            let Value::Dictionary(mapping) = mapping else {
                                return Err(PythonError::type_error(format!("'{}' object is not a mapping", super::value::type_name(&mapping))));
                            };
                            for (key, value) in mapping.borrow().entries() {
                                dictionary.insert(key.clone(), value.clone());
                            }
                        }
                    }
                }
                Ok(Value::Dictionary(Rc::new(RefCell::new(dictionary))))
            }
            ExpressionKind::Comprehension { element, clauses } => {
                let mut results = Vec::new();
                let comprehension_scope = Scope {
                    globals: Rc::clone(&scope.globals),
                    locals: Some(Rc::new(RefCell::new(HashMap::new()))),
                    enclosing: scope.locals.iter().cloned().chain(scope.enclosing.iter().cloned()).collect(),
                    local_names: None,
                    global_names: Rc::new(HashSet::new()),
                    code: Rc::clone(&scope.code),
                };
                // The first iterable is evaluated in the enclosing scope, the rest inside the comprehension.
                let first = self.evaluate(&clauses[0].iterable, scope)?;
                self.comprehension(element, clauses, 0, first, &comprehension_scope, &mut results)?;
                Ok(list(results))
            }
            ExpressionKind::Lambda { parameters, body } => self.make_function("<lambda>", parameters, FunctionBody::Expression(Rc::new((**body).clone())), scope),
            ExpressionKind::Starred(_) => Err(PythonError::new("SyntaxError", "can't use starred expression here")),
        }
    }

    fn comprehension(&mut self, element: &Expression, clauses: &[Comprehension], index: usize, iterable: Value, scope: &Scope, results: &mut Vec<Value>) -> EvaluationResult<()> {
        let clause = &clauses[index];
        for item in self.iterate(&iterable)? {
            self.tick()?;
            self.assign(&clause.target, item, scope)?;
            let mut accepted = true;
            for condition in &clause.conditions {
                if !self.branch_test(condition, scope)? {
                    accepted = false;
                    break;
                }
            }
            if !accepted {
                continue;
            }
            if index + 1 < clauses.len() {
                let next = self.evaluate(&clauses[index + 1].iterable, scope)?;
                self.comprehension(element, clauses, index + 1, next, scope, results)?;
            } else {
                results.push(self.evaluate(element, scope)?);
            }
        }
        Ok(())
    }

    fn evaluate_elements(&mut self, elements: &[Expression], scope: &Scope) -> EvaluationResult<Vec<Value>> {
        let mut values = Vec::with_capacity(elements.len());
        for element in elements {
            match &element.kind {
                ExpressionKind::Starred(inner) => {
                    let iterable = self.evaluate(inner, scope)?;
                    values.extend(self.iterate(&iterable)?);
                }
                _ => values.push(self.evaluate(element, scope)?),
            }
        }
        Ok(values)
    }

    /// A subscript: a slice becomes a slice object, anything else is evaluated normally.
    fn evaluate_index(&mut self, index: &Expression, scope: &Scope) -> EvaluationResult<Value> {
        let ExpressionKind::Slice { lower, upper, step } = &index.kind else { return self.evaluate(index, scope) };
        let mut parts = [None; 3];
        for (part, expression) in parts.iter_mut().zip([lower, upper, step]) {
            if let Some(expression) = expression {
                *part = match self.evaluate(expression, scope)? {
                    Value::None => None,
                    Value::Integer(number) => Some(number),
                    Value::Bool(flag) => Some(i64::from(flag)),
                    _ => return Err(PythonError::type_error("slice indices must be integers or None or have an __index__ method")),
                };
            }
        }
        Ok(Value::Slice(Rc::new(parts)))
    }

    fn evaluate_call(&mut self, expression: &Expression, function: &Expression, arguments: &[CallArgument], scope: &Scope) -> EvaluationResult<Value> {
        // `mapping.has_key(key)` -> `key in mapping` (Python 2).
        if let ExpressionKind::Attribute { owner, name } = &function.kind
            && name == "has_key"
            && arguments.iter().filter(|argument| matches!(argument, CallArgument::Positional(_) | CallArgument::Unpacked(_))).count() == 1
            && let Some(CallArgument::Positional(key)) = arguments.iter().find(|argument| matches!(argument, CallArgument::Positional(_)))
        {
            let key = self.evaluate(key, scope)?;
            let mapping = self.evaluate(owner, scope)?;
            self.set_line(expression.location.line);
            return self.compare(super::syntax::CompareOperator::In, &key, &mapping);
        }
        let callee = self.evaluate(function, scope)?;
        let mut positional = Vec::new();
        let mut keywords: Vec<(String, Value)> = Vec::new();
        for argument in arguments {
            match argument {
                CallArgument::Positional(value) => positional.push(self.evaluate(value, scope)?),
                CallArgument::Unpacked(value) => {
                    let iterable = self.evaluate(value, scope)?;
                    positional.extend(self.iterate(&iterable)?);
                }
                CallArgument::Keyword(name, value) => keywords.push((name.clone(), self.evaluate(value, scope)?)),
                CallArgument::UnpackedMapping(value) => {
                    let Value::Dictionary(mapping) = self.evaluate(value, scope)? else { return Err(PythonError::type_error("argument after ** must be a mapping")) };
                    for (key, value) in mapping.borrow().entries() {
                        let Value::Text(key) = key else { return Err(PythonError::type_error("keywords must be strings")) };
                        keywords.push((key.to_string(), value.clone()));
                    }
                }
            }
        }
        self.set_line(expression.location.line);
        self.call(&callee, positional, keywords)
    }

    /// Calls any callable value.
    pub(super) fn call(&mut self, callee: &Value, positional: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        match callee {
            Value::Function(function) => self.call_function(function, positional, keywords),
            Value::Builtin(builtin) => self.call_builtin(*builtin, positional, keywords),
            Value::Method(method) => self.call_method(&method.0, method.1, positional, keywords),
            Value::Symbolic(symbolic) => Ok(Value::Symbolic(symbolic.call(positional, keywords))),
            Value::ExceptionClass(name) => {
                let message = match positional.as_slice() {
                    [] => String::new(),
                    [single] => self.text_of(single),
                    several => super::value::repr(&tuple(several.to_vec())),
                };
                Ok(Value::Exception(Rc::new((name.to_string(), message))))
            }
            other => Err(PythonError::type_error(format!("'{}' object is not callable", super::value::type_name(other)))),
        }
    }

    // -- functions ------------------------------------------------------------------------------------------

    fn make_function(&mut self, name: &str, parameters: &Parameters, body: FunctionBody, scope: &Scope) -> EvaluationResult<Value> {
        let mut defaults = Vec::with_capacity(parameters.defaults.len());
        for default in &parameters.defaults {
            defaults.push(self.evaluate(default, scope)?);
        }
        let (local_names, global_names) = match &body {
            FunctionBody::Statements(statements) => local_names_of(parameters, statements),
            FunctionBody::Expression(_) => (parameter_names(parameters), HashSet::new()),
        };
        Ok(Value::Function(Rc::new(Function {
            name: name.to_string(),
            parameters: parameters.clone(),
            defaults,
            body,
            globals: Rc::clone(&scope.globals),
            enclosing: scope.locals.iter().cloned().chain(scope.enclosing.iter().cloned()).collect(),
            local_names: Rc::new(local_names),
            global_names: Rc::new(global_names),
            code: Rc::clone(&scope.code),
            attributes: RefCell::new(HashMap::new()),
        })))
    }

    fn call_function(&mut self, function: &Rc<Function>, positional: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<Value> {
        if self.frames.len() >= MAXIMUM_CALL_DEPTH {
            return Err(PythonError::new("RecursionError", "maximum recursion depth exceeded"));
        }
        let locals = bind_arguments(function, positional, keywords)?;
        let scope = Scope {
            globals: Rc::clone(&function.globals),
            locals: Some(Rc::new(RefCell::new(locals))),
            enclosing: function.enclosing.clone(),
            local_names: Some(Rc::clone(&function.local_names)),
            global_names: Rc::clone(&function.global_names),
            code: Rc::clone(&function.code),
        };
        let first_line = match &function.body {
            FunctionBody::Statements(statements) => statements.first().map_or(0, |statement| statement.line),
            FunctionBody::Expression(expression) => expression.location.line,
        };
        self.frames.push(Frame { code: Rc::clone(&function.code), line: first_line });
        let result = match &function.body {
            FunctionBody::Statements(statements) => self.execute_block(statements, &scope).map(|flow| match flow {
                Flow::Return(value) => value,
                _ => Value::None,
            }),
            FunctionBody::Expression(expression) => self.evaluate(expression, &scope).map_err(|error| self.locate(error)),
        };
        self.frames.pop();
        result
    }
}

fn parameter_names(parameters: &Parameters) -> HashSet<String> {
    parameters.names.iter().chain(parameters.variadic.iter()).chain(parameters.keywords.iter()).cloned().collect()
}

/// The local and `global` names of a function body (assignments anywhere in it, not inside nested functions).
fn local_names_of(parameters: &Parameters, body: &[Statement]) -> (HashSet<String>, HashSet<String>) {
    let mut assigned = parameter_names(parameters);
    let mut globals = HashSet::new();
    collect_assigned_names(body, &mut assigned, &mut globals);
    for name in &globals {
        assigned.remove(name);
    }
    (assigned, globals)
}

fn collect_assigned_names(statements: &[Statement], assigned: &mut HashSet<String>, declared_global: &mut HashSet<String>) {
    for statement in statements {
        match &statement.kind {
            StatementKind::Assign { targets, .. } => targets.iter().for_each(|target| collect_target_names(target, assigned)),
            StatementKind::AugmentedAssign { target, .. } => collect_target_names(target, assigned),
            StatementKind::For { target, body, otherwise, .. } => {
                collect_target_names(target, assigned);
                collect_assigned_names(body, assigned, declared_global);
                collect_assigned_names(otherwise, assigned, declared_global);
            }
            StatementKind::If { body, otherwise, .. } | StatementKind::While { body, otherwise, .. } => {
                collect_assigned_names(body, assigned, declared_global);
                collect_assigned_names(otherwise, assigned, declared_global);
            }
            StatementKind::FunctionDefinition { name, .. } => {
                assigned.insert(name.clone());
            }
            StatementKind::Import(names) => {
                for imported in names {
                    assigned.insert(imported.alias.clone().unwrap_or_else(|| imported.name.split('.').next().unwrap_or_default().to_string()));
                }
            }
            StatementKind::ImportFrom { names, .. } => {
                for imported in names {
                    assigned.insert(imported.alias.clone().unwrap_or_else(|| imported.name.clone()));
                }
            }
            StatementKind::Try { body, handlers, otherwise, finally } => {
                collect_assigned_names(body, assigned, declared_global);
                for handler in handlers {
                    if let Some(name) = &handler.name {
                        assigned.insert(name.clone());
                    }
                    collect_assigned_names(&handler.body, assigned, declared_global);
                }
                collect_assigned_names(otherwise, assigned, declared_global);
                collect_assigned_names(finally, assigned, declared_global);
            }
            StatementKind::Delete(targets) => targets.iter().for_each(|target| collect_target_names(target, assigned)),
            StatementKind::Global(names) | StatementKind::Nonlocal(names) => declared_global.extend(names.iter().cloned()),
            _ => {}
        }
    }
}

fn collect_target_names(target: &Expression, assigned: &mut HashSet<String>) {
    match &target.kind {
        ExpressionKind::Name(name) => {
            assigned.insert(name.clone());
        }
        ExpressionKind::Tuple(elements) | ExpressionKind::List(elements) => elements.iter().for_each(|element| collect_target_names(element, assigned)),
        ExpressionKind::Starred(inner) => collect_target_names(inner, assigned),
        _ => {}
    }
}

/// Binds call arguments to a function's parameters (CPython's messages for the mistakes).
fn bind_arguments(function: &Function, positional: Vec<Value>, keywords: Vec<(String, Value)>) -> EvaluationResult<HashMap<String, Value>> {
    let parameters = &function.parameters;
    let name = &function.name;
    let mut locals = HashMap::new();
    let count = parameters.names.len();
    let mut extra = Vec::new();
    for (index, value) in positional.into_iter().enumerate() {
        if index < count {
            locals.insert(parameters.names[index].clone(), value);
        } else {
            extra.push(value);
        }
    }
    if !extra.is_empty() && parameters.variadic.is_none() {
        let given = count + extra.len();
        let takes = if parameters.defaults.is_empty() { format!("{count}") } else { format!("from {} to {count}", count - parameters.defaults.len()) };
        let noun = if count == 1 && parameters.defaults.is_empty() { "argument" } else { "arguments" };
        return Err(PythonError::type_error(format!("{name}() takes {takes} positional {noun} but {given} were given")));
    }
    if let Some(variadic) = &parameters.variadic {
        locals.insert(variadic.clone(), tuple(extra));
    }
    let mut extra_keywords = Dictionary::new();
    for (keyword, value) in keywords {
        if parameters.names.contains(&keyword) {
            if locals.contains_key(&keyword) {
                return Err(PythonError::type_error(format!("{name}() got multiple values for argument '{keyword}'")));
            }
            locals.insert(keyword, value);
        } else if parameters.keywords.is_some() {
            extra_keywords.insert(text(keyword.as_str()), value);
        } else {
            return Err(PythonError::type_error(format!("{name}() got an unexpected keyword argument '{keyword}'")));
        }
    }
    if let Some(keywords_name) = &parameters.keywords {
        locals.insert(keywords_name.clone(), Value::Dictionary(Rc::new(RefCell::new(extra_keywords))));
    }
    let first_default = count - parameters.defaults.len();
    let mut missing = Vec::new();
    for (index, parameter) in parameters.names.iter().enumerate() {
        if locals.contains_key(parameter) {
            continue;
        }
        if index >= first_default {
            locals.insert(parameter.clone(), function.defaults[index - first_default].clone());
        } else {
            missing.push(format!("'{parameter}'"));
        }
    }
    if !missing.is_empty() {
        let noun = if missing.len() == 1 { "argument" } else { "arguments" };
        let listed = match missing.len() {
            1 => missing[0].clone(),
            _ => format!("{} and {}", missing[..missing.len() - 1].join(", "), missing[missing.len() - 1]),
        };
        return Err(PythonError::type_error(format!("{name}() missing {} required positional {noun}: {listed}", missing.len())));
    }
    Ok(locals)
}
