//! Recursive descent parser with variable resolution (the same grammar as the reference implementation).

use std::rc::Rc;

use crate::ast::*;
use crate::error::LuaError;
use crate::lexer::{Spanned, Token, tokenize};

/// Name of the hidden local that holds the extra arguments of a Lua 5.0 style vararg function.
const ARGUMENT_TABLE_NAME: &str = "arg";

/// Parses a chunk into the prototype of its main function.
pub fn parse_chunk(source: &[u8], chunk_name: &str) -> Result<Rc<FunctionProto>, LuaError> {
    let tokens = tokenize(source, chunk_name)?;
    let chunk_name: Rc<str> = Rc::from(chunk_name);
    let mut parser = Parser { tokens, position: 0, chunk_name: Rc::clone(&chunk_name), functions: Vec::new() };
    parser.open_function(true);
    // The main chunk is a vararg function; its `arg` slot follows the (none) parameters.
    let argument_slot = parser.new_slot();
    parser.activate_local(ARGUMENT_TABLE_NAME.into(), argument_slot);
    let body = parser.block()?;
    parser.expect(&Token::Eof)?;
    Ok(parser.close_function("main chunk".into(), 0, true, body))
}

/// Book keeping of one function while it is parsed.
struct FunctionState {
    /// Active local variables, innermost last: name and slot.
    locals: Vec<(String, usize)>,
    /// Start index in `locals` of each open block.
    block_starts: Vec<usize>,
    next_slot: usize,
    max_slots: usize,
    upvalue_names: Vec<String>,
    upvalues: Vec<UpvalueSource>,
}

struct Parser {
    tokens: Vec<Spanned>,
    position: usize,
    chunk_name: Rc<str>,
    functions: Vec<FunctionState>,
}

