//! `when f() needs {fs}:` — a static promise about which host capabilities a
//! function can reach, enforced by `kreal check`.
//!
//! A file that uses `needs` gives up function values, which makes every call
//! visible in the source. Whatever cannot be followed is rejected.

use std::collections::{HashMap, HashSet};

use crate::ast::{AssignTarget, Expr, ExprKind, Stmt, StmtKind, TemplateExpr, UseTarget};
use crate::error::KError;

const CAPS: [&str; 6] = ["clock", "dom", "env", "fs", "io", "rand"];
const HOST_MODULES: [&str; 4] = ["dom", "fs", "random", "sys"];
const PURE_MODULES: [&str; 3] = ["bit", "json", "math"];
const PURE_BUILTINS: [&str; 5] = ["len", "num", "range", "text", "type_of"];

pub fn check(stmts: &[Stmt]) -> Result<(), KError> {
    let mut file = File::default();
    let mut declares = false;
    for stmt in stmts {
        if let StmtKind::Function { name, needs, .. } = &stmt.kind {
            declares |= needs.is_some();
            file.top.insert(name.clone(), needs.clone());
        }
    }
    let mut any_nested = false;
    visit(stmts, &mut |s| {
        if let StmtKind::Function { needs: Some(_), .. } = &s.kind {
            any_nested = true;
        }
    });
    if !any_nested {
        return Ok(());
    }
    if !declares {
        return fail("'needs' is only supported on top-level functions", 1);
    }
    file.collect(stmts)?;
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Function {
                name,
                params,
                needs: Some(needs),
                body,
            } => {
                if let Some(bad) = needs.iter().find(|n| !CAPS.contains(&n.as_str())) {
                    return fail(format!("Unknown capability '{bad}'"), stmt.line);
                }
                let mut locals: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
                bound_names(body, &mut locals);
                let scope = Scope {
                    name,
                    allowed: needs,
                    locals,
                };
                file.block(body, Some(&scope))?;
                for p in params {
                    if let Some(def) = &p.default {
                        file.expr(def, Some(&scope), stmt.line)?;
                    }
                }
            }
            _ => file.stmt(stmt, None)?,
        }
    }
    Ok(())
}

fn is_literal(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Text(_)
            | ExprKind::Bool(_)
            | ExprKind::None
    )
}

fn fail<T>(msg: impl Into<String>, line: usize) -> Result<T, KError> {
    Err(KError::compile(msg.into(), line, 0))
}

/// Calls `f` on every statement, including those inside function bodies
/// (lambda bodies are expressions and are not visited).
fn visit(stmts: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    for stmt in stmts {
        f(stmt);
        match &stmt.kind {
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    visit(body, f);
                }
                if let Some(body) = else_body {
                    visit(body, f);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    visit(std::slice::from_ref(&arm.body), f);
                }
                if let Some(def) = default_body {
                    visit(std::slice::from_ref(def.as_ref()), f);
                }
            }
            StmtKind::ForEach { body, .. }
            | StmtKind::Repeat { body, .. }
            | StmtKind::While { body, .. }
            | StmtKind::Function { body, .. }
            | StmtKind::Test { body, .. } => visit(body, f),
            StmtKind::Defer { cleanup, body } => {
                visit(cleanup, f);
                visit(body, f);
            }
            StmtKind::Model { methods, .. } => {
                for m in methods {
                    visit(&m.body, f);
                }
            }
            StmtKind::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                visit(try_body, f);
                visit(catch_body, f);
            }
            _ => {}
        }
    }
}

fn bound_names(stmts: &[Stmt], out: &mut HashSet<String>) {
    visit(stmts, &mut |s| match &s.kind {
        StmtKind::Assign {
            target: AssignTarget::Var(name),
            ..
        }
        | StmtKind::Const { name, .. }
        | StmtKind::ForEach { var_name: name, .. }
        | StmtKind::TryCatch { err_name: name, .. } => {
            out.insert(name.clone());
        }
        _ => {}
    });
}

#[derive(Default)]
struct File {
    /// Top-level functions and what each declares.
    top: HashMap<String, Option<Vec<String>>>,
    functions: HashSet<String>,
    models: HashSet<String>,
    methods: HashSet<String>,
    rebound: HashSet<String>,
}

struct Scope<'a> {
    name: &'a str,
    allowed: &'a [String],
    locals: HashSet<String>,
}

impl Scope<'_> {
    fn require(&self, cap: &str, line: usize) -> Result<(), KError> {
        if self.allowed.iter().any(|a| a == cap) {
            return Ok(());
        }
        fail(
            format!(
                "'{}' uses '{cap}' but does not declare it in needs",
                self.name
            ),
            line,
        )
    }
}

