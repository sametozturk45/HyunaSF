//! Lua values and tables.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::ast::FunctionProto;
use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::thread::LuaThread;

/// A variable that closures can share.
pub type Cell = Rc<RefCell<Value>>;
pub type TableRef = Rc<RefCell<Table>>;
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// What a native function hands back.
pub enum NativeReturn {
    Values(Vec<Value>),
    /// The running thread is suspended with these values; what the resumer passes in becomes the result of the call.
    Yield(Vec<Value>),
}

pub type SyncNative = dyn Fn(&Lua, Vec<Value>) -> Result<NativeReturn, LuaError>;
pub type AsyncNative = dyn for<'a> Fn(&'a Lua, Vec<Value>) -> BoxFuture<'a, Result<Vec<Value>, LuaError>>;

/// A function written in Rust. Natives that call back into scripts (`pcall`, `table.sort`) are async.
pub enum NativeKind {
    Sync(Box<SyncNative>),
    Async(Box<AsyncNative>),
}

pub struct NativeFunction {
    pub name: String,
    pub kind: NativeKind,
}

/// A script function together with the variables it captured.
pub struct Closure {
    pub proto: Rc<FunctionProto>,
    pub upvalues: Vec<Cell>,
    /// The table global names are looked up in (changeable with `setfenv`).
    pub environment: RefCell<TableRef>,
}

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Number(f64),
    Str(Rc<[u8]>),
    Table(TableRef),
    Function(Rc<Closure>),
    Native(Rc<NativeFunction>),
    Thread(Rc<LuaThread>),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Nil => write!(formatter, "nil"),
            Value::Bool(value) => write!(formatter, "{value}"),
            Value::Number(value) => write!(formatter, "{value}"),
            Value::Str(text) => write!(formatter, "{:?}", String::from_utf8_lossy(text)),
            other => write!(formatter, "{}: {:p}", other.type_name(), other.identity() as *const u8),
        }
    }
}

impl Value {
    pub fn string(text: impl AsRef<[u8]>) -> Value {
        Value::Str(Rc::from(text.as_ref()))
    }

    pub fn new_table() -> Value {
        Value::Table(Rc::new(RefCell::new(Table::default())))
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::Str(_) => "string",
            Value::Table(_) => "table",
            Value::Function(_) | Value::Native(_) => "function",
            Value::Thread(_) => "thread",
        }
    }

    /// Everything except `nil` and `false` counts as true.
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }

    /// Address that identifies reference values (tables, functions, threads).
    fn identity(&self) -> usize {
        match self {
            Value::Table(table) => Rc::as_ptr(table) as *const u8 as usize,
            Value::Function(function) => Rc::as_ptr(function) as *const u8 as usize,
            Value::Native(native) => Rc::as_ptr(native) as *const u8 as usize,
            Value::Thread(thread) => Rc::as_ptr(thread) as *const u8 as usize,
            _ => 0,
        }
    }

    /// Raw equality (no `__eq`).
    pub fn raw_equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(left), Value::Bool(right)) => left == right,
            (Value::Number(left), Value::Number(right)) => left == right,
            (Value::Str(left), Value::Str(right)) => left == right,
            (Value::Table(_), Value::Table(_)) | (Value::Function(_), Value::Function(_)) | (Value::Native(_), Value::Native(_)) | (Value::Thread(_), Value::Thread(_)) => self.identity() == other.identity(),
            _ => false,
        }
    }

    /// Number or numeric string (Lua coerces strings in arithmetic).
    pub fn to_number(&self) -> Option<f64> {
        match self {
            Value::Number(number) => Some(*number),
            Value::Str(text) => parse_number(text),
            _ => None,
        }
    }

    /// The text of a string or number (what `..` and `string.*` accept).
    pub fn to_text(&self) -> Option<Rc<[u8]>> {
        match self {
            Value::Str(text) => Some(Rc::clone(text)),
            Value::Number(number) => Some(Rc::from(format_number(*number).as_bytes())),
            _ => None,
        }
    }
}

/// Parses a number like `tonumber` does: surrounding blanks, decimal or hexadecimal.
pub fn parse_number(text: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(text).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).ok().map(|value| value as f64);
    }
    // Rust accepts `inf` / `nan` / `infinity`, Lua does not.
    if text.chars().any(|character| character.is_ascii_alphabetic() && !matches!(character, 'e' | 'E')) {
        return None;
    }
    text.parse::<f64>().ok()
}

