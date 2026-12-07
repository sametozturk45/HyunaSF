//! Port of the original `libpoly` formula evaluator.
//!
//! A formula is analyzed once into a postfix program, variables are set by name and the program is
//! evaluated as often as needed. The grammar and the evaluation rules are those of the original, including
//! its quirks (see the notes on [`Poly::analyze`] and [`Poly::eval`]).

use std::collections::HashMap;

/// Deepest evaluation stack of the original (`MAXSTACK`).
const MAX_STACK_DEPTH: usize = 100;

/// Functions a formula can call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function {
    // One argument.
    Root,
    Sin,
    Cos,
    Tan,
    Cosecant,
    Secant,
    Cotangent,
    NaturalLog,
    Log10,
    Abs,
    Floor,
    Sign,
    // Two arguments.
    Log,
    Min,
    Max,
    IntegerRandom,
    FloatRandom,
    Modulo,
}

impl Function {
    fn takes_two_arguments(self) -> bool {
        matches!(self, Self::Log | Self::Min | Self::Max | Self::IntegerRandom | Self::FloatRandom | Self::Modulo)
    }
}

/// What a name in a formula stands for.
#[derive(Debug, Clone, Copy)]
enum Symbol {
    Function(Function),
    Variable(usize),
}

/// One instruction of the postfix program.
#[derive(Debug, Clone, Copy)]
enum Instruction {
    Number(f64),
    Variable(usize),
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Call(Function),
}

/// One lexical unit.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Number,
    Symbol(usize),
    Function(Function),
    End,
    Character(u8),
}

/// Source of the random numbers `irandom` and `frandom` use; a trait so tests can fix them.
pub trait PolyRandom {
    /// Uniform value in `[0, 1)`.
    fn unit(&mut self) -> f64;
}

/// [`PolyRandom`] backed by the thread-local generator.
pub struct ThreadRandom;

impl PolyRandom for ThreadRandom {
    fn unit(&mut self) -> f64 {
        fastrand::f64()
    }
}

/// An analyzed formula with its variables.
pub struct Poly {
    program: Vec<Instruction>,
    names: HashMap<String, Symbol>,
    values: Vec<f64>,
    /// True until a formula was analyzed successfully (the original started in the error state).
    failed: bool,
}

impl Default for Poly {
    fn default() -> Self {
        Self::new()
    }
}

impl Poly {
    pub fn new() -> Self {
        let mut poly = Self { program: Vec::new(), names: HashMap::new(), values: Vec::new(), failed: true };
        for (name, function) in [
            ("min", Function::Min),
            ("max", Function::Max),
            ("number", Function::IntegerRandom),
            ("irandom", Function::IntegerRandom),
            ("irand", Function::IntegerRandom),
            ("frandom", Function::FloatRandom),
            ("frand", Function::FloatRandom),
            ("rt", Function::Root),
            ("sqrt", Function::Root),
            ("cos", Function::Cos),
            ("sin", Function::Sin),
            ("tan", Function::Tan),
            ("cot", Function::Cotangent),
            ("csc", Function::Cosecant),
            ("cosec", Function::Cosecant),
            ("sec", Function::Secant),
            ("log", Function::Log),
            ("ln", Function::NaturalLog),
            ("log10", Function::Log10),
            ("abs", Function::Abs),
            ("mod", Function::Modulo),
            ("floor", Function::Floor),
            ("sign", Function::Sign),
        ] {
            poly.names.insert(name.to_string(), Symbol::Function(function));
        }
        // `pi` and `e` are ordinary variables with a preset value.
        poly.define_variable("pi", std::f64::consts::PI);
        poly.define_variable("e", std::f64::consts::E);
        poly
    }

    fn define_variable(&mut self, name: &str, value: f64) -> usize {
        let index = self.values.len();
        self.values.push(value);
        self.names.insert(name.to_string(), Symbol::Variable(index));
        index
    }

    /// Parses `source` into the program. Returns whether the formula is usable.
    ///
    /// Behaviour of the original that is kept:
    /// * an empty text counts as success but leaves the formula unusable (it evaluates to 0);
    /// * a leading `+`/`-` (also right after `(` or `,`) means "0 + ..." / "0 - ..."; a sign after an operator is an error;
    /// * `^` is left associative: `2^3^2` is `(2^3)^2`;
    /// * names are letters only; unknown names become variables with value 0;
    /// * text after a closing bracket that has no opening one is ignored.
    pub fn analyze(&mut self, source: &str) -> bool {
        self.program.clear();
        if source.is_empty() {
            return true;
        }
        let mut parser = Parser { source: source.as_bytes(), position: 0, look_ahead: Token::End, number: 0.0, symbol: 0, failed: false, poly: self };
        parser.look_ahead = parser.next_token();
        parser.expression();
        let failed = parser.failed;
        self.failed = failed;
        if self.program.is_empty() {
            return false;
        }
        !failed
    }

