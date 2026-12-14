//! Syntax tree of the Python subset the client's layout scripts are written in.
//!
//! Mirrors the shape of CPython's `ast` module (same node kinds and field order) for the constructs the scripts and
//! the client's `utils.py` use. Every node keeps its first line and its byte span in the source, because the dump
//! reports a condition's source text (`ast.get_source_segment`) and the line of every branch and warning.

/// Where a node is: first line (1 based) and byte range in the (fixed) source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Location {
    pub line: u32,
    pub start: usize,
    pub end: usize,
}

/// A literal constant.
#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    None,
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
    Ellipsis,
}

/// Binary operators (`ast.operator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Power,
    LeftShift,
    RightShift,
    BitAnd,
    BitXor,
    BitOr,
}

impl BinaryOperator {
    /// The operator as written in Python.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::FloorDivide => "//",
            Self::Modulo => "%",
            Self::Power => "**",
            Self::LeftShift => "<<",
            Self::RightShift => ">>",
            Self::BitAnd => "&",
            Self::BitXor => "^",
            Self::BitOr => "|",
        }
    }
}

/// Unary operators (`ast.unaryop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Negative,
    Positive,
    Invert,
    Not,
}

/// Comparison operators (`ast.cmpop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOperator {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Is,
    IsNot,
    In,
    NotIn,
}

/// One argument of a call.
#[derive(Debug, Clone, PartialEq)]
pub enum CallArgument {
    Positional(Expression),
    Keyword(String, Expression),
    /// `*values`
    Unpacked(Expression),
    /// `**mapping`
    UnpackedMapping(Expression),
}

/// One `for ... in ... if ...` clause of a comprehension.
#[derive(Debug, Clone, PartialEq)]
pub struct Comprehension {
    pub target: Expression,
    pub iterable: Expression,
    pub conditions: Vec<Expression>,
}

/// Parameters of a `def` or a `lambda`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parameters {
    /// Positional-or-keyword parameters with their default value expressions (the defaults belong to the last ones).
    pub names: Vec<String>,
    pub defaults: Vec<Expression>,
    /// `*rest`
    pub variadic: Option<String>,
    /// `**options`
    pub keywords: Option<String>,
}

/// An expression node.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Constant(Constant),
    Name(String),
    Attribute { owner: Box<Expression>, name: String },
    Subscript { owner: Box<Expression>, index: Box<Expression> },
    Slice { lower: Option<Box<Expression>>, upper: Option<Box<Expression>>, step: Option<Box<Expression>> },
    Call { function: Box<Expression>, arguments: Vec<CallArgument> },
    Binary { operator: BinaryOperator, left: Box<Expression>, right: Box<Expression> },
    Unary { operator: UnaryOperator, operand: Box<Expression> },
    /// `a and b and c` (`is_and`) or `a or b`.
    Boolean { is_and: bool, values: Vec<Expression> },
    Compare { left: Box<Expression>, comparisons: Vec<(CompareOperator, Expression)> },
    Conditional { test: Box<Expression>, body: Box<Expression>, otherwise: Box<Expression> },
    Tuple(Vec<Expression>),
    List(Vec<Expression>),
    /// Key `None` is a `**mapping` entry.
    Dictionary(Vec<(Option<Expression>, Expression)>),
    /// List comprehension, or a generator expression (evaluated eagerly; the scripts only pass them to `tuple()`).
    Comprehension { element: Box<Expression>, clauses: Vec<Comprehension> },
    Lambda { parameters: Box<Parameters>, body: Box<Expression> },
    /// `*values` inside a tuple / list display or an assignment target.
    Starred(Box<Expression>),
}

/// An `except` clause.
#[derive(Debug, Clone, PartialEq)]
pub struct ExceptHandler {
    pub types: Option<Expression>,
    pub name: Option<String>,
    pub body: Vec<Statement>,
    pub line: u32,
}

/// An imported name: `module.path` (or a name inside it for `from`), optionally `as alias`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedName {
    pub name: String,
    pub alias: Option<String>,
}

