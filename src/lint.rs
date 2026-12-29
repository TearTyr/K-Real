//! Single-pass fact table and provable checks for `kreal check`.
//!
//! Errors block (`use-before-set`); warnings only report (`dead-code`,
//! `unused-import`, `defer-raise`, `empty-test`). Any case that cannot be
//! proven stays quiet.

use std::collections::HashSet;

use crate::ast::{AssignTarget, Expr, ExprKind, Stmt, StmtKind, TemplateExpr, UseTarget};
use crate::error::KError;
use crate::json::push_json_string;
use crate::value::BUILTIN_NAMES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LintReport {
    pub errors: Vec<Finding>,
    pub warnings: Vec<Finding>,
}

/// Runs the fact-table collector and all provable lints over `stmts`.
pub fn check(stmts: &[Stmt]) -> LintReport {
    let facts = collect_facts(stmts);
    let mut report = LintReport::default();

    check_dead_block(stmts, &mut report.warnings);

    for (name, line) in &facts.imports {
        if !name.starts_with('_') && !facts.reads.contains(name) {
            report.warnings.push(Finding {
                code: "unused-import",
                line: *line,
                message: format!("Import '{name}' is never used"),
            });
        }
    }

    for &(line, has_uncaught_raise) in &facts.defers {
        if has_uncaught_raise {
            report.warnings.push(Finding {
                code: "defer-raise",
                line,
                message: "'defer' cleanup contains 'raise', which can hide an error".to_string(),
            });
        }
    }

    for (name, line, has_check) in &facts.tests {
        if !has_check {
            report.warnings.push(Finding {
                code: "empty-test",
                line: *line,
                message: format!("Test '{name}' has no 'assert' or call"),
            });
        }
    }

    for fn_fact in &facts.fns {
        if fn_fact.has_closure {
            continue;
        }
        let locals: HashSet<&str> = fn_fact
            .locals
            .iter()
            .map(String::as_str)
            .filter(|n| !facts.top_globals.contains(*n))
            .collect();
        let mut def: HashSet<&str> = fn_fact.params.iter().map(String::as_str).collect();
        let uncertain: HashSet<&str> = HashSet::new();
        let mut flow = FlowCtx {
            locals: &locals,
            uncertain: &uncertain,
            errors: &mut report.errors,
        };
        flow.block(fn_fact.body, &mut def);
    }

    report
}

pub fn warnings_json(warnings: &[Finding]) -> Result<String, KError> {
    let mut out = String::from("[");
    for (idx, w) in warnings.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(r#"{"code":"#);
        push_json_string(&mut out, w.code, 0)?;
        out.push_str(r#","line":"#);
        out.push_str(&w.line.to_string());
        out.push_str(r#","message":"#);
        push_json_string(&mut out, &w.message, 0)?;
        out.push('}');
    }
    out.push(']');
    Ok(out)
}

struct FnFacts<'a> {
    params: Vec<String>,
    locals: HashSet<String>,
    has_closure: bool,
    body: &'a [Stmt],
}

#[derive(Default)]
struct FileFacts<'a> {
    top_globals: HashSet<String>,
    imports: Vec<(String, usize)>,
    reads: HashSet<String>,
    fns: Vec<FnFacts<'a>>,
    defers: Vec<(usize, bool)>,
    tests: Vec<(String, usize, bool)>,
}

fn collect_facts(stmts: &[Stmt]) -> FileFacts<'_> {
    let mut facts = FileFacts::default();
    for &b in &BUILTIN_NAMES {
        facts.top_globals.insert(b.to_string());
    }
    collect_top_globals(stmts, &mut facts.top_globals);

    let mut collector = FactCollector { facts: &mut facts };
    collector.block(stmts, true, None);
    facts
}