    /// Sets a variable that occurs in the analyzed formula. `false` when the name is unknown or the formula is unusable.
    pub fn set_var(&mut self, name: &str, value: f64) -> bool {
        if self.failed {
            return false;
        }
        match self.names.get(name) {
            Some(Symbol::Variable(index)) => {
                self.values[*index] = value;
                true
            }
            // The original also "set" function symbols, which had no effect.
            Some(Symbol::Function(_)) => true,
            None => false,
        }
    }

    /// Value of a variable; 0 for unknown names or an unusable formula.
    pub fn get_var(&self, name: &str) -> f64 {
        match self.names.get(name) {
            Some(Symbol::Variable(index)) if !self.failed => self.values[*index],
            _ => 0.0,
        }
    }

    /// Evaluates with the thread-local random generator.
    pub fn eval(&self) -> f64 {
        self.eval_with(&mut ThreadRandom)
    }

    /// Evaluates the program.
    ///
    /// Like the original, any impossible operation (division or modulo by zero, root or logarithm of an
    /// invalid value, tangent at a pole, ...) makes the whole result 0. A malformed program (an operator
    /// missing an operand, which the original read garbage for) also yields 0.
    pub fn eval_with(&self, random: &mut impl PolyRandom) -> f64 {
        if self.failed {
            return 0.0;
        }
        let mut stack: Vec<f64> = Vec::with_capacity(16);
        for instruction in &self.program {
            if stack.len() >= MAX_STACK_DEPTH {
                return 0.0;
            }
            let outcome = match *instruction {
                Instruction::Number(value) => {
                    stack.push(value);
                    Some(())
                }
                Instruction::Variable(index) => {
                    stack.push(self.values[index]);
                    Some(())
                }
                Instruction::Add => binary(&mut stack, |left, right| Some(left + right)),
                Instruction::Subtract => binary(&mut stack, |left, right| Some(left - right)),
                Instruction::Multiply => binary(&mut stack, |left, right| Some(left * right)),
                Instruction::Divide => binary(&mut stack, |left, right| (right != 0.0).then(|| left / right)),
                Instruction::Power => binary(&mut stack, |left, right| Some(left.powf(right))),
                Instruction::Call(function) => call(&mut stack, function, random),
            };
            if outcome.is_none() {
                return 0.0;
            }
        }
        stack.last().copied().unwrap_or(0.0)
    }
}

/// Pops two operands, pushes the result; `None` when an operand is missing or the operation is impossible.
fn binary(stack: &mut Vec<f64>, operation: impl FnOnce(f64, f64) -> Option<f64>) -> Option<()> {
    let right = stack.pop()?;
    let left = stack.pop()?;
    stack.push(operation(left, right)?);
    Some(())
}

/// Replaces the top value by `operation` of it; `None` when it is missing or the operation is impossible.
fn unary(stack: &mut [f64], operation: impl FnOnce(f64) -> Option<f64>) -> Option<()> {
    let top = stack.last_mut()?;
    *top = operation(*top)?;
    Some(())
}

fn call(stack: &mut Vec<f64>, function: Function, random: &mut impl PolyRandom) -> Option<()> {
    match function {
        Function::Modulo => binary(stack, |left, right| (right != 0.0).then(|| left % right)),
        Function::Root => unary(stack, |value| (value >= 0.0).then(|| value.sqrt())),
        Function::Cos => unary(stack, |value| Some(value.cos())),
        Function::Sin => unary(stack, |value| Some(value.sin())),
        Function::Sign => unary(stack, |value| Some(if value == 0.0 { 0.0 } else if value < 0.0 { -1.0 } else { 1.0 })),
        Function::Tan => unary(stack, |value| (value.cos() != 0.0).then(|| value.tan())),
        Function::Cosecant => unary(stack, |value| (value.sin() != 0.0).then(|| 1.0 / value.sin())),
        Function::Secant => unary(stack, |value| (value.cos() != 0.0).then(|| 1.0 / value.cos())),
        Function::Cotangent => unary(stack, |value| (value.sin() != 0.0).then(|| value.cos() / value.sin())),
        Function::NaturalLog => unary(stack, |value| (value > 0.0).then(|| value.ln())),
        Function::Log10 => unary(stack, |value| (value > 0.0).then(|| value.log10())),
        Function::Abs => unary(stack, |value| Some(value.abs())),
        Function::Floor => unary(stack, |value| Some(value.floor())),
        // log(base, value)
        Function::Log => binary(stack, |base, value| (value > 0.0 && base > 0.0 && base != 1.0).then(|| value.ln() / base.ln())),
        Function::Min => binary(stack, |left, right| Some(if left < right { left } else { right })),
        Function::Max => binary(stack, |left, right| Some(if left > right { left } else { right })),
        Function::IntegerRandom => binary(stack, |start, end| {
            // Inclusive range, rounded like the original.
            let first = (start + 0.5) as i32;
            let span = (end - start + 0.5) as i32 + 1;
            Some(f64::from((random.unit() * f64::from(span) + f64::from(first)) as i32))
        }),
        Function::FloatRandom => binary(stack, |start, end| Some(random.unit() * (end - start) + start)),
    }
}

