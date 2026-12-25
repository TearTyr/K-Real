use crate::ast::{
    AssignTarget, BinOp, Expr, ExprKind, Param, Stmt, StmtKind, TemplateExpr, UnaryOp,
};
use crate::error::KError;
use crate::value::Value;

#[derive(Debug, Clone)]
pub enum OpCode {
    Const(Value),
    Pop,
    Dup,
    Dup2,

    LoadVar(String),
    StoreVar(String),
    /// Binds a loop variable or parameter default in the current scope.
    StoreLocal(String),
    StoreConst(String),
    DefaultJumpIfSet {
        name: String,
        target: usize,
    },

    BuildList(usize),
    BuildMap(usize),
    Concat(usize),
    DefineModel {
        name: String,
        fields: Vec<(String, bool)>,
    },
    Import(Vec<String>),

    GetField(String),
    SetField(String),
    GetIndex,
    SetIndex,
    CallMethod {
        method: String,
        argc: usize,
    },
    Call(Vec<Option<String>>),

    Neg,
    Not,
    IsNone,
    IsNotNone,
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

    Jump(usize),
    JumpIfFalse(usize),
    JumpIfTrue(usize),

    EnterIter,
    StepIter(usize),
    EnterRepeat,
    StepRepeat(usize),
    ExitLoop,

    PushHandler {
        err_name: String,
        target: usize,
    },
    PopHandler,

