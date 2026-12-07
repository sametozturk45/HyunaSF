//! The evaluator: runs the syntax tree. Everything that can end up in a call is async so a script can be suspended
//! anywhere (see `thread.rs`); only recursion points allocate a boxed future.

use std::cell::RefCell;
use std::rc::Rc;

use crate::ast::*;
use crate::error::LuaError;
use crate::parser::parse_chunk;
use crate::thread::{LuaThread, ResumeOutcome};
use crate::value::*;

/// Script calls nested deeper than this fail with "stack overflow" (protects the Rust stack). Hosts that run deep
/// scripts give their interpreter thread a large stack (a call level needs several KB in debug builds).
const DEFAULT_MAX_CALL_DEPTH: usize = 200;
/// Longest `__index` / `__newindex` chain that is followed.
const MAX_METATABLE_CHAIN: usize = 100;

/// A Lua state. Cheap to clone (a handle); not thread safe.
#[derive(Clone)]
pub struct Lua(Rc<State>);

struct State {
    globals: TableRef,
    /// Metatable shared by all strings (its `__index` is the `string` table).
    string_metatable: RefCell<Option<TableRef>>,
    /// Threads that are running right now, innermost last.
    running: RefCell<Vec<Rc<LuaThread>>>,
    /// Call depth when no thread runs (calls made straight from the host).
    host_call_depth: std::cell::Cell<usize>,
    max_call_depth: std::cell::Cell<usize>,
}

/// Local variables and arguments of one running function.
struct Frame {
    slots: Vec<Cell>,
    closure: Rc<Closure>,
    varargs: Vec<Value>,
    environment: TableRef,
}

/// How a block ended.
enum Flow {
    Normal,
    Break,
    Return(Vec<Value>),
}

impl Default for Lua {
    fn default() -> Self {
        Self::new()
    }
}

fn new_cell(value: Value) -> Cell {
    Rc::new(RefCell::new(value))
}

impl Lua {
    /// An empty state: no standard library (see `Lua::open_standard_library`).
    pub fn new() -> Lua {
        Lua(Rc::new(State {
            globals: Rc::new(RefCell::new(Table::default())),
            string_metatable: RefCell::new(None),
            running: RefCell::new(Vec::new()),
            host_call_depth: std::cell::Cell::new(0),
            max_call_depth: std::cell::Cell::new(DEFAULT_MAX_CALL_DEPTH),
        }))
    }

    // --- host interface ------------------------------------------------------------------------------------

    pub fn globals(&self) -> TableRef {
        Rc::clone(&self.0.globals)
    }

    pub fn set_global(&self, name: &str, value: Value) {
        self.0.globals.borrow_mut().set(Value::string(name), value);
    }

    pub fn get_global(&self, name: &str) -> Value {
        self.0.globals.borrow().get_str(name)
    }

    /// Sets how deep script calls may nest before "stack overflow" is raised.
    pub fn set_call_depth_limit(&self, limit: usize) {
        self.0.max_call_depth.set(limit);
    }

    pub fn string_metatable(&self) -> Option<TableRef> {
        self.0.string_metatable.borrow().clone()
    }

    pub fn set_string_metatable(&self, metatable: TableRef) {
        *self.0.string_metatable.borrow_mut() = Some(metatable);
    }

    /// A native function value.
    pub fn native(&self, name: &str, function: impl Fn(&Lua, Vec<Value>) -> Result<NativeReturn, LuaError> + 'static) -> Value {
        Value::Native(Rc::new(NativeFunction { name: name.to_string(), kind: NativeKind::Sync(Box::new(function)) }))
    }

    /// A native function value that returns plain values (the usual case).
    pub fn native_values(&self, name: &str, function: impl Fn(&Lua, Vec<Value>) -> Result<Vec<Value>, LuaError> + 'static) -> Value {
        self.native(name, move |lua, arguments| function(lua, arguments).map(NativeReturn::Values))
    }

