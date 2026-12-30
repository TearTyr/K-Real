//! Project files: the `kreal.toml` reader and the `kreal doc` writer. Nothing
//! here touches the disk, so both work on any host.

use std::fmt::Write;

use crate::ast::{Expr, ExprKind, Param, Stmt, StmtKind, UnaryOp};
use crate::dump::quote;
use crate::error::KError;

/// What `kreal.toml` says. Permissions are never read from it: file, env and
/// Python access come only from command-line flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: Option<String>,
    pub version: Option<String>,
    pub entry: Option<String>,
    /// Top-level keys this version does not know, with their lines.
    pub unknown: Vec<(String, usize)>,
}

/// Reads the `key = "text"` lines before the first `[table]`. Tables are left
/// for later versions, so an older `kreal` can still run a newer project.
pub fn parse_manifest(text: &str) -> Result<Manifest, KError> {
    let mut out = Manifest::default();
    for (idx, raw) in text.lines().enumerate() {
        let line = idx + 1;
        let body = raw.trim();
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        if body.starts_with('[') {
            break;
        }
        let err = |msg: &str| KError::parse(format!("kreal.toml: {msg}"), line, 1);
        let (key, value) = body
            .split_once('=')
            .ok_or_else(|| err("expected key = \"value\""))?;
        let (key, value) = (key.trim(), value.trim());
        let slot = match key {
            "name" => &mut out.name,
            "version" => &mut out.version,
            "entry" => &mut out.entry,
            _ => {
                out.unknown.push((key.to_string(), line));
                continue;
            }
        };
        if slot.is_some() {
            return Err(err(&format!("'{key}' is set twice")));
        }
        *slot = Some(text_value(value).map_err(|m| err(&format!("'{key}' {m}")))?);
    }
    Ok(out)
}

fn text_value(value: &str) -> Result<String, &'static str> {
    let (body, rest) = value
        .strip_prefix('"')
        .and_then(|v| v.split_once('"'))
        .ok_or("needs a value in double quotes")?;
    if body.contains('\\') {
        return Err("cannot contain '\\'; write paths with '/'");
    }
    if body.trim().is_empty() {
        return Err("is empty");
    }
    let rest = rest.trim_start();
    if !rest.is_empty() && !rest.starts_with('#') {
        return Err("has text after its value");
    }
    Ok(body.to_string())
}

/// Markdown for a file's public functions, models and constants. The comment
/// lines directly above an item describe it; names starting with `_` are
/// private.
pub fn api_markdown(title: &str, source: &str, stmts: &[Stmt]) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = format!("# {title}\n");
    let head = lines.iter().take_while(|l| l.starts_with('#')).count();
    let documented = stmts
        .iter()
        .any(|s| s.line == head + 1 && public_item(s).is_some());
    if !documented {
        push_comment(&mut out, &lines[..head]);
    }
    for (heading, want) in [("Functions", 'f'), ("Models", 'm'), ("Constants", 'c')] {
        let mut first = true;
        for stmt in stmts.iter().filter(|s| public_item(s) == Some(want)) {
            if first {
                let _ = write!(out, "\n## {heading}\n");
                first = false;
            }
            let _ = write!(out, "\n### `{}`\n", signature(stmt));
            comment_above(&mut out, &lines, stmt.line);
            let StmtKind::Model {
                fields, methods, ..
            } = &stmt.kind
            else {
                continue;
            };
            if !fields.is_empty() {
                out.push_str("\nFields:\n\n");
                for f in fields {
                    let _ = writeln!(out, "- `{}`", with_default(&f.name, f.default.as_ref()));
                }
            }
            for m in methods.iter().filter(|m| !m.name.starts_with('_')) {
                let sig = call_shape(&m.name, &m.params, &m.needs, &m.fails);
                let _ = write!(out, "\n#### `{sig}`\n");
                comment_above(&mut out, &lines, m.line);
            }
        }
    }
    out
}

fn public_item(stmt: &Stmt) -> Option<char> {
    let (name, kind) = match &stmt.kind {
        StmtKind::Function { name, .. } => (name, 'f'),
        StmtKind::Model { name, .. } => (name, 'm'),
        StmtKind::Const { name, .. } => (name, 'c'),
        _ => return None,
    };
    (!name.starts_with('_')).then_some(kind)
}

fn signature(stmt: &Stmt) -> String {
    match &stmt.kind {
        StmtKind::Function {
            name,
            params,
            needs,
            fails,
            ..
        } => call_shape(name, params, needs, fails),
        StmtKind::Const { name, value } => with_default(name, Some(value)),
        StmtKind::Model { name, .. } => name.clone(),
        _ => String::new(),
    }
}

fn call_shape(
    name: &str,
    params: &[Param],
    needs: &Option<Vec<String>>,
    fails: &Option<Vec<String>>,
) -> String {
    let params: Vec<String> = params
        .iter()
        .map(|p| with_default(&p.name, p.default.as_ref()))
        .collect();
    let mut out = format!("{name}({})", params.join(", "));
    for (word, list) in [("needs", needs), ("fails", fails)] {
        if let Some(items) = list {
            let _ = write!(out, " {word} {{{}}}", items.join(", "));
        }
    }
    out
}

fn with_default(name: &str, default: Option<&Expr>) -> String {
    match default {
        Some(value) => format!("{name} = {}", literal(value)),
        None => name.to_string(),
    }
}

/// Simple literals as written; anything longer is shown as `…`.
fn literal(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Float(n) => format!("{n:?}"),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::None => "none".to_string(),
        ExprKind::Text(s) if s.len() <= 40 && !s.contains('`') => quote(s),
        ExprKind::List(items) if items.is_empty() => "[]".to_string(),
        ExprKind::Map(items) if items.is_empty() => "{}".to_string(),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr,
        } => format!("-{}", literal(expr)),
        _ => "…".to_string(),
    }
}

fn comment_above(out: &mut String, lines: &[&str], line: usize) {
    let end = line.saturating_sub(1).min(lines.len());
    let count = lines[..end]
        .iter()
        .rev()
        .take_while(|l| l.trim_start().starts_with('#'))
        .count();
    push_comment(out, &lines[end - count..end]);
}

fn push_comment(out: &mut String, lines: &[&str]) {
    if lines.is_empty() {
        return;
    }
    out.push('\n');
    for l in lines {
        let l = l.trim_start().trim_start_matches('#');
        out.push_str(l.strip_prefix(' ').unwrap_or(l).trim_end());
        out.push('\n');
    }
}