fn collect_top_globals(stmts: &[Stmt], out: &mut HashSet<String>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            }
            | StmtKind::Const { name, .. }
            | StmtKind::Function { name, .. }
            | StmtKind::Model { name, .. } => {
                out.insert(name.clone());
            }
            StmtKind::Use(target) => {
                if let Some(name) = use_binding_name(target) {
                    out.insert(name);
                }
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, b) in branches {
                    collect_top_globals(b, out);
                }
                if let Some(b) = else_body {
                    collect_top_globals(b, out);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_top_globals(std::slice::from_ref(&arm.body), out);
                }
                if let Some(d) = default_body {
                    collect_top_globals(std::slice::from_ref(d.as_ref()), out);
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                out.insert(var_name.clone());
                collect_top_globals(body, out);
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_top_globals(body, out);
            }
            StmtKind::Defer { cleanup, body } => {
                collect_top_globals(body, out);
                collect_top_globals(cleanup, out);
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                collect_top_globals(try_body, out);
                out.insert(err_name.clone());
                collect_top_globals(catch_body, out);
            }
            _ => {}
        }
    }
}

fn use_binding_name(target: &UseTarget) -> Option<String> {
    match target {
        UseTarget::Module(segs) => segs.last().cloned(),
        UseTarget::File { path, alias } => {
            if let Some(a) = alias {
                return Some(a.clone());
            }
            let file = path.rsplit(['/', '\\']).next().unwrap_or("");
            let stem = file.strip_suffix(".kr").unwrap_or(file);
            (!stem.is_empty()).then(|| stem.to_string())
        }
    }
}

struct FactCollector<'a, 'b> {
    facts: &'a mut FileFacts<'b>,
}

