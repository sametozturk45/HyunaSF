//! Syntax tree. Names of local variables are already resolved: a local is a slot of its function's frame, a captured
//! variable of an outer function is an upvalue of the closure, everything else is a global.

use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Concat,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
    Length,
}

/// Where a closure takes a captured variable from when it is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpvalueSource {
    /// A local slot of the function that creates the closure.
    ParentLocal(usize),
    /// An upvalue of the function that creates the closure.
    ParentUpvalue(usize),
}

#[derive(Debug)]
pub struct FunctionProto {
    /// For error messages.
    pub name: String,
    pub parameter_count: usize,
    pub is_vararg: bool,
    /// Number of local slots a call needs (parameters included).
    pub slot_count: usize,
    pub upvalues: Vec<UpvalueSource>,
    pub body: Block,
    pub chunk_name: Rc<str>,
}

pub type Block = Vec<Statement>;

#[derive(Debug)]
pub struct Statement {
    pub line: u32,
    pub kind: StatementKind,
}

#[derive(Debug)]
pub enum StatementKind {
    /// `local a, b = ...`: the slots that get fresh variables and the values.
    Local { slots: Vec<usize>, values: Vec<Expr> },
    Assign { targets: Vec<Expr>, values: Vec<Expr> },
    Call(Expr),
    Do(Block),
    While { condition: Expr, body: Block },
    Repeat { body: Block, condition: Expr },
    If { branches: Vec<(Expr, Block)>, otherwise: Option<Block> },
    NumericFor { slot: usize, start: Expr, limit: Expr, step: Option<Expr>, body: Block },
    GenericFor { slots: Vec<usize>, values: Vec<Expr>, body: Block },
    LocalFunction { slot: usize, function: Rc<FunctionProto> },
    Return(Vec<Expr>),
    Break,
}

#[derive(Debug)]
pub enum Expr {
    Nil,
    True,
    False,
    Number(f64),
    Str(Rc<[u8]>),
    /// `...`
    Vararg,
    Function(Rc<FunctionProto>),
    Local(usize),
    Upvalue(usize),
    Global(Rc<[u8]>),
    Index { table: Box<Expr>, key: Box<Expr>, line: u32 },
    Call { function: Box<Expr>, arguments: Vec<Expr>, line: u32 },
    /// `object:name(arguments)`
    MethodCall { object: Box<Expr>, name: Rc<[u8]>, arguments: Vec<Expr>, line: u32 },
    Binary { op: BinaryOp, left: Box<Expr>, right: Box<Expr>, line: u32 },
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Unary { op: UnaryOp, operand: Box<Expr>, line: u32 },
    Table(Vec<TableItem>),
    /// `(expr)`: cuts a multiple result down to one value.
    Paren(Box<Expr>),
}

impl Expr {
    /// Calls and `...` can produce several values.
    pub fn is_multi_value(&self) -> bool {
        matches!(self, Expr::Call { .. } | Expr::MethodCall { .. } | Expr::Vararg)
    }
}

#[derive(Debug)]
pub enum TableItem {
    /// `expr` (the next array index)
    Positional(Expr),
    /// `name = expr` or `[key] = expr`
    Keyed(Expr, Expr),
}
