//! `when f() needs {fs} fails {not_found}:` — static promises about which host
//! capabilities a function can reach and which errors it can `raise`, enforced
//! by `kreal check`. Errors from the runtime itself (division by zero, a missing
//! file) are not tracked.
//!
//! A file that uses either clause gives up function values, which makes every call
//! visible in the source. Whatever cannot be followed is rejected.

use std::collections::{HashMap, HashSet};

use crate::ast::{AssignTarget, Expr, ExprKind, Stmt, StmtKind, TemplateExpr, UseTarget};
use crate::error::KError;

const CAPS: [&str; 7] = ["clock", "dom", "env", "fs", "io", "py", "rand"];
const HOST_MODULES: [&str; 5] = ["dom", "fs", "py", "random", "sys"];
const PURE_MODULES: [&str; 4] = ["bit", "json", "math", "path"];
const PURE_BUILTINS: [&str; 5] = ["len", "num", "range", "text", "type_of"];

pub fn check(stmts: &[Stmt]) -> Result<(), KError> {
    let mut file = File::default();
    let mut declares = false;
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Function {
                name, needs, fails, ..
            } => {
                declares |= needs.is_some() || fails.is_some();
                let clauses = Clauses {
                    needs: needs.clone(),
                    fails: fails.clone(),
                };
                file.top.insert(name.clone(), clauses);
            }
            StmtKind::Model { methods, .. } => {
                for m in methods {
                    declares |= m.needs.is_some() || m.fails.is_some();
                    file.method_clauses
                        .entry(m.name.clone())
                        .or_default()
                        .push(Clauses {
                            needs: m.needs.clone(),
                            fails: m.fails.clone(),
                        });
                }
            }
            _ => {}
        }
    }
    let mut anywhere = false;
    visit(stmts, &mut |s| match &s.kind {
        StmtKind::Function { needs, fails, .. } => {
            anywhere |= needs.is_some() || fails.is_some();
        }
        StmtKind::Model { methods, .. } => {
            anywhere |= methods
                .iter()
                .any(|m| m.needs.is_some() || m.fails.is_some());
        }
        _ => {}
    });
    if !anywhere {
        return Ok(());
    }
    if !declares {
        return fail(
            "'needs' and 'fails' are only for top-level functions and model methods",
            1,
        );
    }
    file.collect(stmts)?;
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Function {
                name,
                params,
                needs,
                fails,
                body,
            } if needs.is_some() || fails.is_some() => {
                let unknown = needs.iter().flatten().find(|n| !CAPS.contains(&n.as_str()));
                if let Some(bad) = unknown {
                    return fail(format!("Unknown capability '{bad}'"), stmt.line);
                }
                let mut locals: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
                bound_names(body, &mut locals);
                let scope = Scope {
                    name,
                    needs: needs.as_deref(),
                    fails: fails.as_deref(),
                    locals,
                    caught: false,
                };
                file.block(body, Some(&scope))?;
                for def in params.iter().filter_map(|p| p.default.as_ref()) {
                    file.expr(def, Some(&scope), stmt.line)?;
                }
            }
            _ => file.stmt(stmt, None)?,
        }
    }
    Ok(())
}

fn fn_caps(
    stmts: &[Stmt],
    direct: &crate::store::ModuleSummary,
) -> Vec<(String, Vec<&'static str>)> {
    let mut out = Vec::new();
    for stmt in stmts {
        let StmtKind::Function { name, body, .. } = &stmt.kind else {
            continue;
        };
        let mut uses = direct
            .symbols
            .iter()
            .find(|s| s.name == *name)
            .map(|s| s.caps.names())
            .unwrap_or_default();
        // The store counts only `input` as io; `check` counts output too.
        let mut writes = false;
        visit(body, &mut |s| {
            writes |= matches!(s.kind, StmtKind::Print(_) | StmtKind::Show(_));
        });
        if writes && !uses.contains(&"io") {
            uses.push("io");
            crate::sorting::merge_sort(&mut uses, |a, b| a < b);
        }
        out.push((name.clone(), uses));
    }
    out
}

