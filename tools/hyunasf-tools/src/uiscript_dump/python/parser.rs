//! Recursive descent parser: tokens -> [`syntax`](super::syntax) tree (counterpart of `ast.parse`).
//!
//! Covers the Python 3 grammar the layout scripts use: simple and compound statements (`if` / `while` / `for` /
//! `def` / `try`), imports, assignments (chained, augmented, tuple targets), every expression precedence level,
//! displays, comprehensions, lambdas, calls with keywords and slices. Constructs the scripts never use (`class`,
//! decorators, `with`, `yield`, f-strings) are rejected as `NotImplementedError`, so they are not mistaken for Python 2
//! syntax.
//!
//! Node locations follow CPython's PEG parser: a node spans from the first to the last token its rule consumed, so
//! `(a + b) * c` starts at the parenthesis while the parenthesised `a + b` keeps its own inner span.

use super::syntax::{
    BinaryOperator, CallArgument, CompareOperator, Comprehension, Constant, ExceptHandler, Expression, ExpressionKind, ImportedName, Location, Parameters,
    Statement, StatementKind, SyntaxProblem, UnaryOperator,
};
use super::tokenizer::{KEYWORDS, Token, TokenKind, tokenize};

/// Parses a whole module.
pub fn parse_module(source: &str) -> Result<Vec<Statement>, SyntaxProblem> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, position: 0 };
    let mut statements = Vec::new();
    while !matches!(parser.current().kind, TokenKind::EndOfFile) {
        if matches!(parser.current().kind, TokenKind::Indent) {
            return Err(SyntaxProblem::indentation("unexpected indent", parser.current().location.line));
        }
        statements.extend(parser.statement()?);
    }
    Ok(statements)
}

type ParseResult<T> = Result<T, SyntaxProblem>;

struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

fn unsupported(what: &str, line: u32) -> SyntaxProblem {
    SyntaxProblem { type_name: "NotImplementedError", message: format!("desteklenmeyen Python yapısı: {what}"), line }
}

