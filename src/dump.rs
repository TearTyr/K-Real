//! Stable text dumps of tokens and syntax trees. The K-Real compiler in
//! `compiler/` must print exactly the same thing, so changing a format here
//! means changing it there too. See `docs/GEC.md`.

use std::fmt::Write;

use crate::ast::*;
use crate::token::{TemplatePart, Token, TokenKind};

/// Quotes text, escaping only `\`, `"`, newline, carriage return and tab.
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// One line per token: `line:col Kind payload`.
pub fn tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    for t in tokens {
        let kind = match &t.kind {
            TokenKind::Int(v) => format!("Int {v}"),
            // Floats are printed as their bit pattern so no rounding can differ.
            TokenKind::Float(v) => format!("Float {}", v.to_bits() as i64),
            TokenKind::Text(s) => format!("Text {}", quote(s)),
            TokenKind::Ident(s) => format!("Ident {}", quote(s)),
            TokenKind::Template(parts) => {
                let mut text = String::from("Template");
                for part in parts {
                    match part {
                        TemplatePart::Literal(s) => {
                            let _ = write!(text, " L{}", quote(s));
                        }
                        TemplatePart::Expr { source, line, col } => {
                            let _ = write!(text, " E{line}:{col}{}", quote(source));
                        }
                    }
                }
                text
            }
            other => format!("{other:?}"),
        };
        let _ = writeln!(out, "{}:{} {kind}", t.line, t.col);
    }
    out
}

/// One line per node, children indented two spaces.
pub fn ast(stmts: &[Stmt]) -> String {
    let mut d = Dumper {
        out: String::new(),
        depth: 0,
    };
    d.block(stmts);
    d.out
}

struct Dumper {
    out: String,
    depth: usize,
}

impl Dumper {
    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn nest(&mut self, label: &str, inner: impl FnOnce(&mut Self)) {
        self.line(label);
        self.depth += 1;
        inner(self);
        self.depth -= 1;
    }

