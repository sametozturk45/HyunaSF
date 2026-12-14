//! Symbolic values: what a script computes from things the dump cannot know (counterpart of the `Expression` class of
//! `tools/client-ui/dump-uiscript.py`).
//!
//! Kinds:
//! * symbol     `item.EQUIPMENT_BODY`, `SCREEN_WIDTH`
//! * locale     `uiScriptLocale.INVENTORY_TITLE` (the key, not the text)
//! * call       `grp.GenerateColor(0.0, 0.0, 0.0, 0.5)`
//! * attribute  `<call>.replace`
//! * index      `<symbol>[0]`
//! * operation  `SCREEN_WIDTH - 176`
//!
//! Every value keeps its Python source text (with the parentheses CPython's precedence needs), whether it is known to
//! be an integer (which decides what a later Python 2 `/` means), and its operands, so that a theme generator can
//! recover edge-relative positions through [`linear_form`].

use std::collections::HashMap;
use std::rc::Rc;

use super::arithmetic::{concrete_binary, concrete_compare};
use super::value::{Value, repr};

/// Binding strengths (same numbers as the original, higher binds tighter).
pub const COMPARISON_PRECEDENCE: u8 = 40;
pub const UNARY_PRECEDENCE: u8 = 80;
pub const ATOM_PRECEDENCE: u8 = 100;

/// Operator symbol -> binding strength of the binary operators.
pub fn binary_precedence(operator: &str) -> u8 {
    match operator {
        "+" | "-" => 60,
        "*" | "/" | "//" | "%" => 70,
        "**" => 85,
        "<<" | ">>" => 55,
        "&" => 50,
        "^" => 48,
        "|" => 46,
        _ => COMPARISON_PRECEDENCE,
    }
}