impl<'b> FactCollector<'_, 'b> {
    fn block(&mut self, stmts: &'b [Stmt], is_top: bool, fn_acc: Option<&mut FnFacts<'b>>) {
        let mut acc = fn_acc;
        for stmt in stmts {
            self.stmt(stmt, is_top, acc.as_deref_mut());
        }
    }

    fn stmt(&mut self, stmt: &'b Stmt, is_top: bool, fn_acc: Option<&mut FnFacts<'b>>) {
        match &stmt.kind {
            StmtKind::Assign { target, op, value } => {
                let mut acc = fn_acc;
                match target {
                    AssignTarget::Var(name) => {
                        if op.is_some() {
                            self.facts.reads.insert(name.clone());
                        }
                        if let Some(a) = acc.as_deref_mut() {
                            a.locals.insert(name.clone());
                        }
                    }
                    AssignTarget::Field { object, .. } => {
                        self.expr(object, acc.as_deref_mut());
                    }
                    AssignTarget::Index { object, index } => {
                        self.expr(object, acc.as_deref_mut());
                        self.expr(index, acc.as_deref_mut());
                    }
                }
                self.expr(value, acc);
            }
            StmtKind::Const { name, value } => {
                let mut acc = fn_acc;
                if let Some(a) = acc.as_deref_mut() {
                    a.locals.insert(name.clone());
                }
                self.expr(value, acc);
            }
            StmtKind::Print(e) | StmtKind::Show(e) | StmtKind::Raise(e) | StmtKind::Expr(e) => {
                self.expr(e, fn_acc);
            }
            StmtKind::Assert { condition, message } => {
                let mut acc = fn_acc;
                self.expr(condition, acc.as_deref_mut());
                if let Some(m) = message {
                    self.expr(m, acc);
                }
            }
            StmtKind::Return(Some(e)) => self.expr(e, fn_acc),
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => {}
            StmtKind::Use(target) => {
                if let Some(name) = use_binding_name(target) {
                    if is_top {
                        self.facts.imports.push((name, stmt.line));
                    } else if let Some(acc) = fn_acc {
                        acc.locals.insert(name);
                    }
                }
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut acc = fn_acc;
                for (cond, body) in branches {
                    self.expr(cond, acc.as_deref_mut());
                    self.block(body, false, acc.as_deref_mut());
                }
                if let Some(b) = else_body {
                    self.block(b, false, acc);
                }
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                let mut acc = fn_acc;
                self.expr(subject, acc.as_deref_mut());
                for arm in arms {
                    self.expr(&arm.pattern, acc.as_deref_mut());
                    self.stmt(&arm.body, false, acc.as_deref_mut());
                }
                if let Some(d) = default_body {
                    self.stmt(d, false, acc);
                }
            }
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => {
                let mut acc = fn_acc;
                if let Some(a) = acc.as_deref_mut() {
                    a.locals.insert(var_name.clone());
                }
                self.expr(iterable, acc.as_deref_mut());
                self.block(body, false, acc);
            }
            StmtKind::Repeat { count: e, body }
            | StmtKind::While {
                condition: e, body, ..
            } => {
                let mut acc = fn_acc;
                self.expr(e, acc.as_deref_mut());
                self.block(body, false, acc);
            }
            StmtKind::Defer { cleanup, body } => {
                self.facts
                    .defers
                    .push((stmt.line, has_uncaught_raise(cleanup)));
                let mut acc = fn_acc;
                self.block(body, false, acc.as_deref_mut());
                self.block(cleanup, false, acc);
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                let mut acc = fn_acc;
                self.block(try_body, false, acc.as_deref_mut());
                if let Some(a) = acc.as_deref_mut() {
                    a.locals.insert(err_name.clone());
                }
                self.block(catch_body, false, acc);
            }
            StmtKind::Function {
                name, params, body, ..
            } => {
                if let Some(a) = fn_acc {
                    a.locals.insert(name.clone());
                    a.has_closure = true;
                    for p in params {
                        if let Some(d) = &p.default {
                            self.expr(d, None);
                        }
                    }
                    self.block(body, false, None);
                } else {
                    let mut child = FnFacts {
                        params: params.iter().map(|p| p.name.clone()).collect(),
                        locals: HashSet::new(),
                        has_closure: false,
                        body,
                    };
                    for p in params {
                        if let Some(d) = &p.default {
                            self.expr(d, Some(&mut child));
                        }
                    }
                    self.block(body, false, Some(&mut child));
                    if is_top {
                        self.facts.fns.push(child);
                    }
                }
            }
            StmtKind::Model {
                name,
                fields,
                methods,
            } => {
                let mut acc = fn_acc;
                if let Some(a) = acc.as_deref_mut() {
                    a.locals.insert(name.clone());
                }
                for f in fields {
                    if let Some(d) = &f.default {
                        self.expr(d, acc.as_deref_mut());
                    }
                }
                for m in methods {
                    for p in &m.params {
                        if let Some(d) = &p.default {
                            self.expr(d, None);
                        }
                    }
                    self.block(&m.body, false, None);
                }
            }
            StmtKind::Test { name, body, .. } => {
                self.facts
                    .tests
                    .push((name.clone(), stmt.line, has_assert_or_call(body)));
                self.block(body, false, None);
            }
        }
    }

    fn expr(&mut self, expr: &'b Expr, fn_acc: Option<&mut FnFacts<'b>>) {
        let mut acc = fn_acc;
        match &expr.kind {
            ExprKind::Var(name) => {
                self.facts.reads.insert(name.clone());
            }
            ExprKind::Lambda { params, body } => {
                if let Some(a) = acc.as_deref_mut() {
                    a.has_closure = true;
                }
                for p in params {
                    if let Some(d) = &p.default {
                        self.expr(d, None);
                    }
                }
                self.block(body, false, None);
            }
            ExprKind::Template(parts) => {
                for p in parts {
                    if let TemplateExpr::Expr(e) = p {
                        self.expr(e, acc.as_deref_mut());
                    }
                }
            }
            ExprKind::List(items) => {
                for it in items {
                    self.expr(it, acc.as_deref_mut());
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.expr(v, acc.as_deref_mut());
                }
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Field { object: inner, .. } => {
                self.expr(inner, acc);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, acc.as_deref_mut());
                self.expr(right, acc);
            }
            ExprKind::Index { object, index } => {
                self.expr(object, acc.as_deref_mut());
                self.expr(index, acc);
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee, acc.as_deref_mut());
                for a in args {
                    self.expr(&a.value, acc.as_deref_mut());
                }
            }
            ExprKind::MethodCall { object, args, .. } => {
                self.expr(object, acc.as_deref_mut());
                for a in args {
                    self.expr(a, acc.as_deref_mut());
                }
            }
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Text(_)
            | ExprKind::Bool(_)
            | ExprKind::None => {}
        }
    }
}