/// A statement node.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    Expression(Expression),
    /// `a = b = value`: every target gets the same value.
    Assign { targets: Vec<Expression>, value: Expression },
    AugmentedAssign { target: Expression, operator: BinaryOperator, value: Expression },
    If { test: Expression, body: Vec<Statement>, otherwise: Vec<Statement> },
    While { test: Expression, body: Vec<Statement>, otherwise: Vec<Statement> },
    For { target: Expression, iterable: Expression, body: Vec<Statement>, otherwise: Vec<Statement> },
    FunctionDefinition { name: String, parameters: Parameters, body: Vec<Statement> },
    Return(Option<Expression>),
    Pass,
    Break,
    Continue,
    Global(Vec<String>),
    Nonlocal(Vec<String>),
    Import(Vec<ImportedName>),
    ImportFrom { module: String, names: Vec<ImportedName> },
    Try { body: Vec<Statement>, handlers: Vec<ExceptHandler>, otherwise: Vec<Statement>, finally: Vec<Statement> },
    Raise(Option<Expression>),
    Delete(Vec<Expression>),
    Assert { test: Expression, message: Option<Expression> },
}

/// A parse error, reported like CPython (`SyntaxError`, `IndentationError` or `TabError`, its message, its line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxProblem {
    pub type_name: &'static str,
    pub message: String,
    pub line: u32,
}

impl SyntaxProblem {
    pub fn syntax(message: impl Into<String>, line: u32) -> Self {
        Self { type_name: "SyntaxError", message: message.into(), line }
    }

    pub fn indentation(message: impl Into<String>, line: u32) -> Self {
        Self { type_name: "IndentationError", message: message.into(), line }
    }

    pub fn tab(line: u32) -> Self {
        Self { type_name: "TabError", message: "inconsistent use of tabs and spaces in indentation".to_string(), line }
    }
}

/// Visits every dictionary display of a module in the order CPython's `ast.NodeTransformer` reaches them (pre-order,
/// fields in `_fields` order: a dictionary's keys before its values). The dump reports duplicate keys in this order.
pub fn visit_dictionaries<'a>(statements: &'a [Statement], visitor: &mut dyn FnMut(&'a [(Option<Expression>, Expression)])) {
    for statement in statements {
        visit_statement_dictionaries(statement, visitor);
    }
}

fn visit_statement_dictionaries<'a>(statement: &'a Statement, visitor: &mut dyn FnMut(&'a [(Option<Expression>, Expression)])) {
    let expression = |expression: &'a Expression, visitor: &mut dyn FnMut(&'a [(Option<Expression>, Expression)])| visit_expression_dictionaries(expression, visitor);
    match &statement.kind {
        StatementKind::Expression(value) | StatementKind::Return(Some(value)) | StatementKind::Raise(Some(value)) => expression(value, visitor),
        StatementKind::Assign { targets, value } => {
            targets.iter().for_each(|target| expression(target, visitor));
            expression(value, visitor);
        }
        StatementKind::AugmentedAssign { target, value, .. } => {
            expression(target, visitor);
            expression(value, visitor);
        }
        StatementKind::If { test, body, otherwise } | StatementKind::While { test, body, otherwise } => {
            expression(test, visitor);
            visit_dictionaries(body, visitor);
            visit_dictionaries(otherwise, visitor);
        }
        StatementKind::For { target, iterable, body, otherwise } => {
            expression(target, visitor);
            expression(iterable, visitor);
            visit_dictionaries(body, visitor);
            visit_dictionaries(otherwise, visitor);
        }
        StatementKind::FunctionDefinition { parameters, body, .. } => {
            parameters.defaults.iter().for_each(|default| expression(default, visitor));
            visit_dictionaries(body, visitor);
        }
        StatementKind::Try { body, handlers, otherwise, finally } => {
            visit_dictionaries(body, visitor);
            for handler in handlers {
                if let Some(types) = &handler.types {
                    expression(types, visitor);
                }
                visit_dictionaries(&handler.body, visitor);
            }
            visit_dictionaries(otherwise, visitor);
            visit_dictionaries(finally, visitor);
        }
        StatementKind::Delete(targets) => targets.iter().for_each(|target| expression(target, visitor)),
        StatementKind::Assert { test, message } => {
            expression(test, visitor);
            if let Some(message) = message {
                expression(message, visitor);
            }
        }
        StatementKind::Return(None)
        | StatementKind::Raise(None)
        | StatementKind::Pass
        | StatementKind::Break
        | StatementKind::Continue
        | StatementKind::Global(_)
        | StatementKind::Nonlocal(_)
        | StatementKind::Import(_)
        | StatementKind::ImportFrom { .. } => {}
    }
}