/// Binding powers (left, right) of the binary operators; the same numbers as the reference implementation.
fn binary_priority(token: &Token) -> Option<(BinaryOrLogic, u8, u8)> {
    Some(match token {
        Token::Or => (BinaryOrLogic::Or, 1, 1),
        Token::And => (BinaryOrLogic::And, 2, 2),
        Token::Less => (BinaryOrLogic::Op(BinaryOp::Less), 3, 3),
        Token::Greater => (BinaryOrLogic::Op(BinaryOp::Greater), 3, 3),
        Token::LessEqual => (BinaryOrLogic::Op(BinaryOp::LessEqual), 3, 3),
        Token::GreaterEqual => (BinaryOrLogic::Op(BinaryOp::GreaterEqual), 3, 3),
        Token::Equal => (BinaryOrLogic::Op(BinaryOp::Equal), 3, 3),
        Token::NotEqual => (BinaryOrLogic::Op(BinaryOp::NotEqual), 3, 3),
        Token::Concat => (BinaryOrLogic::Op(BinaryOp::Concat), 5, 4),
        Token::Plus => (BinaryOrLogic::Op(BinaryOp::Add), 6, 6),
        Token::Minus => (BinaryOrLogic::Op(BinaryOp::Sub), 6, 6),
        Token::Star => (BinaryOrLogic::Op(BinaryOp::Mul), 7, 7),
        Token::Slash => (BinaryOrLogic::Op(BinaryOp::Div), 7, 7),
        Token::Percent => (BinaryOrLogic::Op(BinaryOp::Mod), 7, 7),
        Token::Caret => (BinaryOrLogic::Op(BinaryOp::Pow), 10, 9),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
enum BinaryOrLogic {
    Op(BinaryOp),
    And,
    Or,
}

const UNARY_PRIORITY: u8 = 8;

impl Parser {
    // --- token helpers -------------------------------------------------------------------------------------

    fn current(&self) -> &Token {
        &self.tokens[self.position].token
    }

    fn line(&self) -> u32 {
        self.tokens[self.position].line
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position].token.clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn check(&self, token: &Token) -> bool {
        self.current() == token
    }

    fn accept(&mut self, token: &Token) -> bool {
        if self.check(token) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error<T>(&self, message: &str) -> Result<T, LuaError> {
        Err(LuaError::syntax(&self.chunk_name, self.line(), &format!("{message} near {}", describe(self.current()))))
    }

    fn expect(&mut self, token: &Token) -> Result<(), LuaError> {
        if self.accept(token) { Ok(()) } else { self.error(&format!("'{}' expected", describe_plain(token))) }
    }

    fn expect_name(&mut self) -> Result<String, LuaError> {
        match self.current().clone() {
            Token::Name(name) => {
                self.advance();
                Ok(name)
            }
            _ => self.error("<name> expected"),
        }
    }

    // --- scopes --------------------------------------------------------------------------------------------

    fn open_function(&mut self, _is_main: bool) {
        self.functions.push(FunctionState { locals: Vec::new(), block_starts: Vec::new(), next_slot: 0, max_slots: 0, upvalue_names: Vec::new(), upvalues: Vec::new() });
    }

    fn close_function(&mut self, name: String, parameter_count: usize, is_vararg: bool, body: Block) -> Rc<FunctionProto> {
        let state = self.functions.pop().expect("a function is open");
        Rc::new(FunctionProto { name, parameter_count, is_vararg, slot_count: state.max_slots, upvalues: state.upvalues, body, chunk_name: Rc::clone(&self.chunk_name) })
    }

    fn state(&mut self) -> &mut FunctionState {
        self.functions.last_mut().expect("a function is open")
    }

    fn open_block(&mut self) {
        let state = self.state();
        let start = state.locals.len();
        state.block_starts.push(start);
        state.block_starts.push(state.next_slot);
    }

    fn close_block(&mut self) {
        let state = self.state();
        let slot = state.block_starts.pop().expect("a block is open");
        let start = state.block_starts.pop().expect("a block is open");
        state.locals.truncate(start);
        state.next_slot = slot;
    }

    /// A new local variable in the current block; it becomes visible once `activate_local` is called.
    fn new_slot(&mut self) -> usize {
        let state = self.state();
        let slot = state.next_slot;
        state.next_slot += 1;
        state.max_slots = state.max_slots.max(state.next_slot);
        slot
    }

    fn activate_local(&mut self, name: String, slot: usize) {
        self.state().locals.push((name, slot));
    }

    /// Finds a variable: local of this function, upvalue (captured from an outer function) or global.
    fn resolve(&mut self, name: &str) -> Expr {
        let depth = self.functions.len() - 1;
        match self.resolve_in(depth, name) {
            Some(Resolved::Local(slot)) => Expr::Local(slot),
            Some(Resolved::Upvalue(index)) => Expr::Upvalue(index),
            None => Expr::Global(Rc::from(name.as_bytes())),
        }
    }

    fn resolve_in(&mut self, depth: usize, name: &str) -> Option<Resolved> {
        if let Some((_, slot)) = self.functions[depth].locals.iter().rev().find(|(local, _)| local == name) {
            return Some(Resolved::Local(*slot));
        }
        if let Some(index) = self.functions[depth].upvalue_names.iter().position(|upvalue| upvalue == name) {
            return Some(Resolved::Upvalue(index));
        }
        if depth == 0 {
            return None;
        }
        let source = match self.resolve_in(depth - 1, name)? {
            Resolved::Local(slot) => UpvalueSource::ParentLocal(slot),
            Resolved::Upvalue(index) => UpvalueSource::ParentUpvalue(index),
        };
        let state = &mut self.functions[depth];
        state.upvalue_names.push(name.to_string());
        state.upvalues.push(source);
        Some(Resolved::Upvalue(state.upvalues.len() - 1))
    }

    // --- statements ----------------------------------------------------------------------------------------

    /// Statements up to a block terminator (`end`, `else`, `elseif`, `until`, end of file).
    fn block(&mut self) -> Result<Block, LuaError> {
        let mut statements = Vec::new();
        loop {
            while self.accept(&Token::Semicolon) {}
            if matches!(self.current(), Token::End | Token::Else | Token::ElseIf | Token::Until | Token::Eof) {
                return Ok(statements);
            }
            let line = self.line();
            let (kind, is_last) = self.statement()?;
            statements.push(Statement { line, kind });
            if is_last {
                self.accept(&Token::Semicolon);
                return Ok(statements);
            }
        }
    }

    /// A block with its own scope.
    fn scoped_block(&mut self) -> Result<Block, LuaError> {
        self.open_block();
        let block = self.block();
        self.close_block();
        block
    }

    /// One statement; the flag says it has to be the last of its block (`return`, `break`).
    fn statement(&mut self) -> Result<(StatementKind, bool), LuaError> {
        let kind = match self.current().clone() {
            Token::If => self.if_statement()?,
            Token::While => {
                self.advance();
                let condition = self.expression()?;
                self.expect(&Token::Do)?;
                let body = self.scoped_block()?;
                self.expect(&Token::End)?;
                StatementKind::While { condition, body }
            }
            Token::Do => {
                self.advance();
                let body = self.scoped_block()?;
                self.expect(&Token::End)?;
                StatementKind::Do(body)
            }
            Token::For => self.for_statement()?,
            Token::Repeat => {
                self.advance();
                // The condition sees the locals of the body.
                self.open_block();
                let body = self.block();
                let body = match body {
                    Ok(body) => body,
                    Err(error) => {
                        self.close_block();
                        return Err(error);
                    }
                };
                if let Err(error) = self.expect(&Token::Until) {
                    self.close_block();
                    return Err(error);
                }
                let condition = self.expression();
                self.close_block();
                StatementKind::Repeat { body, condition: condition? }
            }
            Token::Function => self.function_statement()?,
            Token::Local => {
                self.advance();
                if self.accept(&Token::Function) {
                    let name = self.expect_name()?;
                    let slot = self.new_slot();
                    // Visible inside its own body so it can recurse.
                    self.activate_local(name.clone(), slot);
                    let function = self.function_body(name, false)?;
                    StatementKind::LocalFunction { slot, function }
                } else {
                    self.local_statement()?
                }
            }
            Token::Return => {
                self.advance();
                let values = if matches!(self.current(), Token::End | Token::Else | Token::ElseIf | Token::Until | Token::Eof | Token::Semicolon) { Vec::new() } else { self.expression_list()? };
                return Ok((StatementKind::Return(values), true));
            }
            Token::Break => {
                self.advance();
                return Ok((StatementKind::Break, true));
            }
            _ => self.expression_statement()?,
        };
        Ok((kind, false))
    }

    fn if_statement(&mut self) -> Result<StatementKind, LuaError> {
        let mut branches = Vec::new();
        let mut otherwise = None;
        // `if` and every `elseif` look the same.
        self.advance();
        loop {
            let condition = self.expression()?;
            self.expect(&Token::Then)?;
            let body = self.scoped_block()?;
            branches.push((condition, body));
            match self.current() {
                Token::ElseIf => {
                    self.advance();
                }
                Token::Else => {
                    self.advance();
                    otherwise = Some(self.scoped_block()?);
                    self.expect(&Token::End)?;
                    break;
                }
                _ => {
                    self.expect(&Token::End)?;
                    break;
                }
            }
        }
        Ok(StatementKind::If { branches, otherwise })
    }

    fn for_statement(&mut self) -> Result<StatementKind, LuaError> {
        self.advance();
        let first_name = self.expect_name()?;
        if self.check(&Token::Assign) {
            self.advance();
            let start = self.expression()?;
            self.expect(&Token::Comma)?;
            let limit = self.expression()?;
            let step = if self.accept(&Token::Comma) { Some(self.expression()?) } else { None };
            self.expect(&Token::Do)?;
            self.open_block();
            let slot = self.new_slot();
            self.activate_local(first_name, slot);
            let body = self.block();
            self.close_block();
            let body = body?;
            self.expect(&Token::End)?;
            return Ok(StatementKind::NumericFor { slot, start, limit, step, body });
        }
        let mut names = vec![first_name];
        while self.accept(&Token::Comma) {
            names.push(self.expect_name()?);
        }
        self.expect(&Token::In)?;
        let values = self.expression_list()?;
        self.expect(&Token::Do)?;
        self.open_block();
        let slots: Vec<usize> = names.iter().map(|_| self.new_slot()).collect();
        for (name, slot) in names.into_iter().zip(&slots) {
            self.activate_local(name, *slot);
        }
        let body = self.block();
        self.close_block();
        let body = body?;
        self.expect(&Token::End)?;
        Ok(StatementKind::GenericFor { slots, values, body })
    }

    /// `function a.b.c:d() ... end` is an assignment of a function value.
    fn function_statement(&mut self) -> Result<StatementKind, LuaError> {
        self.advance();
        let line = self.line();
        let first = self.expect_name()?;
        let mut full_name = first.clone();
        let mut target = self.resolve(&first);
        let mut is_method = false;
        loop {
            if self.accept(&Token::Dot) {
                let key = self.expect_name()?;
                full_name = format!("{full_name}.{key}");
                target = Expr::Index { table: Box::new(target), key: Box::new(Expr::Str(Rc::from(key.as_bytes()))), line };
            } else if self.accept(&Token::Colon) {
                let key = self.expect_name()?;
                full_name = format!("{full_name}:{key}");
                target = Expr::Index { table: Box::new(target), key: Box::new(Expr::Str(Rc::from(key.as_bytes()))), line };
                is_method = true;
                break;
            } else {
                break;
            }
        }
        let function = self.function_body(full_name, is_method)?;
        Ok(StatementKind::Assign { targets: vec![target], values: vec![Expr::Function(function)] })
    }

    fn local_statement(&mut self) -> Result<StatementKind, LuaError> {
        let mut names = vec![self.expect_name()?];
        while self.accept(&Token::Comma) {
            names.push(self.expect_name()?);
        }
        let values = if self.accept(&Token::Assign) { self.expression_list()? } else { Vec::new() };
        // The new locals are not visible in their own initializers.
        let slots: Vec<usize> = names.iter().map(|_| self.new_slot()).collect();
        for (name, slot) in names.into_iter().zip(&slots) {
            self.activate_local(name, *slot);
        }
        Ok(StatementKind::Local { slots, values })
    }

    /// An assignment or a function call.
    fn expression_statement(&mut self) -> Result<StatementKind, LuaError> {
        let first = self.suffixed_expression()?;
        if self.check(&Token::Assign) || self.check(&Token::Comma) {
            let mut targets = vec![first];
            while self.accept(&Token::Comma) {
                targets.push(self.suffixed_expression()?);
            }
            self.expect(&Token::Assign)?;
            for target in &targets {
                if !matches!(target, Expr::Local(_) | Expr::Upvalue(_) | Expr::Global(_) | Expr::Index { .. }) {
                    return self.error("syntax error");
                }
            }
            let values = self.expression_list()?;
            return Ok(StatementKind::Assign { targets, values });
        }
        if matches!(first, Expr::Call { .. } | Expr::MethodCall { .. }) {
            Ok(StatementKind::Call(first))
        } else {
            self.error("syntax error")
        }
    }

    // --- functions -----------------------------------------------------------------------------------------

    /// Parameters and body after the function name; `has_self` adds the `self` parameter of methods.
    fn function_body(&mut self, name: String, has_self: bool) -> Result<Rc<FunctionProto>, LuaError> {
        self.open_function(false);
        let mut parameter_count = 0;
        if has_self {
            let slot = self.new_slot();
            self.activate_local("self".into(), slot);
            parameter_count += 1;
        }
        self.expect(&Token::LeftParen)?;
        let mut is_vararg = false;
        if !self.check(&Token::RightParen) {
            loop {
                if self.accept(&Token::Ellipsis) {
                    is_vararg = true;
                    break;
                }
                let parameter = self.expect_name()?;
                let slot = self.new_slot();
                self.activate_local(parameter, slot);
                parameter_count += 1;
                if !self.accept(&Token::Comma) {
                    break;
                }
            }
        }
        self.expect(&Token::RightParen)?;
        if is_vararg {
            // Lua 5.0: the extra arguments are also available as the table `arg`.
            let slot = self.new_slot();
            self.activate_local(ARGUMENT_TABLE_NAME.into(), slot);
        }
        let body = self.block();
        let body = match body {
            Ok(body) => body,
            Err(error) => {
                self.functions.pop();
                return Err(error);
            }
        };
        if let Err(error) = self.expect(&Token::End) {
            self.functions.pop();
            return Err(error);
        }
        Ok(self.close_function(name, parameter_count, is_vararg, body))
    }

    // --- expressions ---------------------------------------------------------------------------------------

    fn expression_list(&mut self) -> Result<Vec<Expr>, LuaError> {
        let mut values = vec![self.expression()?];
        while self.accept(&Token::Comma) {
            values.push(self.expression()?);
        }
        Ok(values)
    }

    fn expression(&mut self) -> Result<Expr, LuaError> {
        self.sub_expression(0)
    }

    /// Operator precedence climbing: parses operators that bind tighter than `limit`.
    fn sub_expression(&mut self, limit: u8) -> Result<Expr, LuaError> {
        let line = self.line();
        let unary = match self.current() {
            Token::Not => Some(UnaryOp::Not),
            Token::Minus => Some(UnaryOp::Negate),
            Token::Hash => Some(UnaryOp::Length),
            _ => None,
        };
        let mut left = if let Some(op) = unary {
            self.advance();
            let operand = self.sub_expression(UNARY_PRIORITY)?;
            // Fold `-number` so negative literals stay literals.
            match (op, &operand) {
                (UnaryOp::Negate, Expr::Number(value)) => Expr::Number(-value),
                _ => Expr::Unary { op, operand: Box::new(operand), line },
            }
        } else {
            self.simple_expression()?
        };
        while let Some((operator, left_priority, right_priority)) = binary_priority(self.current()) {
            if left_priority <= limit {
                break;
            }
            let line = self.line();
            self.advance();
            let right = self.sub_expression(right_priority)?;
            left = match operator {
                BinaryOrLogic::And => Expr::And(Box::new(left), Box::new(right)),
                BinaryOrLogic::Or => Expr::Or(Box::new(left), Box::new(right)),
                BinaryOrLogic::Op(op) => Expr::Binary { op, left: Box::new(left), right: Box::new(right), line },
            };
        }
        Ok(left)
    }

    fn simple_expression(&mut self) -> Result<Expr, LuaError> {
        let expression = match self.current().clone() {
            Token::Number(value) => Expr::Number(value),
            Token::Str(text) => Expr::Str(Rc::from(text)),
            Token::Nil => Expr::Nil,
            Token::True => Expr::True,
            Token::False => Expr::False,
            Token::Ellipsis => {
                if !self.functions.last().is_some_and(|_| self.in_vararg_function()) {
                    return self.error("cannot use '...' outside a vararg function");
                }
                Expr::Vararg
            }
            Token::LeftBrace => return self.table_constructor(),
            Token::Function => {
                self.advance();
                return Ok(Expr::Function(self.function_body("anonymous".into(), false)?));
            }
            _ => return self.suffixed_expression(),
        };
        self.advance();
        Ok(expression)
    }

    /// Whether the innermost function declared `...` (its hidden `arg` local exists).
    fn in_vararg_function(&self) -> bool {
        self.functions.last().is_some_and(|state| state.locals.iter().any(|(name, _)| name == ARGUMENT_TABLE_NAME) || self.functions.len() == 1)
    }

    /// A name or parenthesized expression followed by any number of `.name`, `[key]`, `:method(...)` and calls.
    fn suffixed_expression(&mut self) -> Result<Expr, LuaError> {
        let mut expression = match self.current().clone() {
            Token::Name(name) => {
                self.advance();
                self.resolve(&name)
            }
            Token::LeftParen => {
                self.advance();
                let inner = self.expression()?;
                self.expect(&Token::RightParen)?;
                // Only calls and `...` need the cut; the rest already is a single value.
                if inner.is_multi_value() { Expr::Paren(Box::new(inner)) } else { inner }
            }
            _ => return self.error("unexpected symbol"),
        };
        loop {
            let line = self.line();
            match self.current() {
                Token::Dot => {
                    self.advance();
                    let key = self.expect_name()?;
                    expression = Expr::Index { table: Box::new(expression), key: Box::new(Expr::Str(Rc::from(key.as_bytes()))), line };
                }
                Token::LeftBracket => {
                    self.advance();
                    let key = self.expression()?;
                    self.expect(&Token::RightBracket)?;
                    expression = Expr::Index { table: Box::new(expression), key: Box::new(key), line };
                }
                Token::Colon => {
                    self.advance();
                    let name = self.expect_name()?;
                    let arguments = self.call_arguments()?;
                    expression = Expr::MethodCall { object: Box::new(expression), name: Rc::from(name.as_bytes()), arguments, line };
                }
                Token::LeftParen | Token::Str(_) | Token::LeftBrace => {
                    let arguments = self.call_arguments()?;
                    expression = Expr::Call { function: Box::new(expression), arguments, line };
                }
                _ => return Ok(expression),
            }
        }
    }

    fn call_arguments(&mut self) -> Result<Vec<Expr>, LuaError> {
        match self.current().clone() {
            Token::Str(text) => {
                self.advance();
                Ok(vec![Expr::Str(Rc::from(text))])
            }
            Token::LeftBrace => Ok(vec![self.table_constructor()?]),
            Token::LeftParen => {
                self.advance();
                if self.accept(&Token::RightParen) {
                    return Ok(Vec::new());
                }
                let arguments = self.expression_list()?;
                self.expect(&Token::RightParen)?;
                Ok(arguments)
            }
            _ => self.error("function arguments expected"),
        }
    }

    fn table_constructor(&mut self) -> Result<Expr, LuaError> {
        self.expect(&Token::LeftBrace)?;
        let mut items = Vec::new();
        while !self.check(&Token::RightBrace) {
            match (self.current().clone(), self.tokens.get(self.position + 1).map(|spanned| &spanned.token)) {
                (Token::Name(name), Some(Token::Assign)) => {
                    self.advance();
                    self.advance();
                    let value = self.expression()?;
                    items.push(TableItem::Keyed(Expr::Str(Rc::from(name.as_bytes())), value));
                }
                (Token::LeftBracket, _) => {
                    self.advance();
                    let key = self.expression()?;
                    self.expect(&Token::RightBracket)?;
                    self.expect(&Token::Assign)?;
                    let value = self.expression()?;
                    items.push(TableItem::Keyed(key, value));
                }
                _ => items.push(TableItem::Positional(self.expression()?)),
            }
            if !(self.accept(&Token::Comma) || self.accept(&Token::Semicolon)) {
                break;
            }
        }
        self.expect(&Token::RightBrace)?;
        Ok(Expr::Table(items))
    }
}

enum Resolved {
    Local(usize),
    Upvalue(usize),
}

fn describe(token: &Token) -> String {
    match token {
        Token::Name(name) => format!("'{name}'"),
        Token::Str(text) => format!("'{}'", String::from_utf8_lossy(text)),
        Token::Number(value) => format!("'{value}'"),
        Token::Eof => "<eof>".into(),
        other => format!("'{}'", describe_plain(other)),
    }
}

fn describe_plain(token: &Token) -> &'static str {
    match token {
        Token::And => "and",
        Token::Break => "break",
        Token::Do => "do",
        Token::Else => "else",
        Token::ElseIf => "elseif",
        Token::End => "end",
        Token::False => "false",
        Token::For => "for",
        Token::Function => "function",
        Token::If => "if",
        Token::In => "in",
        Token::Local => "local",
        Token::Nil => "nil",
        Token::Not => "not",
        Token::Or => "or",
        Token::Repeat => "repeat",
        Token::Return => "return",
        Token::Then => "then",
        Token::True => "true",
        Token::Until => "until",
        Token::While => "while",
        Token::Plus => "+",
        Token::Minus => "-",
        Token::Star => "*",
        Token::Slash => "/",
        Token::Percent => "%",
        Token::Caret => "^",
        Token::Hash => "#",
        Token::Equal => "==",
        Token::NotEqual => "~=",
        Token::LessEqual => "<=",
        Token::GreaterEqual => ">=",
        Token::Less => "<",
        Token::Greater => ">",
        Token::Assign => "=",
        Token::LeftParen => "(",
        Token::RightParen => ")",
        Token::LeftBrace => "{",
        Token::RightBrace => "}",
        Token::LeftBracket => "[",
        Token::RightBracket => "]",
        Token::Semicolon => ";",
        Token::Colon => ":",
        Token::Comma => ",",
        Token::Dot => ".",
        Token::Concat => "..",
        Token::Ellipsis => "...",
        Token::Eof => "<eof>",
        Token::Name(_) | Token::Str(_) | Token::Number(_) => "<value>",
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/lua/parser.rs"]
mod tests;
