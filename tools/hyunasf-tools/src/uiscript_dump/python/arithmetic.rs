//! Arithmetic and ordering of concrete values with Python semantics (no symbolic values here).
//!
//! * `bool` takes part in arithmetic as an integer; a float operand makes the result a float.
//! * `/` is Python 2's: floor division when both operands are plain integers, true division otherwise
//!   (`python2_divide` of the original; the scripts were written for Python 2.7).
//! * `//` and `%` floor towards negative infinity (CPython's `float_floor_div` / `float_rem` for floats).
//! * Strings, lists and tuples concatenate with `+` and repeat with `*`.

use std::rc::Rc;

use super::PythonError;
use super::value::{Value, list, tuple, type_name};
use crate::classic_theme::python_values::{python_floor_divide, python_remainder};

fn unsupported_operands(operator: &str, left: &Value, right: &Value) -> PythonError {
    PythonError::new("TypeError", format!("unsupported operand type(s) for {operator}: '{}' and '{}'", type_name(left), type_name(right)))
}

fn overflow() -> PythonError {
    PythonError::new("OverflowError", "tamsayı 64 bite sığmıyor")
}

fn zero_division() -> PythonError {
    PythonError::new("ZeroDivisionError", "division by zero")
}

/// An integer operand (`bool` counts as 0 / 1).
fn integer_of(value: &Value) -> Option<i64> {
    match value {
        Value::Integer(number) => Some(*number),
        Value::Bool(flag) => Some(i64::from(*flag)),
        _ => None,
    }
}

fn float_of(value: &Value) -> Option<f64> {
    match value {
        Value::Float(number) => Some(*number),
        other => integer_of(other).map(|number| number as f64),
    }
}

/// Python 2 `/`: floor division when both sides are plain integers (not `bool`), true division otherwise.
pub fn python2_divide(left: &Value, right: &Value) -> Result<Value, PythonError> {
    if let (Value::Integer(_), Value::Integer(_)) = (left, right) {
        return concrete_binary("//", left, right);
    }
    true_divide(left, right)
}

fn true_divide(left: &Value, right: &Value) -> Result<Value, PythonError> {
    let (Some(dividend), Some(divisor)) = (float_of(left), float_of(right)) else { return Err(unsupported_operands("/", left, right)) };
    if divisor == 0.0 {
        return Err(zero_division());
    }
    Ok(Value::Float(dividend / divisor))
}

/// `left <operator> right` on concrete values. `/` is the Python 2 division.
pub fn concrete_binary(operator: &str, left: &Value, right: &Value) -> Result<Value, PythonError> {
    if operator == "/" {
        return python2_divide(left, right);
    }
    if let (Some(left_integer), Some(right_integer)) = (integer_of(left), integer_of(right)) {
        return integer_binary(operator, left_integer, right_integer, matches!((left, right), (Value::Bool(_), Value::Bool(_))), left, right);
    }
    if let (Some(left_number), Some(right_number)) = (float_of(left), float_of(right)) {
        return float_binary(operator, left_number, right_number, left, right);
    }
    sequence_binary(operator, left, right)
}

fn integer_binary(operator: &str, left: i64, right: i64, both_bool: bool, left_value: &Value, right_value: &Value) -> Result<Value, PythonError> {
    let integer = |result: Option<i64>| result.map(Value::Integer).ok_or_else(overflow);
    match operator {
        "+" => integer(left.checked_add(right)),
        "-" => integer(left.checked_sub(right)),
        "*" => integer(left.checked_mul(right)),
        "//" | "%" => {
            if right == 0 {
                return Err(zero_division());
            }
            let (Some(quotient), Some(remainder)) = (left.checked_div(right), left.checked_rem(right)) else { return Err(overflow()) };
            // Truncating division -> floor division: adjust when the remainder's sign differs from the divisor's.
            let adjust = remainder != 0 && (remainder < 0) != (right < 0);
            Ok(Value::Integer(match (operator, adjust) {
                ("//", true) => quotient - 1,
                ("//", false) => quotient,
                (_, true) => remainder + right,
                _ => remainder,
            }))
        }
        "**" => {
            if right >= 0 {
                return integer(u32::try_from(right).ok().and_then(|exponent| left.checked_pow(exponent)));
            }
            if left == 0 {
                return Err(PythonError::new("ZeroDivisionError", "zero to a negative power"));
            }
            Ok(Value::Float((left as f64).powi(right as i32)))
        }
        "<<" | ">>" => {
            if right < 0 {
                return Err(PythonError::new("ValueError", "negative shift count"));
            }
            if operator == "<<" {
                return integer(u32::try_from(right).ok().filter(|shift| *shift < 63).and_then(|shift| left.checked_mul(1i64 << shift)));
            }
            Ok(Value::Integer(if right >= 64 { if left < 0 { -1 } else { 0 } } else { left >> right }))
        }
        "&" | "^" | "|" => {
            let result = match operator {
                "&" => left & right,
                "^" => left ^ right,
                _ => left | right,
            };
            Ok(if both_bool { Value::Bool(result != 0) } else { Value::Integer(result) })
        }
        _ => Err(unsupported_operands(operator, left_value, right_value)),
    }
}