fn check_dead_block(stmts: &[Stmt], out: &mut Vec<Finding>) {
    let mut terminated = false;
    for stmt in stmts {
        if terminated {
            out.push(Finding {
                code: "dead-code",
                line: stmt.line,
                message: "Unreachable statement".to_string(),
            });
            return;
        }
        match &stmt.kind {
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, b) in branches {
                    check_dead_block(b, out);
                }
                if let Some(b) = else_body {
                    check_dead_block(b, out);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    check_dead_block(std::slice::from_ref(&arm.body), out);
                }
                if let Some(d) = default_body {
                    check_dead_block(std::slice::from_ref(d.as_ref()), out);
                }
            }
            StmtKind::ForEach { body, .. }
            | StmtKind::Repeat { body, .. }
            | StmtKind::While { body, .. }
            | StmtKind::Function { body, .. }
            | StmtKind::Test { body, .. } => check_dead_block(body, out),
            StmtKind::Model { methods, .. } => {
                for m in methods {
                    check_dead_block(&m.body, out);
                }
            }
            StmtKind::Defer { cleanup, body } => {
                check_dead_block(cleanup, out);
                check_dead_block(body, out);
            }
            StmtKind::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                check_dead_block(try_body, out);
                check_dead_block(catch_body, out);
            }
            _ => {}
        }
        if always_exits(stmt) {
            terminated = true;
        }
    }
}

fn always_exits(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Return(_) | StmtKind::Raise(_) | StmtKind::Break | StmtKind::Continue => true,
        StmtKind::If {
            branches,
            else_body: Some(else_body),
        } => branches.iter().all(|(_, b)| block_always_exits(b)) && block_always_exits(else_body),
        StmtKind::Match {
            arms,
            default_body: Some(def),
            ..
        } => arms.iter().all(|a| always_exits(&a.body)) && always_exits(def),
        StmtKind::Defer { body, .. } => block_always_exits(body),
        _ => false,
    }
}

fn block_always_exits(stmts: &[Stmt]) -> bool {
    stmts.iter().any(always_exits)
}

fn has_uncaught_raise(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Raise(_) => true,
        StmtKind::TryCatch { catch_body, .. } => has_uncaught_raise(catch_body),
        StmtKind::If {
            branches,
            else_body,
        } => {
            branches.iter().any(|(_, b)| has_uncaught_raise(b))
                || else_body.as_deref().is_some_and(has_uncaught_raise)
        }
        StmtKind::Match {
            arms, default_body, ..
        } => {
            arms.iter()
                .any(|a| has_uncaught_raise(std::slice::from_ref(&a.body)))
                || default_body
                    .as_deref()
                    .is_some_and(|d| has_uncaught_raise(std::slice::from_ref(d)))
        }
        StmtKind::ForEach { body, .. }
        | StmtKind::Repeat { body, .. }
        | StmtKind::While { body, .. } => has_uncaught_raise(body),
        _ => false,
    })
}

fn has_assert_or_call(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match &s.kind {
        StmtKind::Assert { .. } => true,
        StmtKind::Expr(e)
        | StmtKind::Print(e)
        | StmtKind::Show(e)
        | StmtKind::Raise(e)
        | StmtKind::Const { value: e, .. } => expr_has_call(e),
        StmtKind::Assign { target, value, .. } => {
            expr_has_call(value)
                || match target {
                    AssignTarget::Var(_) => false,
                    AssignTarget::Field { object, .. } => expr_has_call(object),
                    AssignTarget::Index { object, index } => {
                        expr_has_call(object) || expr_has_call(index)
                    }
                }
        }
        StmtKind::Return(Some(e)) => expr_has_call(e),
        StmtKind::If {
            branches,
            else_body,
        } => {
            branches
                .iter()
                .any(|(c, b)| expr_has_call(c) || has_assert_or_call(b))
                || else_body.as_deref().is_some_and(has_assert_or_call)
        }
        StmtKind::Match {
            subject,
            arms,
            default_body,
        } => {
            expr_has_call(subject)
                || arms.iter().any(|a| {
                    expr_has_call(&a.pattern) || has_assert_or_call(std::slice::from_ref(&a.body))
                })
                || default_body
                    .as_deref()
                    .is_some_and(|d| has_assert_or_call(std::slice::from_ref(d)))
        }
        StmtKind::ForEach { iterable, body, .. } => {
            expr_has_call(iterable) || has_assert_or_call(body)
        }
        StmtKind::Repeat { count: e, body }
        | StmtKind::While {
            condition: e, body, ..
        } => expr_has_call(e) || has_assert_or_call(body),
        StmtKind::Defer { cleanup, body } => {
            has_assert_or_call(cleanup) || has_assert_or_call(body)
        }
        StmtKind::TryCatch {
            try_body,
            catch_body,
            ..
        } => has_assert_or_call(try_body) || has_assert_or_call(catch_body),
        _ => false,
    })
}

