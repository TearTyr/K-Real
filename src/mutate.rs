//! On-demand AST mutation testing for `kreal test --mutate`.
//!
//! Flips one binary operator or boolean literal outside `test` blocks at a
//! time, re-runs tests under a fuel cap on an isolated `BufferHost`, and
//! reports every mutant that survives.

use crate::BufferHost;
use crate::ast::{BinOp, Expr, ExprKind, Stmt, StmtKind, TemplateExpr};
use crate::error::KError;
use crate::json::push_json_string;
use crate::kir::compile_program;
use crate::verify::verify_program;
use crate::vm::Vm;

pub const DEFAULT_MUTATE_FUEL: u64 = 50_000;
const MAX_MUTANTS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutantInfo {
    pub line: usize,
    pub from: &'static str,
    pub to: &'static str,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MutationReport {
    pub killed: usize,
    pub survived: Vec<MutantInfo>,
}

impl MutationReport {
    pub fn total(&self) -> usize {
        self.killed + self.survived.len()
    }
}

/// Runs up to `MAX_MUTANTS` single-point mutations against `stmts`.
/// Mutants run on a locked-down `BufferHost` (`provide {fs}` still works).
pub fn run_mutations(stmts: &[Stmt], fuel: u64) -> MutationReport {
    let mut report = MutationReport::default();
    let total = count_sites(stmts).min(MAX_MUTANTS);
    for target in 0..total {
        let mut mutated = stmts.to_vec();
        let mut cursor = 0usize;
        let Some(info) = apply_site(&mut mutated, &mut cursor, target) else {
            continue;
        };
        let Ok(program) = compile_program(&mutated) else {
            continue;
        };
        if verify_program(&program).is_err() {
            continue;
        }
        let mut vm = Vm::new(program);
        vm.set_fuel(Some(fuel));
        let mut host = BufferHost::new();
        host.allow_fs = false;
        host.allow_env = false;
        match vm.run_tests(&mut host) {
            Ok(tr) if tr.failed.is_empty() => report.survived.push(info),
            _ => report.killed += 1,
        }
    }
    report
}