    /// A native function that may call back into scripts.
    pub fn native_async(&self, name: &str, function: impl for<'a> Fn(&'a Lua, Vec<Value>) -> BoxFuture<'a, Result<Vec<Value>, LuaError>> + 'static) -> Value {
        Value::Native(Rc::new(NativeFunction { name: name.to_string(), kind: NativeKind::Async(Box::new(function)) }))
    }

    /// Compiles a chunk into a function value (global names are looked up in the globals table).
    pub fn load(&self, source: &[u8], chunk_name: &str) -> Result<Value, LuaError> {
        let proto = parse_chunk(source, chunk_name)?;
        Ok(Value::Function(Rc::new(Closure { proto, upvalues: Vec::new(), environment: RefCell::new(self.globals()) })))
    }

    /// Calls a function from the host. A yield inside is an error; use `spawn` + `resume` for scripts that suspend.
    pub fn call(&self, function: &Value, arguments: Vec<Value>) -> Result<Vec<Value>, LuaError> {
        let thread = self.spawn(function);
        match self.resume(&thread, arguments)? {
            ResumeOutcome::Finished(values) => Ok(values),
            ResumeOutcome::Yielded(_) => Err(LuaError::runtime("attempt to yield across a host call")),
        }
    }

    /// A thread that will run `function` on its first resume.
    pub fn spawn(&self, function: &Value) -> Rc<LuaThread> {
        let lua = self.clone();
        let function = function.clone();
        LuaThread::new(Box::pin(async move {
            let thread = lua.current_thread().expect("a thread runs its own future");
            let arguments = std::mem::take(&mut *thread.transfer.borrow_mut());
            lua.call_value(&function, arguments).await
        }))
    }

    pub(crate) fn current_thread(&self) -> Option<Rc<LuaThread>> {
        self.0.running.borrow().last().cloned()
    }

    pub(crate) fn push_thread(&self, thread: Rc<LuaThread>) {
        self.0.running.borrow_mut().push(thread);
    }

    pub(crate) fn pop_thread(&self) {
        self.0.running.borrow_mut().pop();
    }

    /// Changes the call depth of the running thread (or of the host when no thread runs) by `delta`.
    fn adjust_depth(&self, delta: isize) -> Result<(), LuaError> {
        let thread = self.current_thread();
        let depth = match &thread {
            Some(thread) => &thread.call_depth,
            None => &self.0.host_call_depth,
        };
        if delta > 0 && depth.get() >= self.0.max_call_depth.get() {
            return Err(LuaError::runtime("stack overflow"));
        }
        depth.set(depth.get().saturating_add_signed(delta));
        Ok(())
    }

    fn enter_call(&self) -> Result<(), LuaError> {
        self.adjust_depth(1)
    }

    fn leave_call(&self) {
        let _ = self.adjust_depth(-1);
    }

    // --- calls ---------------------------------------------------------------------------------------------

    /// Calls any callable value.
    pub fn call_value<'a>(&'a self, function: &'a Value, arguments: Vec<Value>) -> BoxFuture<'a, Result<Vec<Value>, LuaError>> {
        Box::pin(async move {
            match function {
                Value::Function(closure) => {
                    self.enter_call()?;
                    let result = self.call_closure(closure, arguments).await;
                    self.leave_call();
                    result
                }
                Value::Native(native) => match &native.kind {
                    NativeKind::Sync(function) => match function(self, arguments)? {
                        NativeReturn::Values(values) => Ok(values),
                        NativeReturn::Yield(values) => self.yield_values(values).await,
                    },
                    NativeKind::Async(function) => function(self, arguments).await,
                },
                other => {
                    if let Some(handler) = self.metamethod(other, "__call") {
                        let mut with_self = vec![other.clone()];
                        with_self.extend(arguments);
                        return self.call_value(&handler, with_self).await;
                    }
                    Err(LuaError::runtime(format!("attempt to call a {} value", other.type_name())))
                }
            }
        })
    }

    async fn call_closure(&self, closure: &Rc<Closure>, mut arguments: Vec<Value>) -> Result<Vec<Value>, LuaError> {
        let proto = &closure.proto;
        let mut slots: Vec<Cell> = (0..proto.slot_count).map(|_| new_cell(Value::Nil)).collect();
        let mut varargs = Vec::new();
        if arguments.len() > proto.parameter_count {
            let extra = arguments.split_off(proto.parameter_count);
            if proto.is_vararg {
                varargs = extra;
            }
        }
        for (slot, value) in slots.iter_mut().zip(arguments) {
            *slot = new_cell(value);
        }
        if proto.is_vararg {
            // Lua 5.0 style `arg` table: the extra arguments plus their count in `n`.
            let mut table = Table::default();
            for value in &varargs {
                table.push(value.clone());
            }
            table.set(Value::string("n"), Value::Number(varargs.len() as f64));
            slots[proto.parameter_count] = new_cell(Value::Table(Rc::new(RefCell::new(table))));
        }
        let environment = closure.environment.borrow().clone();
        let mut frame = Frame { slots, closure: Rc::clone(closure), varargs, environment };
        match self.exec_block(&mut frame, &proto.body).await? {
            Flow::Return(values) => Ok(values),
            Flow::Normal | Flow::Break => Ok(Vec::new()),
        }
    }

    // --- metatables ----------------------------------------------------------------------------------------

    fn metatable_of(&self, value: &Value) -> Option<TableRef> {
        match value {
            Value::Table(table) => table.borrow().metatable.clone(),
            Value::Str(_) => self.0.string_metatable.borrow().clone(),
            _ => None,
        }
    }

    pub(crate) fn metamethod(&self, value: &Value, event: &str) -> Option<Value> {
        let metatable = self.metatable_of(value)?;
        let handler = metatable.borrow().get_str(event);
        (!handler.is_nil()).then_some(handler)
    }

    /// `object[key]` with `__index`.
    pub(crate) async fn index_value(&self, object: &Value, key: &Value) -> Result<Value, LuaError> {
        let mut current = object.clone();
        for _ in 0..MAX_METATABLE_CHAIN {
            let handler = match &current {
                Value::Table(table) => {
                    let raw = table.borrow().get(key);
                    if !raw.is_nil() {
                        return Ok(raw);
                    }
                    match self.metamethod(&current, "__index") {
                        Some(handler) => handler,
                        None => return Ok(Value::Nil),
                    }
                }
                other => match self.metamethod(other, "__index") {
                    Some(handler) => handler,
                    None => return Err(LuaError::runtime(format!("attempt to index a {} value", other.type_name()))),
                },
            };
            if matches!(handler, Value::Function(_) | Value::Native(_)) {
                let results = self.call_value(&handler, vec![current, key.clone()]).await?;
                return Ok(results.into_iter().next().unwrap_or(Value::Nil));
            }
            current = handler;
        }
        Err(LuaError::runtime("loop in gettable"))
    }

    /// `object[key] = value` with `__newindex`.
    pub(crate) async fn set_index(&self, object: &Value, key: Value, value: Value) -> Result<(), LuaError> {
        let mut current = object.clone();
        for _ in 0..MAX_METATABLE_CHAIN {
            let handler = match &current {
                Value::Table(table) => {
                    let has_value = !table.borrow().get(&key).is_nil();
                    let handler = if has_value { None } else { self.metamethod(&current, "__newindex") };
                    match handler {
                        None => {
                            match &key {
                                Value::Nil => return Err(LuaError::runtime("table index is nil")),
                                Value::Number(number) if number.is_nan() => return Err(LuaError::runtime("table index is NaN")),
                                _ => {}
                            }
                            table.borrow_mut().set(key, value);
                            return Ok(());
                        }
                        Some(handler) => handler,
                    }
                }
                other => match self.metamethod(other, "__newindex") {
                    Some(handler) => handler,
                    None => return Err(LuaError::runtime(format!("attempt to index a {} value", other.type_name()))),
                },
            };
            if matches!(handler, Value::Function(_) | Value::Native(_)) {
                self.call_value(&handler, vec![current, key, value]).await?;
                return Ok(());
            }
            current = handler;
        }
        Err(LuaError::runtime("loop in settable"))
    }

    // --- operators -----------------------------------------------------------------------------------------

    async fn binary(&self, op: BinaryOp, left: Value, right: Value) -> Result<Value, LuaError> {
        match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod | BinaryOp::Pow => {
                if let (Some(a), Some(b)) = (left.to_number(), right.to_number()) {
                    return Ok(Value::Number(match op {
                        BinaryOp::Add => a + b,
                        BinaryOp::Sub => a - b,
                        BinaryOp::Mul => a * b,
                        BinaryOp::Div => a / b,
                        BinaryOp::Mod => a - (a / b).floor() * b,
                        _ => a.powf(b),
                    }));
                }
                let event = match op {
                    BinaryOp::Add => "__add",
                    BinaryOp::Sub => "__sub",
                    BinaryOp::Mul => "__mul",
                    BinaryOp::Div => "__div",
                    BinaryOp::Mod => "__mod",
                    _ => "__pow",
                };
                if let Some(result) = self.try_binary_metamethod(event, &left, &right).await? {
                    return Ok(result);
                }
                let culprit = if left.to_number().is_none() { &left } else { &right };
                Err(LuaError::runtime(format!("attempt to perform arithmetic on a {} value", culprit.type_name())))
            }
            BinaryOp::Concat => {
                if let (Some(a), Some(b)) = (left.to_text(), right.to_text()) {
                    let mut joined = Vec::with_capacity(a.len() + b.len());
                    joined.extend_from_slice(&a);
                    joined.extend_from_slice(&b);
                    return Ok(Value::Str(Rc::from(joined)));
                }
                if let Some(result) = self.try_binary_metamethod("__concat", &left, &right).await? {
                    return Ok(result);
                }
                let culprit = if left.to_text().is_none() { &left } else { &right };
                Err(LuaError::runtime(format!("attempt to concatenate a {} value", culprit.type_name())))
            }
            BinaryOp::Equal => Ok(Value::Bool(self.values_equal(&left, &right).await?)),
            BinaryOp::NotEqual => Ok(Value::Bool(!self.values_equal(&left, &right).await?)),
            BinaryOp::Less => Ok(Value::Bool(self.less_than(&left, &right).await?)),
            BinaryOp::Greater => Ok(Value::Bool(self.less_than(&right, &left).await?)),
            BinaryOp::LessEqual => Ok(Value::Bool(self.less_equal(&left, &right).await?)),
            BinaryOp::GreaterEqual => Ok(Value::Bool(self.less_equal(&right, &left).await?)),
        }
    }

    async fn try_binary_metamethod(&self, event: &str, left: &Value, right: &Value) -> Result<Option<Value>, LuaError> {
        let handler = self.metamethod(left, event).or_else(|| self.metamethod(right, event));
        match handler {
            Some(handler) => {
                let results = self.call_value(&handler, vec![left.clone(), right.clone()]).await?;
                Ok(Some(results.into_iter().next().unwrap_or(Value::Nil)))
            }
            None => Ok(None),
        }
    }

    pub(crate) async fn values_equal(&self, left: &Value, right: &Value) -> Result<bool, LuaError> {
        if left.raw_equals(right) {
            return Ok(true);
        }
        if let (Value::Table(_), Value::Table(_)) = (left, right)
            && let Some(result) = self.try_binary_metamethod("__eq", left, right).await? {
                return Ok(result.is_truthy());
            }
        Ok(false)
    }

    pub(crate) async fn less_than(&self, left: &Value, right: &Value) -> Result<bool, LuaError> {
        match (left, right) {
            (Value::Number(a), Value::Number(b)) => Ok(a < b),
            (Value::Str(a), Value::Str(b)) => Ok(a < b),
            _ => match self.try_binary_metamethod("__lt", left, right).await? {
                Some(result) => Ok(result.is_truthy()),
                None => Err(compare_error(left, right)),
            },
        }
    }

    async fn less_equal(&self, left: &Value, right: &Value) -> Result<bool, LuaError> {
        match (left, right) {
            (Value::Number(a), Value::Number(b)) => Ok(a <= b),
            (Value::Str(a), Value::Str(b)) => Ok(a <= b),
            _ => {
                if let Some(result) = self.try_binary_metamethod("__le", left, right).await? {
                    return Ok(result.is_truthy());
                }
                // Lua 5.0/5.1 falls back to `not (right < left)`.
                match self.try_binary_metamethod("__lt", right, left).await? {
                    Some(result) => Ok(!result.is_truthy()),
                    None => Err(compare_error(left, right)),
                }
            }
        }
    }

    // --- expressions ---------------------------------------------------------------------------------------

    fn position(&self, frame: &Frame, line: u32, error: LuaError) -> LuaError {
        // Only plain text errors get the position of the place they happened.
        match error.value() {
            Value::Str(text) if !text.starts_with(frame.closure.proto.chunk_name.as_bytes()) && is_runtime_message(text) => {
                LuaError::runtime(format!("{}:{}: {}", frame.closure.proto.chunk_name, line, String::from_utf8_lossy(text)))
            }
            _ => error,
        }
    }

    /// Evaluates to exactly one value.
    async fn eval(&self, frame: &mut Frame, expr: &Expr) -> Result<Value, LuaError> {
        match expr {
            Expr::Nil => Ok(Value::Nil),
            Expr::True => Ok(Value::Bool(true)),
            Expr::False => Ok(Value::Bool(false)),
            Expr::Number(number) => Ok(Value::Number(*number)),
            Expr::Str(text) => Ok(Value::Str(Rc::clone(text))),
            Expr::Local(slot) => Ok(frame.slots[*slot].borrow().clone()),
            Expr::Upvalue(index) => Ok(frame.closure.upvalues[*index].borrow().clone()),
            Expr::Global(name) => {
                let raw = frame.environment.borrow().get(&Value::Str(Rc::clone(name)));
                if !raw.is_nil() || frame.environment.borrow().metatable.is_none() {
                    return Ok(raw);
                }
                let environment = Value::Table(Rc::clone(&frame.environment));
                self.index_value(&environment, &Value::Str(Rc::clone(name))).await
            }
            _ => self.eval_compound(frame, expr).await,
        }
    }

    fn eval_compound<'a>(&'a self, frame: &'a mut Frame, expr: &'a Expr) -> BoxFuture<'a, Result<Value, LuaError>> {
        Box::pin(async move {
            match expr {
                Expr::Vararg => Ok(frame.varargs.first().cloned().unwrap_or(Value::Nil)),
                Expr::Function(proto) => Ok(self.make_closure(frame, proto)),
                Expr::Index { table, key, line } => {
                    let object = self.eval(frame, table).await?;
                    let key_value = self.eval(frame, key).await?;
                    match self.index_value(&object, &key_value).await {
                        Ok(value) => Ok(value),
                        Err(error) => Err(self.position(frame, *line, add_description(error, table))),
                    }
                }
                Expr::Call { .. } | Expr::MethodCall { .. } | Expr::Paren(_) => Ok(self.eval_multi(frame, expr).await?.into_iter().next().unwrap_or(Value::Nil)),
                Expr::Binary { op, left, right, line } => {
                    let left_value = self.eval(frame, left).await?;
                    let right_value = self.eval(frame, right).await?;
                    match self.binary(*op, left_value, right_value).await {
                        Ok(value) => Ok(value),
                        Err(error) => Err(self.position(frame, *line, error)),
                    }
                }
                Expr::And(left, right) => {
                    let left_value = self.eval(frame, left).await?;
                    if left_value.is_truthy() { self.eval(frame, right).await } else { Ok(left_value) }
                }
                Expr::Or(left, right) => {
                    let left_value = self.eval(frame, left).await?;
                    if left_value.is_truthy() { Ok(left_value) } else { self.eval(frame, right).await }
                }
                Expr::Unary { op, operand, line } => {
                    let value = self.eval(frame, operand).await?;
                    match op {
                        UnaryOp::Not => Ok(Value::Bool(!value.is_truthy())),
                        UnaryOp::Negate => match value.to_number() {
                            Some(number) => Ok(Value::Number(-number)),
                            None => Err(self.position(frame, *line, LuaError::runtime(format!("attempt to perform arithmetic on a {} value", value.type_name())))),
                        },
                        UnaryOp::Length => match &value {
                            Value::Str(text) => Ok(Value::Number(text.len() as f64)),
                            Value::Table(table) => Ok(Value::Number(table.borrow().length() as f64)),
                            other => Err(self.position(frame, *line, LuaError::runtime(format!("attempt to get length of a {} value", other.type_name())))),
                        },
                    }
                }
                Expr::Table(items) => self.build_table(frame, items).await,
                _ => unreachable!("leaf expressions are handled by eval"),
            }
        })
    }

    fn make_closure(&self, frame: &Frame, proto: &Rc<FunctionProto>) -> Value {
        let upvalues = proto
            .upvalues
            .iter()
            .map(|source| match source {
                UpvalueSource::ParentLocal(slot) => Rc::clone(&frame.slots[*slot]),
                UpvalueSource::ParentUpvalue(index) => Rc::clone(&frame.closure.upvalues[*index]),
            })
            .collect();
        Value::Function(Rc::new(Closure { proto: Rc::clone(proto), upvalues, environment: RefCell::new(Rc::clone(&frame.environment)) }))
    }

    async fn build_table(&self, frame: &mut Frame, items: &[TableItem]) -> Result<Value, LuaError> {
        let table = Rc::new(RefCell::new(Table::default()));
        for (position, item) in items.iter().enumerate() {
            match item {
                TableItem::Positional(expr) => {
                    // A call or `...` in the last place spreads all its values.
                    if position + 1 == items.len() && expr.is_multi_value() {
                        for value in self.eval_multi(frame, expr).await? {
                            table.borrow_mut().push(value);
                        }
                    } else {
                        let value = self.eval(frame, expr).await?;
                        table.borrow_mut().push(value);
                    }
                }
                TableItem::Keyed(key, value) => {
                    let key = self.eval(frame, key).await?;
                    let value = self.eval(frame, value).await?;
                    if key.is_nil() {
                        return Err(LuaError::runtime("table index is nil"));
                    }
                    table.borrow_mut().set(key, value);
                }
            }
        }
        Ok(Value::Table(table))
    }

    /// Evaluates to all the values of the expression (calls and `...` produce several).
    fn eval_multi<'a>(&'a self, frame: &'a mut Frame, expr: &'a Expr) -> BoxFuture<'a, Result<Vec<Value>, LuaError>> {
        Box::pin(async move {
            match expr {
                Expr::Vararg => Ok(frame.varargs.clone()),
                Expr::Paren(inner) => Ok(vec![self.eval_multi(frame, inner).await?.into_iter().next().unwrap_or(Value::Nil)]),
                Expr::Call { function, arguments, line } => {
                    let callee = self.eval(frame, function).await?;
                    let arguments = self.eval_list(frame, arguments).await?;
                    self.call_checked(frame, &callee, arguments, *line, function).await
                }
                Expr::MethodCall { object, name, arguments, line } => {
                    let receiver = self.eval(frame, object).await?;
                    let callee = match self.index_value(&receiver, &Value::Str(Rc::clone(name))).await {
                        Ok(callee) => callee,
                        Err(error) => return Err(self.position(frame, *line, add_description(error, object))),
                    };
                    let mut call_arguments = vec![receiver];
                    call_arguments.extend(self.eval_list(frame, arguments).await?);
                    let description = Expr::Global(Rc::clone(name));
                    self.call_checked(frame, &callee, call_arguments, *line, &description).await
                }
                other => Ok(vec![self.eval(frame, other).await?]),
            }
        })
    }

    async fn call_checked(&self, frame: &Frame, callee: &Value, arguments: Vec<Value>, line: u32, description: &Expr) -> Result<Vec<Value>, LuaError> {
        match self.call_value(callee, arguments).await {
            Ok(values) => Ok(values),
            Err(error) => {
                let error = if matches!(callee, Value::Nil | Value::Bool(_) | Value::Number(_) | Value::Str(_) | Value::Table(_)) { add_description(error, description) } else { error };
                Err(self.position(frame, line, error))
            }
        }
    }

    /// An expression list; the last expression may spread several values.
    async fn eval_list(&self, frame: &mut Frame, exprs: &[Expr]) -> Result<Vec<Value>, LuaError> {
        let mut values = Vec::with_capacity(exprs.len());
        for (position, expr) in exprs.iter().enumerate() {
            if position + 1 == exprs.len() && expr.is_multi_value() {
                values.extend(self.eval_multi(frame, expr).await?);
            } else {
                values.push(self.eval(frame, expr).await?);
            }
        }
        Ok(values)
    }

    // --- statements ----------------------------------------------------------------------------------------

    fn exec_block<'a>(&'a self, frame: &'a mut Frame, block: &'a [Statement]) -> BoxFuture<'a, Result<Flow, LuaError>> {
        Box::pin(async move {
            for statement in block {
                match self.exec(frame, statement).await? {
                    Flow::Normal => {}
                    other => return Ok(other),
                }
            }
            Ok(Flow::Normal)
        })
    }

    async fn exec(&self, frame: &mut Frame, statement: &Statement) -> Result<Flow, LuaError> {
        match &statement.kind {
            StatementKind::Local { slots, values } => {
                let mut values = self.eval_list(frame, values).await?;
                values.resize(slots.len(), Value::Nil);
                // Every execution makes new variables, so closures made in a loop keep their own.
                for (slot, value) in slots.iter().zip(values) {
                    frame.slots[*slot] = new_cell(value);
                }
            }
            StatementKind::Assign { targets, values } => {
                let mut values = self.eval_list(frame, values).await?;
                values.resize(targets.len().max(values.len()), Value::Nil);
                for (target, value) in targets.iter().zip(values) {
                    self.assign(frame, target, value, statement.line).await?;
                }
            }
            StatementKind::Call(expr) => {
                self.eval_multi(frame, expr).await?;
            }
            StatementKind::Do(body) => return self.exec_block(frame, body).await,
            StatementKind::While { condition, body } => {
                while self.eval(frame, condition).await?.is_truthy() {
                    match self.exec_block(frame, body).await? {
                        Flow::Break => break,
                        Flow::Return(values) => return Ok(Flow::Return(values)),
                        Flow::Normal => {}
                    }
                }
            }
            StatementKind::Repeat { body, condition } => loop {
                match self.exec_block(frame, body).await? {
                    Flow::Break => break,
                    Flow::Return(values) => return Ok(Flow::Return(values)),
                    Flow::Normal => {}
                }
                if self.eval(frame, condition).await?.is_truthy() {
                    break;
                }
            },
            StatementKind::If { branches, otherwise } => {
                for (condition, body) in branches {
                    if self.eval(frame, condition).await?.is_truthy() {
                        return self.exec_block(frame, body).await;
                    }
                }
                if let Some(body) = otherwise {
                    return self.exec_block(frame, body).await;
                }
            }
            StatementKind::NumericFor { slot, start, limit, step, body } => return self.exec_numeric_for(frame, *slot, start, limit, step.as_ref(), body, statement.line).await,
            StatementKind::GenericFor { slots, values, body } => return self.exec_generic_for(frame, slots, values, body).await,
            StatementKind::LocalFunction { slot, function } => {
                // The variable exists before the closure is made so the function can call itself.
                frame.slots[*slot] = new_cell(Value::Nil);
                let closure = self.make_closure(frame, function);
                *frame.slots[*slot].borrow_mut() = closure;
            }
            StatementKind::Return(values) => return Ok(Flow::Return(self.eval_list(frame, values).await?)),
            StatementKind::Break => return Ok(Flow::Break),
        }
        Ok(Flow::Normal)
    }

    async fn assign(&self, frame: &mut Frame, target: &Expr, value: Value, line: u32) -> Result<(), LuaError> {
        match target {
            Expr::Local(slot) => *frame.slots[*slot].borrow_mut() = value,
            Expr::Upvalue(index) => *frame.closure.upvalues[*index].borrow_mut() = value,
            Expr::Global(name) => {
                let environment = Value::Table(Rc::clone(&frame.environment));
                if let Err(error) = self.set_index(&environment, Value::Str(Rc::clone(name)), value).await {
                    return Err(self.position(frame, line, error));
                }
            }
            Expr::Index { table, key, line } => {
                let object = self.eval(frame, table).await?;
                let key = self.eval(frame, key).await?;
                if let Err(error) = self.set_index(&object, key, value).await {
                    return Err(self.position(frame, *line, add_description(error, table)));
                }
            }
            _ => return Err(LuaError::runtime("cannot assign to this expression")),
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn exec_numeric_for(&self, frame: &mut Frame, slot: usize, start: &Expr, limit: &Expr, step: Option<&Expr>, body: &[Statement], line: u32) -> Result<Flow, LuaError> {
        let start = self.eval(frame, start).await?;
        let limit = self.eval(frame, limit).await?;
        let step = match step {
            Some(expr) => self.eval(frame, expr).await?,
            None => Value::Number(1.0),
        };
        let (Some(mut index), Some(limit), Some(step)) = (start.to_number(), limit.to_number(), step.to_number()) else {
            return Err(self.position(frame, line, LuaError::runtime("'for' initial value, limit and step must be numbers")));
        };
        while (step > 0.0 && index <= limit) || (step <= 0.0 && index >= limit) {
            frame.slots[slot] = new_cell(Value::Number(index));
            match self.exec_block(frame, body).await? {
                Flow::Break => break,
                Flow::Return(values) => return Ok(Flow::Return(values)),
                Flow::Normal => {}
            }
            if step == 0.0 {
                break;
            }
            index += step;
        }
        Ok(Flow::Normal)
    }

    async fn exec_generic_for(&self, frame: &mut Frame, slots: &[usize], values: &[Expr], body: &[Statement]) -> Result<Flow, LuaError> {
        let mut setup = self.eval_list(frame, values).await?;
        setup.resize(3, Value::Nil);
        let (iterator, state, mut control) = (setup[0].clone(), setup[1].clone(), setup[2].clone());
        loop {
            let mut results = self.call_value(&iterator, vec![state.clone(), control.clone()]).await?;
            results.resize(slots.len().max(1), Value::Nil);
            if results[0].is_nil() {
                break;
            }
            control = results[0].clone();
            for (slot, value) in slots.iter().zip(results) {
                frame.slots[*slot] = new_cell(value);
            }
            match self.exec_block(frame, body).await? {
                Flow::Break => break,
                Flow::Return(values) => return Ok(Flow::Return(values)),
                Flow::Normal => {}
            }
        }
        Ok(Flow::Normal)
    }
}

/// Messages made by the interpreter itself get a position; messages scripts raise with `error` stay as they are.
fn is_runtime_message(text: &[u8]) -> bool {
    text.starts_with(b"attempt to") || text.starts_with(b"table index is") || text.starts_with(b"'for'") || text.starts_with(b"loop in")
}

fn compare_error(left: &Value, right: &Value) -> LuaError {
    if left.type_name() == right.type_name() {
        LuaError::runtime(format!("attempt to compare two {} values", left.type_name()))
    } else {
        LuaError::runtime(format!("attempt to compare {} with {}", left.type_name(), right.type_name()))
    }
}

/// Adds what the failing expression was (`global 'x'`, `field 'y'`) to an "attempt to index/call" message.
fn add_description(error: LuaError, expr: &Expr) -> LuaError {
    let Value::Str(text) = error.value() else { return error };
    let message = String::from_utf8_lossy(text);
    if !(message.starts_with("attempt to index") || message.starts_with("attempt to call")) || message.contains('(') {
        return error;
    }
    let description = match expr {
        Expr::Global(name) => format!(" (global '{}')", String::from_utf8_lossy(name)),
        Expr::Index { key, .. } => match key.as_ref() {
            Expr::Str(name) => format!(" (field '{}')", String::from_utf8_lossy(name)),
            _ => return error,
        },
        _ => return error,
    };
    LuaError::runtime(format!("{message}{description}"))
}
