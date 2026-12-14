//! Operations on values: truth, comparison, arithmetic, `str()`, iteration, attributes and items.
//!
//! A symbolic operand makes the result symbolic, the way the original's `Expression` special methods did:
//! `x <op> symbolic` (any binary operator, forward or reflected) builds an operation, a comparison with a symbolic
//! right-hand side is reflected (`1 < s` -> `s > 1`), and asking for the truth of a symbolic value hands it to the
//! host, which decides it from known flag values or assumes it is true.

use std::rc::Rc;

use super::super::arithmetic::{concrete_binary, concrete_compare, python2_divide};
use super::super::symbolic::{COMPARISON_PRECEDENCE, Symbolic, UNARY_PRECEDENCE, binary_precedence, contains_symbolic, is_known_float, is_known_integer, render_operand};
use super::super::syntax::{CompareOperator, UnaryOperator};
use super::super::value::{Value, check_hashable, is_same_object, list, plain_str, text, tuple, type_name};
use super::super::PythonError;
use super::{EvaluationResult, Interpreter};

impl Interpreter<'_> {
    /// `bool(value)`.
    pub(super) fn truth(&mut self, value: &Value) -> EvaluationResult<bool> {
        Ok(match value {
            Value::None => false,
            Value::Bool(flag) => *flag,
            Value::Integer(number) => *number != 0,
            Value::Float(number) => *number != 0.0,
            Value::Text(value) => !value.is_empty(),
            Value::Tuple(elements) => !elements.is_empty(),
            Value::List(elements) => !elements.borrow().is_empty(),
            Value::Dictionary(dictionary) => !dictionary.borrow().is_empty(),
            Value::Symbolic(symbolic) => {
                let line = self.current_line();
                self.host.decide(symbolic, line)
            }
            _ => true,
        })
    }

    /// `str(value)`: a symbolic value becomes `${text}` with a warning (`Expression.__str__`).
    pub(super) fn text_of(&mut self, value: &Value) -> String {
        match value {
            Value::Symbolic(symbolic) => {
                let line = self.current_line();
                self.host.warn(format!("sembolik değer metne çevrildi: {}", symbolic.text), line);
                format!("${{{}}}", symbolic.text)
            }
            other => plain_str(other),
        }
    }

    /// `left <operator> right` for the binary operators except the Python 2 `/` and `%` (see [`Self::divide`],
    /// [`Self::modulo`]). `"truediv"` is Python 3's `/` (augmented assignment to an attribute or item).
    pub(super) fn binary_operation(&mut self, operator: &str, left: Value, right: Value) -> EvaluationResult<Value> {
        let symbol = if operator == "truediv" { "/" } else { operator };
        if matches!(left, Value::Symbolic(_)) || matches!(right, Value::Symbolic(_)) {
            return Ok(Value::Symbolic(Symbolic::operation(static_operator(symbol), binary_precedence(symbol), vec![left, right])));
        }
        if operator == "truediv" {
            return match (&left, &right) {
                (Value::Integer(_) | Value::Bool(_), Value::Integer(_) | Value::Bool(_)) => concrete_binary("/", &Value::Float(number(&left)), &right),
                _ => concrete_binary("/", &left, &right),
            };
        }
        concrete_binary(symbol, &left, &right)
    }

    /// Python 2 `/` (`divide_helper`): symbolic `//` when both sides are integers, `/` when one is a float; an
    /// unknown kind keeps `/` and warns, because the original floors only when both sides are integers.
    pub(super) fn divide(&mut self, left: Value, right: Value) -> EvaluationResult<Value> {
        if !matches!(left, Value::Symbolic(_)) && !matches!(right, Value::Symbolic(_)) {
            return python2_divide(&left, &right);
        }
        let symbol = if is_known_integer(&left) && is_known_integer(&right) {
            "//"
        } else {
            if !(is_known_float(&left) || is_known_float(&right)) {
                let line = self.current_line();
                self.host.warn(
                    format!("bölmenin türü belirsiz (iki taraf da tamsayıysa aşağı yuvarlanır): {} / {}", render_operand(&left), render_operand(&right)),
                    line,
                );
            }
            "/"
        };
        Ok(Value::Symbolic(Symbolic::operation(symbol, binary_precedence("/"), vec![left, right])))
    }

    /// `%` (`modulo_helper`): symbolic when the left side is symbolic or the right side holds a symbolic value
    /// (so `"%s" % symbol` is not turned into text); otherwise string formatting or the arithmetic remainder.
    pub(super) fn modulo(&mut self, left: Value, right: Value) -> EvaluationResult<Value> {
        if matches!(left, Value::Symbolic(_)) || contains_symbolic(&right) {
            return Ok(Value::Symbolic(Symbolic::operation("%", binary_precedence("%"), vec![left, right])));
        }
        if let Value::Text(format) = &left {
            return self.percent_format(format, &right).map(text);
        }
        concrete_binary("%", &left, &right)
    }

    pub(super) fn unary_operation(&mut self, operator: UnaryOperator, operand: Value) -> EvaluationResult<Value> {
        match (operator, &operand) {
            (UnaryOperator::Negative, Value::Symbolic(_)) => Ok(Value::Symbolic(Symbolic::operation("-", UNARY_PRECEDENCE, vec![operand]))),
            (UnaryOperator::Positive, Value::Symbolic(_)) => Ok(operand),
            (UnaryOperator::Negative, Value::Integer(number)) => number.checked_neg().map(Value::Integer).ok_or_else(|| PythonError::new("OverflowError", "tamsayı 64 bite sığmıyor")),
            (UnaryOperator::Negative, Value::Bool(flag)) => Ok(Value::Integer(-i64::from(*flag))),
            (UnaryOperator::Negative, Value::Float(number)) => Ok(Value::Float(-number)),
            (UnaryOperator::Positive, Value::Integer(_) | Value::Float(_)) => Ok(operand),
            (UnaryOperator::Positive, Value::Bool(flag)) => Ok(Value::Integer(i64::from(*flag))),
            (UnaryOperator::Invert, Value::Integer(number)) => Ok(Value::Integer(!number)),
            (UnaryOperator::Invert, Value::Bool(flag)) => Ok(Value::Integer(!i64::from(*flag))),
            _ => {
                let symbol = match operator {
                    UnaryOperator::Negative => "-",
                    UnaryOperator::Positive => "+",
                    _ => "~",
                };
                Err(PythonError::type_error(format!("bad operand type for unary {symbol}: '{}'", type_name(&operand))))
            }
        }
    }

    /// `left <operator> right` for the comparison operators.
    pub(super) fn compare(&mut self, operator: CompareOperator, left: &Value, right: &Value) -> EvaluationResult<Value> {
        let symbol = match operator {
            CompareOperator::Equal => "==",
            CompareOperator::NotEqual => "!=",
            CompareOperator::Less => "<",
            CompareOperator::LessOrEqual => "<=",
            CompareOperator::Greater => ">",
            CompareOperator::GreaterOrEqual => ">=",
            CompareOperator::Is => return Ok(Value::Bool(is_same_object(left, right))),
            CompareOperator::IsNot => return Ok(Value::Bool(!is_same_object(left, right))),
            CompareOperator::In => return self.contains(right, left).map(Value::Bool),
            CompareOperator::NotIn => return self.contains(right, left).map(|found| Value::Bool(!found)),
        };
        if matches!(left, Value::Symbolic(_)) {
            return Ok(Value::Symbolic(Symbolic::operation(symbol, COMPARISON_PRECEDENCE, vec![left.clone(), right.clone()])));
        }
        if matches!(right, Value::Symbolic(_)) {
            // The left side returns NotImplemented; Python asks the right side for the reflected comparison.
            let reflected = match symbol {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                same => same,
            };
            return Ok(Value::Symbolic(Symbolic::operation(reflected, COMPARISON_PRECEDENCE, vec![right.clone(), left.clone()])));
        }
        match symbol {
            "==" => self.equal(left, right).map(Value::Bool),
            "!=" => self.equal(left, right).map(|equal| Value::Bool(!equal)),
            _ => {
                if contains_symbolic(left) || contains_symbolic(right) {
                    // Sequences holding symbolic values: compare up to the first difference like CPython.
                    if let (Some(left_elements), Some(right_elements)) = (sequence_elements(left), sequence_elements(right)) {
                        for (left_element, right_element) in left_elements.iter().zip(right_elements.iter()) {
                            if !self.equal(left_element, right_element)? {
                                return self.compare(operator, left_element, right_element);
                            }
                        }
                        return concrete_compare(symbol, &Value::Integer(left_elements.len() as i64), &Value::Integer(right_elements.len() as i64)).map(Value::Bool);
                    }
                }
                concrete_compare(symbol, left, right).map(Value::Bool)
            }
        }
    }

    /// `PyObject_RichCompareBool(left, right, Py_EQ)`: identity first, then `==` and its truth.
    pub(super) fn equal(&mut self, left: &Value, right: &Value) -> EvaluationResult<bool> {
        if is_same_object(left, right) {
            return Ok(true);
        }
        if matches!(left, Value::Symbolic(_)) || matches!(right, Value::Symbolic(_)) {
            let comparison = self.compare(CompareOperator::Equal, left, right)?;
            return self.truth(&comparison);
        }
        match (left, right) {
            (Value::Tuple(_), Value::Tuple(_)) | (Value::List(_), Value::List(_)) => {
                let (left, right) = (sequence_elements(left).expect("sequence"), sequence_elements(right).expect("sequence"));
                if left.len() != right.len() {
                    return Ok(false);
                }
                for (left, right) in left.iter().zip(right.iter()) {
                    if !self.equal(left, right)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            (Value::Dictionary(left), Value::Dictionary(right)) => {
                let (left, right) = (left.borrow().clone(), right.borrow().clone());
                if left.len() != right.len() {
                    return Ok(false);
                }
                for (key, value) in left.entries() {
                    let Some(other) = right.get(key) else { return Ok(false) };
                    if !self.equal(value, other)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Ok(concrete_compare("==", left, right).unwrap_or(false)),
        }
    }

    /// `item in container`.
    pub(super) fn contains(&mut self, container: &Value, item: &Value) -> EvaluationResult<bool> {
        match container {
            Value::Text(haystack) => match item {
                Value::Text(needle) => Ok(haystack.contains(&**needle)),
                other => Err(PythonError::type_error(format!("'in <string>' requires string as left operand, not {}", type_name(other)))),
            },
            Value::Dictionary(dictionary) => {
                check_hashable(item)?;
                Ok(dictionary.borrow().contains(item))
            }
            Value::Tuple(_) | Value::List(_) => {
                for element in sequence_elements(container).expect("sequence") {
                    if self.equal(&element, item)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            other => {
                for element in self.iterate(other)? {
                    if self.equal(&element, item)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    /// The elements of an iterable (materialised).
    pub(super) fn iterate(&mut self, value: &Value) -> EvaluationResult<Vec<Value>> {
        match value {
            Value::Tuple(elements) => Ok(elements.to_vec()),
            Value::List(elements) => Ok(elements.borrow().clone()),
            Value::Text(value) => Ok(value.chars().map(|character| text(character.to_string())).collect()),
            Value::Dictionary(dictionary) => Ok(dictionary.borrow().entries().iter().map(|(key, _)| key.clone()).collect()),
            Value::Symbolic(symbolic) => Err(PythonError::type_error(format!("sembolik değer üzerinde dolaşılamaz: {}", symbolic.text))),
            other => Err(PythonError::type_error(format!("'{}' object is not iterable", type_name(other)))),
        }
    }

    /// `owner.name`.
    pub(super) fn get_attribute(&mut self, owner: &Value, name: &str) -> EvaluationResult<Value> {
        match owner {
            Value::Symbolic(symbolic) => {
                if name.len() > 4 && name.starts_with("__") && name.ends_with("__") {
                    return Err(PythonError::attribute_error(name));
                }
                Ok(Value::Symbolic(symbolic.attribute(name)))
            }
            Value::Module(module) => module.get_attribute(name, self.current_line()),
            Value::Function(function) => {
                if name == "__name__" {
                    return Ok(text(function.name.as_str()));
                }
                function.attributes.borrow().get(name).cloned().ok_or_else(|| PythonError::attribute_error(format!("'function' object has no attribute '{name}'")))
            }
            Value::Exception(exception) if name == "args" => Ok(tuple(vec![text(exception.1.as_str())])),
            other => match Self::method_name(other, name) {
                Some(method) => Ok(Value::Method(Rc::new((other.clone(), method)))),
                None => Err(PythonError::attribute_error(format!("'{}' object has no attribute '{name}'", type_name(other)))),
            },
        }
    }

    /// `owner.name = value`.
    pub(super) fn set_attribute(&mut self, owner: &Value, name: &str, value: Value) -> EvaluationResult<()> {
        match owner {
            Value::Module(module) => module.set_attribute(name, value, self.current_line()),
            Value::Function(function) => {
                function.attributes.borrow_mut().insert(name.to_string(), value);
                Ok(())
            }
            other => Err(PythonError::attribute_error(format!("'{}' object has no attribute '{name}' and no __dict__ for setting new attributes", type_name(other)))),
        }
    }

    /// `owner[key]`.
    pub(super) fn get_item(&mut self, owner: &Value, key: &Value) -> EvaluationResult<Value> {
        match owner {
            Value::Symbolic(symbolic) => Ok(Value::Symbolic(symbolic.index(key.clone()))),
            Value::Dictionary(dictionary) => {
                check_hashable(key)?;
                dictionary.borrow().get(key).cloned().ok_or_else(|| PythonError::key_error(key))
            }
            Value::List(_) | Value::Tuple(_) | Value::Text(_) => {
                let elements = match owner {
                    Value::Text(value) => value.chars().map(|character| text(character.to_string())).collect(),
                    other => sequence_elements(other).expect("sequence"),
                };
                if let Value::Slice(parts) = key {
                    let selected: Vec<Value> = slice_indices(elements.len(), parts)?.into_iter().map(|index| elements[index].clone()).collect();
                    return Ok(match owner {
                        Value::List(_) => list(selected),
                        Value::Tuple(_) => tuple(selected),
                        _ => text(selected.iter().map(plain_str).collect::<String>()),
                    });
                }
                let index = sequence_index(owner, key, elements.len())?;
                Ok(elements[index].clone())
            }
            other => Err(PythonError::type_error(format!("'{}' object is not subscriptable", type_name(other)))),
        }
    }

    /// `owner[key] = value`.
    pub(super) fn set_item(&mut self, owner: &Value, key: Value, value: Value) -> EvaluationResult<()> {
        match owner {
            Value::Dictionary(dictionary) => {
                check_hashable(&key)?;
                dictionary.borrow_mut().insert(key, value);
                Ok(())
            }
            Value::List(elements) => {
                if let Value::Slice(parts) = &key {
                    if parts[2].is_some_and(|step| step != 1) {
                        return Err(PythonError::new("NotImplementedError", "adımlı dilime atama desteklenmiyor"));
                    }
                    let replacement = self.iterate(&value)?;
                    let mut elements = elements.borrow_mut();
                    let length = elements.len();
                    let start = parts[0].map_or(0, |start| clamp_index(start, length));
                    let stop = parts[1].map_or(length, |stop| clamp_index(stop, length)).max(start);
                    elements.splice(start..stop, replacement);
                    return Ok(());
                }
                let length = elements.borrow().len();
                let index = sequence_index(owner, &key, length)?;
                elements.borrow_mut()[index] = value;
                Ok(())
            }
            other => Err(PythonError::type_error(format!("'{}' object does not support item assignment", type_name(other)))),
        }
    }

    /// `del owner[key]`.
    pub(super) fn delete_item(&mut self, owner: &Value, key: &Value) -> EvaluationResult<()> {
        match owner {
            Value::Dictionary(dictionary) => {
                check_hashable(key)?;
                dictionary.borrow_mut().remove(key).map(|_| ()).ok_or_else(|| PythonError::key_error(key))
            }
            Value::List(elements) => {
                let length = elements.borrow().len();
                let index = sequence_index(owner, key, length)?;
                elements.borrow_mut().remove(index);
                Ok(())
            }
            other => Err(PythonError::type_error(format!("'{}' object doesn't support item deletion", type_name(other)))),
        }
    }
}

/// The operator symbols as `'static` strings (symbolic operations keep them).
fn static_operator(symbol: &str) -> &'static str {
    match symbol {
        "+" => "+",
        "-" => "-",
        "*" => "*",
        "/" => "/",
        "//" => "//",
        "%" => "%",
        "**" => "**",
        "<<" => "<<",
        ">>" => ">>",
        "&" => "&",
        "^" => "^",
        _ => "|",
    }
}

fn number(value: &Value) -> f64 {
    match value {
        Value::Integer(number) => *number as f64,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Float(number) => *number,
        _ => 0.0,
    }
}

/// Elements of a tuple or list (a copy), `None` for other values.
pub(super) fn sequence_elements(value: &Value) -> Option<Vec<Value>> {
    match value {
        Value::Tuple(elements) => Some(elements.to_vec()),
        Value::List(elements) => Some(elements.borrow().clone()),
        _ => None,
    }
}

/// A sequence index (negative counts from the end), or `IndexError` / `TypeError` like CPython.
fn sequence_index(owner: &Value, key: &Value, length: usize) -> EvaluationResult<usize> {
    let index = match key {
        Value::Integer(number) => *number,
        Value::Bool(flag) => i64::from(*flag),
        other => {
            let owner_name = type_name(owner);
            let what = if owner_name == "str" { "string" } else { owner_name };
            return Err(PythonError::type_error(format!("{what} indices must be integers or slices, not {}", type_name(other))));
        }
    };
    let resolved = if index < 0 { index + length as i64 } else { index };
    if resolved < 0 || resolved >= length as i64 {
        let owner_name = match type_name(owner) {
            "str" => "string",
            other => other,
        };
        return Err(PythonError::new("IndexError", format!("{owner_name} index out of range")));
    }
    Ok(resolved as usize)
}

fn clamp_index(index: i64, length: usize) -> usize {
    let length = length as i64;
    (if index < 0 { (index + length).max(0) } else { index.min(length) }) as usize
}

/// The indices a slice selects (`slice.indices`).
fn slice_indices(length: usize, parts: &[Option<i64>; 3]) -> EvaluationResult<Vec<usize>> {
    let step = parts[2].unwrap_or(1);
    if step == 0 {
        return Err(PythonError::new("ValueError", "slice step cannot be zero"));
    }
    let signed_length = length as i64;
    let bound = |value: Option<i64>, default: i64, lowest: i64, highest: i64| match value {
        None => default,
        Some(value) if value < 0 => (value + signed_length).max(lowest),
        Some(value) => value.min(highest),
    };
    let mut indices = Vec::new();
    if step > 0 {
        let start = bound(parts[0], 0, 0, signed_length);
        let stop = bound(parts[1], signed_length, 0, signed_length);
        let mut index = start;
        while index < stop {
            indices.push(index as usize);
            index += step;
        }
    } else {
        let start = bound(parts[0], signed_length - 1, -1, signed_length - 1);
        let stop = bound(parts[1], -1, -1, signed_length - 1);
        let mut index = start;
        while index > stop {
            indices.push(index as usize);
            index += step;
        }
    }
    Ok(indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_follow_python() {
        let parts = |start, stop, step| [start, stop, step];
        assert_eq!(slice_indices(5, &parts(Some(1), Some(3), None)).unwrap(), vec![1, 2]);
        assert_eq!(slice_indices(5, &parts(None, None, Some(-1))).unwrap(), vec![4, 3, 2, 1, 0]);
        assert_eq!(slice_indices(5, &parts(Some(-2), None, None)).unwrap(), vec![3, 4]);
        assert_eq!(slice_indices(3, &parts(Some(5), None, None)).unwrap(), Vec::<usize>::new());
    }

}