impl File {
    fn collect(&mut self, stmts: &[Stmt]) -> Result<(), KError> {
        let mut problem = None;
        bound_names(stmts, &mut self.rebound);
        visit(stmts, &mut |s| match &s.kind {
            StmtKind::Use(UseTarget::File { .. }) => {
                problem = Some(("A file using 'needs' cannot import other files", s.line));
            }
            StmtKind::Function { name, params, .. } => {
                if !self.functions.insert(name.clone()) {
                    problem = Some(("A file using 'needs' cannot redefine a function", s.line));
                }
                self.rebound.extend(params.iter().map(|p| p.name.clone()));
            }
            StmtKind::Model {
                name,
                fields,
                methods,
            } => {
                self.models.insert(name.clone());
                if fields
                    .iter()
                    .filter_map(|f| f.default.as_ref())
                    .any(|d| !is_literal(d))
                {
                    problem = Some((
                        "A file using 'needs' allows only literal field defaults",
                        s.line,
                    ));
                }
                for m in methods {
                    if m.name == "map" || m.name == "filter" {
                        problem = Some((
                            "A file using 'needs' cannot define 'map' or 'filter' methods",
                            m.line,
                        ));
                    }
                    self.methods.insert(m.name.clone());
                    self.rebound.extend(m.params.iter().map(|p| p.name.clone()));
                }
            }
            _ => {}
        });
        // A rebound host module name would hide which calls reach the host.
        if let Some(name) = HOST_MODULES.iter().find(|m| {
            self.rebound.contains(**m) || self.functions.contains(**m) || self.models.contains(**m)
        }) {
            problem = Some((*name, 1));
        }
        if let Some((name, line)) = problem.filter(|p| HOST_MODULES.contains(&p.0)) {
            return fail(format!("A file using 'needs' cannot rebind '{name}'"), line);
        }
        match problem {
            Some((msg, line)) => fail(msg, line),
            None => Ok(()),
        }
    }

    fn block(&self, stmts: &[Stmt], scope: Option<&Scope>) -> Result<(), KError> {
        stmts.iter().try_for_each(|s| self.stmt(s, scope))
    }

