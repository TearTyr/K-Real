use std::fmt::Write;

use crate::ast::{AssignTarget, Expr, ExprKind, Param, Stmt, StmtKind, TemplateExpr, UseTarget};
use crate::dump;
use crate::error::KError;
use crate::json::push_json_string;
use crate::lexer::Lexer;
use crate::parser;

pub const CAP_FS: u8 = 1 << 0;
pub const CAP_ENV: u8 = 1 << 1;
pub const CAP_CLOCK: u8 = 1 << 2;
pub const CAP_RAND: u8 = 1 << 3;
pub const CAP_IO: u8 = 1 << 4;
pub const CAP_DOM: u8 = 1 << 5;

const SH_FS: u8 = 1 << 0;
const SH_SYS: u8 = 1 << 1;
const SH_RANDOM: u8 = 1 << 2;
const SH_DOM: u8 = 1 << 3;
const SH_INPUT: u8 = 1 << 4;

#[rustfmt::skip]
const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5,
    0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3,
    0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc,
    0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13,
    0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3,
    0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5,
    0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208,
    0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
];

/// Inferred host capabilities bitmask for a module or symbol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Caps(pub u8);

impl Caps {
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn names(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for (bit, name) in [
            (CAP_CLOCK, "clock"),
            (CAP_DOM, "dom"),
            (CAP_ENV, "env"),
            (CAP_FS, "fs"),
            (CAP_IO, "io"),
            (CAP_RAND, "rand"),
        ] {
            if self.0 & bit != 0 {
                out.push(name);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: &'static str,
    pub params: Vec<String>,
    pub iface_hash: String,
    pub body_hash: String,
    pub caps: Caps,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleSummary {
    pub source_hash: String,
    pub iface_hash: String,
    pub body_hash: String,
    pub caps: Caps,
    pub symbols: Vec<SymbolInfo>,
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest (zero dependencies, `wasm32`-safe).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for (&k, &wi) in SHA256_K.iter().zip(&w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = dst.wrapping_add(add);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

pub fn analyze_source(source: &str) -> Result<ModuleSummary, KError> {
    let tokens = Lexer::new(source).tokenize()?;
    let stmts = parser::parse(tokens)?;
    Ok(analyze_stmts(source, &stmts))
}

pub fn analyze_stmts(source: &str, stmts: &[Stmt]) -> ModuleSummary {
    let source_hash = sha256_hex(source.as_bytes());
    let body_hash = sha256_hex(dump::ast(stmts).as_bytes());

    let mut imported = 0u8;
    let mut mod_caps = Caps::default();
    collect_top_imports(stmts, &mut imported, &mut mod_caps);

    let mut cap_walker = CapWalker {
        imported,
        shadowed: 0,
        caps: mod_caps,
    };
    cap_walker.scan_block(stmts);
    let total_caps = cap_walker.caps;

    let mut symbols = Vec::new();
    for stmt in stmts {
        let sym = match &stmt.kind {
            StmtKind::Function {
                name, params, body, ..
            } => {
                let mut w = CapWalker {
                    imported,
                    shadowed: params_shadow(params),
                    caps: Caps::default(),
                };
                collect_local_shadows(body, &mut w.shadowed);
                w.scan_block(body);
                let mut iface = format!("fn {name}({})", format_params(params));
                if let StmtKind::Function {
                    needs: Some(caps), ..
                } = &stmt.kind
                {
                    let _ = write!(iface, " needs {}", caps.join(" "));
                }
                if let StmtKind::Function {
                    fails: Some(tags), ..
                } = &stmt.kind
                {
                    let _ = write!(iface, " fails {}", tags.join(" "));
                }
                Some(SymbolInfo {
                    name: name.clone(),
                    kind: "fn",
                    params: params.iter().map(|p| p.name.clone()).collect(),
                    iface_hash: sha256_hex(iface.as_bytes()),
                    body_hash: sha256_hex(dump::ast(body).as_bytes()),
                    caps: w.caps,
                })
            }
            StmtKind::Model {
                name,
                fields,
                methods,
            } => {
                let mut w = CapWalker {
                    imported,
                    shadowed: 0,
                    caps: Caps::default(),
                };
                for f in fields {
                    if let Some(def) = &f.default {
                        w.scan_expr(def);
                    }
                }
                let mut mcaps = w.caps;
                let mut fparts = Vec::with_capacity(fields.len());
                for f in fields {
                    if f.default.is_some() {
                        fparts.push(format!("{}?", f.name));
                    } else {
                        fparts.push(f.name.clone());
                    }
                }
                let mut mparts = Vec::with_capacity(methods.len());
                for m in methods {
                    let mut mw = CapWalker {
                        imported,
                        shadowed: params_shadow(&m.params),
                        caps: Caps::default(),
                    };
                    collect_local_shadows(&m.body, &mut mw.shadowed);
                    mw.scan_block(&m.body);
                    mcaps = mcaps.union(mw.caps);
                    let mut msig = format!("{}({})", m.name, format_params(&m.params));
                    if let Some(caps) = &m.needs {
                        let _ = write!(msig, " needs {}", caps.join(" "));
                    }
                    if let Some(tags) = &m.fails {
                        let _ = write!(msig, " fails {}", tags.join(" "));
                    }
                    mparts.push(msig);
                }
                crate::sorting::sort_names(&mut mparts);
                let iface = format!("model {name}({}) [{}]", fparts.join(","), mparts.join(";"));
                Some(SymbolInfo {
                    name: name.clone(),
                    kind: "model",
                    params: fields.iter().map(|f| f.name.clone()).collect(),
                    iface_hash: sha256_hex(iface.as_bytes()),
                    body_hash: sha256_hex(dump::ast(std::slice::from_ref(stmt)).as_bytes()),
                    caps: mcaps,
                })
            }
            StmtKind::Const { name, value } => {
                let mut w = CapWalker {
                    imported,
                    shadowed: 0,
                    caps: Caps::default(),
                };
                w.scan_expr(value);
                let iface = format!("const {name}");
                Some(SymbolInfo {
                    name: name.clone(),
                    kind: "const",
                    params: Vec::new(),
                    iface_hash: sha256_hex(iface.as_bytes()),
                    body_hash: sha256_hex(dump::ast(std::slice::from_ref(stmt)).as_bytes()),
                    caps: w.caps,
                })
            }
            StmtKind::Test { name, body, .. } => {
                let mut w = CapWalker {
                    imported,
                    shadowed: 0,
                    caps: Caps::default(),
                };
                collect_local_shadows(body, &mut w.shadowed);
                w.scan_block(body);
                let iface = format!("test {name}");
                Some(SymbolInfo {
                    name: name.clone(),
                    kind: "test",
                    params: Vec::new(),
                    iface_hash: sha256_hex(iface.as_bytes()),
                    body_hash: sha256_hex(dump::ast(body).as_bytes()),
                    caps: w.caps,
                })
            }
            _ => None,
        };
        if let Some(s) = sym {
            symbols.push(s);
        }
    }

    crate::sorting::sort_by(&mut symbols, |a, b| {
        (a.kind, a.name.as_str()) < (b.kind, b.name.as_str())
    });
    let mut iface_buf = String::new();
    for s in &symbols {
        let _ = writeln!(iface_buf, "{} {} {}", s.kind, s.name, s.iface_hash);
    }
    let iface_hash = sha256_hex(iface_buf.as_bytes());

    ModuleSummary {
        source_hash,
        iface_hash,
        body_hash,
        caps: total_caps,
        symbols,
    }
}

/// Deterministic sorted-key JSON output for `kreal check --json`.
pub fn summary_json(summary: &ModuleSummary, path: Option<&str>) -> Result<String, KError> {
    let mut out = String::from("{\"body_hash\":");
    push_json_string(&mut out, &summary.body_hash, 0)?;
    out.push_str(",\"caps\":");
    push_str_array(&mut out, &summary.caps.names())?;
    out.push_str(",\"iface_hash\":");
    push_json_string(&mut out, &summary.iface_hash, 0)?;
    out.push_str(",\"ok\":true");
    if let Some(p) = path {
        out.push_str(",\"path\":");
        push_json_string(&mut out, p, 0)?;
    }
    out.push_str(",\"source_hash\":");
    push_json_string(&mut out, &summary.source_hash, 0)?;
    out.push_str(",\"symbols\":[");
    for (idx, s) in summary.symbols.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"body_hash\":");
        push_json_string(&mut out, &s.body_hash, 0)?;
        out.push_str(",\"caps\":");
        push_str_array(&mut out, &s.caps.names())?;
        out.push_str(",\"iface_hash\":");
        push_json_string(&mut out, &s.iface_hash, 0)?;
        out.push_str(",\"kind\":");
        push_json_string(&mut out, s.kind, 0)?;
        out.push_str(",\"name\":");
        push_json_string(&mut out, &s.name, 0)?;
        out.push_str(",\"params\":[");
        for (pidx, p) in s.params.iter().enumerate() {
            if pidx > 0 {
                out.push(',');
            }
            push_json_string(&mut out, p, 0)?;
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    Ok(out)
}

/// Deterministic sorted-key JSON output for errors under `--json`.
pub fn error_json(err: &KError, path: Option<&str>) -> Result<String, KError> {
    let mut out = String::new();
    let _ = write!(out, "{{\"col\":{},\"error\":", err.col);
    push_json_string(&mut out, &err.message, 0)?;
    out.push_str(",\"kind\":");
    push_json_string(&mut out, &err.kind.to_string(), 0)?;
    let _ = write!(out, ",\"line\":{},\"ok\":false", err.line);
    if let Some(p) = path {
        out.push_str(",\"path\":");
        push_json_string(&mut out, p, 0)?;
    }
    out.push('}');
    Ok(out)
}

fn push_str_array(out: &mut String, items: &[&str]) -> Result<(), KError> {
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_json_string(out, item, 0)?;
    }
    out.push(']');
    Ok(())
}

fn format_params(params: &[Param]) -> String {
    params
        .iter()
        .map(|p| {
            if p.default.is_some() {
                format!("{}?", p.name)
            } else {
                p.name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn shadow_bit(name: &str) -> u8 {
    match name {
        "fs" => SH_FS,
        "sys" => SH_SYS,
        "random" => SH_RANDOM,
        "dom" => SH_DOM,
        "input" => SH_INPUT,
        _ => 0,
    }
}

fn params_shadow(params: &[Param]) -> u8 {
    params.iter().fold(0u8, |acc, p| acc | shadow_bit(&p.name))
}

fn collect_top_imports(stmts: &[Stmt], imported: &mut u8, caps: &mut Caps) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Use(UseTarget::Module(segs)) => record_import(segs, imported, caps),
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    collect_top_imports(body, imported, caps);
                }
                if let Some(body) = else_body {
                    collect_top_imports(body, imported, caps);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_top_imports(std::slice::from_ref(&arm.body), imported, caps);
                }
                if let Some(def) = default_body {
                    collect_top_imports(std::slice::from_ref(def.as_ref()), imported, caps);
                }
            }
            StmtKind::ForEach { body, .. }
            | StmtKind::Repeat { body, .. }
            | StmtKind::While { body, .. } => {
                collect_top_imports(body, imported, caps);
            }
            StmtKind::Defer { cleanup, body } => {
                collect_top_imports(body, imported, caps);
                collect_top_imports(cleanup, imported, caps);
            }
            StmtKind::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                collect_top_imports(try_body, imported, caps);
                collect_top_imports(catch_body, imported, caps);
            }
            _ => {}
        }
    }
}

fn record_import(segs: &[String], imported: &mut u8, caps: &mut Caps) {
    let seg0 = segs.first().map(String::as_str);
    let seg1 = segs.get(1).map(String::as_str);
    match (segs.len(), seg0, seg1) {
        (2, Some("sys"), Some("fs")) => {
            *imported |= SH_FS;
            caps.0 |= CAP_FS;
        }
        (1, Some("sys"), None) => *imported |= SH_SYS,
        (1, Some("random"), None) => {
            *imported |= SH_RANDOM;
            caps.0 |= CAP_RAND;
        }
        (2, Some("web"), Some("dom")) => {
            *imported |= SH_DOM;
            caps.0 |= CAP_DOM;
        }
        _ => {}
    }
}

fn collect_local_shadows(stmts: &[Stmt], shadowed: &mut u8) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            }
            | StmtKind::Const { name, .. }
            | StmtKind::Function { name, .. }
            | StmtKind::Model { name, .. } => {
                *shadowed |= shadow_bit(name);
            }
            StmtKind::Use(UseTarget::Module(segs)) => {
                if let Some(last) = segs.last() {
                    *shadowed &= !shadow_bit(last);
                }
            }
            StmtKind::Use(UseTarget::File { path, alias }) => {
                if let Some(a) = alias {
                    *shadowed |= shadow_bit(a);
                } else {
                    let file = path.rsplit(['/', '\\']).next().unwrap_or("");
                    let stem = file.strip_suffix(".kr").unwrap_or(file);
                    *shadowed |= shadow_bit(stem);
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                *shadowed |= shadow_bit(var_name);
                collect_local_shadows(body, shadowed);
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_local_shadows(body, shadowed);
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    collect_local_shadows(body, shadowed);
                }
                if let Some(body) = else_body {
                    collect_local_shadows(body, shadowed);
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_local_shadows(std::slice::from_ref(&arm.body), shadowed);
                }
                if let Some(def) = default_body {
                    collect_local_shadows(std::slice::from_ref(def.as_ref()), shadowed);
                }
            }
            StmtKind::Defer { cleanup, body } => {
                collect_local_shadows(body, shadowed);
                collect_local_shadows(cleanup, shadowed);
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                collect_local_shadows(try_body, shadowed);
                *shadowed |= shadow_bit(err_name);
                collect_local_shadows(catch_body, shadowed);
            }
            _ => {}
        }
    }
}

