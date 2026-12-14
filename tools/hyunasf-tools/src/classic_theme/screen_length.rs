//! Lengths that depend on the screen size (`SCREEN_WIDTH - 176`) and the evaluation of the dump's expressions.
//!
//! The uiscript dump keeps the expressions of the original layout scripts as trees (`{"operator": "-", "operands":
//! [...]}`), symbols (`{"symbol": "SCREEN_WIDTH"}`) and, where the dumper could, their linear form
//! (`{"linear": {"terms": {"SCREEN_WIDTH": 1}, "constant": -176}}`). The theme format has no screen size, only shares
//! of the parent; a [`ScreenLength`] is the form those expressions are turned into first.
//!
//! Original counterpart: `ScreenLength`, `screen_length`, `evaluate_at` of `generate-classic-theme.py`.

use serde_json::Value;

use super::python_values::{number_of, python_floor_divide, python_remainder, python_repr, python_str};

/// Names of the two screen size symbols, by axis.
pub const AXIS_NAMES: [&str; 2] = ["SCREEN_WIDTH", "SCREEN_HEIGHT"];
/// Index of the horizontal axis in pairs (`[width, height]`, `[x, y]`).
pub const HORIZONTAL: usize = 0;
/// Index of the vertical axis.
pub const VERTICAL: usize = 1;
/// The screen size the theme is checked on, and the one used when an expression has no share form.
pub const REFERENCE_SCREEN_SIZE: [f64; 2] = [1024.0, 768.0];

/// `factors[0] * SCREEN_WIDTH + factors[1] * SCREEN_HEIGHT + constant`.
///
/// `is_exact` is false when a flooring division on the screen size was replaced by a real one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenLength {
    pub constant: f64,
    pub factors: [f64; 2],
    pub is_exact: bool,
}

impl ScreenLength {
    /// A length that does not depend on the screen.
    pub fn constant(constant: f64) -> Self {
        Self { constant, factors: [0.0, 0.0], is_exact: true }
    }

    /// `width_factor * SCREEN_WIDTH + height_factor * SCREEN_HEIGHT + constant`.
    pub fn new(constant: f64, width_factor: f64, height_factor: f64) -> Self {
        Self { constant, factors: [width_factor, height_factor], is_exact: true }
    }

    pub fn is_constant(&self) -> bool {
        self.factors == [0.0, 0.0]
    }

    /// `self + sign * other`.
    pub fn plus(&self, other: &ScreenLength, sign: f64) -> Self {
        Self {
            constant: self.constant + sign * other.constant,
            factors: [self.factors[0] + sign * other.factors[0], self.factors[1] + sign * other.factors[1]],
            is_exact: self.is_exact && other.is_exact,
        }
    }

    pub fn times(&self, factor: f64) -> Self {
        Self { constant: self.constant * factor, factors: [self.factors[0] * factor, self.factors[1] * factor], is_exact: self.is_exact }
    }

    /// `self // divisor`: exact on a constant, a real division (marked inexact) on a screen dependent length.
    pub fn floor_divided_by(&self, divisor: f64) -> Self {
        if self.is_constant() {
            return Self::constant(python_floor_divide(self.constant, divisor).unwrap_or(0.0));
        }
        let mut scaled = self.times(1.0 / divisor);
        scaled.is_exact = false;
        scaled
    }

    /// The value on a screen of `screen_size`.
    pub fn value_at(&self, screen_size: [f64; 2]) -> f64 {
        self.factors[0] * screen_size[0] + self.factors[1] * screen_size[1] + self.constant
    }
}

/// The value of the dump has no [`ScreenLength`] form (or cannot be evaluated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotALength;

fn axis_symbol(value: &Value) -> Option<usize> {
    let symbol = value.get("symbol")?.as_str()?;
    AXIS_NAMES.iter().position(|name| *name == symbol)
}

/// The single argument of a `float(...)` call, if `value` is one.
fn float_call_argument(value: &Value) -> Option<&Value> {
    if value.get("call").and_then(Value::as_str) != Some("float") {
        return None;
    }
    match value.get("arguments").and_then(Value::as_array) {
        Some(arguments) if arguments.len() == 1 => Some(&arguments[0]),
        _ => None,
    }
}

/// `(operator, left, right)` of a binary expression node.
fn binary_operation(value: &Value) -> Option<(&str, &Value, &Value)> {
    let operator_value = value.get("operator").filter(|operator| !operator.is_null())?;
    let operands = value.get("operands").and_then(Value::as_array)?;
    if operands.len() != 2 {
        return None;
    }
    Some((operator_value.as_str().unwrap_or(""), &operands[0], &operands[1]))
}