fn float_binary(operator: &str, left: f64, right: f64, left_value: &Value, right_value: &Value) -> Result<Value, PythonError> {
    match operator {
        "+" => Ok(Value::Float(left + right)),
        "-" => Ok(Value::Float(left - right)),
        "*" => Ok(Value::Float(left * right)),
        "//" => python_floor_divide(left, right).map(Value::Float).ok_or_else(zero_division),
        "%" => python_remainder(left, right).map(Value::Float).ok_or_else(zero_division),
        "**" => {
            if left == 0.0 && right < 0.0 {
                return Err(PythonError::new("ZeroDivisionError", "zero to a negative power"));
            }
            Ok(Value::Float(left.powf(right)))
        }
        _ => Err(unsupported_operands(operator, left_value, right_value)),
    }
}

fn repeat_count(value: &Value) -> Option<usize> {
    integer_of(value).map(|count| usize::try_from(count).unwrap_or(0))
}

fn sequence_binary(operator: &str, left: &Value, right: &Value) -> Result<Value, PythonError> {
    match (operator, left, right) {
        ("+", Value::Text(left), Value::Text(right)) => Ok(Value::Text(Rc::from(format!("{left}{right}")))),
        ("+", Value::List(left), Value::List(right)) => {
            let mut elements = left.borrow().clone();
            elements.extend(right.borrow().iter().cloned());
            Ok(list(elements))
        }
        ("+", Value::Tuple(left), Value::Tuple(right)) => Ok(tuple(left.iter().chain(right.iter()).cloned().collect())),
        ("+", Value::Text(_) | Value::List(_) | Value::Tuple(_), other) => {
            Err(PythonError::new("TypeError", format!("can only concatenate {} (not \"{}\") to {}", type_name(left), type_name(other), type_name(left))))
        }
        ("*", sequence, count) | ("*", count, sequence) if repeat_count(count).is_some() && matches!(sequence, Value::Text(_) | Value::List(_) | Value::Tuple(_)) => {
            let times = repeat_count(count).expect("checked");
            Ok(match sequence {
                Value::Text(text) => Value::Text(Rc::from(text.repeat(times))),
                Value::List(elements) => {
                    let elements = elements.borrow();
                    list((0..times).flat_map(|_| elements.iter().cloned()).collect())
                }
                Value::Tuple(elements) => tuple((0..times).flat_map(|_| elements.iter().cloned()).collect()),
                _ => unreachable!("matched above"),
            })
        }
        _ => Err(unsupported_operands(operator, left, right)),
    }
}

/// `left <operator> right` for the comparison operators on concrete values.
pub fn concrete_compare(operator: &str, left: &Value, right: &Value) -> Result<bool, PythonError> {
    match operator {
        "==" => Ok(concrete_equal(left, right)),
        "!=" => Ok(!concrete_equal(left, right)),
        _ => {
            let ordering = concrete_ordering(left, right).ok_or_else(|| {
                PythonError::new("TypeError", format!("'{operator}' not supported between instances of '{}' and '{}'", type_name(left), type_name(right)))
            })?;
            Ok(match operator {
                "<" => ordering.is_lt(),
                "<=" => ordering.is_le(),
                ">" => ordering.is_gt(),
                _ => ordering.is_ge(),
            })
        }
    }
}

/// `==` of concrete values (sequences element-wise, dictionaries by content, other objects by identity).
pub fn concrete_equal(left: &Value, right: &Value) -> bool {
    if let (Some(left), Some(right)) = (float_of(left), float_of(right)) {
        return left == right;
    }
    match (left, right) {
        (Value::Text(left), Value::Text(right)) => left == right,
        (Value::Tuple(left), Value::Tuple(right)) => left.len() == right.len() && left.iter().zip(right.iter()).all(|(left, right)| concrete_equal(left, right)),
        (Value::List(left), Value::List(right)) => {
            let (left, right) = (left.borrow(), right.borrow());
            left.len() == right.len() && left.iter().zip(right.iter()).all(|(left, right)| concrete_equal(left, right))
        }
        (Value::Dictionary(left), Value::Dictionary(right)) => {
            let (left, right) = (left.borrow(), right.borrow());
            left.len() == right.len() && left.entries().iter().all(|(key, value)| right.get(key).is_some_and(|other| concrete_equal(value, other)))
        }
        _ => super::value::is_same_object(left, right),
    }
}