/// One line per top-level function: what it declares, then what its own body
/// touches. Calls into other functions are not followed; `check` does that.
pub fn report(stmts: &[Stmt], direct: &crate::store::ModuleSummary) -> String {
    let caps = fn_caps(stmts, direct);
    let mut out = String::new();
    for (stmt, (_, uses)) in stmts
        .iter()
        .filter(|s| matches!(s.kind, StmtKind::Function { .. }))
        .zip(caps)
    {
        let StmtKind::Function {
            name, needs, fails, ..
        } = &stmt.kind
        else {
            continue;
        };
        out.push_str(name);
        for (word, list) in [("needs", needs), ("fails", fails)] {
            match list {
                Some(items) => out.push_str(&format!("  {word} {{{}}}", items.join(", "))),
                None => out.push_str(&format!("  {word} ?")),
            }
        }
        out.push_str(&format!("  uses {{{}}}\n", uses.join(", ")));
    }
    out
}

type FnCaps = (String, Vec<&'static str>);

fn find_caps<'a>(caps: &'a [FnCaps], name: &str) -> Option<&'a Vec<&'static str>> {
    let at = caps.binary_search_by(|c| c.0.as_str().cmp(name)).ok()?;
    Some(&caps[at].1)
}

/// Compares direct capabilities of top-level functions between two revisions.
/// Returns `(formatted_diff, widened)` where `widened` is true if any function
/// gained a capability (including a newly added function that uses one).
pub fn diff_caps(
    old_stmts: &[Stmt],
    old_sum: &crate::store::ModuleSummary,
    new_stmts: &[Stmt],
    new_sum: &crate::store::ModuleSummary,
) -> (String, bool) {
    // Sorted by name; a redefined function keeps its last definition.
    let by_name = |stmts, sum| {
        let mut caps = fn_caps(stmts, sum);
        caps.reverse();
        crate::sorting::sort_by(&mut caps, |a, b| a.0 < b.0);
        caps.dedup_by(|b, a| a.0 == b.0);
        caps
    };
    let old_caps = by_name(old_stmts, old_sum);
    let new_caps = by_name(new_stmts, new_sum);
    let mut out = String::new();
    let mut widened = false;
    for (name, new_uses) in &new_caps {
        match find_caps(&old_caps, name) {
            None if !new_uses.is_empty() => {
                widened = true;
                out.push_str(&format!("+ {name}  {{{}}}\n", new_uses.join(", ")));
            }
            Some(old_uses) if old_uses != new_uses => {
                let mut parts = Vec::new();
                for &c in new_uses {
                    if !old_uses.contains(&c) {
                        widened = true;
                        parts.push(format!("+{c}"));
                    }
                }
                for &c in old_uses {
                    if !new_uses.contains(&c) {
                        parts.push(format!("-{c}"));
                    }
                }
                out.push_str(&format!("~ {name}  {}\n", parts.join(" ")));
            }
            _ => {}
        }
    }
    for (name, old_uses) in &old_caps {
        if find_caps(&new_caps, name).is_none() && !old_uses.is_empty() {
            out.push_str(&format!("- {name}  {{{}}}\n", old_uses.join(", ")));
        }
    }
    (out, widened)
}

/// The tag of `raise "tag: detail"`, when it can be read from the source.
fn raised_tag(value: &Expr) -> Option<&str> {
    let text = match &value.kind {
        ExprKind::Text(s) => s,
        ExprKind::Template(parts) => match parts.first() {
            Some(TemplateExpr::Literal(s)) => s,
            _ => return None,
        },
        _ => return None,
    };
    let tag = text.split_once(':')?.0;
    let word = !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    word.then_some(tag)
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

#[derive(Default, Clone)]
struct Clauses {
    needs: Option<Vec<String>>,
    fails: Option<Vec<String>>,
}

#[derive(Default)]
struct File {
    /// Top-level functions and what each declares.
    top: HashMap<String, Clauses>,
    /// Model methods by name; calling `x.m()` must satisfy every definition.
    method_clauses: HashMap<String, Vec<Clauses>>,
    functions: HashSet<String>,
    models: HashSet<String>,
    methods: HashSet<String>,
    rebound: HashSet<String>,
}

struct Scope<'a> {
    name: &'a str,
    needs: Option<&'a [String]>,
    fails: Option<&'a [String]>,
    locals: HashSet<String>,
    /// Inside a `try` body, where a raised error cannot leave the function.
    caught: bool,
}