#[derive(Clone)]
pub enum SymbolicKind {
    Symbol(String),
    Locale { module: String, key: String },
    Call { function: Rc<Symbolic>, arguments: Vec<Value>, keywords: Vec<(String, Value)> },
    Attribute { owner: Rc<Symbolic>, name: String },
    Index { owner: Rc<Symbolic>, key: Value },
    /// One operand: unary minus. Two: a binary operator or a comparison.
    Operation { operator: &'static str, operands: Vec<Value> },
}

/// A value that is not known while dumping.
#[derive(Clone)]
pub struct Symbolic {
    pub kind: SymbolicKind,
    pub text: String,
    pub precedence: u8,
    /// `Some(true)`: certainly an integer; `Some(false)`: certainly a float; `None`: unknown.
    pub is_integer: Option<bool>,
}

/// Why a symbolic value could not be computed (`UnknownValue`).
#[derive(Debug)]
pub struct UnknownValue;

/// Known values of symbols for conditions: name -> (value, basis of the knowledge).
pub type KnownValues = HashMap<String, (Value, &'static str)>;

impl Symbolic {
    pub fn symbol(name: impl Into<String>, is_integer: Option<bool>) -> Rc<Self> {
        let name = name.into();
        Rc::new(Self { text: name.clone(), kind: SymbolicKind::Symbol(name), precedence: ATOM_PRECEDENCE, is_integer })
    }

    pub fn locale(module: &str, key: &str) -> Rc<Self> {
        Rc::new(Self {
            text: format!("{module}.{key}"),
            kind: SymbolicKind::Locale { module: module.to_string(), key: key.to_string() },
            precedence: ATOM_PRECEDENCE,
            is_integer: None,
        })
    }

    /// `operator(operands)`: one operand is a unary minus, two a binary operator.
    pub fn operation(operator: &'static str, precedence: u8, operands: Vec<Value>) -> Rc<Self> {
        let text = if operands.len() == 1 {
            let operand = &operands[0];
            let mut inner = render_operand(operand);
            if operand_precedence(operand) < UNARY_PRECEDENCE {
                inner = format!("({inner})");
            }
            format!("{operator}{inner}")
        } else {
            let (left, right) = (&operands[0], &operands[1]);
            let mut left_text = render_operand(left);
            let mut right_text = render_operand(right);
            if operand_precedence(left) < precedence {
                left_text = format!("({left_text})");
            }
            if operand_precedence(right) <= precedence {
                right_text = format!("({right_text})");
            }
            format!("{left_text} {operator} {right_text}")
        };
        let mut is_integer = None;
        if matches!(operator, "+" | "-" | "*" | "/" | "//") {
            if operator != "/" && operands.iter().all(is_known_integer) {
                is_integer = Some(true);
            } else if operator != "//" && operands.iter().any(is_known_float) {
                is_integer = Some(false);
            }
        }
        Rc::new(Self { kind: SymbolicKind::Operation { operator, operands }, text, precedence, is_integer })
    }

    /// `self.name` (`Expression.__getattr__`).
    pub fn attribute(self: &Rc<Self>, name: &str) -> Rc<Self> {
        if let SymbolicKind::Symbol(owner) = &self.kind {
            return Self::symbol(format!("{owner}.{name}"), None);
        }
        Rc::new(Self {
            text: format!("{}.{name}", self.atom_text()),
            kind: SymbolicKind::Attribute { owner: Rc::clone(self), name: name.to_string() },
            precedence: ATOM_PRECEDENCE,
            is_integer: None,
        })
    }

    /// `self(*arguments, **keywords)` (`Expression.__call__`).
    pub fn call(self: &Rc<Self>, arguments: Vec<Value>, keywords: Vec<(String, Value)>) -> Rc<Self> {
        let mut rendered: Vec<String> = arguments.iter().map(render_operand).collect();
        rendered.extend(keywords.iter().map(|(name, value)| format!("{name}={}", render_operand(value))));
        let text = format!("{}({})", self.atom_text(), rendered.join(", "));
        // `int(...)` / `float(...)` on a symbol: the builtin wrappers produce these calls.
        let is_integer = match &self.kind {
            SymbolicKind::Symbol(name) if name == "int" => Some(true),
            SymbolicKind::Symbol(name) if name == "float" => Some(false),
            _ => None,
        };
        Rc::new(Self { kind: SymbolicKind::Call { function: Rc::clone(self), arguments, keywords }, text, precedence: ATOM_PRECEDENCE, is_integer })
    }

    /// `self[key]` (`Expression.__getitem__`).
    pub fn index(self: &Rc<Self>, key: Value) -> Rc<Self> {
        Rc::new(Self {
            text: format!("{}[{}]", self.atom_text(), render_operand(&key)),
            kind: SymbolicKind::Index { owner: Rc::clone(self), key },
            precedence: ATOM_PRECEDENCE,
            is_integer: None,
        })
    }

    fn atom_text(&self) -> String {
        if self.precedence >= ATOM_PRECEDENCE { self.text.clone() } else { format!("({})", self.text) }
    }

    /// Names of the symbols / locale keys this value is built from (`leaf_names`).
    pub fn leaf_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        collect_symbolic_leaves(self, &mut names);
        names
    }

    /// The concrete value from known symbol values (`Expression.resolve`).
    pub fn resolve(&self, known_values: &KnownValues) -> Result<Value, UnknownValue> {
        match &self.kind {
            SymbolicKind::Symbol(name) => known_values.get(name).map(|(value, _)| value.clone()).ok_or(UnknownValue),
            SymbolicKind::Operation { operator, operands } => {
                let values = operands.iter().map(|operand| resolve_value(operand, known_values)).collect::<Result<Vec<_>, _>>()?;
                if values.len() == 1 {
                    return match &values[0] {
                        Value::Integer(number) => number.checked_neg().map(Value::Integer).ok_or(UnknownValue),
                        Value::Bool(flag) => Ok(Value::Integer(-i64::from(*flag))),
                        Value::Float(number) => Ok(Value::Float(-number)),
                        _ => Err(UnknownValue),
                    };
                }
                let (left, right) = (&values[0], &values[1]);
                match *operator {
                    "==" | "!=" | "<" | "<=" | ">" | ">=" => concrete_compare(operator, left, right).map(Value::Bool).map_err(|_| UnknownValue),
                    operator => concrete_binary(operator, left, right).map_err(|_| UnknownValue),
                }
            }
            _ => Err(UnknownValue),
        }
    }
}

fn resolve_value(value: &Value, known_values: &KnownValues) -> Result<Value, UnknownValue> {
    match value {
        Value::Symbolic(symbolic) => symbolic.resolve(known_values),
        other => Ok(other.clone()),
    }
}

fn collect_symbolic_leaves(symbolic: &Symbolic, names: &mut Vec<String>) {
    match &symbolic.kind {
        SymbolicKind::Symbol(_) | SymbolicKind::Locale { .. } => names.push(symbolic.text.clone()),
        SymbolicKind::Call { function, arguments, keywords } => {
            collect_symbolic_leaves(function, names);
            arguments.iter().for_each(|argument| collect_leaves(argument, names));
            keywords.iter().for_each(|(_, value)| collect_leaves(value, names));
        }
        SymbolicKind::Attribute { owner, .. } => collect_symbolic_leaves(owner, names),
        SymbolicKind::Index { owner, key } => {
            collect_symbolic_leaves(owner, names);
            collect_leaves(key, names);
        }
        SymbolicKind::Operation { operands, .. } => operands.iter().for_each(|operand| collect_leaves(operand, names)),
    }
}

fn collect_leaves(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Symbolic(symbolic) => collect_symbolic_leaves(symbolic, names),
        Value::Tuple(elements) => elements.iter().for_each(|element| collect_leaves(element, names)),
        Value::List(elements) => elements.borrow().iter().for_each(|element| collect_leaves(element, names)),
        Value::Dictionary(dictionary) => dictionary.borrow().entries().iter().for_each(|(_, element)| collect_leaves(element, names)),
        _ => {}
    }
}