pub fn report_json(report: &MutationReport) -> Result<String, KError> {
    let ok = report.survived.is_empty();
    let mut out = format!("{{\"killed\":{},\"ok\":{ok},\"survived\":[", report.killed);
    for (idx, m) in report.survived.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(r#"{"from":"#);
        push_json_string(&mut out, m.from, 0)?;
        out.push_str(r#","line":"#);
        out.push_str(&m.line.to_string());
        out.push_str(r#","to":"#);
        push_json_string(&mut out, m.to, 0)?;
        out.push('}');
    }
    out.push_str(&format!("],\"total\":{}}}", report.total()));
    Ok(out)
}

fn flip_binop(op: BinOp) -> Option<(BinOp, &'static str, &'static str)> {
    Some(match op {
        BinOp::Add => (BinOp::Sub, "+", "-"),
        BinOp::Sub => (BinOp::Add, "-", "+"),
        BinOp::Mul => (BinOp::Div, "*", "/"),
        BinOp::Div => (BinOp::Mul, "/", "*"),
        BinOp::Eq => (BinOp::NotEq, "==", "!="),
        BinOp::NotEq => (BinOp::Eq, "!=", "=="),
        BinOp::Lt => (BinOp::LtEq, "<", "<="),
        BinOp::LtEq => (BinOp::Lt, "<=", "<"),
        BinOp::Gt => (BinOp::GtEq, ">", ">="),
        BinOp::GtEq => (BinOp::Gt, ">=", ">"),
        BinOp::And => (BinOp::Or, "and", "or"),
        BinOp::Or => (BinOp::And, "or", "and"),
        _ => return None,
    })
}

fn count_sites(stmts: &[Stmt]) -> usize {
    let mut dummy = stmts.to_vec();
    let mut count = 0usize;
    for stmt in &mut dummy {
        let _ = visit_stmt(stmt, &mut count, usize::MAX);
    }
    count
}

fn apply_site(stmts: &mut [Stmt], cursor: &mut usize, target: usize) -> Option<MutantInfo> {
    for stmt in stmts {
        if let Some(info) = visit_stmt(stmt, cursor, target) {
            return Some(info);
        }
    }
    None
}

fn visit_stmt(stmt: &mut Stmt, cursor: &mut usize, target: usize) -> Option<MutantInfo> {
    match &mut stmt.kind {
        // Never mutate test assertions themselves.
        StmtKind::Test { .. } | StmtKind::Use(_) | StmtKind::Break | StmtKind::Continue => None,
        StmtKind::Assign { value, .. } | StmtKind::Const { value, .. } => {
            visit_expr(value, cursor, target)
        }
        StmtKind::Print(e) | StmtKind::Show(e) | StmtKind::Raise(e) | StmtKind::Expr(e) => {
            visit_expr(e, cursor, target)
        }
        StmtKind::Return(Some(e)) => visit_expr(e, cursor, target),
        StmtKind::Return(None) => None,
        StmtKind::Assert { condition, message } => visit_expr(condition, cursor, target)
            .or_else(|| {
                message
                    .as_mut()
                    .and_then(|m| visit_expr(m, cursor, target))
            }),
        StmtKind::If {
            branches,
            else_body,
        } => {
            for (cond, body) in branches {
                if let Some(info) = visit_expr(cond, cursor, target)
                    .or_else(|| apply_site(body, cursor, target))
                {
                    return Some(info);
                }
            }
            else_body
                .as_mut()
                .and_then(|b| apply_site(b, cursor, target))
        }
        StmtKind::Match {
            subject,
            arms,
            default_body,
        } => {
            if let Some(info) = visit_expr(subject, cursor, target) {
                return Some(info);
            }
            for arm in arms {
                if let Some(info) = visit_expr(&mut arm.pattern, cursor, target)
                    .or_else(|| visit_stmt(&mut arm.body, cursor, target))
                {
                    return Some(info);
                }
            }
            default_body
                .as_mut()
                .and_then(|d| visit_stmt(d, cursor, target))
        }
        StmtKind::ForEach { iterable, body, .. } => {
            visit_expr(iterable, cursor, target).or_else(|| apply_site(body, cursor, target))
        }
        StmtKind::Repeat { count: e, body }
        | StmtKind::While {
            condition: e, body, ..
        } => visit_expr(e, cursor, target).or_else(|| apply_site(body, cursor, target)),
        StmtKind::Function { params, body, .. } => {
            for p in params {
                if let Some(def) = &mut p.default
                    && let Some(info) = visit_expr(def, cursor, target)
                {
                    return Some(info);
                }
            }
            apply_site(body, cursor, target)
        }
        StmtKind::Model {
            fields, methods, ..
        } => {
            for f in fields {
                if let Some(def) = &mut f.default
                    && let Some(info) = visit_expr(def, cursor, target)
                {
                    return Some(info);
                }
            }
            for m in methods {
                if let Some(info) = apply_site(&mut m.body, cursor, target) {
                    return Some(info);
                }
            }
            None
        }
        StmtKind::Defer { cleanup, body } => {
            apply_site(body, cursor, target).or_else(|| apply_site(cleanup, cursor, target))
        }
        StmtKind::TryCatch {
            try_body,
            catch_body,
            ..
        } => {
            apply_site(try_body, cursor, target).or_else(|| apply_site(catch_body, cursor, target))
        }
    }
}

fn visit_expr(expr: &mut Expr, cursor: &mut usize, target: usize) -> Option<MutantInfo> {
    let line = expr.line;
    match &mut expr.kind {
        ExprKind::Bool(b) => {
            if *cursor == target {
                let (from, to) = if *b {
                    ("true", "false")
                } else {
                    ("false", "true")
                };
                *b = !*b;
                *cursor += 1;
                return Some(MutantInfo { line, from, to });
            }
            *cursor += 1;
            None
        }
        ExprKind::Binary { op, left, right } => {
            if let Some((flipped, from, to)) = flip_binop(*op) {
                if *cursor == target {
                    *op = flipped;
                    *cursor += 1;
                    return Some(MutantInfo { line, from, to });
                }
                *cursor += 1;
            }
            visit_expr(left, cursor, target).or_else(|| visit_expr(right, cursor, target))
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Field { object: inner, .. } => {
            visit_expr(inner, cursor, target)
        }
        ExprKind::Index { object, index } => {
            visit_expr(object, cursor, target).or_else(|| visit_expr(index, cursor, target))
        }
        ExprKind::List(items) => {
            for it in items {
                if let Some(info) = visit_expr(it, cursor, target) {
                    return Some(info);
                }
            }
            None
        }
        ExprKind::Map(entries) => {
            for (_, v) in entries {
                if let Some(info) = visit_expr(v, cursor, target) {
                    return Some(info);
                }
            }
            None
        }
        ExprKind::Template(parts) => {
            for p in parts {
                if let TemplateExpr::Expr(e) = p
                    && let Some(info) = visit_expr(e, cursor, target)
                {
                    return Some(info);
                }
            }
            None
        }
        ExprKind::Call { callee, args } => {
            if let Some(info) = visit_expr(callee, cursor, target) {
                return Some(info);
            }
            for a in args {
                if let Some(info) = visit_expr(&mut a.value, cursor, target) {
                    return Some(info);
                }
            }
            None
        }
        ExprKind::MethodCall { object, args, .. } => {
            if let Some(info) = visit_expr(object, cursor, target) {
                return Some(info);
            }
            for a in args {
                if let Some(info) = visit_expr(a, cursor, target) {
                    return Some(info);
                }
            }
            None
        }
        ExprKind::Lambda { body, .. } => apply_site(body, cursor, target),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::None
        | ExprKind::Var(_) => None,
    }
}