struct CapWalker {
    imported: u8,
    shadowed: u8,
    caps: Caps,
}

impl CapWalker {
    fn record_member(&mut self, obj: &Expr, member: &str) {
        let ExprKind::Var(name) = &obj.kind else {
            return;
        };
        match name.as_str() {
            "fs" if self.imported & SH_FS != 0 && self.shadowed & SH_FS == 0 => {
                self.caps.0 |= CAP_FS;
            }
            "random" if self.imported & SH_RANDOM != 0 && self.shadowed & SH_RANDOM == 0 => {
                self.caps.0 |= CAP_RAND;
            }
            "dom" if self.imported & SH_DOM != 0 && self.shadowed & SH_DOM == 0 => {
                self.caps.0 |= CAP_DOM;
            }
            "sys" if self.imported & SH_SYS != 0 && self.shadowed & SH_SYS == 0 => match member {
                "env" | "args" | "exit" => self.caps.0 |= CAP_ENV,
                "time_ms" | "monotonic_ms" => self.caps.0 |= CAP_CLOCK,
                "eprint" | "read_line" => self.caps.0 |= CAP_IO,
                _ => {}
            },
            _ => {}
        }
    }

    fn scan_block(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.scan_stmt(stmt);
        }
    }

    fn scan_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Assign { target, value, .. } => {
                match target {
                    AssignTarget::Field { object, .. } => self.scan_expr(object),
                    AssignTarget::Index { object, index } => {
                        self.scan_expr(object);
                        self.scan_expr(index);
                    }
                    AssignTarget::Var(_) => {}
                }
                self.scan_expr(value);
            }
            StmtKind::Const { value, .. }
            | StmtKind::Print(value)
            | StmtKind::Show(value)
            | StmtKind::Expr(value) => self.scan_expr(value),
            StmtKind::Assert { condition, message } => {
                self.scan_expr(condition);
                if let Some(m) = message {
                    self.scan_expr(m);
                }
            }
            StmtKind::Use(UseTarget::Module(segs)) => {
                record_import(segs, &mut self.imported, &mut self.caps);
                if let Some(last) = segs.last() {
                    self.shadowed &= !shadow_bit(last);
                }
            }
            StmtKind::Return(Some(expr)) => self.scan_expr(expr),
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (cond, body) in branches {
                    self.scan_expr(cond);
                    self.scan_block(body);
                }
                if let Some(body) = else_body {
                    self.scan_block(body);
                }
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                self.scan_expr(subject);
                for arm in arms {
                    self.scan_expr(&arm.pattern);
                    self.scan_stmt(&arm.body);
                }
                if let Some(def) = default_body {
                    self.scan_stmt(def);
                }
            }
            StmtKind::ForEach { iterable, body, .. } => {
                self.scan_expr(iterable);
                self.scan_block(body);
            }
            StmtKind::Repeat { count, body } => {
                self.scan_expr(count);
                self.scan_block(body);
            }
            StmtKind::While { condition, body } => {
                self.scan_expr(condition);
                self.scan_block(body);
            }
            StmtKind::Function { params, body, .. } => {
                let prev = (self.imported, self.shadowed);
                self.shadowed |= params_shadow(params);
                collect_local_shadows(body, &mut self.shadowed);
                self.scan_block(body);
                (self.imported, self.shadowed) = prev;
            }
            StmtKind::Model {
                fields, methods, ..
            } => {
                for f in fields {
                    if let Some(def) = &f.default {
                        self.scan_expr(def);
                    }
                }
                for m in methods {
                    let prev = (self.imported, self.shadowed);
                    self.shadowed |= params_shadow(&m.params);
                    collect_local_shadows(&m.body, &mut self.shadowed);
                    self.scan_block(&m.body);
                    (self.imported, self.shadowed) = prev;
                }
            }
            StmtKind::Defer { cleanup, body } => {
                self.scan_block(body);
                self.scan_block(cleanup);
            }
            StmtKind::Raise(value) => self.scan_expr(value),
            StmtKind::TryCatch {
                try_body,
                catch_body,
                ..
            } => {
                self.scan_block(try_body);
                self.scan_block(catch_body);
            }
            StmtKind::Test { body, .. } => {
                let prev = (self.imported, self.shadowed);
                collect_local_shadows(body, &mut self.shadowed);
                self.scan_block(body);
                (self.imported, self.shadowed) = prev;
            }
            StmtKind::Use(UseTarget::File { .. })
            | StmtKind::Return(None)
            | StmtKind::Break
            | StmtKind::Continue => {}
        }
    }

    fn scan_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplateExpr::Expr(e) = part {
                        self.scan_expr(e);
                    }
                }
            }
            ExprKind::List(items) => {
                for item in items {
                    self.scan_expr(item);
                }
            }
            ExprKind::Map(entries) => {
                for (_, v) in entries {
                    self.scan_expr(v);
                }
            }
            ExprKind::Lambda { params, body } => {
                let prev = (self.imported, self.shadowed);
                self.shadowed |= params_shadow(params);
                collect_local_shadows(body, &mut self.shadowed);
                self.scan_block(body);
                (self.imported, self.shadowed) = prev;
            }
            ExprKind::Unary { expr: inner, .. } => self.scan_expr(inner),
            ExprKind::Binary { left, right, .. } => {
                self.scan_expr(left);
                self.scan_expr(right);
            }
            ExprKind::Call { callee, args } => {
                if matches!(&callee.kind, ExprKind::Var(n) if n == "input")
                    && self.shadowed & SH_INPUT == 0
                {
                    self.caps.0 |= CAP_IO;
                }
                self.scan_expr(callee);
                for arg in args {
                    self.scan_expr(&arg.value);
                }
            }
            ExprKind::Field { object, name } => {
                self.record_member(object, name);
                self.scan_expr(object);
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                self.record_member(object, method);
                self.scan_expr(object);
                for arg in args {
                    self.scan_expr(arg);
                }
            }
            ExprKind::Index { object, index } => {
                self.scan_expr(object);
                self.scan_expr(index);
            }
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Text(_)
            | ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Var(_) => {}
        }
    }
}