/// An operand's source text: the expression text, or `repr` of a concrete value.
pub fn render_operand(value: &Value) -> String {
    match value {
        Value::Symbolic(symbolic) => symbolic.text.clone(),
        other => repr(other),
    }
}

/// An operand's binding strength (negative numbers bind like a unary minus).
pub fn operand_precedence(value: &Value) -> u8 {
    match value {
        Value::Symbolic(symbolic) => symbolic.precedence,
        Value::Integer(number) if *number < 0 => UNARY_PRECEDENCE,
        Value::Float(number) if *number < 0.0 => UNARY_PRECEDENCE,
        _ => ATOM_PRECEDENCE,
    }
}

/// Certainly an integer (a concrete `int` that is not a `bool`, or a symbol known to be one).
pub fn is_known_integer(value: &Value) -> bool {
    match value {
        Value::Symbolic(symbolic) => symbolic.is_integer == Some(true),
        Value::Integer(_) => true,
        _ => false,
    }
}

/// Certainly a float.
pub fn is_known_float(value: &Value) -> bool {
    match value {
        Value::Symbolic(symbolic) => symbolic.is_integer == Some(false),
        Value::Float(_) => true,
        _ => false,
    }
}

/// True when a value (or a container inside it) holds a symbolic value (`contains_expression`).
pub fn contains_symbolic(value: &Value) -> bool {
    match value {
        Value::Symbolic(_) => true,
        Value::Tuple(elements) => elements.iter().any(contains_symbolic),
        Value::List(elements) => elements.borrow().iter().any(contains_symbolic),
        Value::Dictionary(dictionary) => dictionary.borrow().entries().iter().any(|(_, element)| contains_symbolic(element)),
        _ => false,
    }
}

// -- linear forms -----------------------------------------------------------------------------------------------

