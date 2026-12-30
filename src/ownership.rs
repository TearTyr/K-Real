use std::collections::BTreeMap;
use std::fmt::Write;

use crate::ast::{AssignTarget, Expr, ExprKind, Param, Stmt, StmtKind, TemplateExpr};
use crate::error::KError;
use crate::fasthash::FastMap;
use crate::json::push_json_string;

/// Inferred escape/ownership classification without user-written lifetime syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipClass {
    /// Never returned, stored out, captured, or passed to another call.
    StackLocal,
    /// Passed to another call, but never returned, stored out, or captured.
    Borrowed,
    /// Returned, stored in a global/field/index/collection, or captured by a closure.
    Escaping,
}

impl OwnershipClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StackLocal => "stack",
            Self::Borrowed => "borrow",
            Self::Escaping => "escape",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarOwnership {
    pub name: String,
    pub is_param: bool,
    pub mutated: bool,
    pub move_candidate: bool,
    pub class: OwnershipClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnOwnership {
    pub name: String,
    pub vars: Vec<VarOwnership>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwnershipSummary {
    pub functions: usize,
    pub stack_local: usize,
    pub borrowed: usize,
    pub escaping: usize,
    pub mutated: usize,
    pub move_candidates: usize,
}

/// Counts ownership classifications across all analyzed functions.
pub fn summarize_ownership(report: &[FnOwnership]) -> OwnershipSummary {
    let mut summary = OwnershipSummary {
        functions: report.len(),
        ..OwnershipSummary::default()
    };
    for f in report {
        for v in &f.vars {
            match v.class {
                OwnershipClass::StackLocal => summary.stack_local += 1,
                OwnershipClass::Borrowed => summary.borrowed += 1,
                OwnershipClass::Escaping => summary.escaping += 1,
            }
            if v.mutated {
                summary.mutated += 1;
            }
            if v.move_candidate {
                summary.move_candidates += 1;
            }
        }
    }
    summary
}

fn collect_fn_params(stmts: &[Stmt]) -> FastMap<String, Vec<String>> {
    let mut params_map = FastMap::default();
    for stmt in stmts {
        if let StmtKind::Function { name, params, .. } = &stmt.kind {
            params_map.insert(
                name.clone(),
                params.iter().map(|p| p.name.clone()).collect(),
            );
        }
    }
    params_map
}

/// Computes fixed-point parameter-escape summaries for top-level functions.
/// Entry `i` is `true` if parameter `i` may escape (returned, stored, captured, or forwarded).
pub fn analyze_ownership_summaries(stmts: &[Stmt]) -> FastMap<String, Vec<bool>> {
    let fn_params = collect_fn_params(stmts);
    let mut summaries: FastMap<String, Vec<bool>> = fn_params
        .iter()
        .map(|(n, ps)| (n.clone(), vec![false; ps.len()]))
        .collect();
    let max_iters = fn_params.len().saturating_add(4);
    for _ in 0..max_iters {
        let mut changed = false;
        for stmt in stmts {
            let StmtKind::Function {
                name, params, body, ..
            } = &stmt.kind
            else {
                continue;
            };
            let rep = analyze_fn(name, params, body, &fn_params, &summaries);
            if let Some(esc) = summaries.get_mut(name) {
                for (idx, p) in params.iter().enumerate() {
                    if !esc[idx]
                        && rep
                            .vars
                            .iter()
                            .any(|v| v.name == p.name && v.class == OwnershipClass::Escaping)
                    {
                        esc[idx] = true;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    summaries
}

/// Runs inter-procedural escape/ownership inference across top-level functions and model methods.
pub fn analyze_ownership(stmts: &[Stmt]) -> Vec<FnOwnership> {
    let fn_params = collect_fn_params(stmts);
    let summaries = analyze_ownership_summaries(stmts);
    let mut out = Vec::new();
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Function {
                name, params, body, ..
            } => {
                out.push(analyze_fn(name, params, body, &fn_params, &summaries));
            }
            StmtKind::Model { name, methods, .. } => {
                for m in methods {
                    let label = format!("{name}.{}", m.name);
                    out.push(analyze_fn(
                        &label, &m.params, &m.body, &fn_params, &summaries,
                    ));
                }
            }
            _ => {}
        }
    }
    crate::sorting::sort_by(&mut out, |a, b| a.name < b.name);
    out
}

pub fn format_ownership(report: &[FnOwnership]) -> String {
    let mut out = String::new();
    for f in report {
        let _ = writeln!(out, "fn {}:", f.name);
        for v in &f.vars {
            let mut_flag = if v.mutated { " mut" } else { "" };
            let mv_flag = if v.move_candidate { " move" } else { "" };
            let _ = writeln!(out, "  {}: {}{mut_flag}{mv_flag}", v.name, v.class.as_str());
        }
    }
    out
}

pub fn ownership_json(report: &[FnOwnership]) -> Result<String, KError> {
    let mut out = String::from("{\"functions\":[");
    for (fidx, f) in report.iter().enumerate() {
        if fidx > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        push_json_string(&mut out, &f.name, 0)?;
        out.push_str(",\"vars\":[");
        for (vidx, v) in f.vars.iter().enumerate() {
            if vidx > 0 {
                out.push(',');
            }
            out.push_str("{\"class\":");
            push_json_string(&mut out, v.class.as_str(), 0)?;
            let _ = write!(
                out,
                ",\"is_param\":{},\"move_candidate\":{},\"mutated\":{},\"name\":",
                v.is_param, v.move_candidate, v.mutated
            );
            push_json_string(&mut out, &v.name, 0)?;
            out.push('}');
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    Ok(out)
}

#[derive(Default)]
struct Flags {
    is_param: bool,
    defined: bool,
    mutated: bool,
    returned: bool,
    stored_out: bool,
    captured: bool,
    passed: bool,
}

fn analyze_fn(
    name: &str,
    params: &[Param],
    body: &[Stmt],
    fn_params: &FastMap<String, Vec<String>>,
    summaries: &FastMap<String, Vec<bool>>,
) -> FnOwnership {
    let mut st = State {
        vars: BTreeMap::new(),
        fn_params,
        summaries,
    };
    for p in params {
        let entry = st.vars.entry(p.name.clone()).or_default();
        entry.is_param = true;
        entry.defined = true;
    }
    st.scan_block(body, false);
    let vars = st
        .vars
        .into_iter()
        .map(|(vname, f)| {
            let class = if f.returned || f.stored_out || f.captured {
                OwnershipClass::Escaping
            } else if f.passed {
                OwnershipClass::Borrowed
            } else {
                OwnershipClass::StackLocal
            };
            VarOwnership {
                name: vname,
                is_param: f.is_param,
                mutated: f.mutated,
                move_candidate: f.returned && !f.mutated && !f.captured && !f.stored_out,
                class,
            }
        })
        .collect();
    FnOwnership {
        name: name.to_string(),
        vars,
    }
}

struct State<'a> {
    vars: BTreeMap<String, Flags>,
    fn_params: &'a FastMap<String, Vec<String>>,
    summaries: &'a FastMap<String, Vec<bool>>,
}

impl State<'_> {
    fn mark_def(&mut self, name: &str, is_compound: bool) {
        let entry = self.vars.entry(name.to_string()).or_default();
        if entry.defined || is_compound {
            entry.mutated = true;
        }
        entry.defined = true;
    }

    fn mark_escape(&mut self, expr: &Expr, in_return: bool) {
        match &expr.kind {
            ExprKind::Var(name) => {
                if let Some(entry) = self.vars.get_mut(name) {
                    if in_return {
                        entry.returned = true;
                    } else {
                        entry.stored_out = true;
                    }
                }
            }
            ExprKind::List(items) => {
                for item in items {
                    self.mark_escape(item, false);
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.mark_escape(v, false);
                }
            }
            _ => {}
        }
    }

    fn scan_block(&mut self, stmts: &[Stmt], in_closure: bool) {
        for stmt in stmts {
            self.scan_stmt(stmt, in_closure);
        }
    }

    fn scan_stmt(&mut self, stmt: &Stmt, in_closure: bool) {
        match &stmt.kind {
            StmtKind::Assign { target, op, value } => {
                match target {
                    AssignTarget::Var(name) => {
                        if in_closure {
                            if let Some(entry) = self.vars.get_mut(name) {
                                entry.captured = true;
                                entry.mutated = true;
                            }
                        } else {
                            self.mark_def(name, op.is_some());
                        }
                    }
                    AssignTarget::Field { object, .. } => {
                        self.scan_expr(object, in_closure);
                        if let ExprKind::Var(name) = &object.kind
                            && let Some(entry) = self.vars.get_mut(name)
                        {
                            entry.mutated = true;
                        }
                        self.mark_escape(value, false);
                    }
                    AssignTarget::Index { object, index } => {
                        self.scan_expr(object, in_closure);
                        self.scan_expr(index, in_closure);
                        if let ExprKind::Var(name) = &object.kind
                            && let Some(entry) = self.vars.get_mut(name)
                        {
                            entry.mutated = true;
                        }
                        self.mark_escape(value, false);
                    }
                }
                self.scan_expr(value, in_closure);
            }
            StmtKind::Const { name, value } => {
                if !in_closure {
                    self.mark_def(name, false);
                }
                self.scan_expr(value, in_closure);
            }
            StmtKind::Return(Some(expr)) => {
                self.mark_escape(expr, true);
                self.scan_expr(expr, in_closure);
            }
            StmtKind::Print(e) | StmtKind::Show(e) | StmtKind::Expr(e) => {
                self.scan_expr(e, in_closure);
            }
            StmtKind::Assert { condition, message } => {
                self.scan_expr(condition, in_closure);
                if let Some(m) = message {
                    self.scan_expr(m, in_closure);
                }
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (c, b) in branches {
                    self.scan_expr(c, in_closure);
                    self.scan_block(b, in_closure);
                }
                if let Some(b) = else_body {
                    self.scan_block(b, in_closure);
                }
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                self.scan_expr(subject, in_closure);
                for arm in arms {
                    self.scan_expr(&arm.pattern, in_closure);
                    self.scan_stmt(&arm.body, in_closure);
                }
                if let Some(d) = default_body {
                    self.scan_stmt(d, in_closure);
                }
            }
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => {
                if !in_closure {
                    self.mark_def(var_name, false);
                }
                self.scan_expr(iterable, in_closure);
                self.scan_block(body, in_closure);
            }
            StmtKind::Repeat { count, body } => {
                self.scan_expr(count, in_closure);
                self.scan_block(body, in_closure);
            }
            StmtKind::While { condition, body } => {
                self.scan_expr(condition, in_closure);
                self.scan_block(body, in_closure);
            }
            StmtKind::Function {
                name, params, body, ..
            } => {
                if !in_closure {
                    self.mark_def(name, false);
                }
                for p in params {
                    if let Some(def) = &p.default {
                        self.mark_escape(def, false);
                        self.scan_expr(def, in_closure);
                    }
                }
                self.scan_block(body, true);
            }
            StmtKind::Defer { cleanup, body } => {
                self.scan_block(body, in_closure);
                self.scan_block(cleanup, in_closure);
            }
            StmtKind::Raise(value) => self.scan_expr(value, in_closure),
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                self.scan_block(try_body, in_closure);
                if !in_closure {
                    self.mark_def(err_name, false);
                }
                self.scan_block(catch_body, in_closure);
            }
            StmtKind::Model { name, fields, .. } => {
                if !in_closure {
                    self.mark_def(name, false);
                }
                for f in fields {
                    if let Some(def) = &f.default {
                        self.mark_escape(def, false);
                        self.scan_expr(def, in_closure);
                    }
                }
            }
            StmtKind::Use(_)
            | StmtKind::Test { .. }
            | StmtKind::Return(None)
            | StmtKind::Break
            | StmtKind::Continue => {}
        }
    }

    fn scan_expr(&mut self, expr: &Expr, in_closure: bool) {
        match &expr.kind {
            ExprKind::Var(name) if in_closure => {
                if let Some(entry) = self.vars.get_mut(name) {
                    entry.captured = true;
                }
            }
            ExprKind::Template(parts) => {
                for p in parts {
                    if let TemplateExpr::Expr(e) = p {
                        self.scan_expr(e, in_closure);
                    }
                }
            }
            ExprKind::List(items) => {
                for it in items {
                    self.mark_escape(it, false);
                    self.scan_expr(it, in_closure);
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.mark_escape(v, false);
                    self.scan_expr(v, in_closure);
                }
            }
            ExprKind::Lambda { params, body } => {
                for p in params {
                    if let Some(def) = &p.default {
                        self.mark_escape(def, false);
                        self.scan_expr(def, in_closure);
                    }
                }
                self.scan_block(body, true);
            }
            ExprKind::Unary { expr: inner, .. } => self.scan_expr(inner, in_closure),
            ExprKind::Binary { left, right, .. } => {
                self.scan_expr(left, in_closure);
                self.scan_expr(right, in_closure);
            }
            ExprKind::Call { callee, args } => {
                let callee_summary = match &callee.kind {
                    ExprKind::Var(cname) if !self.vars.get(cname).is_some_and(|f| f.is_param) => {
                        self.fn_params.get(cname).zip(self.summaries.get(cname))
                    }
                    _ => None,
                };
                self.scan_expr(callee, in_closure);
                let mut pos_idx = 0usize;
                for a in args {
                    if let ExprKind::Var(name) = &a.value.kind
                        && let Some(entry) = self.vars.get_mut(name)
                    {
                        entry.passed = true;
                    }
                    if let Some((param_names, esc_flags)) = callee_summary {
                        let pidx = if let Some(aname) = &a.name {
                            param_names.iter().position(|p| p == aname)
                        } else {
                            let p = pos_idx;
                            pos_idx += 1;
                            Some(p)
                        };
                        if let Some(i) = pidx
                            && esc_flags.get(i).copied().unwrap_or(false)
                        {
                            self.mark_escape(&a.value, false);
                        }
                    }
                    self.scan_expr(&a.value, in_closure);
                }
            }
            ExprKind::Field { object, .. } => self.scan_expr(object, in_closure),
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                self.scan_expr(object, in_closure);
                if method == "add"
                    && let ExprKind::Var(name) = &object.kind
                    && let Some(entry) = self.vars.get_mut(name)
                {
                    entry.mutated = true;
                }
                for a in args {
                    if let ExprKind::Var(name) = &a.kind
                        && let Some(entry) = self.vars.get_mut(name)
                    {
                        entry.passed = true;
                    }
                    if method == "add" {
                        self.mark_escape(a, false);
                    }
                    self.scan_expr(a, in_closure);
                }
            }
            ExprKind::Index { object, index } => {
                self.scan_expr(object, in_closure);
                self.scan_expr(index, in_closure);
            }
            _ => {}
        }
    }
}