/// `%.14g`, how Lua 5.0 turns numbers into text.
pub fn format_number(number: f64) -> String {
    if number.is_nan() {
        return if number.is_sign_negative() { "-nan".into() } else { "nan".into() };
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if number == number.trunc() && number.abs() < 1e15 {
        return format!("{}", number as i64);
    }
    crate::format::format_general(number, 14, false)
}

/// Keys of the hash part. Numbers are compared by their bits; reference types by address.
#[derive(Clone, PartialEq, Eq, Hash)]
enum HashKey {
    Bool(bool),
    Number(u64),
    Str(Rc<[u8]>),
    Reference(usize),
}

impl HashKey {
    fn of(value: &Value) -> Option<HashKey> {
        Some(match value {
            Value::Nil => return None,
            Value::Bool(value) => HashKey::Bool(*value),
            // -0 and 0 are the same key.
            Value::Number(number) => HashKey::Number(if *number == 0.0 { 0 } else { number.to_bits() }),
            Value::Str(text) => HashKey::Str(Rc::clone(text)),
            other => HashKey::Reference(other.identity()),
        })
    }
}

/// `Table::next` was given a key that is not in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidKey;

/// A Lua table: an array part for the keys `1..n`, a hash part that remembers insertion order (so `next` is stable
/// while fields are cleared during a traversal) and an optional metatable.
#[derive(Default)]
pub struct Table {
    array: Vec<Value>,
    entries: Vec<(Value, Value)>,
    index: HashMap<HashKey, usize>,
    pub metatable: Option<TableRef>,
}

/// If the key is a whole number `>= 1`, its array position.
fn array_position(key: &Value) -> Option<usize> {
    match key {
        Value::Number(number) if *number >= 1.0 && *number == number.trunc() && *number < 1e9 => Some(*number as usize),
        _ => None,
    }
}

impl Table {
    pub fn get(&self, key: &Value) -> Value {
        if let Some(position) = array_position(key)
            && position <= self.array.len() {
                return self.array[position - 1].clone();
            }
        match HashKey::of(key).and_then(|hash_key| self.index.get(&hash_key)) {
            Some(&entry) => self.entries[entry].1.clone(),
            None => Value::Nil,
        }
    }

    pub fn get_str(&self, key: &str) -> Value {
        self.get(&Value::string(key))
    }

    /// Stores a value (`nil` removes the field). The key must not be `nil` or NaN; the caller checks that.
    pub fn set(&mut self, key: Value, value: Value) {
        if let Some(position) = array_position(&key) {
            if position <= self.array.len() {
                self.array[position - 1] = value;
                // Trailing nils leave the array part so `#` stays a border.
                while self.array.last().is_some_and(Value::is_nil) {
                    self.array.pop();
                }
                return;
            }
            if position == self.array.len() + 1 {
                if value.is_nil() {
                    self.remove_from_hash(&key);
                    return;
                }
                self.remove_from_hash(&key);
                self.array.push(value);
                self.migrate_from_hash();
                return;
            }
        }
        let Some(hash_key) = HashKey::of(&key) else { return };
        match self.index.get(&hash_key) {
            Some(&entry) => self.entries[entry].1 = value,
            None => {
                if value.is_nil() {
                    return;
                }
                // Make room by dropping cleared fields before the vector grows.
                if self.entries.len() >= 8 && self.entries.iter().filter(|(_, stored)| stored.is_nil()).count() * 2 > self.entries.len() {
                    self.compact();
                }
                self.index.insert(hash_key, self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    fn remove_from_hash(&mut self, key: &Value) {
        if let Some(hash_key) = HashKey::of(key)
            && let Some(&entry) = self.index.get(&hash_key) {
                self.entries[entry].1 = Value::Nil;
            }
    }

    /// After the array part grew, keys that were waiting in the hash part may belong to it now.
    fn migrate_from_hash(&mut self) {
        loop {
            let next_key = Value::Number((self.array.len() + 1) as f64);
            let Some(hash_key) = HashKey::of(&next_key) else { return };
            let Some(&entry) = self.index.get(&hash_key) else { return };
            let value = std::mem::take(&mut self.entries[entry].1);
            if value.is_nil() {
                return;
            }
            self.array.push(value);
        }
    }

    fn compact(&mut self) {
        self.entries.retain(|(_, value)| !value.is_nil());
        self.index.clear();
        for (position, (key, _)) in self.entries.iter().enumerate() {
            if let Some(hash_key) = HashKey::of(key) {
                self.index.insert(hash_key, position);
            }
        }
    }

    /// The length of the array part (`#t`, `table.getn`).
    pub fn length(&self) -> usize {
        self.array.len()
    }

    /// Appends at `length() + 1`.
    pub fn push(&mut self, value: Value) {
        self.set(Value::Number((self.array.len() + 1) as f64), value);
    }

    /// `next`: the pair after `key` (`nil` starts), or `None` at the end. `Err` when the key is not in the table.
    pub fn next(&self, key: &Value) -> Result<Option<(Value, Value)>, InvalidKey> {
        let mut array_index = 0;
        let mut entry_index = 0;
        if !key.is_nil() {
            match array_position(key) {
                Some(position) if position <= self.array.len() => array_index = position,
                // The array part shrank while it was traversed (the last fields were cleared): go on with the hash part.
                Some(_) if HashKey::of(key).is_some_and(|hash_key| !self.index.contains_key(&hash_key)) => {}
                _ => {
                    let hash_key = HashKey::of(key).ok_or(InvalidKey)?;
                    let &entry = self.index.get(&hash_key).ok_or(InvalidKey)?;
                    array_index = self.array.len();
                    entry_index = entry + 1;
                }
            }
        }
        while array_index < self.array.len() {
            if !self.array[array_index].is_nil() {
                return Ok(Some((Value::Number((array_index + 1) as f64), self.array[array_index].clone())));
            }
            array_index += 1;
        }
        while entry_index < self.entries.len() {
            let (stored_key, stored_value) = &self.entries[entry_index];
            if !stored_value.is_nil() {
                return Ok(Some((stored_key.clone(), stored_value.clone())));
            }
            entry_index += 1;
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/lua/value.rs"]
mod tests;