    fn stmt(&self, stmt: &Stmt, scope: Option<&Scope>) -> Result<(), KError> {
        let line = stmt.line;
        let ex = |e: &Expr| self.expr(e, scope, line);
        match &stmt.kind {
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Var(_) => {}
                    AssignTarget::Field { object, .. } => ex(object)?,
                    AssignTarget::Index { object, index } => {
                        ex(object)?;
                        ex(index)?;
                    }
                }
                ex(value)
            }
            StmtKind::Print(value) | StmtKind::Show(value) => {
                if let Some(s) = scope {
                    s.require("io", line)?;
                }
                ex(value)
            }
            StmtKind::Const { value, .. }
            | StmtKind::Expr(value)
            | StmtKind::Raise(value)
            | StmtKind::Return(Some(value)) => ex(value),
            StmtKind::Assert { condition, message } => {
                ex(condition)?;
                message.as_ref().map_or(Ok(()), ex)
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (cond, body) in branches {
                    ex(cond)?;
                    self.block(body, scope)?;
                }
                else_body.as_ref().map_or(Ok(()), |b| self.block(b, scope))
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                ex(subject)?;
                for arm in arms {
                    ex(&arm.pattern)?;
                    self.stmt(&arm.body, scope)?;
                }
                default_body
                    .as_ref()
                    .map_or(Ok(()), |s| self.stmt(s, scope))
            }
            StmtKind::ForEach { iterable, body, .. } => {
                ex(iterable)?;
                self.block(body, scope)
            }
            StmtKind::Repeat { count: e, body }
            | StmtKind::While {
                condition: e, body, ..
            } => {
                ex(e)?;
                self.block(body, scope)
            }
            StmtKind::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                self.block(try_body, scope)?;
                self.block(catch_body, scope)
            }
            StmtKind::Function {
                params,
                needs,
                body,
                ..
            } => {
                if needs.is_some() {
                    return fail("'needs' is only supported on top-level functions", line);
                }
                if scope.is_some() {
                    return fail("A 'needs' function cannot define functions", line);
                }
                for def in params.iter().filter_map(|p| p.default.as_ref()) {
                    ex(def)?;
                }
                self.block(body, None)
            }
            StmtKind::Model { methods, .. } => {
                if scope.is_some() {
                    return fail("A 'needs' function cannot define models", line);
                }
                methods.iter().try_for_each(|m| self.block(&m.body, None))
            }
            StmtKind::Use(_) => match scope {
                Some(_) => fail("A 'needs' function cannot contain 'use'", line),
                None => Ok(()),
            },
            StmtKind::Defer { cleanup, body } => {
                self.block(body, scope)?;
                self.block(cleanup, scope)
            }
            StmtKind::Test { body, .. } => self.block(body, scope),
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => Ok(()),
        }
    }

    fn expr(&self, expr: &Expr, scope: Option<&Scope>, line: usize) -> Result<(), KError> {
        let go = |e: &Expr| self.expr(e, scope, line);
        match &expr.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Text(_)
            | ExprKind::Bool(_)
            | ExprKind::None => Ok(()),
            ExprKind::Var(name) => {
                if name == "input"
                    || self.functions.contains(name)
                    || HOST_MODULES.contains(&name.as_str())
                {
                    return fail(
                        format!("A file using 'needs' cannot use '{name}' as a value"),
                        line,
                    );
                }
                Ok(())
            }
            ExprKind::Template(parts) => parts.iter().try_for_each(|p| match p {
                TemplateExpr::Expr(e) => go(e),
                _ => Ok(()),
            }),
            ExprKind::List(items) => items.iter().try_for_each(go),
            ExprKind::Map(entries) => entries.iter().try_for_each(|(_, v)| go(v)),
            ExprKind::Lambda { .. } => fail(
                "A file using 'needs' allows lambdas only inside map() and filter()",
                line,
            ),
            ExprKind::Unary { expr: inner, .. } => go(inner),
            ExprKind::Binary { left, right, .. } => {
                go(left)?;
                go(right)
            }
            ExprKind::Index { object, index } => {
                go(object)?;
                go(index)
            }
            ExprKind::Field { object, name } => {
                if self.methods.contains(name) {
                    return fail(
                        format!("A file using 'needs' cannot use method '{name}' as a value"),
                        line,
                    );
                }
                go(object)
            }
            ExprKind::Call { callee, args } => {
                let ExprKind::Var(name) = &callee.kind else {
                    return match scope {
                        Some(_) => fail("A 'needs' function can only call named functions", line),
                        None => {
                            go(callee)?;
                            args.iter().try_for_each(|a| go(&a.value))
                        }
                    };
                };
                if let Some(s) = scope {
                    self.call(name, s, line)?;
                }
                args.iter().try_for_each(|a| go(&a.value))
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                let module = match &object.kind {
                    ExprKind::Var(n) if !self.rebound.contains(n) => Some(n.as_str()),
                    _ => None,
                };
                if let Some(m) = module.filter(|m| HOST_MODULES.contains(m)) {
                    if m == "dom" && method == "on_click" && scope.is_some() {
                        return fail("A 'needs' function cannot register callbacks", line);
                    }
                    if let Some(s) = scope {
                        match (m, method.as_str()) {
                            ("fs", _) => s.require("fs", line)?,
                            ("dom", _) => s.require("dom", line)?,
                            ("random", _) => s.require("rand", line)?,
                            ("sys", "time_ms") => s.require("clock", line)?,
                            _ => s.require("env", line)?,
                        }
                    }
                    return args.iter().try_for_each(go);
                }
                if !module.is_some_and(|m| PURE_MODULES.contains(&m)) {
                    go(object)?;
                    if scope.is_some() && self.methods.contains(method) {
                        return fail(
                            format!("A 'needs' function cannot call model method '{method}' yet"),
                            line,
                        );
                    }
                }
                let higher_order = method == "map" || method == "filter";
                args.iter().try_for_each(|arg| match &arg.kind {
                    ExprKind::Lambda { params, body } if higher_order => {
                        if params.iter().any(|p| p.default.is_some()) {
                            return fail("Lambda defaults are not allowed here", line);
                        }
                        self.block(body, scope)
                    }
                    ExprKind::Var(name) if higher_order && self.top.contains_key(name) => {
                        scope.map_or(Ok(()), |s| self.call(name, s, line))
                    }
                    _ => go(arg),
                })
            }
        }
    }

    fn call(&self, name: &str, scope: &Scope, line: usize) -> Result<(), KError> {
        if scope.locals.contains(name) {
            return fail(format!("Cannot verify call to local '{name}'"), line);
        }
        if let Some(declared) = self.top.get(name) {
            let Some(declared) = declared else {
                return fail(
                    format!("'{name}' is called here, so it needs a needs {{…}} clause"),
                    line,
                );
            };
            return declared.iter().try_for_each(|c| scope.require(c, line));
        }
        if self.models.contains(name) || PURE_BUILTINS.contains(&name) {
            return Ok(());
        }
        if name == "input" {
            return scope.require("io", line);
        }
        fail(format!("Cannot verify call to '{name}'"), line)
    }
}