    fn block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn params(&mut self, params: &[Param]) {
        for p in params {
            self.nest(&format!("Param {}", p.name), |d| {
                if let Some(e) = &p.default {
                    d.expr(e);
                }
            });
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let n = s.line;
        match &s.kind {
            StmtKind::Assign { target, op, value } => {
                let op = op.map_or_else(|| "=".to_string(), |o| format!("{o:?}"));
                self.nest(&format!("Assign {n} {op}"), |d| {
                    match target {
                        AssignTarget::Var(name) => d.line(&format!("ToVar {name}")),
                        AssignTarget::Field { object, name } => {
                            d.nest(&format!("ToField {name}"), |d| d.expr(object));
                        }
                        AssignTarget::Index { object, index } => d.nest("ToIndex", |d| {
                            d.expr(object);
                            d.expr(index);
                        }),
                    }
                    d.expr(value);
                });
            }
            StmtKind::Const { name, value } => {
                self.nest(&format!("Const {n} {name}"), |d| d.expr(value));
            }
            StmtKind::Print(e) => self.nest(&format!("Print {n}"), |d| d.expr(e)),
            StmtKind::Show(e) => self.nest(&format!("Show {n}"), |d| d.expr(e)),
            StmtKind::Assert { condition, message } => self.nest(&format!("Assert {n}"), |d| {
                d.expr(condition);
                if let Some(m) = message {
                    d.expr(m);
                }
            }),
            StmtKind::Use(UseTarget::Module(path)) => {
                self.line(&format!("Use {n} {}", path.join(".")));
            }
            StmtKind::Use(UseTarget::File { path, alias }) => {
                let alias = alias.as_deref().unwrap_or("-");
                self.line(&format!("UseFile {n} {} {alias}", quote(path)));
            }
            StmtKind::Test {
                name,
                provide,
                body,
            } => {
                self.nest(&format!("Test {n} {}", quote(name)), |d| {
                    if !provide.is_empty() {
                        d.nest(&format!("Provide {}", provide.join(" ")), |_| {});
                    }
                    d.block(body);
                });
            }
            StmtKind::Return(e) => self.nest(&format!("Return {n}"), |d| {
                if let Some(e) = e {
                    d.expr(e);
                }
            }),
            StmtKind::Break => self.line(&format!("Break {n}")),
            StmtKind::Continue => self.line(&format!("Continue {n}")),
            StmtKind::If {
                branches,
                else_body,
            } => self.nest(&format!("If {n}"), |d| {
                for (cond, body) in branches {
                    d.nest("Branch", |d| {
                        d.expr(cond);
                        d.nest("Body", |d| d.block(body));
                    });
                }
                if let Some(body) = else_body {
                    d.nest("Else", |d| d.block(body));
                }
            }),
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => self.nest(&format!("Match {n}"), |d| {
                d.expr(subject);
                for arm in arms {
                    d.nest("Arm", |d| {
                        d.expr(&arm.pattern);
                        d.stmt(&arm.body);
                    });
                }
                if let Some(body) = default_body {
                    d.nest("Default", |d| d.stmt(body));
                }
            }),
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => self.nest(&format!("ForEach {n} {var_name}"), |d| {
                d.expr(iterable);
                d.nest("Body", |d| d.block(body));
            }),
            StmtKind::Repeat { count, body } => self.nest(&format!("Repeat {n}"), |d| {
                d.expr(count);
                d.nest("Body", |d| d.block(body));
            }),
            StmtKind::While { condition, body } => self.nest(&format!("While {n}"), |d| {
                d.expr(condition);
                d.nest("Body", |d| d.block(body));
            }),
            StmtKind::Function {
                name,
                params,
                needs,
                fails,
                body,
            } => {
                self.nest(&format!("Function {n} {name}"), |d| {
                    if let Some(caps) = needs {
                        d.nest(&format!("Needs {}", caps.join(" ")), |_| {});
                    }
                    if let Some(tags) = fails {
                        d.nest(&format!("Fails {}", tags.join(" ")), |_| {});
                    }
                    d.params(params);
                    d.nest("Body", |d| d.block(body));
                });
            }
            StmtKind::Model {
                name,
                fields,
                methods,
            } => self.nest(&format!("Model {n} {name}"), |d| {
                for f in fields {
                    d.nest(&format!("Field {}", f.name), |d| {
                        if let Some(e) = &f.default {
                            d.expr(e);
                        }
                    });
                }
                for m in methods {
                    d.nest(&format!("Method {} {}", m.line, m.name), |d| {
                        if let Some(caps) = &m.needs {
                            d.nest(&format!("Needs {}", caps.join(" ")), |_| {});
                        }
                        if let Some(tags) = &m.fails {
                            d.nest(&format!("Fails {}", tags.join(" ")), |_| {});
                        }
                        d.params(&m.params);
                        d.nest("Body", |d| d.block(&m.body));
                    });
                }
            }),
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => self.nest(&format!("Try {n}"), |d| {
                d.nest("Body", |d| d.block(try_body));
                d.nest(&format!("Catch {err_name}"), |d| d.block(catch_body));
            }),
            StmtKind::Defer { cleanup, body } => self.nest(&format!("Defer {n}"), |d| {
                d.nest("Cleanup", |d| d.block(cleanup));
                d.nest("Body", |d| d.block(body));
            }),
            StmtKind::Raise(e) => self.nest(&format!("Raise {n}"), |d| d.expr(e)),
            StmtKind::Expr(e) => self.nest(&format!("Expr {n}"), |d| d.expr(e)),
        }
    }

    fn expr(&mut self, e: &Expr) {
        let n = e.line;
        match &e.kind {
            ExprKind::Int(v) => self.line(&format!("Int {n} {v}")),
            ExprKind::Float(v) => self.line(&format!("Float {n} {}", v.to_bits() as i64)),
            ExprKind::Text(s) => self.line(&format!("Text {n} {}", quote(s))),
            ExprKind::Template(parts) => self.nest(&format!("Template {n}"), |d| {
                for part in parts {
                    match part {
                        TemplateExpr::Literal(s) => d.line(&format!("Literal {}", quote(s))),
                        TemplateExpr::Expr(e) => d.expr(e),
                    }
                }
            }),
            ExprKind::Bool(b) => self.line(&format!("Bool {n} {b}")),
            ExprKind::None => self.line(&format!("None {n}")),
            ExprKind::Var(name) => self.line(&format!("Var {n} {name}")),
            ExprKind::List(items) => self.nest(&format!("List {n}"), |d| {
                for i in items {
                    d.expr(i);
                }
            }),
            ExprKind::Map(entries) => self.nest(&format!("Map {n}"), |d| {
                for (k, v) in entries {
                    d.nest(&format!("Entry {}", quote(k)), |d| d.expr(v));
                }
            }),
            ExprKind::Lambda { params, body } => self.nest(&format!("Lambda {n}"), |d| {
                d.params(params);
                d.nest("Body", |d| d.block(body));
            }),
            ExprKind::Unary { op, expr } => {
                self.nest(&format!("Unary {n} {op:?}"), |d| d.expr(expr));
            }
            ExprKind::Binary { op, left, right } => {
                self.nest(&format!("Binary {n} {op:?}"), |d| {
                    d.expr(left);
                    d.expr(right);
                });
            }
            ExprKind::Call { callee, args } => self.nest(&format!("Call {n}"), |d| {
                d.expr(callee);
                for a in args {
                    let name = a.name.as_deref().unwrap_or("-");
                    d.nest(&format!("Arg {name}"), |d| d.expr(&a.value));
                }
            }),
            ExprKind::Field { object, name } => {
                self.nest(&format!("Field {n} {name}"), |d| d.expr(object));
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => self.nest(&format!("MethodCall {n} {method}"), |d| {
                d.expr(object);
                for a in args {
                    d.expr(a);
                }
            }),
            ExprKind::Index { object, index } => self.nest(&format!("Index {n}"), |d| {
                d.expr(object);
                d.expr(index);
            }),
        }
    }
}