impl Scope<'_> {
    /// The tags this code may let escape, if it promises anything.
    fn escaping(&self) -> Option<&[String]> {
        self.fails.filter(|_| !self.caught)
    }

    fn require_tag(&self, tag: &str, line: usize) -> Result<(), KError> {
        if self.escaping().is_none_or(|f| f.iter().any(|t| t == tag)) {
            return Ok(());
        }
        fail(
            format!(
                "'{}' raises '{tag}' but does not declare it in fails",
                self.name
            ),
            line,
        )
    }

    fn require(&self, cap: &str, line: usize) -> Result<(), KError> {
        if self.needs.is_none_or(|n| n.iter().any(|a| a == cap)) {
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
                problem = Some((
                    "A file using 'needs' or 'fails' cannot import other files",
                    s.line,
                ));
            }
            StmtKind::Function { name, params, .. } => {
                if !self.functions.insert(name.clone()) {
                    problem = Some((
                        "A file using 'needs' or 'fails' cannot redefine a function",
                        s.line,
                    ));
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
                        "A file using 'needs' or 'fails' allows only literal field defaults",
                        s.line,
                    ));
                }
                for m in methods {
                    if m.name == "map" || m.name == "filter" {
                        problem = Some((
                            "A file using 'needs' or 'fails' cannot define 'map' or 'filter' methods",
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
            return fail(
                format!("A file using 'needs' or 'fails' cannot rebind '{name}'"),
                line,
            );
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
            | StmtKind::Return(Some(value)) => ex(value),
            StmtKind::Raise(value) => {
                if let Some(s) = scope.filter(|s| s.escaping().is_some()) {
                    let Some(tag) = raised_tag(value) else {
                        return fail(
                            "In a 'fails' function, raise text that starts with \"tag:\"",
                            line,
                        );
                    };
                    s.require_tag(tag, line)?;
                }
                ex(value)
            }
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
                let inside = scope.map(|s| Scope {
                    name: s.name,
                    needs: s.needs,
                    fails: s.fails,
                    locals: s.locals.clone(),
                    caught: true,
                });
                self.block(try_body, inside.as_ref())?;
                self.block(catch_body, scope)
            }
            StmtKind::Function {
                params,
                needs,
                fails,
                body,
                ..
            } => {
                if needs.is_some() || fails.is_some() {
                    return fail("'needs' and 'fails' are only for top-level functions", line);
                }
                if scope.is_some() {
                    return fail("A 'needs' function cannot define functions", line);
                }
                for def in params.iter().filter_map(|p| p.default.as_ref()) {
                    ex(def)?;
                }
                self.block(body, None)
            }
            StmtKind::Model { name, methods, .. } => {
                if scope.is_some() {
                    return fail("A 'needs' function cannot define models", line);
                }
                for m in methods {
                    if m.needs.is_some() || m.fails.is_some() {
                        let unknown = m
                            .needs
                            .iter()
                            .flatten()
                            .find(|n| !CAPS.contains(&n.as_str()));
                        if let Some(bad) = unknown {
                            return fail(format!("Unknown capability '{bad}'"), m.line);
                        }
                        let mut locals: HashSet<String> =
                            m.params.iter().map(|p| p.name.clone()).collect();
                        locals.insert("self".to_string());
                        bound_names(&m.body, &mut locals);
                        let mname = format!("{name}.{}", m.name);
                        let mscope = Scope {
                            name: &mname,
                            needs: m.needs.as_deref(),
                            fails: m.fails.as_deref(),
                            locals,
                            caught: false,
                        };
                        self.block(&m.body, Some(&mscope))?;
                        for def in m.params.iter().filter_map(|p| p.default.as_ref()) {
                            self.expr(def, Some(&mscope), m.line)?;
                        }
                    } else {
                        self.block(&m.body, None)?;
                    }
                }
                Ok(())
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
                        format!("A file using 'needs' or 'fails' cannot use '{name}' as a value"),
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
                "A file using 'needs' or 'fails' allows lambdas only inside map() and filter()",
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
                        format!(
                            "A file using 'needs' or 'fails' cannot use method '{name}' as a value"
                        ),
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
                            ("py", _) => s.require("py", line)?,
                            ("sys", "time_ms" | "monotonic_ms") => s.require("clock", line)?,
                            ("sys", "eprint" | "read_line" | "write") => s.require("io", line)?,
                            _ => s.require("env", line)?,
                        }
                    }
                    return args.iter().try_for_each(go);
                }
                if !module.is_some_and(|m| PURE_MODULES.contains(&m)) {
                    go(object)?;
                    let checked =
                        scope.is_some_and(|s| s.needs.is_some() || s.escaping().is_some());
                    if checked
                        && self.methods.contains(method)
                        && let Some(s) = scope
                    {
                        self.check_method_call(method, s, line)?;
                    }
                }
                let higher_order = method == "map" || method == "filter";
                args.iter().try_for_each(|arg| match &arg.kind {
                    ExprKind::Lambda { params, body } if higher_order => {
                        if params.iter().any(|p| p.default.is_some()) {
                            return fail("Lambda defaults are not allowed here", line);
                        }
                        let inner = scope.map(|s| {
                            let mut locals = s.locals.clone();
                            locals.extend(params.iter().map(|p| p.name.clone()));
                            Scope {
                                name: s.name,
                                needs: s.needs,
                                fails: s.fails,
                                locals,
                                caught: s.caught,
                            }
                        });
                        self.block(body, inner.as_ref())
                    }
                    ExprKind::Var(name) if higher_order && self.top.contains_key(name) => {
                        scope.map_or(Ok(()), |s| self.call(name, s, line))
                    }
                    _ => go(arg),
                })
            }
        }
    }

    fn check_method_call(&self, method: &str, scope: &Scope, line: usize) -> Result<(), KError> {
        let Some(defs) = self.method_clauses.get(method) else {
            return fail(
                format!("Cannot verify call to model method '{method}'"),
                line,
            );
        };
        for callee in defs {
            if scope.needs.is_some() {
                let Some(needs) = &callee.needs else {
                    return fail(
                        format!(
                            "Model method '{method}' is called here, so it needs a needs {{…}} clause"
                        ),
                        line,
                    );
                };
                needs.iter().try_for_each(|c| scope.require(c, line))?;
            }
            if scope.escaping().is_some() {
                let Some(fails) = &callee.fails else {
                    return fail(
                        format!(
                            "Model method '{method}' is called here, so it needs a fails {{…}} clause"
                        ),
                        line,
                    );
                };
                fails.iter().try_for_each(|t| scope.require_tag(t, line))?;
            }
        }
        Ok(())
    }

    fn call(&self, name: &str, scope: &Scope, line: usize) -> Result<(), KError> {
        if scope.locals.contains(name) {
            return fail(format!("Cannot verify call to local '{name}'"), line);
        }
        if let Some(callee) = self.top.get(name) {
            if scope.needs.is_some() {
                let Some(needs) = &callee.needs else {
                    return fail(
                        format!("'{name}' is called here, so it needs a needs {{…}} clause"),
                        line,
                    );
                };
                needs.iter().try_for_each(|c| scope.require(c, line))?;
            }
            if scope.escaping().is_some() {
                let Some(fails) = &callee.fails else {
                    return fail(
                        format!("'{name}' is called here, so it needs a fails {{…}} clause"),
                        line,
                    );
                };
                fails.iter().try_for_each(|t| scope.require_tag(t, line))?;
            }
            return Ok(());
        }
        if self.models.contains(name) || PURE_BUILTINS.contains(&name) {
            return Ok(());
        }
        if name == "input" {
            return scope.require("io", line);
        }
        if scope.needs.is_none() && scope.caught {
            return Ok(());
        }
        fail(format!("Cannot verify call to '{name}'"), line)
    }
}