fn expr_has_call(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { .. } | ExprKind::MethodCall { .. } => true,
        ExprKind::Unary { expr: inner, .. } | ExprKind::Field { object: inner, .. } => {
            expr_has_call(inner)
        }
        ExprKind::Binary { left, right, .. } => expr_has_call(left) || expr_has_call(right),
        ExprKind::Index { object, index } => expr_has_call(object) || expr_has_call(index),
        ExprKind::List(items) => items.iter().any(expr_has_call),
        ExprKind::Map(entries) => entries.iter().any(|(_, v)| expr_has_call(v)),
        ExprKind::Template(parts) => parts.iter().any(|p| match p {
            TemplateExpr::Expr(e) => expr_has_call(e),
            TemplateExpr::Literal(_) => false,
        }),
        _ => false,
    }
}

struct FlowCtx<'a, 'b> {
    locals: &'a HashSet<&'b str>,
    uncertain: &'a HashSet<&'b str>,
    errors: &'a mut Vec<Finding>,
}

impl<'b> FlowCtx<'_, 'b> {
    fn check_read(&mut self, name: &str, line: usize, def: &HashSet<&'b str>) {
        if self.locals.contains(name) && !self.uncertain.contains(name) && !def.contains(name) {
            self.errors.push(Finding {
                code: "use-before-set",
                line,
                message: format!("'{name}' may be used before it is set"),
            });
        }
    }

    fn expr(&mut self, expr: &'b Expr, def: &HashSet<&'b str>) {
        match &expr.kind {
            ExprKind::Var(name) => self.check_read(name, expr.line, def),
            ExprKind::Template(parts) => {
                for p in parts {
                    if let TemplateExpr::Expr(e) = p {
                        self.expr(e, def);
                    }
                }
            }
            ExprKind::List(items) => {
                for it in items {
                    self.expr(it, def);
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.expr(v, def);
                }
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Field { object: inner, .. } => {
                self.expr(inner, def);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, def);
                self.expr(right, def);
            }
            ExprKind::Index { object, index } => {
                self.expr(object, def);
                self.expr(index, def);
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee, def);
                for a in args {
                    self.expr(&a.value, def);
                }
            }
            ExprKind::MethodCall { object, args, .. } => {
                self.expr(object, def);
                for a in args {
                    self.expr(a, def);
                }
            }
            _ => {}
        }
    }

    /// Returns `true` if the block always exits.
    fn block(&mut self, stmts: &'b [Stmt], def: &mut HashSet<&'b str>) -> bool {
        for stmt in stmts {
            if self.stmt(stmt, def) {
                return true;
            }
        }
        false
    }

    fn stmt(&mut self, stmt: &'b Stmt, def: &mut HashSet<&'b str>) -> bool {
        match &stmt.kind {
            StmtKind::Assign { target, op, value } => {
                match target {
                    AssignTarget::Var(name) => {
                        if op.is_some() {
                            self.check_read(name, stmt.line, def);
                        }
                        self.expr(value, def);
                        def.insert(name.as_str());
                    }
                    AssignTarget::Field { object, .. } => {
                        self.expr(object, def);
                        self.expr(value, def);
                    }
                    AssignTarget::Index { object, index } => {
                        self.expr(object, def);
                        self.expr(index, def);
                        self.expr(value, def);
                    }
                }
                false
            }
            StmtKind::Const { name, value } => {
                self.expr(value, def);
                def.insert(name.as_str());
                false
            }
            StmtKind::Print(e) | StmtKind::Show(e) | StmtKind::Expr(e) => {
                self.expr(e, def);
                false
            }
            StmtKind::Assert { condition, message } => {
                self.expr(condition, def);
                if let Some(m) = message {
                    self.expr(m, def);
                }
                false
            }
            StmtKind::Raise(e) => {
                self.expr(e, def);
                true
            }
            StmtKind::Return(opt) => {
                if let Some(e) = opt {
                    self.expr(e, def);
                }
                true
            }
            StmtKind::Break | StmtKind::Continue => true,
            StmtKind::Use(target) => {
                if let Some(name) = use_binding_name(target)
                    && let Some(&k) = self.locals.iter().find(|&&l| l == name)
                {
                    def.insert(k);
                }
                false
            }
            StmtKind::Model { name, fields, .. } => {
                for f in fields {
                    if let Some(d) = &f.default {
                        self.expr(d, def);
                    }
                }
                def.insert(name.as_str());
                false
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut ends = Vec::new();
                for (cond, body) in branches {
                    self.expr(cond, def);
                    let mut bdef = def.clone();
                    if !self.block(body, &mut bdef) {
                        ends.push(bdef);
                    }
                }
                if let Some(eb) = else_body {
                    let mut edef = def.clone();
                    if !self.block(eb, &mut edef) {
                        ends.push(edef);
                    }
                    if ends.is_empty() {
                        return true;
                    }
                    *def = intersect_all(ends);
                }
                false
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                self.expr(subject, def);
                let mut ends = Vec::new();
                for arm in arms {
                    self.expr(&arm.pattern, def);
                    let mut adef = def.clone();
                    if !self.stmt(&arm.body, &mut adef) {
                        ends.push(adef);
                    }
                }
                if let Some(db) = default_body {
                    let mut ddef = def.clone();
                    if !self.stmt(db, &mut ddef) {
                        ends.push(ddef);
                    }
                    if ends.is_empty() {
                        return true;
                    }
                    *def = intersect_all(ends);
                }
                false
            }
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => {
                self.expr(iterable, def);
                let mut inner_uncertain = self.uncertain.clone();
                collect_written(body, &mut inner_uncertain);
                let mut inner_def = def.clone();
                inner_def.insert(var_name.as_str());
                let mut inner = FlowCtx {
                    locals: self.locals,
                    uncertain: &inner_uncertain,
                    errors: self.errors,
                };
                let _ = inner.block(body, &mut inner_def);
                false
            }
            StmtKind::Repeat { count: e, body }
            | StmtKind::While {
                condition: e, body, ..
            } => {
                self.expr(e, def);
                let mut inner_uncertain = self.uncertain.clone();
                collect_written(body, &mut inner_uncertain);
                let mut inner_def = def.clone();
                let mut inner = FlowCtx {
                    locals: self.locals,
                    uncertain: &inner_uncertain,
                    errors: self.errors,
                };
                let _ = inner.block(body, &mut inner_def);
                false
            }
            StmtKind::Defer { cleanup, body } => {
                let mut cdef = def.clone();
                let _ = self.block(cleanup, &mut cdef);
                self.block(body, def)
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                let mut tdef = def.clone();
                let t_exits = self.block(try_body, &mut tdef);
                let mut cdef = def.clone();
                cdef.insert(err_name.as_str());
                let c_exits = self.block(catch_body, &mut cdef);
                match (t_exits, c_exits) {
                    (true, true) => true,
                    (false, true) => {
                        *def = tdef;
                        false
                    }
                    (true, false) => {
                        *def = cdef;
                        false
                    }
                    (false, false) => {
                        *def = intersect_all(vec![tdef, cdef]);
                        false
                    }
                }
            }
            StmtKind::Function { .. } | StmtKind::Test { .. } => false,
        }
    }
}

fn collect_written<'b>(stmts: &'b [Stmt], out: &mut HashSet<&'b str>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            }
            | StmtKind::Const { name, .. } => {
                out.insert(name.as_str());
            }
            StmtKind::ForEach { var_name, body, .. } => {
                out.insert(var_name.as_str());
                collect_written(body, out);
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_written(body, out);
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, b) in branches {
                    collect_written(b, out);
                }
                if let Some(b) = else_body {
                    collect_written(b, out);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_written(std::slice::from_ref(&arm.body), out);
                }
                if let Some(d) = default_body {
                    collect_written(std::slice::from_ref(d.as_ref()), out);
                }
            }
            StmtKind::Defer { cleanup, body } => {
                collect_written(cleanup, out);
                collect_written(body, out);
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                collect_written(try_body, out);
                out.insert(err_name.as_str());
                collect_written(catch_body, out);
            }
            _ => {}
        }
    }
}

fn intersect_all<'b>(mut sets: Vec<HashSet<&'b str>>) -> HashSet<&'b str> {
    let Some(mut first) = sets.pop() else {
        return HashSet::new();
    };
    for s in sets {
        first.retain(|k| s.contains(k));
    }
    first
}