/// Ordering of numbers, strings and sequences (lexicographic); `None` for types Python cannot order.
pub fn concrete_ordering(left: &Value, right: &Value) -> Option<std::cmp::Ordering> {
    if let (Some(left), Some(right)) = (float_of(left), float_of(right)) {
        if let (Some(left_integer), Some(right_integer)) = (integer_of_value(left), integer_of_value(right)) {
            return Some(left_integer.cmp(&right_integer));
        }
        return left.partial_cmp(&right);
    }
    let sequence_ordering = |left: &[Value], right: &[Value]| {
        for (left, right) in left.iter().zip(right.iter()) {
            if !concrete_equal(left, right) {
                return concrete_ordering(left, right);
            }
        }
        Some(left.len().cmp(&right.len()))
    };
    match (left, right) {
        (Value::Text(left), Value::Text(right)) => Some(left.cmp(right)),
        (Value::Tuple(left), Value::Tuple(right)) => sequence_ordering(left, right),
        (Value::List(left), Value::List(right)) => sequence_ordering(&left.borrow(), &right.borrow()),
        _ => None,
    }
}

/// Exact integer comparison helper: floats that hold whole numbers compare as such.
fn integer_of_value(number: f64) -> Option<i128> {
    (number.fract() == 0.0 && number.abs() < 1e30).then_some(number as i128)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uiscript_dump::python::value::text;

    #[test]
    fn integer_division_and_modulo_floor() {
        assert!(matches!(concrete_binary("/", &Value::Integer(7), &Value::Integer(2)), Ok(Value::Integer(3))));
        assert!(matches!(concrete_binary("/", &Value::Integer(-7), &Value::Integer(2)), Ok(Value::Integer(-4))));
        assert!(matches!(concrete_binary("/", &Value::Integer(7), &Value::Float(2.0)), Ok(Value::Float(value)) if value == 3.5));
        assert!(matches!(concrete_binary("/", &Value::Bool(true), &Value::Integer(2)), Ok(Value::Float(value)) if value == 0.5));
        assert!(matches!(concrete_binary("%", &Value::Integer(-7), &Value::Integer(3)), Ok(Value::Integer(2))));
        assert!(matches!(concrete_binary("%", &Value::Integer(7), &Value::Integer(-3)), Ok(Value::Integer(-2))));
        assert!(matches!(concrete_binary("//", &Value::Integer(7), &Value::Integer(-2)), Ok(Value::Integer(-4))));
        assert_eq!(concrete_binary("//", &Value::Integer(1), &Value::Integer(0)).unwrap_err().type_name, "ZeroDivisionError");
    }

    #[test]
    fn sequences_concatenate_and_repeat() {
        assert!(matches!(concrete_binary("+", &text("a"), &text("b")), Ok(Value::Text(value)) if &*value == "ab"));
        assert!(matches!(concrete_binary("*", &Value::Integer(2), &text("ab")), Ok(Value::Text(value)) if &*value == "abab"));
        let joined = concrete_binary("+", &tuple(vec![Value::Integer(1)]), &tuple(vec![Value::Integer(2)])).expect("tuples");
        assert_eq!(super::super::value::repr(&joined), "(1, 2)");
        assert_eq!(concrete_binary("+", &text("a"), &Value::Integer(1)).unwrap_err().message, "can only concatenate str (not \"int\") to str");
    }

    #[test]
    fn comparisons() {
        assert!(concrete_compare("==", &Value::Integer(1), &Value::Float(1.0)).expect("numbers"));
        assert!(concrete_compare("<", &text("a"), &text("b")).expect("strings"));
        assert!(concrete_compare("<", &tuple(vec![Value::Integer(1), Value::Integer(2)]), &tuple(vec![Value::Integer(1), Value::Integer(3)])).expect("tuples"));
        assert!(!concrete_compare("==", &Value::None, &Value::Integer(0)).expect("identity"));
        assert_eq!(concrete_compare("<", &text("a"), &Value::Integer(1)).unwrap_err().type_name, "TypeError");
    }
}