/// An exact rational number (`fractions.Fraction` for the small numbers layouts use).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fraction {
    numerator: i128,
    denominator: i128,
}

fn greatest_common_divisor(mut left: i128, mut right: i128) -> i128 {
    left = left.abs();
    right = right.abs();
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left
}

impl Fraction {
    pub const ZERO: Self = Self { numerator: 0, denominator: 1 };
    pub const ONE: Self = Self { numerator: 1, denominator: 1 };

    fn new(numerator: i128, denominator: i128) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        let divisor = greatest_common_divisor(numerator, denominator).max(1);
        let sign = if denominator < 0 { -1 } else { 1 };
        Some(Self { numerator: sign * numerator / divisor, denominator: sign * denominator / divisor })
    }

    pub fn from_integer(value: i64) -> Self {
        Self { numerator: i128::from(value), denominator: 1 }
    }

    /// The exact value of a finite float (`Fraction(0.1)` is not 1/10).
    pub fn from_float(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        if value == 0.0 {
            return Some(Self::ZERO);
        }
        let bits = value.to_bits();
        let negative = bits >> 63 == 1;
        let exponent_bits = ((bits >> 52) & 0x7ff) as i32;
        let fraction_bits = bits & ((1 << 52) - 1);
        let (mantissa, exponent) = if exponent_bits == 0 { (fraction_bits, -1074) } else { (fraction_bits | (1 << 52), exponent_bits - 1075) };
        let mantissa = i128::from(mantissa) * if negative { -1 } else { 1 };
        if exponent >= 0 {
            let numerator = mantissa.checked_mul(1i128.checked_shl(exponent as u32).filter(|_| exponent < 74)?)?;
            Some(Self { numerator, denominator: 1 })
        } else if -exponent < 126 {
            Self::new(mantissa, 1i128 << -exponent)
        } else {
            None
        }
    }

    pub fn is_zero(self) -> bool {
        self.numerator == 0
    }

    pub fn is_integer(self) -> bool {
        self.denominator == 1
    }

    pub fn integer(self) -> i128 {
        self.numerator
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        let numerator = self.numerator.checked_mul(other.denominator)?.checked_add(other.numerator.checked_mul(self.denominator)?)?;
        Self::new(numerator, self.denominator.checked_mul(other.denominator)?)
    }

    pub fn checked_mul(self, other: Self) -> Option<Self> {
        Self::new(self.numerator.checked_mul(other.numerator)?, self.denominator.checked_mul(other.denominator)?)
    }

    pub fn checked_div(self, other: Self) -> Option<Self> {
        Self::new(self.numerator.checked_mul(other.denominator)?, self.denominator.checked_mul(other.numerator)?)
    }

    pub fn negate(self) -> Self {
        Self { numerator: -self.numerator, denominator: self.denominator }
    }

    /// The nearest float (`float(fraction)`: correctly rounded, ties to even).
    pub fn to_float(self) -> f64 {
        const EXACT_LIMIT: u128 = 1 << 53;
        let negative = self.numerator < 0;
        let dividend = self.numerator.unsigned_abs();
        let divisor = self.denominator.unsigned_abs();
        let magnitude = if dividend <= EXACT_LIMIT && divisor <= EXACT_LIMIT {
            dividend as f64 / divisor as f64
        } else {
            correctly_rounded_quotient(dividend, divisor)
        };
        if negative { -magnitude } else { magnitude }
    }
}