    Print,
    Show,
    Assert {
        has_msg: bool,
    },
    Return,
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub code: Vec<OpCode>,
    pub lines: Vec<usize>,
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            lines: Vec::new(),
        }
    }

    pub fn emit(&mut self, op: OpCode, line: usize) -> usize {
        let idx = self.code.len();
        self.code.push(op);
        self.lines.push(line);
        idx
    }

    pub fn disassemble(&self, label: &str) -> String {
        let mut out = format!("=== {label} ===\n");
        for (idx, (op, line)) in self.code.iter().zip(self.lines.iter()).enumerate() {
            out.push_str(&format!("{idx:04}  line {line:4}  {op:?}\n"));
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct ParamMeta {
    pub name: String,
    pub has_default: bool,
}

#[derive(Debug, Clone)]
pub struct FuncMeta {
    pub name: String,
    pub params: Vec<ParamMeta>,
    pub chunk_id: usize,
}

#[derive(Debug, Clone)]
pub struct CompiledProgram {
    pub chunks: Vec<Chunk>,
    pub functions: Vec<FuncMeta>,
    pub entry_chunk: usize,
}

impl Default for CompiledProgram {
    fn default() -> Self {
        Self::new()
    }
}

impl CompiledProgram {
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            functions: Vec::new(),
            entry_chunk: 0,
        }
    }

    pub fn disassemble(&self) -> String {
        let Some(entry) = self.chunks.get(self.entry_chunk) else {
            return String::new();
        };
        let mut out = entry.disassemble("<script>");
        for func in &self.functions {
            out.push('\n');
            out.push_str(&self.chunks[func.chunk_id].disassemble(&format!("when {}", func.name)));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopKind {
    While,
    Managed,
}

struct LoopCtx {
    kind: LoopKind,
    continue_ip: usize,
    try_depth: usize,
    break_patches: Vec<usize>,
}

pub fn compile(stmts: &[Stmt]) -> Result<CompiledProgram, KError> {
    let mut program = CompiledProgram::new();
    program.entry_chunk = compile_into(stmts, &mut program, false)?;
    Ok(program)
}

/// Appends a new compiled chunk and functions into an existing program (for REPL sessions).
/// Rolls back cleanly on compile error so no partial chunks or functions leak.
pub fn compile_into(
    stmts: &[Stmt],
    program: &mut CompiledProgram,
    return_last_expr: bool,
) -> Result<usize, KError> {
    let orig_chunks = program.chunks.len();
    let orig_funcs = program.functions.len();
    let entry_id = orig_chunks;

    let mut chunks = std::mem::take(&mut program.chunks);
    let mut functions = std::mem::take(&mut program.functions);
    chunks.push(Chunk::new());

    let mut compiler = Compiler {
        chunks,
        functions,
        chunk_stack: vec![entry_id],
        loop_stack: Vec::new(),
        try_depth: 0,
    };

    let result = compile_entry_stmts(&mut compiler, stmts, return_last_expr);
    chunks = compiler.chunks;
    functions = compiler.functions;

    if result.is_err() {
        chunks.truncate(orig_chunks);
        functions.truncate(orig_funcs);
    }
    program.chunks = chunks;
    program.functions = functions;
    result?;
    Ok(entry_id)
}

fn compile_entry_stmts(
    compiler: &mut Compiler,
    stmts: &[Stmt],
    return_last_expr: bool,
) -> Result<(), KError> {
    let mut returned_expr = false;
    if let Some((last, prefix)) = stmts.split_last() {
        compiler.compile_block(prefix)?;
        if return_last_expr && let StmtKind::Expr(expr) = &last.kind {
            compiler.compile_expr(expr)?;
            compiler.emit(OpCode::Return, last.line);
            returned_expr = true;
        } else {
            compiler.compile_stmt(last)?;
        }
    }
    if !returned_expr {
        compiler.emit(OpCode::Const(Value::None), 0);
        compiler.emit(OpCode::Return, 0);
    }
    Ok(())
}

struct Compiler {
    chunks: Vec<Chunk>,
    functions: Vec<FuncMeta>,
    chunk_stack: Vec<usize>,
    loop_stack: Vec<LoopCtx>,
    try_depth: usize,
}

impl Compiler {
    fn cur_chunk_id(&self) -> usize {
        self.chunk_stack[self.chunk_stack.len() - 1]
    }

    fn cur_chunk_mut(&mut self) -> &mut Chunk {
        let id = self.cur_chunk_id();
        &mut self.chunks[id]
    }

    fn current_ip(&self) -> usize {
        self.chunks[self.cur_chunk_id()].code.len()
    }

    fn emit(&mut self, op: OpCode, line: usize) -> usize {
        self.cur_chunk_mut().emit(op, line)
    }

    fn patch_jump(&mut self, idx: usize, target: usize) -> Result<(), KError> {
        let chunk = self.cur_chunk_mut();
        match chunk.code.get_mut(idx) {
            Some(OpCode::Jump(t))
            | Some(OpCode::JumpIfFalse(t))
            | Some(OpCode::JumpIfTrue(t))
            | Some(OpCode::StepIter(t))
            | Some(OpCode::StepRepeat(t))
            | Some(OpCode::DefaultJumpIfSet { target: t, .. })
            | Some(OpCode::PushHandler { target: t, .. }) => {
                *t = target;
                Ok(())
            }
            _ => Err(KError::compile("Internal jump patch error", 0, 0)),
        }
    }

    fn emit_bin_op(&mut self, op: BinOp, line: usize) {
        let code = match op {
            BinOp::Add => OpCode::Add,
            BinOp::Sub => OpCode::Sub,
            BinOp::Mul => OpCode::Mul,
            BinOp::Div => OpCode::Div,
            BinOp::Mod => OpCode::Mod,
            BinOp::Pow => OpCode::Pow,
            BinOp::Eq => OpCode::Eq,
            BinOp::NotEq => OpCode::NotEq,
            BinOp::Lt => OpCode::Lt,
            BinOp::Gt => OpCode::Gt,
            BinOp::LtEq => OpCode::LtEq,
            BinOp::GtEq => OpCode::GtEq,
            BinOp::In => OpCode::In,
            BinOp::And | BinOp::Or => return,
        };
        self.emit(code, line);
    }

    fn compile_block(&mut self, body: &[Stmt]) -> Result<(), KError> {
        for stmt in body {
            self.compile_stmt(stmt)?;
        }
        Ok(())
    }

    fn compile_loop(
        &mut self,
        kind: LoopKind,
        continue_ip: usize,
        exit_jump: usize,
        body: &[Stmt],
        line: usize,
    ) -> Result<(), KError> {
        self.loop_stack.push(LoopCtx {
            kind,
            continue_ip,
            try_depth: self.try_depth,
            break_patches: Vec::new(),
        });
        self.compile_block(body)?;
        self.emit(OpCode::Jump(continue_ip), line);
        let end_ip = self.current_ip();
        self.patch_jump(exit_jump, end_ip)?;
        if let Some(ctx) = self.loop_stack.pop() {
            for patch in ctx.break_patches {
                self.patch_jump(patch, end_ip)?;
            }
        }
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), KError> {
        let line = stmt.line;
        match &stmt.kind {
            StmtKind::Assign { target, op, value } => match target {
                AssignTarget::Var(name) => {
                    if let Some(bin_op) = op {
                        self.emit(OpCode::LoadVar(name.clone()), line);
                        self.compile_expr(value)?;
                        self.emit_bin_op(*bin_op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit(OpCode::StoreVar(name.clone()), line);
                }
                AssignTarget::Field { object, name } => {
                    self.compile_expr(object)?;
                    if let Some(bin_op) = op {
                        self.emit(OpCode::Dup, line);
                        self.emit(OpCode::GetField(name.clone()), line);
                        self.compile_expr(value)?;
                        self.emit_bin_op(*bin_op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit(OpCode::SetField(name.clone()), line);
                }
                AssignTarget::Index { object, index } => {
                    self.compile_expr(object)?;
                    self.compile_expr(index)?;
                    if let Some(bin_op) = op {
                        self.emit(OpCode::Dup2, line);
                        self.emit(OpCode::GetIndex, line);
                        self.compile_expr(value)?;
                        self.emit_bin_op(*bin_op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit(OpCode::SetIndex, line);
                }
            },
            StmtKind::Const { name, value } => {
                self.compile_expr(value)?;
                self.emit(OpCode::StoreConst(name.clone()), line);
            }
            StmtKind::Print(expr) => {
                self.compile_expr(expr)?;
                self.emit(OpCode::Print, line);
            }
            StmtKind::Show(expr) => {
                self.compile_expr(expr)?;
                self.emit(OpCode::Show, line);
            }
            StmtKind::Assert { condition, message } => {
                self.compile_expr(condition)?;
                if let Some(msg) = message {
                    self.compile_expr(msg)?;
                }
                let has_msg = message.is_some();
                self.emit(OpCode::Assert { has_msg }, line);
            }
            StmtKind::Use(path) => {
                self.emit(OpCode::Import(path.clone()), line);
            }
            StmtKind::Return(expr) => {
                if let Some(val) = expr {
                    self.compile_expr(val)?;
                } else {
                    self.emit(OpCode::Const(Value::None), line);
                }
                self.emit(OpCode::Return, line);
            }
            StmtKind::Break => {
                let (try_delta, kind) = match self.loop_stack.last() {
                    Some(ctx) => (self.try_depth - ctx.try_depth, ctx.kind),
                    None => {
                        return Err(KError::compile("'break' used outside a loop", line, 1));
                    }
                };
                for _ in 0..try_delta {
                    self.emit(OpCode::PopHandler, line);
                }
                if kind == LoopKind::Managed {
                    self.emit(OpCode::ExitLoop, line);
                }
                let patch = self.emit(OpCode::Jump(0), line);
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_patches.push(patch);
                }
            }
            StmtKind::Continue => {
                let (try_delta, continue_ip) = match self.loop_stack.last() {
                    Some(ctx) => (self.try_depth - ctx.try_depth, ctx.continue_ip),
                    None => {
                        return Err(KError::compile("'continue' used outside a loop", line, 1));
                    }
                };
                for _ in 0..try_delta {
                    self.emit(OpCode::PopHandler, line);
                }
                self.emit(OpCode::Jump(continue_ip), line);
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut end_jumps = Vec::new();
                for (cond, body) in branches {
                    self.compile_expr(cond)?;
                    let false_jump = self.emit(OpCode::JumpIfFalse(0), line);
                    self.compile_block(body)?;
                    end_jumps.push(self.emit(OpCode::Jump(0), line));
                    let next_ip = self.current_ip();
                    self.patch_jump(false_jump, next_ip)?;
                }
                if let Some(body) = else_body {
                    self.compile_block(body)?;
                }
                let end_ip = self.current_ip();
                for j in end_jumps {
                    self.patch_jump(j, end_ip)?;
                }
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                self.compile_expr(subject)?;
                let mut end_jumps = Vec::new();
                for arm in arms {
                    self.emit(OpCode::Dup, arm.body.line);
                    self.compile_expr(&arm.pattern)?;
                    self.emit(OpCode::Eq, arm.pattern.line);
                    let next_arm = self.emit(OpCode::JumpIfFalse(0), arm.pattern.line);
                    self.emit(OpCode::Pop, arm.body.line);
                    self.compile_stmt(&arm.body)?;
                    end_jumps.push(self.emit(OpCode::Jump(0), arm.body.line));
                    let after_arm = self.current_ip();
                    self.patch_jump(next_arm, after_arm)?;
                }
                self.emit(OpCode::Pop, line);
                if let Some(def) = default_body {
                    self.compile_stmt(def)?;
                }
                let end_ip = self.current_ip();
                for j in end_jumps {
                    self.patch_jump(j, end_ip)?;
                }
            }
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => {
                self.compile_expr(iterable)?;
                self.emit(OpCode::EnterIter, line);
                let cond_ip = self.current_ip();
                let exit_jump = self.emit(OpCode::StepIter(0), line);
                self.emit(OpCode::StoreLocal(var_name.clone()), line);
                self.compile_loop(LoopKind::Managed, cond_ip, exit_jump, body, line)?;
            }
            StmtKind::Repeat { count, body } => {
                self.compile_expr(count)?;
                self.emit(OpCode::EnterRepeat, line);
                let cond_ip = self.current_ip();
                let exit_jump = self.emit(OpCode::StepRepeat(0), line);
                self.compile_loop(LoopKind::Managed, cond_ip, exit_jump, body, line)?;
            }
            StmtKind::While { condition, body } => {
                let cond_ip = self.current_ip();
                self.compile_expr(condition)?;
                let exit_jump = self.emit(OpCode::JumpIfFalse(0), line);
                self.compile_loop(LoopKind::While, cond_ip, exit_jump, body, line)?;
            }
            StmtKind::Function { name, params, body } => {
                self.compile_function(name, params, body, line)?;
            }
            StmtKind::Model { name, fields } => {
                let mut meta = Vec::with_capacity(fields.len());
                for field in fields {
                    if let Some(def) = &field.default {
                        self.compile_expr(def)?;
                    }
                    meta.push((field.name.clone(), field.default.is_some()));
                }
                self.emit(
                    OpCode::DefineModel {
                        name: name.clone(),
                        fields: meta,
                    },
                    line,
                );
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                let push_idx = self.emit(
                    OpCode::PushHandler {
                        err_name: err_name.clone(),
                        target: 0,
                    },
                    line,
                );
                self.try_depth += 1;
                self.compile_block(try_body)?;
                self.try_depth -= 1;
                self.emit(OpCode::PopHandler, line);
                let end_jump = self.emit(OpCode::Jump(0), line);

                let catch_ip = self.current_ip();
                self.patch_jump(push_idx, catch_ip)?;
                self.compile_block(catch_body)?;
                let end_ip = self.current_ip();
                self.patch_jump(end_jump, end_ip)?;
            }
            StmtKind::Expr(expr) => {
                self.compile_expr(expr)?;
                self.emit(OpCode::Pop, line);
            }
        }
        Ok(())
    }

    fn compile_function(
        &mut self,
        name: &str,
        params: &[Param],
        body: &[Stmt],
        line: usize,
    ) -> Result<(), KError> {
        let chunk_id = self.chunks.len();
        self.chunks.push(Chunk::new());
        let saved_try_depth = self.try_depth;
        let saved_loops = std::mem::take(&mut self.loop_stack);
        self.try_depth = 0;
        self.chunk_stack.push(chunk_id);

        let mut param_meta = Vec::with_capacity(params.len());
        for p in params {
            if let Some(def) = &p.default {
                let skip = self.emit(
                    OpCode::DefaultJumpIfSet {
                        name: p.name.clone(),
                        target: 0,
                    },
                    line,
                );
                self.compile_expr(def)?;
                self.emit(OpCode::StoreLocal(p.name.clone()), line);
                let after = self.current_ip();
                self.patch_jump(skip, after)?;
            }
            param_meta.push(ParamMeta {
                name: p.name.clone(),
                has_default: p.default.is_some(),
            });
        }

        self.compile_block(body)?;
        self.emit(OpCode::Const(Value::None), line);
        self.emit(OpCode::Return, line);

        self.chunk_stack.pop();
        self.try_depth = saved_try_depth;
        self.loop_stack = saved_loops;

        let func_id = self.functions.len();
        self.functions.push(FuncMeta {
            name: name.to_string(),
            params: param_meta,
            chunk_id,
        });

        self.emit(OpCode::Const(Value::Function(func_id)), line);
        self.emit(OpCode::StoreVar(name.to_string()), line);
        Ok(())
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), KError> {
        let line = expr.line;
        match &expr.kind {
            ExprKind::Int(v) => {
                self.emit(OpCode::Const(Value::Int(*v)), line);
            }
            ExprKind::Float(v) => {
                self.emit(OpCode::Const(Value::Float(*v)), line);
            }
            ExprKind::Text(s) => {
                self.emit(OpCode::Const(Value::Text(s.clone())), line);
            }
            ExprKind::Template(parts) => {
                for part in parts {
                    match part {
                        TemplateExpr::Literal(s) => {
                            self.emit(OpCode::Const(Value::Text(s.clone())), line);
                        }
                        TemplateExpr::Expr(sub) => {
                            self.compile_expr(sub)?;
                        }
                    }
                }
                self.emit(OpCode::Concat(parts.len()), line);
            }
            ExprKind::Bool(b) => {
                self.emit(OpCode::Const(Value::Bool(*b)), line);
            }
            ExprKind::None => {
                self.emit(OpCode::Const(Value::None), line);
            }
            ExprKind::Var(name) => {
                self.emit(OpCode::LoadVar(name.clone()), line);
            }
            ExprKind::List(items) => {
                for item in items {
                    self.compile_expr(item)?;
                }
                self.emit(OpCode::BuildList(items.len()), line);
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    self.emit(OpCode::Const(Value::Text(k.clone())), line);
                    self.compile_expr(v)?;
                }
                self.emit(OpCode::BuildMap(entries.len()), line);
            }
            ExprKind::Unary { op, expr: sub } => {
                self.compile_expr(sub)?;
                let code = match op {
                    UnaryOp::Neg => OpCode::Neg,
                    UnaryOp::Not => OpCode::Not,
                    UnaryOp::IsNone => OpCode::IsNone,
                    UnaryOp::IsNotNone => OpCode::IsNotNone,
                };
                self.emit(code, line);
            }
            ExprKind::Binary { op, left, right } => match op {
                BinOp::And | BinOp::Or => {
                    self.compile_expr(left)?;
                    self.emit(OpCode::Dup, line);
                    let jump = if *op == BinOp::And {
                        OpCode::JumpIfFalse(0)
                    } else {
                        OpCode::JumpIfTrue(0)
                    };
                    let end = self.emit(jump, line);
                    self.emit(OpCode::Pop, line);
                    self.compile_expr(right)?;
                    let end_ip = self.current_ip();
                    self.patch_jump(end, end_ip)?;
                }
                other => {
                    self.compile_expr(left)?;
                    self.compile_expr(right)?;
                    self.emit_bin_op(*other, line);
                }
            },
            ExprKind::Call { callee, args } => {
                self.compile_expr(callee)?;
                let mut names = Vec::with_capacity(args.len());
                for arg in args {
                    self.compile_expr(&arg.value)?;
                    names.push(arg.name.clone());
                }
                self.emit(OpCode::Call(names), line);
            }
            ExprKind::Field { object, name } => {
                self.compile_expr(object)?;
                self.emit(OpCode::GetField(name.clone()), line);
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                self.compile_expr(object)?;
                for arg in args {
                    self.compile_expr(arg)?;
                }
                self.emit(
                    OpCode::CallMethod {
                        method: method.clone(),
                        argc: args.len(),
                    },
                    line,
                );
            }
            ExprKind::Index { object, index } => {
                self.compile_expr(object)?;
                self.compile_expr(index)?;
                self.emit(OpCode::GetIndex, line);
            }
        }
        Ok(())
    }
}
