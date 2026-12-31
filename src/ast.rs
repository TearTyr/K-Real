#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    In,
    And,
    Or,
    /// `a otherwise b`: `b` when `a` is none or there is nothing at its path.
    Otherwise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    IsNone,
    IsNotNone,
}

#[derive(Debug, Clone)]
pub enum TemplateExpr {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct CallArg {
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Text(String),
    Template(Vec<TemplateExpr>),
    Bool(bool),
    None,
    Var(String),
    List(Vec<Expr>),
    Map(Vec<(String, Expr)>),
    Lambda {
        params: Vec<Param>,
        body: Vec<Stmt>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<CallArg>,
    },
    Field {
        object: Box<Expr>,
        name: String,
    },
    MethodCall {
        object: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct ModelField {
    pub name: String,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct ModelMethod {
    pub name: String,
    pub params: Vec<Param>,
    /// Declared capabilities; `None` means no `needs` clause.
    pub needs: Option<Vec<String>>,
    /// Error tags the method may raise; `None` means no `fails` clause.
    pub fails: Option<Vec<String>>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum UseTarget {
    Module(Vec<String>),
    File { path: String, alias: Option<String> },
}

#[derive(Debug, Clone)]
pub enum AssignTarget {
    Var(String),
    Field { object: Expr, name: String },
    Index { object: Expr, index: Expr },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Expr,
    pub body: Stmt,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Assign {
        target: AssignTarget,
        op: Option<BinOp>,
        value: Expr,
    },
    Const {
        name: String,
        value: Expr,
    },
    Print(Expr),
    Show(Expr),
    Assert {
        condition: Expr,
        message: Option<Expr>,
    },
    Use(UseTarget),
    /// `defer …` and the rest of its block: `cleanup` runs however `body` exits.
    Defer {
        cleanup: Vec<Stmt>,
        body: Vec<Stmt>,
    },
    /// `raise "message"`.
    Raise(Expr),
    Test {
        name: String,
        /// Services named by `provide {…}`; empty without the clause.
        provide: Vec<String>,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_body: Option<Vec<Stmt>>,
    },
    Match {
        subject: Expr,
        arms: Vec<MatchArm>,
        default_body: Option<Box<Stmt>>,
    },
    ForEach {
        var_name: String,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    Repeat {
        count: Expr,
        body: Vec<Stmt>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    Function {
        name: String,
        params: Vec<Param>,
        /// Declared capabilities; `None` means no `needs` clause.
        needs: Option<Vec<String>>,
        /// Error tags the function may raise; `None` means no `fails` clause.
        fails: Option<Vec<String>>,
        body: Vec<Stmt>,
    },
    Model {
        name: String,
        fields: Vec<ModelField>,
        methods: Vec<ModelMethod>,
    },
    TryCatch {
        try_body: Vec<Stmt>,
        err_name: String,
        catch_body: Vec<Stmt>,
    },
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}