/// `dividend / divisor` rounded to the nearest float (ties to even), for operands too large to divide as floats.
fn correctly_rounded_quotient(dividend: u128, divisor: u128) -> f64 {
    const SIGNIFICANT_BITS: u32 = 53;
    let mut quotient = dividend / divisor;
    let mut remainder = dividend % divisor;
    let mut exponent: i32 = 0;
    // Grow the quotient with fraction bits until it has two bits more than a double holds.
    while quotient < (1u128 << (SIGNIFICANT_BITS + 2)) && remainder != 0 && remainder < (1u128 << 126) {
        remainder <<= 1;
        quotient <<= 1;
        exponent -= 1;
        if remainder >= divisor {
            quotient |= 1;
            remainder -= divisor;
        }
    }
    let mut sticky = remainder != 0;
    let length = 128 - quotient.leading_zeros();
    if length > SIGNIFICANT_BITS {
        let shift = length - SIGNIFICANT_BITS;
        let dropped = quotient & ((1u128 << shift) - 1);
        let half = 1u128 << (shift - 1);
        let mut kept = quotient >> shift;
        sticky |= dropped & (half - 1) != 0;
        if dropped & half != 0 && (sticky || kept & 1 == 1) {
            kept += 1;
        }
        quotient = kept;
        exponent += shift as i32;
    }
    quotient as f64 * 2f64.powi(exponent)
}

/// `sum(coefficient * symbol) + constant`; the constant is under `None`. Keys keep Python's insertion order.
pub type LinearForm = Vec<(Option<String>, Fraction)>;

fn form_get(form: &LinearForm, name: &Option<String>) -> Option<Fraction> {
    form.iter().find(|(existing, _)| existing == name).map(|(_, coefficient)| *coefficient)
}

fn only_constant(form: &LinearForm) -> bool {
    form.iter().all(|(name, _)| name.is_none())
}

/// Expresses a value as a linear combination of symbols, or `None` when it is not linear (`linear_form`).
///
/// `SCREEN_WIDTH - 176 - 200` becomes `{"SCREEN_WIDTH": 1}` with constant -376 ("376 from the right edge").
pub fn linear_form(value: &Value) -> Option<LinearForm> {
    match value {
        Value::Integer(number) => Some(vec![(None, Fraction::from_integer(*number))]),
        Value::Float(number) => Some(vec![(None, Fraction::from_float(*number)?)]),
        Value::Symbolic(symbolic) => symbolic_linear_form(symbolic),
        _ => None,
    }
}