impl Parser {
    fn current(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn peek(&self, offset: usize) -> &Token {
        &self.tokens[(self.position + offset).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position].clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn at_operator(&self, symbol: &str) -> bool {
        self.current().is_operator(symbol)
    }

    fn at_keyword(&self, word: &str) -> bool {
        self.current().is_name(word)
    }

    fn accept_operator(&mut self, symbol: &str) -> bool {
        if self.at_operator(symbol) {
            self.advance();
            return true;
        }
        false
    }

    fn accept_keyword(&mut self, word: &str) -> bool {
        if self.at_keyword(word) {
            self.advance();
            return true;
        }
        false
    }

    fn error_here(&self) -> SyntaxProblem {
        let token = self.current();
        match token.kind {
            TokenKind::Indent => SyntaxProblem::indentation("unexpected indent", token.location.line),
            TokenKind::EndOfFile => SyntaxProblem::syntax("invalid syntax", token.location.line),
            _ => SyntaxProblem::syntax("invalid syntax", token.location.line),
        }
    }

    fn expect_operator(&mut self, symbol: &str) -> ParseResult<Token> {
        if self.at_operator(symbol) {
            return Ok(self.advance());
        }
        if symbol == ":" {
            return Err(SyntaxProblem::syntax("expected ':'", self.current().location.line));
        }
        Err(self.error_here())
    }

    fn expect_keyword(&mut self, word: &str) -> ParseResult<()> {
        if self.accept_keyword(word) {
            return Ok(());
        }
        Err(self.error_here())
    }

    fn identifier(&mut self) -> ParseResult<String> {
        match &self.current().kind {
            TokenKind::Name(name) if !KEYWORDS.contains(&name.as_str()) => {
                let name = name.clone();
                self.advance();
                Ok(name)
            }
            _ => Err(self.error_here()),
        }
    }

    /// Location from the token at `start_index` to the last consumed token.
    fn span_from(&self, start_index: usize) -> Location {
        let first = &self.tokens[start_index].location;
        let last_index = self.position.saturating_sub(1).max(start_index);
        Location { line: first.line, start: first.start, end: self.tokens[last_index].location.end }
    }

    fn node(&self, kind: ExpressionKind, start_index: usize) -> Expression {
        Expression { kind, location: self.span_from(start_index) }
    }

    // -- statements ---------------------------------------------------------------------------------------------

    fn statement(&mut self) -> ParseResult<Vec<Statement>> {
        let line = self.current().location.line;
        let keyword = match &self.current().kind {
            TokenKind::Name(name) => name.clone(),
            _ => String::new(),
        };
        match keyword.as_str() {
            "if" => Ok(vec![self.if_statement()?]),
            "while" => {
                self.advance();
                let test = self.named_expression()?;
                let body = self.block("while", line)?;
                let otherwise = self.else_block()?;
                Ok(vec![Statement { kind: StatementKind::While { test, body, otherwise }, line }])
            }
            "for" => {
                self.advance();
                let target = self.target_list()?;
                self.expect_keyword("in")?;
                let iterable = self.expression_list()?;
                let body = self.block("for", line)?;
                let otherwise = self.else_block()?;
                Ok(vec![Statement { kind: StatementKind::For { target, iterable, body, otherwise }, line }])
            }
            "def" => {
                self.advance();
                let name = self.identifier()?;
                self.expect_operator("(")?;
                let parameters = self.parameters(")")?;
                self.expect_operator(")")?;
                if self.accept_operator("->") {
                    self.expression()?;
                }
                let body = self.block("function definition", line)?;
                Ok(vec![Statement { kind: StatementKind::FunctionDefinition { name, parameters, body }, line }])
            }
            "try" => Ok(vec![self.try_statement()?]),
            "class" => Err(unsupported("class", line)),
            "with" => Err(unsupported("with", line)),
            "async" => Err(unsupported("async", line)),
            _ if self.at_operator("@") => Err(unsupported("decorator", line)),
            _ => self.simple_statements(),
        }
    }

    fn if_statement(&mut self) -> ParseResult<Statement> {
        let line = self.current().location.line;
        let keyword = if self.at_keyword("elif") { "elif" } else { "if" };
        self.advance();
        let test = self.named_expression()?;
        let body = self.block(keyword, line)?;
        let otherwise = if self.at_keyword("elif") { vec![self.if_statement()?] } else { self.else_block()? };
        Ok(Statement { kind: StatementKind::If { test, body, otherwise }, line })
    }

    fn else_block(&mut self) -> ParseResult<Vec<Statement>> {
        if self.at_keyword("else") {
            let line = self.current().location.line;
            self.advance();
            return self.block("else", line);
        }
        Ok(Vec::new())
    }

    fn try_statement(&mut self) -> ParseResult<Statement> {
        let line = self.current().location.line;
        self.advance();
        let body = self.block("try", line)?;
        let mut handlers = Vec::new();
        while self.at_keyword("except") {
            let handler_line = self.current().location.line;
            self.advance();
            let mut types = None;
            let mut name = None;
            if !self.at_operator(":") {
                types = Some(self.expression()?);
                if self.accept_keyword("as") {
                    name = Some(self.identifier()?);
                } else if self.at_operator(",") {
                    return Err(SyntaxProblem::syntax("multiple exception types must be parenthesized", handler_line));
                }
            }
            let handler_body = self.block("except", handler_line)?;
            handlers.push(ExceptHandler { types, name, body: handler_body, line: handler_line });
        }
        let otherwise = if handlers.is_empty() { Vec::new() } else { self.else_block()? };
        let mut finally = Vec::new();
        if self.at_keyword("finally") {
            let finally_line = self.current().location.line;
            self.advance();
            finally = self.block("finally", finally_line)?;
        }
        if handlers.is_empty() && finally.is_empty() {
            return Err(SyntaxProblem::syntax("expected 'except' or 'finally' block", self.current().location.line));
        }
        Ok(Statement { kind: StatementKind::Try { body, handlers, otherwise, finally }, line })
    }

    /// `: simple statements` on the same line, or NEWLINE INDENT statements DEDENT.
    fn block(&mut self, owner: &str, owner_line: u32) -> ParseResult<Vec<Statement>> {
        self.expect_operator(":")?;
        if !matches!(self.current().kind, TokenKind::Newline) {
            return self.simple_statements();
        }
        self.advance();
        if !matches!(self.current().kind, TokenKind::Indent) {
            let what = match owner {
                "if" | "elif" | "while" | "for" | "try" | "except" | "finally" | "else" => format!("'{owner}' statement"),
                other => other.to_string(),
            };
            return Err(SyntaxProblem::indentation(format!("expected an indented block after {what} on line {owner_line}"), self.current().location.line));
        }
        self.advance();
        let mut statements = Vec::new();
        while !matches!(self.current().kind, TokenKind::Dedent | TokenKind::EndOfFile) {
            if matches!(self.current().kind, TokenKind::Indent) {
                return Err(SyntaxProblem::indentation("unexpected indent", self.current().location.line));
            }
            statements.extend(self.statement()?);
        }
        if matches!(self.current().kind, TokenKind::Dedent) {
            self.advance();
        }
        Ok(statements)
    }

    fn simple_statements(&mut self) -> ParseResult<Vec<Statement>> {
        let mut statements = vec![self.simple_statement()?];
        while self.accept_operator(";") {
            if matches!(self.current().kind, TokenKind::Newline) {
                break;
            }
            statements.push(self.simple_statement()?);
        }
        if !matches!(self.current().kind, TokenKind::Newline) {
            return Err(self.error_here());
        }
        self.advance();
        Ok(statements)
    }

    fn simple_statement(&mut self) -> ParseResult<Statement> {
        let line = self.current().location.line;
        let keyword = match &self.current().kind {
            TokenKind::Name(name) => name.clone(),
            _ => String::new(),
        };
        let kind = match keyword.as_str() {
            "pass" => {
                self.advance();
                StatementKind::Pass
            }
            "break" => {
                self.advance();
                StatementKind::Break
            }
            "continue" => {
                self.advance();
                StatementKind::Continue
            }
            "return" => {
                self.advance();
                StatementKind::Return(if self.at_statement_end() { None } else { Some(self.expression_list()?) })
            }
            "global" | "nonlocal" => {
                self.advance();
                let mut names = vec![self.identifier()?];
                while self.accept_operator(",") {
                    names.push(self.identifier()?);
                }
                if keyword == "global" { StatementKind::Global(names) } else { StatementKind::Nonlocal(names) }
            }
            "import" => {
                self.advance();
                let mut names = vec![self.imported_name(true)?];
                while self.accept_operator(",") {
                    names.push(self.imported_name(true)?);
                }
                StatementKind::Import(names)
            }
            "from" => {
                self.advance();
                let mut module = String::new();
                while self.at_operator(".") || self.at_operator("...") {
                    module.push_str(if self.at_operator(".") { "." } else { "..." });
                    self.advance();
                }
                if !self.at_keyword("import") {
                    module.push_str(&self.dotted_name()?);
                }
                self.expect_keyword("import")?;
                let names = if self.accept_operator("*") {
                    vec![ImportedName { name: "*".to_string(), alias: None }]
                } else {
                    let parenthesised = self.accept_operator("(");
                    let mut names = vec![self.imported_name(false)?];
                    while self.accept_operator(",") {
                        if parenthesised && self.at_operator(")") {
                            break;
                        }
                        names.push(self.imported_name(false)?);
                    }
                    if parenthesised {
                        self.expect_operator(")")?;
                    }
                    names
                };
                StatementKind::ImportFrom { module, names }
            }
            "raise" => {
                self.advance();
                let exception = if self.at_statement_end() { None } else { Some(self.expression()?) };
                if self.accept_keyword("from") {
                    self.expression()?;
                }
                StatementKind::Raise(exception)
            }
            "del" => {
                self.advance();
                let mut targets = vec![self.bitwise_or()?];
                while self.accept_operator(",") {
                    if self.at_statement_end() {
                        break;
                    }
                    targets.push(self.bitwise_or()?);
                }
                StatementKind::Delete(targets)
            }
            "assert" => {
                self.advance();
                let test = self.expression()?;
                let message = if self.accept_operator(",") { Some(self.expression()?) } else { None };
                StatementKind::Assert { test, message }
            }
            "yield" => return Err(unsupported("yield", line)),
            _ => self.expression_statement()?,
        };
        Ok(Statement { kind, line })
    }

    fn at_statement_end(&self) -> bool {
        matches!(self.current().kind, TokenKind::Newline | TokenKind::EndOfFile) || self.at_operator(";")
    }

    fn dotted_name(&mut self) -> ParseResult<String> {
        let mut name = self.identifier()?;
        while self.accept_operator(".") {
            name.push('.');
            name.push_str(&self.identifier()?);
        }
        Ok(name)
    }

    fn imported_name(&mut self, dotted: bool) -> ParseResult<ImportedName> {
        let name = if dotted { self.dotted_name()? } else { self.identifier()? };
        let alias = if self.accept_keyword("as") { Some(self.identifier()?) } else { None };
        Ok(ImportedName { name, alias })
    }

    fn expression_statement(&mut self) -> ParseResult<StatementKind> {
        let first = self.star_expression_list()?;
        if let Some(operator) = self.augmented_operator() {
            let line = self.current().location.line;
            self.advance();
            check_target(&first, false, line)?;
            let value = self.expression_list()?;
            return Ok(StatementKind::AugmentedAssign { target: first, operator, value });
        }
        if !self.at_operator("=") {
            return Ok(StatementKind::Expression(first));
        }
        let mut targets = vec![first];
        while self.at_operator("=") {
            let line = self.current().location.line;
            self.advance();
            check_target(targets.last().expect("not empty"), true, line)?;
            targets.push(self.star_expression_list()?);
        }
        let value = targets.pop().expect("at least two parts");
        Ok(StatementKind::Assign { targets, value })
    }

    fn augmented_operator(&self) -> Option<BinaryOperator> {
        let TokenKind::Operator(symbol) = self.current().kind else { return None };
        Some(match symbol {
            "+=" => BinaryOperator::Add,
            "-=" => BinaryOperator::Subtract,
            "*=" => BinaryOperator::Multiply,
            "/=" => BinaryOperator::Divide,
            "//=" => BinaryOperator::FloorDivide,
            "%=" => BinaryOperator::Modulo,
            "**=" => BinaryOperator::Power,
            "<<=" => BinaryOperator::LeftShift,
            ">>=" => BinaryOperator::RightShift,
            "&=" => BinaryOperator::BitAnd,
            "^=" => BinaryOperator::BitXor,
            "|=" => BinaryOperator::BitOr,
            _ => return None,
        })
    }

    // -- expressions ----------------------------------------------------------------------------------------

    /// `a, *b, c` (assignment sides and expression statements).
    fn star_expression_list(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let first = self.star_expression()?;
        if !self.at_operator(",") {
            return Ok(first);
        }
        let mut elements = vec![first];
        while self.accept_operator(",") {
            if self.at_expression_end() {
                break;
            }
            elements.push(self.star_expression()?);
        }
        Ok(self.node(ExpressionKind::Tuple(elements), start))
    }

    fn star_expression(&mut self) -> ParseResult<Expression> {
        if self.at_operator("*") {
            let start = self.position;
            self.advance();
            let value = self.bitwise_or()?;
            return Ok(self.node(ExpressionKind::Starred(Box::new(value)), start));
        }
        self.expression()
    }

    fn at_expression_end(&self) -> bool {
        matches!(self.current().kind, TokenKind::Newline | TokenKind::EndOfFile)
            || [")", "]", "}", "=", ";", ":"].iter().any(|symbol| self.at_operator(symbol))
            || self.augmented_operator().is_some()
            || self.at_keyword("in")
    }

    /// `a, b` without starred elements (return values, `for` iterables, augmented values).
    fn expression_list(&mut self) -> ParseResult<Expression> {
        self.star_expression_list()
    }

    /// The target of a `for` / comprehension: `a`, `a, b`, `(a, b)`.
    fn target_list(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let first = self.star_target()?;
        if !self.at_operator(",") {
            check_target(&first, false, first.location.line)?;
            return Ok(first);
        }
        let mut elements = vec![first];
        while self.accept_operator(",") {
            if self.at_keyword("in") || self.at_operator("=") {
                break;
            }
            elements.push(self.star_target()?);
        }
        let tuple = self.node(ExpressionKind::Tuple(elements), start);
        check_target(&tuple, false, tuple.location.line)?;
        Ok(tuple)
    }

    fn star_target(&mut self) -> ParseResult<Expression> {
        if self.at_operator("*") {
            let start = self.position;
            self.advance();
            let value = self.bitwise_or()?;
            return Ok(self.node(ExpressionKind::Starred(Box::new(value)), start));
        }
        self.bitwise_or()
    }

    fn named_expression(&mut self) -> ParseResult<Expression> {
        let expression = self.expression()?;
        if self.at_operator(":=") {
            return Err(unsupported(":=", self.current().location.line));
        }
        Ok(expression)
    }

    /// `test`: conditional expression or lambda.
    fn expression(&mut self) -> ParseResult<Expression> {
        if self.at_keyword("lambda") {
            return self.lambda();
        }
        let start = self.position;
        let body = self.disjunction()?;
        if self.at_keyword("if") {
            self.advance();
            let test = self.disjunction()?;
            self.expect_keyword("else")?;
            let otherwise = self.expression()?;
            return Ok(self.node(ExpressionKind::Conditional { test: Box::new(test), body: Box::new(body), otherwise: Box::new(otherwise) }, start));
        }
        Ok(body)
    }

    fn expression_without_conditional(&mut self) -> ParseResult<Expression> {
        if self.at_keyword("lambda") {
            return self.lambda();
        }
        self.disjunction()
    }

    fn lambda(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        self.advance();
        let parameters = self.parameters(":")?;
        self.expect_operator(":")?;
        let body = self.expression()?;
        Ok(self.node(ExpressionKind::Lambda { parameters: Box::new(parameters), body: Box::new(body) }, start))
    }

    /// Parameter list up to (not including) `closing`.
    fn parameters(&mut self, closing: &str) -> ParseResult<Parameters> {
        let mut parameters = Parameters::default();
        while !self.at_operator(closing) {
            let line = self.current().location.line;
            if self.accept_operator("**") {
                parameters.keywords = Some(self.identifier()?);
            } else if self.accept_operator("*") {
                parameters.variadic = Some(self.identifier()?);
            } else {
                if parameters.variadic.is_some() || parameters.keywords.is_some() {
                    return Err(unsupported("keyword-only parameter", line));
                }
                let name = self.identifier()?;
                if closing == ")" && self.accept_operator(":") {
                    self.expression()?;
                }
                if self.accept_operator("=") {
                    parameters.defaults.push(self.expression()?);
                } else if !parameters.defaults.is_empty() {
                    return Err(SyntaxProblem::syntax("parameter without a default follows parameter with a default", line));
                }
                parameters.names.push(name);
            }
            if !self.accept_operator(",") {
                break;
            }
        }
        Ok(parameters)
    }

    fn disjunction(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let first = self.conjunction()?;
        if !self.at_keyword("or") {
            return Ok(first);
        }
        let mut values = vec![first];
        while self.accept_keyword("or") {
            values.push(self.conjunction()?);
        }
        Ok(self.node(ExpressionKind::Boolean { is_and: false, values }, start))
    }

    fn conjunction(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let first = self.inversion()?;
        if !self.at_keyword("and") {
            return Ok(first);
        }
        let mut values = vec![first];
        while self.accept_keyword("and") {
            values.push(self.inversion()?);
        }
        Ok(self.node(ExpressionKind::Boolean { is_and: true, values }, start))
    }

    fn inversion(&mut self) -> ParseResult<Expression> {
        if self.at_keyword("not") {
            let start = self.position;
            self.advance();
            let operand = self.inversion()?;
            return Ok(self.node(ExpressionKind::Unary { operator: UnaryOperator::Not, operand: Box::new(operand) }, start));
        }
        self.comparison()
    }

    fn comparison_operator(&mut self) -> Option<CompareOperator> {
        let operator = match &self.current().kind {
            TokenKind::Operator("==") => CompareOperator::Equal,
            TokenKind::Operator("!=") => CompareOperator::NotEqual,
            TokenKind::Operator("<") => CompareOperator::Less,
            TokenKind::Operator("<=") => CompareOperator::LessOrEqual,
            TokenKind::Operator(">") => CompareOperator::Greater,
            TokenKind::Operator(">=") => CompareOperator::GreaterOrEqual,
            TokenKind::Name(name) if name == "in" => CompareOperator::In,
            TokenKind::Name(name) if name == "not" && self.peek(1).is_name("in") => {
                self.advance();
                CompareOperator::NotIn
            }
            TokenKind::Name(name) if name == "is" => {
                if self.peek(1).is_name("not") {
                    self.advance();
                    CompareOperator::IsNot
                } else {
                    CompareOperator::Is
                }
            }
            _ => return None,
        };
        self.advance();
        Some(operator)
    }

    fn comparison(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let left = self.bitwise_or()?;
        let mut comparisons = Vec::new();
        while let Some(operator) = self.comparison_operator() {
            comparisons.push((operator, self.bitwise_or()?));
        }
        if comparisons.is_empty() {
            return Ok(left);
        }
        Ok(self.node(ExpressionKind::Compare { left: Box::new(left), comparisons }, start))
    }

    /// One left-associative binary precedence level.
    fn binary_level(&mut self, operators: &[(&str, BinaryOperator)], next: fn(&mut Self) -> ParseResult<Expression>) -> ParseResult<Expression> {
        let start = self.position;
        let mut left = next(self)?;
        loop {
            let Some((_, operator)) = operators.iter().find(|(symbol, _)| self.at_operator(symbol)) else { return Ok(left) };
            self.advance();
            let right = next(self)?;
            left = self.node(ExpressionKind::Binary { operator: *operator, left: Box::new(left), right: Box::new(right) }, start);
        }
    }

    fn bitwise_or(&mut self) -> ParseResult<Expression> {
        self.binary_level(&[("|", BinaryOperator::BitOr)], Self::bitwise_xor)
    }

    fn bitwise_xor(&mut self) -> ParseResult<Expression> {
        self.binary_level(&[("^", BinaryOperator::BitXor)], Self::bitwise_and)
    }

    fn bitwise_and(&mut self) -> ParseResult<Expression> {
        self.binary_level(&[("&", BinaryOperator::BitAnd)], Self::shift)
    }

    fn shift(&mut self) -> ParseResult<Expression> {
        self.binary_level(&[("<<", BinaryOperator::LeftShift), (">>", BinaryOperator::RightShift)], Self::sum)
    }

    fn sum(&mut self) -> ParseResult<Expression> {
        self.binary_level(&[("+", BinaryOperator::Add), ("-", BinaryOperator::Subtract)], Self::term)
    }

    fn term(&mut self) -> ParseResult<Expression> {
        self.binary_level(
            &[("*", BinaryOperator::Multiply), ("/", BinaryOperator::Divide), ("//", BinaryOperator::FloorDivide), ("%", BinaryOperator::Modulo)],
            Self::factor,
        )
    }

    fn factor(&mut self) -> ParseResult<Expression> {
        let operator = if self.at_operator("-") {
            Some(UnaryOperator::Negative)
        } else if self.at_operator("+") {
            Some(UnaryOperator::Positive)
        } else if self.at_operator("~") {
            Some(UnaryOperator::Invert)
        } else {
            None
        };
        if let Some(operator) = operator {
            let start = self.position;
            self.advance();
            let operand = self.factor()?;
            return Ok(self.node(ExpressionKind::Unary { operator, operand: Box::new(operand) }, start));
        }
        self.power()
    }

    fn power(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let base = self.primary()?;
        if self.accept_operator("**") {
            let exponent = self.factor()?;
            return Ok(self.node(ExpressionKind::Binary { operator: BinaryOperator::Power, left: Box::new(base), right: Box::new(exponent) }, start));
        }
        Ok(base)
    }

    fn primary(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let mut value = self.atom()?;
        loop {
            if self.accept_operator(".") {
                let name = self.attribute_name()?;
                value = self.node(ExpressionKind::Attribute { owner: Box::new(value), name }, start);
            } else if self.accept_operator("(") {
                let arguments = self.call_arguments()?;
                self.expect_operator(")")?;
                value = self.node(ExpressionKind::Call { function: Box::new(value), arguments }, start);
            } else if self.accept_operator("[") {
                let index = self.subscript()?;
                self.expect_operator("]")?;
                value = self.node(ExpressionKind::Subscript { owner: Box::new(value), index: Box::new(index) }, start);
            } else {
                return Ok(value);
            }
        }
    }

    /// Attribute names may be keywords only in the sense CPython allows: none. But names like `print` are plain names.
    fn attribute_name(&mut self) -> ParseResult<String> {
        self.identifier()
    }

    fn call_arguments(&mut self) -> ParseResult<Vec<CallArgument>> {
        let mut arguments = Vec::new();
        while !self.at_operator(")") {
            let start = self.position;
            if self.accept_operator("**") {
                arguments.push(CallArgument::UnpackedMapping(self.expression()?));
            } else if self.accept_operator("*") {
                arguments.push(CallArgument::Unpacked(self.expression()?));
            } else if matches!(self.current().kind, TokenKind::Name(_)) && self.peek(1).is_operator("=") {
                let name = self.identifier()?;
                self.advance();
                arguments.push(CallArgument::Keyword(name, self.expression()?));
            } else {
                let value = self.expression()?;
                if self.at_keyword("for") {
                    // A generator expression as the only argument: its span covers the call's parentheses' inside.
                    let clauses = self.comprehension_clauses()?;
                    let generator = self.node(ExpressionKind::Comprehension { element: Box::new(value), clauses }, start);
                    arguments.push(CallArgument::Positional(generator));
                } else {
                    arguments.push(CallArgument::Positional(value));
                }
            }
            if !self.accept_operator(",") {
                break;
            }
        }
        Ok(arguments)
    }

    fn subscript(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let first = self.slice_item()?;
        if !self.at_operator(",") {
            return Ok(first);
        }
        let mut elements = vec![first];
        while self.accept_operator(",") {
            if self.at_operator("]") {
                break;
            }
            elements.push(self.slice_item()?);
        }
        Ok(self.node(ExpressionKind::Tuple(elements), start))
    }

    fn slice_item(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let lower = if self.at_operator(":") { None } else { Some(Box::new(self.expression()?)) };
        if !self.accept_operator(":") {
            return Ok(*lower.expect("an expression when there is no colon"));
        }
        let ends_part = |parser: &Self| parser.at_operator(":") || parser.at_operator("]") || parser.at_operator(",");
        let upper = if ends_part(self) { None } else { Some(Box::new(self.expression()?)) };
        let mut step = None;
        if self.accept_operator(":") && !ends_part(self) {
            step = Some(Box::new(self.expression()?));
        }
        Ok(self.node(ExpressionKind::Slice { lower, upper, step }, start))
    }

    fn comprehension_clauses(&mut self) -> ParseResult<Vec<Comprehension>> {
        let mut clauses = Vec::new();
        while self.accept_keyword("for") {
            let target = self.target_list()?;
            self.expect_keyword("in")?;
            let iterable = self.disjunction()?;
            let mut conditions = Vec::new();
            while self.accept_keyword("if") {
                conditions.push(self.expression_without_conditional()?);
            }
            clauses.push(Comprehension { target, iterable, conditions });
        }
        Ok(clauses)
    }

    fn atom(&mut self) -> ParseResult<Expression> {
        let start = self.position;
        let token = self.current().clone();
        match &token.kind {
            TokenKind::Integer(value) => {
                self.advance();
                Ok(self.node(ExpressionKind::Constant(Constant::Integer(*value)), start))
            }
            TokenKind::Float(value) => {
                self.advance();
                Ok(self.node(ExpressionKind::Constant(Constant::Float(*value)), start))
            }
            TokenKind::Text(_) => {
                let mut text = String::new();
                while let TokenKind::Text(part) = &self.current().kind {
                    text.push_str(part);
                    self.advance();
                }
                Ok(self.node(ExpressionKind::Constant(Constant::Text(text)), start))
            }
            TokenKind::Name(name) => {
                let constant = match name.as_str() {
                    "None" => Some(Constant::None),
                    "True" => Some(Constant::Bool(true)),
                    "False" => Some(Constant::Bool(false)),
                    _ => None,
                };
                if let Some(constant) = constant {
                    self.advance();
                    return Ok(self.node(ExpressionKind::Constant(constant), start));
                }
                if name == "yield" {
                    return Err(unsupported("yield", token.location.line));
                }
                let name = self.identifier()?;
                Ok(self.node(ExpressionKind::Name(name), start))
            }
            TokenKind::Operator("...") => {
                self.advance();
                Ok(self.node(ExpressionKind::Constant(Constant::Ellipsis), start))
            }
            TokenKind::Operator("(") => self.parenthesised(start),
            TokenKind::Operator("[") => {
                self.advance();
                if self.accept_operator("]") {
                    return Ok(self.node(ExpressionKind::List(Vec::new()), start));
                }
                let first = self.star_expression()?;
                if self.at_keyword("for") {
                    let clauses = self.comprehension_clauses()?;
                    self.expect_operator("]")?;
                    return Ok(self.node(ExpressionKind::Comprehension { element: Box::new(first), clauses }, start));
                }
                let mut elements = vec![first];
                while self.accept_operator(",") {
                    if self.at_operator("]") {
                        break;
                    }
                    elements.push(self.star_expression()?);
                }
                self.expect_operator("]")?;
                Ok(self.node(ExpressionKind::List(elements), start))
            }
            TokenKind::Operator("{") => self.dictionary(start),
            TokenKind::Indent => Err(SyntaxProblem::indentation("unexpected indent", token.location.line)),
            _ => Err(self.error_here()),
        }
    }

    fn parenthesised(&mut self, start: usize) -> ParseResult<Expression> {
        self.advance();
        if self.accept_operator(")") {
            return Ok(self.node(ExpressionKind::Tuple(Vec::new()), start));
        }
        let first = self.star_expression()?;
        if self.at_keyword("for") {
            let clauses = self.comprehension_clauses()?;
            self.expect_operator(")")?;
            return Ok(self.node(ExpressionKind::Comprehension { element: Box::new(first), clauses }, start));
        }
        if self.accept_operator(")") {
            // A parenthesised expression keeps its own (inner) location.
            return Ok(first);
        }
        let mut elements = vec![first];
        while self.accept_operator(",") {
            if self.at_operator(")") {
                break;
            }
            elements.push(self.star_expression()?);
        }
        self.expect_operator(")")?;
        Ok(self.node(ExpressionKind::Tuple(elements), start))
    }

    fn dictionary(&mut self, start: usize) -> ParseResult<Expression> {
        self.advance();
        let mut entries = Vec::new();
        while !self.at_operator("}") {
            if self.accept_operator("**") {
                entries.push((None, self.bitwise_or()?));
            } else {
                let key = self.expression()?;
                if !self.at_operator(":") {
                    return Err(unsupported("set", key.location.line));
                }
                self.advance();
                let value = self.expression()?;
                if self.at_keyword("for") {
                    return Err(unsupported("dictionary comprehension", value.location.line));
                }
                entries.push((Some(key), value));
            }
            if !self.accept_operator(",") {
                break;
            }
        }
        self.expect_operator("}")?;
        Ok(self.node(ExpressionKind::Dictionary(entries), start))
    }
}

/// Rejects assignment to something that is not a target (CPython: "cannot assign to literal" ...).
fn check_target(target: &Expression, allow_starred: bool, line: u32) -> ParseResult<()> {
    match &target.kind {
        ExpressionKind::Name(_) | ExpressionKind::Attribute { .. } | ExpressionKind::Subscript { .. } => Ok(()),
        ExpressionKind::Tuple(elements) | ExpressionKind::List(elements) => elements.iter().try_for_each(|element| check_target(element, true, line)),
        ExpressionKind::Starred(inner) if allow_starred => check_target(inner, false, line),
        ExpressionKind::Constant(_) => Err(SyntaxProblem::syntax("cannot assign to literal", line)),
        ExpressionKind::Call { .. } => Err(SyntaxProblem::syntax("cannot assign to function call", line)),
        _ => Err(SyntaxProblem::syntax("cannot assign to expression", line)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_expression(source: &str) -> Expression {
        let statements = parse_module(source).expect("parses");
        match statements.into_iter().next().expect("one statement").kind {
            StatementKind::Expression(expression) => expression,
            StatementKind::Assign { value, .. } => value,
            other => panic!("unexpected statement {other:?}"),
        }
    }

    #[test]
    fn precedence_and_associativity() {
        let expression = single_expression("1 - 2 - 3 * 4\n");
        let ExpressionKind::Binary { operator: BinaryOperator::Subtract, left, right } = expression.kind else { panic!() };
        assert!(matches!(left.kind, ExpressionKind::Binary { operator: BinaryOperator::Subtract, .. }));
        assert!(matches!(right.kind, ExpressionKind::Binary { operator: BinaryOperator::Multiply, .. }));
    }

    #[test]
    fn locations_follow_cpython() {
        let source = "x = (a + b) * c\n";
        let expression = single_expression(source);
        assert_eq!(&source[expression.location.start..expression.location.end], "(a + b) * c");
        let ExpressionKind::Binary { left, .. } = expression.kind else { panic!() };
        assert_eq!(&source[left.location.start..left.location.end], "a + b");
        let tuple_source = "y = (1, 2)\n";
        let tuple = single_expression(tuple_source);
        assert_eq!(&tuple_source[tuple.location.start..tuple.location.end], "(1, 2)");
    }

    #[test]
    fn statements_and_blocks() {
        let source = "import app, ui.x as y\nfrom utils import (A, B)\ndef f(a, b=1, *rest):\n\tglobal G\n\tfor i, v in enumerate(a):\n\t\tif v: return i\n\treturn [x for x in a if x]\ntry:\n    pass\nexcept (KeyError, ValueError) as error:\n    pass\nelse:\n    pass\n";
        let statements = parse_module(source).expect("parses");
        assert_eq!(statements.len(), 4);
        assert!(matches!(&statements[2].kind, StatementKind::FunctionDefinition { parameters, .. } if parameters.names == ["a", "b"] && parameters.variadic.as_deref() == Some("rest")));
    }

    #[test]
    fn syntax_errors() {
        assert_eq!(parse_module("window = {\n").unwrap_err().line, 1);
        assert_eq!(parse_module("print 'x'\n").unwrap_err().type_name, "SyntaxError");
        let missing_block = parse_module("if x:\npass\n").unwrap_err();
        assert_eq!(missing_block.type_name, "IndentationError");
        assert_eq!(parse_module("class A:\n    pass\n").unwrap_err().type_name, "NotImplementedError");
    }
}