/// Recursive descent parser producing the postfix program (port of the original `lexan` / `expr` / `term` / ...).
struct Parser<'a> {
    source: &'a [u8],
    position: usize,
    look_ahead: Token,
    /// Value of the most recent number token.
    number: f64,
    /// Symbol index of the most recent name token.
    symbol: usize,
    failed: bool,
    poly: &'a mut Poly,
}

impl Parser<'_> {
    fn error(&mut self) {
        self.failed = true;
    }

    fn emit(&mut self, instruction: Instruction) {
        self.poly.program.push(instruction);
    }

    fn next_token(&mut self) -> Token {
        while self.position < self.source.len() {
            let character = self.source[self.position];
            if character == b' ' || character == b'\t' {
                self.position += 1;
            } else if character.is_ascii_digit() {
                return self.number_token();
            } else if character.is_ascii_alphabetic() {
                return self.name_token();
            } else {
                self.position += 1;
                return Token::Character(character);
            }
        }
        Token::End
    }

    fn number_token(&mut self) -> Token {
        // The integer part was an `int` in the original and wrapped on overflow.
        let mut integer: i32 = 0;
        while self.position < self.source.len() && self.source[self.position].is_ascii_digit() {
            integer = integer.wrapping_mul(10).wrapping_add(i32::from(self.source[self.position] - b'0'));
            self.position += 1;
        }
        let mut fraction = 0.0;
        if self.position < self.source.len() && self.source[self.position] == b'.' {
            self.position += 1;
            let mut scale = 0.1;
            while self.position < self.source.len() && self.source[self.position].is_ascii_digit() {
                fraction += scale * f64::from(self.source[self.position] - b'0');
                scale *= 0.1;
                self.position += 1;
            }
        }
        self.number = fraction + f64::from(integer);
        Token::Number
    }

    fn name_token(&mut self) -> Token {
        let start = self.position;
        while self.position < self.source.len() && self.source[self.position].is_ascii_alphabetic() {
            self.position += 1;
        }
        let name = String::from_utf8_lossy(&self.source[start..self.position]).into_owned();
        let symbol = match self.poly.names.get(&name) {
            Some(symbol) => *symbol,
            None => {
                let index = self.poly.values.len();
                self.poly.values.push(0.0);
                self.poly.names.insert(name, Symbol::Variable(index));
                Symbol::Variable(index)
            }
        };
        match symbol {
            Symbol::Function(function) => Token::Function(function),
            Symbol::Variable(index) => {
                self.symbol = index;
                Token::Symbol(index)
            }
        }
    }

    fn advance_over(&mut self, expected: Token) {
        if self.look_ahead == expected {
            self.look_ahead = self.next_token();
        } else {
            self.error();
        }
    }

    /// `expression = [sign] term { (+|-) term }`; a leading sign reads as "0 +/- ...".
    fn expression(&mut self) {
        if matches!(self.look_ahead, Token::Character(b'+' | b'-')) {
            // Give the sign back to the lexer and pretend a zero came first.
            self.position -= 1;
            self.look_ahead = Token::Number;
            self.number = 0.0;
        }
        self.term();
        while !self.failed {
            match self.look_ahead {
                Token::Character(operator @ (b'+' | b'-')) => {
                    self.advance_over(Token::Character(operator));
                    self.term();
                    self.emit(if operator == b'+' { Instruction::Add } else { Instruction::Subtract });
                }
                Token::End | Token::Character(b')' | b',') => return,
                _ => {
                    self.error();
                    return;
                }
            }
        }
    }

    /// `term = factor { (*|/|%) factor }`
    fn term(&mut self) {
        self.factor();
        while !self.failed {
            let Token::Character(operator @ (b'*' | b'/' | b'%')) = self.look_ahead else { return };
            self.advance_over(Token::Character(operator));
            self.factor();
            self.emit(match operator {
                b'*' => Instruction::Multiply,
                b'/' => Instruction::Divide,
                _ => Instruction::Call(Function::Modulo),
            });
        }
    }

    /// `factor = primary { ^ primary }` (left associative).
    fn factor(&mut self) {
        self.primary();
        while !self.failed {
            let Token::Character(b'^') = self.look_ahead else { return };
            self.advance_over(Token::Character(b'^'));
            self.primary();
            self.emit(Instruction::Power);
        }
    }

    fn primary(&mut self) {
        match self.look_ahead {
            Token::Character(b'(') => {
                self.advance_over(Token::Character(b'('));
                self.expression();
                self.advance_over(Token::Character(b')'));
            }
            Token::Number => {
                self.emit(Instruction::Number(self.number));
                self.advance_over(Token::Number);
            }
            Token::Symbol(index) => {
                self.emit(Instruction::Variable(index));
                self.advance_over(Token::Symbol(index));
            }
            Token::Function(function) => {
                self.advance_over(Token::Function(function));
                self.advance_over(Token::Character(b'('));
                self.expression();
                if function.takes_two_arguments() {
                    self.advance_over(Token::Character(b','));
                    self.expression();
                }
                self.advance_over(Token::Character(b')'));
                self.emit(Instruction::Call(function));
            }
            // An operand missing at the very end is accepted by the original (and read garbage when evaluated).
            Token::End => {}
            Token::Character(_) => self.error(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/poly/lib.rs"]
mod tests;