/// The [`ScreenLength`] of a dumped value (number, symbol, linear form or expression tree).
pub fn screen_length(value: &Value) -> Result<ScreenLength, NotALength> {
    if let Some(number) = number_of(value) {
        return Ok(ScreenLength::constant(number));
    }
    if !value.is_object() {
        return Err(NotALength);
    }
    if let Some(axis) = axis_symbol(value) {
        let mut factors = [0.0, 0.0];
        factors[axis] = 1.0;
        return Ok(ScreenLength::new(0.0, factors[0], factors[1]));
    }
    if let Some(linear) = value.get("linear").filter(|linear| !linear.is_null()) {
        let empty = serde_json::Map::new();
        let terms = linear.get("terms").and_then(Value::as_object).unwrap_or(&empty);
        if terms.keys().all(|name| AXIS_NAMES.contains(&name.as_str())) {
            let factor = |name: &str| terms.get(name).and_then(number_of).unwrap_or(0.0);
            let constant = linear.get("constant").and_then(number_of).unwrap_or(0.0);
            return Ok(ScreenLength::new(constant, factor(AXIS_NAMES[0]), factor(AXIS_NAMES[1])));
        }
        return Err(NotALength);
    }
    if let Some(argument) = float_call_argument(value) {
        return screen_length(argument);
    }
    let (operator, left, right) = binary_operation(value).ok_or(NotALength)?;
    let (left, right) = (screen_length(left)?, screen_length(right)?);
    match operator {
        "+" => Ok(left.plus(&right, 1.0)),
        "-" => Ok(left.plus(&right, -1.0)),
        "*" if left.is_constant() => Ok(right.times(left.constant)),
        "*" if right.is_constant() => Ok(left.times(right.constant)),
        "/" if right.is_constant() && right.constant != 0.0 => Ok(left.times(1.0 / right.constant)),
        "//" if right.is_constant() && right.constant != 0.0 => Ok(left.floor_divided_by(right.constant)),
        _ => Err(NotALength),
    }
}

/// The number a dumped value has on a screen of `screen_size`, with the meaning the scripts give it.
pub fn evaluate_at(value: &Value, screen_size: [f64; 2]) -> Result<f64, NotALength> {
    if let Some(number) = number_of(value) {
        return Ok(number);
    }
    if value.is_object() {
        if let Some(axis) = axis_symbol(value) {
            return Ok(screen_size[axis]);
        }
        if let Some(argument) = float_call_argument(value) {
            return evaluate_at(argument, screen_size);
        }
        if let Some((operator, left, right)) = binary_operation(value)
            && ["+", "-", "*", "/", "//", "%"].contains(&operator)
        {
            let (left, right) = (evaluate_at(left, screen_size)?, evaluate_at(right, screen_size)?);
            return match operator {
                "+" => Ok(left + right),
                "-" => Ok(left - right),
                "*" => Ok(left * right),
                // A zero divisor is Python's `ZeroDivisionError`, which the caller treats like an unreadable value.
                "/" if right == 0.0 => Err(NotALength),
                "/" => Ok(left / right),
                "//" => python_floor_divide(left, right).ok_or(NotALength),
                _ => python_remainder(left, right).ok_or(NotALength),
            };
        }
    }
    Err(NotALength)
}

/// How a dumped value is named in the report: its expression text, symbol or locale key, else its `repr`.
pub fn expression_text(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return "None".to_string();
    };
    if value.is_object() {
        for key in ["expression", "symbol", "locale"] {
            if let Some(found) = value.get(key).filter(|found| super::python_values::is_truthy(found)) {
                return python_str(found);
            }
        }
        return "?".to_string();
    }
    python_repr(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn linear(symbol: &str, factor: f64, constant: f64) -> Value {
        json!({"expression": "test", "linear": {"terms": {symbol: factor}, "constant": constant}})
    }

    #[test]
    fn numbers_symbols_and_linear_forms() {
        assert_eq!(screen_length(&json!(12)).unwrap(), ScreenLength::constant(12.0));
        assert_eq!(screen_length(&json!({"symbol": "SCREEN_HEIGHT"})).unwrap(), ScreenLength::new(0.0, 0.0, 1.0));
        assert_eq!(screen_length(&linear("SCREEN_WIDTH", 1.0, -176.0)).unwrap(), ScreenLength::new(-176.0, 1.0, 0.0));
        assert_eq!(screen_length(&linear("player.X", 1.0, 0.0)), Err(NotALength));
        assert_eq!(screen_length(&json!("text")), Err(NotALength));
    }

    #[test]
    fn expression_trees() {
        let half = json!({"operator": "/", "operands": [{"symbol": "SCREEN_WIDTH"}, 2]});
        assert_eq!(screen_length(&half).unwrap(), ScreenLength::new(0.0, 0.5, 0.0));
        let floored = json!({"operator": "//", "operands": [{"symbol": "SCREEN_WIDTH"}, 2]});
        let length = screen_length(&floored).unwrap();
        assert_eq!(length.factors, [0.5, 0.0]);
        assert!(!length.is_exact);
        assert_eq!(screen_length(&json!({"operator": "//", "operands": [7, 2]})).unwrap(), ScreenLength::constant(3.0));
        let product = json!({"operator": "*", "operands": [{"symbol": "SCREEN_WIDTH"}, {"symbol": "SCREEN_HEIGHT"}]});
        assert_eq!(screen_length(&product), Err(NotALength));
    }

    #[test]
    fn evaluation_at_a_screen_size() {
        let value = json!({"operator": "//", "operands": [56000, {"symbol": "SCREEN_HEIGHT"}]});
        assert_eq!(evaluate_at(&value, REFERENCE_SCREEN_SIZE), Ok(72.0));
        assert_eq!(evaluate_at(&json!({"operator": "/", "operands": [1, 0]}), REFERENCE_SCREEN_SIZE), Err(NotALength));
        assert_eq!(evaluate_at(&json!({"call": "float", "arguments": [3]}), REFERENCE_SCREEN_SIZE), Ok(3.0));
    }

    #[test]
    fn expression_names() {
        assert_eq!(expression_text(Some(&json!({"expression": "a + b"}))), "a + b");
        assert_eq!(expression_text(Some(&json!({"symbol": "X"}))), "X");
        assert_eq!(expression_text(Some(&json!({}))), "?");
        assert_eq!(expression_text(Some(&json!("t"))), "'t'");
        assert_eq!(expression_text(None), "None");
    }
}