fn visit_expression_dictionaries<'a>(node: &'a Expression, visitor: &mut dyn FnMut(&'a [(Option<Expression>, Expression)])) {
    let each = |nodes: &mut dyn Iterator<Item = &'a Expression>, visitor: &mut dyn FnMut(&'a [(Option<Expression>, Expression)])| {
        for node in nodes {
            visit_expression_dictionaries(node, visitor);
        }
    };
    match &node.kind {
        ExpressionKind::Constant(_) | ExpressionKind::Name(_) => {}
        ExpressionKind::Attribute { owner, .. } => visit_expression_dictionaries(owner, visitor),
        ExpressionKind::Subscript { owner, index } => {
            visit_expression_dictionaries(owner, visitor);
            visit_expression_dictionaries(index, visitor);
        }
        ExpressionKind::Slice { lower, upper, step } => each(&mut [lower, upper, step].into_iter().flatten().map(|part| &**part), visitor),
        ExpressionKind::Call { function, arguments } => {
            visit_expression_dictionaries(function, visitor);
            // CPython keeps positional (and `*`) arguments in `args`, keywords (and `**`) in `keywords`.
            for argument in arguments {
                if let CallArgument::Positional(value) | CallArgument::Unpacked(value) = argument {
                    visit_expression_dictionaries(value, visitor);
                }
            }
            for argument in arguments {
                if let CallArgument::Keyword(_, value) | CallArgument::UnpackedMapping(value) = argument {
                    visit_expression_dictionaries(value, visitor);
                }
            }
        }
        ExpressionKind::Binary { left, right, .. } => {
            visit_expression_dictionaries(left, visitor);
            visit_expression_dictionaries(right, visitor);
        }
        ExpressionKind::Unary { operand, .. } | ExpressionKind::Starred(operand) => visit_expression_dictionaries(operand, visitor),
        ExpressionKind::Boolean { values, .. } | ExpressionKind::Tuple(values) | ExpressionKind::List(values) => each(&mut values.iter(), visitor),
        ExpressionKind::Compare { left, comparisons } => {
            visit_expression_dictionaries(left, visitor);
            each(&mut comparisons.iter().map(|(_, value)| value), visitor);
        }
        ExpressionKind::Conditional { test, body, otherwise } => {
            visit_expression_dictionaries(test, visitor);
            visit_expression_dictionaries(body, visitor);
            visit_expression_dictionaries(otherwise, visitor);
        }
        ExpressionKind::Dictionary(entries) => {
            visitor(entries);
            each(&mut entries.iter().filter_map(|(key, _)| key.as_ref()), visitor);
            each(&mut entries.iter().map(|(_, value)| value), visitor);
        }
        ExpressionKind::Comprehension { element, clauses } => {
            visit_expression_dictionaries(element, visitor);
            for clause in clauses {
                visit_expression_dictionaries(&clause.target, visitor);
                visit_expression_dictionaries(&clause.iterable, visitor);
                each(&mut clause.conditions.iter(), visitor);
            }
        }
        ExpressionKind::Lambda { parameters, body } => {
            each(&mut parameters.defaults.iter(), visitor);
            visit_expression_dictionaries(body, visitor);
        }
    }
}