fn symbolic_linear_form(symbolic: &Symbolic) -> Option<LinearForm> {
    match &symbolic.kind {
        SymbolicKind::Symbol(name) => Some(vec![(Some(name.clone()), Fraction::ONE)]),
        SymbolicKind::Call { function, arguments, keywords } => {
            if matches!(&function.kind, SymbolicKind::Symbol(name) if name == "float") && arguments.len() == 1 && keywords.is_empty() {
                return linear_form(&arguments[0]);
            }
            None
        }
        SymbolicKind::Operation { operator, operands } => {
            let forms = operands.iter().map(linear_form).collect::<Option<Vec<_>>>()?;
            if forms.len() == 1 {
                return Some(forms[0].iter().map(|(name, coefficient)| (name.clone(), coefficient.negate())).collect());
            }
            let (left, right) = (&forms[0], &forms[1]);
            match *operator {
                "+" | "-" => {
                    let mut combined = left.clone();
                    for (name, coefficient) in right {
                        let signed = if *operator == "+" { *coefficient } else { coefficient.negate() };
                        match combined.iter_mut().find(|(existing, _)| existing == name) {
                            Some((_, existing)) => *existing = existing.checked_add(signed)?,
                            None => combined.push((name.clone(), Fraction::ZERO.checked_add(signed)?)),
                        }
                    }
                    Some(combined)
                }
                "*" => {
                    for (constant_side, other_side) in [(left, right), (right, left)] {
                        if only_constant(constant_side) {
                            let factor = form_get(constant_side, &None).unwrap_or(Fraction::ZERO);
                            return other_side.iter().map(|(name, coefficient)| Some((name.clone(), coefficient.checked_mul(factor)?))).collect();
                        }
                    }
                    None
                }
                // True division by a constant is linear; floor division is not.
                "/" if symbolic.is_integer == Some(false) && only_constant(right) => {
                    let divisor = form_get(right, &None).filter(|divisor| !divisor.is_zero())?;
                    left.iter().map(|(name, coefficient)| Some((name.clone(), coefficient.checked_div(divisor)?))).collect()
                }
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen_width() -> Value {
        Value::Symbolic(Symbolic::symbol("SCREEN_WIDTH", Some(true)))
    }

    #[test]
    fn operation_text_uses_python_precedence() {
        let inner = Symbolic::operation("-", 60, vec![screen_width(), Value::Integer(176)]);
        let outer = Symbolic::operation("-", 60, vec![Value::Symbolic(inner), Value::Integer(200)]);
        assert_eq!(outer.text, "SCREEN_WIDTH - 176 - 200");
        let reflected = Symbolic::operation("-", 60, vec![Value::Integer(10), screen_width()]);
        assert_eq!(reflected.text, "10 - SCREEN_WIDTH");
        let grouped = Symbolic::operation("*", 70, vec![Value::Integer(2), Value::Symbolic(Symbolic::operation("-", 60, vec![screen_width(), Value::Integer(4)]))]);
        assert_eq!(grouped.text, "2 * (SCREEN_WIDTH - 4)");
        let negative = Symbolic::operation("+", 60, vec![screen_width(), Value::Integer(-3)]);
        assert_eq!(negative.text, "SCREEN_WIDTH + -3");
        assert_eq!(Symbolic::operation("-", UNARY_PRECEDENCE, vec![Value::Symbolic(negative)]).text, "-(SCREEN_WIDTH + -3)");
    }

    #[test]
    fn linear_forms() {
        let inner = Symbolic::operation("-", 60, vec![screen_width(), Value::Integer(176)]);
        let outer = Value::Symbolic(Symbolic::operation("-", 60, vec![Value::Symbolic(inner), Value::Integer(200)]));
        let form = linear_form(&outer).expect("linear");
        assert_eq!(form, vec![(Some("SCREEN_WIDTH".to_string()), Fraction::ONE), (None, Fraction::from_integer(-376))]);
        let scaled = Value::Symbolic(Symbolic::operation("/", 70, vec![screen_width(), Value::Float(600.0)]));
        let form = linear_form(&scaled).expect("linear");
        assert_eq!(form[0].1.to_float(), 1.0 / 600.0);
        let floored = Value::Symbolic(Symbolic::operation("//", 70, vec![screen_width(), Value::Integer(2)]));
        assert!(linear_form(&floored).is_none());
    }

    #[test]
    fn fractions_are_exact_and_round_like_python() {
        let tenth = Fraction::from_float(0.1).expect("finite");
        assert!(!tenth.is_integer());
        assert_eq!(tenth.to_float(), 0.1);
        let product = tenth.checked_mul(tenth).expect("fits");
        // Python: float(Fraction(0.1) * Fraction(0.1)) == 0.010000000000000002
        assert_eq!(product.to_float(), 0.010000000000000002);
        assert_eq!(Fraction::from_integer(1).checked_div(Fraction::from_integer(1920)).expect("fits").to_float(), 1.0 / 1920.0);
    }

    #[test]
    fn calls_attributes_and_leaves() {
        let module = Symbolic::symbol("grp", None);
        let function = module.attribute("GenerateColor");
        assert_eq!(function.text, "grp.GenerateColor");
        let call = function.call(vec![Value::Float(0.0), Value::Float(0.5)], vec![]);
        assert_eq!(call.text, "grp.GenerateColor(0.0, 0.5)");
        assert_eq!(call.attribute("replace").text, "grp.GenerateColor(0.0, 0.5).replace");
        let float_call = Symbolic::symbol("float", None).call(vec![screen_width()], vec![]);
        assert_eq!(float_call.is_integer, Some(false));
        assert_eq!(float_call.leaf_names(), vec!["float", "SCREEN_WIDTH"]);
    }
}
